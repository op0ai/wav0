# Plan: Plugin instance lifecycle and audio I/O buffer bounds

Spec: [spec.md](spec.md)

## Approach

Fix live-instance carryover on project switch (`H3`), multi-port CLAP audio buffer indexing (`H4`), and ALSA capture channel bounds (`M9`) without altering the C ABI or regressing RT safety:

1. **Retire live plugin and engine state on project switch (`H3` — `crates/dstudio-app`):**
   - Add `Controller::retire_live_session(&mut self)` in `crates/dstudio-app/src/controller.rs`, which publishes an empty `snapshot::SessionSnapshot { tracks: Vec::new(), master_gain: 1.0, master_automation: Vec::new(), device_assets: HashMap::new(), tempo: Vec::new(), click_quarters: 1.0 }` to `self.engine`, clears `self.devices.load_errors`, and sets `self.published_rev = None`.
   - Call `self.retire_live_session()` in `Controller::open` (after `stop_return()` and `close_all_editors()`, before releasing assets and replacing `self.doc`) and in `Controller::replace_project` (after `close_all_editors()`, before replacing `self.doc`). This covers `File › Open…`, `File › New Project` (`dialogs.rs`), `File › Import Ableton Live Set…` (`live_import.rs`), and `--state` setups.
   - Publishing the empty snapshot runs `PluginHost::begin_publish()` -> `end_publish(seq)` -> `collect(...)` and `Engine::install_graph` on an empty track list, retiring all live plugin instances, failed-load entries, built-in DSP state, and synth/MIDI state via the existing RT-safe reclamation queue. When the incoming project publishes right afterward, `se_plugin_is_live` is `false` for every device ID, saved plugin states are decoded and applied fresh, and previously missing plugins retry loading.

2. **Multi-port CLAP audio buffer arrays (`H4` — `engine/`):**
   - Define `kMaxClapPorts = 64` and `kMaxClapPortChannels = 64` in `engine/src/plugins/clap_instance.cpp` (mirroring `Vst3Instance::setup_buses`).
   - In `ClapInstance::init`: query `audio_ports_->count(plugin_, true)` (`n_in`) and `audio_ports_->count(plugin_, false)` (`n_out`), verify `n_out >= 1` (`!spec_.instrument => n_in >= 1`), `n_in <= kMaxClapPorts`, and `n_out <= kMaxClapPorts`, and inspect every port `0..n_in` / `0..n_out` via `audio_ports_->get(...)` (rejecting any port with `channel_count > kMaxClapPortChannels`).
   - Validate port `0` main output is `1..=2` channels and (for effects) port `0` main input is `1..=2` channels; for instruments whose input port `0` exceeds `2` channels, keep `in_channels_ = 0` and map port `0` input channels to `scratch_in_`.
   - Pre-allocate `scratch_in_` (zeroed, `max_block_` floats), `scratch_out_` (`max_block_` floats), `in_ptrs_`, `out_ptrs_` (`std::vector<std::vector<float*>>`), `in_bufs_`, `out_bufs_` (`std::vector<clap_audio_buffer_t>`), and `bool has_aux_in_`. Map main port `0` to `in_l_`/`in_r_` and `out_l_`/`out_r_`, and all auxiliary port channels (and unused/aux ports) to `scratch_in_.data()` / `scratch_out_.data()`.
   - In `ClapInstance::process`: reset `constant_mask = 0` on every `in_bufs_` and `out_bufs_` entry, zero `scratch_in_` (`std::memset`, `frames` floats) when `has_aux_in_` is true, and pass `in_bufs_.data()` / `in_bufs_.size()` and `out_bufs_.data()` / `out_bufs_.size()` with zero audio-thread allocations.
   - Add `DStudioTestMultiPort.clap` (`DSTUDIO_TEST_CLAP_MULTIPORT`) in `engine/test_plugins/dstudio_test_clap.cpp` and `engine/CMakeLists.txt` declaring 2 stereo input ports and 2 stereo output ports, asserting `audio_inputs_count == 2` / `audio_outputs_count == 2`, checking `audio_inputs[1]` is zeroed, and writing `0.75f` into `audio_outputs[1]` while applying gain to port `0`.

3. **ALSA capture channel limit (`M9` — `engine/src/platform/`):**
   - Extract `inline bool alsa_hw_params_usable(bool is_playback, uint64_t period, uint32_t max_period, uint32_t channels, uint32_t max_playback_channels, uint32_t max_capture_channels) noexcept` into `engine/src/platform/linux_audio_select.hpp`.
   - Use `linux_audio::alsa_hw_params_usable(stream == SND_PCM_STREAM_PLAYBACK, got_period, kMaxPeriod, got_ch, kMaxOutChannels, kMaxDeviceInputChannels)` in `engine/src/platform/alsa_device.cpp::open_pcm`, rejecting capture channel counts `> kMaxDeviceInputChannels` (`64`) before touching `in_ptrs_` or entering the audio thread.
   - Add unit tests in `engine/tests/test_linux_audio.cpp` covering playback and capture channel limits (`0`, `1`, `64`, `65`, `128`) and period limits (`0`, `max_period`, `max_period + 1`).

### Rejected alternatives

- **Rejecting CLAP plugins with `> 1` port per direction:** Rejected because multi-output synths and sidechain-capable effects work cleanly when auxiliary ports are wired to scratch buffers (matching `Vst3Instance::setup_buses`).
- **Adding a new C ABI `se_session_reset` function:** Unnecessary ABI expansion when publishing an empty `SessionSnapshot` already triggers the exact RT-safe `PluginHost` and `Engine` retirement paths.
- **Guarding `M9` only inside Linux-only code with no extracted predicate:** Rejected because macOS and Windows developer/CI runs would never compile or execute the bounds logic locally.

## Changes by layer

- **Engine (`engine/`):**
  - `src/plugins/clap_instance.cpp`: per-port probing and pre-allocated buffer arrays in `init()` and `process()`.
  - `test_plugins/dstudio_test_clap.cpp` & `CMakeLists.txt`: `DStudioTestMultiPort.clap` test plugin target (macOS, Windows, Linux).
  - `tests/test_plugins.cpp`: multi-port CLAP functional & RT-safety tests.
  - `src/platform/linux_audio_select.hpp` & `src/platform/alsa_device.cpp`: `alsa_hw_params_usable` helper enforced in `open_pcm`.
  - `tests/test_linux_audio.cpp`: cross-platform tests for `alsa_hw_params_usable`.
- **App (`crates/dstudio-app`):**
  - `src/controller.rs`: `Controller::retire_live_session()` called from `open` and `replace_project`, plus regression tests covering colliding `DeviceId` state isolation (and Save) and failed-plugin load retry.
- **Docs:**
  - `engine/README.md`: document CLAP multi-port scratch buffer handling and ALSA capture `64`-channel limit.

## Principles check

- **1. Real-time safety:** Maintained — all CLAP buffer/pointer/scratch vectors are allocated in `ClapInstance::init()`, zero allocations in `process()`; plugin retirement happens through `PluginHost`'s lock-free epoch queue and non-RT GC; ALSA checks happen in `open_pcm` off the audio thread.
- **2. One mutation path:** Maintained — `retire_live_session` only updates engine runtime state during project replacement (`open` / `replace_project`), never mutating the project document directly.
- **3. Projects keep loading:** Maintained — zero schema or project format changes.
- **4. The C ABI is the only boundary:** Maintained — `dstudio_engine.h` and `dstudio-engine` FFI are unchanged.
- **5. Cross-platform from the first commit:** Maintained — standard C++23 across macOS, Windows, and Linux; `-Werror` clean; `DStudioTestMultiPort` added to all platform bundle branches in `engine/CMakeLists.txt`.
- **6. Original work only:** Maintained — minimal original `DStudioTestMultiPort` test plugin.
- **7. Evidence in every pull request:** Covered by C++ engine tests (`test_plugins.cpp`, `test_linux_audio.cpp`) and Rust app tests (`controller.rs`).
- **8. Docs move with the code:** `engine/README.md` updated in the same PR.
- **9. Naming:** Uses `dstudio` conventions throughout.

## Tests and evidence

- **Tests:** C++ (`test_plugins.cpp`, `test_linux_audio.cpp`), Rust (`controller.rs`), and full local gate (`fmt`, `clippy`, `cargo test`, `ctest`, release `--self-test`).
- **Benchmarks / Screenshots:** Not applicable (no visible UI changes and no audio-thread hot-path algorithmic cost added).

## Risks

- **`Controller::open` / `replace_project` when the audio device is running:** Emptying the live session briefly leaves the engine with an empty silent graph until the replacement project publishes right below; because `PluginHost::end_publish` retires into `retired_` tagged with `seq`, audio-thread safety is preserved.
- **`CMakeLists.txt` target dependencies:** Ensure `dstudio_test_plugins` depends on `DStudioTestMultiPortClap` in both Apple and Windows/Linux CMake branches so `ctest` finds `DStudioTestMultiPort.clap` cleanly on all CI targets.
