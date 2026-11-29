#![no_main]
#![forbid(unsafe_code)]

use std::{path::Path, sync::LazyLock};

use libfuzzer_sys::fuzz_target;
use monst_trace::{GitRepository, SpecId};

static REPO: LazyLock<GitRepository> = LazyLock::new(|| {
    GitRepository::open(Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("run the trailer fuzzer from a Monst checkout")
});

fn resolve(value: &str) -> Option<SpecId> {
    let id = match value {
        "E2.TS1.T1" => "01M8HGQKDHV18Z6J0ERZYAVK7J",
        "E2.TS1.T1.AC2" => "01M8HGQKDHFDXY76GW6JCX0P02",
        _ => return None,
    };
    id.parse().ok()
}

fuzz_target!(|bytes: &[u8]| {
    if let Ok(report) = REPO.validate_message(bytes, resolve) {
        if report.problems.is_empty() {
            assert!(!report.trailers.is_empty());
        }
        for trailer in report.trailers {
            assert_eq!(resolve(&trailer.handle), Some(trailer.spec_id));
        }
    }
});
