# Third-Party Software Notices and Licenses

MIPO Open Core incorporates third-party open-source components under their respective licenses:

## C++ / Desktop Framework
- **Qt 6** (`Qt6::Core`, `Qt6::Gui`, `Qt6::Qml`, `Qt6::Quick`, `Qt6::QuickControls2`, `Qt6::Network`, `Qt6::WebEngineQuick` optional on macOS/Linux): Licensed under **LGPL-3.0** / commercial Qt terms (dynamically linked in distributed desktop bundles; source unmodified).
- **Microsoft Edge WebView2 SDK Header** (`frontend-qt/third_party/webview2/`): Licensed under the **BSD 3-Clause** license (`frontend-qt/third_party/webview2/LICENSE.txt`).

## Rust Dependencies (`frontend-qt/service/Cargo.lock`, 347 audited crates)
- Majority of crates are permissively licensed under **MIT**, **Apache-2.0**, **BSD-2-Clause**, **BSD-3-Clause**, **ISC**, or **Zlib**.
- **Strong Copyleft (GPL / AGPL)**: `0` crates.
- **Weak Copyleft (MPL-2.0)**: `option-ext 0.2.0` (dynamically compatible under Apache-2.0 when unmodified; source link retained per MPL-2.0).
- Full crate license metadata can be audited at any time via `cargo metadata --locked --manifest-path frontend-qt/service/Cargo.toml`.

## UI Icons & Brand Assets
- UI vector glyphs in `frontend-qt/qml/assets/icons/` (excluding custom `win-*.svg` window caption icons and brand logo `mipo-mark-inverse.svg` / `assets/mipo-*`): Derived from permissive **ISC**-licensed vector icon geometry.
- Custom MIPO brand logos and assets (`assets/mipo-*`, `qml/assets/mipo-mark-inverse.svg`) are Apache-2.0 for redistribution of verbatim Open Core builds, while MIPO trademarks remain subject to Section 6 of the Apache License 2.0.
