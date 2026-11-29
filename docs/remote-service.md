# Run the Monst remote listener

Linux systemd is the supported service path. The remote listener and the E5 runtime may run as separate processes while sharing the configured local data root. Use one root per daemon, with separate subdirectories for E8 state, the session runtime, index, and any available sealed store. Point the E5 runtime at its existing index, runtime and checkout configuration. The remote process neither creates worktrees nor restores session commands from client cache.

## Configure the service

1. Build `monstd` and `monstd-remote` with `cargo build --locked --release --bin monstd --bin monstd-remote`. Install both binaries under `/usr/local/bin` or set their actual paths in the units.
2. Create a dedicated local `monst` service account with access to its configured runtime data and checkout. Install `services/monstd.service` and `services/monstd-remote.service` into the systemd unit directory. Set `MONST_PROJECT_PATH` and `MONST_SESSIONS_FILE` in `/etc/monst/daemon.env`. Configure `state_directory` and `worktree_directory` in that session manifest under `/var/lib/monst`. Configure the optional `/etc/monst/remote.env`, including the loopback session bridge. [Bridge registration](remote-bridge.md)
3. Enable and start the listener with `sudo systemctl enable --now monstd-remote.service`. The listener starts the companion daemon and stores its identity, pairing registry, projects, and preferences in `/var/lib/monst/remote`. The project and trace indexes live directly under `/var/lib/monst`. Service logs are available with `journalctl -u monstd-remote.service`.
4. Register a project using the exact E5 project slug. Run `sudo -u monst monstd-remote register --data-dir /var/lib/monst sample "Sample project"`. Multiple project slugs can share one listener. Re-register a slug to update its display label.
5. Make the first short-lived administrator invitation using `sudo -u monst monstd-remote invite --data-dir /var/lib/monst 300` in a private terminal. Open **Pair a device** in the client and enter the returned invitation. Compare the displayed daemon identity to the value from `sudo -u monst monstd-remote identity --data-dir /var/lib/monst` before confirming. In a trusted client, open **Devices** to invite, rename, or revoke another device.

The local commands use an owner-only Unix socket. Creation of administrator invitations through this socket requires the daemon’s OS account or root. Each remote invitation has one successful enrollment and expires within 15 minutes. Treat its QR and manual forms as bearer secrets. Only share them out of band with the intended device and keep them out of logs and captures.

## Restart and connection recovery

Keep the data directory across restarts. Losing its identity invalidates the daemon association on paired clients. Losing the registry requires re-enrollment. Retain the E5 runtime root and checkout to keep snapshots, receipts, and worktree ownership. The owner lock rejects a second listener on the same remote state directory.

Iroh uses authenticated QUIC with the daemon identity pinned by the pairing client. The relay forwards encrypted packets. Default service settings allow direct connections and remote access over iroh relays. The fixed UDP port gives a stable direct address across service restarts on the same host. Local direct-only operation can set `MONST_REMOTE_DIRECT_ONLY=1`; remote reachability then depends on network routing and firewall policy.

If the transport cannot reach the daemon, reconnect after restoring the network or checking the listener. A reachable listener that reports the session bridge unavailable needs the local runtime or bridge restored. A revoked device must discard protected cached views as soon as it receives the revocation response. An interrupted session intent keeps its request ID and reconciles with the live runtime before another submission.

## Gate evidence

The cross-process restart test starts both binaries against a shared data root and verifies that the enrolled device, paused session, checkpoint, and original request receipt survive restart. A transient Linux systemd user service also preserved the listener identity and its registered project on restart. The repository's two packaged system units still need an installed-service check. [Cross-process restart test](../crates/monst-daemon/tests/remote_bridge.rs)

Local transport and deterministic fixtures are development evidence. The acceptance record still needs a full week of Monst work from a phone and a laptop away from the daemon host, authorized controls and review where available, and recovered connectivity or notification evidence. Record dates, daemon and client versions, and outcomes using redacted identities. Keep real device QR, lock-screen delivery and biometric evidence pending until tested on supported physical devices.
