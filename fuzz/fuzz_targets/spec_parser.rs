#![no_main]
#![forbid(unsafe_code)]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use monst_store::parse_documents;

const EPIC: &[u8] = include_bytes!("../../specs/E1-spec-graph-core/spec.md");

fuzz_target!(|bytes: &[u8]| {
    let epic_path = Path::new("specs/E1-spec-graph-core/spec.md");
    let tech_path = Path::new("specs/E1-spec-graph-core/TS1-fuzz.md");
    for documents in [
        vec![(epic_path, bytes)],
        vec![(epic_path, EPIC), (tech_path, bytes)],
    ] {
        if let Ok(graph) = parse_documents(documents) {
            for node in graph.nodes() {
                assert_eq!(graph.get(&node.id), Some(node));
                assert_eq!(graph.by_handle(&node.handle), Some(node));
                assert_eq!(node.kind, node.handle.kind());
                assert_eq!(
                    node.parent_id
                        .as_ref()
                        .and_then(|id| graph.get(id))
                        .map(|parent| parent.handle.clone()),
                    node.handle.parent()
                );
            }
        }
    }
});
