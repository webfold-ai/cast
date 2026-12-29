#!/bin/sh
set -eu
cd "$(dirname "$0")"
: "${CAST_API_TOKEN_FILE:?set the operator token file}"
export RAYON_NUM_THREADS=1
exec "${CAST_API_BINARY:-./build/cast-api}"
