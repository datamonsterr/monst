#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

usage() {
    cat <<'EOF'
Usage: ./scripts/ci.sh [lane]

Lanes:
  all       Run lint, build, test, policy, and openspec gates (default)
  lint      Run formatting, Clippy, and Cargo dependency boundary checks
  build     Run locked workspace build and fuzz target compile check
  test      Run nextest, doc tests, domain 80% coverage, and CI Python tests
  policy    Run cargo-deny, cargo-machete, M0 semver checks, and SQLx metadata check
  openspec  Run strict OpenSpec validation
  fuzz      Build and run bounded nightly ASan fuzzing for spec_parser
  browser   Run optional product browser gate if present (skips honestly if absent)

Environment overrides:
  MONST_CI_FUZZ=1            Include fuzz lane when running "all"
  MONST_CI_BROWSER=1         Include browser lane when running "all"
  MONST_FUZZ_TOOLCHAIN       Nightly toolchain for fuzz lane (default: nightly)
  MONST_FUZZ_TARGET          Fuzz host target triple (default: x86_64-unknown-linux-gnu)
  MONST_FUZZ_SECONDS         Max total fuzz time in seconds (default: 15)
  MONST_BROWSER_GATE_SCRIPT  Optional browser gate script (default: scripts/browser-gate.sh)
  MONST_REQUIRE_BROWSER_GATE Set to 1 to fail instead of skipping when browser gate is absent
EOF
}

run_lint() {
    printf '\n==> Formatting and lints\n'
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo metadata --locked --all-features --format-version 1 | python3 scripts/check-dependency-boundaries.py
}

run_build() {
    printf '\n==> Workspace build and fuzz compile check\n'
    cargo build --locked --workspace --all-targets --all-features
    cargo check --manifest-path fuzz/Cargo.toml --locked --target-dir "${CARGO_TARGET_DIR:-target}"
}

run_test() {
    printf '\n==> Tests, doc tests, and monst-domain line coverage\n'
    cargo nextest run --locked --workspace --all-features
    cargo test --locked --workspace --all-features --doc
    cargo llvm-cov nextest --locked --package monst-domain --all-features --fail-under-lines 80
    python3 -m unittest discover -s tests/ci -v
}

run_policy() {
    printf '\n==> Dependency policy\n'
    cargo deny --locked --all-features check
    cargo machete --skip-target-dir --skip scripts/semver-baseline

    printf '\n==> Public API compatibility against M0\n'
    local package
    for package in monst-proto monst-plugin-host; do
        cargo semver-checks check-release --package "$package" \
            --manifest-path "crates/$package/Cargo.toml" \
            --baseline-root "scripts/semver-baseline/m0/$package"
    done

    printf '\n==> SQLx workspace query metadata\n'
    (
        if [[ -z "${DATABASE_URL:-}" ]]; then
            sqlx_temp_dir="$(mktemp -d)"
            trap 'rm -rf -- "$sqlx_temp_dir"' EXIT
            export DATABASE_URL="sqlite://$sqlx_temp_dir/spec.sqlite"
            cargo sqlx database create
            cargo sqlx migrate run --source crates/monst-store/migrations
        fi
        cargo sqlx prepare --check --workspace --no-dotenv -- --locked --workspace --all-targets --all-features
    )
}

run_openspec() {
    printf '\n==> Strict OpenSpec validation\n'
    openspec validate --all --strict
}

run_fuzz() {
    printf '\n==> Production parser ASan fuzz build and bounded run\n'
    local fuzz_toolchain="${MONST_FUZZ_TOOLCHAIN:-nightly}"
    local fuzz_target="${MONST_FUZZ_TARGET:-x86_64-unknown-linux-gnu}"
    local fuzz_seconds="${MONST_FUZZ_SECONDS:-15}"
    (
        corpus_dir="$(mktemp -d)"
        trap 'rm -rf -- "$corpus_dir"' EXIT

        cargo +"$fuzz_toolchain" fuzz --version
        cargo +"$fuzz_toolchain" fuzz build --fuzz-dir fuzz --target "$fuzz_target" spec_parser
        cargo +"$fuzz_toolchain" fuzz run --fuzz-dir fuzz --target "$fuzz_target" spec_parser \
            "$corpus_dir" fuzz/seeds/spec_parser -- -max_total_time="$fuzz_seconds"
    )
}

run_browser() {
    printf '\n==> Product browser gate\n'
    local browser_script="${MONST_BROWSER_GATE_SCRIPT:-scripts/browser-gate.sh}"
    if [[ -x "$browser_script" ]]; then
        "$browser_script"
    elif [[ -f "$browser_script" ]]; then
        bash "$browser_script"
    elif [[ "${MONST_REQUIRE_BROWSER_GATE:-0}" == "1" ]]; then
        printf 'ERROR: required product browser gate (%s) is missing.\n' "$browser_script" >&2
        return 1
    else
        printf 'SKIPPED: optional product browser gate (%s) is not present in this checkout.\n' "$browser_script"
    fi
}

run_all() {
    run_lint
    run_build
    run_test
    run_policy
    run_openspec
    if [[ "${MONST_CI_FUZZ:-0}" == "1" ]]; then
        run_fuzz
    fi
    if [[ "${MONST_CI_BROWSER:-0}" == "1" ]]; then
        run_browser
    fi
}

if [[ $# -gt 1 ]]; then
    usage >&2
    exit 2
fi

lane="${1:-all}"
case "$lane" in
    -h|--help)
        usage
        ;;
    all)
        run_all
        ;;
    lint)
        run_lint
        ;;
    build)
        run_build
        ;;
    test)
        run_test
        ;;
    policy)
        run_policy
        ;;
    openspec)
        run_openspec
        ;;
    fuzz)
        run_fuzz
        ;;
    browser)
        run_browser
        ;;
    *)
        printf 'Unknown CI gate lane: %s\n\n' "$lane" >&2
        usage >&2
        exit 2
        ;;
esac
