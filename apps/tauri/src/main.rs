use std::{borrow::Cow, collections::BTreeMap};

use dioxus::{dioxus_core::spawn_forever, prelude::*};
use serde_json::{Value, json};
use wasm_bindgen::{JsValue, closure::Closure, prelude::wasm_bindgen};

#[wasm_bindgen(module = "/web/bridge.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
    fn preview() -> bool;
    fn id() -> String;
    #[wasm_bindgen(js_name = rememberScroll)]
    fn remember_scroll() -> f64;
    #[wasm_bindgen(js_name = restoreScroll)]
    fn restore_scroll(y: f64, focus: &str);
    #[wasm_bindgen(catch, js_name = qrPixels)]
    async fn qr_pixels() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = onRemoteLink)]
    fn on_remote_link(callback: &Closure<dyn FnMut()>);
    #[wasm_bindgen(js_name = displayTime)]
    fn display_time(seconds: f64) -> String;
    #[wasm_bindgen(js_name = isWideViewport)]
    fn is_wide_viewport() -> bool;
    #[wasm_bindgen(js_name = onDesktopViewport)]
    fn on_desktop_viewport(callback: &Closure<dyn FnMut()>);
}

#[derive(Default)]
struct Model {
    daemon: String,
    device: String,
    role: String,
    projects: Value,
    selected: String,
    snapshot: Value,
    detail: Value,
    devices: Value,
    prefs: bool,
    biometric: bool,
    biometric_enabled: bool,
    locked: bool,
    online: bool,
    runtime_offline: bool,
    loading: bool,
    message: String,
    page: Page,
    filter: String,
    graph: bool,
    drawer_open: bool,
    sidebar_collapsed: bool,
    project_collapsed: bool,
    detail_return: Option<(f64, String)>,
    review_drafts: BTreeMap<(String, String), String>,
    confirmation: Value,
    pending: Value,
    can_retry: bool,
    invitation: Value,
    preview: bool,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Page {
    #[default]
    Work,
    Review,
    Devices,
}

fn main() {
    dioxus::launch(App);
}

#[allow(non_snake_case)]
fn App() -> Element {
    let mut model = use_signal(Model::default);
    let receive_link = use_callback(move |()| {
        spawn(approve_link(model));
    });
    let dismiss_drawer = use_callback(move |()| {
        if model.read().drawer_open {
            let heading = if model.read().detail.is_null() {
                "workspace-heading"
            } else {
                "detail-heading"
            };
            model.write().drawer_open = false;
            restore_scroll(remember_scroll(), heading);
        }
    });
    use_future(move || async move {
        model.write().preview = preview();
        restore(model).await;
        let listener = Closure::<dyn FnMut()>::new(move || receive_link.call(()));
        on_remote_link(&listener);
        listener.forget();
        let listener = Closure::<dyn FnMut()>::new(move || dismiss_drawer.call(()));
        on_desktop_viewport(&listener);
        listener.forget();
        approve_link(model).await;
    });

    let data = model.read();
    let paired = !data.daemon.is_empty();
    let show_sidebar = paired && !data.locked;
    let show_detail = show_sidebar && !data.detail.is_null() && data.page != Page::Devices;
    let title = match data.page {
        Page::Work => "Live work",
        Page::Review => "Needs review",
        Page::Devices => "Devices",
    };
    let confirmed = data.snapshot["confirmed_at"].as_f64().map(display_time);
    let connection = connection_label(&data, paired);

    let mut shell_classes = String::from("app-shell");
    if paired {
        shell_classes.push_str(" paired");
    }
    if show_sidebar {
        shell_classes.push_str(" workspace-ready");
    }
    if show_sidebar && data.sidebar_collapsed {
        shell_classes.push_str(" sidebar-collapsed");
    }
    if show_detail {
        shell_classes.push_str(" has-detail");
    }

    rsx! {
        a { class: "skip", href: "#main-content", inert: data.drawer_open.then_some(""), "Skip to content" }
        div { class: "{shell_classes}",
            header { class: "app-topbar", inert: data.drawer_open.then_some(""),
                div { class: "topbar-left",
                    span { class: "brand",
                        MonstMark {}
                        span { "Monst" }
                    }
                    if show_sidebar {
                        div { class: "topbar-project",
                            ProjectPicker { model, id_suffix: "topbar" }
                        }
                    }
                }
                div { class: "topbar-right",
                    span {
                        class: if data.online { "connection is-live" } else { "connection" },
                        role: "status",
                        "{connection}"
                    }
                    if show_sidebar {
                        RefreshButton { model }
                    }
                }
            }
            if show_sidebar {
                FeatureSidebar { model }
            }
            main { id: "main-content", class: "workspace-main", inert: data.drawer_open.then_some(""),
                if !data.message.is_empty() {
                    div { class: "notice", role: "status", "{data.message}" }
                }
                if data.locked {
                    section { class: "entry",
                        h1 { "Unlock Monst" }
                        button { class: "primary", onclick: move |_| { spawn(async move {
                            match call("remote_unlock", json!({})).await {
                                Ok(_) => { restore(model).await; approve_link(model).await; }
                                Err(error) => fail(model, error),
                            }
                        }); }, "Unlock with biometrics" }
                    }
                } else if !paired {
                    PairDevice { model }
                } else if show_detail {
                    div { class: "activity-column detail-column",
                        if !data.online && !data.loading {
                            p { class: "offline-banner", role: "status", "{connection} — cached view is read-only until reconnected." }
                        }
                        Detail { model, confirmed: confirmed.clone() }
                    }
                } else {
                    div {
                        class: if data.graph && data.page == Page::Work {
                            "activity-column is-wide"
                        } else {
                            "activity-column"
                        },
                        header { class: "workspace-header",
                            div { class: "workspace-title-group",
                                h1 { id: "workspace-heading", tabindex: "-1", "{title}" }
                                if let Some(project_label) = non_empty_str(&data.snapshot, "project_label") {
                                    span {
                                        class: if data.page == Page::Review { "workspace-scope" } else { "workspace-scope desktop-workspace-scope" },
                                        "{project_label}"
                                    }
                                }
                            }
                            if data.page != Page::Devices {
                                if let Some(confirmed) = &confirmed {
                                    p { class: "confirmed", "Last confirmed {confirmed}" }
                                }
                            }
                        }
                        if !data.online && !data.loading {
                            p {
                                class: if data.message.is_empty() { "offline-banner" } else { "offline-banner handset-status" },
                                role: "status",
                                "{connection} — cached view is read-only until reconnected."
                            }
                        }
                        if !data.pending.is_null() {
                            PendingBanner { model }
                        }
                        match data.page {
                            Page::Devices => rsx! { Devices { model } },
                            Page::Review => rsx! { Work { model } },
                            Page::Work => rsx! { ProjectGroups { model } },
                        }
                    }
                }
            }
            if show_detail {
                DetailInspector { model, confirmed: confirmed.clone(), connection: connection.to_owned() }
            }
            if show_sidebar {
                HandsetNavigation { model }
                if data.drawer_open {
                    div {
                        class: "drawer-backdrop",
                        aria_hidden: "true",
                        onclick: move |_| close_drawer(model),
                    }
                    SessionDrawer { model, connection: connection.to_owned() }
                }
            }
            if !data.confirmation.is_null() {
                Confirm { model }
            }
        }
    }
}

fn connection_label(data: &Model, paired: bool) -> &'static str {
    if data.loading {
        "Connecting"
    } else if data.online {
        "Connected"
    } else if data.runtime_offline {
        "Session service unavailable"
    } else if paired {
        "Disconnected"
    } else {
        "Pairing required"
    }
}

fn open_drawer(mut model: Signal<Model>) {
    model.write().drawer_open = true;
    restore_scroll(remember_scroll(), "session-drawer-close");
}

fn close_drawer(mut model: Signal<Model>) {
    model.write().drawer_open = false;
    restore_scroll(remember_scroll(), "handset-menu");
}

#[component]
fn FeatureSidebar(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let collapsed = data.sidebar_collapsed;
    let session_count = rows(&data.snapshot["sessions"]).len();
    let review_count = rows(&data.snapshot["reviews"]).len();
    rsx! {
        aside {
            id: "workspace-sidebar",
            class: if collapsed { "feature-sidebar is-collapsed" } else { "feature-sidebar" },
            aria_label: "Workspace navigation",
            div { class: "sidebar-head",
                button {
                    id: "sidebar-collapse-btn",
                    class: "sidebar-collapse-btn",
                    r#type: "button",
                    aria_expanded: "{!collapsed}",
                    aria_controls: "workspace-sidebar",
                    aria_label: if collapsed { "Expand sidebar" } else { "Collapse sidebar" },
                    title: if collapsed { "Expand sidebar" } else { "Collapse sidebar" },
                    onclick: move |_| {
                        let next = !model.read().sidebar_collapsed;
                        model.write().sidebar_collapsed = next;
                    },
                    IconSidebarToggle { collapsed }
                    span { class: "sidebar-label", "Sidebar" }
                }
            }
            nav { class: "sidebar-nav", aria_label: "Workspace destinations",
                NavItem {
                    model,
                    page: Page::Work,
                    label: "Live work",
                    count: Some(session_count),
                    collapsed,
                }
                NavItem {
                    model,
                    page: Page::Review,
                    label: "Needs review",
                    count: Some(review_count),
                    collapsed,
                }
                NavItem {
                    model,
                    page: Page::Devices,
                    label: "Devices",
                    count: None,
                    collapsed,
                }
            }
            if !collapsed && session_count > 0 {
                div { class: "sidebar-section sidebar-sessions",
                    span { class: "sidebar-heading", "Sessions" }
                    SidebarSessions { model }
                }
            }
        }
    }
}

#[component]
fn HandsetNavigation(model: Signal<Model>) -> Element {
    let drawer_open = model.read().drawer_open;
    rsx! {
        nav { class: "handset-destinations", aria_label: "Handset destinations", inert: drawer_open.then_some(""),
            NavItem { model, page: Page::Work, label: "Live work", handset: true }
            NavItem { model, page: Page::Review, label: "Needs review", handset: true }
            NavItem { model, page: Page::Devices, label: "Devices", handset: true }
            button {
                id: "handset-menu",
                class: "nav-item",
                r#type: "button",
                aria_haspopup: "dialog",
                aria_expanded: "{drawer_open}",
                aria_controls: drawer_open.then_some("session-drawer"),
                onclick: move |_| open_drawer(model),
                IconMenu {}
                span { "Menu" }
            }
        }
    }
}

#[component]
fn SessionDrawer(model: Signal<Model>, connection: String) -> Element {
    let data = model.read();
    let mut project_collapsed = use_signal(|| false);
    let projects = workspace_projects(&data);
    rsx! {
        section {
            id: "session-drawer",
            class: "session-drawer",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "session-drawer-heading",
            header { class: "session-drawer-head",
                h2 { id: "session-drawer-heading", "Sessions" }
                button {
                    id: "session-drawer-close",
                    r#type: "button",
                    aria_label: "Close menu",
                    onclick: move |_| close_drawer(model),
                    "Close"
                }
            }
            div { class: "session-drawer-body",
                div { class: "session-drawer-status",
                    span {
                        class: if data.online { "connection is-live" } else { "connection" },
                        role: "status",
                        "{connection}"
                    }
                    RefreshButton { model }
                }
                if projects.is_empty() {
                    p { class: "empty", "No confirmed project view is available." }
                }
                for project in projects.iter() {
                    {
                        let key = text(project, "id").to_owned();
                        let label = text(project, "label");
                        let current = key == data.selected;
                        let expanded = current && !project_collapsed();
                        let group_id = format!("drawer-project-{key}");
                        rsx! {
                            section { class: "drawer-project", key: "{key}",
                                h3 {
                                    button {
                                        class: "project-toggle",
                                        r#type: "button",
                                        aria_expanded: "{expanded}",
                                        aria_controls: "{group_id}",
                                        disabled: !current && (!data.online || data.loading),
                                        onclick: move |_| {
                                            project_collapsed.set(expanded);
                                            if !current {
                                                choose_project(model, key.clone());
                                            }
                                        },
                                        span { class: "project-chevron", aria_hidden: "true", if expanded { "▾" } else { "▸" } }
                                        span { "{label}" }
                                    }
                                }
                                div { id: "{group_id}", hidden: !expanded,
                                    if expanded {
                                        if data.loading && data.snapshot.is_null() {
                                            p { class: "empty", role: "status", "Loading sessions" }
                                        } else if rows(&data.snapshot["sessions"]).is_empty() {
                                            p { class: "empty", "No sessions in this project." }
                                        } else {
                                            SidebarSessions { model, handset: true }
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
}

#[component]
fn SidebarSessions(mut model: Signal<Model>, #[props(default)] handset: bool) -> Element {
    let data = model.read();
    let active_detail_id = text(&data.detail["target"], "id");
    rsx! {
        ul { class: "sidebar-session-list",
            for item in rows(&data.snapshot["sessions"]) {
                {
                    let item_id = text(item, "id");
                    let item_label = text(item, "label");
                    let item_status = text(item, "status");
                    let is_current = active_detail_id == item_id;
                    let dot_class = status_dot_class(item_status);
                    let opening = item.clone();
                    rsx! {
                        li { key: "{item_id}",
                            button {
                                class: if is_current { "sidebar-session-btn is-current" } else { "sidebar-session-btn" },
                                r#type: "button",
                                aria_current: if is_current { "true" } else { "false" },
                                onclick: move |_| {
                                    model.write().page = Page::Work;
                                    if handset {
                                        close_drawer(model);
                                    }
                                    open(model, "session", &opening, handset.then_some("handset-menu"));
                                },
                                span { class: "{dot_class}", aria_hidden: "true" }
                                span { class: "sidebar-session-text",
                                    span { class: "sidebar-session-title", "{item_label}" }
                                    span { class: "sidebar-session-meta", "{item_status}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PendingBanner(model: Signal<Model>) -> Element {
    let data = model.read();
    rsx! {
        section { class: "pending",
            strong { "Checking outcome" }
            p { "Monst will reconcile the original request with the daemon." }
            if data.can_retry && data.online {
                button {
                    r#type: "button",
                    onclick: move |_| {
                        let request = model.read().pending.clone();
                        spawn_forever(submit(model, request));
                    },
                    "Resend original request"
                }
            }
        }
    }
}

#[component]
fn RefreshButton(model: Signal<Model>) -> Element {
    let data = model.read();
    rsx! {
        button {
            class: "refresh-button",
            r#type: "button",
            disabled: data.loading,
            onclick: move |_| { spawn_forever(reconnect(model)); },
            if data.online { "Refresh" } else { "Reconnect" }
        }
    }
}

#[component]
fn ProjectPicker(model: Signal<Model>, id_suffix: &'static str) -> Element {
    let data = model.read();
    let select_id = format!("project-select-{id_suffix}");
    rsx! {
        label { class: "project-select", r#for: "{select_id}",
            span { class: "sr-only", "Project" }
            select {
                id: "{select_id}",
                value: "{data.selected}",
                onchange: move |event| choose_project(model, event.value()),
                for project in rows(&data.projects) {
                    option { value: "{text(project, \"id\")}", "{text(project, \"label\")}" }
                }
            }
        }
    }
}

#[component]
fn ProjectGroups(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let projects = workspace_projects(&data);
    rsx! {
        section { class: "project-groups", aria_label: "Projects",
            if projects.is_empty() {
                p { class: "empty", "No confirmed project view is available." }
            }
            for project in projects.iter() {
                {
                    let key = text(project, "id").to_owned();
                    let label = text(project, "label");
                    let open = key == data.selected && !data.project_collapsed;
                    rsx! {
                        section { class: if open { "project-group expanded" } else { "project-group" }, key: "{key}",
                            h2 { class: "project-heading",
                                button {
                                    class: "project-toggle",
                                    r#type: "button",
                                    aria_expanded: "{open}",
                                    onclick: move |_| {
                                        if open {
                                            let mut data = model.write();
                                            data.project_collapsed = true;
                                            data.detail = Value::Null;
                                        } else {
                                            choose_project(model, key.clone());
                                        }
                                    },
                                    span { class: "project-chevron", aria_hidden: "true", if open { "▾" } else { "▸" } }
                                    span { "{label}" }
                                }
                            }
                            if open {
                                Work { model }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn workspace_projects(data: &Model) -> Cow<'_, [Value]> {
    let projects = rows(&data.projects);
    if projects.is_empty() && !data.snapshot.is_null() {
        Cow::Owned(vec![
            json!({"id":data.snapshot["project_id"],"label":data.snapshot["project_label"]}),
        ])
    } else {
        Cow::Borrowed(projects)
    }
}

fn choose_project(mut model: Signal<Model>, project: String) {
    let mut data = model.write();
    data.project_collapsed = false;
    data.detail = Value::Null;
    if data.selected != project {
        data.selected = project;
        data.snapshot = Value::Null;
        drop(data);
        spawn_forever(refresh(model));
    }
}

#[component]
fn NavItem(
    mut model: Signal<Model>,
    page: Page,
    label: &'static str,
    count: Option<usize>,
    #[props(default)] collapsed: bool,
    #[props(default)] handset: bool,
) -> Element {
    let selected = model.read().page == page;
    rsx! {
        button {
            class: if selected { "nav-item selected" } else { "nav-item" },
            r#type: "button",
            aria_current: if selected { "page" } else { "false" },
            aria_label: "{label}",
            title: if collapsed { "{label}" } else { "" },
            onclick: move |_| {
                let mut data = model.write();
                data.page = page;
                data.detail = Value::Null;
                drop(data);
                if handset {
                    restore_scroll(0.0, "workspace-heading");
                }
                if page == Page::Devices {
                    spawn(load_devices(model));
                }
            },
            span { class: "nav-icon", aria_hidden: "true",
                match page {
                    Page::Work => rsx! { IconWork {} },
                    Page::Review => rsx! { IconReview {} },
                    Page::Devices => rsx! { IconDevices {} },
                }
            }
            span { class: "sidebar-label", "{label}" }
            if let Some(count) = count {
                if count > 0 {
                    span { class: "nav-badge", aria_hidden: "true", "{count}" }
                }
            }
        }
    }
}

#[component]
fn PairDevice(model: Signal<Model>) -> Element {
    let mut code = use_signal(String::new);
    let mut label = use_signal(String::new);
    let mut inspected = use_signal(|| Value::Null);
    let is_preview = model.read().preview;
    let is_expired = inspected.read()["expires_at"]
        .as_f64()
        .is_some_and(|expiry| expiry * 1000.0 <= js_sys::Date::now());
    rsx! {
        section { class: "entry",
            h1 { "Pair a device" }
            p { "Open Devices on a trusted Monst client. Create an invitation, then scan the QR or enter the invitation code." }
            if is_preview {
                div { class: "preview-note",
                    p { "Sample workspace" }
                    button { r#type: "button", onclick: move |_| {
                        spawn_forever(pair(model, "monst-preview-sample".into(), "Sample device".into(), "sample-daemon".into()));
                    }, "Open sample project" }
                    button { r#type: "button", onclick: move |_| {
                        let value = "monst-preview-expired".to_owned();
                        code.set(value.clone());
                        spawn(async move { inspect(model, inspected, value).await; });
                    }, "Try an expired code" }
                }
            }
            div { class: "form-fields",
                label { r#for: "device-label", "Device name" }
                input { id: "device-label", maxlength: 128, placeholder: "My handset", value: "{label}", oninput: move |event| label.set(event.value()) }
                label { r#for: "invite-code", "Invitation code" }
                textarea { id: "invite-code", rows: 3, maxlength: 8192, autocomplete: "off", spellcheck: false, value: "{code}",
                    oninput: move |event| { code.set(event.value()); inspected.set(Value::Null); } }
                label { r#for: "qr-file", "Scan a QR image" }
                input { id: "qr-file", r#type: "file", accept: "image/*", capture: "environment", onchange: move |_| {
                    spawn(async move {
                        match scan().await {
                            Ok(value) => { code.set(value.clone()); inspect(model, inspected, value).await; }
                            Err(error) => fail(model, error),
                        }
                    });
                } }
                button { r#type: "button", onclick: move |_| { let value = code.read().trim().to_owned(); spawn(inspect(model, inspected, value)); },
                    disabled: code.read().trim().is_empty(), "Check invitation" }
            }
            if !inspected.read().is_null() {
                div { class: "confirmation",
                    strong { if is_expired { "Invitation expired" } else { "Confirm the daemon" } }
                    if is_expired {
                        p { "Ask a trusted device to issue a new invitation." }
                    } else {
                        p { "Compare this identity with the trusted device." }
                        code { "{text(&inspected.read(), \"daemon_id\")}" }
                        button { class: "primary", r#type: "button", disabled: label.read().trim().is_empty(), onclick: move |_| {
                            let expected = text(&inspected.read(), "daemon_id").to_owned();
                            let name = label.read().trim().to_owned();
                            spawn_forever(pair(model, code.read().trim().to_owned(), name, expected));
                        }, "Confirm and pair" }
                    }
                }
            }
        }
    }
}

#[component]
fn Work(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let review = data.page == Page::Review;
    let filter = data.filter.to_lowercase();
    let items = if review {
        &data.snapshot["reviews"]
    } else {
        &data.snapshot["sessions"]
    };
    let visible = rows(items)
        .iter()
        .filter(|item| {
            format!(
                "{} {} {}",
                text(item, "label"),
                text(item, "status"),
                text(item, "id")
            )
            .to_lowercase()
            .contains(&filter)
        })
        .cloned()
        .collect::<Vec<_>>();
    let can_act = data.online && data.role != "viewer" && data.pending.is_null();
    let graph = data.graph && !review;
    let graph_height = visible.len().div_ceil(2).max(2) * 68;
    let connections = rows(&data.snapshot["edges"])
        .iter()
        .filter_map(|edge| {
            let from = visible.iter().position(|item| item["id"] == edge["from"])?;
            let to = visible.iter().position(|item| item["id"] == edge["to"])?;
            Some((from, to, edge))
        })
        .collect::<Vec<_>>();
    rsx! {
        if !review {
            div { class: "work-tools",
                div { class: "view-switcher", role: "group", aria_label: "Work view",
                    button { r#type: "button", aria_pressed: "{!graph}", onclick: move |_| model.write().graph = false, "List" }
                    button { r#type: "button", aria_pressed: "{graph}", onclick: move |_| model.write().graph = true, "Graph" }
                }
                label { class: "filter",
                    span { class: "sr-only", "Filter work" }
                    input {
                        r#type: "search",
                        value: "{data.filter}",
                        placeholder: "Filter work",
                        oninput: move |event| model.write().filter = event.value(),
                    }
                }
            }
        }
        if !review && !rows(&data.snapshot["tasks"]).is_empty() {
            section { class: "ready",
                h2 { "Ready to start" }
                for item in rows(&data.snapshot["tasks"]).iter().cloned() {
                    {
                        let task_id = text(&item, "id").to_owned();
                        let opening = item.clone();
                        rsx! {
                            div { class: "ready-row", key: "{task_id}",
                                button {
                                    id: "item-{task_id}",
                                    class: "ready-link",
                                    r#type: "button",
                                    onclick: move |_| open(model, "task", &opening, None),
                                    span { class: "ready-title", "{text(&item,\"label\")}" }
                                    code { "{task_id}" }
                                }
                                button {
                                    class: "primary",
                                    r#type: "button",
                                    disabled: !can_act,
                                    onclick: move |_| confirm(model, "start", "task", &item, ""),
                                    "Start session"
                                }
                            }
                        }
                    }
                }
            }
        }
        if visible.is_empty() {
            p { class: "empty",
                if data.snapshot.is_null() {
                    "No confirmed project view is available."
                } else if review {
                    "No reviews waiting for this project."
                } else if data.filter.is_empty() {
                    "No sessions on this project."
                } else {
                    "No sessions match the current filter."
                }
            }
        }
        if graph && !visible.is_empty() {
            div { class: "graph-canvas", role: "group", aria_label: "Session graph", style: "min-height: {graph_height}px",
                svg { class: "graph-lines", view_box: "0 0 200 {graph_height}", preserve_aspect_ratio: "none", "aria-hidden": "true",
                    for (from, to, _) in &connections {
                        line {
                            x1: "{50 + from % 2 * 100}",
                            y1: "{34 + from / 2 * 68}",
                            x2: "{50 + to % 2 * 100}",
                            y2: "{34 + to / 2 * 68}",
                        }
                    }
                }
                div { class: "graph-grid",
                    for item in visible.iter().cloned() {
                        {
                            let node_status = text(&item, "status").to_owned();
                            rsx! {
                                button {
                                    id: "item-{text(&item, \"id\")}",
                                    class: "graph-node",
                                    r#type: "button",
                                    onclick: move |_| open(model, "session", &item, None),
                                    span { class: "graph-node-label", "{text(&item,\"label\")}" }
                                    span { class: "{tag_class(&node_status)}", "{node_status}" }
                                }
                            }
                        }
                    }
                }
            }
            if !connections.is_empty() {
                h2 { class: "connections-heading", "Connections" }
                ul { class: "connections",
                    for (_, _, edge) in connections {
                        li { code { "{text(edge,\"from\")}" } " leads to " code { "{text(edge,\"to\")}" } }
                    }
                }
            }
        } else {
            ul { class: "work-list",
                for item in visible {
                    {
                        let identifier = text(&item, "id").to_owned();
                        let item_status = text(&item, "status").to_owned();
                        let opening = item.clone();
                        let action = if item_status == "paused" { "Resume" } else { "Pause" };
                        let operable = matches!(item_status.as_str(), "running" | "paused");
                        let dot_class = status_dot_class(&item_status);
                        rsx! {
                            li { class: "work-row", key: "{identifier}",
                                button {
                                    id: "item-{identifier}",
                                    class: "work-link",
                                    r#type: "button",
                                    onclick: move |_| open(model, if review { "review" } else { "session" }, &opening, None),
                                    span { class: "work-link-title",
                                        span { class: "{dot_class}", aria_hidden: "true" }
                                        strong { "{text(&item,\"label\")}" }
                                    }
                                    span { class: "work-link-meta",
                                        code { "{identifier}" }
                                        if let Some(checkpoint) = item["checkpoint"].as_str() {
                                            span { class: "muted", "· {checkpoint}" }
                                        }
                                    }
                                }
                                div { class: "work-operations",
                                    span { class: "{tag_class(&item_status)}", "{item_status}" }
                                    if !review && operable {
                                        button {
                                            r#type: "button",
                                            disabled: !can_act,
                                            onclick: move |_| confirm(model, &action.to_lowercase(), "session", &item, ""),
                                            "{action}"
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
}

#[component]
fn Detail(mut model: Signal<Model>, confirmed: Option<String>) -> Element {
    let data = model.read();
    let project_id = data.selected.clone();
    let target_kind = text(&data.detail["target"], "kind").to_owned();
    let target_id = text(&data.detail["target"], "id").to_owned();
    let detail_title = text(&data.detail, "title").to_owned();
    let detail_status = text(&data.detail, "status").to_owned();
    let project_label = text(&data.snapshot, "project_label").to_owned();
    let can_act = data.online && data.role != "viewer" && data.pending.is_null();
    let item = json!({"id": target_id.clone(), "label": detail_title.clone()});
    let notification = json!({"projectId": data.selected, "target": data.detail["target"]});

    let activity_lines: Vec<String> = rows(&data.detail["lines"])
        .iter()
        .filter_map(|line| line.as_str())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();

    let pending_matches = !data.pending.is_null()
        && (data.pending["target"]["id"] == target_id
            || data.pending["project_id"] == data.selected);

    let draft_key = (project_id.clone(), target_id.clone());
    let draft_initial = data
        .review_drafts
        .get(&draft_key)
        .cloned()
        .unwrap_or_default();
    let mut reason = use_signal(|| draft_initial);
    use_effect(use_reactive(&draft_key, move |current_key| {
        let saved = model
            .read()
            .review_drafts
            .get(&current_key)
            .cloned()
            .unwrap_or_default();
        if *reason.read() != saved {
            reason.set(saved);
        }
    }));

    let lock_reason = if !data.online {
        Some("Offline — reconnect to the daemon to submit authorized operations.")
    } else if data.role == "viewer" {
        Some("Viewer role is read-only — operator or admin permission is required.")
    } else if !data.pending.is_null() {
        Some("Reconciling pending request before another operation can be sent.")
    } else {
        None
    };

    let operable_session = matches!(detail_status.as_str(), "running" | "paused");
    let session_action = if detail_status == "paused" {
        "Resume"
    } else {
        "Pause"
    };

    rsx! {
        section { class: "run-detail", aria_labelledby: "detail-heading",
            div { class: "detail-topbar",
                button {
                    class: "back-btn",
                    r#type: "button",
                    onclick: move |_| {
                        let context = model.read().detail_return.clone();
                        model.write().detail = Value::Null;
                        if let Some((scroll, target)) = context {
                            restore_scroll(scroll, &target);
                        }
                    },
                    "← Back to list"
                }
                div { class: "detail-topbar-actions",
                    span { class: "kind-pill", "{target_kind}" }
                    code { class: "detail-id", "{target_id}" }
                    if data.prefs && data.online && !data.preview {
                        button {
                            r#type: "button",
                            onclick: move |_| {
                                let notification = notification.clone();
                                spawn(async move {
                                    if let Err(error) = call("remote_notify", notification).await {
                                        fail(model, error);
                                    }
                                });
                            },
                            "Show system notification"
                        }
                    }
                }
            }
            header { class: "detail-header",
                div { class: "detail-title-row",
                    h1 { id: "detail-heading", tabindex: "-1", "{detail_title}" }
                    span { class: "{tag_class(&detail_status)}", "{detail_status}" }
                }
                div { class: "detail-inline-meta",
                    span { "{project_label} · " code { "{data.daemon}" } }
                    if let Some(confirmed) = &confirmed {
                        span { class: "muted", "Last confirmed {confirmed}" }
                    }
                }
            }
            if !data.pending.is_null() && !pending_matches {
                PendingBanner { model }
            }
            section { class: "event-history", aria_label: "Activity",
                div { class: "event-history-head",
                    h2 { "Activity" }
                }
                if activity_lines.is_empty() && !pending_matches {
                    p { class: "empty", "No activity recorded yet." }
                } else {
                    ol { class: "event-stream",
                        for line in activity_lines {
                            li { class: "event-card",
                                p { class: "event-body", "{line}" }
                            }
                        }
                        if pending_matches {
                            li { class: "event-card is-pending",
                                div { class: "event-card-head",
                                    span { class: "event-actor", "Pending intent" }
                                    span { class: "tag is-warning", "Checking outcome" }
                                }
                                p { class: "event-body",
                                    "Monst will reconcile the original request with the daemon."
                                }
                                if let Some(req_id) = data.pending["request_id"].as_str() {
                                    code { class: "event-meta-code", "request {req_id}" }
                                }
                                if data.can_retry && data.online {
                                    button {
                                        r#type: "button",
                                        onclick: move |_| {
                                            let req = model.read().pending.clone();
                                            spawn_forever(submit(model, req));
                                        },
                                        "Resend original request"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            section { class: "composer-tray", aria_label: "Authorized operations",
                if target_kind == "review" {
                    {
                        let review_key = draft_key.clone();
                        let review_key_submit = draft_key.clone();
                        let item_approve = item.clone();
                        let item_changes = item.clone();
                        let item_shortcut = item.clone();
                        let reason_len = reason.read().chars().count();
                        let reason_empty = reason.read().trim().is_empty();
                        rsx! {
                            div { class: "composer-editor",
                                label { r#for: "review-reason", "Reason for changes" }
                                textarea {
                                    id: "review-reason",
                                    rows: 3,
                                    maxlength: 2000,
                                    disabled: !can_act,
                                    placeholder: "Describe requested changes to enable Request changes…",
                                    value: "{reason}",
                                    oninput: move |event| {
                                        let next = event.value();
                                        reason.set(next.clone());
                                        model.write().review_drafts.insert(review_key.clone(), next);
                                    },
                                    onkeydown: move |event| {
                                        if (event.modifiers().ctrl() || event.modifiers().meta())
                                            && event.key() == Key::Enter
                                            && can_act
                                            && !reason.read().trim().is_empty()
                                        {
                                            event.prevent_default();
                                            let body = reason.read().clone();
                                            confirm(model, "request_changes", "review", &item_shortcut, &body);
                                        }
                                    },
                                }
                            }
                            div { class: "composer-footer",
                                span { class: "composer-hint",
                                    if let Some(note) = lock_reason {
                                        "{note}"
                                    } else {
                                        "Ctrl/Cmd+Enter requests changes · {reason_len}/2000"
                                    }
                                }
                                div { class: "inline",
                                    button {
                                        class: "primary",
                                        r#type: "button",
                                        disabled: !can_act,
                                        onclick: move |_| confirm(model, "approve", "review", &item_approve, ""),
                                        "Approve review"
                                    }
                                    button {
                                        class: "warning-btn",
                                        r#type: "button",
                                        disabled: !can_act || reason_empty,
                                        onclick: move |_| {
                                            let body = reason.read().clone();
                                            model.write().review_drafts.insert(review_key_submit.clone(), body.clone());
                                            confirm(model, "request_changes", "review", &item_changes, &body);
                                        },
                                        "Request changes"
                                    }
                                }
                            }
                        }
                    }
                } else if target_kind == "task" {
                    div { class: "composer-footer",
                        span { class: "composer-hint",
                            if let Some(note) = lock_reason {
                                "{note}"
                            } else {
                                "Start a remote session for this task on {data.daemon}."
                            }
                        }
                        button {
                            class: "primary",
                            r#type: "button",
                            disabled: !can_act,
                            onclick: move |_| confirm(model, "start", "task", &item, ""),
                            "Start session"
                        }
                    }
                } else {
                    div { class: "composer-footer",
                        span { class: "composer-hint",
                            if let Some(note) = lock_reason {
                                "{note}"
                            } else if operable_session {
                                "Authorized ({data.role}) · submit session control to {data.daemon}."
                            } else {
                                "Session is {detail_status} — no pause or resume operation is available."
                            }
                        }
                        if operable_session {
                            button {
                                class: if detail_status == "paused" { "primary" } else { "" },
                                r#type: "button",
                                disabled: !can_act,
                                onclick: move |_| confirm(model, &session_action.to_lowercase(), "session", &item, ""),
                                "{session_action}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn DetailInspector(model: Signal<Model>, confirmed: Option<String>, connection: String) -> Element {
    let data = model.read();
    let mut context_open = use_signal(is_wide_viewport);
    let target_kind = text(&data.detail["target"], "kind").to_owned();
    let target_id = text(&data.detail["target"], "id").to_owned();
    let detail_status = text(&data.detail, "status").to_owned();
    let project_label = text(&data.snapshot, "project_label").to_owned();

    let related: Vec<Value> = rows(&data.snapshot["edges"])
        .iter()
        .filter_map(|edge| {
            let from = text(edge, "from");
            let to = text(edge, "to");
            let peer_id = if from == target_id {
                to
            } else if to == target_id {
                from
            } else {
                return None;
            };
            rows(&data.snapshot["sessions"])
                .iter()
                .find(|s| text(s, "id") == peer_id)
                .cloned()
        })
        .collect();

    let is_open = *context_open.read();
    rsx! {
        aside { class: "context-inspector", aria_label: "Item metadata", inert: data.drawer_open.then_some(""),
            details { class: "context-disclosure", open: is_open,
                summary {
                    class: "context-summary",
                    onclick: move |event| {
                        event.prevent_default();
                        let next = !*context_open.read();
                        context_open.set(next);
                    },
                    span { class: "context-summary-title", "Context" }
                    span { class: "context-chevron", aria_hidden: "true", if is_open { "▾" } else { "▸" } }
                }
                div { class: "context-body",
                    dl { class: "inspector-dl",
                        dt { "Target" } dd { code { "{target_id}" } }
                        dt { "Kind" } dd { "{target_kind}" }
                        dt { "Status" } dd { "{detail_status}" }
                        dt { "Project" } dd { "{project_label}" }
                        dt { "Daemon" } dd { code { "{data.daemon}" } }
                        dt { "Role" } dd { "{data.role}" }
                        dt { "Connection" } dd { "{connection}" }
                        if let Some(confirmed) = confirmed {
                            dt { "Last confirmed" } dd { "{confirmed}" }
                        }
                    }
                    if !related.is_empty() {
                        h3 { class: "inspector-subheading", "Linked sessions" }
                        ul { class: "inspector-links",
                            for peer in related {
                                {
                                    let peer_id = text(&peer, "id").to_owned();
                                    let peer_label = text(&peer, "label").to_owned();
                                    let peer_status = text(&peer, "status").to_owned();
                                    rsx! {
                                        li { key: "{peer_id}",
                                            button {
                                                class: "inspector-link-btn",
                                                r#type: "button",
                                                onclick: move |_| open(model, "session", &peer, None),
                                                span { "{peer_label}" }
                                                span { class: "muted", "{peer_status}" }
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
    }
}

#[component]
fn Confirm(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let confirmation = data.confirmation.clone();
    let action = text(&confirmation, "action").replace('_', " ");
    let reason_preview = confirmation["request"]["reason"]
        .as_str()
        .map(str::to_owned);
    rsx! {
        div { class: "scrim",
            section {
                class: "confirm-dialog",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "confirm-heading",
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        model.write().confirmation = Value::Null;
                    }
                },
                h2 { id: "confirm-heading", "Confirm {action}" }
                dl {
                    dt { "Work item" } dd { "{text(&confirmation,\"label\")}" }
                    dt { "Project" } dd { "{text(&data.snapshot,\"project_label\")}" }
                    dt { "Daemon" } dd { code { "{data.daemon}" } }
                    if let Some(reason) = &reason_preview {
                        dt { "Reason" } dd { "{reason}" }
                    }
                }
                div { class: "inline",
                    button { r#type: "button", onclick: move |_| model.write().confirmation = Value::Null, "Cancel" }
                    button {
                        id: "confirm-accept",
                        class: "primary",
                        r#type: "button",
                        disabled: !data.online || !data.pending.is_null(),
                        onclick: move |_| {
                            let request = model.read().confirmation["request"].clone();
                            let clear_key = if request["action"] == "request_changes" {
                                request["project_id"]
                                    .as_str()
                                    .zip(request["target"]["id"].as_str())
                                    .map(|(p, t)| (p.to_owned(), t.to_owned()))
                            } else {
                                None
                            };
                            {
                                let mut state = model.write();
                                state.confirmation = Value::Null;
                                if let Some(key) = clear_key {
                                    state.review_drafts.remove(&key);
                                }
                            }
                            spawn_forever(submit(model, request));
                        },
                        "Confirm {action}"
                    }
                }
            }
        }
    }
}

#[component]
fn Devices(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let mut rename = use_signal(String::new);
    let mut selected = use_signal(String::new);
    let mut revoke = use_signal(String::new);
    let is_admin = data.role == "admin";
    let settings_locked = !data.online && !data.runtime_offline;
    let unlocked = data.biometric_enabled;
    let preferences = data.prefs;
    rsx! {
        section { class: "settings",
            h2 { "Pair a device" }
            if is_admin {
                button { class: "primary", r#type: "button", disabled: settings_locked, onclick: move |_| { spawn(async move {
                    match request(json!({"op":"issue_invitation","role":"operator","ttl_seconds":300})).await {
                        Ok(value) => model.write().invitation = value,
                        Err(error) => fail(model, error),
                    }
                }); }, "Create pairing invitation" }
                if let Some(invitation) = data.invitation["code"].as_str() {
                    div { class: "invitation",
                        p { "Enter the code on the new device or scan this QR." }
                        if let Some(svg) = qr_svg(invitation) { div { class: "qr", role: "img", aria_label: "Pairing invitation QR", dangerous_inner_html: svg } }
                        code { "{invitation}" }
                        p { "Expires {data.invitation[\"expires_at\"].as_f64().map(display_time).unwrap_or_default()}" }
                        button { r#type: "button", onclick: move |_| model.write().invitation = Value::Null, "Hide invitation" }
                    }
                }
                h2 { "Trusted devices" }
                ul { class: "work-list",
                    for item in rows(&data.devices) {
                        {
                            let device_id = text(item, "id").to_owned();
                            let label = text(item, "label").to_owned();
                            let edit = device_id.clone();
                            let removing = device_id.clone();
                            rsx! {
                                li { class: "device-row", key: "{device_id}",
                                    div {
                                        strong { "{label}" }
                                        p { class: "muted", "{text(item,\"status\")}"
                                            if device_id == data.device { " · This device" }
                                        }
                                        if let Some(seen) = item["last_seen"].as_f64() { p { class: "muted", "Last seen {display_time(seen)}" } }
                                    }
                                    if item["status"] == "active" {
                                        div { class: "inline",
                                            button { r#type: "button", disabled: settings_locked, onclick: move |_| { selected.set(edit.clone()); rename.set(label.clone()); }, "Rename" }
                                            if device_id != data.device {
                                                button { r#type: "button", disabled: settings_locked, onclick: move |_| revoke.set(removing.clone()), "Revoke" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !selected.read().is_empty() {
                    div { class: "device-edit",
                        label { r#for: "renaming", "New device name" }
                        input { id: "renaming", value: "{rename}", oninput: move |event| rename.set(event.value()) }
                        button { r#type: "button", onclick: move |_| {
                            let payload = json!({"op":"rename_device","device_id":&*selected.read(),"label":&*rename.read()});
                            selected.set(String::new());
                            spawn(device_update(model, payload));
                        }, "Save name" }
                    }
                }
                if !revoke.read().is_empty() {
                    div { class: "confirmation",
                        p { "Revoke this device and end its remote access?" }
                        div { class: "inline",
                            button { r#type: "button", onclick: move |_| revoke.set(String::new()), "Cancel" }
                            button { r#type: "button", onclick: move |_| {
                                let payload = json!({"op":"revoke_device","device_id":&*revoke.read()});
                                revoke.set(String::new());
                                spawn(device_update(model, payload));
                            }, "Confirm revocation" }
                        }
                    }
                }
            } else {
                p { "An administrator can create an invitation for another device." }
            }
            h2 { "Notifications and unlock" }
            label { class: "toggle",
                input { r#type: "checkbox", checked: preferences, disabled: settings_locked, onchange: move |event| {
                    let enabled = event.checked();
                    spawn(async move {
                        match request(json!({"op":"set_preferences","enabled":enabled})).await {
                            Ok(value) => model.write().prefs = value["enabled"].as_bool().unwrap_or_default(),
                            Err(error) => fail(model, error),
                        }
                    });
                } }
                "Enable device notifications"
            }
            if data.biometric {
                label { class: "toggle",
                    input { r#type: "checkbox", checked: unlocked, onchange: move |event| {
                        let enabled = event.checked();
                        spawn(async move {
                            match call("remote_set_unlock", json!({"enabled":enabled})).await {
                                Ok(_) => model.write().biometric_enabled = enabled,
                                Err(error) => fail(model, error),
                            }
                        });
                    } }
                    "Require biometric unlock"
                }
            } else {
                p { class: "muted", "Biometric unlock is unavailable on this device." }
            }
        }
    }
}

#[component]
fn MonstMark() -> Element {
    rsx! {
        svg { class: "brand-mark", width: "20", height: "20", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            path { d: "M3 18V6l4.5 5L12 6v12m0 0V6l4.5 5L21 6v12", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

#[component]
fn IconMenu() -> Element {
    rsx! {
        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            path { d: "M4 7h16M4 12h16M4 17h16", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round" }
        }
    }
}

#[component]
fn IconSidebarToggle(collapsed: bool) -> Element {
    rsx! {
        svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2.5", stroke: "currentColor", stroke_width: "1.8" }
            path { d: "M9 4v16", stroke: "currentColor", stroke_width: "1.8" }
            if collapsed {
                path { d: "m13.5 9.5 2.5 2.5-2.5 2.5", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
            } else {
                path { d: "m15.5 9.5-2.5 2.5 2.5 2.5", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
            }
        }
    }
}

#[component]
fn IconWork() -> Element {
    rsx! {
        svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            path { d: "M4 12h3.5l2.2-5 4.2 10 2.4-5H20", stroke: "currentColor", stroke_width: "1.85", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

#[component]
fn IconReview() -> Element {
    rsx! {
        svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            path { d: "M9 12.2 11.2 14.4 15.6 9.8", stroke: "currentColor", stroke_width: "1.85", stroke_linecap: "round", stroke_linejoin: "round" }
            circle { cx: "12", cy: "12", r: "8.5", stroke: "currentColor", stroke_width: "1.8" }
        }
    }
}

#[component]
fn IconDevices() -> Element {
    rsx! {
        svg { width: "17", height: "17", view_box: "0 0 24 24", fill: "none", "aria-hidden": "true",
            rect { x: "3", y: "5", width: "13", height: "10", rx: "1.8", stroke: "currentColor", stroke_width: "1.8" }
            path { d: "M2 18h14", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round" }
            rect { x: "16", y: "9", width: "5", height: "10", rx: "1.2", stroke: "currentColor", stroke_width: "1.8" }
        }
    }
}

fn tag_class(status: &str) -> &'static str {
    match status {
        "paused" | "Needs review" | "Changes requested" => "tag is-warning",
        "failed" | "revoked" => "tag is-danger",
        "queued" | "Ready" => "tag is-muted",
        _ => "tag",
    }
}

fn status_dot_class(status: &str) -> &'static str {
    match status {
        "running" => "status-dot is-running",
        "paused" | "Needs review" => "status-dot is-paused",
        _ => "status-dot",
    }
}

type ClientError = (String, String);

async fn call(command: &str, args: Value) -> Result<Value, ClientError> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    let args = serde::Serialize::serialize(&args, &serializer).map_err(|_| protocol())?;
    let value = invoke(command, args).await.map_err(|value| {
        let value = serde_wasm_bindgen::from_value::<Value>(value).unwrap_or(Value::Null);
        if value.is_null() {
            protocol()
        } else {
            failure(&value)
        }
    })?;
    serde_wasm_bindgen::from_value(value).map_err(|_| protocol())
}

fn failure(value: &Value) -> ClientError {
    let code = value["code"].as_str().unwrap_or("unavailable");
    let message = value["message"]
        .as_str()
        .unwrap_or("The remote service is unavailable.");
    (code.to_owned(), message.to_owned())
}

fn protocol() -> ClientError {
    (
        "protocol".into(),
        "The client did not receive a recognized reply.".into(),
    )
}

async fn request(request: Value) -> Result<Value, ClientError> {
    unwrap_envelope(call("remote_request", json!({"request":request})).await?)
}

fn unwrap_envelope(response: Value) -> Result<Value, ClientError> {
    if response["status"] == "ok" {
        Ok(response["data"].clone())
    } else {
        Err(failure(&response))
    }
}

fn fail(mut model: Signal<Model>, (code, message): ClientError) {
    let mut state = model.write();
    if matches!(code.as_str(), "revoked" | "unauthorized") {
        let preview = state.preview;
        *state = Model {
            preview,
            ..Model::default()
        };
    } else if matches!(code.as_str(), "transport" | "bridge_unavailable") {
        state.online = false;
        state.runtime_offline = code == "bridge_unavailable";
    }
    state.message = message;
}

async fn restore(mut model: Signal<Model>) {
    match call("remote_state", json!({})).await {
        Ok(value) => {
            let mut state = model.write();
            state.daemon = text(&value, "daemon_id").to_owned();
            state.device = text(&value, "device_id").to_owned();
            state.role = text(&value, "role").to_owned();
            state.snapshot = value["snapshot"].clone();
            state.pending = value["pending"].clone();
            state.selected = text(&state.snapshot, "project_id").to_owned();
            state.locked = value["locked"].as_bool().unwrap_or_default();
            state.biometric = value["biometric_available"].as_bool().unwrap_or_default();
            state.biometric_enabled = value["biometric_enabled"].as_bool().unwrap_or_default();
            let should_connect = !state.locked && !state.daemon.is_empty();
            drop(state);
            if should_connect {
                reconnect(model).await;
            }
        }
        Err(error) => fail(model, error),
    }
}

async fn reconnect(model: Signal<Model>) {
    refresh(model).await;
    let pending = model.read().pending.clone();
    if !pending.is_null() && model.read().online {
        match request(
            json!({"op":"outcome","project_id":pending["project_id"],"request_id":pending["request_id"]}),
        )
        .await
        {
            Ok(outcome) => reconcile(model, &outcome),
            Err(error) => fail(model, error),
        }
    }
    if model.read().page == Page::Devices {
        load_devices(model).await;
    }
}

async fn refresh(mut model: Signal<Model>) {
    model.write().loading = true;
    let result = async {
        let projects = request(json!({"op":"projects"})).await?;
        let selected = model.read().selected.clone();
        let selected = rows(&projects)
            .iter()
            .find(|project| project["id"] == selected)
            .or_else(|| rows(&projects).first())
            .map(|project| text(project, "id").to_owned())
            .unwrap_or_default();
        {
            let mut state = model.write();
            state.projects = projects;
            if state.selected != selected {
                state.snapshot = Value::Null;
            }
            state.selected.clone_from(&selected);
        }
        if !selected.is_empty() {
            let snapshot = request(json!({"op":"snapshot","project_id":selected})).await?;
            if model.read().selected == selected {
                model.write().snapshot = snapshot;
            }
        }
        Ok(())
    }
    .await;
    model.write().loading = false;
    match result {
        Ok(()) => {
            let mut state = model.write();
            state.online = true;
            state.runtime_offline = false;
            state.message.clear();
            let current_detail = state.detail["target"].clone();
            if !current_detail.is_null() {
                let project = state.selected.clone();
                drop(state);
                if let Ok(updated) =
                    request(json!({"op":"detail","project_id":project,"target":current_detail}))
                        .await
                {
                    model.write().detail = updated;
                }
            }
        }
        Err(error) => fail(model, error),
    }
}

async fn inspect(model: Signal<Model>, mut inspected: Signal<Value>, code: String) {
    match call("remote_inspect_invitation", json!({"code":code})).await {
        Ok(value) => inspected.set(value),
        Err(error) => fail(model, error),
    }
}

async fn pair(model: Signal<Model>, code: String, label: String, expected: String) {
    match call(
        "remote_pair",
        json!({"code":code,"label":label,"expectedDaemon":expected}),
    )
    .await
    .and_then(unwrap_envelope)
    {
        Ok(_) => restore(model).await,
        Err(error) => fail(model, error),
    }
}

fn open(mut model: Signal<Model>, kind: &str, item: &Value, return_focus: Option<&str>) {
    let target = item["id"].clone();
    let focus = return_focus.map_or_else(|| format!("item-{}", text(item, "id")), str::to_owned);
    model.write().detail_return = Some((remember_scroll(), focus));
    let (project, page) = {
        let state = model.read();
        (state.selected.clone(), state.page)
    };
    let request_frame =
        json!({"op":"detail","project_id":project,"target":{"kind":kind,"id":target}});
    spawn_forever(async move {
        match request(request_frame).await {
            Ok(value) => {
                if model.read().selected != project || model.read().page != page {
                    return;
                }
                model.write().detail = value;
                restore_scroll(0.0, "detail-heading");
            }
            Err(error) => fail(model, error),
        }
    });
}

fn confirm(mut model: Signal<Model>, action: &str, kind: &str, item: &Value, reason: &str) {
    let project = model.read().selected.clone();
    let scroll = remember_scroll();
    model.write().confirmation = json!({
        "action":action, "label":item["label"],
        "request":{"op":"intent","project_id":project,"request_id":id(),"action":action,"target":{"kind":kind,"id":item["id"]},
                   "reason":if reason.is_empty(){None}else{Some(reason)}}
    });
    restore_scroll(scroll, "confirm-accept");
}

async fn submit(mut model: Signal<Model>, value: Value) {
    model.write().pending = value.clone();
    model.write().can_retry = false;
    match request(value).await {
        Ok(outcome) => {
            refresh(model).await;
            if !model.read().daemon.is_empty() {
                reconcile(model, &outcome);
            }
        }
        Err(error) => {
            if !matches!(error.0.as_str(), "transport" | "bridge_unavailable") {
                model.write().pending = Value::Null;
            }
            fail(model, error);
        }
    }
}

fn reconcile(mut model: Signal<Model>, outcome: &Value) {
    let mut state = model.write();
    state.can_retry = outcome["state"] == "unknown";
    if matches!(outcome["state"].as_str(), Some("applied" | "rejected")) {
        state.pending = Value::Null;
        state.message = outcome["message"]
            .as_str()
            .unwrap_or_else(|| {
                if outcome["state"] == "applied" {
                    "The daemon confirmed the action."
                } else {
                    "The daemon rejected the action."
                }
            })
            .to_owned();
    }
}

async fn load_devices(mut model: Signal<Model>) {
    let admin = model.read().role == "admin";
    if admin {
        match request(json!({"op":"devices"})).await {
            Ok(value) => model.write().devices = value,
            Err(error) => {
                fail(model, error);
                return;
            }
        }
    }
    match request(json!({"op":"preferences"})).await {
        Ok(value) => model.write().prefs = value["enabled"].as_bool().unwrap_or_default(),
        Err(error) => fail(model, error),
    }
}

async fn device_update(model: Signal<Model>, request_frame: Value) {
    match request(request_frame).await {
        Ok(_) => load_devices(model).await,
        Err(error) => fail(model, error),
    }
}

async fn approve_link(mut model: Signal<Model>) {
    if model.read().daemon.is_empty() {
        return;
    }
    match call("remote_take_link", json!({})).await {
        Ok(link) if !link.is_null() => {
            let frame =
                json!({"op":"detail","project_id":link["project_id"],"target":link["target"]});
            match request(frame).await {
                Ok(value) => {
                    let mut state = model.write();
                    state.selected = text(&link, "project_id").to_owned();
                    state.page = if link["target"]["kind"] == "review" {
                        Page::Review
                    } else {
                        Page::Work
                    };
                    state.detail = value;
                    drop(state);
                    refresh(model).await;
                    restore_scroll(0.0, "detail-heading");
                }
                Err(error) => fail(model, error),
            }
        }
        Err(error) => fail(model, error),
        _ => (),
    }
}

fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn non_empty_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str().filter(|s| !s.trim().is_empty())
}

fn qr_svg(code: &str) -> Option<String> {
    let code = qrcode::QrCode::new(code).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(232, 232)
            .build(),
    )
}

async fn scan() -> Result<String, ClientError> {
    let value = qr_pixels().await.map_err(|_| {
        (
            "qr_image".into(),
            "Choose a readable photograph of the QR code.".into(),
        )
    })?;
    let image: Value = serde_wasm_bindgen::from_value(value).map_err(|_| protocol())?;
    let width = image["width"].as_u64().unwrap_or_default() as usize;
    let height = image["height"].as_u64().unwrap_or_default() as usize;
    let pixels = rows(&image["data"]);
    if width > 0 && height > 0 && width <= 1200 && height <= 1200 && pixels.len() == width * height
    {
        let mut source = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
            pixels[y * width + x].as_u64().unwrap_or_default() as u8
        });
        for grid in source.detect_grids() {
            if let Ok((_, code)) = grid.decode() {
                return Ok(code);
            }
        }
    }
    Err((
        "qr_unavailable".into(),
        "No readable QR was found. Try again or enter the invitation code.".into(),
    ))
}
