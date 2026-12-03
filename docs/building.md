# Building wav0 Studio

Everything you need to build, test and run wav0 Studio from source on macOS, Windows and Linux. The [README](../README.md) has the short version.

## Supported platforms

The engine and the app build on macOS, Windows and Linux. Platform code lives
only in `engine/src/platform/`; everything else is portable.

| | macOS (arm64) | Windows (x64, MSVC) | Linux (x64, GCC) |
|---|---|---|---|
| Audio backend | Core Audio | WASAPI (shared mode) | PipeWire |
| Plugin formats | AU, VST3, CLAP | VST3, CLAP | VST3, CLAP |
| Plugin editor windows | yes | yes | yes (X11; XWayland on Wayland) |
| Built and tested in CI | every run | every run | every run |
| Audio streams run in CI | no (hosted runner, no audio device) | no (no audio endpoint) | yes, a headless PipeWire server |
| Tested on real audio hardware | yes | by hand on one PC | **no** |

macOS is the primary platform. On Linux, CI runs a real PipeWire server with a
null sink and a loopback, so the PipeWire streams, duplex recording and the
app's audio self-test run on every change; only physical sound cards are
missing. On Windows, CI tests the WASAPI "no device" paths; the streams
themselves were checked by hand on one PC's built-in sound card. See [engine/README.md › Platforms](../engine/README.md#platforms)
for the full matrix, the WASAPI notes and plugin folders on each system.

## Building

Requirements on every system:

* Rust ≥ 1.90 (edition 2024), via [rustup](https://rustup.rs)
* CMake ≥ 3.25 and Ninja
* A C++23 compiler: Apple clang 21, MSVC 19.4x (Visual Studio 2022) or GCC 13
  have built it with warnings as errors
* Network access on the first configure, which fetches the pinned CLAP headers
  and VST 3 SDK

The Rust build compiles the engine itself (`crates/dstudio-engine/build.rs`), so
`cargo` alone is enough to build and run the app. The engine also builds
standalone with CMake for its own tests, benchmark and tools.

### macOS

```sh
brew install cmake ninja
cargo run --release -p dstudio-app             # the app
cargo test --workspace                       # core, FFI and end-to-end tests

cd engine
cmake --preset default && cmake --build --preset default && ctest --preset default
```

The Xcode command line tools provide Apple clang.

### Windows

Install Visual Studio 2022 with the C++ x64 tools, CMake and Ninja, then run
everything from an **x64 Native Tools / developer command prompt** so the MSVC
environment is set:

```bat
cargo run --release -p dstudio-app
cargo test --workspace

cd engine
cmake --preset default && cmake --build --preset default && ctest --preset default
```

Audio goes through WASAPI shared mode at the rate set in the Sound control
panel, or through an installed ASIO driver picked in Settings › Audio. The
engine's configure step downloads the Steinberg ASIO SDK zip (checked against
its SHA-256); pass `-DDSTUDIO_ENGINE_ASIO=OFF` to build without ASIO, or
`-DFETCHCONTENT_SOURCE_DIR_DSTUDIO_ASIOSDK=<unpacked ASIOSDK>` offline.

### Linux

Debian/Ubuntu packages (the same list CI uses, on Ubuntu 24.04):

```sh
sudo apt-get install -y ninja-build cmake pkg-config \
  libpipewire-0.3-dev libasound2-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-dev libx11-xcb-dev \
  libxcursor-dev libxrandr-dev libxi-dev libfontconfig1-dev libfreetype-dev libudev-dev

cargo run --release -p dstudio-app
cargo test --workspace

cd engine
cmake --preset default && cmake --build --preset default && ctest --preset default
```

CMake must be 3.25 or newer. Ubuntu 24.04 and Debian 13 ship one; on Ubuntu 22.04 (CMake 3.22) install a newer one
first, for example `pip install --user cmake` or Kitware's APT repository (apt.kitware.com), and check `cmake --version`.

The Wayland, xkbcommon, fontconfig and udev packages are for the app;
the engine itself needs only `pkg-config`, the `libpipewire-0.3-dev` headers (leave them out with
`-DDSTUDIO_ENGINE_PIPEWIRE=OFF`), the `libasound2-dev` headers (for ALSA audio and MIDI input; leave
them out with `-DDSTUDIO_ENGINE_ALSA=OFF`) and the `libx11-dev` headers (for plugin windows; leave them
out with `-DDSTUDIO_ENGINE_X11=OFF`). None of these libraries is linked: the engine loads them when it
first uses them, so the app starts on a system that lacks any of them.

#### Linux audio notes

* There are two audio backends, PipeWire and ALSA. The system default output
  uses PipeWire when its server is running and ALSA otherwise, so audio works
  on any Linux system: ALSA is part of the kernel, PipeWire is a user-space
  service that not every distribution ships or runs. If PipeWire is running
  but its stream does not start, the default falls back to ALSA too.
* Settings › Audio lists the PipeWire devices and the ALSA ones side by side.
  ALSA entries end in "(ALSA)": "ALSA default" (the ALSA default PCM) and every
  hardware PCM of every card, opened directly for the lowest latency. A
  hardware PCM that PipeWire (or another program) holds open is busy; ALSA then
  says so when you pick it.
* ALSA ids are `alsa:default`, `alsa:hw:CARD=<id>,DEV=<n>` or `alsa:<any PCM
  name>` (for example an `~/.asoundrc` device). A hardware PCM is opened as
  `hw:` when it runs the project rate with a float, 32-, 24- or 16-bit format,
  and through ALSA's conversion plugin (`plughw:`) otherwise. ALSA devices run
  at the project rate; the buffer size sets the ALSA period (two periods of
  playback buffer).
* Input and output must come from the same backend. With ALSA, input and output
  on one card are linked so they start on the same sample; on two cards they run
  on two clocks, and the drift ends in a short restart (an xrun) from time to time.
* `DSTUDIO_AUDIO_BACKEND=alsa` (or `pipewire`) forces the backend of the system
  default.
* No sound card (a container, a headless box)? Install the server, then start
  it from the repository root with a null sink and a loopback source, as CI
  does. The loopback test then runs against the preset's build (`engine/build`),
  and the app runs with audio:

  ```sh
  sudo apt-get install -y pipewire pipewire-bin pipewire-alsa wireplumber dbus
  eval "$(tools/ci/headless-pipewire.sh)"
  DSTUDIO_TEST_LOOPBACK_INPUT=dstudio-loop-source ctest --test-dir engine/build
  ```

  The ALSA backend runs the same loopback through pipewire-alsa (CI does both):

  ```sh
  printf 'pcm.dstudio_loop_in {\n type pipewire\n capture_node "dstudio-loop-source"\n}\n' > ~/.asoundrc
  DSTUDIO_AUDIO_BACKEND=alsa DSTUDIO_TEST_LOOPBACK_OUTPUT=alsa:default \
    DSTUDIO_TEST_LOOPBACK_INPUT=alsa:dstudio_loop_in ctest --test-dir engine/build -R "^(alsa_|device_)"
  ```

  The `alsa_*` tests need no server at all: they use ALSA's `null` PCM.
* PipeWire: input and output streams share one `node.group`, so PipeWire drives
  them from one clock (resampling the other device when they are different
  hardware), and recordings stay sample-aligned. After a glitch that shifts the
  input by a cycle, the input ring re-syncs within about 64 cycles.
* PipeWire: a requested sample rate must be in the server's `clock.allowed-rates`,
  and the buffer size is a request for a quantum (`node.latency`); PipeWire may
  not honour either, and the device status reports what it actually chose.
* For a real-time audio thread, RTKit or PipeWire's RT module must be allowed
  (PipeWire), or your user needs an rtprio limit (ALSA: the audio thread asks for
  SCHED_FIFO and keeps the normal priority when that is refused).
* To build without PipeWire (ALSA audio only): configure CMake with
  `-DDSTUDIO_ENGINE_PIPEWIRE=OFF`, or set `DSTUDIO_ENGINE_PIPEWIRE=OFF` in the
  environment for a cargo build.
* MIDI input uses the ALSA sequencer. Without a sequencer (no `/dev/snd/seq`, as
  in most containers) the MIDI input list is empty. To build without ALSA (no ALSA
  audio and no MIDI inputs): `-DDSTUDIO_ENGINE_ALSA=OFF`, or `DSTUDIO_ENGINE_ALSA=OFF`
  in the environment for a cargo build.

Plugin editor windows on Linux use X11, which Wayland desktops provide
through XWayland. The build needs the libX11 headers (`libx11-dev`); the
engine loads libX11 itself when the first plugin window opens, so it is not
linked and a system without it only loses plugin windows. To build without it, configure
CMake with `-DDSTUDIO_ENGINE_X11=OFF` or set `DSTUDIO_ENGINE_X11=OFF` for a cargo
build; opening a plugin window then reports that it is unsupported. The
editor test (`plugin_editor_window_x11_open_resize_close`) needs a display:
run it under `xvfb-run` on a headless machine.

## Running the app

```sh
cargo run --release -p dstudio-app -- --help             # all options
cargo run --release -p dstudio-app -- --demo             # open with a demo project
cargo run --release -p dstudio-app -- --self-test --no-audio
```

Use release builds: debug builds of the app abort at exit on every OS (a known
issue in wgpu-core's debug-only lock tracing).

## Continuous integration

CI ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)) runs on every push
to main, every pull request (including pull requests from forks), nightly on
main and on demand (Actions › CI › Run workflow). All jobs run on GitHub-hosted
runners (`macos-latest`, `windows-latest`, `ubuntu-latest`). Each system has two
jobs that run side by side:

- **tests (system)** configures and builds the engine with warnings as errors
  and runs ctest, then builds and tests the Rust workspace (`cargo test
  --workspace --locked`, debug).
- **app (system)** builds the app in release mode and runs its smoke tests.
  `wav0-studio --self-test` must report every check passed
  (`tools/ci/self-test.sh`). macOS runs `--self-test --no-audio` (no
  screenshot); Linux takes a reference-state screenshot and runs `--no-audio`
  and `--self-test-audio`, all three side by side under Xvfb with Mesa
  lavapipe; Windows takes the screenshot under WARP on every run. The screenshots and self-test logs are
  uploaded as an artifact.
- **self-test (Windows, part K)** runs the full self-test under WARP on the
  Windows app job's build, in three parts side by side (`--self-test-part 1`
  to `3`: each runs the shared setup and about a third of the sections listed in
  `SECTIONS` in `crates/dstudio-app/src/selftest.rs`, roughly 20 to 25 minutes
  each instead of about 50 in one job). It runs on the nightly run, manual runs,
  and pull requests labelled `windows-self-test` whose changes reach the app; add
  the label and push a commit to request it on a PR. Run one part locally with
  `wav0-studio --self-test --no-audio --self-test-part 2`.

A scheduled CI run (and the weekly Security run) that fails opens an issue
labelled `ci-nightly`, or comments on the open one, and the next passing
scheduled run closes it (`tools/ci/scheduled-run-issue.sh`).

A **lint** job checks the workflows (actionlint, which also runs shellcheck on
their scripts), the scripts in `tools/`, the change detection below and the
agent skills, in under a minute.

The required checks are **build-test (macOS)**, **build-test (Windows)**,
**build-test (Linux)**, **lint** and the performance gate **Instructions (Linux,
Callgrind)** (below). Each build-test check passes only when lint and every
tests and app job passed, so a failure on one system turns all three red; the
failing job is named in the check list. The Security workflow's checks and the
timing jobs are advisory.

Pull requests run only what their changes can reach
([`tools/ci/changes.sh`](../tools/ci/changes.sh), tested by
`tools/ci/test-changes.sh`): documentation alone builds nothing; Rust or UI
changes skip the standalone engine build; engine tests or benchmarks alone skip
the Rust tests and the app; packaging, benchmark tooling and the Security
workflow have their own workflows. Anything the script does not know (`Cargo.toml`, `Cargo.lock`, the
CI workflow, `tools/ci/`, a new folder) runs everything, and so do pushes to
main and the nightly run. A job with nothing to do still runs and passes, so
the required checks always report.

Caches: the cargo registry and target dir (one per system and job, so debug and
release are restored separately), the ccache store and the engine's SDK
downloads are restored on every run and saved only by main and the nightly run,
so a pull request never writes a cache another run uses. Every C/C++ compile goes through ccache. Before
building, [`tools/ci/prepare-target.sh`](../tools/ci/prepare-target.sh) makes
every source newer than the restored build (so nothing restored is reused for
changed code) and reconfigures the engine's CMake tree from scratch.

The hosted runners have no audio device and no GPU. On macOS and Windows the
engine's device tests skip there. The Linux job starts a headless PipeWire
server (`tools/ci/headless-pipewire.sh`), so the device tests, the PipeWire
loopback test and `wav0-studio --self-test-audio` run against real PipeWire
streams. Tests against real audio hardware (Core Audio duplex, the
acoustic loopback test) are run by hand on a Mac. The loopback test plays
clicks through the speakers and records them with the microphone, so it is
ignored by default and gated on an environment variable:

```sh
DSTUDIO_TEST_REAL_INPUT=1 cargo test -p dstudio-engine --test real_loopback -- --ignored --nocapture --test-threads=1
```

The workflow never uses a self-hosted runner, has no secrets, gives its token
read-only access and pins every action to a commit, so running it on a
stranger's pull request is safe.

### Supply-chain checks

[`.github/workflows/security.yml`](../.github/workflows/security.yml) runs on
pull requests that change `Cargo.lock`, a `Cargo.toml` or a workflow, on
pushes to main that change `Cargo.lock`, and every Monday:

- **Dependency review** (pull requests): fails when the change adds a
  dependency or action with a known vulnerability of moderate severity or
  worse, from GitHub's advisory database.
- **RustSec advisories**: `cargo audit` checks every crate in `Cargo.lock`
  against the RustSec database and fails on a vulnerability (unmaintained or
  yanked crates are warnings). The weekly run catches advisories published
  after a dependency was added.

Every action in every workflow is pinned to a commit hash; Dependabot moves the
hashes in one grouped pull request a week. Cargo crates and the engine's C++
SDKs are updated by hand. For Cargo crates, Dependabot opens security-fix pull
requests once "Dependabot security updates" is on in the repository settings
(Settings › Code security).

### Engine dependencies

The engine fetches its third-party code with CMake `FetchContent` at pins set
in `engine/CMakeLists.txt`: release tags for the CLAP and VST3 SDKs and the
Signalsmith libraries (each with the commit the tag pointed at,
`DSTUDIO_<NAME>_TAG_COMMIT`), and plain commits for dr_libs and stb, which
decode untrusted audio files. Dependabot cannot see these, so:

- The configure step checks that every fetched checkout is at its pinned
  commit and stops if a tag was moved upstream.
- The **Engine pins** workflow runs `tools/ci/engine_pins.py` every Monday. It
  reports a newer release tag, a moved tag, and, for dr_libs and stb, a change
  upstream to one of the files we compile. While there is something to do it
  keeps the issue "Engine third-party pins need attention" open and current,
  and closes it when every pin is current. Run the script by hand for the same
  report.

To update a pin:

1. Read the upstream release notes or the compare link from the report,
   looking for security fixes and API changes.
2. Change the tag or commit in `engine/CMakeLists.txt`. For a tag, also set
   its `_TAG_COMMIT` (`git ls-remote <repository> 'refs/tags/<tag>^{}'`, or
   without `^{}` for a lightweight tag).
3. Update the version, commit and date in `engine/third_party_licenses.md`,
   and the licence text if upstream changed it.
4. Build and run the engine tests (`ctest`); for a decoder also run the
   decode benchmark (`dstudio_decode_bench`) and compare with main.

### Performance checks

[`.github/workflows/perf.yml`](../.github/workflows/perf.yml) compares on pull
requests that touch `engine/`, `crates/dstudio-core/`, `Cargo.lock`,
`tools/perf/` or the workflow itself, and on
pushes to `main`. It starts on every pull request, because the Instructions
check is required: for any other change its `changes` job skips both
comparisons, and a skipped job counts as passed. It builds every engine benchmark (`engine/bench/`) and the
core's Rust benchmarks (`crates/dstudio-core/benches/`) twice on the same
runner, at the base commit and with the change, and compares them row by row
with [`tools/perf/bench_gate.py`](../tools/perf/bench_gate.py):

- **Instructions** (Linux, the gate): each benchmark runs under Valgrind's
  Callgrind, which starts a new count every time the benchmark prints a line,
  so every table row gets the CPU instructions (all threads) spent producing
  it. Counts repeat almost exactly between runs, so a row more than **1 %**
  above the base fails the check.
- **Time** (Linux, macOS, Windows, advisory): runs on eligible pushes to
  main, manual Performance runs, and benchmark-affecting PRs with the
  `perf-timing` label. Add the label to request the comparison immediately.
  The benchmarks run natively, base and head interleaved for three rounds, fastest round per
  row. A row more than **15 %** slower is re-timed and reported as a warning:
  hosted runners are too noisy for a timing gate, but this catches what
  instruction counts cannot (cache misses, denormals, platform code). If the
  comparison itself fails or times out (a flaky runner, or a benchmark that
  will not run on one OS) that is a warning too. A failed setup step, such as
  installing the build tools, still fails the job.

The comparison tables are on each run's summary page. A regression that is
worth it is accepted with the `perf-regression-accepted` label on the pull
request: the check passes and the report still lists it. A benchmark that
cannot be measured with the change (it crashes, or Callgrind records nothing)
fails the check even with the label. New benchmarks and new
rows are picked up without changes to the script, as long as they print tables
(a row is a line ending in numbers, under a header naming the columns).

Run the same comparison locally (instructions need Linux and Valgrind):

```sh
python3 tools/perf/bench_gate.py all --base origin/main              # instructions + time
python3 tools/perf/bench_gate.py all --base origin/main --mode time  # time only (macOS, Windows)
```

### Release packages

The release workflow runs the full Windows WARP self-test (its three parts,
**Self-test Windows (part K)**) on the packaged Windows build, and the draft
release is created only when all three pass. To check a candidate before
tagging it, dispatch CI for it with `gh workflow run ci.yml --ref <candidate-ref>`
and check the **self-test (Windows, part K)** jobs.

[`.github/workflows/release.yml`](../.github/workflows/release.yml) builds the
installable packages:

| System | Package |
|---|---|
| macOS 13+ | `wav0-Studio-<version>-macos-universal.dmg` (Apple silicon + Intel) |
| Windows x64 | `wav0-Studio-<version>-windows-x64-setup.exe` (installer) and a portable `.zip` |
| Linux x86_64, aarch64 | `wav0-Studio-<version>-linux-<arch>.tar.gz` (run `install.sh`) |

A release also carries each package without the version in its name (`wav0-Studio-macos-universal.dmg`,
`wav0-Studio-windows-x64-setup.exe` and so on), so
`https://github.com/op0ai/wav0/releases/latest/download/<name>` always downloads the newest release. The
website's download buttons use these links.

The macOS app's two architectures build side by side on separate runners and
are joined with `lipo` in a third job. Each package carries the plugin scanner next to the app, where the app looks
for it first, and is smoke-tested on its runner (installed, then started to
render a screenshot). Pushing a tag `vX.Y.Z` builds them from `main` and
creates a **draft** GitHub release (see [Versions and releases](#versions-and-releases)), a `SHA256SUMS.txt` and
a signed build provenance attestation for every package (check a download with
`gh attestation verify <file> --repo op0ai/wav0`); the tag must match the
`version` in the root `Cargo.toml`. A manual run (Actions › Release › Run
workflow) or a pull request that changes the packaging builds the packages as
run artifacts without releasing anything.

Only release tags are signed with a Developer ID and notarised, in a separate
`macos-sign` job that runs in the protected `release` environment; its secrets
(listed at the top of the workflow) are environment secrets, which pull
requests, manual runs and every other job cannot read. Notarisation uses an
App Store Connect API key, not an Apple ID password. Before adding the secrets,
protect the environment (Settings › Environments › `release`: a required
reviewer, deployments from `v*` tags only) and restrict who can create `v*`
tags with a tag ruleset: a signing run then waits for the maintainer's
approval. A tagged release without the secrets fails rather than ship
unsigned, unless the repository variable `ALLOW_UNSIGNED_MACOS` is `true`.
Every other build is signed ad hoc, and macOS asks the user to allow it on
first launch. The Windows packages are not signed yet,
so SmartScreen warns on first run. The packaging scripts are in
[`tools/release/`](../tools/release/).

### Versions and releases

wav0 Studio uses [Semantic Versioning](https://semver.org/), staying on `0.x` while it is pre-alpha:

- **Minor** (`0.1.0` to `0.2.0`): new features, or a change that breaks projects saved by an older version.
- **Patch** (`0.1.0` to `0.1.1`): fixes only.
- **Pre-releases**: `0.2.0-alpha.1`, `-beta.N` or `-rc.N`. They are published as GitHub pre-releases.

The app version is the `version` in the root `Cargo.toml` (every crate shares it). The project file format has its
own version number and changes only when the file format does, independently of the app version.

[`CHANGELOG.md`](../CHANGELOG.md) is the user-facing list of changes, in
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) style. A pull request with a change users would notice
adds a line under **Unreleased**. [`PROGRESS.md`](../PROGRESS.md) stays the detailed development log.

To release:

1. Open a release pull request that sets `version` in `Cargo.toml` (run `cargo check` so `Cargo.lock` follows) and
   moves the Unreleased entries under a new `## [X.Y.Z] - YYYY-MM-DD` heading in `CHANGELOG.md`.
2. Merge it, then tag that commit on `main` and push the tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. The Release workflow checks that the tag matches `Cargo.toml`, is on `main` and has a changelog section, builds
   and signs the packages (the macOS signing job waits for approval in the `release` environment), and creates a
   draft release. Its notes are the changelog section followed by GitHub's generated list of pull requests.
4. Review the draft and its packages, then publish it. Publishing makes it the latest release, which running copies
   find at launch and in Options › Check for Updates… (`crates/dstudio-app/src/updates.rs`, spec 022). Pre-releases
   are never offered there.

The section for the notes is extracted by [`tools/release/changelog-notes.sh`](../tools/release/changelog-notes.sh),
tested in CI by `tools/release/test-changelog-notes.sh`.

### Names

The public app name is **wav0 Studio**, a modified version of Device (AGPL-3.0-or-later; see
[NOTICE.md](../NOTICE.md)). The command-line executable is `wav0-studio`; internal crates, namespaces,
options and environment variables keep their upstream `dstudio` prefix. Projects are `.dsproj` folders whose
`project.json` carries the `wav0-studio-project` format identifier; projects saved with the upstream
identifier still open, and are written with the new one when saved.

Preferences and plugin caches live in `wav0 Studio` (macOS/Windows) or `wav0-studio` (Linux, under
`$XDG_CONFIG_HOME`), the default project folder is `~/Documents/wav0 Studio`, and sound previews use the system
temp folder's `wav0 Studio`. The macOS bundle identifier is `app.wav0.studio`, and the Windows installer has its
own AppId, so wav0 Studio installs beside Device and never shares its settings.
