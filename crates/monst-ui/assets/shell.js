const menu = document.querySelector("#project-menu");
const menuButton = document.querySelector("[data-project-menu-open]");
const shell = document.querySelector(".app-shell");
const sidebarToggle = document.querySelector("[data-sidebar-toggle]");
const inspectorToggles = document.querySelectorAll("[data-inspector-toggle]");
const inspectorDisclosure = document.querySelector("[data-inspector-disclosure]");
const handset = window.matchMedia("(max-width: 799px)");

const SIDEBAR_STORAGE_KEY = "monst.sidebar.collapsed";
const INSPECTOR_STORAGE_KEY = "monst.inspector.collapsed";

function readFlag(key) {
    try {
        return window.localStorage.getItem(key) === "true";
    } catch {
        return false;
    }
}

function writeFlag(key, value) {
    try {
        window.localStorage.setItem(key, value ? "true" : "false");
    } catch {
        // Ignore storage errors in restricted contexts.
    }
}

function applySidebarState(collapsed) {
    if (!shell) return;
    const effective = !handset.matches && collapsed;
    shell.classList.toggle("is-sidebar-collapsed", effective);
    if (sidebarToggle instanceof HTMLButtonElement) {
        sidebarToggle.setAttribute("aria-expanded", String(!effective));
        sidebarToggle.setAttribute("aria-label", effective ? "Expand sidebar" : "Collapse sidebar");
    }
}

function applyInspectorState(collapsed) {
    if (!shell) return;
    const effective = !handset.matches && collapsed;
    shell.classList.toggle("is-inspector-collapsed", effective);
    for (const button of inspectorToggles) {
        if (!(button instanceof HTMLButtonElement)) continue;
        button.setAttribute("aria-expanded", String(!effective));
        button.setAttribute("aria-label", effective ? "Show run context" : "Hide run context");
    }
    if (inspectorDisclosure instanceof HTMLDetailsElement) {
        inspectorDisclosure.open = !handset.matches;
    }
}

let sidebarCollapsed = readFlag(SIDEBAR_STORAGE_KEY);
let inspectorCollapsed = readFlag(INSPECTOR_STORAGE_KEY);
applySidebarState(sidebarCollapsed);
applyInspectorState(inspectorCollapsed);

if (sidebarToggle instanceof HTMLButtonElement) {
    sidebarToggle.addEventListener("click", () => {
        sidebarCollapsed = !sidebarCollapsed;
        writeFlag(SIDEBAR_STORAGE_KEY, sidebarCollapsed);
        applySidebarState(sidebarCollapsed);
    });
}

for (const button of inspectorToggles) {
    if (!(button instanceof HTMLButtonElement)) continue;
    button.addEventListener("click", () => {
        if (handset.matches && inspectorDisclosure instanceof HTMLDetailsElement) {
            inspectorDisclosure.open = !inspectorDisclosure.open;
            return;
        }
        inspectorCollapsed = !inspectorCollapsed;
        writeFlag(INSPECTOR_STORAGE_KEY, inspectorCollapsed);
        applyInspectorState(inspectorCollapsed);
    });
}

if (menu instanceof HTMLDialogElement && menuButton instanceof HTMLButtonElement) {
    menuButton.addEventListener("click", () => {
        menu.showModal();
        menuButton.setAttribute("aria-expanded", "true");
    });
    menu.addEventListener("close", () => {
        menuButton.setAttribute("aria-expanded", "false");
        if (handset.matches) menuButton.focus();
    });
    menu.addEventListener("keydown", (event) => {
        if (event.key !== "Tab" || event.ctrlKey || event.altKey || event.metaKey) return;
        const tabbable = [...menu.querySelectorAll("a[href], button, input, select, textarea, summary, [tabindex]")]
            .filter((element) => element.tabIndex >= 0 &&
                !element.matches(":disabled") &&
                (element.checkVisibility?.({ visibilityProperty: true }) ?? element.getClientRects().length > 0));
        const edge = event.shiftKey ? tabbable[0] : tabbable.at(-1);
        if (!edge || document.activeElement !== edge) return;
        event.preventDefault();
        const next = event.shiftKey ? tabbable.at(-1) : tabbable[0];
        next.focus();
    });
}

handset.addEventListener("change", () => {
    if (!handset.matches && menu instanceof HTMLDialogElement && menu.open) {
        menu.close();
    }
    applySidebarState(sidebarCollapsed);
    applyInspectorState(inspectorCollapsed);
});

document.addEventListener("keydown", (event) => {
    if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]")) {
        return;
    }
    if (menu instanceof HTMLDialogElement && menu.open) return;

    if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "b") {
        if (!handset.matches && sidebarToggle instanceof HTMLButtonElement) {
            event.preventDefault();
            sidebarCollapsed = !sidebarCollapsed;
            writeFlag(SIDEBAR_STORAGE_KEY, sidebarCollapsed);
            applySidebarState(sidebarCollapsed);
        }
        return;
    }

    if (event.key !== "/" || event.altKey || event.ctrlKey || event.metaKey) return;

    const search = document.querySelector("#spec-search-query, #shell-query");
    if (search?.getClientRects().length) {
        event.preventDefault();
        search.focus();
    }
});

for (const button of document.querySelectorAll("[data-tree-toggle]")) {
    const children = button.closest(".tree-node")?.querySelector(":scope > .tree-list");
    if (!children) continue;
    button.addEventListener("click", () => {
        const expanded = children.hidden;
        children.hidden = !expanded;
        button.setAttribute("aria-expanded", String(expanded));
    });
}
