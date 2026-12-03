# Undo recovery, non-finite audio guards, device loss detection, and MCP hardening

Status: Done · Spec: 031 · Issue: none

## Problem

Four independent reliability and security issues affect project editing history, audio stability, hardware lifecycle, and the local MCP server:

1. **Undo fails permanently after removing a dangling modulation link (`M4`).** Removing a modulation mapping whose target device was previously deleted is permitted (dangling links remain listed on the LFO card), yet `Command::RemoveModLink` (`crates/dstudio-core/src/command.rs:1340-1347`) returns a validated `Command::AddModLink` as its inverse. When undone, `AddModLink` runs `link_refusal` (`crates/dstudio-core/src/modulation.rs:98`), fails because the target device is missing, and `Document::undo` (`crates/dstudio-core/src/history.rs:272-287`) pushes the failing entry right back onto the top of `self.undo`—blocking every earlier step in the user's undo history with `"Undo failed"`.
2. **A single non-finite sample latches built-in feedback state (`M7`).** `Engine::asset_add_decoded` (`engine/src/engine.cpp:234-264`) does not sanitize non-finite (`NaN`/`Inf`) samples coming from float WAV decoding before resampling or storing assets, and `PluginInstance::run` (`engine/src/plugins/plugin_instance.hpp:158-168`) does not check whether a third-party plugin or built-in processor produced non-finite samples. A single non-finite sample enters stateful filters and delay lines (such as Delay or EQ) and stays latched indefinitely—silencing playback and starving peak meters (`atomic_store_max` ignores `NaN`) until the affected device is deleted.
3. **A lost audio device is never noticed by the engine (`M8`).** `Engine::device_running()` (`engine/src/engine.cpp:228-230`) only checks `rt_owner_ == kOwnerDevice` and never consults `AudioDevice::is_running()`, which every platform backend (`coreaudio`, `wasapi`, `asio`, `alsa`, `pipewire`) maintains atomically. When an endpoint is removed or stalls, `se_device_is_running` keeps reporting `1`, queued transport commands never drain until the 256-slot SPSC queue overflows, transport state freezes, and offline renders are refused until settings are manually re-applied.
4. **Local MCP server resource bounds, secret/allow-list hygiene, and inaccurate undo/redo reporting (`L4`–`L6`).** In `crates/dstudio-app/src/mcp.rs`:
   - `start`/`serve` accept unbounded connections without capping concurrency, read unbounded lines with `read_line` before checking the shared secret, and hold silent sockets open indefinitely (`L4`).
   - `new_secret()` generates the discovery secret using `std::collections::hash_map::RandomState` instead of the OS cryptographic RNG, and `ai_apps_allowed` has no way to be revoked (`L5`).
   - `mcp_handle` for `"undo"` / `"redo"` calls `Controller::undo()` / `Controller::redo()` (which return `()` and silently bail during a MIDI recording pass or set only a status message on `Document` errors) and still replies `{"undid": ...}` / `{"redid": ...}` (`L6`).

## Behaviour

- **Undoing modulation removals and recovering history (`M4`):**
  - Adding an LFO, mapping it to another device parameter, deleting that target device, removing the dangling mapping row on the LFO card, and choosing `Edit › Undo` (`⌘Z`) succeeds cleanly and restores the removed modulation link (`Remove modulation` / `Add modulation`). Redo removes it again cleanly.
  - If any undo or redo entry still fails validation when popped, that broken entry is discarded and the error is surfaced once so earlier/later steps in history remain reachable.
- **Handling non-finite audio (`M7`):**
  - Importing or loading an audio file that contains `NaN` or `Inf` float samples replaces those samples with silence (`0.0`) before resampling or playback rather than propagating non-finite values into the mix.
  - If any plugin or built-in device outputs a non-finite sample in a block, that block's output is silenced (`0.0`) and stateful built-in DSP is reset rather than latching `NaN`/`Inf` across subsequent blocks.
- **Detecting a lost audio device (`M8`):**
  - When the active audio backend stops or loses its device, the engine detects that loss, stops the stream, releases real-time ownership (draining pending transport commands), and reports offline/stopped status (`se_device_is_running == 0`, `running == 0` in `se_device_status_get`) so transport queries accurately show stopped, offline renders/exports can run, and re-configuring or restarting audio recovers cleanly.
- **MCP server connections, credentials, and undo/redo replies (`L4`–`L6`):**
  - Excess concurrent TCP connections or oversized / stalled handshake lines on the loopback MCP port are rejected/dropped cleanly without unbounded memory or thread growth.
  - The 128-bit `mcp.json` discovery secret comes from the OS cryptographic RNG (`getrandom`), and turning off `Settings › General › Let AI apps control Device` revokes previously allowed `ai_apps_allowed` clients (as well as session-denied state) so they must be approved again when re-enabled.
  - Calling `undo` or `redo` over MCP succeeds only when an actual undo/redo step occurred; if MIDI recording is active, nothing is on the stack, or `Document` rejects the step, the tool returns an error rather than claiming success.

## Requirements

- **R1 (M4 — Dangling modulation undo).** Removing a modulation link (`Command::RemoveModLink`) must produce a restore inverse (`RestoreModLink`) that re-inserts the link at its saved index without failing target validation when the target device was previously removed, while keeping `AddModLink` validated for normal edits and redoable when undone.
- **R2 (M4 — Non-blocking history recovery).** When `Document::undo` or `Document::redo` fails to apply a popped entry, it must discard that broken entry from the stack instead of pushing it back and return `Err(err)` once so earlier/later history steps remain reachable.
- **R3 (M7 — Asset sample sanitization).** `Engine::asset_add_decoded` must replace any non-finite sample (`!std::isfinite(s)`) with `0.0f` across all decoded channels before resampling and before storing asset frames.
- **R4 (M7 — Real-time NaN/Inf guard & reset).** `PluginInstance::run` must inspect `l[0..frames]` and `r[0..frames]` after `process(...)`; whenever any output sample is non-finite, it must zero both `l` and `r` for the block and invoke an RT-safe virtual reset hook (`BuiltinInstance` calls `proc_->reset()` and resets readouts to idle) with zero allocations, locks, or blocking on the audio thread.
- **R5 (M8 — Lost audio device detection & recovery).** `Engine` must detect when `device_ != nullptr && !device_->is_running()` while `rt_owner_ == kOwnerDevice` (on status/running checks, device control calls, command submission, and offline render requests), cleanly tear down the lost stream, clear input-open and latency state, release `rt_owner_` (draining queued commands), and allow offline rendering and subsequent `device_start` / `device_configure` calls to succeed.
- **R6 (L4 — Bounded MCP server I/O & concurrency).** `mcp::start` and `serve` must cap active concurrent connections, bound line lengths on reads (distinct smaller cap for the pre-auth hello line and bounded cap for authenticated tool calls), and enforce a handshake timeout on the hello line before secret verification.
- **R7 (L5 — CSPRNG secret & allow-list revocation).** `mcp::new_secret` must generate its 128-bit hex token from the operating system's cryptographic RNG (`getrandom`), and turning off `Settings › General › Let AI apps control Device` must clear `ai_apps_allowed` (along with session `denied` and `last_client`) so previously allowed clients require fresh confirmation once re-enabled.
- **R8 (L6 — Accurate MCP undo/redo results).** `Controller::undo()` / `Controller::redo()` (backed by checked `try_undo()` / `try_redo()` helpers) must report whether the operation was blocked (MIDI recording pass active), failed (`Document` error), or succeeded so MCP `undo`/`redo` never returns `{"undid": ...}` / `{"redid": ...}` when nothing changed.
- **R9 (Compatibility & RT safety).** No C ABI struct layouts or function signatures in `engine/include/dstudio_engine.h` may change; existing `.dsproj` files keep loading; all audio-thread paths remain allocation-free and lock-free.

## Acceptance checks

- **A1 (R1, R2):** Core unit tests in `crates/dstudio-core` verifying: (a) removing a `ModLink` after deleting its target device can be undone and redone cleanly with the link restored; (b) if an undo entry fails to apply, earlier entries below it on the undo stack remain reachable.
- **A2 (R3, R4, R9):** C++ engine tests verifying: (a) loading/adding a decoded asset containing `NaN` and `+Inf` / `-Inf` samples zeroes only non-finite samples and preserves valid audio without producing `NaN` output; (b) feeding a block containing `NaN` (or triggering a plugin outputting `NaN`) through a stateful built-in (e.g. Delay) outputs finite audio (`0.0f` on the affected block) and resets filter/delay state so subsequent blocks recover rather than latching `NaN`, while remaining RT-safe (`test_rt_safety`).
- **A3 (R5, R9):** C++ engine test using a fake `AudioDevice` whose `is_running()` flips to `false` asynchronously: verify `device_running()` and `se_device_status_get` report `0` (`running == 0`), queued transport commands drain and do not overflow, offline rendering succeeds afterwards, and `device_start()` can restart cleanly.
- **A4 (R6, R7):** Rust unit tests in `crates/dstudio-app::mcp::tests` verifying: (a) an unauthenticated connection stalling without sending hello is dropped after the handshake timeout; (b) oversized hello/request lines are rejected without unbounded allocation; (c) concurrent connections beyond the limit are rejected/closed while within-limit connections work; (d) `new_secret()` returns 32 distinct lowercase hex characters from the OS RNG and toggling `ai_apps` off revokes `ai_apps_allowed` so subsequent calls prompt again.
- **A5 (R8):** Rust unit test calling `mcp_handle("undo", ...)` / `mcp_handle("redo", ...)` while a MIDI recording pass is active and when `Document::undo` fails, asserting an `Err(...)` is returned rather than `Ok({"undid": ...})`.
- **A6 (R9):** Full local verification gate passes (`cargo fmt --all --check`, `cargo clippy`, `cargo test` across core/engine/app, C++ `ctest --preset default`, and release `--self-test --no-audio`).

## Out of scope

- Low-severity audit items `L1` (Grains `ctx.offset`), `L2` (ASIO integer `NaN` guard), and `L3` (assistant automation target schema), as well as remaining items under "Reported, not re-checked" (`U1`–`U13` and minor notes).
- Automatic hardware hot-plug reconnection/restarting when an audio device is plugged back in (users still re-enable/apply audio output after device loss).

## Open questions

None.
