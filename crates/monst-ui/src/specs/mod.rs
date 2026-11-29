//! Spec viewer data and renderers. The daemon maps its graph and trace adapters to this view.

mod evidence;
mod reader;
mod tree;

use std::{collections::BTreeMap, rc::Rc};

use dioxus::prelude::*;
use monst_proto::sessions::SessionRun;

use crate::shell::{NavLink, PageShell, ShellProject, render_document_with_styles};
use crate::work;

pub const STYLESHEET_PATH: &str = "/assets/specs.css";

#[must_use]
pub fn stylesheet() -> &'static str {
    include_str!("../../assets/specs.css")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Kind {
    Epic,
    Tech,
    Task,
    Criterion,
}

impl Kind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Epic => "Epic",
            Self::Tech => "Technical spec",
            Self::Task => "Task",
            Self::Criterion => "Criterion",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Epic => "epic",
            Self::Tech => "tech",
            Self::Task => "task",
            Self::Criterion => "criterion",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub handle: String,
    pub kind: Kind,
    pub status: String,
    pub title: String,
    pub body: String,
    pub path: String,
    pub parent_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attribution {
    pub source: String,
    pub revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SymbolLink {
    pub name: String,
    pub kind: String,
    pub start_line: usize,
    pub end_line: usize,
    pub attribution: Attribution,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileLink {
    pub path: String,
    pub sources: Vec<Attribution>,
    pub symbols: Vec<SymbolLink>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommitLink {
    pub id: String,
    pub summary: String,
    pub timestamp: String,
    pub attribution: Attribution,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evidence {
    pub files: Vec<FileLink>,
    pub commits: Vec<CommitLink>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub revision: Option<String>,
    pub work_available: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Tab {
    Overview,
    Links,
    Timeline,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum View {
    List,
    Graph,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Screen {
    Browse {
        view: View,
        focus: Option<String>,
    },
    Detail {
        id: String,
        tab: Tab,
        evidence: Evidence,
    },
    Search {
        query: String,
        kind: Option<Kind>,
        hits: Vec<String>,
    },
    Error {
        title: String,
        message: String,
    },
}

#[derive(PartialEq)]
struct Catalog {
    project: Project,
    nodes: Vec<Node>,
    by_id: BTreeMap<String, usize>,
    children: BTreeMap<Option<String>, Vec<usize>>,
}

impl Catalog {
    fn new(project: Project, mut nodes: Vec<Node>) -> Self {
        nodes.sort_by(|left, right| {
            left.handle
                .split('.')
                .map(|part| (part.len(), part))
                .cmp(right.handle.split('.').map(|part| (part.len(), part)))
        });
        let mut by_id = BTreeMap::new();
        let mut children = BTreeMap::<_, Vec<_>>::new();
        for (index, node) in nodes.iter().enumerate() {
            by_id.insert(node.id.clone(), index);
            children
                .entry(node.parent_id.clone())
                .or_default()
                .push(index);
        }
        Self {
            project,
            nodes,
            by_id,
            children,
        }
    }

    fn node(&self, id: &str) -> Option<&Node> {
        self.by_id.get(id).map(|&index| &self.nodes[index])
    }

    fn children(&self, id: Option<&str>) -> impl Iterator<Item = &Node> {
        self.children
            .get(&id.map(str::to_owned))
            .into_iter()
            .flatten()
            .map(|&index| &self.nodes[index])
    }

    fn ancestry(&self, node: &Node) -> Vec<&Node> {
        let mut ancestors = Vec::<&Node>::new();
        let mut next = node.parent_id.as_deref();
        while let Some(parent) = next.and_then(|id| self.node(id)) {
            if parent.id == node.id || ancestors.iter().any(|ancestor| ancestor.id == parent.id) {
                break;
            }
            ancestors.push(parent);
            next = parent.parent_id.as_deref();
        }
        ancestors.reverse();
        ancestors
    }

    fn specs_href(&self) -> String {
        format!("/projects/{}/specs", self.project.id)
    }

    fn spec_href(&self, id: &str) -> String {
        format!("{}/{id}", self.specs_href())
    }
}

/// Render the project entry surface for a locally attached worktree.
#[must_use]
pub fn render_projects(project: &Project, count: usize) -> String {
    let href = format!("/projects/{}/specs", project.id);
    let name = project.name.clone();
    let revision = project.revision.as_deref().map(short_id).map(str::to_owned);
    render_document_with_styles(
        "Projects · Monst",
        &[STYLESHEET_PATH],
        rsx! {
            PageShell {
                project: None,
                rail: rsx! {},
                section { class: "project-entry",
                    h1 { "Projects" }
                    div { class: "project-card",
                        div {
                            h2 { "{name}" }
                            p { "{count} indexed spec nodes" }
                            if let Some(revision) = revision {
                                p { class: "mono", "HEAD {revision}" }
                            }
                        }
                        a { class: "primary-action", href: "{href}", "Browse specs", span { aria_hidden: "true", " →" } }
                    }
                }
            }
        },
    )
}

/// Render a shareable read-only view from the supplied graph and evidence.
#[must_use]
pub fn render(project: Project, nodes: Vec<Node>, screen: Screen) -> String {
    render_with_session_navigation(project, nodes, screen, None)
}

/// Render the spec workspace with the current project's runs in the handset drawer.
#[must_use]
pub fn render_with_session_navigation(
    project: Project,
    nodes: Vec<Node>,
    screen: Screen,
    runs: Option<Vec<SessionRun>>,
) -> String {
    let catalog = Rc::new(Catalog::new(project, nodes));
    let title = match &screen {
        Screen::Detail { id, .. } => catalog
            .node(id)
            .map_or("Spec unavailable", |node| &node.title),
        Screen::Search { .. } => "Search specs",
        Screen::Browse { .. } => "Specs",
        Screen::Error { title, .. } => title,
    };
    let mut stylesheets = vec![STYLESHEET_PATH];
    if runs.is_some() {
        stylesheets.push(work::STYLESHEET_PATH);
    }
    render_document_with_styles(
        &format!("{title} · Monst"),
        &stylesheets,
        rsx! {
            Workspace { catalog, screen, runs }
        },
    )
}

#[component]
fn Workspace(catalog: Rc<Catalog>, screen: Screen, runs: Option<Vec<SessionRun>>) -> Element {
    let base = catalog.specs_href();
    let search_href = format!("/projects/{}/search", catalog.project.id);
    let (active, query) = match &screen {
        Screen::Detail { id, .. } => (Some(id.clone()), String::new()),
        Screen::Browse { focus, .. } => (focus.clone(), String::new()),
        Screen::Search { query, .. } => (None, query.clone()),
        Screen::Error { .. } => (None, String::new()),
    };
    let search_active = matches!(screen, Screen::Search { .. });
    let mut nav = vec![NavLink {
        label: "Specs".to_owned(),
        href: base.clone(),
        active: !search_active,
    }];
    let mobile_destinations = if catalog.project.work_available {
        let [work, sessions, accounts] = work::destinations(&catalog.project.id, None);
        nav.push(work);
        vec![sessions, accounts]
    } else {
        Vec::new()
    };
    let status = ShellProject {
        name: catalog.project.name.clone(),
        search_href,
        query,
        online: true,
        nav,
    };
    let inspector = match &screen {
        Screen::Detail { id, evidence, .. } => catalog.node(id).map(|node| {
            rsx! { reader::Inspector { node: node.clone(), evidence: evidence.clone(), catalog: catalog.clone() } }
        }),
        _ => None,
    };
    let outline = rsx! { tree::Outline { catalog: catalog.clone(), active } };
    let drawer_content = runs.as_ref().map(|runs| {
        rsx! {
            {work::project_sessions(&catalog.project.name, &catalog.project.id, runs, None, None)}
            {outline.clone()}
        }
    });
    rsx! {
        PageShell {
            project: Some(status),
            rail: outline,
            mobile_destinations,
            drawer_content,
            search_active,
            inspector,
            match screen {
                Screen::Browse { view, focus } => rsx! { tree::Browse { catalog, view, focus } },
                Screen::Detail { id, tab, evidence } => rsx! { reader::Reader { catalog, id, tab, evidence } },
                Screen::Search { query, kind, hits } => rsx! { tree::Search { catalog, query, kind, hits } },
                Screen::Error { title, message } => rsx! { ScreenError { base, title, message } },
            }
        }
    }
}

#[component]
fn ScreenError(base: String, title: String, message: String) -> Element {
    rsx! {
        section { class: "screen-content",
            a { class: "back-link", href: "{base}", "← Specs" }
            h1 { "{title}" }
            p { class: "notice is-error", role: "alert", "{message}" }
        }
    }
}

fn short_id(value: &str) -> &str {
    value.get(..8).unwrap_or(value)
}
