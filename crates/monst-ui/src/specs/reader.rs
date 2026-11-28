use std::{
    path::{Component, Path, PathBuf},
    rc::Rc,
};

use dioxus::prelude::*;
use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, html};

use super::{
    Catalog, Evidence, Node, Tab,
    evidence::{Files, Timeline},
    short_id,
    tree::NodeRow,
};

#[component]
pub(super) fn Reader(catalog: Rc<Catalog>, id: String, tab: Tab, evidence: Evidence) -> Element {
    let Some(node) = catalog.node(&id) else {
        return rsx! {};
    };
    let base = catalog.specs_href();
    let href = catalog.spec_href(&id);
    let links_href = format!("{href}/links");
    let timeline_href = format!("{href}/timeline");
    rsx! {
        article { class: "screen-content spec-reader",
            a { class: "back-link handset-back", href: "{base}", "← Spec tree" }
            nav { class: "breadcrumb", aria_label: "Breadcrumb",
                ol {
                    li { a { href: "{base}", "Specs" } }
                    for parent in catalog.ancestry(node) {
                        li { key: "{parent.id}", a { title: "{parent.title}", href: catalog.spec_href(&parent.id), "{parent.handle}" } }
                    }
                    li { aria_current: "page", "{node.handle}" }
                }
            }
            header { class: "reader-header",
                p { class: "eyebrow", "{node.kind.label()}" }
                h1 { "{node.title}" }
                div { class: "reader-meta",
                    code { "{node.handle}" }
                    span { class: "node-status", "{node.status}" }
                }
            }
            nav { class: "reader-tabs", aria_label: "Spec detail views",
                a { href: "{href}", aria_current: current(tab == Tab::Overview), "Overview" }
                a { href: "{links_href}", aria_current: current(tab == Tab::Links), "Links" }
                a { href: "{timeline_href}", aria_current: current(tab == Tab::Timeline), "Timeline" }
            }
            match tab {
                Tab::Overview => rsx! { Overview { catalog: catalog.clone(), node: node.clone(), evidence } },
                Tab::Links => rsx! { Files { files: evidence.files, commits: evidence.commits, timeline_href: timeline_href.clone() } },
                Tab::Timeline => rsx! { Timeline { commits: evidence.commits } },
            }
        }
    }
}

fn current(is_current: bool) -> Option<&'static str> {
    is_current.then_some("page")
}

#[component]
fn Overview(catalog: Rc<Catalog>, node: Node, evidence: Evidence) -> Element {
    let body = render_markdown(&catalog, &node);
    let id = &node.id;
    let href = catalog.spec_href(id);
    let timeline_href = format!("{href}/timeline");
    let children = catalog.children(Some(id)).collect::<Vec<_>>();
    rsx! {
        if !body.trim().is_empty() {
            div { class: "spec-prose", dangerous_inner_html: "{body}" }
        }
        if !children.is_empty() {
            section { class: "reader-section",
                h2 { "Child specs" }
                ul { class: "data-list",
                    for child in children {
                        NodeRow { key: "{child.id}", catalog: catalog.clone(), node: child.clone() }
                    }
                }
            }
        }
        Files { files: evidence.files, commits: evidence.commits, timeline_href }
    }
}

#[component]
pub(super) fn Inspector(catalog: Rc<Catalog>, node: Node, evidence: Evidence) -> Element {
    let href = catalog.spec_href(&node.id);
    rsx! {
        div { class: "inspector-content",
            h2 { "Details" }
            dl { class: "metadata",
                div { dt { "Handle" } dd { code { "{node.handle}" } } }
                div { dt { "Kind" } dd { "{node.kind.label()}" } }
                div { dt { "Status" } dd { "{node.status}" } }
                div { dt { "Stable ID" } dd { code { "{node.id}" } } }
                div { dt { "Source" } dd { code { "{node.path}" } } }
                if let Some(revision) = &catalog.project.revision {
                    div { dt { "Checkout" } dd { code { title: "{revision}", "{short_id(revision)}" } } }
                }
            }
            div { class: "inspector-trace",
                h3 { "Static trace" }
                a { href: "{href}/links", "{evidence.files.len()} linked files", span { aria_hidden: "true", " →" } }
                a { href: "{href}/timeline", "{evidence.commits.len()} linked commits", span { aria_hidden: "true", " →" } }
            }
        }
    }
}

fn render_markdown(catalog: &Catalog, node: &Node) -> String {
    let mut rendered = String::new();
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    html::push_html(
        &mut rendered,
        Parser::new_ext(&node.body, options).filter_map(|event| match event {
            Event::Html(text) | Event::InlineHtml(text) => Some(Event::Text(text)),
            Event::Start(Tag::Image { .. }) | Event::End(pulldown_cmark::TagEnd::Image) => None,
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let destination = link_destination(catalog, node, &dest_url);
                Some(Event::Start(Tag::Link {
                    link_type,
                    dest_url: CowStr::from(destination),
                    title,
                    id,
                }))
            }
            other => Some(other),
        }),
    );
    rendered
}

fn link_destination(catalog: &Catalog, node: &Node, href: &str) -> String {
    let lower = href.to_ascii_lowercase();
    if ["https://", "http://", "mailto:", "#"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return href.to_owned();
    }
    let (source, anchor) = href
        .split_once('#')
        .map_or((href, ""), |(source, anchor)| (source, anchor));
    if href.contains([':', '\\']) || Path::new(source).is_absolute() {
        return "#".to_owned();
    }
    let mut normalized = PathBuf::new();
    let base = Path::new(&node.path)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    for component in base.join(source).components() {
        match component {
            Component::Normal(name) => normalized.push(name),
            Component::CurDir => (),
            Component::ParentDir if normalized.pop() => (),
            _ => return "#".to_owned(),
        }
    }
    let found = catalog.nodes.iter().find(|other| {
        Path::new(&other.path) == normalized
            && matches!(other.kind, super::Kind::Epic | super::Kind::Tech)
    });
    found.map_or_else(
        || "#".to_owned(),
        |target| {
            if anchor.is_empty() {
                catalog.spec_href(&target.id)
            } else if let Some(section) = catalog.nodes.iter().find(|candidate| {
                candidate.path == target.path
                    && anchor.starts_with(&candidate.handle.to_ascii_lowercase().replace('.', ""))
            }) {
                catalog.spec_href(&section.id)
            } else {
                catalog.spec_href(&target.id)
            }
        },
    )
}
