#!/usr/bin/env bash
# Builds the packages for Python and JavaScript into dist/. Needs the target wasm32-unknown-unknown, `pip install build` and npm.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked --target wasm32-unknown-unknown -p aoe3_wasm
wasm=${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/aoe3_wasm.wasm
for folder in web js python/aoe3_replay; do cp "$wasm" "$folder/aoe3_parser.wasm"; done
cp LICENSE js/
cp LICENSE python/
rm -rf dist
mkdir dist
python -m build --wheel --outdir dist python
(cd js && npm pack --pack-destination ../dist)
