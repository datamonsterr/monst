#![cfg(test)]

use monst_domain::spec::SpecGraph;
use monst_proto::spec::{SpecHandle, SpecId, SpecNode, SpecStatus};
use proptest::prelude::*;

fn id(serial: u32) -> SpecId {
    format!("{serial:026}").parse().unwrap()
}

fn node(handle: &str, serial: u32, parent: Option<u32>) -> SpecNode {
    let handle: SpecHandle = handle.parse().unwrap();
    let path = if parent.is_some() {
        "specs/E1-fixture/TS1-fixture.md"
    } else {
        "specs/E1-fixture/spec.md"
    };
    SpecNode {
        id: id(serial),
        kind: handle.kind(),
        handle,
        status: SpecStatus::draft(),
        title: "Title".into(),
        body: String::new(),
        path: path.into(),
        parent_id: parent.map(id),
    }
}

proptest! {
    #[test]
    fn input_order_does_not_change_hierarchy_or_stable_id_lookup(
        task_priorities in prop::collection::btree_map(1u16..1000, any::<u32>(), 1..20),
    ) {
        let mut nodes = vec![(0, node("E1", 1, None)), (u32::MAX, node("E1.TS1", 2, Some(1)))];
        let mut expected = vec!["E1".to_owned(), "E1.TS1".to_owned()];
        for (task, priority) in task_priorities {
            let task_id = u32::from(task) * 2 + 10;
            let handle = format!("E1.TS1.T{task}");
            let criterion = format!("{handle}.AC1");
            nodes.push((priority, node(&handle, task_id, Some(2))));
            nodes.push((u32::MAX - priority, node(&criterion, task_id + 1, Some(task_id))));
            expected.extend([handle, criterion]);
        }
        nodes.sort_by_key(|(priority, _)| *priority);
        let graph = SpecGraph::new(nodes.into_iter().map(|(_, node)| node)).unwrap();
        prop_assert_eq!(
            graph.nodes().map(|node| node.handle.as_str()).collect::<Vec<_>>(),
            expected
        );
        for node in graph.nodes() {
            prop_assert_eq!(graph.get(&node.id), Some(node));
            let parent_handle = node.parent_id.as_ref().and_then(|id| graph.get(id)).map(|parent| parent.handle.clone());
            prop_assert_eq!(parent_handle, node.handle.parent());
        }
    }
}
