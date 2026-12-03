# Plan: Plugin and media path trust

Spec: [spec.md](spec.md)

## Approach

### H1: Fail-closed plugin catalogue trust in `dstudio-engine`

Enforce plugin path resolution at the `dstudio-engine` boundary so no caller — `.dsproj` load, Assistant edit, MCP `apply_actions`, WAV export, or offline render — can ever hand an untrusted `Device::plugin.path` to the C++ dynamic loader, nor load an unscanned or blocklisted plugin:

- **`Engine` trusted catalogue (`crates/dstudio-engine/src/lib.rs`):**
  - `Engine` keeps `trusted_plugins: Mutex<HashMap<(PluginFormat, String), Option<String>>>` (empty on `Engine::new` — fail-closed by default) and `catalog_errors: Mutex<Vec<(DeviceId, String)>>`.
  - Add `Engine::set_plugin_catalog(&self, plugins: &[PluginInfo])`, replacing `trusted_plugins` with `(p.plugin.format, p.plugin.id.clone()) -> p.plugin.path.clone()` for every non-built-in entry.
  - In `Engine::publish(&self, s: &SessionSnapshot)`:
    - Snapshot `trusted_plugins` once at the start of `publish`.
    - Built-in devices (`format == PluginFormat::Builtin`) pass through unchanged (`path` is always `None`).
    - For every non-built-in device, look up `(d.plugin.format, d.plugin.id)` in the snapshot of `trusted_plugins` (for VST3 and CLAP, also require a non-empty `Some(path)` in the catalogue).
    - If present: build `DeviceStore` with the **catalogue's** `path`, completely ignoring `d.plugin.path`.
    - If absent:
      - **Insert effect:** omit it from `dev_store` sent to C++ (`se_session_publish_v12` never sees it, so `PluginHost::use` never loads it, any existing instance is retired, and audio passes through unchanged; `render_graph.cpp` already ignores automation lanes and modulation routes targeting an absent `device_id`). Record `(d.id, "not found in the scanned plugin catalogue")` in `new_catalog_errors`.
      - **Instrument plugin (`t.instrument && t.instrument_plugin.is_some()`):** omit `instrument_plugin` **and** send `instrument: 0`, empty `notes`, `synth: null` on that track's `se_track_desc_v6`. That renders pure silence (matching ADR 0003: failed instrument plugins never fall back to the built-in synth) while keeping the track's insert chain intact. Record `(d.id, "not found in the scanned plugin catalogue")` in `new_catalog_errors`.
    - Commit `new_catalog_errors` into `self.catalog_errors` only after `se_session_publish_v12` returns `SE_OK`.
  - In `Engine::prepare_plugin(&self, device, instrument, state)`: apply the same catalogue check for non-built-in devices; return `Err(EngineError { code: SE_ERR_NOT_FOUND, ... })` before calling `se_plugin_prepare` if uncatalogued, and pass the catalogue's path (ignoring `device.plugin.path`) if catalogued.
  - In `Engine::plugin_load_errors(&self)`: merge C++ `se_plugin_load_errors` with `self.catalog_errors` (the two sets are disjoint because uncatalogued devices are omitted from C++).
- **Offline renders (`crates/dstudio-engine/src/offline.rs`):**
  - Add `pub plugins: Vec<PluginInfo>` to `OfflineRender`.
  - `offline::Session::new` calls `engine.set_plugin_catalog(&job.plugins)` right after `Engine::new`.
- **App wiring (`crates/dstudio-app`):**
  - `Controller::finish_plugin_scan` (`src/devices.rs`): call `self.engine.set_plugin_catalog(&self.devices.catalog.plugins)` on `Ok`, or `self.engine.set_plugin_catalog(&[])` on `Err`. If the open project holds any non-built-in device, call `self.publish()` and `self.devices_after_open()`.
  - Startup scan race (`src/devices.rs`): while `self.devices.catalog.state == ScanState::Scanning`, `devices_after_open()` and `device_poll()` do not flash the "could not be loaded" status toast for catalogue-pending devices, and `card_body()` displays `"Scanning plugins…"` on non-built-in cards not yet in `catalog`. Once the scan completes, `finish_plugin_scan` resolves and instantiates matching plugins; any remaining missing plugin that appears in `catalog.failed` can surface a clearer blocklist/failed-scan message.
  - `clip_render.rs` sets `plugins: self.devices.catalog.plugins.clone()` on `OfflineRender`; `assistant_listen.rs` and `sound_preview.rs` set `plugins: Vec::new()` (neither uses third-party plugins). `dialogs.rs` WAV export reuses `self.engine`, which already holds the trusted catalogue.
  - Test and review-state helpers in `selftest.rs`, `main.rs`, and `clip_bench.rs` that construct synthetic `PluginRef`s without running the scanner call a small `Controller::trust_test_plugin(&mut self, plugin: PluginRef)` helper (inserting into `catalog.plugins` and calling `engine.set_plugin_catalog`) so production paths remain strictly fail-closed.

### M1: Canonical path containment in `unsaved_media::adopt`

In `crates/dstudio-app/src/unsaved_media.rs`:

- Canonicalize `root` once (`let Ok(canon_root) = std::fs::canonicalize(root) else { return (Vec::new(), Vec::new()); };`).
- For each `path` in `paths`:
  - Canonicalize `path` (`let Ok(canon_p) = std::fs::canonicalize(path) else { continue; };`) and require `canon_p.is_file()`.
  - Compute `rest = canon_p.strip_prefix(&canon_root)` (fails if outside `canon_root`, including via `..` or symlinks).
  - Verify `rest` is non-empty and every component of `rest` is `std::path::Component::Normal(_)`.
  - In `destination(&media, rest)`, ensure the remainder after `"Unsaved recordings"` / `"Unsaved renders"` is also non-empty and normal.
  - Move/copy from `&canon_p` to `&dest`, and return `(path.clone(), dest_str)` so `Document::relocate_asset_file` matches the asset's stored `absolute_path`.

### Rejected alternatives

- **Filtering only in `dstudio-app` before building `SessionSnapshot`:** Rejected because `dstudio-engine` callers (`offline::Session`, tests, or future tools) could still pass raw `Device::plugin.path` straight to C++.
- **Adding a C ABI "blocked" flag on `se_device_desc`:** Rejected because omitting uncatalogued devices in `dstudio-engine` (with `instrument: 0` for uncatalogued instrument plugins) achieves identical audio semantics with zero C ABI or C++ changes.
- **Lexical `..` normalization without `canonicalize` in `unsaved_media`:** Rejected because symlinks inside `unsaved_root` (and OS temp symlinks like `/var` → `/private/var` on macOS) require `std::fs::canonicalize` for accurate containment checks.

## Changes by layer

- **Engine Rust wrapper (`crates/dstudio-engine`):**
  - `src/lib.rs`: `Engine::trusted_plugins`, `Engine::catalog_errors`, `Engine::set_plugin_catalog`, resolution/omission in `publish` and `prepare_plugin`, merged `plugin_load_errors`.
  - `src/offline.rs`: `OfflineRender::plugins`, `Session::new` calling `set_plugin_catalog`.
  - Integration tests (`tests/plugins.rs`, `tests/clip_render.rs`, `tests/pdc.rs`, `tests/automation.rs`, `tests/real_loopback.rs`, `tests/tempo.rs`): pass explicit `PluginInfo` catalogue entries for legitimate test plugins, plus new security tests.
- **App (`crates/dstudio-app`):**
  - `src/devices.rs`: `finish_plugin_scan`, `devices_after_open`, `device_poll`, `card_body`, `trust_test_plugin`, and startup-scan / Assistant-edit tests.
  - `src/clip_render.rs`, `src/assistant_listen.rs`, `src/sound_preview.rs`: populate `OfflineRender::plugins`.
  - `src/selftest.rs`, `src/main.rs`, `src/clip_bench.rs`: use `trust_test_plugin` for synthetic test/review plugins.
  - `src/unsaved_media.rs`: canonical containment + `Component::Normal` check in `adopt` and `destination`, plus traversal/symlink unit tests.
- **Docs:**
  - `engine/README.md` (`## Plugins`): note `Engine::set_plugin_catalog` fail-closed path resolution.
  - `docs/adr/0003-plugins.md`: note catalogue-only path resolution at the `dstudio-engine` boundary.

## Principles check

- **1. Real-time safety:** Maintained — all catalogue lookups and `canonicalize` calls run on the main thread (during `publish` / `prepare_plugin` / `save_to`) or worker threads (`Session::new`). Nothing new touches the audio callback.
- **2. One mutation path:** Maintained — no project model mutations bypass `Command`; `Device::plugin.path` in the model is never mutated on load.
- **3. Projects keep loading:** Maintained — `persist::SCHEMA_VERSION` is unchanged; old `.dsproj` files saved on other machines still instantiate whenever `(format, id)` exists in the local scanned catalogue.
- **4. The C ABI is the only boundary:** Maintained — `dstudio_engine.h` and `ffi.rs` are untouched; uncatalogued devices never reach C++.
- **5. Cross-platform from the first commit:** Maintained — `std::fs::canonicalize` + `Component::Normal` handle macOS (`/var` → `/private/var`), Windows (`\\?\` verbatim prefixes stripped symmetrically by `strip_prefix(&canon_root)`), and Linux uniformly.
- **6. Original work only:** Maintained.
- **7. Evidence in every pull request:** Covered by targeted engine and app tests for H1 (R1–R5) and M1 (R6–R7), plus the full workspace gate and `--self-test --no-audio`.
- **8. Docs move with the code:** `engine/README.md` and `docs/adr/0003-plugins.md` updated in the same PR.
- **9. Naming:** Uses `dstudio` conventions throughout.

## Tests and evidence

- **Tests:**
  - `crates/dstudio-engine/tests/plugins.rs` & `tests/clip_render.rs`:
    - Uncatalogued effect or instrument pointing at a real `.clap` on disk is **not** loaded (`is_live == false`, listed in `plugin_load_errors()`, effect passes through, instrument renders silence without falling back to built-in synth).
    - Catalogued plugin with a tampered or foreign `Device::plugin.path` loads from the catalogue's path (covers R1, R5).
    - `OfflineRender` / `offline::Session` refuses to prepare/load an uncatalogued plugin even with a valid `Device::plugin.path` (covers A2).
  - `crates/dstudio-app/src/devices.rs` (unit tests):
    - Opening a project while `ScanState::Scanning` does not load stored paths or emit a load-error status toast, and `finish_plugin_scan` sets the catalogue and instantiates matching plugins (covers A4).
    - Assistant/MCP `Edit` adding a device with an arbitrary `plugin.path` cannot load it when absent from the catalogue (covers A3).
  - `crates/dstudio-app/src/unsaved_media.rs` (unit tests):
    - `..` traversal paths under `Unsaved recordings` and other folders are skipped (neither moved nor copied); symlinks pointing outside `root` are skipped; legitimate takes, nested renders, and previews (including through a symlinked temp root) continue to adopt into `<project>/media/` (covers A6).
- **Benchmarks:** No performance impact — `publish` adds one `HashMap` lookup per non-built-in device on the main thread, and `adopt` runs only on Save.
- **Screenshots:** Nothing visible changes in normal states (device cards reuse existing error/status text).

## Risks

- **Test/review hooks bypassing the scanner:** Any test, self-test step, or `--state` review mode that constructs a `PluginRef` directly without calling `scan_plugins` will fail to load unless it calls `trust_test_plugin`. Caught immediately by `cargo test --workspace` and `cargo run --release -p dstudio-app -- --self-test --no-audio`.
- **Symlinked temp roots on macOS / verbatim paths on Windows:** `std::fs::canonicalize` turns `/var/folders/...` into `/private/var/folders/...` on macOS and adds `\\?\` on Windows. Canonicalizing both `root` and `path` keeps `strip_prefix(&canon_root)` consistent, and returning the original `path` string in `(from, to)` ensures `Document::relocate_asset_file` still matches `Asset::absolute_path`.
