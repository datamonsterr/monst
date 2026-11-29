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
    #[props(default)] search_active: bool,
    #[props(default)] inspector_label: Option<String>,
    #[props(default)] mobile_destinations: Vec<NavLink>,
    #[props(default)] drawer_content: Option<Element>,
) -> Element {
    let has_inspector = inspector.is_some();
    let inspector_label = inspector_label.as_deref().unwrap_or("Selection details");
    rsx! {
        a { class: "skip-link", href: "#main", "Skip to content" }
        div {
            class: if has_inspector { "app-shell has-inspector" } else { "app-shell" },
            header { class: if project.is_some() { "app-topbar project-topbar" } else { "app-topbar" },
                div { class: "project-switcher",
                    if project.is_some() {
                        button {
                            class: "sidebar-toggle",
                            r#type: "button",
                            "data-sidebar-toggle": "true",
                            aria_controls: "project-sidebar",
                            aria_expanded: "true",
                            aria_label: "Collapse sidebar",
                            title: "Toggle sidebar (Ctrl+B)",
                            SidebarToggleIcon {}
                        }
                    }
                    a { class: "brand", href: "/", aria_label: "Monst projects",
                        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                            path { d: "M2 18V6l5 5 5-5v12m0 0V6l5 5 5-5v12", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round" }
                        }
                        if project.is_none() { span { "Monst" } }
                    }
                    if let Some(project) = &project {
                        a { class: "project-name", href: "/projects", "{project.name}" }
                    }
                }
                if let Some(project) = &project {
                    if !search_active {
                        ProjectSearch { href: project.search_href.clone(), query: project.query.clone() }
                    }
                    Connection { online: project.online }
                }
            }
            if let Some(project) = &project {
                nav { id: "project-sidebar", class: "project-rail", aria_label: "Project navigation",
                    FeatureDestinations { nav: project.nav.clone() }
                    div { class: "rail-body",
                        {rail.clone()}
                    }
                }
            }
            main { id: "main", tabindex: "-1", class: "workspace-main", {children} }
            if let Some(panel) = inspector {
                aside { id: "context-inspector-panel", class: "context-inspector", aria_label: "{inspector_label}",
                    details { class: "inspector-disclosure", open: true, "data-inspector-disclosure": "true",
                        summary { class: "inspector-disclosure-summary",
                            span { "{inspector_label}" }
                            span { class: "inspector-disclosure-caret", aria_hidden: "true", "▾" }
                        }
                        div { class: "inspector-disclosure-body", {panel} }
                    }
                }
            }
            if let Some(project) = &project {
                MobileNavigation {
                    nav: project.nav.iter().cloned().chain(mobile_destinations).collect(),
                    search_href: project.search_href.clone(),
                    search_active,
                }
                MobileDrawer { online: project.online, content: drawer_content.unwrap_or(rail) }
            }
        }
    }
}

#[component]
fn ProjectSearch(href: String, query: String) -> Element {
    rsx! {
        form { class: "project-search", role: "search", action: "{href}", method: "get",
            label { class: "visually-hidden", r#for: "shell-query", "Search specs" }
            SearchIcon {}
            input { id: "shell-query", name: "q", r#type: "search", value: "{query}", placeholder: "Search specs", autocomplete: "off" }
            kbd { aria_hidden: "true", "/" }
        }
    }
}

#[component]
fn SearchIcon() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            circle { cx: "10.5", cy: "10.5", r: "6", stroke: "currentColor", stroke_width: "1.7" }
            path { d: "m15 15 4 4", stroke: "currentColor", stroke_width: "1.7", stroke_linecap: "round" }
        }
    }
}

#[component]
fn MenuIcon() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            path { d: "M4 7h16M4 12h16M4 17h16", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round" }
        }
    }
}

#[component]
fn Connection(online: bool) -> Element {
    rsx! {
        span {
            class: if online { "connection" } else { "connection is-offline" },
            "data-connection-status": "true",
            span { class: "connection-dot", aria_hidden: "true" }
            span { "data-connection-label": "true",
                if online { "Local daemon" } else { "Daemon unavailable" }
            }
        }
    }
}

#[component]
fn SidebarToggleIcon() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2", stroke: "currentColor", stroke_width: "1.7" }
            path { d: "M9 4v16", stroke: "currentColor", stroke_width: "1.7" }
        }
    }
}

#[component]
fn FeatureIcon(href: String, label: String) -> Element {
    if href.contains("/specs") || label == "Specs" {
        rsx! {
            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                path { d: "M4 6h16M4 12h10M4 18h14", stroke: "currentColor", stroke_width: "1.7", stroke_linecap: "round" }
            }
        }
    } else if href.contains("/work") || label == "Work" {
        rsx! {
            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                path { d: "M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v7A2.5 2.5 0 0 1 17.5 16H9l-5 4V6.5Z", stroke: "currentColor", stroke_width: "1.7", stroke_linejoin: "round" }
            }
        }
    } else if href.contains("/sessions") || label == "Sessions" {
        rsx! {
            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                rect { x: "4", y: "5", width: "16", height: "5", rx: "1.5", stroke: "currentColor", stroke_width: "1.7" }
                rect { x: "4", y: "14", width: "16", height: "5", rx: "1.5", stroke: "currentColor", stroke_width: "1.7" }
            }
        }
    } else if href.contains("/accounts") || label == "Accounts" {
        rsx! {
            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                circle { cx: "9", cy: "12", r: "4", stroke: "currentColor", stroke_width: "1.7" }
                path { d: "M13 12h7m-3 0v3", stroke: "currentColor", stroke_width: "1.7", stroke_linecap: "round" }
            }
        }
    } else {
        rsx! {
            svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
                circle { cx: "12", cy: "12", r: "6", stroke: "currentColor", stroke_width: "1.7" }
            }
        }
    }
}

#[component]
fn FeatureDestinations(nav: Vec<NavLink>) -> Element {
    rsx! {
        ul { class: "feature-nav",
            for link in nav {
                li { key: "{link.href}",
                    a {
                        class: "feature-nav-link",
                        href: "{link.href}",
                        title: "{link.label}",
                        aria_current: link.active.then_some("page"),
                        span { class: "feature-nav-icon", aria_hidden: "true",
                            FeatureIcon { href: link.href.clone(), label: link.label.clone() }
                        }
                        span { class: "feature-nav-label", "{link.label}" }
                    }
                }
            }
        }
    }
}

#[component]
fn MobileNavigation(nav: Vec<NavLink>, search_href: String, search_active: bool) -> Element {
    rsx! {
        nav { class: "mobile-nav", aria_label: "Views",
            for link in nav.iter().filter(|link| link.href != search_href) {
                a { key: "{link.href}", href: "{link.href}", aria_current: link.active.then_some("page"),
                    FeatureIcon { href: link.href.clone(), label: link.label.clone() }
                    span { "{link.label}" }
                }
            }
            a { href: "{search_href}", aria_current: search_active.then_some("page"),
                SearchIcon {}
                span { "Search" }
            }
            button {
                r#type: "button",
                "data-project-menu-open": "true",
                aria_haspopup: "dialog",
                aria_controls: "project-menu",
                aria_expanded: "false",
                MenuIcon {}
                span { "Menu" }
            }
        }
    }
}

#[component]
fn MobileDrawer(online: bool, content: Element) -> Element {
    rsx! {
        dialog { id: "project-menu", class: "project-menu", aria_labelledby: "project-menu-title",
            header { class: "project-menu-header",
                h2 { id: "project-menu-title", "Project menu" }
                form { method: "dialog",
                    button { r#type: "submit", autofocus: true, aria_label: "Close menu", "Close" }
                }
            }
            nav { class: "project-menu-body", aria_label: "Project navigation",
                div { class: "project-menu-context",
                    a { href: "/projects", "All projects" }
                    Connection { online }
                }
                {content}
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
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">{escaped_title}<link rel=\"stylesheet\" href=\"{SHELL_STYLESHEET_PATH}\">{styles}<script src=\"{SHELL_SCRIPT_PATH}\" defer></script></head><body>{content}</body></html>"
    )
}
