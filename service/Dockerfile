# Build a Linux x86_64 binary on Debian 13 first with sh build.sh.
# Match deployment architecture and glibc ABI; no secrets are baked in.
FROM debian:trixie-slim
WORKDIR /app
COPY build/cast-api /usr/local/bin/cast-api
COPY run-local.sh ./
USER 1000:1000
ENV CAST_PRIVATE_NETWORK_LISTEN=1 CAST_LISTEN=0.0.0.0:8787 CAST_API_TOKEN_FILE=/run/secrets/cast-token CAST_API_BINARY=/usr/local/bin/cast-api
EXPOSE 8787
ENTRYPOINT ["sh","/app/run-local.sh"]
