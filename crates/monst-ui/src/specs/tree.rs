use std::rc::Rc;

use dioxus::prelude::*;

use super::{Catalog, Kind, Node, View};

#[component]
pub(super) fn Outline(
    catalog: Rc<Catalog>,
    active: Option<String>,
    show_outline_on_phone: bool,
) -> Element {
    let expanded = active
        .as_deref()
        .and_then(|id| catalog.node(id))
        .map_or_default(|node| {
            let mut ids = catalog
                .ancestry(node)
                .iter()
                .map(|parent| parent.id.clone())
                .collect::<Vec<_>>();
            ids.push(node.id.clone());
            ids
        });
    rsx! {
        div { class: if show_outline_on_phone { "spec-outline show-on-phone" } else { "spec-outline" },
            h2 { "Spec tree" }
            if catalog.nodes.is_empty() {
                p { class: "outline-empty", "No specs indexed." }
            }
            ul { class: "tree-list",
                for node in catalog.children(None) {
                    Branch { key: "{node.id}", catalog: catalog.clone(), id: node.id.clone(), active: active.clone(), expanded: expanded.clone() }
                }
            }
        }
    }
}

#[component]
fn Branch(
    catalog: Rc<Catalog>,
    id: String,
    active: Option<String>,
    expanded: Vec<String>,
) -> Element {
    let Some(node) = catalog.node(&id) else {
        return rsx! {};
    };
    let href = catalog.spec_href(&node.id);
    let current = active.as_deref() == Some(node.id.as_str());
    let link = rsx! {
        a {
            href: "{href}",
            class: "tree-link",
            aria_current: if current { Some("page") } else { None::<&str> },
            span { class: "tree-handle mono", "{node.handle}" }
            span { class: "tree-title", "{node.title}" }
            span { class: "tree-status", "{node.status}" }
            span { class: "visually-hidden", "{node.kind.label()}" }
        }
    };
    rsx! {
        li { class: "tree-node",
            if catalog.children(Some(&id)).next().is_some() {
                details { open: expanded.contains(&id), class: "tree-branch",
                    summary {
                        span { class: "tree-chevron", aria_hidden: "true", "›" }
                        {link}
                    }
                    ul { class: "tree-list",
                        for child in catalog.children(Some(&id)) {
                            Branch { key: "{child.id}", catalog: catalog.clone(), id: child.id.clone(), active: active.clone(), expanded: expanded.clone() }
                        }
                    }
                }
            } else {
                div { class: "tree-leaf",
                    span { class: "tree-point", aria_hidden: "true" }
                    {link}
                }
            }
        }
    }
}

#[component]
pub(super) fn Browse(catalog: Rc<Catalog>, view: View, focus: Option<String>) -> Element {
    let base = catalog.specs_href();
    let graph = view == View::Graph;
    let graph_href = format!("{base}?view=graph");
    let epics = catalog
        .nodes
        .iter()
        .filter(|node| node.kind == Kind::Epic)
        .count();
    let tasks = catalog
        .nodes
        .iter()
        .filter(|node| node.kind == Kind::Task)
        .count();
    let criteria = catalog
        .nodes
        .iter()
        .filter(|node| node.kind == Kind::Criterion)
        .count();
    rsx! {
        section { class: "screen-content browse",
            header { class: "screen-heading",
                div {
                    p { class: "eyebrow", "{catalog.project.name} / Specs" }
                    h1 { "Specs" }
                }
                nav { class: "view-switcher", aria_label: "Spec view",
                    a { href: "{base}", aria_current: (!graph).then_some("page"), "List" }
                    a { href: "{graph_href}", aria_current: graph.then_some("page"), "Graph" }
                }
            }
            dl { class: "spec-counts",
                div { dt { "Epics" } dd { "{epics}" } }
                div { dt { "Tasks" } dd { "{tasks}" } }
                div { dt { "Criteria" } dd { "{criteria}" } }
            }
            if catalog.nodes.is_empty() {
                p { class: "notice", "No specs are indexed for this project." }
            } else if graph {
                GraphView { catalog: catalog.clone(), focus }
            } else {
                section { class: "list-section",
                    h2 { "Epic outline" }
                    ul { class: "data-list",
                        for node in catalog.children(None) {
                            NodeRow { key: "{node.id}", catalog: catalog.clone(), node: node.clone() }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn GraphView(catalog: Rc<Catalog>, focus: Option<String>) -> Element {
    let base = catalog.specs_href();
    let focused = focus.as_deref().and_then(|id| catalog.node(id));
    let relationships = focused.map_or_else(
        || catalog.children(None).collect::<Vec<_>>(),
        |node| catalog.children(Some(&node.id)).collect::<Vec<_>>(),
    );
    let up = focused.map(|node| {
        node.parent_id.as_ref().map_or_else(
            || format!("{base}?view=graph"),
            |parent| format!("{base}?view=graph&focus={parent}"),
        )
    });
    rsx! {
        section { class: "graph-section", aria_label: "Spec graph",
            if let Some(up) = up {
                a { class: "back-link", href: "{up}", "← Up one level" }
            }
            div { class: "graph-canvas",
                div { class: "graph-card graph-root",
                    if let Some(node) = focused {
                        a { href: catalog.spec_href(&node.id), span { class: "mono", "{node.handle}" } strong { "{node.title}" } }
                    } else {
                        strong { "{catalog.project.name}" }
                    }
                }
                if !relationships.is_empty() {
                    ul { class: "graph-branches", aria_label: if focused.is_some() { "Child specs" } else { "Epics" },
                        for node in relationships {
                            li { key: "{node.id}", class: "graph-card",
                                a { href: catalog.spec_href(&node.id),
                                    span { class: "mono", "{node.handle}" }
                                    strong { "{node.title}" }
                                    small { "{node.kind.label()} · {node.status}" }
                                }
                                if catalog.children(Some(&node.id)).next().is_some() {
                                    a {
                                        class: "graph-expand", href: "{base}?view=graph&focus={node.id}",
                                        aria_label: "Expand {node.handle} in graph", "Expand branch →"
                                    }
                                }
                            }
                        }
                    }
                } else {
                    p { class: "notice", "This spec has no child nodes." }
                }
            }
        }
    }
}

#[component]
pub(super) fn NodeRow(catalog: Rc<Catalog>, node: Node) -> Element {
    let href = catalog.spec_href(&node.id);
    rsx! {
        li { class: "data-row",
            a { class: "node-row", href: "{href}",
                span { class: "node-key mono", "{node.handle}" }
                span { class: "node-title", "{node.title}" }
                span { class: "node-status", "{node.status}" }
                span { class: "row-arrow", aria_hidden: "true", "→" }
            }
        }
    }
}

#[component]
pub(super) fn Search(
    catalog: Rc<Catalog>,
    query: String,
    kind: Option<Kind>,
    hits: Vec<String>,
) -> Element {
    let action = format!("/projects/{}/search", catalog.project.id);
    let base = catalog.specs_href();
    rsx! {
        section { class: "screen-content search-screen",
            a { class: "back-link", href: "{base}", "← Specs" }
            h1 { "Search specs" }
            form { class: "search-filters", action: "{action}", method: "get",
                label { "Query", input { name: "q", value: "{query}", r#type: "search" } }
                label { "Kind",
                    select { name: "kind",
                        option { value: "", "All kinds" }
                        for entry in [Kind::Epic, Kind::Tech, Kind::Task, Kind::Criterion] {
                            option { value: entry.key(), selected: kind == Some(entry), "{entry.label()}" }
                        }
                    }
                }
                button { class: "primary-action", r#type: "submit", "Search" }
            }
            if hits.is_empty() {
                p { class: "notice", if query.trim().is_empty() { "Enter a title, handle or term." } else { "No specs match this query." } }
            } else {
                h2 { "{hits.len()} results" }
                ul { class: "data-list",
                    for id in hits {
                        if let Some(node) = catalog.node(&id) {
                            NodeRow { key: "{node.id}", catalog: catalog.clone(), node: node.clone() }
                        }
                    }
                }
            }
        }
    }
}
