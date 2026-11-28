use dioxus::prelude::*;

use super::{Attribution, CommitLink, FileLink, short_id};

#[component]
pub(super) fn Files(
    files: Vec<FileLink>,
    commits: Vec<CommitLink>,
    timeline_href: String,
) -> Element {
    rsx! {
        section { class: "reader-section", id: "linked-files",
            h2 { "Linked files" }
            if files.is_empty() {
                p { class: "notice", "No static file links for this spec." }
            } else {
                ul { class: "evidence-list",
                    for file in files {
                        li { key: "{file.path}", class: "evidence-record",
                            code { class: "file-path", "{file.path}" }
                            ul { class: "attribution-list", aria_label: "File attribution",
                                for source in file.sources {
                                    AttributionRow { source }
                                }
                            }
                            if !file.symbols.is_empty() {
                                details { class: "symbol-details",
                                    summary { "Symbols ({file.symbols.len()})" }
                                    ul {
                                        for item in file.symbols {
                                            li {
                                                code { "{item.name}" }
                                                span { " · {item.kind}, lines {item.start_line}–{item.end_line}" }
                                                span { class: "attribution-tag", "{item.attribution.source}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        section { class: "reader-section", id: "linked-commits",
            div { class: "section-heading",
                h2 { "Linked commits" }
                if !commits.is_empty() {
                    a { href: "{timeline_href}", "Open timeline →" }
                }
            }
            if commits.is_empty() {
                p { class: "notice", "No static commit links for this spec." }
            } else {
                ul { class: "evidence-list",
                    for commit in commits {
                        li { key: "{commit.id}", class: "evidence-record",
                            a { class: "commit-summary", href: "{timeline_href}#event-{commit.id}", "{commit.summary}" }
                            div { class: "commit-metadata",
                                code { title: "{commit.id}", "{short_id(&commit.id)}" }
                                span { class: "attribution-tag", "{commit.attribution.source}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn AttributionRow(source: Attribution) -> Element {
    rsx! {
        li {
            span { class: "attribution-tag", "{source.source}" }
            if let Some(revision) = source.revision {
                code { title: "{revision}", "{short_id(&revision)}" }
            }
        }
    }
}

#[component]
pub(super) fn Timeline(commits: Vec<CommitLink>) -> Element {
    rsx! {
        section { class: "reader-section timeline-section",
            h2 { "Delivery timeline" }
            if commits.is_empty() {
                p { class: "notice", "No timeline events for this spec." }
            } else {
                ol { class: "timeline",
                    for commit in commits {
                        li { key: "{commit.id}", id: "event-{commit.id}",
                            span { class: "timeline-marker", aria_hidden: "true" }
                            article { class: "timeline-event",
                                time { datetime: "{commit.timestamp}", "{commit.timestamp}" }
                                h3 { "{commit.summary}" }
                                code { "{commit.id}" }
                                span { class: "attribution-tag", "{commit.attribution.source}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
