# Monst Remote

The Tauri 2 desktop and handset targets package the same dark Dioxus 0.7 WASM bundle. Desktop uses a collapsible left feature sidebar with accessible labels in the icon rail. On handset, a compact bottom bar opens **Live work**, **Needs review**, and **Devices**. **Menu** opens a near-full-height, scrolling drawer with sessions grouped by project and the daemon connection controls. Live work opens as a list with an accessible graph alternate. Selecting a session, task, or review opens an activity column with a collapsible Context disclosure and controls limited to authorized operations. The main window uses the bundled assets and calls Rust for iroh, device key storage, app-private snapshots, incoming OS links, notifications, and supported biometric unlock. Follow the service guide to configure a daemon and get the first invitation. [Remote service guide](../../docs/remote-service.md)

## Build the web bundle

Install the `wasm32-unknown-unknown` Rust target and `wasm-bindgen-cli 0.2.130`, which matches the web lockfile. Run these commands from the checkout root.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.130
apps/tauri/build-web.sh
```

## Open the synthetic preview

```sh
python3 -m http.server 4178 --bind 127.0.0.1 --directory apps/tauri/dist
```

Open `http://127.0.0.1:4178`. **Try an expired code** displays the expired fixture. **Open sample project** enters a synthetic project. Adding `?fixture=interrupt` drops the connection after an intent reaches the sample runtime so **Reconnect** can reconcile it. The `?fixture=revoked` case revokes the sample device on refresh. The preview uses in-memory fixtures and never connects to a Monst daemon.

With Playwright and Chromium available, the smoke test covers 390 px and 1280 px viewports. It checks the collapsible desktop icon rail, direct handset destinations, the grouped session drawer and its keyboard focus behavior, the list and graph views, the collapsible Context disclosure, authorized operations, project and daemon confirmation, interrupted intent recovery, and scanning a screenshot of the expired fixture QR. Set `PLAYWRIGHT_MODULE` to an installed module path if it is outside the checkout. Set `CHROMIUM_PATH` for a system browser. Set `AXE_SCRIPT` to the axe-core 4.11.1 `axe.min.js` file to run the CI accessibility checks locally. Optional captures use fixture data only. Set a short temporary directory such as `TMPDIR=/tmp` if Chromium cannot create its profile socket.

```sh
CHROMIUM_PATH=/usr/bin/chromium node apps/tauri/preview-test.mjs
```

## CI evidence

The workspace Rust gate checks local direct and relay-only iroh paths, authenticated controls, invitation expiry and consumption, durable identity/registry state, and a typed loopback session bridge. The **Remote client quality gate** builds the shared bundle, runs Chromium at handset and desktop widths, and runs the Linux Tauri tests. The browser checks the desktop rail, the compact dark handset bottom bar, the independently scrolling drawer, focus and filters, activity and contextual operations, and horizontal overflow. Axe flags serious or critical WCAG 2.0 and 2.1 A/AA violations on Live work at both widths and in the open handset drawer.

Set `MONST_PREVIEW_CAPTURE` to save the same synthetic fixture screens uploaded by CI.

| Capture files | Viewports | Canonical criterion and evidence |
| --- | --- | --- |
| `expired-390.png`, `expired-1280.png` | 390 × 850 and 1280 × 850 | `E8.TS2.T1.AC1`. Expired invitation and recovery in the discoverable pairing screen. The browser test also decodes the fixture QR. |
| `work-390.png`, `work-1280.png` | 390 × 850 and 1280 × 850 | `E8.TS3.T1.AC1`, `E8.TS3.T1.AC3`. Live work list with a Graph alternate. The handset bottom bar and desktop sidebar show the paired client's available destinations. |
| `sidebar-collapsed-1280.png`, `handset-sheet-390.png` | 1280 × 850 and 390 × 850 | `E8.TS3.T1.AC1`, `E8.TS3.T1.AC3`. Collapsed desktop icon rail and handset Menu drawer with grouped sessions and daemon status. |
| `run-detail-390.png`, `run-detail-1280.png`, `review-composer-390.png`, `review-composer-1280.png` | 390 × 850 and 1280 × 850 | `E8.TS3.T1.AC1`, `E8.TS3.T1.AC3`. Activity feed, Context disclosure, authorized operations, and review reason composer. The handset bottom bar indicates the current view. |
| `offline-390.png`, `offline-1280.png` | 390 × 850 and 1280 × 850 | `E8.TS1.T1.AC2`, `E8.TS3.T1.AC1`. Cached rows retain their confirmation time and session controls wait for reconciliation. Reconnect is available from Menu on handset. |
| `revoked-390.png`, `revoked-1280.png` | 390 × 850 and 1280 × 850 | `E8.TS2.T1.AC2`. A revoked response clears the cached workspace and returns to pairing. |

The Chromium captures contain synthetic content only. The local Linux smoke capture `e8-native-entry.png` is an empty Tauri pairing screen at 1180 × 820 on a 1280 × 900 Xvfb display and supports `E8.TS3.T1.AC1` and `E8.TS2.T1.AC1`. A separate uncaptured Tauri smoke paired to a local iroh daemon and verified that the authorized device and pinned address were persisted. Physical camera, push and biometric verification and the seven-day gate require separate evidence. [E8 specifications](../../specs/E8-remote/spec.md)

## Build the installed client

On Linux with the Tauri GTK 3 and WebKitGTK 4.1 development libraries available, build the shared assets and run the native crate.

```sh
apps/tauri/build-web.sh
cargo run --locked --manifest-path apps/tauri/src-tauri/Cargo.toml
```

An isolated SDK can supply `PKG_CONFIG` and `PKG_CONFIG_PATH` for the development metadata and `LD_LIBRARY_PATH` and `LIBRARY_PATH` for the libraries. Running under Xvfb also needs the WebKit subprocesses at their compiled-in paths. Use the Tauri CLI from `apps/tauri` to initialize and build Android or iOS with the corresponding Android SDK/NDK or Xcode. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

Pair using the code or the QR image picker. Mobile WebViews can offer camera capture through the picker. Confirm the displayed daemon identity before enrolling. The app keeps a persistent device key and a pinned daemon address. Revocation discards the protected state and rotates the device identity. Reconnecting checks any pending intent with the original request ID and refreshes the authorized project view.

The native app accepts `monst://remote/projects/<project>/<session|run|review>/<id>` through the OS deep-link plugin. The daemon authorizes the target before it opens. With eligible preferences, **Show system notification** requests a generic local OS notification. Supported tap events resolve an opaque local record and authorize the target again. A push provider, background delivery, and delivery-to-tap evidence remain outside this local integration. Android and iOS use the Tauri biometric plugin when the OS reports availability. Enrollment and prompts still need verification on physical devices. [Deep links](https://v2.tauri.app/plugin/deep-linking/), [Notifications](https://v2.tauri.app/plugin/notification/), [Biometrics](https://v2.tauri.app/plugin/biometric/)

## Workspace screenshots

| Surface | Desktop | Handset | What to review |
| --- | --- | --- | --- |
| E2 spec browser on PR #2 | [Spec graph, 1440 × 900](../../docs/screenshots/e2/spec-graph.png) | [Spec detail, 390 × 844](../../docs/screenshots/e2/spec-handset.png) | Static trace and the accessible spec hierarchy in the E2 build. `E2.TS3.T1.AC1`, `E2.TS3.T2.AC1` |
| E5 local workbench | [Session activity, 1440 × 1000](../../docs/screenshots/e5/work-session.png) · [Work graph](../../docs/screenshots/e5/work-graph.png) · [Collapsed rail](../../docs/screenshots/e5/work-sidebar-collapsed.png) | [Session and bottom bar, 390 × 844](../../docs/screenshots/e5/work-handset.png) · [Project-grouped drawer](../../docs/screenshots/e5/work-handset-drawer.png) | Checkpoint and worker activity, the approved-command composer, direct handset destinations, and a scrolling session drawer. `E5.TS3.T1.AC1`, `E5.TS3.T1.AC2` |
| E8 paired client | [Activity and context, 1280 × 850](../../docs/screenshots/e8/run-detail-1280.png) · [Collapsed rail](../../docs/screenshots/e8/sidebar-collapsed-1280.png) | [Live work and bottom bar, 390 × 850](../../docs/screenshots/e8/work-390.png) · [Menu and grouped sessions](../../docs/screenshots/e8/handset-sheet-390.png) · [Session activity](../../docs/screenshots/e8/run-detail-390.png) · [Review composer](../../docs/screenshots/e8/review-composer-390.png) · [Offline snapshot](../../docs/screenshots/e8/offline-390.png) | Paired work with optional context, direct handset destinations, and controls scoped to the selected daemon. `E8.TS3.T1.AC1`, `E8.TS3.T1.AC3` |

E5 captures use a temporary Git project and a fixture worker. E8 screenshots use
the browser's synthetic paired project. The separate [runtime integration
test](../../crates/monst-daemon/tests/remote_bridge.rs) exercises the actual
iroh path, authorized commands, and restart recovery.

Compare the desktop project rail and thread inspector with the pinned T3 Code screenshot. Monst adds spec and worker graphs to the workspace and moves handset navigation to the bottom bar. [T3 Code design reference](https://github.com/pingdotgg/t3code/blob/66c4b889e26b103b825469669bb61c2f08e264e3/apps/marketing/src/assets/app-desktop.webp)
