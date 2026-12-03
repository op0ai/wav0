# Untrusted project and audio bounds

Status: Done · Spec: 029 · Issue: none

## Problem

Several parts of Device trust dimensions, rates, identifiers, and nested fields coming from project files, audio files, Live set imports, or AI-driven commands without checking them on load or before allocation:

1. **Audio-thread automation buffer overrun and unbounded volume gain (H2, U10).** Project loading (`persist::repair`) does not check automation lanes, the engine's lane validator does not bound point frames, and `auto_db_to_gain` applies `pow(10, db * 0.05)` without an upper clamp. When playback starts before bar 1 (such as a recording count-in seeking to a negative frame) with an automation point near `INT64_MAX`, `b.frame - t` overflows signed 64-bit arithmetic in `auto_fill` and writes past the end of the audio block's gain buffer. Separately, a loaded volume automation point of e.g. `+400 dB` reaches the output as a gain of `1e20`.
2. **Memory exhaustion and handle leaks from extreme audio files (M2, U4).** Audio decoders (`wav.cpp`, `decode.cpp`) reject only a zero sample rate, `decode.cpp`'s `collect` loop grows planar vectors without a frame cap (and can leak third-party decoder handles on early return/throw), and `SincResampler` allocates a filter table proportional to `src_rate / dst_rate` and an output buffer proportional to `dst_rate / src_rate` with no upper limit. A tiny crafted audio file asks for gigabytes of RAM when clicked in the browser, dragged in, or opened in a project.
3. **Hang or panic on open from crafted clips and loops (M3).** `persist::repair` caps MIDI clip lengths at `1 << 40` ticks and repairs only `start` and `gain` on audio clips, ignoring MIDI `ClipLoop`, audio `AudioLoop`, `ClipWarp`, and `source_offset` / `source_length`. Live set imports skip `repair` altogether, and `ResizeMidiClip` accepts lengths up to `1 << 40` on looping clips. Opening a crafted project (including on every launch when "Load last session" is on) or executing a command hangs the UI thread unrolling billions of notes or waveform segments, or panics in `snapshot.rs` when clamping fades against a negative `cs.length`.
4. **Rejected session leaves the previous project playing (M5).** When `Controller::open` replaces the document and `Engine::publish` rejects the new session (for example due to an unsanitised lane or negative clip `source_offset`), the engine keeps the previously open session's graph live and playing while marking the new revision published.
5. **Identifiers at or above `2^63` break reopening (M6).** Commands (`AddMidiClip`, `AddClip`, `AddTrack`, `ReplaceTrack`, `AddDevice`, `AddAsset`, `AddSection`, etc.) accept explicit IDs at or above `persist::MAX_ID` (`u64::MAX / 2`) up to `u64::MAX` (which wraps `next_id` to `0` in release builds), letting a session save cleanly and then fail to reopen as damaged.
6. **Unvalidated nested fields in track commands (U9).** `AddTrack` and `ReplaceTrack` validate the track's gain/pan/trim/width, audio clips, routing, and IDs, but skip validating nested devices, automation lanes, synth parameters, input source, track name, and track height.

## Behaviour

- **Opening a damaged or crafted `.dsproj` or Live set:**
  - Invalid or out-of-range automation lanes (including volume dB above `+6.0 dB`), MIDI/audio clip loops, warp settings, clip `source_offset` / `source_length`, oversized clip lengths, and out-of-range IDs (`>= persist::MAX_ID`) are repaired on load (and after Live set import) so valid projects open identically and crafted files never hang, panic, fail to reopen, or corrupt the audio thread.
  - If an engine publish still fails after opening a project, Device replaces the live audio graph with an empty silent session and reports the rejection in the status bar instead of leaving the previous project playing.
- **Loading or auditioning audio files:**
  - Audio files with sample rates outside `1 000..=768 000 Hz` or decoded/resampled lengths exceeding `256 000 000` frames per channel are rejected cleanly with an unsupported-format / load-failure message before allocating oversized buffers, and decoder handles are cleaned up via RAII on all exit paths.
- **Editing via UI, Assistant, or MCP:**
  - Commands carrying IDs `>= persist::MAX_ID`, excessive clip/loop lengths, or invalid nested track fields (devices, automation lanes, synth, input source, name, height) are rejected cleanly with an edit error before mutating the project.
  - Existing valid `.dsproj` projects continue to open, play, and save identically.

## Requirements

- **R1 (H2).** The engine's `validate_lane` must reject any automation point frame outside the valid timeline range (`|frame| <= SE_MAX_TIMELINE_FRAME`), and `auto_fill` must guard against signed subtraction overflow and never write past `n` samples.
- **R2 (H2, U10).** `persist::repair` must sanitize every track and master automation lane (drop non-finite points, clamp times to `0..=MAX_TICKS`, clamp curves to `-1..=1`, sort points (preserving equal-time vertical steps), and clamp point values to each target's valid range including volume `-60.0..=6.0 dB`), `validate_lane` must reject `SE_AUTO_VOLUME` points above `6.0f` dB, and `auto_db_to_gain` must clamp `db <= 6.0f` so output gain stays finite and bounded.
- **R3 (M2, U4).** Audio decoders (`wav.cpp`, `decode.cpp`) and resampling (`Engine::asset_add_decoded`, `SincResampler`) must reject source sample rates outside `1 000..=768 000 Hz`, cap decoded and resampled frame counts at `256 000 000` frames per channel before allocating buffers, and manage all third-party decoder handles with RAII scope guards.
- **R4 (M3).** `persist::repair` must validate and repair MIDI `ClipLoop`, audio `AudioLoop`, `ClipWarp`, and audio clip `source_offset` / `source_length` / `asset` bounds, sanitize asset sample rates/channels, and cap clip lengths to `MAX_TICKS` (`384 000 000` ticks = 100 000 4/4 bars at 960 PPQ); Live set import (`live_import.rs`) must pass its imported project through `persist::repair`.
- **R5 (M3).** Loop unrolling (`ClipLoop::unroll`, `steps::tile`, `peaks::unroll`) and clip length/loop commands must enforce `MAX_TICKS` (`384 000 000`) and cap unrolled output at `200 000` items so neither project open nor Assistant/MCP commands can hang the UI thread, and `snapshot.rs` must clamp `cs.length` to at least `0` before clamping clip fades.
- **R6 (M5).** When `Engine::publish` returns an error after `Controller::open`, Device must install an empty session in the engine so the previously open project never remains live and playing, and must not mark the failed revision as published.
- **R7 (M6).** Every command that accepts explicit IDs (`TrackId`, `ClipId`, `DeviceId`, `AssetId`, `SectionId`, and nested IDs) must reject IDs `>= persist::MAX_ID` (and never wrap `next_id`), and `persist::repair` must renumber any ID `== 0` or `>= persist::MAX_ID` cleanly while preserving internal project references.
- **R8 (U9).** `AddTrack` and `ReplaceTrack` must validate nested devices (including built-in sanitization), automation lanes, synth parameters, input source, track name, and track height.
- **R9 (Backwards compatibility).** All existing valid `.dsproj` fixtures (`compat` tests) and normal projects must continue to load without error or unintended modification.

## Acceptance checks

- **A1 (R1, R2):** C++ engine tests (`engine/tests/`) verifying that `validate_lane` rejects out-of-range frames (`|frame| > SE_MAX_TIMELINE_FRAME`) and `SE_AUTO_VOLUME > 6.0f`, `auto_fill` at negative `t0` with large valid frames never writes past `n`, and `auto_db_to_gain(400.0f)` is clamped to `+6 dB`.
- **A2 (R2, R4, R7, R9):** `dstudio-core` `persist` tests verifying that crafted projects with unsorted/NaN/`i64::MAX`/`+400 dB` automation lanes, invalid `ClipLoop` / `AudioLoop` / `ClipWarp`, negative/oversized `source_length` with fades, huge looped MIDI clips, and `id = u64::MAX` repair cleanly without hanging, panicking, or failing to load (and preserve references when renumbered), and `compat` fixtures still match.
- **A3 (R5):** `dstudio-core` and `dstudio-app` tests verifying that `ClipLoop::unroll`, `steps::tile`, `peaks::unroll`, `ResizeMidiClip`, and `snapshot::build` with extreme lengths or negative `cs.length` + fades stay bounded without hanging or panicking, and `live_import` output passes repair.
- **A4 (R3):** C++ engine tests verifying that WAV and decoded assets with extreme sample rates (e.g. `1 Hz` and `0xFFFFFFFF Hz`) or oversized frame counts (`> 256 000 000`) are rejected cleanly before large allocations.
- **A5 (R6):** App test verifying that when `Engine::publish` fails after `Controller::open`, the engine installs an empty session (the previously open project stops playing) and `published_rev` stays `None`.
- **A6 (R7, R8):** `dstudio-core` command tests verifying that IDs `>= persist::MAX_ID` and invalid nested devices, automation lanes, synth params, input sources, names, or heights in `AddTrack` / `ReplaceTrack` are rejected cleanly.

## Out of scope

- Plugin instance retirement on `open` (`H3`), multi-port CLAP buffers (`H4`), and ALSA capture channel bounds (`M9`) — targeted for PR 3.
- `RemoveModLink` undo lockup (`M4`), NaN feedback latch (`M7`), lost audio device detection (`M8`), and MCP server hardening (`L4`–`L6`) — targeted for PR 4.
- Remaining low/unverified items (`L1`–`L3`, `U1`–`U3`, `U5`–`U8`, `U11`–`U13`).

## Open questions

None.
