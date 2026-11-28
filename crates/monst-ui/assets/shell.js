document.addEventListener("keydown", (event) => {
    if (
        event.key !== "/" || event.altKey || event.ctrlKey || event.metaKey ||
        event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]")
    ) return;

    const search = document.querySelector("#shell-query");
    if (search) {
        event.preventDefault();
        search.focus();
    }
});
