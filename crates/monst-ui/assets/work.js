(() => {
    const root = document.querySelector("[data-work-root]");
    if (!root) return;

    const wsPath = root.getAttribute("data-ws-path");
    const project = root.getAttribute("data-project");
    if (!wsPath || !project) return;

    const activeRunId = root.getAttribute("data-active-run") || "";
    const streamBar = document.querySelector("[data-stream-bar]");
    const streamLabel = document.querySelector("[data-stream-label]");
    const streamTime = document.querySelector("[data-stream-time]");
    const seqLabel = document.querySelector("[data-stream-seq]");
    const topConns = document.querySelectorAll("[data-connection-status], .connection");
    const topConnLabels = document.querySelectorAll("[data-connection-label]");
    const convScroll = document.querySelector("[data-conversation-scroll]");
    const jumpBottomBtn = document.querySelector("[data-jump-bottom]");
    const buttons = () => document.querySelectorAll("[data-requires-daemon]");

    let lastSequence = Number(root.getAttribute("data-sequence") || "0");
    let retryDelay = 500;
    let socket = null;
    let commandCounter = 0;
    let awaitingSnapshot = false;

    function formatTime(ms) {
        if (!ms) return "pending";
        try {
            return new Date(Number(ms)).toLocaleTimeString();
        } catch {
            return String(ms);
        }
    }

    function setConnected(connected, timestampMs, sequence) {
        if (typeof sequence === "number" && !Number.isNaN(sequence)) {
            lastSequence = sequence;
            if (seqLabel) seqLabel.textContent = `seq ${sequence}`;
        }
        if (timestampMs && streamTime) {
            streamTime.textContent = `Last confirmed ${formatTime(timestampMs)}`;
        }
        if (streamBar) {
            streamBar.classList.toggle("is-disconnected", !connected);
        }
        if (streamLabel) {
            streamLabel.textContent = connected
                ? "Live daemon stream connected"
                : "Daemon disconnected — state frozen at last confirmed snapshot";
        }
        for (const conn of topConns) {
            conn.classList.toggle("is-offline", !connected);
        }
        for (const label of topConnLabels) {
            label.textContent = connected ? "Local daemon" : "Daemon unavailable";
        }
        for (const btn of buttons()) {
            const noCommand = btn.getAttribute("data-no-command") === "true";
            btn.disabled = !connected || noCommand;
        }
        const offlineChip = document.querySelector("[data-composer-offline]");
        if (offlineChip instanceof HTMLElement) {
            offlineChip.hidden = connected;
        }
    }

    function shortSha(commit) {
        return String(commit || "").slice(0, 8);
    }

    function formatState(state, blocker) {
        const pretty = String(state || "").replaceAll("_", " ");
        const capped = pretty ? pretty.charAt(0).toUpperCase() + pretty.slice(1) : "";
        if (state === "queued" && blocker && blocker.type) {
            return `${capped} (${blocker.type.replaceAll("_", " ")})`;
        }
        return capped;
    }

    function formatProvenance(provenance) {
        if (!provenance) return "System";
        if (provenance.type === "scheduler") return "Scheduler";
        if (provenance.type === "operator") return "Operator";
        if (provenance.type === "worker" && provenance.route) {
            return `Worker (${provenance.route.account} · ${provenance.route.model})`;
        }
        return "System";
    }

    function isNearBottom() {
        if (!convScroll) return false;
        const gap = convScroll.scrollHeight - convScroll.scrollTop - convScroll.clientHeight;
        return gap < 48;
    }

    function ensureEventList() {
        const thread = document.querySelector("[data-conversation-stream]");
        if (!thread) return null;
        let list = thread.querySelector("[data-event-list]");
        if (!list) {
            const empty = thread.querySelector(".chat-empty-stream");
            if (empty) empty.remove();
            list = document.createElement("ol");
            list.className = "chat-stream";
            list.setAttribute("aria-label", "Session activity stream");
            list.setAttribute("data-event-list", "true");
            const foot = thread.querySelector(".chat-stream-foot");
            if (foot) {
                thread.insertBefore(list, foot);
            } else {
                thread.appendChild(list);
            }
        }
        return list;
    }

    function appendConversationEvent(event) {
        if (!event || !activeRunId || event.run !== activeRunId) return;
        const list = ensureEventList();
        if (!list) return;
        if (list.querySelector(`[data-event-seq="${CSS.escape(String(event.sequence))}"]`)) return;

        const stickToBottom = isNearBottom();
        const item = document.createElement("li");
        item.setAttribute("data-event-seq", String(event.sequence));
        const kind = event.kind || {};
        const actor = formatProvenance(event.provenance);

        if (kind.type === "output") {
            item.className = "chat-turn is-worker";
            const head = document.createElement("header");
            head.className = "chat-turn-head";
            const role = document.createElement("span");
            role.className = "chat-role-badge is-worker";
            role.textContent = actor;
            const seqSpan = document.createElement("span");
            seqSpan.className = "mono";
            seqSpan.textContent = `#${event.sequence}`;
            const timeEl = document.createElement("time");
            timeEl.className = "mono";
            timeEl.textContent = formatTime(event.timestamp_ms);
            head.append(role, seqSpan, timeEl);
            const body = document.createElement("p");
            body.className = "chat-message-body";
            body.textContent = String(kind.text || "");
            item.append(head, body);
        } else if (kind.type === "checkpoint" && kind.checkpoint) {
            item.className = "chat-event is-checkpoint";
            const head = document.createElement("header");
            head.className = "chat-event-head";
            const title = document.createElement("strong");
            title.textContent = `Checkpoint: ${kind.checkpoint.step}`;
            const badge = document.createElement("span");
            badge.className = "work-badge";
            badge.textContent = kind.checkpoint.claim === "complete"
                ? "Claimed complete"
                : kind.checkpoint.claim === "failed"
                    ? "Claimed failed"
                    : "In progress";
            head.append(title, badge);
            const meta = document.createElement("div");
            meta.className = "work-row-sub mono";
            meta.textContent = `Snapshot ${shortSha(kind.checkpoint.snapshot)} · #${event.sequence}`;
            item.append(head, meta);
        } else if (kind.type === "decision" && kind.decision) {
            item.className = "chat-event is-decision";
            const head = document.createElement("header");
            head.className = "chat-event-head";
            const title = document.createElement("strong");
            title.textContent = `Decision · ${kind.decision.scope}`;
            const meta = document.createElement("span");
            meta.className = "mono work-row-sub";
            meta.textContent = `#${event.sequence} · ${actor}`;
            head.append(title, meta);
            const summary = document.createElement("p");
            summary.textContent = String(kind.decision.summary || "");
            item.append(head, summary);
        } else if (kind.type === "rate_limited") {
            item.className = "chat-event is-warning";
            const head = document.createElement("header");
            head.className = "chat-event-head";
            const title = document.createElement("strong");
            title.textContent = "Rate limited";
            const meta = document.createElement("span");
            meta.className = "mono work-row-sub";
            meta.textContent = `#${event.sequence} · ${actor}`;
            head.append(title, meta);
            const body = document.createElement("p");
            body.textContent = `${kind.reason || "Provider limited"} (resets at ms ${kind.until_ms || ""})`;
            item.append(head, body);
        } else {
            item.className = "chat-event is-system";
            const meta = document.createElement("span");
            meta.className = "mono work-row-sub";
            meta.textContent = `#${event.sequence} · ${actor}`;
            const summary = document.createElement("span");
            summary.className = "chat-event-summary";
            summary.textContent = formatEventSummary(kind);
            item.append(meta, summary);
        }

        list.appendChild(item);
        if (convScroll) {
            if (stickToBottom) {
                convScroll.scrollTop = convScroll.scrollHeight;
            } else if (jumpBottomBtn instanceof HTMLButtonElement) {
                jumpBottomBtn.hidden = false;
            }
        }
    }

    function formatEventSummary(kind) {
        switch (kind.type) {
            case "state_changed":
                return formatState(kind.state, kind.blocker);
            case "routed":
                if (kind.previous && kind.route) {
                    return `Failover ${kind.previous.account} -> ${kind.route.account} (${kind.route.model})`;
                }
                return kind.route ? `Routed to ${kind.route.account} (${kind.route.model})` : "Routed";
            case "checkpoint_rejected":
                return `Checkpoint rejected: ${kind.reason || "unknown"}`;
            case "integration_ready":
                return `Integration revalidated at ${shortSha(kind.commit)}`;
            case "usage":
                return kind.usage
                    ? `Usage: ${kind.usage.input_tokens} in / ${kind.usage.output_tokens} out`
                    : "Usage updated";
            default:
                return "Session event";
        }
    }

    function applySnapshot(snapshot) {
        setConnected(true, snapshot.timestamp_ms, snapshot.sequence);
        if (!Array.isArray(snapshot.runs)) return;
        for (const run of snapshot.runs) {
            for (const card of document.querySelectorAll(`[data-run-id="${CSS.escape(run.run)}"]`)) {
                const stateEl = card.querySelector("[data-run-state]");
                if (stateEl) stateEl.textContent = formatState(run.state, run.blocker);
                const cpEl = card.querySelector("[data-run-checkpoints]");
                if (cpEl) {
                    const claimed = (run.checkpoints || []).filter((c) => c.claim === "complete").length;
                    const total = (run.checkpoints || []).length;
                    cpEl.textContent = cpEl.closest(".work-thread-link")
                        ? `${claimed}/${total}`
                        : `${claimed} / ${total} claimed`;
                }
                const spendEl = card.querySelector("[data-run-spend]");
                if (spendEl && run.usage) {
                    spendEl.textContent = `$${(run.usage.cost_microusd / 1_000_000).toFixed(4)}`;
                }
            }
            if (run.run === activeRunId) {
                const activeBadge = document.querySelector("[data-active-run-state]");
                if (activeBadge) activeBadge.textContent = formatState(run.state, run.blocker);
                if (Array.isArray(run.events)) {
                    for (const ev of run.events) appendConversationEvent(ev);
                }
            }
        }
    }

    function connect() {
        const proto = location.protocol === "https:" ? "wss:" : "ws:";
        const url = `${proto}//${location.host}${wsPath}`;
        try {
            socket = new WebSocket(url);
        } catch {
            scheduleReconnect();
            return;
        }

        socket.addEventListener("open", () => {
            retryDelay = 500;
            if (awaitingSnapshot && streamLabel) {
                streamLabel.textContent = "Reconnecting — awaiting authoritative daemon snapshot";
            }
        });

        socket.addEventListener("message", (event) => {
            let frame;
            try {
                frame = JSON.parse(event.data);
            } catch {
                return;
            }
            if (frame.type === "snapshot" && frame.snapshot) {
                awaitingSnapshot = false;
                applySnapshot(frame.snapshot);
            } else if (frame.type === "event" && frame.event) {
                if (awaitingSnapshot) return;
                setConnected(true, frame.event.timestamp_ms, frame.event.sequence);
                appendConversationEvent(frame.event);
                if (frame.event.kind && frame.event.kind.type === "state_changed") {
                    for (const card of document.querySelectorAll(`[data-run-id="${CSS.escape(frame.event.run)}"]`)) {
                        const stateEl = card.querySelector("[data-run-state]");
                        if (stateEl) {
                            stateEl.textContent = formatState(
                                frame.event.kind.state,
                                frame.event.kind.blocker
                            );
                        }
                    }
                    if (frame.event.run === activeRunId) {
                        const activeBadge = document.querySelector("[data-active-run-state]");
                        if (activeBadge) {
                            activeBadge.textContent = formatState(
                                frame.event.kind.state,
                                frame.event.kind.blocker
                            );
                        }
                    }
                }
            }
        });

        socket.addEventListener("close", () => {
            awaitingSnapshot = true;
            setConnected(false, null, lastSequence);
            scheduleReconnect();
        });

        socket.addEventListener("error", () => {
            awaitingSnapshot = true;
            setConnected(false, null, lastSequence);
        });
    }

    function scheduleReconnect() {
        const wait = retryDelay;
        retryDelay = Math.min(8000, retryDelay * 2);
        window.setTimeout(connect, wait);
    }

    if (convScroll) {
        convScroll.scrollTop = convScroll.scrollHeight;
        convScroll.addEventListener("scroll", () => {
            if (jumpBottomBtn instanceof HTMLButtonElement && isNearBottom()) {
                jumpBottomBtn.hidden = true;
            }
        });
    }
    if (jumpBottomBtn instanceof HTMLButtonElement && convScroll) {
        jumpBottomBtn.addEventListener("click", () => {
            convScroll.scrollTop = convScroll.scrollHeight;
            jumpBottomBtn.hidden = true;
        });
    }

    const composer = document.querySelector("[data-work-composer]");
    if (composer instanceof HTMLFormElement) {
        const input = composer.querySelector("[data-composer-input]");
        const select = composer.querySelector("[data-composer-select]");
        const menu = composer.querySelector("[data-composer-menu]");
        const feedback = composer.querySelector("[data-composer-feedback]");
        const actionInput = composer.querySelector("[data-composer-action]");
        const targetInput = composer.querySelector("[data-composer-target]");
        const reqInput = composer.querySelector("[data-composer-request-id]");
        const submitBtn = composer.querySelector("[data-composer-submit]");
        const items = menu ? Array.from(menu.querySelectorAll("[data-cmd-action]")) : [];

        function setFeedback(message) {
            if (!(feedback instanceof HTMLElement)) return;
            feedback.textContent = message || "";
            feedback.hidden = !message;
        }

        function applyCommand(action, target, label, baseRequestId) {
            if (actionInput instanceof HTMLInputElement) actionInput.value = action;
            if (targetInput instanceof HTMLInputElement) targetInput.value = target;
            if (reqInput instanceof HTMLInputElement) {
                commandCounter += 1;
                reqInput.value = `${baseRequestId}-${commandCounter}`;
            }
            if (submitBtn instanceof HTMLButtonElement && label) {
                submitBtn.textContent = label;
            }
            if (select instanceof HTMLSelectElement) {
                const key = `${action}:${target}`;
                for (const opt of select.options) {
                    if (opt.value === key) {
                        select.value = key;
                        break;
                    }
                }
            }
            setFeedback("");
        }

        function visibleItems() {
            return items.filter((item) => !item.hidden);
        }

        function openMenu(query) {
            if (!(menu instanceof HTMLElement) || !(input instanceof HTMLInputElement)) return;
            const needle = query.trim().toLowerCase();
            let firstVisible = null;
            for (const item of items) {
                const slash = (item.getAttribute("data-cmd-slash") || "").toLowerCase();
                const label = (item.getAttribute("data-cmd-label") || "").toLowerCase();
                const matches = !needle || slash.includes(needle) || label.includes(needle);
                item.hidden = !matches;
                item.classList.remove("is-active");
                if (matches && !firstVisible) firstVisible = item;
            }
            if (firstVisible) firstVisible.classList.add("is-active");
            const hasMatches = Boolean(firstVisible);
            menu.hidden = !hasMatches;
            input.setAttribute("aria-expanded", String(hasMatches));
        }

        function closeMenu() {
            if (!(menu instanceof HTMLElement) || !(input instanceof HTMLInputElement)) return;
            menu.hidden = true;
            input.setAttribute("aria-expanded", "false");
        }

        function selectMenuItem(item) {
            const action = item.getAttribute("data-cmd-action") || "";
            const target = item.getAttribute("data-cmd-target") || "";
            const label = item.getAttribute("data-cmd-label") || "";
            const req = item.getAttribute("data-cmd-request-id") || "ui-cmd";
            const slash = item.getAttribute("data-cmd-slash") || "";
            applyCommand(action, target, label, req);
            if (input instanceof HTMLInputElement) input.value = slash;
            closeMenu();
        }

        for (const item of items) {
            item.addEventListener("click", () => {
                selectMenuItem(item);
                if (input instanceof HTMLInputElement) input.focus();
            });
        }

        if (select instanceof HTMLSelectElement) {
            select.addEventListener("change", () => {
                const [action, target] = select.value.split(":", 2);
                const selected = select.options[select.selectedIndex];
                const label = selected?.getAttribute("data-cmd-label") || selected?.textContent || "Run command";
                const req = selected?.getAttribute("data-cmd-request-id") || "ui-cmd";
                if (action && target) {
                    applyCommand(action, target, label, req);
                    if (input instanceof HTMLInputElement) input.value = "";
                    closeMenu();
                }
            });
        }

        if (input instanceof HTMLInputElement) {
            input.addEventListener("input", () => {
                setFeedback("");
                const value = input.value;
                if (value.startsWith("/")) {
                    openMenu(value);
                } else {
                    closeMenu();
                }
            });

            input.addEventListener("keydown", (event) => {
                if (menu instanceof HTMLElement && !menu.hidden) {
                    const shown = visibleItems();
                    const activeIdx = shown.findIndex((item) => item.classList.contains("is-active"));
                    if (event.key === "ArrowDown") {
                        event.preventDefault();
                        const next = shown[(activeIdx + 1) % Math.max(1, shown.length)];
                        for (const item of shown) item.classList.remove("is-active");
                        if (next) next.classList.add("is-active");
                        return;
                    }
                    if (event.key === "ArrowUp") {
                        event.preventDefault();
                        const prev = shown[(activeIdx - 1 + shown.length) % Math.max(1, shown.length)];
                        for (const item of shown) item.classList.remove("is-active");
                        if (prev) prev.classList.add("is-active");
                        return;
                    }
                    if (event.key === "Escape") {
                        event.preventDefault();
                        closeMenu();
                        return;
                    }
                    if (event.key === "Enter" || event.key === "Tab") {
                        const chosen = shown[Math.max(0, activeIdx)];
                        if (chosen) {
                            const slash = (chosen.getAttribute("data-cmd-slash") || "").toLowerCase();
                            const typed = input.value.trim().toLowerCase();
                            if (event.key === "Tab" || typed !== slash) {
                                event.preventDefault();
                                selectMenuItem(chosen);
                                return;
                            }
                        }
                    }
                }
                if (event.key === "Enter" && !input.value.trim()) {
                    event.preventDefault();
                    setFeedback("Type a /command or click the submit button to execute the selected approved action.");
                }
            });
        }

        composer.addEventListener("submit", (event) => {
            if (!(input instanceof HTMLInputElement)) return;
            const raw = input.value.trim();
            if (!raw) {
                if (!actionInput?.value || !targetInput?.value) {
                    event.preventDefault();
                    setFeedback("No approved session command is available in the current state.");
                }
                return;
            }
            const normalized = raw.toLowerCase();
            const matched = items.find((item) => {
                const slash = (item.getAttribute("data-cmd-slash") || "").toLowerCase();
                return slash === normalized;
            });
            if (!matched) {
                event.preventDefault();
                setFeedback(
                    "Freeform worker chat is not supported in E5. Choose an approved task or type /start <task>, /pause, /resume, /integrate, or /cancel."
                );
                input.focus();
                return;
            }
            selectMenuItem(matched);
        });
    }

    connect();
})();
