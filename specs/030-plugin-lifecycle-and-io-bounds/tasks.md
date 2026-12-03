# Tasks: Plugin instance lifecycle and audio I/O buffer bounds

Plan: [plan.md](plan.md)

Ordered so the tree builds and the tests pass after every task. Each task says how it is verified.
Tick a task only when its verification passed.

- [x] T1. Handle multi-port CLAP plugins safely (`H4`): probe all declared input/output audio ports, pre-allocate per-port `clap_audio_buffer_t` and channel pointer arrays with scratch buffers in `engine/src/plugins/clap_instance.cpp`, add `DStudioTestMultiPort.clap` in `engine/test_plugins/dstudio_test_clap.cpp` and `engine/CMakeLists.txt`, and add multi-port & RT-safety tests in `engine/tests/test_plugins.cpp` — verify: `cd engine && cmake --preset default && cmake --build --preset default && ctest --preset default`
- [x] T2. Enforce ALSA capture channel bounds (`M9`): extract `alsa_hw_params_usable` into `engine/src/platform/linux_audio_select.hpp`, call it in `engine/src/platform/alsa_device.cpp::open_pcm`, and add cross-platform capture/playback limit tests in `engine/tests/test_linux_audio.cpp` — verify: `cd engine && cmake --preset default && cmake --build --preset default && ctest --preset default`
- [x] T3. Retire live plugin, built-in, and synth instances on project switch (`H3`): add `Controller::retire_live_session()` in `crates/dstudio-app/src/controller.rs`, call it in `Controller::open` and `Controller::replace_project`, and add regression tests for colliding `DeviceId` state isolation/Save preservation and failed-plugin reload retry — verify: `cargo test -p dstudio-app`
- [x] T4. Docs and full local gate: update `engine/README.md` (CLAP multi-port buffers and ALSA capture channel cap) and run `cargo fmt --all --check`, clippy, `cargo test`, C++ `ctest`, and `--self-test --no-audio` — verify: all pass
- [x] T5. Verify requirements R1–R6, acceptance checks A1–A4, and `specs/principles.md` against the code and mark `spec.md` Done — verify: `spec-verify`
