# Tasks: Plugin and media path trust

Plan: [plan.md](plan.md)

Ordered so the tree builds and the tests pass after every task. Each task says how it is verified.
Tick a task only when its verification passed.

- [x] T1. Enforce fail-closed plugin catalogue resolution in `dstudio-engine` (`Engine::set_plugin_catalog`, `publish`, `prepare_plugin`, `plugin_load_errors`, `OfflineRender::plugins`), update existing engine tests to populate the test catalogue, and add H1 security regression tests (uncatalogued effect pass-through, uncatalogued instrument silence, tampered/foreign `plugin.path`, offline render rejection) — verify: `cargo test -p dstudio-engine`
- [x] T2. Wire `Catalog` to `Engine::set_plugin_catalog` and `OfflineRender::plugins` in `dstudio-app`, handle `ScanState::Scanning` startup race and republish in `finish_plugin_scan`, update synthetic test/review plugin hooks via `trust_test_plugin`, and add app unit tests for startup scan race and Assistant/MCP untrusted `plugin.path` — verify: `cargo test -p dstudio-app`
- [x] T3. Harden `unsaved_media::adopt` and `destination` with `std::fs::canonicalize` containment and `Component::Normal` validation (M1), and add `..` traversal, external symlink, and symlinked-root regression tests — verify: `cargo test -p dstudio-app unsaved_media`
- [x] T4. Docs: update `engine/README.md` (`## Plugins`) and `docs/adr/0003-plugins.md` to document fail-closed catalogue path resolution — verify: read them against the code
- [x] T5. Run full local gate (`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run --release -p dstudio-app -- --self-test --no-audio`) — verify: all checks pass with zero warnings
- [x] T6. Verify every acceptance check A1–A6 against the code and test output and mark `spec.md` Done — verify: `spec-verify`
