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
    views: bool,
    project_collapsed: bool,
    detail_return: Option<(f64, String)>,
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
    use_future(move || async move {
        model.write().preview = preview();
        restore(model).await;
        let listener = Closure::<dyn FnMut()>::new(move || receive_link.call(()));
        on_remote_link(&listener);
        listener.forget();
        approve_link(model).await;
    });
    let data = model.read();
    let paired = !data.daemon.is_empty();
    let title = match data.page {
        Page::Work => "Live work",
        Page::Review => "Needs review",
        Page::Devices => "Devices",
    };
    let confirmed = data.snapshot["confirmed_at"].as_f64().map(display_time);
    let connection = if data.loading {
        "Connecting"
    } else if data.online {
        "Connected"
    } else if data.runtime_offline {
        "Session service unavailable"
    } else if paired {
        "Disconnected"
    } else {
        "Pairing required"
    };
    rsx! {
        a { class: "skip", href: "#main-content", "Skip to content" }
        div { class: if paired { "app-shell paired" } else { "app-shell" },
            header { class: "app-topbar",
                span { class: "brand", "Monst" }
                if paired && data.page == Page::Review {
                    ProjectPicker { model }
                }
                span { class: if data.online { "connection is-live" } else { "connection" }, role: "status", "{connection}" }
                if paired {
                    RefreshButton { model }
                }
            }
            if paired && !data.locked {
                nav { class: "project-rail", aria_label: "Workspace destinations",
                    NavItem { model, page: Page::Work, label: "Live work" }
                    NavItem { model, page: Page::Review, label: "Needs review" }
                    NavItem { model, page: Page::Devices, label: "Devices" }
                }
                nav { class: "mobile-nav", aria_label: "Handset destinations",
                    NavItem { model, page: Page::Work, label: "Live work" }
                    NavItem { model, page: Page::Review, label: "Needs review" }
                    NavItem { model, page: Page::Devices, label: "Devices" }
                    button { class: if data.views { "nav-item selected" } else { "nav-item" },
                        aria_expanded: "{data.views}", aria_controls: "handset-menu",
                        onclick: move |_| { let open = !model.read().views; model.write().views = open; }, "Menu" }
                }
                if data.views {
                    aside { id: "handset-menu", class: "handset-menu", aria_label: "Workspace menu",
                        ProjectPicker { model }
                        span { class: if data.online { "connection is-live" } else { "connection" }, role: "status", "{connection}" }
                        RefreshButton { model }
                        button { onclick: move |_| model.write().views = false, "Close menu" }
                    }
                }
            }
            main { id: "main-content", class: "workspace-main",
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
                } else {
                    h1 { class: "sr-only", "{title}" }
                    if !data.online && !data.loading {
                        p { class: "handset-offline", role: "status", "{connection}" }
                    }
                    if !data.pending.is_null() {
                        section { class: "pending",
                            strong { "Checking outcome" }
                            p { "Monst will reconcile the original request with the daemon." }
                            if data.can_retry && data.online {
                                button { onclick: move |_| { let request = model.read().pending.clone(); spawn_forever(submit(model, request)); }, "Resend original request" }
                            }
                        }
                    }
                    match data.page {
                        Page::Devices => rsx! { Devices { model } },
                        Page::Review => rsx! { Work { model } },
                        Page::Work => rsx! { ProjectGroups { model } },
                    }
                    if data.page != Page::Devices {
                        if let Some(confirmed) = &confirmed {
                            p { class: "confirmed", "Last confirmed {confirmed}" }
                        }
                    }
                }
            }
            if !data.detail.is_null() && data.page != Page::Devices {
                Detail { model }
            }
            if !data.confirmation.is_null() {
                Confirm { model }
            }
        }
    }
}

#[component]
fn RefreshButton(model: Signal<Model>) -> Element {
    let data = model.read();
    rsx! {
        button { class: "refresh-button", disabled: data.loading, onclick: move |_| { spawn_forever(reconnect(model)); },
            if data.online { "Refresh" } else { "Reconnect" }
        }
    }
}

#[component]
fn ProjectPicker(model: Signal<Model>) -> Element {
    let data = model.read();
    rsx! {
        label { class: "project-select",
            span { class: "sr-only", "Project" }
            select { value: "{data.selected}", onchange: move |event| choose_project(model, event.value()),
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
    let fallback;
    let mut projects = rows(&data.projects);
    if projects.is_empty() && !data.snapshot.is_null() {
        fallback =
            [json!({"id":data.snapshot["project_id"],"label":data.snapshot["project_label"]})];
        projects = &fallback;
    }
    rsx! {
        section { class: "project-groups", aria_label: "Projects",
            if projects.is_empty() {
                p { class: "empty", "No confirmed project view is available." }
            }
            for project in projects {
                {
                    let key = text(project, "id").to_owned();
                    let label = text(project, "label");
                    let open = key == data.selected && !data.project_collapsed;
                    rsx! {
                        section { class: if open { "project-group expanded" } else { "project-group" }, key: "{key}",
                            h2 { class: "project-heading",
                                button { class: "project-toggle", aria_expanded: "{open}", onclick: move |_| {
                                    if open {
                                        let mut data = model.write();
                                        data.project_collapsed = true;
                                        data.detail = Value::Null;
                                    } else {
                                        choose_project(model, key.clone());
                                    }
                                },
                                    span { class: "project-chevron", aria_hidden: "true", if open { "▾" } else { "▸" } }
                                    "{label}"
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

fn choose_project(mut model: Signal<Model>, project: String) {
    let mut data = model.write();
    data.project_collapsed = false;
    data.views = false;
    data.detail = Value::Null;
    if data.selected != project {
        data.selected = project;
        data.snapshot = Value::Null;
        drop(data);
        spawn_forever(refresh(model));
    }
}

#[component]
fn NavItem(mut model: Signal<Model>, page: Page, label: &'static str) -> Element {
    let selected = model.read().page == page;
    rsx! {
        button { class: if selected { "nav-item selected" } else { "nav-item" },
            aria_current: if selected { "page" } else { "false" },
            onclick: move |_| {
                let mut data = model.write();
                data.page = page;
                data.views = false;
                data.detail = Value::Null;
                drop(data);
                if page == Page::Devices { spawn(load_devices(model)); }
            },
            "{label}"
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
                    button { onclick: move |_| {
                        spawn_forever(pair(model, "monst-preview-sample".into(), "Sample device".into(), "sample-daemon".into()));
                    }, "Open sample project" }
                    button { onclick: move |_| {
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
                button { onclick: move |_| { let value = code.read().trim().to_owned(); spawn(inspect(model, inspected, value)); },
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
                        button { class: "primary", disabled: label.read().trim().is_empty(), onclick: move |_| {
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
            format!("{} {}", text(item, "label"), text(item, "status"))
                .to_lowercase()
                .contains(&filter)
        })
        .cloned()
        .collect::<Vec<_>>();
    let can_act = data.online && data.role != "viewer" && data.pending.is_null();
    let graph = data.graph && !review;
    let graph_height = visible.len().div_ceil(2).max(2) * 58;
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
                div { class: "view-switcher", aria_label: "Work view",
                    button { aria_pressed: "{!graph}", onclick: move |_| model.write().graph = false, "List" }
                    button { aria_pressed: "{graph}", onclick: move |_| model.write().graph = true, "Graph" }
                }
                label { class: "filter",
                    span { class: "sr-only", "Filter work" }
                    input { r#type: "search", value: "{data.filter}", placeholder: "Filter work", oninput: move |event| model.write().filter = event.value() }
                }
            }
        }
        if !review && !rows(&data.snapshot["tasks"]).is_empty() {
            section { class: "ready",
                h2 { "Ready to start" }
                for item in rows(&data.snapshot["tasks"]).iter().cloned() {
                    div { class: "ready-row", key: "{text(&item,\"id\")}",
                        span { "{text(&item,\"label\")}" }
                        button { disabled: !can_act, onclick: move |_| {
                            confirm(model, "start", "task", &item, "");
                        }, "Start session" }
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
                        line { x1: "{50 + from % 2 * 100}", y1: "{29 + from / 2 * 58}",
                            x2: "{50 + to % 2 * 100}", y2: "{29 + to / 2 * 58}" }
                    }
                }
                div { class: "graph-grid",
                    for item in visible.iter().cloned() {
                        button { id: "item-{text(&item, \"id\")}", class: "graph-node",
                            onclick: move |_| open(model, "session", &item), "{text(&item,\"label\")}" }
                    }
                }
            }
            if !connections.is_empty() {
                h2 { "Connections" }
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
                        rsx! {
                            li { class: "work-row", key: "{identifier}",
                                button { id: "item-{identifier}", class: "work-link", onclick: move |_| open(model, if review { "review" } else { "session" }, &opening),
                                    strong { "{text(&item,\"label\")}" }
                                    code { "{identifier}" }
                                    if let Some(checkpoint) = item["checkpoint"].as_str() { span { class: "muted", "{checkpoint}" } }
                                }
                                div { class: "work-operations",
                                    span { class: "tag", "{item_status}" }
                                    if !review && operable {
                                        button { disabled: !can_act, onclick: move |_| confirm(model, &action.to_lowercase(), "session", &item, ""), "{action}" }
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
fn Detail(mut model: Signal<Model>) -> Element {
    let data = model.read();
    let mut reason = use_signal(String::new);
    let can_act = data.online && data.role != "viewer" && data.pending.is_null();
    let item = json!({"id":data.detail["target"]["id"],"label":data.detail["title"]});
    let changes = item.clone();
    let notification = json!({"projectId": data.selected, "target": data.detail["target"]});
    rsx! {
        aside { class: "context-inspector", aria_label: "Item detail",
            button { onclick: move |_| {
                let context = model.read().detail_return.clone();
                model.write().detail = Value::Null;
                if let Some((scroll, target)) = context { restore_scroll(scroll, &target); }
            }, "Back to list" }
            h2 { id: "detail-heading", tabindex: "-1", "{text(&data.detail,\"title\")}" }
            span { class: "tag", "{text(&data.detail,\"status\")}" }
            for line in rows(&data.detail["lines"]) {
                p { "{line.as_str().unwrap_or_default()}" }
            }
            if data.prefs && data.online && !data.preview {
                button { onclick: move |_| {
                    let notification = notification.clone();
                    spawn(async move {
                        if let Err(error) = call("remote_notify", notification).await { fail(model, error); }
                    });
                }, "Show system notification" }
            }
            if data.detail["target"]["kind"] == "review" {
                label { r#for: "review-reason", "Reason for changes" }
                textarea { id: "review-reason", value: "{reason}", oninput: move |event| reason.set(event.value()) }
                div { class: "inline",
                    button { disabled: !can_act, onclick: move |_| confirm(model, "approve", "review", &item, ""), "Approve review" }
                    button { disabled: !can_act || reason.read().trim().is_empty(), onclick: move |_| confirm(model, "request_changes", "review", &changes, &reason.read()), "Request changes" }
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
    rsx! {
        div { class: "scrim",
            section { class: "confirm-dialog", role: "dialog", aria_modal: "true", aria_labelledby: "confirm-heading",
                onkeydown: move |event| { if event.key() == Key::Escape { model.write().confirmation = Value::Null; } },
                h2 { id: "confirm-heading", "Confirm {action}" }
                dl {
                    dt { "Work item" } dd { "{text(&confirmation,\"label\")}" }
                    dt { "Project" } dd { "{text(&data.snapshot,\"project_label\")}" }
                    dt { "Daemon" } dd { code { "{data.daemon}" } }
                }
                div { class: "inline",
                    button { onclick: move |_| model.write().confirmation = Value::Null, "Cancel" }
                    button { id: "confirm-accept", class: "primary", disabled: !data.online || !data.pending.is_null(), onclick: move |_| {
                        let request = model.read().confirmation["request"].clone();
                        model.write().confirmation = Value::Null;
                        spawn_forever(submit(model, request));
                    }, "Confirm {action}" }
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
                button { class: "primary", disabled: settings_locked, onclick: move |_| { spawn(async move {
                    match request( json!({"op":"issue_invitation","role":"operator","ttl_seconds":300})).await {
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
                        button { onclick: move |_| model.write().invitation = Value::Null, "Hide invitation" }
                    }
                }
                h2 { "Trusted devices" }
                ul { class: "work-list",
                    for item in rows(&data.devices) {
                        {
                            let ID = text(item,"id").to_owned();
                            let label = text(item,"label").to_owned();
                            let edit = ID.clone();
                            let removing = ID.clone();
                            rsx! {
                                li { class: "device-row", key: "{ID}",
                                    div {
                                        strong { "{label}" }
                                        p { class: "muted", "{text(item,\"status\")}"
                                            if ID == data.device { " · This device" }
                                        }
                                        if let Some(seen) = item["last_seen"].as_f64() { p { class: "muted", "Last seen {display_time(seen)}" } }
                                    }
                                    if item["status"] == "active" {
                                        div { class: "inline",
                                            button { disabled: settings_locked, onclick: move |_| { selected.set(edit.clone()); rename.set(label.clone()); }, "Rename" }
                                            if ID != data.device {
                                                button { disabled: settings_locked, onclick: move |_| revoke.set(removing.clone()), "Revoke" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !selected.read().is_empty() {
                    label { r#for: "renaming", "New device name" }
                    input { id: "renaming", value: "{rename}", oninput: move |event| rename.set(event.value()) }
                    button { onclick: move |_| {
                        let payload = json!({"op":"rename_device","device_id":&*selected.read(),"label":&*rename.read()});
                        selected.set(String::new());
                        spawn(device_update(model, payload));
                    }, "Save name" }
                }
                if !revoke.read().is_empty() {
                    div { class: "confirmation",
                        p { "Revoke this device and end its remote access?" }
                        button { onclick: move |_| revoke.set(String::new()), "Cancel" }
                        button { onclick: move |_| {
                            let payload = json!({"op":"revoke_device","device_id":&*revoke.read()});
                            revoke.set(String::new());
                            spawn(device_update(model, payload));
                        }, "Confirm revocation" }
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
                        match request( json!({"op":"set_preferences","enabled":enabled})).await {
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
        match request( json!({"op":"outcome","project_id":pending["project_id"],"request_id":pending["request_id"]})).await {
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

fn open(mut model: Signal<Model>, kind: &str, item: &Value) {
    let target = item["id"].clone();
    model.write().detail_return = Some((remember_scroll(), format!("item-{}", text(item, "id"))));
    let project = model.read().selected.clone();
    let request_frame =
        json!({"op":"detail","project_id":project,"target":{"kind":kind,"id":target}});
    spawn(async move {
        match request(request_frame).await {
            Ok(value) => {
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
