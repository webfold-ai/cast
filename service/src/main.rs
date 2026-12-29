use axum::{
    body::to_bytes,
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    Router,
};
use cast_api::{authorize, invoke, MAX_BODY};
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

#[derive(Clone)]
struct Service {
    secret: Arc<str>,
    slot: Arc<Semaphore>,
}
fn reply(code: u16, body: String) -> Response {
    let mut r = (StatusCode::from_u16(code).expect("valid status"), body).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    if code == 401 {
        h.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    }
    r
}
fn error(code: u16, kind: &str) -> Response {
    reply(code, serde_json::json!({"error":kind}).to_string())
}
async fn endpoint(State(s): State<Service>, req: Request) -> Response {
    let uri = req.uri();
    let path = uri.path().to_owned();
    if uri.query().is_some() {
        return error(404, "not_found");
    }
    // Independent API; no cross-origin client use. A same-origin reverse proxy
    // may strip Origin only if it independently verifies its own browser policy.
    if req.headers().contains_key(header::ORIGIN) {
        return error(403, "origin_refused");
    }
    if req.method() == Method::GET && path == "/health" {
        return reply(
            if authorize(&s.secret, "") == 0 {
                503
            } else {
                200
            },
            serde_json::json!({"ok":authorize(&s.secret,"")!=0,"service":"cast-api","version":1})
                .to_string(),
        );
    }
    if req.method() == Method::GET && path == "/contract.json" {
        return reply(200,serde_json::json!({"version":1,"authentication":"operator bearer 64 lower hex","hosted_webfold_auth":false,"max_body_bytes":MAX_BODY,"max_history":2048,"operations":[{"method":"POST","path":"/v1/forecast","input":{"history":"contiguous finite caller-unit points, max2048","season":"1..128","horizon":"1..32"}},{"method":"POST","path":"/v1/backtest","input":{"history":"as forecast","season":"1..128","horizon":"1..32","first_origin":"observed prefix length","stride":"integer >= horizon","windows":"1..4"}}],"retained":false}).to_string());
    }
    if req.method() != Method::POST || !matches!(path.as_str(), "/v1/forecast" | "/v1/backtest") {
        return error(404, "not_found");
    }
    let auth = req.headers().get_all(header::AUTHORIZATION);
    let mut a = auth.iter();
    let Some(v) = a.next() else {
        return error(
            if authorize(&s.secret, "") == 0 {
                503
            } else {
                401
            },
            "unauthenticated",
        );
    };
    if a.next().is_some() {
        return error(401, "unauthenticated");
    }
    match authorize(&s.secret, v.to_str().unwrap_or("")) {
        0 => return error(503, "unconfigured"),
        1 => {}
        _ => return error(401, "unauthenticated"),
    }
    let ct = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !matches!(
        ct.to_ascii_lowercase().as_str(),
        "application/json" | "application/json; charset=utf-8"
    ) || req
        .headers()
        .get(header::CONTENT_ENCODING)
        .is_some_and(|v| v != "identity")
    {
        return error(400, "invalid_body");
    }
    let Ok(slot) = s.slot.try_acquire_owned() else {
        return error(429, "busy");
    };
    let b = match tokio::time::timeout(Duration::from_secs(5), to_bytes(req.into_body(), MAX_BODY))
        .await
    {
        Ok(Ok(b)) if !b.is_empty() => b,
        Ok(Ok(_)) => return error(400, "invalid_body"),
        Ok(Err(_)) => return error(413, "body_limit"),
        Err(_) => return error(408, "body_timeout"),
    };
    // The permit remains held until the actual computation exits, even if
    // the requesting client disconnects. No concurrent unbounded CPU fitting.
    match tokio::task::spawn_blocking(move || {
        let _slot = slot;
        invoke(&path, &b)
    })
    .await
    {
        Ok(r) => reply(r.status(), r.body()),
        Err(_) => error(503, "unavailable"),
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secret_path = std::env::var("CAST_API_TOKEN_FILE")?;
    let secret = std::fs::read_to_string(secret_path)?;
    if secret.len() != 64
        || !secret
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("invalid token file".into());
    }
    let addr: std::net::SocketAddr = std::env::var("CAST_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:8787".into())
        .parse()?;
    if !addr.ip().is_loopback()
        && std::env::var("CAST_PRIVATE_NETWORK_LISTEN").ok().as_deref() != Some("1")
    {
        return Err("non-loopback listen requires explicit private-network opt-in".into());
    }
    let s = Service {
        secret: Arc::from(secret),
        slot: Arc::new(Semaphore::new(1)),
    };
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, Router::new().fallback(endpoint).with_state(s)).await?;
    Ok(())
}
