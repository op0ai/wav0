# Plan: Undo recovery, non-finite audio guards, device loss detection, and MCP hardening

Spec: [spec.md](spec.md)

## Approach

Each of the four areas is localized to its owning layer without touching the C ABI or `.dsproj` persistence format:

- **M4 (`RestoreModLink` & non-blocking `Document::undo`/`redo`):** Follow `Command::RestoreTrack` and `Command::RestoreTrackName` in `crates/dstudio-core/src/command.rs` by adding `Command::RestoreModLink`, which `RemoveModLink` emits as its inverse and which restores the link at its index without `link_refusal` (keeping `AddModLink` strictly validated for live/assistant edits). In `Document::undo` and `Document::redo` (`crates/dstudio-core/src/history.rs`), do not re-push a popped entry if applying it fails—drop the unusable entry and return `Err` once so subsequent undo/redo calls remain unblocked.
  - *Alternative rejected:* Skipping past failing entries on `undo` while leaving the broken entry in place complicates stack indexing (`undo_depth`, `Undo History` list) for no practical benefit over discarding the broken entry after reporting the error.
- **M7 (Decoded asset sanitization & RT output guard):** Sanitize decoded float buffers inside `Engine::asset_add_decoded` before resampling (preventing `SincResampler` from smearing `NaN`/`Inf` across adjacent frames). On the real-time path, inspect `l`/`r` immediately after `PluginInstance::process(...)` in `PluginInstance::run`: on any non-finite sample, zero `l[0..frames]` and `r[0..frames]` and invoke a virtual `on_non_finite_output() noexcept` hook (overridden on `BuiltinInstance` to call `proc_->reset()` and restore `readout_atomic_` to idle values).
  - *Alternative rejected:* Guarding only individual built-in processors like Delay leaves all other stateful built-ins (EQ, Reverb, compressors, filters) and third-party plugins vulnerable to `NaN` propagation and meter poisoning.
- **M8 (Lost audio device reaping):** Add `Engine::reap_lost_device_locked()` (under `device_mutex_`) and `Engine::reap_lost_device()` (fast relaxed/acquire check on `rt_owner_ == kOwnerDevice` before taking `device_mutex_`). When `rt_owner_ == kOwnerDevice && (!device_ || !device_->is_running())`, tear down via `device_->stop()`, clear `device_input_open_` and `device_out_latency_`, and release `rt_owner_` (which drains pending SPSC commands). Invoke it in `device_running()`, `device_status()`, `device_start()`, `device_configure()`, and before claiming ownership in `push_command()`, `render_offline()`, and `render_offline_stream()`.
  - *Alternative rejected:* Adding background polling threads or automatic device restart contradicts `engine/README.md` (explicit no-auto-restart contract) and introduces unnecessary thread lifecycle complexity when lazy lock-free-first reaping on engine entry points handles every caller cleanly.
- **L4–L6 (MCP hardening & checked undo/redo):** Reuse `getrandom = "0.3"` (already present in `Cargo.lock`) for `mcp::new_secret()`. Replace unbounded `BufReader::read_line` in `mcp::serve` with a bounded byte reader (`MAX_HELLO_BYTES = 16 KiB`, `MAX_CALL_BYTES = 1 MiB`), enforce a pre-auth handshake timeout (`HELLO_TIMEOUT = 5s`), and bound concurrent connections (`MAX_CONNECTIONS = 16`) via an atomic counter + RAII drop guard. Clear `ai_apps_allowed` (and `mcp.denied`, `mcp.last_client`) when `Controller::mcp_toggle()` turns `ai_apps` off, preserving the existing Settings UI layout. Add `Controller::try_undo()` / `Controller::try_redo()` returning `Result<bool, String>` so `mcp_handle` accurately propagates blocked/failed undo/redo states.

## Changes by layer

- **Core (`crates/dstudio-core`):**
  - `crates/dstudio-core/src/command.rs`:
    - Add `#[serde(skip_deserializing)] RestoreModLink { source: DeviceId, index: usize, link: ModLink }` (label `"Add Modulation"`), matching `RestoreTrack` and `RestoreTrackName` so external callers cannot inject unvalidated modulation links.
    - Update `Command::RemoveModLink` to return `Command::RestoreModLink { source, index, link }`.
    - Validate `RestoreModLink` using `insert_mut(p, source)`, `index <= s.links.len()`, finite `clamp_range(s, link.min, link.max)`, insert at `index`, and return `Command::RemoveModLink { source, index }`.
    - Update `crates/dstudio-core/src/assistant.rs` (`preview` match if needed, though `Command::summary` covers variants — verify exhaustive matches).
  - `crates/dstudio-core/src/history.rs` & `crates/dstudio-core/tests/core.rs`:
    - In `Document::undo` and `Document::redo`, remove `self.undo.push(e)` / `self.redo.push(e)` from the `Err(err)` arm so a broken entry is discarded after reporting the error once.
    - Replace `a_failed_undo_keeps_its_history_entry` in `crates/dstudio-core/tests/core.rs` with `a_failed_undo_drops_the_broken_entry_and_keeps_earlier_history` to reflect R2.
- **Engine (`engine/`):**
  - `engine/src/engine.cpp`:
    - In `Engine::asset_add_decoded`, iterate over decoded `audio.planar[0..channels]` and replace `!std::isfinite(s)` with `0.0f` before `SincResampler` or direct move into `asset->planar`.
    - Add `Engine::reap_lost_device_locked()` and `Engine::reap_lost_device()`, change `Engine::device_running()` from `const` to non-`const` (`se_device_is_running(const se_engine*)` calls `engine->impl->device_running()` cleanly because `impl` is a non-const `Engine` inside `std::unique_ptr`), and wire reaping into `device_status()`, `device_start()`, `device_configure()`, `push_command()` (before acquiring `command_mutex_` to prevent lock-order inversion), `render_offline()`, and `render_offline_stream()`.
  - `engine/src/engine.hpp`: Update `device_running()` declaration and declare `reap_lost_device()` / `reap_lost_device_locked()`.
  - `engine/src/plugins/plugin_instance.hpp`: In `PluginInstance::run`, check `l[0..frames]` and `r[0..frames]` for any `!std::isfinite(...)` value after `process(...)`; on detection, zero `l` and `r` and call `virtual void on_non_finite_output() noexcept {}`.
  - `engine/src/devices/builtin.hpp`, `engine/src/devices/builtin.cpp`: Override `on_non_finite_output() noexcept` on `BuiltinInstance` to call `proc_->reset()` and reset `readout_atomic_` slots to `idle_readouts` (`0.0f` fallback).
- **C ABI (`engine/include/dstudio_engine.h`, `crates/dstudio-engine`):**
  - No changes. `se_device_is_running` signature (`const se_engine*`) and `se_device_status` layout remain identical.
- **App (`crates/dstudio-app`):**
  - `crates/dstudio-app/Cargo.toml`: Add `getrandom = "0.3"`.
  - `crates/dstudio-app/src/controller.rs`: Extract `pub(crate) fn try_undo(&mut self) -> Result<bool, String>` and `pub(crate) fn try_redo(&mut self) -> Result<bool, String>` from `undo()` / `redo()`, keeping identical status-bar behavior for UI callers while returning explicit errors when MIDI recording locks history or `Document` fails.
  - `crates/dstudio-app/src/mcp.rs`:
    - Replace `RandomState` in `new_secret()` with `getrandom::fill(&mut bytes)`.
    - Extract internal `start_with_limits(jobs, file, Limits)` with production defaults (`max_connections = 16`, `max_hello_bytes = 16 * 1024`, `max_call_bytes = 1024 * 1024`, `hello_timeout = 5s`) and a bounded line reader using `BufReader::read_until` / byte cap without unbounded growth.
    - In `Controller::mcp_toggle()`, when `self.settings.prefs.ai_apps` becomes `false`, clear `ai_apps_allowed`, `self.mcp.denied`, and `self.mcp.last_client`.
    - In `Controller::mcp_handle("undo" | "redo")`, call `self.try_undo()` / `self.try_redo()` and map `Err` or `Ok(false)` to tool errors.
- **Docs:**
  - `engine/README.md`: Document non-finite asset sanitization, RT non-finite block zeroing + built-in reset, and lost-device reaping across engine status/control calls.

## Principles check

1. **Real-time safety:** `PluginInstance::run` NaN check and `BuiltinInstance::on_non_finite_output()` use only planar sample loops, `std::memset`, `proc_->reset()` (required RT-safe by `BuiltinProcessor`), and relaxed atomic stores—zero allocations, locks, I/O, or logging. `reap_lost_device()` runs only on control/render callers off the live audio callback.
2. **One mutation path:** `RestoreModLink` is a `dstudio_core::Command` executed through `Document`, validated (source in insert chain, index bounds, finite range), with exact inverse (`RemoveModLink`) and JSON serializability.
3. **Projects keep loading:** No `.dsproj` schema changes (`SCHEMA_VERSION` unchanged); no built-in parameters modified.
4. **The C ABI is the only boundary:** `engine/include/dstudio_engine.h` and `crates/dstudio-engine/src/ffi.rs` are untouched.
5. **Cross-platform:** All engine changes live in portable C++ (`engine.cpp`, `plugin_instance.hpp`, `builtin.cpp`); Rust `getrandom = "0.3"` and `TcpStream` timeouts work identically across macOS, Windows, and Linux with warnings as errors.
6. **Original work only:** Original code and tests only.
7. **Evidence in every PR:** Dedicated core, engine, and app regression tests cover every requirement (`R1`–`R9`).
8. **Docs move with the code:** `engine/README.md` updated in the same PR.
9. **Naming:** Follows existing `dstudio` / `Restore*` / `Mcp*` naming conventions cleanly.
10. **No bent rules:** None waived.

## Tests and evidence

- **Tests:**
  - `crates/dstudio-core/tests/modulation.rs` & unit tests in `history.rs`: dangling `RemoveModLink` undo/redo restoration; failing `Document::undo` / `Document::redo` entry does not wedge stack.
  - `engine/tests/test_engine.cpp` / `engine/tests/test_builtins.cpp` / `engine/tests/test_recording.cpp`: asset `NaN`/`Inf` sanitization; stateful built-in Delay `NaN` recovery & RT safety; fake `AudioDevice` lost-device detection (`se_device_is_running == 0`, `se_device_status_get.running == 0`), command queue draining, offline render recovery, and `device_start()` restart.
  - `crates/dstudio-app/src/mcp.rs` & `controller.rs`: stalled hello timeout, oversized hello line rejection, max concurrent connection cap, CSPRNG secret format/uniqueness, `mcp_toggle()` allow-list revocation, and `mcp_handle` `undo`/`redo` error propagation during MIDI recording and on history failure.
- **Benchmarks:** No material performance impact (`PluginInstance::run` performs one linear SIMD-friendly finite check over active stereo block buffers already hot in L1 cache; verified via `test_rt_safety` and local suite). No new benchmark needed.
- **Screenshots:** Nothing visible (no UI layout changes).

## Risks

- **Lock ordering in `Engine::reap_lost_device()`:** `push_command()` acquires `command_mutex_`. If `reap_lost_device()` acquired `device_mutex_` *inside* `command_mutex_` while `device_start`/`device_stop` holds `device_mutex_` and calls `release_rt_owner()` -> `drain_commands()`, no cycle exists on `command_mutex_`, *except* it is cleaner and deadlock-proof to call `reap_lost_device()` strictly *before* acquiring `command_mutex_` in `push_command()`. Catch: inspect lock acquisition order carefully and test concurrent `device_running()` / `push_command()` under lost device in `test_recording.cpp`.
- **Exhaustive `Command` matches in `dstudio-core` / `dstudio-app`:** Adding `Command::RestoreModLink` may trigger compile errors in any exhaustive `match cmd` across the workspace; `cargo test --workspace` catches all of them in T1.
- **`std::isfinite` under fast-math:** Verify `engine/CMakeLists.txt` does not enable `-ffast-math` / `-ffinite-math-only` (checked: not enabled) so `std::isfinite` works reliably on clang/GCC/MSVC Release builds.
