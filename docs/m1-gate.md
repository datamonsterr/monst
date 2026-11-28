# M1 spec graph gate

Verified on 2026-11-28 UTC at revision
`58d6551958b6d4007e446417a32373927c7c8aa9`. The working tree was clean at
the start of verification.

## Workspace checks

Run `./scripts/ci.sh` from the repository root. It exited with status 0.
Formatting, Clippy, the crate dependency boundary, dependency policy,
unused-dependency checks, both M0 semver baselines, and SQLx query metadata
all passed. Selected output follows.

```text
21 tests run: 21 passed, 0 skipped
4 tests run: 4 passed, 0 skipped
advisories ok, bans ok, licenses ok, sources ok
Applied 20261128000000/migrate spec graph
```

The four domain tests covered 216 of 216 instrumented lines, above the
required 80%. Each semver baseline reported 202 passing checks and 58 skipped
checks, with no version change required.

## Queries on the Monst checkout

A new temporary directory supplied an empty index and a separate CLI build.
Run the following from the repository root.

```bash
run_dir="$(mktemp -d)"
git rev-parse HEAD
test -z "$(git status --porcelain)"
export CARGO_TARGET_DIR="$run_dir/target"
cargo build --locked --quiet -p monst-cli
monst="$CARGO_TARGET_DIR/debug/monst"
"$monst" spec --database "$run_dir/spec.sqlite" list > "$run_dir/list.txt"
wc -l < "$run_dir/list.txt"
rg -c '^E[0-9]+ \[epic\]' "$run_dir/list.txt"
rg -F -e 'E1 [epic]' -e 'E2 [epic]' -e 'E1.TS1.T1.AC1 [criterion]' -e 'E2.TS1.T1.AC1 [criterion]' "$run_dir/list.txt"
"$monst" spec --database "$run_dir/spec.sqlite" show E1.TS1.T2.AC2 > "$run_dir/by-handle.txt"
"$monst" spec --database "$run_dir/spec.sqlite" show 01M8HGQKDHHZGXSD8FD561BNE3 > "$run_dir/by-id.txt"
cmp "$run_dir/by-handle.txt" "$run_dir/by-id.txt"
cat "$run_dir/by-id.txt"
"$monst" spec --database "$run_dir/spec.sqlite" search 'ordinary Markdown prose'
```

The list contained 254 nodes across 11 epics, including the following
entries.

```text
E1 [epic] Spec graph core
      E1.TS1.T1.AC1 [criterion] Read the repository format
E2 [epic] Trace and spec search
      E2.TS1.T1.AC1 [criterion] Validate the trailer block
```

Both identities produced byte-identical detail, including the authored
criterion body. The result began with the following fields.

```text
E1.TS1.T2.AC2 Read headings in Markdown context
ID 01M8HGQKDHHZGXSD8FD561BNE3
Kind criterion
Status draft
Source specs/E1-spec-graph-core/TS1-markdown-graph.md
Parent E1.TS1.T2 (01M8HGQKDHM8272KD2N53EHCAP)
```

The search returned one hit.

```text
E1.TS1.T2.AC2	Read headings in Markdown context	specs/E1-spec-graph-core/TS1-markdown-graph.md
```

## Production parser fuzzing

Use `cargo-fuzz` on a supported nightly with AddressSanitizer. The seed
corpus includes real epic and tech documents, malformed metadata, and a
criterion under the wrong task. The target passes arbitrary bytes through
the production decoder and checks identity and parent invariants for
successful parses. Use a fresh corpus directory to keep generated inputs
out of the checked-in seeds.

```bash
rustc +nightly --version
cargo fuzz --version
corpus="$(mktemp -d)"
cargo +nightly fuzz run --target x86_64-unknown-linux-gnu spec_parser "$corpus" fuzz/seeds/spec_parser -- -max_total_time=65
```

The run used `rustc 1.102.0-nightly (c82ce1563 2026-11-27)` and
`cargo-fuzz 0.13.2`. It loaded four seeds and exited with status 0, with no
crash, panic, or sanitizer finding. LibFuzzer reported the following result.

```text
Done 31932 runs in 66 second(s)
```
