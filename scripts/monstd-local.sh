#!/usr/bin/env bash
set -euo pipefail

project=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
if [[ -n ${MONSTD:-} ]]; then
    exec "$MONSTD" --project "$project" "$@"
fi
exec cargo run --quiet --locked --manifest-path "$project/Cargo.toml" -p monst-daemon -- \
    --project "$project" "$@"
