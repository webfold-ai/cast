#!/bin/sh
set -eu
cd "$(dirname "$0")"
CARGO=${CARGO:-cargo}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$PWD/target"}
"$CARGO" build --locked --release --bin cast-api
mkdir -p build
cp "$CARGO_TARGET_DIR/release/cast-api" build/cast-api
sha256sum build/cast-api
