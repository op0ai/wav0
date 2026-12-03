# Plan: Untrusted project and audio bounds

Spec: [spec.md](spec.md)

## Approach

Harden untrusted project data, commands, and audio file dimensions consistently across the three layers (`engine/`, `dstudio-core`, `dstudio-app`) without changing the C ABI or breaking existing saved projects:

1. **Engine bounds (`engine/`):**
   - **Automation (`H2`, `U10`):** `validate_lane` in `engine/src/render_graph.cpp` rejects any `q.frame` outside `[-SE_MAX_TIMELINE_FRAME, SE_MAX_TIMELINE_FRAME]` and rejects `q.value > 6.0f` for `SE_AUTO_VOLUME` (matching `AutomationTarget::Volume.range()`, where `<= -60 dB` stays valid as silence per `dstudio_engine.h`). In `engine/src/automation.hpp`, `auto_fill` computes bounded segment lengths using a signed-overflow-safe helper (`bounded_diff_u32`) and `idx > 0` invariant check so negative seek frames (`t0 < 0`) paired with large valid frames never overflow or write past `n` samples; `auto_db_to_gain` clamps `db <= 6.0f`.
   - **Audio import & resampling (`M2`, `U4`):** Define shared bounds in `engine/src/wav.hpp`: `kMinSampleRate = 1000.0`, `kMaxSampleRate = 768000.0`, and `kMaxAssetFrames = 256'000'000ULL`. Enforce them in `wav.cpp` (`decode_wav_memory`), `decode.cpp` (`collect`, checking `out.frames + got > kMaxAssetFrames` before `resize`), `resampler.cpp` (`resampled_length` / `SincResampler`), and `engine.cpp` (`asset_add_decoded`, checking `resampled_length <= kMaxAssetFrames` before constructing `SincResampler` or allocating output vectors). Wrap all third-party decoder handles (`drwav`, `drflac*`, `stb_vorbis*`, `drmp3`) in RAII guards in `decode.cpp` so handles never leak on failure or `std::bad_alloc`.

2. **Core bounds, repair, and validation (`crates/dstudio-core`):**
   - **Shared bounds:** Expose `pub const MAX_ID: u64 = u64::MAX / 2;` (from `persist.rs`, used by `command.rs` too), tighten `MAX_TICKS` to `384_000_000` (100,000 4/4 bars at 960 PPQ), and define `MAX_UNROLLED_NOTES = 200_000` for `ClipLoop::unroll` (`midi.rs`) and `steps::tile` (`steps.rs`, bounding `Vec::with_capacity` before allocation).
   - **Snapshot fade guard (`M3`):** Clamp `cs.length = cs.length.max(0)` in `snapshot.rs` before clamping fade-in / fade-out durations.
   - **`persist::repair` (`H2`, `M3`, `M6`, `U10`):** Export `pub fn repair_project` (called by `persist::load` and `live_import.rs`). Repair:
     - `Asset` `sample_rate` (`1_000.0..=768_000.0`, fallback `48_000.0`) and `channels` (`1..=2`);
     - audio clip `start`, `gain`, `source_offset` / `source_length` against the referenced asset's `frames`, `clip_loop` (`AudioLoop::validate`, lengths `<= MAX_TICKS`), `warp` (`ClipWarp::validate`, reset to default if invalid), and `fades`;
     - MIDI clip `start`, `length`, `clip_loop` (`ClipLoop::validate`, clamped/dropped if invalid);
     - track and master `automation` lanes (drop invalid targets such as `Tempo`, drop non-finite points, clamp `time` to `0..=MAX_TICKS`, clamp `curve` to `-1.0..=1.0`, clamp `value` to `lane.target.range()`, sort by `time`);
     - IDs `== 0` or `>= MAX_ID` as well as duplicate IDs in a single `sanitize_ids` pass that renumbers invalid/duplicate track, clip, device, asset, and section IDs into `< MAX_ID` while updating all internal references (sends, outputs, sidechains, clip/sample asset IDs, device chains, mod links, automation targets) and setting `next_id = max + 1`.
   - **Commands (`M6`, `U9`, `M3`):** Reject any explicit ID `>= MAX_ID` across all ID-bearing commands (never wrapping `next_id`); validate `AddTrack` and `ReplaceTrack` nested devices (`sanitize_builtin` + plugin kind check), automation lanes, `synth.validate()`, `input`, `name`, and `height`; validate `clip_loop` and `fades` in clip commands.

3. **App bounds and publish recovery (`crates/dstudio-app`):**
   - `peaks.rs` (`unroll`): ignore non-finite parameters and cap output at `200_000` segments.
   - `live_import.rs`: run `dstudio_core::persist::repair_project(&mut p)` before returning the imported project.
   - `controller.rs`: `Controller::publish(&mut self) -> bool` sets `self.published_rev = Some(self.doc.revision())` **only** when `self.engine.publish(&snap)` returns `Ok(())`; in `Controller::open`, if `self.published_rev.is_none()` after `self.after_change()`, publish an empty `SessionSnapshot` so the previously open project cannot stay live and playing.

### Rejected alternatives

- **Refusing `id >= MAX_ID` in `persist::repair`:** Rejected because renumbering invalid IDs keeps damaged or hand-edited projects recoverable while commands still enforce `< MAX_ID`.
- **Leaving `MAX_TICKS` at `1 << 40`:** Rejected because tightening to `384_000_000` (100,000 bars) covers any realistic song while bounding single-clip dimensions, paired with the `200_000`-item cap on unrollers.
- **Clamping volume automation at `+12 dB` in the engine:** Rejected because `AutomationTarget::Volume.range()` in `dstudio-core` is already `-60.0..=6.0` dB (`VOLUME_MAX_DB = 6.0`); matching `+6.0 dB` keeps core and engine contracts identical.

## Changes by layer

- **Engine (`engine/`):**
  - `src/render_graph.cpp` (`validate_lane`), `src/automation.hpp` (`auto_fill`, `auto_db_to_gain`).
  - `src/wav.hpp`, `src/wav.cpp`, `src/decode.cpp`, `src/resampler.cpp`, `src/engine.cpp`.
  - Tests in `tests/test_automation.cpp`, `tests/test_wav.cpp` (or `tests/test_decode.cpp` / `tests/test_resampler.cpp`).
- **Core (`crates/dstudio-core`):**
  - `src/persist.rs`, `src/command.rs`, `src/midi.rs`, `src/steps.rs`, `src/snapshot.rs`, `src/tempo.rs` (if `MAX_TEMPO_TICK` aligns with `MAX_TICKS`).
  - Tests in `tests/core.rs` and module tests (`persist`, `midi`, `steps`, `snapshot`, `command`).
- **App (`crates/dstudio-app`):**
  - `src/peaks.rs`, `src/live_import.rs`, `src/controller.rs`.
- **Docs:**
  - `engine/README.md`: document audio asset sample-rate / frame caps and `validate_lane` frame / volume bounds.
  - `docs/architecture.md`: note persistence repair guarantees if needed.

## Principles check

- **1. Real-time safety:** Maintained — all decoding, resampling, repair, and validation run off the audio thread; `auto_fill` uses bounded integer arithmetic and stack variables with zero allocations or locks.
- **2. One mutation path:** Strengthened — `AddTrack`, `ReplaceTrack`, clip commands, and ID validation enforce invariants inside `Command::execute`.
- **3. Projects keep loading:** Maintained — `SCHEMA_VERSION` is unchanged, `compat` fixtures stay byte-for-byte compatible, and damaged files (`>= MAX_ID`, bad lanes/loops/warps) recover cleanly on load.
- **4. The C ABI is the only boundary:** Maintained — `dstudio_engine.h` and `ffi.rs` are untouched.
- **5. Cross-platform from the first commit:** Maintained — standard C++23 and Rust, warnings as errors on clang, MSVC, and GCC.
- **6. Original work only:** Maintained.
- **7. Evidence in every pull request:** Covered by targeted C++, core, and app regression tests for every requirement A1–A6.
- **8. Docs move with the code:** `engine/README.md` (and `docs/architecture.md` if touched) updated in the same PR.
- **9. Naming:** Uses `dstudio` conventions throughout.

## Tests and evidence

- **Tests:** C++ (`test_automation.cpp`, `test_wav.cpp`/`test_decode.cpp`), Rust core (`core.rs`, `persist`, `midi`, `steps`, `snapshot`), Rust app (`peaks`, `live_import`, `controller`).
- **Benchmarks:** No performance regression — `repair` runs only on load/import, validation runs on command execute, and `auto_fill` adds O(1) overflow-safe arithmetic per segment.
- **Screenshots:** Nothing visible changes.

## Risks

- **`crates/dstudio-core/tests/core.rs:319`:** Currently asserts `load_edited(|p| p["tracks"][0]["id"] = u64::MAX.into())` returns `Err(PersistError::Damaged(_))`. Update this test to assert successful recovery with valid renumbered IDs `< MAX_ID` and preserved references.
- **Undo restore paths (`RestoreTrack`):** `add_track(..., restore: true)` must continue to accept undo inverses for tracks that may hold an offline/missing asset or previously repaired state without blocking Undo.
- **`MAX_TICKS` reduction (`1 << 40` -> `384_000_000`):** Verify no existing test uses tick positions past 100,000 bars (`384_000_000` ticks).
