# Plugin instance lifecycle and audio I/O buffer bounds

Status: Done · Spec: 030 · Issue: none

## Problem

Three issues across plugin hosting and ALSA capture allow stale state corruption or out-of-bounds memory access:

1. **Plugin instance reuse and state corruption across projects (H3).** `Controller::open` and `Controller::replace_project` (`File › Open…`, `File › New Project`, `File › Import Ableton Live Set…`) swap `self.doc` and publish into the same `Engine` without retiring existing plugin instances. Because each project's `next_id` starts from `1`, independent projects commonly collide on `DeviceId`. In `PluginHost::use` (`engine/src/plugins/plugin_host.cpp:36-60`), matching `device_id` and plugin identity reuses the live instance from the previous project, and `se_plugin_is_live` (`crates/dstudio-engine/src/lib.rs:510-513`) skips decoding or applying the incoming project's saved state. Reopening a project to revert it, opening a `Save As` copy, or opening another project therefore plays stale parameter state and silently overwrites the incoming project's saved state on the next Save or autosave (`prepare_for_save`). Failed plugin loads are likewise stuck in `entries_` and are not retried when reopening after installing a missing plugin.
2. **CLAP plugins with multiple audio ports read/write past single buffers (H4).** `ClapInstance::init` (`engine/src/plugins/clap_instance.cpp:104-115, 462-467`) inspects only audio port `0` per direction, and `ClapInstance::process` (`:231-234`) always sets `audio_inputs_count = in_channels_ > 0 ? 1 : 0` and `audio_outputs_count = 1` pointing to single scalar `clap_audio_buffer_t` members (`in_buf_`, `out_buf_`). Multi-output CLAP instruments or CLAP effects with auxiliary/sidechain ports that index all ports declared by `audio_ports->count()` read/write adjacent `ClapInstance` members on the audio thread.
3. **ALSA capture with more than 64 channels overruns pointer arrays (M9).** In `alsa_device.cpp::open_pcm` (`engine/src/platform/alsa_device.cpp:170-198`), capture clamps the requested channel count to `kMaxDeviceInputChannels` (`64`), falls back to `snd_pcm_hw_params_set_channels_near` when that count is not supported, and then checks only `(stream == SND_PCM_STREAM_PLAYBACK && got_ch > kMaxOutChannels)`—never checking `got_ch > kMaxDeviceInputChannels` for capture. A capture card whose supported configuration exceeds 64 channels overruns `in_ptrs_[kMaxDeviceInputChannels]` (`:314-315`) and the audio-thread stack array `const float* in_ptrs[kMaxDeviceInputChannels]` (`:493-499`).

## Behaviour

- **Opening, creating, reverting, or importing a project:**
  - Choosing `File › Open…`, `File › New Project`, or `File › Import Ableton Live Set…` retires all live plugin instances, failed-load records, built-in DSP state, and synth/MIDI track state before publishing the incoming project.
  - Even when both projects share the same plugin at the same `DeviceId` (such as reverting a project or opening a copy), the incoming project loads fresh instances with its own saved state, plays that state, and preserves it on subsequent Save / autosave operations.
  - Previously missing or failed plugins are cleared on project replacement so reopening after installation retries loading them.
- **Loading and running multi-port CLAP plugins:**
  - CLAP effects and instruments with auxiliary or sidechain audio ports alongside a mono/stereo main port receive valid per-port `clap_audio_buffer_t` arrays covering every declared input and output port. Main port `0` connects to the track's stereo/mono buffers, while auxiliary input ports receive zeroed scratch audio and auxiliary output ports write into scratch buffers, matching `Vst3Instance`.
- **Opening ALSA capture devices:**
  - ALSA capture rejects hardware configurations returning more than `64` (`kMaxDeviceInputChannels`) channels (or `0` channels), allowing `hw:` opens to fall through cleanly to `plughw:` or report an unusable-channel error instead of writing past fixed capture pointer arrays.

## Requirements

- **R1 (H3).** `Controller::open` and `Controller::replace_project` (covering `File › Open…`, `File › New Project`, and `File › Import Ableton Live Set…`) must retire all live plugin instances, failed-load cache entries, built-in DSP instances, and track synth/MIDI state in the engine before publishing the replacement project.
- **R2 (H3).** When a replacement project contains a plugin with the same `DeviceId` and plugin identity as the previous project (or a device whose previous load failed), the engine must instantiate it fresh and apply the replacement project's decoded saved state so playback and subsequent saves (`prepare_for_save` / `sync_device_states`) reflect the replacement project rather than the previous project.
- **R3 (H4).** `ClapInstance::init` must query `audio_ports->count(plugin_, is_input)` for both input and output directions, validate that the main port (`0`) satisfies mono/stereo requirements (main output `1..=2` channels; effects require main input `1..=2` channels) and that port/channel counts stay within sane upper bounds, and pre-allocate per-port `clap_audio_buffer_t` descriptors, channel pointer storage, zeroed auxiliary input scratch buffers, and auxiliary output scratch buffers.
- **R4 (H4).** `ClapInstance::process` must pass `audio_inputs_count` and `audio_outputs_count` equal to the initialized port counts with valid channel pointers for every port (keeping auxiliary input scratch zeroed and discarding auxiliary output scratch) and perform zero allocations on the audio thread.
- **R5 (M9).** ALSA `open_pcm` must validate that `got_ch <= kMaxDeviceInputChannels` (`64`) for `SND_PCM_STREAM_CAPTURE` (in addition to `got_ch <= kMaxOutChannels` for playback and `got_ch == 0`), failing unusable hardware channel configurations cleanly before assigning `in_ptrs_` or entering the audio thread.
- **R6 (Compatibility & real-time safety).** No C ABI struct or function signatures change; single-port CLAP plugins, VST3/AU plugins, and existing `.dsproj` projects continue to behave identically; audio-thread RT safety is preserved.

## Acceptance checks

- **A1 (R1, R2):** Engine/app test with a stateful test CLAP gain plugin: open/publish Project A, change live gain parameter state, then replace/open Project B with the same `DeviceId` and plugin but different saved state (plus verify reloading after fixing a failed plugin path). Assert Project B's saved gain plays (not Project A's in-memory gain) and survives `prepare_for_save` / `save_to`, and previously failed plugin loads retry cleanly.
- **A2 (R3, R4, R6):** C++ engine test (`test_plugins.cpp`) using a multi-port CLAP test plugin (declaring 2 input ports and 2 output ports) that reads auxiliary `audio_inputs[1]` and writes to auxiliary `audio_outputs[1]` while checking `audio_inputs_count == 2` and `audio_outputs_count == 2`; verify it loads cleanly, main stereo output matches expected audio unaffected by auxiliary output writes, and RT safety (no audio-thread allocations in `process()`).
- **A3 (R5):** Cross-platform C++ unit test in `test_linux_audio.cpp` verifying the ALSA channel-limit check accepts valid playback (`<= kMaxOutChannels`) and capture (`1..=kMaxDeviceInputChannels`) counts and rejects capture counts `> kMaxDeviceInputChannels` (`65`, `128`), and `open_pcm` uses that check.
- **A4 (R6):** Local verification gate (`cargo fmt --all --check`, `cargo clippy`, `cargo test` across `dstudio-core`, `dstudio-engine`, `dstudio-app`, C++ `ctest`, and release `--self-test`).

## Out of scope

- PR 4 items: `RemoveModLink` undo lockup (`M4`), NaN feedback latch (`M7`), lost audio device detection (`M8`), and MCP server hardening (`L4`–`L6`).
- Routing auxiliary CLAP ports (`port >= 1`) to sidechain tracks or extra bus strips (`Vst3Instance` likewise wires auxiliary buses to scratch buffers).

## Open questions

None.
