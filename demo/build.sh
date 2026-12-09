#!/usr/bin/env bash
# builds the demo site into demo/site; run inside `nix develop .#demo`
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
rm -rf site && mkdir site
cp web/index.html site/
cp target/wasm32-unknown-unknown/release/mbrtu_demo.wasm site/
ls -l site
