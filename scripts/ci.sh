#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

printf '\n==> Formatting and lints\n'
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo metadata --locked --all-features --format-version 1 | python3 scripts/check-dependency-boundaries.py

printf '\n==> Tests and monst-domain line coverage\n'
cargo nextest run --locked --workspace --all-features
cargo llvm-cov nextest --locked --package monst-domain --all-features --fail-under-lines 80

printf '\n==> Dependency policy\n'
cargo deny --locked --all-features check
cargo machete --skip-target-dir --skip scripts/semver-baseline

printf '\n==> Public API compatibility against M0\n'
for package in monst-proto monst-plugin-host; do
    cargo semver-checks check-release --package "$package" \
        --manifest-path "crates/$package/Cargo.toml" \
        --baseline-root "scripts/semver-baseline/m0/$package"
done

printf '\n==> SQLx workspace query metadata\n'
if [[ -z "${DATABASE_URL:-}" ]]; then
    sqlx_temp_dir="$(mktemp -d)"
    trap 'rm -rf -- "$sqlx_temp_dir"' EXIT
    export DATABASE_URL="sqlite://$sqlx_temp_dir/spec.sqlite"
    cargo sqlx database create
    cargo sqlx migrate run --source crates/monst-store/migrations
fi
cargo sqlx prepare --check --workspace --no-dotenv -- --locked --workspace --all-targets --all-features
