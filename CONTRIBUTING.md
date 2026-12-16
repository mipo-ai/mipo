# Contributing to MIPO Open Core

Thank you for contributing to MIPO Open Core (`mipo-ai/mipo`)!

## Contribution Guidelines

1. **Fork & Branch**: Create a focused feature or bugfix branch from `main`.
2. **Scope Check**: Only files under the Open Core boundary belong in `mipo-ai/mipo`. Do not add proprietary API URLs, private keys, or hard-coded vendor credentials.
3. **Tests Required**:
   - Rust changes: ensure `cargo test --locked --manifest-path frontend-qt/service/Cargo.toml --bin mipo-ai-host -- --test-threads=1` passes cleanly.
   - C++ / QML changes: ensure `node --test "frontend-qt/tests/"*.test.mjs` and `cmake --build build` pass cleanly.
4. **Apache-2.0**: By submitting a Pull Request, you agree that your contribution is licensed under Apache License 2.0 (see `LICENSE` Section 5).

## Sponsorship & Community Entitlements (FlyEnv Style)

Maintainers periodically grant official commercial bundle entitlements for substantial merged PRs, technical walkthrough articles, or instructional videos via the official project channels ([https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html)). Open a discussion or follow the configurable community grant guidelines when requesting an author entitlement.
