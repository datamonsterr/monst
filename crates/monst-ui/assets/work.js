(() => {
    const root = document.querySelector("[data-work-root]");
    if (!root) return;

    const wsPath = root.getAttribute("data-ws-path");
    const project = root.getAttribute("data-project");
    if (!wsPath || !project) return;

    const streamBar = document.querySelector("[data-stream-bar]");
    const streamLabel = document.querySelector("[data-stream-label]");
    const streamTime = document.querySelector("[data-stream-time]");
    const seqLabel = document.querySelector("[data-stream-seq]");
    const topConn = document.querySelector(".connection");
    const buttons = () => document.querySelectorAll("[data-requires-daemon]");

    let lastSequence = Number(root.getAttribute("data-sequence") || "0");
    let retryDelay = 500;
    let socket = null;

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
        if (topConn) {
            topConn.classList.toggle("is-offline", !connected);
        }
        for (const btn of buttons()) {
            btn.disabled = !connected;
        }
    }

    function applySnapshot(snapshot) {
        setConnected(true, snapshot.timestamp_ms, snapshot.sequence);
        if (!Array.isArray(snapshot.runs)) return;
        for (const run of snapshot.runs) {
            const card = document.querySelector(`[data-run-id="${CSS.escape(run.run)}"]`);
            if (!card) continue;
            const stateEl = card.querySelector("[data-run-state]");
            if (stateEl) stateEl.textContent = formatState(run.state, run.blocker);
            const cpEl = card.querySelector("[data-run-checkpoints]");
            if (cpEl) {
                const claimed = (run.checkpoints || []).filter((c) => c.claim === "complete").length;
                cpEl.textContent = `${claimed} / ${(run.checkpoints || []).length} claimed`;
            }
            const spendEl = card.querySelector("[data-run-spend]");
            if (spendEl && run.usage) {
                spendEl.textContent = `$${(run.usage.cost_microusd / 1_000_000).toFixed(4)}`;
            }
        }
    }

    function formatState(state, blocker) {
        const pretty = String(state || "").replaceAll("_", " ");
        const capped = pretty ? pretty.charAt(0).toUpperCase() + pretty.slice(1) : "";
        if (state === "queued" && blocker && blocker.type) {
            return `${capped} (${blocker.type.replaceAll("_", " ")})`;
        }
        return capped;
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
            setConnected(true, null, lastSequence);
        });

        socket.addEventListener("message", (event) => {
            let frame;
            try {
                frame = JSON.parse(event.data);
            } catch {
                return;
            }
            if (frame.type === "snapshot" && frame.snapshot) {
                applySnapshot(frame.snapshot);
            } else if (frame.type === "event" && frame.event) {
                setConnected(true, frame.event.timestamp_ms, frame.event.sequence);
                if (frame.event.kind && frame.event.kind.type === "state_changed") {
                    const card = document.querySelector(`[data-run-id="${CSS.escape(frame.event.run)}"]`);
                    if (card) {
                        const stateEl = card.querySelector("[data-run-state]");
                        if (stateEl) {
                            stateEl.textContent = formatState(
                                frame.event.kind.state,
                                frame.event.kind.blocker
                            );
                        }
                    }
                }
            }
        });

        socket.addEventListener("close", () => {
            setConnected(false, null, lastSequence);
            scheduleReconnect();
        });

        socket.addEventListener("error", () => {
            setConnected(false, null, lastSequence);
        });
    }

    function scheduleReconnect() {
        const wait = retryDelay;
        retryDelay = Math.min(8000, retryDelay * 2);
        window.setTimeout(connect, wait);
    }

    connect();
})();
