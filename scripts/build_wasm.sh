#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --release --target wasm32-unknown-unknown -p rubberbandrs-web
mkdir -p web/pkg
wasm-bindgen \
  --target web \
  --out-dir web/pkg \
  --no-typescript \
  target/wasm32-unknown-unknown/release/rubberbandrs_web.wasm
ls -lh web/pkg/
