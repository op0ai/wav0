# Plugin and media path trust

Status: Done · Spec: 028 · Issue: none

## Problem

1. **Untrusted plugin library paths (H1).** When Device instantiates a third-party plugin (VST3 or CLAP), it sends the filesystem `path` stored on the project's `Device` to the engine, which passes it directly to the operating system's dynamic library loader (`dlopen`, `LoadLibraryExW`, `CFBundleLoadExecutable`). Nothing checks whether the plugin matches the scanned plugin catalogue or whether the out-of-process scanner blocklisted it. Opening a shared `.dsproj` bundle — or accepting an Assistant or MCP `edit` command (including via untrusted text inside a project) — can therefore load and execute arbitrary native code in the Device process, and can load blocklisted plugins in-process.
2. **Path traversal when adopting unsaved media on Save (M1).** When saving a project, Device checks whether each project asset lies inside the unsaved-media root (`Controller::unsaved_root` or `temp_root()`) using a lexical prefix check. A path containing `..` segments passes that prefix check and keeps the `..` segments when joined onto `<project>/media/`, or resolves to a file outside the unsaved-media root. Saving a crafted `.dsproj` can move files out of their location (when the first segment under the root is `Unsaved recordings` or `Unsaved renders`) or copy arbitrary files from disk into `<project>/media/`.

## Behaviour

### Third-party plugins on Open, Publish, Export, and AI edits

- Whenever Device prepares or instantiates a non-built-in plugin (for live playback, Export audio, Consolidate, Bounce in place, or Assistant audio listen), `dstudio-engine` enforces a fail-closed catalogue lookup by `(format, id)` against the local scanned plugin catalogue (`Catalog`), ignoring any `path` stored in the project file or supplied by an Assistant/MCP command.
- **Installed and scanned plugin:** Device loads the library from the catalogue's scanned path (and for Audio Units on macOS, applies the same catalogue check before instantiating via the component registry so blocklisted AUs are blocked uniformly) and applies the project's saved plugin state as before. Existing `.dsproj` files created on another machine or before a plugin moved keep loading seamlessly as long as the same `(format, id)` is installed and scanned locally.
- **Uninstalled, unscanned, or blocklisted plugin:** Device does not fall back to the project's stored path. The device stays in the track's chain (or instrument slot) with its saved state preserved so saving does not lose it, shows an error on its card in the bottom device chain (and in the status bar on Open, matching today's load-error reporting), and processes audio as a pass-through (effects) or silence (instruments, without falling back to the built-in Synth).
- **Project opened during the startup scan:** If a project is opened while the initial plugin scan is still running (`ScanState::Scanning`), external plugins wait without flashing a "could not be loaded" status toast (their device cards show a scanning/pending note instead of a load error); once the scan completes, Device republishes and plugins found in the catalogue instantiate automatically.
- **Assistant and MCP `edit` actions:** Any device added or replaced via the Assistant or MCP (`apply_actions`) goes through the same `dstudio-engine` catalogue boundary before instantiation, so an AI turn cannot load an arbitrary library path or any uncatalogued/blocklisted plugin. Installed catalogue plugins resolve solely via their catalogue path.

### Adopting unsaved media on Save

- On Save / Save As, Device brings into `<project>/media/` only files that genuinely reside inside the unsaved-media root (`Controller::unsaved_root` or `temp_root()`), determined after resolving symlinks and `..` segments on disk, with a relative path containing only normal directory and file-name components.
- Normal unsaved takes (under `Unsaved recordings`), unsaved renders (under `Unsaved renders`), and sound previews (under `Sound previews`) continue to be moved or copied into `<project>/media/` as before.
- Any asset path containing `..` traversal or pointing through a symlink outside the unsaved-media root is skipped rather than moved or copied; its asset entry is left unchanged and Save completes normally.

## Requirements

- **R1.** Device must never pass a filesystem `path` originating from a `.dsproj` file, an Assistant turn, or an MCP call to the engine's plugin loader; native library paths for VST3 and CLAP plugins must come exclusively from the scanned plugin catalogue, enforced fail-closed at the `dstudio-engine` boundary (`Engine::set_plugin_catalog`, `Engine::publish`, `Engine::prepare_plugin`, and `offline::Session`).
- **R2.** Every non-built-in plugin device (VST3, CLAP, and Audio Unit) must be matched by `(format, id)` against the scanned plugin catalogue before instantiation across live playback, offline render (Consolidate, Bounce in place), WAV/audio export, and Assistant audio listen.
- **R3.** A non-built-in plugin absent from the scanned catalogue (including plugins blocklisted during scanning) must not be instantiated or loaded; it must remain non-destructive in the project model, report an unavailable/not-scanned status on its device card, and behave as a pass-through (effect) or silence (instrument).
- **R4.** When a project opens while `ScanState::Scanning` is active, external plugins must not load from stored project paths and must not flash false load-error toasts; once the scan finishes, Device must republish and instantiate matching catalogue plugins automatically.
- **R5.** Old and cross-machine `.dsproj` projects whose stored `plugin.path` does not match the local filesystem must still load and instantiate normally whenever the matching `(format, id)` exists in the local scanned catalogue.
- **R6.** On Save, `unsaved_media::adopt` must canonicalize both the unsaved-media root and each candidate asset path, require the canonical candidate path to start with the canonical root, and reject any relative remainder containing non-normal components (`..`, root, or prefix) so files outside the unsaved-media root are never moved or copied.
- **R7.** Legitimate unsaved takes, nested renders, and sound previews — including when the unsaved-media root itself traverses an OS symlink (such as `/var` → `/private/var` on macOS) — must still be moved or copied into `<project>/media/` on Save.

## Acceptance checks

- **A1 (R1, R2, R3):** Engine/app test verifying that a `Device` whose `plugin.path` points to a real test plugin library on disk is **not** loaded when absent from the scanned catalogue (including when blocklisted), and **is** loaded from the catalogue's path (ignoring a tampered `Device::plugin.path`) when present in the catalogue — covering both effects (pass-through) and instruments (silence without falling back to the built-in Synth).
- **A2 (R1, R2):** Offline render test verifying that `OfflineRender` / `offline::Session` refuses or skips a plugin not present in the supplied catalogue rather than loading `Device::plugin.path`.
- **A3 (R1, R2):** Core/app test verifying that an Assistant/MCP `Edit` command carrying an arbitrary `plugin.path` cannot cause that library path to be loaded.
- **A4 (R3, R4):** App test verifying that opening a project while `ScanState::Scanning` is active does not load from stored paths or show a false load-error toast, and finishing the scan instantiates matching catalogue plugins.
- **A5 (R5):** Test verifying that a project with an outdated or foreign `Device::plugin.path` still loads the plugin when `(format, id)` is in the scanned catalogue.
- **A6 (R6, R7):** Unit tests in `unsaved_media` verifying that:
  - an asset path containing `..` under `Unsaved recordings` or another subfolder is skipped (neither moved nor copied);
  - a symlink inside the unsaved-media root pointing to a file outside the root is skipped (neither moved nor copied);
  - normal takes, nested renders, and sound previews (including via a symlinked temp root) still move or copy into `<project>/media/`.

## Out of scope

- All other findings from the external audit (`H2`–`H4`, `M2`–`M9`, `L1`–`L6`, `U1`–`U13`), which will be tracked in separate specs and pull requests.
- Sandboxing / out-of-process hosting of third-party plugins during audio processing (only scanning runs out of process, per [ADR 0003](../../docs/adr/0003-plugins.md)).
- General Assistant/MCP command allow-listing beyond preventing arbitrary plugin library loading.

## Open questions

None.
