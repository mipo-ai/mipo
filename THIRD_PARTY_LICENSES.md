# Third-Party Software Notices and Licenses

MIPO HUB Open Core incorporates or draws design inspiration from third-party open-source components under their respective licenses:

## C++ / Desktop Framework
- **Qt 6** (`Qt6::Core`, `Qt6::Gui`, `Qt6::Qml`, `Qt6::Quick`, `Qt6::QuickControls2`, `Qt6::Network`, `Qt6::WebEngineQuick` optional on macOS/Linux): Licensed under **LGPL-3.0** / commercial Qt terms (dynamically linked in distributed desktop bundles; source unmodified).
- **Microsoft Edge WebView2 SDK Header** (`frontend-qt/third_party/webview2/`): Licensed under the **BSD 3-Clause** license (`frontend-qt/third_party/webview2/LICENSE.txt`).

## Rust Dependencies (`frontend-qt/service/Cargo.lock` & `frontend-qt/sidecars/Cargo.toml`)
- Majority of crates (`serde`, `reqwest`, `tokio`, `sha2`, `rcgen`, `flate2`, `tar`, `zip`, `chrono`, `uuid`, `tempfile`, etc.) are permissively licensed under **MIT**, **Apache-2.0**, **BSD-2-Clause**, **BSD-3-Clause**, **ISC**, or **Zlib**.
- **Strong Copyleft (GPL / AGPL)**: `0` crates.
- **Weak Copyleft (MPL-2.0)**: `option-ext 0.2.0` (dynamically compatible under Apache-2.0 when unmodified; source link retained per MPL-2.0).
- Full crate license metadata can be audited at any time via `cargo metadata --locked --manifest-path frontend-qt/service/Cargo.toml`.

## Official Sub-Apps Open-Source Attribution & Design References
- **openIDE (`mipo.openide`)**: Adapted from **OpenIDEA** (`l0ng-ai/openidea`, **Apache-2.0**), built atop JetBrains IntelliJ Platform (**Apache-2.0**) and Visual Studio Code Simplified Chinese terms (`microsoft/vscode-loc`, **MIT**); see `frontend-qt/apps/_devkit/openide-subapp/NOTICE`.
- **全栈环境工坊 / MIPO DevStack (`mipo.devstack`)**: Clean-room Qt Quick + Rust sidecar implementation inspired by **FlyEnv** (`xpf0000/FlyEnv`, **MIT**); uses `rcgen` (**MIT / Apache-2.0**), `reqwest`, `flate2`, `tar`, and `zip`.
- **开源软件商店 / MIPO OpenStore (`mipo.openstore`)**: Clean-room Qt Quick + Rust sidecar implementation inspired by **Komi Store** (`komi-store/komi-store`, formerly `rainxchzed/Github-Store`, **Apache-2.0**) with **Obtainium**-compatible (`ImranR98/Obtainium`, **GPL-3.0**) JSON schema interoperability.
- **星幕影院 / MIPO StreamTV (`mipo.streamtv`)**: Clean-room Qt Quick + Rust sidecar player inspired by **PandaTv** (`7788dev/PandaTv`, **MIT**); embedded player loads user-configured M3U/TXT/TVBox sources with `hls.js` (**Apache-2.0**).
- **远程桌面 / MIPO Remote (`mipo.remote`)**: Clean-room Rust + Qt Quick remote controller referencing multi-mode remote desktop & relay architecture patterns from **RustDesk** (`rustdesk/rustdesk`, **AGPL-3.0**) without copying AGPL code.
- **Concat 视频剪辑 (`mipo.concat`)**: Invokes user-installed **FFmpeg** CLI locally via sandboxed subprocess.
- **MIPO 浏览器 (`mipo.browser`)**: Uses Qt WebEngine / Windows Edge WebView2 (`BSD-3-Clause`).
- **其他官方子应用** (`mipo.design`, `mipo.mindmap`, `mipo.photo`, `mipo.devproxy`, `mipo.appguard`, `mipo.gcompute`, `mipo.loadtest`, `mipo.netcatty`, `mipo.sniffer`, `mipo.solidcraft`, `mipo.emulator`): Clean-room Qt Quick and Rust sidecar implementations under **Apache-2.0**.

## UI Icons & Brand Assets
- UI vector glyphs in `frontend-qt/qml/assets/icons/` (excluding custom `win-*.svg` window caption icons and brand logo `mipo-mark-inverse.svg` / `assets/mipo-*`): Derived from permissive **ISC**-licensed vector icon geometry.
- Custom MIPO HUB brand logos and assets (`assets/mipo-*`, `qml/assets/mipo-mark-inverse.svg`) are Apache-2.0 for redistribution of verbatim Open Core builds, while MIPO HUB trademarks remain subject to Section 6 of the Apache License 2.0.
