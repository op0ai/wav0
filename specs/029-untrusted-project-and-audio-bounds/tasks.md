# Tasks: Untrusted project and audio bounds

Plan: [plan.md](plan.md)

Ordered so the tree builds and the tests pass after every task. Each task says how it is verified.
Tick a task only when its verification passed.

- [x] T1. Harden C++ engine automation and audio import bounds (`H2`, `U10`, `M2`, `U4`): frame & `+6 dB` bounds in `validate_lane`, overflow-safe `auto_fill` & `+6 dB` clamp in `auto_db_to_gain`, `1 000..=768 000 Hz` sample-rate and `256 000 000`-frame caps across `wav.cpp`/`decode.cpp`/`resampler.cpp`/`engine.cpp`, RAII decoder handle guards in `decode.cpp`, and C++ unit tests — verify: `cd engine && cmake --preset default && cmake --build --preset default && ctest --preset default`
- [x] T2. Harden `dstudio-core` `persist::repair_project`, `snapshot.rs`, and loop unrollers (`H2`, `M3`, `M6`, `U10`): repair automation lanes, clip loops, warp, audio source fields, asset rates, and renumber `>= MAX_ID` IDs; cap `MAX_TICKS` (`384_000_000`), `ClipLoop::unroll`, and `steps::tile` (`200_000` notes); clamp `cs.length >= 0` in `snapshot.rs`; add core tests & update `core.rs:319` — verify: `cargo test -p dstudio-core`
- [x] T3. Harden `dstudio-core` command validation (`M6`, `U9`, `M3`): reject IDs `>= MAX_ID` across all ID-bearing commands, validate nested fields in `AddTrack` and `ReplaceTrack`, validate loops/fades in clip commands, and add command unit tests — verify: `cargo test -p dstudio-core`
- [x] T4. Harden `dstudio-app` (`M3`, `M5`): cap `peaks::unroll`, pass `live_import` output through `persist::repair_project`, clear to an empty session and keep `published_rev = None` on rejected publish after `Controller::open`, and add app unit tests — verify: `cargo test -p dstudio-app`
- [x] T5. Docs and full local gate: update `engine/README.md` (and `docs/architecture.md` if applicable) and run `cargo fmt --all --check`, clippy, `cargo test --workspace`, C++ `ctest`, and `--self-test --no-audio` — verify: all pass
- [x] T6. Verify requirements R1–R9 and acceptance checks A1–A6 against the code and mark `spec.md` Done — verify: `spec-verify`
