#!/usr/bin/env bash
set -euo pipefail

app_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
build_dir="${CARGO_TARGET_DIR:-$app_dir/target}"
cargo build --locked --manifest-path "$app_dir/Cargo.toml" --target wasm32-unknown-unknown --release --target-dir "$build_dir"
mkdir -p "$app_dir/dist"
cp "$app_dir/web/"{index.html,boot.js,monst.css} "$app_dir/dist/"
wasm-bindgen --target web --out-dir "$app_dir/dist" --out-name app \
  "$build_dir/wasm32-unknown-unknown/release/monst-remote-web.wasm"
