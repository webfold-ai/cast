//! Stateless bounded point forecasting and retrospective evaluation.
#![forbid(unsafe_code)]
use cast::foundation::Foundation;
use serde::Deserialize;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
pub const MAX_BODY: usize = 64 * 1024;
// Independent operator API token only. Exactly 32 random bytes encoded as
// lowercase hex; format checks do not prove entropy, so generate securely.
// No signed identity or cross-workspace/customer authorization is inferred.
pub fn authorize(secret: &str, authorization: &str) -> u8 {
    let s = secret.as_bytes();
    if s.len() != 64
        || !s
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        || s.iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            < 8
        || (1..=32).any(|period| 64 % period == 0 && (period..64).all(|i| s[i] == s[i % period]))
    {
        return 0; // service not configured
    }
    let Some(token) = authorization.strip_prefix("Bearer ") else {
        return 2;
    };
    if token.len() != 64 || !bool::from(s.ct_eq(token.as_bytes())) {
        return 2;
    }
    1
}

pub struct ApiReply {
    status: u16,
    body: String,
}
impl ApiReply {
    pub fn status(&self) -> u16 {
        self.status
    }
    pub fn body(&self) -> String {
        self.body.clone()
    }
}
fn reply(status: u16, value: Value) -> ApiReply {
    ApiReply {
        status,
        body: value.to_string(),
    }
}
fn refusal(status: u16, code: &str) -> ApiReply {
    reply(status, json!({"error":code}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forecast {
    history: Vec<f64>,
    season: usize,
    horizon: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Backtest {
    history: Vec<f64>,
    season: usize,
    horizon: usize,
    first_origin: usize,
    stride: usize,
    windows: usize,
}

pub fn invoke(path: &str, body: &[u8]) -> ApiReply {
    if body.is_empty() || body.len() > MAX_BODY {
        return refusal(413, "body_limit");
    }
    match path {
        "/v1/forecast" => {
            let Ok(i) = serde_json::from_slice::<Forecast>(body) else {
                return refusal(400, "invalid_input");
            };
            match Foundation::forecast_checked(&i.history, i.season, i.horizon) {
                Ok(f) => reply(
                    200,
                    json!({"forecast":json!({"head":f.head.to_string(),"observations":f.observations,"prediction":f.prediction,"seasonal_naive":f.seasonal_naive}),"units":"caller","retained":false,"pretrained":false}),
                ),
                Err(_) => refusal(422, "forecast_refused"),
            }
        }
        "/v1/backtest" => {
            let Ok(i) = serde_json::from_slice::<Backtest>(body) else {
                return refusal(400, "invalid_input");
            };
            match Foundation::held_out_backtest(
                &i.history,
                i.season,
                i.horizon,
                i.first_origin,
                i.stride,
                i.windows,
            ) {
                Ok(f) => reply(
                    200,
                    json!({"windows":f.windows.into_iter().map(|w|json!({"origin":w.origin,"forecast":json!({"head":w.forecast.head.to_string(),"observations":w.forecast.observations,"prediction":w.forecast.prediction,"seasonal_naive":w.forecast.seasonal_naive}),"mae":w.mae,"naive_mae":w.naive_mae})).collect::<Vec<_>>(),"mae":f.mae,"naive_mae":f.naive_mae,"win_rate":f.win_rate,"retrospective":true,"retained":false,"units":"caller"}),
                ),
                Err(_) => refusal(422, "backtest_refused"),
            }
        }
        _ => refusal(404, "not_found"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn call(path: &str, b: Value) -> (u16, Value) {
        let r = invoke(path, b.to_string().as_bytes());
        (r.status(), serde_json::from_str(&r.body()).unwrap())
    }
    #[test]
    fn changed_data_changes_native_forecast() {
        let h: Vec<f64> = (1..=24).map(f64::from).collect();
        let (st, a) = call("/v1/forecast", json!({"history":h,"season":3,"horizon":2}));
        assert_eq!(st, 200);
        assert_eq!(a["forecast"]["seasonal_naive"], json!([22.0, 23.0]));
        let (st, b) = call(
            "/v1/forecast",
            json!({"history":h.iter().map(|v|v+100.0).collect::<Vec<_>>(),"season":3,"horizon":2}),
        );
        assert_eq!(st, 200);
        assert_ne!(a["forecast"]["prediction"], b["forecast"]["prediction"]);
    }
    #[test]
    fn retrospective_does_not_see_future() {
        let h: Vec<f64> = (1..=24).map(f64::from).collect();
        let req = |h: &Vec<f64>| json!({"history":h,"season":3,"horizon":2,"first_origin":16,"stride":2,"windows":2});
        let (st, a) = call("/v1/backtest", req(&h));
        assert_eq!(st, 200);
        let mut h2 = h;
        h2[16] += 1000.0;
        let (st, b) = call("/v1/backtest", req(&h2));
        assert_eq!(st, 200);
        assert_eq!(a["windows"][0]["forecast"], b["windows"][0]["forecast"]);
        assert_ne!(a["windows"][0]["mae"], b["windows"][0]["mae"]);
    }
    #[test]
    fn invalid_requests_refuse() {
        for b in [
            json!({"history":[1],"season":1,"horizon":1}),
            json!({"history":vec![1e100;16],"season":1,"horizon":1}),
            json!({"history":vec![1.0;16],"season":0,"horizon":1}),
        ] {
            assert_eq!(call("/v1/forecast", b).0, 422)
        }
        assert_eq!(
            invoke(
                "/v1/forecast",
                br#"{"history":[],"history":[],"season":1,"horizon":1}"#
            )
            .status(),
            400
        );
    }
}
