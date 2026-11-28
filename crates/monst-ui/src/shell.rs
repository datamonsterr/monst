//! Shared project shell for native browser navigation.

use dioxus::prelude::*;

pub const SHELL_STYLESHEET_PATH: &str = "/assets/shell.css";
pub const SHELL_SCRIPT_PATH: &str = "/assets/shell.js";

#[must_use]
pub fn shell_stylesheet() -> &'static str {
    include_str!("../assets/shell.css")
}

#[must_use]
pub fn shell_script() -> &'static str {
    include_str!("../assets/shell.js")
}

/// A project-level destination. Keep a single active link per navigation group.
#[derive(Clone, PartialEq)]
pub struct NavLink {
    pub label: String,
    pub href: String,
    pub active: bool,
}

/// Project name, routes, and connection state displayed by the shell.
#[derive(Clone, PartialEq)]
pub struct ShellProject {
    pub name: String,
    pub search_href: String,
    pub query: String,
    pub online: bool,
    pub nav: Vec<NavLink>,
}

/// Build the common navigation, content, and optional inspector landmarks.
#[component]
pub fn PageShell(
    project: Option<ShellProject>,
    rail: Element,
    children: Element,
    #[props(default)] inspector: Option<Element>,
) -> Element {
    let has_inspector = inspector.is_some();
    rsx! {
        a { class: "skip-link", href: "#main", "Skip to content" }
        div {
            class: if has_inspector { "app-shell has-inspector" } else { "app-shell" },
            header { class: "app-topbar",
                div { class: "project-switcher",
                    a { class: "brand", href: "/", aria_label: "Monst projects",
                        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                            path { d: "M2 18V6l5 5 5-5v12m0 0V6l5 5 5-5v12", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round" }
                        }
                        span { "Monst" }
                    }
                    if let Some(project) = &project {
                        span { class: "project-slash", aria_hidden: "true", "/" }
                        a { class: "project-name", href: "/projects", "{project.name}" }
                    }
                }
                if let Some(project) = &project {
                    form { class: "project-search", role: "search", action: "{project.search_href}", method: "get",
                        label { class: "visually-hidden", r#for: "shell-query", "Search specs" }
                        svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                            circle { cx: "10.5", cy: "10.5", r: "6", stroke: "currentColor", stroke_width: "1.7" }
                            path { d: "m15 15 4 4", stroke: "currentColor", stroke_width: "1.7", stroke_linecap: "round" }
                        }
                        input { id: "shell-query", name: "q", r#type: "search", value: "{project.query}", placeholder: "Search specs", autocomplete: "off" }
                        kbd { aria_hidden: "true", "/" }
                    }
                    span {
                        class: if project.online { "connection" } else { "connection is-offline" },
                        span { class: "connection-dot", aria_hidden: "true" }
                        if project.online { "Local daemon" } else { "Daemon unavailable" }
                    }
                }
            }
            if let Some(project) = &project {
                nav { class: "project-rail", aria_label: "Project navigation",
                    ul { class: "project-nav",
                        for link in &project.nav {
                            li { key: "{link.href}",
                                a {
                                    href: "{link.href}",
                                    aria_current: if link.active { Some("page") } else { None::<&str> },
                                    "{link.label}"
                                }
                            }
                        }
                    }
                    {rail}
                }
            }
            main { id: "main", tabindex: "-1", class: "workspace-main", {children} }
            if let Some(panel) = inspector {
                aside { class: "context-inspector", aria_label: "Spec details", {panel} }
            }
        }
    }
}

/// Serve a stand-alone accessibility-first HTML document.
#[must_use]
pub fn render_document(title: &str, screen: Element) -> String {
    render_document_with_styles(title, &[], screen)
}

/// Serve an HTML document with additional local screen stylesheets.
#[must_use]
pub fn render_document_with_styles(title: &str, style_paths: &[&str], screen: Element) -> String {
    let styles = dioxus_ssr::render_element(rsx! {
        for path in style_paths {
            link { rel: "stylesheet", href: "{path}" }
        }
    });
    let escaped_title = dioxus_ssr::render_element(rsx! { title { "{title}" } });
    let content = dioxus_ssr::render_element(screen);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">{escaped_title}<link rel=\"stylesheet\" href=\"{SHELL_STYLESHEET_PATH}\">{styles}<script src=\"{SHELL_SCRIPT_PATH}\" defer></script></head><body>{content}</body></html>"
    )
}
