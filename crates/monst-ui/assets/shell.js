const menu = document.querySelector("#project-menu");
const menuButton = document.querySelector("[data-project-menu-open]");
const handset = window.matchMedia("(max-width: 799px)");

if (menu instanceof HTMLDialogElement && menuButton instanceof HTMLButtonElement) {
    menuButton.addEventListener("click", () => {
        menu.showModal();
        menuButton.setAttribute("aria-expanded", "true");
    });
    menu.addEventListener("close", () => {
        menuButton.setAttribute("aria-expanded", "false");
        if (handset.matches) menuButton.focus();
    });
    handset.addEventListener("change", () => {
        if (!handset.matches && menu.open) menu.close();
    });
}

document.addEventListener("keydown", (event) => {
    if (
        event.key !== "/" || event.altKey || event.ctrlKey || event.metaKey || menu?.open ||
        event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]")
    ) return;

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
