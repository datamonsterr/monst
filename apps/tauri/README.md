# Monst Remote

The Tauri 2 desktop and handset targets package the same dark Dioxus 0.7 WASM bundle. The handset opens the project-grouped session list with destinations in the bottom safe area. The main window uses the bundled assets and calls Rust for iroh, device key storage, app-private snapshots, incoming OS links, notifications, and supported biometric unlock. Follow the service guide to configure a daemon and get the first invitation. [Remote service guide](../../docs/remote-service.md)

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

Open `http://127.0.0.1:4178`. **Try an expired code** displays the expired fixture. **Open sample project** enters a synthetic project. Adding `?fixture=interrupt` simulates losing the connection after an intent reaches the sample runtime so that **Reconnect** can reconcile the original request. The preview uses in-memory fixtures and never connects to a Monst daemon.

With Playwright and Chromium available, the smoke test covers 390 px and 1280 px viewports. It checks the list-first default, keyboard focus on return, review details, project and daemon confirmation, interrupted intent recovery, and scanning a screenshot of the expired fixture QR. Set `PLAYWRIGHT_MODULE` to an installed module path if it is outside the checkout. Set `CHROMIUM_PATH` for a system browser. Optional captures use fixture data only. Set a short temporary directory such as `TMPDIR=/tmp` if Chromium cannot create its profile socket.

```sh
CHROMIUM_PATH=/usr/bin/chromium node apps/tauri/preview-test.mjs
```

## Build the installed client

On Linux with the Tauri GTK 3 and WebKitGTK 4.1 development libraries available, build the shared assets and run the native crate.

```sh
apps/tauri/build-web.sh
cargo run --locked --manifest-path apps/tauri/src-tauri/Cargo.toml
```

An isolated SDK can supply `PKG_CONFIG` and `PKG_CONFIG_PATH` for the development metadata and `LD_LIBRARY_PATH` and `LIBRARY_PATH` for the libraries. Running under Xvfb also needs the WebKit subprocesses at their compiled-in paths. Use the Tauri CLI from `apps/tauri` to initialize and build Android or iOS with the corresponding Android SDK/NDK or Xcode. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

Pair using the code or the QR image picker. Mobile WebViews can offer camera capture through the picker. Confirm the displayed daemon identity before enrolling. The app keeps a persistent device key and a pinned daemon address. Revocation discards the protected state and rotates the device identity. Reconnecting checks any pending intent with the original request ID and refreshes the authorized project view.

The native app accepts `monst://remote/projects/<project>/<session|run|review>/<id>` through the OS deep-link plugin. The daemon authorizes the target before it opens. With eligible preferences, **Show system notification** requests a generic local OS notification. Supported tap events resolve an opaque local record and authorize the target again. A push provider, background delivery, and delivery-to-tap evidence remain outside this local integration. Android and iOS use the Tauri biometric plugin when the OS reports availability. Enrollment and prompts still need verification on physical devices. [Deep links](https://v2.tauri.app/plugin/deep-linking/), [Notifications](https://v2.tauri.app/plugin/notification/), [Biometrics](https://v2.tauri.app/plugin/biometric/)
