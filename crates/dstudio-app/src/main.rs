//! wav0 Studio desktop application (milestone 1).
//!
//! Slint shell (FemtoVG on wgpu 30) + our own wgpu timeline renderer
//! (`gpu/`), wired to the real `dstudio_core::Document` and the C++ engine.
//!
//! ```text
//! wav0-studio [--open <dir>] [--import <wav>...] [--save-to <dir>] [--no-audio]
//!              [--demo] [--state reference-default|reference-mixer|reference-assistant|reference-midi-clip|reference-pianoroll|reference-synth|reference-input-menu|reference-clip-menu|review-clip-menu|reference-settings-audio|review-settings-audio-devices|review-settings-recording-offset|reference-devices-effects|reference-automation|review-automation|review-automation-picker|review-recording|review-midi-recording|review-settings-midi|review-device-chain|review-settings-plugins]
//!              [--synth-page <0..8>  (with --state reference-synth: category page to show)]
//!              [--assistant-fixture <turns.json>  (TEST provider: canned replies, no network)]
//!              [--plugin-fixture <plugins.json>  (TEST seam: fixed plugin catalogue instead of scanning)]
//!              [--load-sample <file.wav>  (into the selected track's sampler, as a file drop)]
//!              [--sampler-tab <0..4>  (with a sampler state: Sample, Pitch, Filter, Amp or Mod tab)]
//!              [--hold-note <0..127>  (with a synth state: hold the note and render 0.75 s offline first)]
//!              [--screenshot <out.png>] [--offscreen] [--exit-after-frames N] [--frame-stats] [--render-bench N] [--self-test]
//!              [--self-test-part <1..3>  (with --self-test or --self-test-audio: the shared setup and one part's sections, for running the parts side by side)]
//!              [--window-width <pt>  (OS window width, default 1440)] [--window-height <pt>  (default 820)] [--assistant-width <px>  (saved docked-assistant width, 297..600)]
//!              [--timeline-zoom <percent>  (horizontal timeline zoom, 100 = default; 100 is 12.76 pt per beat)]
//!              [--zoom <percent>  (interface zoom, default 100 or the saved level; 85 = the design units)]
//!              [--clip-menu <0|1|3|4|5>  (open a clip editor dropdown after --state: Speed, Warp, Grid, Type, Genre; 2, Mode, is disabled)]
//!              [--card-accent <RRGGBB>  (device cards in that colour, e.g. white as on the Master track)]
//! ```

// Drawing and layout code passes geometry, colours and state as plain arguments and keeps
// per-widget closures and tuples inline; splitting those into structs and type aliases
// would add names without making the code clearer.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

static CLIP_MENU_AUDIO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// With `review-clip-bounce-menu`: the audio clip menu opens with its Bounce submenu showing.
static CLIP_MENU_BOUNCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-clip-fades: once the default project's audio clip is in, give it a fade-in and a
/// longer fade-out and select it so its handles show.
static CLIP_FADES_REVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-clip-takes: a 2 s loop recorded three times round (each pass louder) on the Audio
/// track, playing take 3, with its menu's Takes submenu open.
static CLIP_TAKES_REVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-zoom-fit(-before): 2 = clips spread over 16 bars at a close zoom, 1 = then W and H.
static ZOOM_FIT_REVIEW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

mod analyzer_views;
mod api_key;
mod appmenu;
mod assistant_listen;
mod assistant_panel;
mod assistant_provider;
mod assistant_voice;
mod automation;
mod autosave;
mod chain_gaps;
mod chain_presets;
mod clip_bench;
mod clip_render;
mod clipedit;
mod composer;
mod controller;
mod count_in;
mod crash;
mod default_instrument;
mod device_canvas;
mod device_editors;
mod device_fields;
mod device_mod;
mod device_panel;
mod device_views;
mod device_window;
mod device_window_dynamics;
mod device_window_fields;
mod device_window_multiband;
mod device_window_shaper;
mod device_window_spectrum;
mod device_window_wave;
mod device_window_widener;
mod devices;
mod devminimap;
mod dialogs;
mod effect_select;
mod fades;
mod feedback;
mod files;
mod fit;
mod gain_scope;
mod gpu;
mod groups;
mod highlight;
mod live_devices;
mod live_import;
mod live_set;
mod mcp;
mod midi_export;
mod midi_in;
mod minimap;
mod mixer;
mod mp3;
mod panel_fields;
mod panel_graph;
mod panel_multiband;
mod peaks;
mod pianoroll;
mod pointer;
mod prefs;
mod recording;
mod relink;
mod resample;
mod routing;
mod sampler_panel;
mod sections;
mod selection;
mod selftest;
mod send_to_sampler;
mod settings;
mod settings_search;
mod shape_rack;
mod shortcut_presets;
mod shortcuts;
mod showcase;
mod smart_fill;
mod snap;
mod sound_preview;
mod splitters;
mod stepseq;
mod synth;
mod takes;
mod tempo_lane;
mod text_measure;
mod timeline;
mod tools;
mod tour;
mod track_menu;
mod transport_fields;
mod typing;
mod unsaved_media;
mod updates;
mod voice;
mod warpedit;
mod wavgen;
mod window_buttons;
mod zoom;

use controller::{BottomTab, Controller, ImportTarget, gain_from_slider};
use dstudio_core::keymap::{Chord, Context, Keymap};
use dstudio_core::{Project, TrackId, db_to_gain};
use dstudio_engine::{Config, Engine};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

slint::include_modules!();

#[derive(Default, Debug)]
struct Args {
    open: Option<PathBuf>,
    import: Vec<PathBuf>,
    save_to: Option<PathBuf>,
    audio: bool,
    demo: bool,
    reference_default: bool,
    /// Extra panels for the `reference-*` states.
    open_mixer: bool,
    open_assistant: bool,
    /// `--state review-report-bug` / `review-feedback`: the feedback form, open with a draft.
    feedback_demo: Option<feedback::Kind>,
    /// review-master-mute: the master starts muted.
    master_muted: bool,
    /// review-panel-collapsed: the bottom panel starts shut to its tab row.
    panel_collapsed: bool,
    /// reference-assistant / review-assistant-<name>: canned transcript (assistant_panel::assistant_demo).
    assistant_demo: Option<String>,
    /// 1 = reference-midi-clip, 2 = reference-pianoroll.
    midi_state: u8,
    audio_clip_state: bool,
    /// review-resample: the audio clip editor's Resample pressed once the clip is open.
    resample_state: bool,
    /// review-warp: the audio clip state with drum hits, warped (Drums, 1.5x, one marker).
    warp_state: bool,
    /// review-audio-clip-loop: review-warp with the clip looping its second quarter out to
    /// twice its content.
    audio_loop_state: bool,
    /// review-audio-loop-drag: the audio loop state with the loop bar mid-drag, an eighth later.
    audio_loop_drag: bool,
    /// review-reverse: review-warp with the clip reversed.
    reverse_state: bool,
    /// review-warp-stereo: review-warp from a stereo file (hits on the left only).
    stereo_state: bool,
    /// review-warp-hover: review-warp with the pointer over the second warp marker.
    warp_hover: bool,
    /// review-warp-off: review-warp with warp switched off afterwards (dimmed markers).
    warp_off: bool,
    /// reference-synth: Instrument track selected, Devices tab, test-state synth preset.
    synth_state: bool,
    /// --synth-page N: open that category page of the synth device (review screenshots).
    synth_page: Option<usize>,
    /// reference-input-menu: Instrument + Audio tracks, Audio selected, "In" popup open.
    input_menu_state: bool,
    /// reference-clip-menu: Instrument track with a 1-bar MIDI clip at bar 6, its context menu open.
    clip_menu_state: bool,
    /// review-clip-menu: the first audio clip's menu open with the playhead inside it.
    clip_menu_audio: bool,
    /// Step sequencer review state: lane tab shown (0 Steps .. 4 Tie), or None.
    seq_state: Option<i32>,
    /// Clip sidebar pattern list review: 0 empty MIDI clip, 1 chords made, 2 drum patterns made.
    patterns_state: Option<i32>,
    /// reference-settings-audio: Settings open on the Audio page.
    settings_state: bool,
    /// review-settings-audio-devices: Settings › Audio with the Output menu open over the real device list.
    settings_devices_review: bool,
    /// review-settings-recording-offset: Settings › Audio with a +4.5 ms recording offset on the fake input.
    rec_offset_review: bool,
    /// 1 export dialog, 2 unsaved-changes prompt, 3 export dialog on Stems, 4 with its Tracks menu open, 5 on Project,
    /// 6 Check for Updates, 7 Undo History (after a few edits, the last one undone), 8 export dialog at 44.1 kHz,
    /// 9 with a loop region over bars 3-4 and the Range menu open on it.
    dialog_state: u8,
    /// review-update-available / review-update-dialog: the update check finds a newer release
    /// (updates::sample_release), shown as the title-bar pill, or (with dialog state 6) in the dialog.
    update_review: bool,
    settings_general_state: bool,
    /// review-recording: a take in progress (injected input, offline engine) for reviewing
    /// the live recording clip.
    recording_review: bool,
    /// review-midi-recording: the Instrument track armed and a MIDI pass in progress
    /// (injected notes, offline engine).
    midi_recording_review: bool,
    /// review-settings-midi: Settings › MIDI with a SCREENSHOT-ONLY fake input list.
    settings_midi_review: bool,
    /// Settings › MIDI › Default instrument: 1 = its menu open, 2 = a missing plugin chosen.
    default_instrument_review: u8,
    /// Settings › Search settings with this text typed (review-settings-search*).
    settings_search_review: Option<&'static str>,
    /// review-settings-help: Settings › Audio with Buffer size's (i) hovered, its help showing.
    settings_help_review: bool,
    /// review-settings-privacy: Settings › Privacy (6); review-settings-downloads: Downloads (5).
    settings_page_review: Option<usize>,
    /// review-settings-downloads-progress / -ready: the speech model row downloading (false) or
    /// downloaded (true).
    speech_model_review: Option<bool>,
    /// Settings › Shortcuts: 1 the page, 2 recording keys for Tap tempo, 3 Tap tempo unmapped,
    /// 4-6 searching "track", "notes", "transpose".
    shortcuts_review: u8,
    /// reference-automation: Instrument track 1 (MIDI clip at bar 6), Audio track 2 selected,
    /// playhead at bar 6, automation lanes shown (Track Volume at +0.0).
    automation_state: bool,
    /// reference-live (100 % zoom): the default project
    /// with the assistant panel open and the automation lanes shown.
    live_state: bool,
    /// review-automation / review-automation-picker / review-automation-menu: lanes with points
    /// (active, disabled, curved, an expanded extra lane, master) for review; the second also
    /// opens the picker with the Synth submenu; the third shows the Synth's Cutoff lane with a
    /// hovered point's readout and opens the Cutoff knob's right-click menu.
    automation_review: u8,
    /// review-track-heights / review-bottom-collapsed: the demo tracks at 0.25x, 0.5x and 2x
    /// height; the second instead collapses the bottom panel to its tab row.
    splitters_review: u8,
    /// review-files-projects / review-files-folders / review-files-project: Browser › Files with
    /// an empty projects folder, with a generated
    /// "audio" folder of two WAVs open, and with a
    /// saved project open to its tracks, audio files and MIDI clips.
    /// review-files-preview: the audio folder with sine-a440-pulsed.wav playing in the preview
    /// bar.
    /// review-files-sort: the audio folder with the sort menu open.
    files_review: u8,
    /// review-section-added / review-sections-two: one new 8-bar section,
    /// or two with the second selected; review-marker-menu: two, with the first one's menu and
    /// its Color submenu open.
    sections_review: u8,
    /// reference-devices-effects: browser Devices › Effects sub-tab.
    devices_effects_state: bool,
    /// review-device-chain: Instrument track with the Synth and one AU effect.
    device_chain_review: bool,
    /// review-meter-clip: every track and the master clipped 2 s ago and now play at about −12 dB.
    meter_clip_review: bool,
    /// review-chain-gaps (1: instrument track, 2: audio track): meters and "+" between cards.
    chain_gaps_review: u8,
    /// review-effect-selection: three effects on the audio track, the first two selected.
    effect_selection_review: bool,
    /// review-devices-minimap: Instrument track with the Synth and a long chain of built-in effects (the Devices minimap shows).
    devices_minimap_review: bool,
    /// review-tool-menu (1): the timeline's edit tool menu open; review-marquee-range (2): two
    /// MIDI clips with a Marquee range across both tracks.
    tools_review: u8,
    /// review-smart-fill (1), review-smart-fill-type (2), review-smart-fill-record (3): Smart Fill on,
    /// bars 5 to 7 of the Instrument track marked, the box open on Create, its Type menu, or Record.
    smart_fill_review: u8,
    /// review-snap-menu: the timeline's snap menu open, with 1/8 chosen.
    snap_menu_review: bool,
    key_change_review: bool,
    relink_review: bool,
    /// review-count-in-menu: count-in set to 1 bar, the record button's count-in menu open.
    count_in_menu_review: bool,
    /// review-tempo-lane: a song with tempo changes (120, a ramp from 140 at bar 3 down to 96 at
    /// bar 5), the master row on Song › Tempo, a MIDI clip across the changes, the playhead in the
    /// ramp (spec 015).
    tempo_review: bool,
    /// review-track-menu: track 1's header menu open with its Color submenu.
    /// review-track-drag: track 1's header dragged below track 2, the drop line showing.
    track_menu_review: u8,
    /// review-clip-selection: three MIDI clips on the Instrument track, two selected, and a
    /// selection box being drawn over the third.
    clip_selection_review: bool,
    /// review-returns: the default project with two return tracks (Audio sends to A post-fader
    /// and B pre-fader, Instrument to A), the mixer open with the Sends sections expanded.
    /// review-returns-strip: the same project, Audio selected, channel strip on its Sends tab.
    /// review-returns-empty: the default project, Audio selected, Sends tab with no returns yet.
    /// review-returns-options: review-returns with the options of Audio's send to B open.
    /// review-return-sends: review-returns with Return A sending into Return B at -6 dB and
    /// Return A selected (spec 016). review-return-sends-strip: the same, mixer closed, channel
    /// strip on Return A's Sends tab.
    returns_review: u8,
    /// review-groups*: 1 the two tracks in a group, 2 folded, 3 in the mixer.
    groups_review: u8,
    /// review-strip-trim: the default project, Audio selected, its channel strip at -6.0 dB trim,
    /// 150 % width, mono on (spec 005).
    strip_review: bool,
    /// review-transport-sig / review-transport-key: tempo 97.5, 6/8 and A minor set, with the
    /// transport bar's Sig menu (1) or key picker (2) open.
    transport_review: u8,
    /// review-track-rename: track 1 renamed "Lead vox", the inspector's name field open.
    track_rename_review: bool,
    /// reference-<built-in device id>: that device alone in an audio track's chain (an instrument on an instrument track).
    device_state: Option<&'static str>,
    /// A parameter the device-window review sets first (review-window-spectrum-2d / -split).
    window_param: Option<(&'static str, f32)>,
    /// window-<built-in device id>: as reference-<id>, with the device's window open.
    device_window: bool,
    /// review-window-<id>: a test signal runs through the device so its window's meters and
    /// analyser show something.
    window_signal: bool,
    /// Files loaded as if dropped on the window (after the state is set up).
    load_sample: Vec<PathBuf>,
    /// --sampler-tab N: with a sampler state, show that tab (review screenshots).
    sampler_tab: Option<i32>,
    /// Test hook: hold this note on the selected synth and render 0.75 s offline before the
    /// first frame, so the pictures show a voice's live modulation.
    hold_note: Option<u8>,
    /// Never show the window (renders for --screenshot fall back to offscreen snapshots).
    offscreen: bool,
    /// review-analyzers: Pitch Corrector, Tuner and Spectrum fed 2 s of a sung-like line.
    analyzers_review: bool,
    /// reference-lfo / reference-chain: 1 an LFO aimed at a Compressor, 2 a chain head
    /// (macro panel open) holding a Compressor and the CLAP test plugin's card.
    /// review-chain-presets: 3 the factory chain "Lead Vocal Polish" with its name menu open and
    /// Browser › Devices › Chains › Vocals; review-chain-add: 4 Add device › Chains › Vocals.
    modulation_state: u8,
    /// review-settings-plugins: Settings open on the Plugins page.
    plugins_page_review: bool,
    /// review-plugin-folders: the same with two custom plugin folders, one of them missing.
    plugin_folders_review: bool,
    assistant_fixture: Option<PathBuf>,
    plugin_fixture: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    exit_after_frames: Option<u64>,
    zoom: Option<u32>,
    /// --window-width <pt>: OS window width in points (default 1440), for narrow-window reviews.
    window_width: Option<f32>,
    /// --window-height <pt>: OS window height in points (default 820), for tall device windows.
    window_height: Option<f32>,
    /// --assistant-width <px>: saved docked-assistant width in 100%-zoom px (297..600), for reviews.
    assistant_width: Option<f32>,
    /// review-assistant-full: the docked assistant at the full window height.
    assistant_full: bool,
    /// review-title-rename: the title bar's project name field open.
    title_rename_review: bool,
    /// review-synth-presets: reference-synth with the Synth's factory sound list open.
    synth_presets_review: bool,
    /// review-instrument-sounds: reference-synth with the Instruments browser open on the Synth's
    /// Bass sounds.
    instrument_sounds_review: bool,
    /// review-sound-preview: review-instrument-sounds with Analog Kick clicked (Drums open): its
    /// note plays in the preview bar.
    sound_preview_review: bool,
    clip_menu: Option<i32>,
    /// --ac-edit N: with review-warp, open the typed-value box (0 Original BPM, 1 Transpose).
    ac_edit: Option<i32>,
    frame_stats: bool,
    /// --bench-clip-render idle|bounce: frame statistics split around a clip render (src/clip_bench.rs).
    bench_clip_render: Option<bool>,
    /// --timeline-zoom <percent>: horizontal timeline zoom at start (100 = the default).
    timeline_zoom: Option<f64>,
    /// --render-bench N: offscreen, render the state N times and print the mean / median /
    /// p95 milliseconds per full window render (Slint + wgpu surfaces + readback), then exit.
    render_bench: u32,
    /// --drag-bench track|bottom|devmm|devmm-still: with --render-bench, move a track-height or splitter drag
    /// one step (controller update + view-model sync) before each render; devmm adds and removes
    /// a device every 24 renders so the Devices minimap fades and glides (devmm-still: the same without the motion, as a baseline).
    drag_bench: Option<String>,
    /// --showcase <view>: after --open, one of the artwork views (src/showcase.rs).
    showcase: Option<String>,
    self_test: bool,
    /// --self-test-part K: run only part K of the self-test (selftest::SECTIONS).
    self_test_part: Option<usize>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { audio: true, ..Default::default() };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let value = |i: &mut usize| -> Result<String, String> {
        *i += 1;
        v.get(*i).cloned().ok_or_else(|| format!("missing value for {}", v[*i - 1]))
    };
    while i < v.len() {
        match v[i].as_str() {
            "--open" => a.open = Some(value(&mut i)?.into()),
            "--import" => {
                a.import.push(value(&mut i)?.into());
                while v.get(i + 1).is_some_and(|s| !s.starts_with("--")) {
                    i += 1;
                    a.import.push(v[i].clone().into());
                }
            }
            "--save-to" => a.save_to = Some(value(&mut i)?.into()),
            "--no-audio" => a.audio = false,
            "--demo" => a.demo = true,
            "--state" => match value(&mut i)?.as_str() {
                "reference-default" => a.reference_default = true,
                "reference-mixer" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                }
                "review-master-mute" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.master_muted = true;
                }
                "review-panel-collapsed" => {
                    a.reference_default = true;
                    a.panel_collapsed = true;
                }
                "reference-assistant" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                }
                "review-assistant-narrow" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                    a.assistant_width = Some(600.0);
                    a.window_width.get_or_insert(1470.0);
                }
                "review-assistant-full" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                    a.assistant_full = true;
                }
                "review-title-rename" => {
                    a.reference_default = true;
                    a.title_rename_review = true;
                }
                s if s.starts_with("review-assistant-") => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = s.strip_prefix("review-assistant-").map(String::from);
                }
                "review-report-bug" => {
                    a.reference_default = true;
                    a.feedback_demo = Some(feedback::Kind::Bug);
                }
                "review-feedback" => {
                    a.reference_default = true;
                    a.feedback_demo = Some(feedback::Kind::Feedback);
                }
                "reference-midi-clip" => {
                    a.reference_default = true;
                    a.midi_state = 1;
                }
                "reference-pianoroll" => {
                    a.reference_default = true;
                    a.midi_state = 2;
                }
                "review-scale" => {
                    a.reference_default = true;
                    a.midi_state = 5;
                }
                "review-scale-fold" => {
                    a.reference_default = true;
                    a.midi_state = 6;
                }
                "review-scale-menu" => {
                    a.reference_default = true;
                    a.midi_state = 7;
                }
                "review-footer-focus" => {
                    a.reference_default = true;
                    a.midi_state = 10;
                }
                "review-pr-zoom" => {
                    a.reference_default = true;
                    a.midi_state = 11;
                }

                "review-pr-typing" => {
                    a.reference_default = true;
                    a.midi_state = 12;
                }
                "review-pr-reverse" => {
                    a.reference_default = true;
                    a.midi_state = 13;
                }
                "review-pr-velocity" => {
                    a.reference_default = true;
                    a.midi_state = 14;
                }
                "review-clip-loop" => {
                    a.reference_default = true;
                    a.midi_state = 8;
                }
                "review-clip-loop-off" => {
                    a.reference_default = true;
                    a.midi_state = 9;
                }
                "review-corner-loop-before" => {
                    a.reference_default = true;
                    a.midi_state = 15;
                }
                "review-corner-loop-after" => {
                    a.reference_default = true;
                    a.midi_state = 16;
                }
                "review-smart-quantize" => {
                    a.reference_default = true;
                    a.midi_state = 3;
                }
                "review-smart-quantize-done" => {
                    a.reference_default = true;
                    a.midi_state = 4;
                }
                "reference-audio-clip" => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                }
                "review-resample" => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                    a.resample_state = true;
                }
                s @ ("review-warp"
                | "review-warp-hover"
                | "review-warp-off"
                | "review-reverse"
                | "review-warp-stereo"
                | "review-audio-clip-loop"
                | "review-audio-loop-drag") => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                    a.warp_state = true;
                    a.audio_loop_state = s == "review-audio-clip-loop" || s == "review-audio-loop-drag";
                    a.audio_loop_drag = s == "review-audio-loop-drag";
                    a.reverse_state = s == "review-reverse";
                    a.stereo_state = s == "review-warp-stereo";
                    a.warp_hover = s == "review-warp-hover";
                    a.warp_off = s == "review-warp-off";
                }
                "reference-synth" => {
                    a.reference_default = true;
                    a.synth_state = true;
                }
                "review-synth-presets" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.synth_presets_review = true;
                }
                "review-sound-preview" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.instrument_sounds_review = true;
                    a.sound_preview_review = true;
                }
                "review-instrument-sounds" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.instrument_sounds_review = true;
                }
                "reference-input-menu" => {
                    a.reference_default = true;
                    a.input_menu_state = true;
                }
                s if s.starts_with("review-patterns-") => {
                    a.reference_default = true;
                    a.patterns_state = s.rsplit('-').next().and_then(|l| l.parse().ok());
                }
                s if s.starts_with("review-step-sequencer") => {
                    a.reference_default = true;
                    a.seq_state = Some(s.rsplit('-').next().and_then(|l| l.parse().ok()).unwrap_or(0));
                }
                "reference-export" => {
                    a.reference_default = true;
                    a.dialog_state = 1;
                }
                "reference-unsaved" => {
                    a.reference_default = true;
                    a.dialog_state = 2;
                }
                "review-export-stems" => {
                    a.reference_default = true;
                    a.dialog_state = 3;
                }
                "review-export-stems-menu" => {
                    a.reference_default = true;
                    a.dialog_state = 4;
                }
                "review-export-project" => {
                    a.reference_default = true;
                    a.dialog_state = 5;
                }
                "review-check-updates" => {
                    a.reference_default = true;
                    a.dialog_state = 6;
                }
                "review-update-available" => {
                    a.reference_default = true;
                    a.update_review = true;
                }
                "review-update-dialog" => {
                    a.reference_default = true;
                    a.update_review = true;
                    a.dialog_state = 6;
                }
                "review-export-44k" => {
                    a.reference_default = true;
                    a.dialog_state = 8;
                }
                "review-export-range" => {
                    a.reference_default = true;
                    a.dialog_state = 9;
                }
                "review-export-mp3" => {
                    a.reference_default = true;
                    a.dialog_state = 10;
                }
                "review-export-effects" => {
                    a.reference_default = true;
                    a.dialog_state = 11;
                }
                "review-undo-history" => {
                    a.reference_default = true;
                    a.dialog_state = 7;
                }
                "reference-settings-general" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.settings_general_state = true;
                }
                "reference-clip-menu" => {
                    a.reference_default = true;
                    a.clip_menu_state = true;
                }
                "review-clip-menu" => {
                    a.reference_default = true;
                    a.clip_menu_audio = true;
                }
                "review-clip-fades" => {
                    a.reference_default = true;
                    CLIP_FADES_REVIEW.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "review-clip-takes" => {
                    a.reference_default = true;
                    CLIP_TAKES_REVIEW.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "review-clip-bounce-menu" => {
                    a.reference_default = true;
                    a.clip_menu_audio = true;
                    CLIP_MENU_BOUNCE.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "reference-settings-audio" => {
                    a.reference_default = true;
                    a.settings_state = true;
                }
                "review-settings-recording-offset" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.rec_offset_review = true;
                }
                "review-settings-audio-devices" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.settings_devices_review = true;
                }
                "reference-live" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.live_state = true;
                }
                "reference-automation" => {
                    a.reference_default = true;
                    a.automation_state = true;
                }
                "review-track-heights" => {
                    a.reference_default = true;
                    a.splitters_review = 1;
                }
                "review-section-added" => {
                    a.reference_default = true;
                    a.sections_review = 1;
                }
                st @ ("review-zoom-fit" | "review-zoom-fit-before") => {
                    a.reference_default = true;
                    ZOOM_FIT_REVIEW.store(if st == "review-zoom-fit" { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
                }
                "review-sections-two" => {
                    a.reference_default = true;
                    a.sections_review = 2;
                }
                "review-marker-menu" => {
                    a.reference_default = true;
                    a.sections_review = 3;
                }
                "review-bottom-collapsed" => {
                    a.reference_default = true;
                    a.splitters_review = 2;
                }
                s if s.starts_with("review-files-") => {
                    a.reference_default = true;
                    a.files_review = match s {
                        "review-files-projects" => 1,
                        "review-files-folders" => 2,
                        "review-files-project" => 3,
                        "review-files-preview" => 4,
                        "review-files-sort" => 5,
                        _ => {
                            return Err(format!(
                                "unknown state {s} (supported: review-files-projects, review-files-folders, review-files-project, review-files-preview, review-files-sort)"
                            ));
                        }
                    };
                }
                "review-automation" => {
                    a.reference_default = true;
                    a.automation_review = 1;
                }
                "review-automation-picker" => {
                    a.reference_default = true;
                    a.automation_review = 2;
                }
                "review-automation-menu" => {
                    a.reference_default = true;
                    a.automation_review = 3;
                }
                st @ ("review-automation-lanes" | "review-automation-lane-menu") => {
                    a.reference_default = true;
                    a.automation_review = if st == "review-automation-lanes" { 4 } else { 5 };
                }
                "reference-devices-effects" => {
                    a.reference_default = true;
                    a.devices_effects_state = true;
                }
                st @ ("review-chain-gaps" | "review-chain-gaps-audio") => {
                    a.reference_default = true;
                    a.chain_gaps_review = if st.ends_with("audio") { 2 } else { 1 };
                }
                "review-effect-selection" => {
                    a.reference_default = true;
                    a.effect_selection_review = true;
                }
                "review-device-chain" => {
                    a.reference_default = true;
                    a.device_chain_review = true;
                }
                "review-meter-clip" => {
                    a.reference_default = true;
                    a.meter_clip_review = true;
                }
                "review-devices-minimap" => {
                    a.reference_default = true;
                    a.devices_minimap_review = true;
                }
                "review-returns" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.returns_review = 1;
                }
                st @ ("review-groups" | "review-groups-folded" | "review-groups-mixer" | "review-group-sends") => {
                    a.reference_default = true;
                    a.open_mixer = matches!(st, "review-groups-mixer" | "review-group-sends");
                    a.groups_review = match st {
                        "review-groups" => 1,
                        "review-groups-folded" => 2,
                        "review-groups-mixer" => 3,
                        _ => 4,
                    };
                }
                "review-returns-strip" => {
                    a.reference_default = true;
                    a.returns_review = 2;
                }
                "review-strip-trim" => {
                    a.reference_default = true;
                    a.strip_review = true;
                }
                "review-returns-empty" => {
                    a.reference_default = true;
                    a.returns_review = 3;
                }
                "review-returns-options" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.returns_review = 4;
                }
                st @ ("review-return-sends" | "review-return-sends-strip") => {
                    a.reference_default = true;
                    a.open_mixer = st == "review-return-sends";
                    a.returns_review = if st == "review-return-sends" { 5 } else { 6 };
                }
                "review-track-rename" => {
                    a.reference_default = true;
                    a.track_rename_review = true;
                }
                "review-relink" => {
                    a.reference_default = true;
                    a.relink_review = true;
                }
                "review-key-change" => {
                    a.reference_default = true;
                    a.key_change_review = true;
                }
                st @ ("review-smart-fill" | "review-smart-fill-type" | "review-smart-fill-record") => {
                    a.reference_default = true;
                    a.smart_fill_review = match st {
                        "review-smart-fill" => 1,
                        "review-smart-fill-type" => 2,
                        _ => 3,
                    };
                }
                st @ ("review-tool-menu" | "review-marquee-range") => {
                    a.reference_default = true;
                    a.tools_review = if st == "review-tool-menu" { 1 } else { 2 };
                }
                "review-snap-menu" => {
                    a.reference_default = true;
                    a.snap_menu_review = true;
                }
                "review-count-in-menu" => {
                    a.reference_default = true;
                    a.count_in_menu_review = true;
                }
                "review-tempo-lane" => {
                    a.reference_default = true;
                    a.tempo_review = true;
                }
                "review-clip-selection" => {
                    a.reference_default = true;
                    a.clip_selection_review = true;
                }
                st @ ("review-add-track-menu" | "review-lane-menu") => {
                    a.reference_default = true;
                    a.track_menu_review = if st == "review-add-track-menu" { 3 } else { 4 };
                }
                st @ ("review-track-menu" | "review-track-drag") => {
                    a.reference_default = true;
                    a.track_menu_review = if st.ends_with("menu") { 1 } else { 2 };
                }
                st @ ("review-transport-sig" | "review-transport-key") => {
                    a.reference_default = true;
                    a.transport_review = if st.ends_with("sig") { 1 } else { 2 };
                }
                "reference-lfo" => {
                    a.reference_default = true;
                    a.modulation_state = 1;
                }
                "reference-chain" => {
                    a.reference_default = true;
                    a.modulation_state = 2;
                }
                st @ ("review-chain-presets" | "review-chain-add") => {
                    a.reference_default = true;
                    a.modulation_state = if st.ends_with("presets") { 3 } else { 4 };
                }
                s if s.strip_prefix("reference-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("reference-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                }
                s if s.strip_prefix("window-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("window-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                    a.device_window = true;
                }
                st @ ("review-window-spectrum-2d" | "review-window-spectrum-split") => {
                    a.reference_default = true;
                    a.device_state = Some("spectrum");
                    a.device_window = true;
                    a.window_signal = true;
                    a.window_param = Some(("display_mode", if st.ends_with("2d") { 0.0 } else { 2.0 }));
                }
                s if s.strip_prefix("review-window-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("review-window-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                    a.device_window = true;
                    a.window_signal = true;
                }
                "review-settings-plugins" => {
                    a.reference_default = true;
                    a.plugins_page_review = true;
                }
                "review-plugin-folders" => {
                    a.reference_default = true;
                    a.plugins_page_review = true;
                    a.plugin_folders_review = true;
                }
                "review-analyzers" => {
                    a.reference_default = true;
                    a.analyzers_review = true;
                    a.audio = false;
                }
                "review-recording" => {
                    a.reference_default = true;
                    a.recording_review = true;
                    a.audio = false;
                }
                "review-midi-recording" => {
                    a.reference_default = true;
                    a.midi_recording_review = true;
                    a.audio = false;
                }
                "review-settings-midi" => {
                    a.reference_default = true;
                    a.settings_midi_review = true;
                }
                st @ ("review-settings-privacy" | "review-settings-downloads") => {
                    a.reference_default = true;
                    a.settings_page_review = Some(if st.ends_with("privacy") { settings_search::PRIVACY_PAGE } else { 5 });
                }
                // Voice input (spec 024): Downloads with the speech model part way down (31 of 82 MB)
                // or downloaded.
                st @ ("review-settings-downloads-progress" | "review-settings-downloads-ready") => {
                    a.reference_default = true;
                    a.settings_page_review = Some(5);
                    a.speech_model_review = Some(st.ends_with("ready"));
                }
                "review-settings-help" => {
                    a.reference_default = true;
                    a.settings_help_review = true;
                }
                st @ ("review-settings-search" | "review-settings-search-none") => {
                    a.reference_default = true;
                    a.settings_search_review = Some(if st.ends_with("none") { "zzz" } else { "latency" });
                }
                st @ ("review-default-instrument" | "review-default-instrument-missing") => {
                    a.reference_default = true;
                    a.settings_midi_review = true;
                    a.default_instrument_review = if st.ends_with("missing") { 2 } else { 1 };
                }
                st @ ("review-shortcuts"
                | "review-shortcuts-recording"
                | "review-shortcuts-unmapped"
                | "review-shortcuts-tracks"
                | "review-shortcuts-notes"
                | "review-shortcuts-transpose"
                | "review-shortcuts-strip"
                | "review-shortcuts-zoom"
                | "review-shortcuts-move"
                | "review-shortcuts-mouse"
                | "review-shortcuts-preset-menu"
                | "review-shortcuts-logic") => {
                    a.reference_default = true;
                    a.shortcuts_review = match st {
                        "review-shortcuts-recording" => 2,
                        "review-shortcuts-unmapped" => 3,
                        "review-shortcuts-tracks" => 4,
                        "review-shortcuts-notes" => 5,
                        "review-shortcuts-transpose" => 6,
                        "review-shortcuts-strip" => 7,
                        "review-shortcuts-zoom" => 8,
                        "review-shortcuts-move" => 9,
                        "review-shortcuts-mouse" => 10,
                        "review-shortcuts-preset-menu" => 11,
                        "review-shortcuts-logic" => 12,
                        _ => 1,
                    };
                }
                s => {
                    return Err(format!(
                        "unknown state {s} (supported: reference-default, reference-mixer, reference-assistant, reference-midi-clip, reference-pianoroll, reference-synth, reference-input-menu, reference-settings-audio, review-settings-audio-devices, review-settings-recording-offset, reference-devices-effects, reference-automation, reference-live, review-automation, review-automation-picker, review-recording, review-midi-recording, review-settings-midi, review-shortcuts, review-shortcuts-recording, review-shortcuts-unmapped, review-shortcuts-tracks, review-shortcuts-notes, review-shortcuts-transpose, review-shortcuts-strip, review-shortcuts-zoom, review-shortcuts-move, review-shortcuts-mouse, review-shortcuts-preset-menu, review-shortcuts-logic, review-device-chain, review-meter-clip, review-effect-selection, review-devices-minimap, review-returns, review-returns-strip, review-returns-empty, review-returns-options, review-return-sends, review-return-sends-strip, review-tool-menu, review-marquee-range, review-smart-fill, review-smart-fill-type, review-smart-fill-record, review-synth-presets, review-instrument-sounds, review-sound-preview, review-title-rename, review-snap-menu, review-count-in-menu, review-tempo-lane, review-clip-takes, review-track-menu, review-add-track-menu, review-lane-menu, review-track-drag, review-clip-selection, review-transport-sig, review-transport-key, review-track-rename, review-audio-loop-drag, review-pr-zoom, review-pr-typing, review-pr-reverse, review-pr-velocity, reference-<built-in device id> e.g. reference-compressor, window-<id> and review-window-<id> (expanded window, review- with a test signal), review-window-spectrum-<2d|split>, reference-lfo, reference-chain, review-chain-presets, review-chain-add, review-settings-plugins, review-settings-search, review-settings-search-none, review-settings-help, review-strip-trim, review-plugin-folders, review-analyzers, review-assistant-<empty|key|turn|point|draft|steps|error|busy|highlight|narrow|full>)"
                    ));
                }
            },
            "--showcase" => {
                let view = value(&mut i)?;
                if !showcase::VIEWS.contains(&view.as_str()) {
                    return Err(format!("--showcase: want one of {}, got {view}", showcase::VIEWS.join(", ")));
                }
                a.showcase = Some(view);
            }
            "--synth-page" => a.synth_page = Some(value(&mut i)?.parse().map_err(|e| format!("--synth-page: {e}"))?),
            "--assistant-fixture" => a.assistant_fixture = Some(value(&mut i)?.into()),
            "--plugin-fixture" => a.plugin_fixture = Some(value(&mut i)?.into()),
            "--screenshot" => a.screenshot = Some(value(&mut i)?.into()),
            "--offscreen" => a.offscreen = true,
            "--card-accent" => {
                let hex = value(&mut i)?;
                let hex = hex.trim_start_matches('#');
                if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!("--card-accent: want six hex digits (RRGGBB), got {hex:?}"));
                }
                let c = u32::from_str_radix(hex, 16).map_err(|e| format!("--card-accent: {e}"))?;
                let _ = controller::CARD_ACCENT.set(timeline::rgb(c));
            }
            "--load-sample" => a.load_sample.push(value(&mut i)?.into()),
            "--hold-note" => a.hold_note = Some(value(&mut i)?.parse().map_err(|e| format!("--hold-note: {e}"))?),
            "--sampler-tab" => a.sampler_tab = Some(value(&mut i)?.parse().map_err(|e| format!("--sampler-tab: {e}"))?),
            "--exit-after-frames" => a.exit_after_frames = Some(value(&mut i)?.parse().map_err(|e| format!("--exit-after-frames: {e}"))?),
            "--clip-menu" => {
                let m: i32 = value(&mut i)?.parse().map_err(|e| format!("--clip-menu: {e}"))?;
                if ![0, 1, 3, 4, 5].contains(&m) {
                    return Err(format!("--clip-menu: want 0, 1, 3, 4 or 5 (2, Mode, is disabled), got {m}"));
                }
                a.clip_menu = Some(m);
            }
            "--window-width" => {
                let w: f32 = value(&mut i)?.parse().map_err(|e| format!("--window-width: {e}"))?;
                if !(600.0..=4000.0).contains(&w) {
                    return Err(format!("--window-width: want 600..4000 points, got {w}"));
                }
                a.window_width = Some(w);
            }
            "--window-height" => {
                let h: f32 = value(&mut i)?.parse().map_err(|e| format!("--window-height: {e}"))?;
                if !(400.0..=3000.0).contains(&h) {
                    return Err(format!("--window-height: want 400..3000 points, got {h}"));
                }
                a.window_height = Some(h);
            }
            "--assistant-width" => {
                let w: f32 = value(&mut i)?.parse().map_err(|e| format!("--assistant-width: {e}"))?;
                if !w.is_finite() {
                    return Err(format!("--assistant-width: {w} is not a width"));
                }
                a.assistant_width = Some(w.clamp(297.0, 600.0));
            }
            "--ac-edit" => a.ac_edit = Some(value(&mut i)?.parse().map_err(|e| format!("--ac-edit: {e}"))?),
            "--zoom" => a.zoom = Some(value(&mut i)?.trim_end_matches('%').parse().map_err(|e| format!("--zoom: {e}"))?),
            "--frame-stats" => a.frame_stats = true,
            "--bench-clip-render" => {
                a.bench_clip_render = Some(match value(&mut i)?.as_str() {
                    "idle" => false,
                    "bounce" => true,
                    v => return Err(format!("--bench-clip-render: want idle or bounce, got {v}")),
                })
            }
            "--timeline-zoom" => {
                let z: f64 = value(&mut i)?.trim_end_matches('%').parse().map_err(|e| format!("--timeline-zoom: {e}"))?;
                if z.is_nan() {
                    return Err(format!("--timeline-zoom: invalid percentage {z}"));
                }
                a.timeline_zoom = Some(z);
            }
            "--drag-bench" => {
                let v = value(&mut i)?;
                if !["track", "bottom", "devmm", "devmm-still"].contains(&v.as_str()) {
                    return Err(format!("--drag-bench: want track, bottom, devmm or devmm-still, got {v:?}"));
                }
                a.drag_bench = Some(v.to_string());
            }
            "--render-bench" => {
                a.render_bench = value(&mut i)?.parse().map_err(|e| format!("--render-bench: {e}"))?;
                if a.render_bench == 0 {
                    return Err("--render-bench: the count must be at least 1".into());
                }
                a.offscreen = true;
                a.audio = false;
            }
            "--self-test" | "--self-test-audio" => {
                a.self_test = true;
                a.demo = true;
                // --self-test-audio also plays ~1 s through the device at -40 dB master.
                a.audio = v[i] == "--self-test-audio";
            }
            "--self-test-part" => {
                let v = value(&mut i)?;
                let k = v.parse::<usize>().ok().filter(|k| (1..=selftest::PARTS).contains(k));
                a.self_test_part = Some(k.ok_or(format!("--self-test-part: want 1 to {}, got {v:?}", selftest::PARTS))?);
            }
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("main.rs")
                        .lines()
                        .take_while(|l| l.starts_with("//!"))
                        .skip(6)
                        .filter(|l| !l.contains("```"))
                        .map(|l| l.trim_start_matches("//! "))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    // Screenshot / benchmark runs are offline: no audio output while verifying.
    if a.screenshot.is_some() || a.exit_after_frames.is_some() {
        a.audio = false;
    }
    if a.screenshot.is_some() && a.exit_after_frames.is_none() {
        a.exit_after_frames = Some(30);
    }
    if a.self_test_part.is_some() && !a.self_test {
        return Err("--self-test-part needs --self-test or --self-test-audio".into());
    }
    Ok(a)
}

#[derive(Default)]
struct Series(Vec<f64>);
impl Series {
    fn summary(&self) -> String {
        if self.0.is_empty() {
            return "null".into();
        }
        let mut s = self.0.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
        let avg = s.iter().sum::<f64>() / s.len() as f64;
        format!(
            "{{\"avg\":{avg:.3},\"p50\":{:.3},\"p95\":{:.3},\"p99\":{:.3},\"max\":{:.3}}}",
            pct(0.5),
            pct(0.95),
            pct(0.99),
            s[s.len() - 1]
        )
    }
}

/// Render-loop state (wgpu renderer + timing), main thread only.
struct Frame {
    renderer: Option<gpu::Renderer>,
    dl: gpu::DrawList,
    /// Piano roll: a second offscreen texture with its own renderer instance.
    pr_renderer: Option<gpu::Renderer>,
    pr_dl: gpu::DrawList,
    pr_visible: bool,
    adapter: String,
    interval: Series,
    ours: Series,
    slint: Series,
    last_before: Option<Instant>,
    slint_start: Option<Instant>,
    ready_frames: u64,
    setup_done: bool,
    shot_taken: bool,
    saved: bool,
    tex: (u32, u32),
    /// --bench-clip-render: 0 before, 1 during, 2 after the render; frames of each phase
    /// (interval, timeline cpu, slint render cpu).
    phase: usize,
    phase_from: u64,
    phases: [[Series; 3]; 3],
    bench: bool,
}

/// macOS turns ⌥+letter into another character (⌥M = "µ"). Map the US layout's ones back
/// to their key so ⌥ shortcuts (⌘⌥M, ⌘⌥4) work there. Dead keys (⌥E, ⌥I, ⌥N, ⌥U, ⌥`) type
/// nothing and can't be mapped.
fn option_base(text: &str) -> Option<&'static str> {
    const LETTERS: [(&str, &str); 22] = [
        ("å", "A"),
        ("∫", "B"),
        ("ç", "C"),
        ("∂", "D"),
        ("ƒ", "F"),
        ("©", "G"),
        ("˙", "H"),
        ("∆", "J"),
        ("˚", "K"),
        ("¬", "L"),
        ("µ", "M"),
        ("ø", "O"),
        ("π", "P"),
        ("œ", "Q"),
        ("®", "R"),
        ("ß", "S"),
        ("†", "T"),
        ("√", "V"),
        ("∑", "W"),
        ("≈", "X"),
        ("¥", "Y"),
        ("Ω", "Z"),
    ];
    const DIGITS: [(&str, &str); 10] =
        [("¡", "1"), ("™", "2"), ("£", "3"), ("¢", "4"), ("∞", "5"), ("§", "6"), ("¶", "7"), ("•", "8"), ("ª", "9"), ("º", "0")];
    LETTERS.iter().chain(DIGITS.iter()).find(|(c, _)| *c == text).map(|(_, k)| *k)
}

/// Slint key text -> keymap key name.
fn key_name(text: &str) -> Option<String> {
    let k = match text {
        " " => "Space",
        "\n" | "\r" => "Enter",
        "\u{7f}" => "Delete",
        "\u{8}" => "Backspace",
        "\u{1b}" => "Escape",
        // Slint sends ⇧Tab as Backtab.
        "\t" | "\u{19}" => "Tab",
        "\u{F700}" => "Up",
        "\u{F701}" => "Down",
        "\u{F702}" => "Left",
        "\u{F703}" => "Right",
        "," => "Comma",
        "." => "Period",
        "\u{14}" => "CapsLock",
        // F1..F12 (Slint sends them as private-use characters).
        t if t.chars().count() == 1 && ('\u{F704}'..='\u{F70F}').contains(&t.chars().next().unwrap_or(' ')) => {
            return Some(format!("F{}", t.chars().next().unwrap_or(' ') as u32 - 0xF704 + 1));
        }
        t if t.chars().count() == 1 && t.chars().all(|c| c.is_ascii_graphic()) => return Some(t.to_ascii_uppercase()),
        _ => return None,
    };
    Some(k.into())
}

/// The core default preset plus app-level view bindings that `dstudio_core::keymap`
/// does not define.
pub fn app_keymap() -> Keymap {
    use dstudio_core::keymap::{Binding, Condition};
    let mut k = Keymap::default_preset();
    for (action, chord) in [("view.toggle_mixer", "primary+alt+m"), ("view.toggle_assistant", "primary+shift+a"), ("view.escape", "escape")]
    {
        k.bindings.push(Binding {
            action: action.into(),
            chords: vec![Chord::parse(chord).expect("valid chord")],
            when: Condition::Always,
        });
    }
    // Arm / input monitoring on the selected track (the core preset has no bindings for them).
    // Added only if the core lacks them.
    for (action, chord) in [("track.arm", "shift+r"), ("track.monitor", "i"), ("track.rename", "primary+r"), ("track.group", "primary+g")] {
        if k.chords_for(action).is_empty() {
            k.bindings.push(Binding {
                action: action.into(),
                chords: vec![Chord::parse(chord).expect("valid chord")],
                when: Condition::TrackSelected,
            });
        }
    }
    // Zoom to fit: W (or Z, ⇧W) the song's width, H (or ⇧H) the tracks' height (View menu).
    // A shows or hides automation, P (⌘⌥4, ⇧P) the bottom panel.
    for (action, chords) in [
        ("view.fit_width", &["w", "z", "shift+w"][..]),
        ("view.fit_height", &["h", "shift+h"][..]),
        ("view.toggle_automation", &["a"][..]),
        ("view.toggle_bottom_panel", &["p", "primary+alt+4", "shift+p"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::Always });
    }
    // Tracks: ↑/↓ select the track above or below, U folds the selected group.
    for (action, chords) in [("track.select_prev", "up"), ("track.select_next", "down"), ("track.fold", "u")] {
        let chords = vec![Chord::parse(chords).expect("valid chord")];
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::TrackSelected });
    }
    // With a track header selected (no clip): duplicate it, with or without its clips, or ungroup it.
    for (action, chord) in
        [("track.duplicate", "primary+d"), ("track.duplicate_with_clips", "primary+shift+d"), ("track.ungroup", "primary+shift+g")]
    {
        let chords = vec![Chord::parse(chord).expect("valid chord")];
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::TrackHeaderSelected });
    }
    // A MIDI clip selected on the timeline: transpose its notes, quantize them.
    for (action, chords) in [
        ("clip.transpose_up", &["shift+up"][..]),
        ("clip.transpose_down", &["shift+down"][..]),
        ("clip.octave_up", &["primary+shift+up"][..]),
        ("clip.octave_down", &["primary+shift+down"][..]),
        ("clip.quantize", &["primary+u", "q"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::MidiClipSelected });
    }
    // Tap tempo from the keyboard (the transport bar's TAP).
    k.bindings.push(Binding {
        action: "transport.tap_tempo".into(),
        chords: vec![Chord::parse("shift+t").expect("valid chord")],
        when: Condition::Always,
    });
    // Musical typing: the tooltip reads "K / ⇧K"; the core preset has only K.
    k.bindings.push(Binding {
        action: "view.musical_typing".into(),
        chords: vec![Chord::parse("shift+k").expect("valid chord")],
        when: Condition::Always,
    });
    // Piano roll (↑/↓ transpose, Delete, B/E, the toolbar's R = Reverse
    // and the other chords). While typing is on, its keys are taken before these.
    for (action, chords) in [
        ("midi.delete_notes", &["delete", "backspace"][..]),
        ("midi.transpose_up", &["up", "primary+alt+up"][..]),
        ("midi.transpose_down", &["down", "primary+alt+down"][..]),
        ("midi.octave_up", &["shift+up", "primary+shift+up", "shift+alt+up"][..]),
        ("midi.octave_down", &["shift+down", "primary+shift+down", "shift+alt+down"][..]),
        ("midi.velocity_up", &["primary+up"][..]),
        ("midi.velocity_down", &["primary+down"][..]),
        ("midi.velocity_up_10", &["alt+up"][..]),
        ("midi.velocity_down_10", &["alt+down"][..]),
        ("midi.nudge_left", &["left"][..]),
        ("midi.nudge_right", &["right"][..]),
        ("midi.nudge_bar_left", &["shift+left"][..]),
        ("midi.nudge_bar_right", &["shift+right"][..]),
        ("midi.select_all", &["primary+a"][..]),
        ("midi.reverse", &["r"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::MidiEditorFocused });
    }
    // The Marquee tool's range: Delete, ⌘X, ⌘C and ⌘L act on it (⌘E and ⌘D are in the core preset).
    for (action, chords) in [
        ("range.delete", &["delete", "backspace"][..]),
        ("range.cut", &["primary+x"][..]),
        ("range.copy", &["primary+c"][..]),
        ("range.loop", &["primary+l"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::RangeSelected });
    }
    // Listed with no default key (record one in Settings › Shortcuts).
    for (action, when) in [
        ("tool.select_selector", Condition::Always),
        ("tool.select_marquee", Condition::Always),
        ("tool.select_scissors", Condition::Always),
        ("clip.move_to_track_above", Condition::ClipsSelected),
        ("clip.move_to_track_below", Condition::ClipsSelected),
        ("midi.glue", Condition::MidiEditorFocused),
    ] {
        k.bindings.push(Binding { action: action.into(), chords: Vec::new(), when });
    }
    // The open mixer: ←/↑ and →/↓ select the strip before or after the selected one.
    // ⇧Tab switches the bottom panel between the clip editor and the devices.
    // Interface zoom: ⌘= (⌘+, ⌃=) in, ⌘- (⌃-) out, ⌘0 (⌃0) back to 100 %.
    for (action, chords, when) in [
        ("mixer.select_prev", &["left", "up"][..], Condition::MixerOpen),
        ("mixer.select_next", &["right", "down"][..], Condition::MixerOpen),
        ("view.switch_bottom_tab", &["shift+tab"][..], Condition::ClipOrDevicesFocused),
        ("view.ui_zoom_in", &["primary+=", "primary+plus", "ctrl+="][..], Condition::Always),
        ("view.ui_zoom_out", &["primary+-", "ctrl+-"][..], Condition::Always),
        ("view.ui_zoom_reset", &["primary+0", "ctrl+0"][..], Condition::Always),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when });
    }
    k
}

fn app_text_focused(aw: &slint::Weak<AppWindow>) -> bool {
    aw.upgrade()
        .map(|a| {
            let s = a.global::<Studio>();
            s.get_chat_focused()
                || s.get_rename_open()
                || s.get_search_focused()
                || s.get_picker_focused()
                || s.get_feedback_open()
                || s.get_title_focused()
        })
        .unwrap_or(false)
}

fn pick_import() -> Vec<PathBuf> {
    rfd::FileDialog::new().set_title("Import audio").add_filter("Audio", &crate::files::dialog_exts()).pick_files().unwrap_or_default()
}

/// `projects` is the projects folder (Settings › General), where Save starts.
/// `name` is the project's name (renamed from the title bar before its first save, or "Untitled").
fn pick_project_dir(save: bool, projects: Option<PathBuf>, name: &str) -> Option<PathBuf> {
    if save {
        // A project is a directory; ask for its name and create it.
        // Start in the projects folder the browser's Projects tab lists.
        let dialog = rfd::FileDialog::new().set_title("Save project").set_file_name(format!("{name}.{}", dstudio_core::persist::EXTENSION));
        let dialog = match projects.filter(|d| std::fs::create_dir_all(d).is_ok()) {
            Some(d) => dialog.set_directory(d),
            None => dialog,
        };
        dialog.save_file()
    } else {
        rfd::FileDialog::new().set_title("Open project folder (.dsproj)").pick_folder()
    }
}

type Ctl = Rc<RefCell<Controller>>;

/// Run a keymap action. File dialogs run with the controller NOT borrowed,
/// since the modal loop keeps rendering (and the renderer borrows it).
/// Whether a held key's auto-repeat runs `action` again (all actions except tap tempo, where
/// each repeat would count as a tap).
fn repeats(action: &str) -> bool {
    action != "transport.tap_tempo"
}

fn run_action(ctl: &Ctl, action: &str) -> bool {
    match action {
        "transport.play_pause" => ctl.borrow_mut().play_toggle(),
        "transport.stop_return" => ctl.borrow_mut().stop_return(),
        "transport.loop_toggle" => ctl.borrow_mut().toggle_loop(),
        "edit.undo" => ctl.borrow_mut().undo(),
        "edit.redo" => ctl.borrow_mut().redo(),
        "clip.delete" | "track.delete" => {
            let mut c = ctl.borrow_mut();
            if !c.auto_delete_selected() {
                c.delete_selection();
            }
        }
        "draw_mode.toggle" => ctl.borrow_mut().auto_toggle_draw(),
        "clip.insert_midi" => {
            ctl.borrow_mut().insert_and_open_midi_clip();
        }
        "clip.duplicate" => ctl.borrow_mut().duplicate_clip(),
        "clip.split_at_marker" => ctl.borrow_mut().split_clip(),
        "clip.disable" => ctl.borrow_mut().toggle_clip_disabled(),
        "clip.cut" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target() {
                Some(s) => c.cut_section(s),
                None => c.cut_clip(),
            }
        }
        "clip.consolidate" | "clip.bounce_to_track" => {
            let mut c = ctl.borrow_mut();
            let Some(id) = c.selected_clip else { return true };
            if action == "clip.consolidate" { c.consolidate_clip(id) } else { c.bounce_clip(id) }
        }
        "edit.copy" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target() {
                Some(s) => c.copy_section(s),
                None => {
                    c.copy_clip();
                }
            }
        }
        "tool.scissors" => ctl.borrow_mut().toggle_scissors(),
        "tool.select_selector" => ctl.borrow_mut().set_tool(tools::Tool::Selector),
        "tool.select_marquee" => ctl.borrow_mut().set_tool(tools::Tool::Marquee),
        "tool.select_scissors" => ctl.borrow_mut().set_tool(tools::Tool::Scissors),
        "range.delete" => ctl.borrow_mut().range_delete(),
        "range.cut" => ctl.borrow_mut().range_cut(),
        "range.copy" => {
            ctl.borrow_mut().range_copy();
        }
        "range.duplicate" => ctl.borrow_mut().range_duplicate(),
        "range.loop" => ctl.borrow_mut().range_loop(),
        "clip.split_at_range" => ctl.borrow_mut().range_split(),
        "edit.paste" if ctl.borrow().tools.clipboard.is_some() => {
            ctl.borrow_mut().range_paste();
        }
        "edit.paste" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target().filter(|_| c.section_clipboard.is_some()) {
                Some(s) => c.paste_section(Some(s)),
                None => c.paste_clip(),
            }
        }
        "midi.paint_pen" => ctl.borrow_mut().pr_action("pen"),
        "midi.delete_notes" => {
            let mut c = ctl.borrow_mut();
            if !c.pr_delete_notes() {
                c.delete_selection();
            }
        }
        "midi.transpose_up" => ctl.borrow_mut().pr_transpose(1),
        "midi.transpose_down" => ctl.borrow_mut().pr_transpose(-1),
        "midi.octave_up" => ctl.borrow_mut().pr_transpose(12),
        "midi.octave_down" => ctl.borrow_mut().pr_transpose(-12),
        "midi.velocity_up" => ctl.borrow_mut().pr_velocity_step(1),
        "midi.velocity_down" => ctl.borrow_mut().pr_velocity_step(-1),
        "midi.velocity_up_10" => ctl.borrow_mut().pr_velocity_step(10),
        "midi.velocity_down_10" => ctl.borrow_mut().pr_velocity_step(-10),
        "midi.nudge_left" => ctl.borrow_mut().pr_nudge(-1, false),
        "midi.nudge_right" => ctl.borrow_mut().pr_nudge(1, false),
        "midi.nudge_bar_left" => ctl.borrow_mut().pr_nudge(-1, true),
        "midi.nudge_bar_right" => ctl.borrow_mut().pr_nudge(1, true),
        "clip.transpose_up" => ctl.borrow_mut().transpose_selected_clips(1),
        "clip.transpose_down" => ctl.borrow_mut().transpose_selected_clips(-1),
        "clip.octave_up" => ctl.borrow_mut().transpose_selected_clips(12),
        "clip.octave_down" => ctl.borrow_mut().transpose_selected_clips(-12),
        "clip.quantize" => ctl.borrow_mut().pr_action("quantize"),
        "track.select_prev" => ctl.borrow_mut().select_track_step(-1),
        "track.select_next" => ctl.borrow_mut().select_track_step(1),
        "track.fold" => ctl.borrow_mut().fold_selected_group(),
        "track.ungroup" => ctl.borrow_mut().ungroup_selected(),
        "fx.duplicate" => ctl.borrow_mut().duplicate_selected_effects(),
        "fx.group" => ctl.borrow_mut().group_selected_effects(),
        "fx.unpack" => ctl.borrow_mut().unpack_selected_chain(),
        "track.duplicate" | "track.duplicate_with_clips" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.duplicate_track(t, action == "track.duplicate_with_clips");
            }
        }
        "view.toggle_automation" => ctl.borrow_mut().auto_toggle_shown(),
        "view.toggle_bottom_panel" => ctl.borrow_mut().toggle_bottom_collapse(),
        "midi.select_all" => ctl.borrow_mut().pr_select_all(),
        "midi.reverse" => ctl.borrow_mut().pr_action("reverse"),
        "view.musical_typing" => ctl.borrow_mut().typing_toggle(),
        "transport.tap_tempo" => ctl.borrow_mut().tap_tempo(),
        "view.escape" => {
            let mut c = ctl.borrow_mut();
            if c.devmm_cancel()
                || c.editor_cancel()
                || c.panel_cancel_drag()
                || c.panel_cancel_field()
                || c.panel_cancel_canvas()
                || c.mod_disarm()
                || (c.synth.menu.is_none() && c.synth_cancel())
            {
                return true;
            }
            let popup_open = c.settings.open
                || c.settings.menu.is_some()
                || c.menu.open
                || c.rec.input_menu.is_some()
                || c.routing.menu.is_some()
                || c.synth.menu.is_some()
                || c.devices.menu.is_some()
                || c.auto.picker.is_some()
                || c.rename.is_some()
                || c.rename_section.is_some()
                || c.pr.menu >= 0
                || c.tf.sig_menu
                || c.tf.key_menu;
            if !popup_open && c.cancel_clip_render() {
                return true;
            }
            if c.settings.menu.is_some() {
                c.settings_menu_dismiss();
            } else if c.settings.open && c.settings_search_clear() {
                // Escape with text in Search settings clears it and keeps Settings open.
            } else if c.settings.open {
                c.close_settings();
            }
            c.input_menu_close();
            c.route_menu_close();
            c.menu_close();
            c.synth_menu_dismiss();
            c.devmenu_dismiss();
            c.auto_picker_close();
            c.transport_menus_dismiss();
            c.tool_menu_dismiss();
            if c.smart_close() {
                return true;
            }
            c.range_clear();
            c.effect_select_clear();
            c.rename = None;
            c.rename_section = None;
            c.pr.menu = -1;
            c.ui_dirty = true;
        }
        "clip.reverse" => ctl.borrow_mut().reverse_clip(),
        "clip.move_to_track_above" => ctl.borrow_mut().move_clips_to_next_track(-1),
        "clip.move_to_track_below" => ctl.borrow_mut().move_clips_to_next_track(1),
        "transport.loop_selection" => ctl.borrow_mut().loop_selection(),
        "track.add_instrument" => {
            ctl.borrow_mut().add_instrument_track();
        }
        "section.duplicate" => {
            let mut c = ctl.borrow_mut();
            if let Some(s) = c.selected_section {
                c.duplicate_section(s);
            }
        }
        "assistant.ask" => {
            let mut c = ctl.borrow_mut();
            if let Some(id) = c.selected_clip {
                c.ask_about_clip(id);
            }
        }
        a if a.starts_with("clip.") => ctl.borrow_mut().set_status(format!("{a}: not implemented yet"), 3),
        "track.add_audio" => {
            ctl.borrow_mut().add_audio_track();
        }
        "track.rename" => ctl.borrow_mut().open_rename_field(),
        "track.group" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.group_tracks(&[t]);
            }
        }
        // 0 or M: mute the selected clips, else the selected track.
        "track.mute" => {
            let mut c = ctl.borrow_mut();
            if !c.selected_clips().is_empty() {
                c.toggle_clip_disabled();
            } else if let Some(t) = c.selected_track {
                c.toggle_mute(t)
            }
        }
        "midi.glue" => ctl.borrow_mut().pr_glue(),
        "mixer.select_prev" => ctl.borrow_mut().select_strip_step(-1),
        "mixer.select_next" => ctl.borrow_mut().select_strip_step(1),
        "view.switch_bottom_tab" => ctl.borrow_mut().switch_bottom_tab(),
        "transport.record" => ctl.borrow_mut().record_toggle(),
        "app.settings" => ctl.borrow_mut().toggle_settings(),
        "track.arm" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.toggle_arm(t)
            }
        }
        "track.monitor" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.toggle_monitor(t)
            }
        }
        "track.solo" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.toggle_solo(t)
            }
        }
        "view.zoom_in" => ctl.borrow_mut().view.zoom_at(1.25, 0.0),
        "view.fit_width" => ctl.borrow_mut().zoom_to_fit_width(),
        "view.fit_height" => ctl.borrow_mut().zoom_to_fit_height(),
        "view.toggle_mixer" => ctl.borrow_mut().toggle_mixer(),
        "view.toggle_assistant" => ctl.borrow_mut().toggle_assistant(),
        "file.import_audio" => {
            let files = pick_import();
            if !files.is_empty() {
                ctl.borrow_mut().import_files(files, ImportTarget::Selected, None);
            }
        }
        "file.save" | "file.save_as" => {
            let existing = ctl.borrow().project_dir.clone().filter(|_| action == "file.save");
            let projects = ctl.borrow().files.projects_dir.clone();
            let name = ctl.borrow().project().name.clone();
            if let Some(dir) = existing.or_else(|| pick_project_dir(true, projects, &name)) {
                ctl.borrow_mut().save_to(&dir);
            }
        }
        "file.open" => {
            if let Some(dir) = pick_project_dir(false, None, "") {
                ctl.borrow_mut().open_request(dir);
            }
        }
        "file.new" => ctl.borrow_mut().new_project_request(),
        "file.export_audio" => ctl.borrow_mut().export_open(),
        _ => return false,
    }
    true
}

/// Synth test state (osc 2 FM, LFO 1 slow, 2 routes, one macro
/// mapping, Tape off / Chorus / Delay / Reverb); not a factory sound.
/// review-window-<id>'s test signal: a harmonic chord on 110 Hz over low-passed noise.
#[derive(Default)]
struct WindowSignal {
    n: u64,
    seed: u32,
    lp: f64,
}

impl WindowSignal {
    const STEP: usize = 1440;

    /// Renders the next 30 ms offline with the signal as the injected input, then polls the
    /// windows at `at`.
    fn step(&mut self, c: &mut controller::Controller, at: Instant) {
        let rate = 48_000.0f64;
        let input: Vec<f32> = (0..Self::STEP)
            .map(|_| {
                let t = self.n as f64 / rate;
                self.n += 1;
                self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (self.seed >> 8) as f64 / 8_388_608.0 - 1.0;
                self.lp += 0.08 * (noise - self.lp);
                let tones: f64 = [110.0, 220.0, 330.0, 440.0, 660.0, 1320.0]
                    .iter()
                    .enumerate()
                    .map(|(h, f)| (std::f64::consts::TAU * f * t).sin() / (h + 1) as f64)
                    .sum();
                (0.18 * tones + 0.25 * self.lp + 0.02 * noise) as f32
            })
            .collect();
        let mut out = vec![0f32; 2 * Self::STEP];
        if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
            c.set_status(format!("review-window: {e}"), 10);
            return;
        }
        c.panel_poll_views_at(at);
        c.poll_window_meters_at(at);
    }
}

fn synth_test_state(device: dstudio_core::DeviceId) -> dstudio_core::Command {
    let params = [
        ("osc1_wave", 1.0),
        ("osc1_shape", 0.1),
        ("osc1_level", 0.8),
        ("osc2_wave", 5.0),
        ("osc2_shape", 0.25),
        ("osc2_octave", 3.0),
        ("osc2_fine", 7.0),
        ("osc2_level", 0.3),
        ("sub_level", 0.0),
        ("cutoff", 2400.0),
        ("resonance", 0.1),
        ("filter_drive", 0.2),
        ("filter_env", 0.25),
        ("filter_velocity", 0.35),
        ("env2_attack", 0.002),
        ("amp_attack", 0.004),
        ("amp_decay", 0.9 * 1.0),
        ("amp_sustain", 0.35),
        ("amp_release", 1.1),
        ("volume", -0.74),
        ("env2_decay", 0.9),
        ("env2_sustain", 0.1),
        ("lfo1_rate", 0.18),
        ("lfo2_rate", 5.0),
        ("unison_voices", 2.0),
        ("unison_detune", 0.18),
        ("unison_spread", 0.8),
        ("mod1_source", 3.0),
        ("mod1_target", 5.0),
        ("mod1_amount", 0.2),
        ("mod2_source", 7.0),
        ("mod2_target", 11.0),
        ("mod2_amount", 0.35),
        ("mod3_source", 0.0),
        ("mod3_target", 0.0),
        ("mod3_amount", 0.0),
        ("macro1_name", 12.0),
        ("macro2_name", 18.0),
        ("macro3_name", 7.0),
        ("macro4_name", 6.0),
        ("map1_macro", 1.0),
        ("map1_param", 22.0),
        ("map1_from", 0.693),
        ("map1_to", 0.943),
        ("fx1_on", 0.0),
        ("fx3_type", 7.0),
        ("fx3_on", 1.0),
        ("fx4_type", 8.0),
        ("fx4_on", 1.0),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    dstudio_core::Command::SetDeviceParams { device, params, preset: Some("Test: reference-synth".into()) }
}

fn main() {
    let code = match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("wav0-studio: {e}");
            1
        }
    };
    exit_now(code);
}

/// End the process with `code` once `run` has returned and everything it owns is dropped.
///
/// On Windows a normal exit (returning from `main`, or `std::process::exit`) reported
/// 0x87A instead of our code after any run that had opened the window: something in the
/// graphics stack ends the process with its own code while its DLLs unload, with the wgpu
/// device still alive in Slint's thread-local backend. Nothing of ours is left to run at
/// that point (the project, settings and engine are closed inside `run`), so the process
/// is ended directly, which skips DLL unloading and gives the caller the real result.
#[cfg(windows)]
fn exit_now(code: i32) -> ! {
    use std::io::Write;
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn TerminateProcess(process: *mut std::ffi::c_void, exit_code: u32) -> i32;
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: both calls take no pointers from us; the pseudo-handle is always valid.
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}

#[cfg(not(windows))]
fn exit_now(code: i32) -> ! {
    std::process::exit(code)
}

/// AppKit adds Start Dictation, Emoji & Symbols and Enter Full Screen to any Edit and View
/// menus; these menus have none of them. Registered (not saved) defaults.
#[cfg(target_os = "macos")]
fn suppress_appkit_menu_items() {
    use objc2_foundation::{NSDictionary, NSNumber, NSUserDefaults, ns_string};
    let yes = NSNumber::new_bool(true);
    let no = NSNumber::new_bool(false);
    let keys = [
        ns_string!("NSDisabledDictationMenuItem"),
        ns_string!("NSDisabledCharacterPaletteMenuItem"),
        ns_string!("NSFullScreenMenuItemEverywhere"),
    ];
    let values: [&objc2::runtime::AnyObject; 3] = [yes.as_ref(), yes.as_ref(), no.as_ref()];
    let defaults = NSDictionary::from_slices(&keys, &values);
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // `wav0-studio mcp`: the relay an AI app starts (src/mcp.rs). No window, no audio.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        exit_now(mcp::run_relay(&rest));
    }
    let args = parse_args()?;
    #[cfg(target_os = "macos")]
    suppress_appkit_menu_items();

    // App preferences (Settings › Audio): never read or written by self-tests and
    // `--state` / screenshot runs, so those can never open a real input device.
    let use_prefs = !args.self_test && !args.reference_default && args.screenshot.is_none() && args.exit_after_frames.is_none();
    let prefs_path = if use_prefs { prefs::default_path() } else { None };
    // Crash reports (spec 018): recorded next to the preferences, so never in those runs either.
    let crash_dir = prefs_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
    if let Some(dir) = &crash_dir {
        crash::install(dir);
        crash::crash_test_from_env();
    }

    // ---- engine (48 kHz) ----
    let engine = Arc::new(Engine::new(Config { sample_rate: 48_000.0, ..Config::default() })?);
    let mut device_error = None;
    let mut saved_prefs = prefs::Preferences::default();
    let mut prefs_error = None;
    if let Some(path) = &prefs_path {
        match prefs::load(path) {
            Ok(Some(p)) => saved_prefs = p,
            Ok(None) => {}
            Err(e) => prefs_error = Some(format!("Preferences ignored: {e}")),
        }
    }
    if args.audio {
        if let Err(e) = settings::apply_startup_prefs(&engine, &saved_prefs) {
            prefs_error = Some(e);
        }
        if !engine.device_running()
            && let Err(e) = engine.start_device()
        {
            device_error = Some(e.to_string());
        }
    }
    let device_ok = engine.device_running();
    eprintln!(
        "engine: abi {} @ {} Hz, device {}",
        Engine::abi_version(),
        engine.sample_rate(),
        if device_ok { "running" } else { "offline" }
    );

    // ---- Slint backend: our wgpu device + transparent macOS titlebar ----
    let (cfg, adapter) = gpu::make_wgpu_config()?;
    eprintln!("gpu: {adapter}");
    let selector = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg-wgpu".into()).require_wgpu_30(cfg);
    let offscreen = args.offscreen;
    #[cfg(target_os = "macos")]
    let selector = selector.with_winit_window_attributes_hook(move |attrs| {
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
        let attrs = attrs.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true);
        if offscreen { attrs.with_visible(false).with_active(false) } else { attrs }
    });
    #[cfg(not(target_os = "macos"))]
    let selector = selector
        .with_winit_window_attributes_hook(move |attrs| if offscreen { attrs.with_visible(false).with_active(false) } else { attrs });
    selector.select()?;
    // Linux: the window's Wayland app_id and X11 WM_CLASS, the name of the desktop entry
    // (wav0-studio.desktop, StartupWMClass), so launchers group the window with it.
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = slint::set_xdg_app_id("wav0-studio");

    let app = AppWindow::new()?;
    let studio = app.global::<Studio>();

    let ctl: Ctl = Rc::new(RefCell::new(Controller::new(engine.clone(), Project::default())));
    // Interface zoom: --zoom, else the saved level, else 100 %. Self-tests keep the
    // design units (85 %) so their scripted geometry is unchanged.
    let zoom_percent = args.zoom.unwrap_or(if args.self_test {
        85
    } else if saved_prefs.interface_zoom > 0 {
        saved_prefs.interface_zoom
    } else {
        zoom::DEFAULT_PERCENT
    });
    let zoom = Rc::new(RefCell::new(zoom::Zoom::new(zoom_percent)));
    ctl.borrow().bind_models(&app);
    {
        // Provider: TEST fixture (flag, or the built-in one for --self-test), else the API key env var,
        // else the key saved in the keychain.
        let mut from_keychain = false;
        let provider = match (&args.assistant_fixture, args.self_test) {
            (Some(path), _) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("--assistant-fixture {}: {e}", path.display()))?;
                assistant_provider::Provider::fixture_from_json(&text, &path.display().to_string())?
            }
            (None, true) => assistant_provider::Provider::fixture_from_json(
                include_str!("../fixtures/assistant-selftest.json"),
                "built-in self-test fixture",
            )?,
            // review-assistant-key: no key yet (the panel asks for one).
            (None, false) if args.assistant_demo.as_deref() == Some("key") => assistant_provider::Provider::Unavailable,
            // Review renders: a stand-in provider so the composer shows its enabled state (never sends).
            (None, false) if args.assistant_demo.is_some() => {
                assistant_provider::Provider::fixture_from_json("{\"actions\": []}", "assistant demo")?
            }
            (None, false) => match assistant_provider::Provider::from_env() {
                p if p.available() => p,
                // A Finder-launched app has no environment: the key saved in the keychain.
                _ => match api_key::KeyStore::System.load() {
                    Some(k) => {
                        from_keychain = true;
                        assistant_provider::Provider::from_key(&k)
                    }
                    None => assistant_provider::Provider::Unavailable,
                },
            },
        };
        // The self-test never reads or writes the user's keychain.
        if args.self_test {
            ctl.borrow_mut().key_store = api_key::KeyStore::Memory(Default::default());
        }
        eprintln!("assistant: provider {provider:?}{}", if provider.is_fixture() { " (TEST provider, no network)" } else { "" });
        let mut c = ctl.borrow_mut();
        c.provider = Arc::new(provider);
        c.assistant.key_saved = from_keychain;
        c.settings.prefs = saved_prefs;
        if let Some(dir) = prefs_path.as_ref().and_then(|p| p.parent()) {
            c.devices.chains.open(dir.join("Chains"));
        }
        c.settings.prefs_path = prefs_path;
        if let Some(dir) = &crash_dir {
            c.send_crash_report(dir);
        }
        if std::env::var_os("DSTUDIO_PROJECTS_DIR").is_none()
            && let Some(dir) = c.settings.prefs.general.projects_folder.clone()
        {
            c.files.projects_dir = Some(dir);
        }
        c.shortcuts_load();
        c.settings.headless = !use_prefs;
        if use_prefs {
            c.mcp_sync(); // Settings › General › Let AI apps control wav0 Studio
        }
        if args.self_test {
            // Recording in the self-test uses injected input only (render_offline_with_input)
            // into a scratch directory; it never opens or requires a real input device.
            c.rec.policy = recording::InputPolicy::InjectedOnly;
            c.rec.dir_override = Some(selftest::run_dir().join("rec"));
            c.clip_render.dir_override = Some(selftest::run_dir().join("renders"));
            pointer::simulate(true);
        }
        c.mixer_open = args.open_mixer;
        if args.master_muted {
            c.toggle_master_mute();
        }
        if args.panel_collapsed {
            c.toggle_bottom_collapse();
        }
        c.assistant_open = args.open_assistant;
        if let Some(kind) = args.feedback_demo {
            c.feedback_open(kind);
            let draft = match kind {
                feedback::Kind::Bug => {
                    "The playhead jumps back to bar 1 when I loop a section and press Stop.\n\n1. Set a loop over bars 5-9\n2. Play, then Stop"
                }
                feedback::Kind::Feedback => "Love how fast the arrangement view feels. Would be great to colour a whole group at once.",
            };
            c.feedback.set_fields.set(Some((draft.into(), String::new())));
        }
        if let Some(px) = args.assistant_width {
            c.settings.prefs.assistant_width = px * zoom::DESIGN_LEVEL;
        }
        if args.assistant_full {
            c.settings.prefs.assistant_full = true;
        }
        if let Some(d) = &args.assistant_demo {
            c.assistant_demo(d)?;
            if d == "draft" {
                app.global::<Studio>().set_chat_draft("Make the lead brighter".into());
            }
        }
        // Plugin catalogue: the scan cache in the app support directory (startup reads the cache;
        // Settings › Plugins can force a rescan). The self-test uses its own cache file and never
        // touches the user's. --plugin-fixture (TEST seam) replaces the scan entirely.
        c.devices.catalog.cache_path = if args.self_test { Some(selftest::run_plugin_cache()) } else { prefs::plugin_cache_path() };
        if let Some(path) = &args.plugin_fixture {
            c.devices.catalog.fixture = Some(devices::load_fixture(path)?);
            eprintln!("plugins: catalogue from {} (TEST fixture, no scan)", path.display());
        }
        c.devices.catalog.screenshot_apple_only = args.reference_default;
        c.start_plugin_scan(false);
        c.ui_dirty = true;
    }
    if args.midi_state > 0 {
        // reference-midi-clip / reference-pianoroll: default project, Instrument track selected, 1-bar MIDI clip at bar 6.
        let mut c = ctl.borrow_mut();
        let inst = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let Some(t) = inst {
            c.select_track(t);
        }
        c.seek_beats(20.0);
        let clip = c.insert_midi_clip();
        if args.midi_state == 2 {
            c.select_clip(clip);
            c.seek_beats(22.0); // 00:11.000
        }
        if let (5..=7 | 10..=14, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: an E minor line with one out-of-scale note (F4), the clip's scale set
            // to E Minor with the footer Scale on; 6 adds scale rows, 7 opens the Scale type menu.
            let line = [(64u8, 0i64), (67, 1), (71, 2), (69, 3), (67, 4), (65, 5), (66, 6), (64, 7), (59, 8), (62, 10), (64, 12), (71, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note { id: i as u32 + 1, pitch, start: s * 240, length: 220, velocity: 96 })
                .collect();
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetClipScale {
                clip: id,
                scale: Some(dstudio_core::scale::ClipScale {
                    key: Some(dstudio_core::scale::ScaleKey { root: 6, kind: 1 }),
                    highlight: true,
                    fold: false,
                }),
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
            if args.midi_state == 6 {
                c.pr_action("scale_fold");
            }
            if args.midi_state == 7 {
                c.clip_menu_open(9);
            }
            if args.midi_state == 11 {
                // REVIEW STATE: zoomed in with both toolbar sliders, panned a beat in, snap 1/8.
                c.snap_menu_pick(5);
                c.pr_zoom(1, 0.45);
                c.pr_zoom(0, 0.8);
                c.pr.hstart += 1.0;
            }
            if args.midi_state == 12 {
                // REVIEW STATE: musical typing on, C4, E4, G4 and C#4 held (octave up first).
                c.pr.focused = true;
                c.typing_toggle();
                for k in ["x", "a", "d", "g", "w"] {
                    c.typing_key(k, true, false, false);
                }
            }
            if args.midi_state == 13 {
                // REVIEW STATE: the line mirrored by Reverse (nothing selected, so every note).
                c.pr_action("reverse");
            }
            if args.midi_state == 14 {
                // REVIEW STATE: the velocity lane open under the line, accents on the beats,
                // two notes selected.
                let vels = [118u8, 64, 88, 52, 110, 60, 84, 46, 122, 72, 100, 90];
                let notes = c
                    .pr_clip()
                    .map(|m| m.notes.iter().zip(vels).map(|(n, v)| dstudio_core::midi::Note { velocity: v, ..*n }).collect())
                    .unwrap_or_default();
                c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
                c.pr.selected = [5, 6].into();
                c.pr_action("velocity_lane");
            }
        }
        if let (8..=9, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: a one-bar line in a four-bar clip that loops beats 2 to 4 of the
            // bar (the first pass plays the whole bar, then the loop repeats); 9 turns Loop off.
            let line = [(60u8, 0i64), (64, 2), (67, 4), (72, 6), (71, 8), (67, 10), (64, 12), (62, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note { id: i as u32 + 1, pitch, start: s * 240, length: 220, velocity: 96 })
                .collect();
            let bar = 4 * dstudio_core::PPQ;
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetMidiLoop {
                clip: id,
                clip_loop: Some(dstudio_core::midi::ClipLoop { on: true, start: bar / 4, end: bar, span: 0 }),
                length: 4 * bar,
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
            if args.midi_state == 9 {
                c.pr_action("loop");
            }
        }
        if let (15..=16, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: a one-bar line with looping off (15), then as the clip's top-right
            // corner drag leaves it (16): looping on, repeated over a second bar.
            let line = [(60u8, 0i64), (64, 2), (67, 4), (72, 6), (71, 8), (67, 10), (64, 12), (62, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note { id: i as u32 + 1, pitch, start: s * 240, length: 220, velocity: 96 })
                .collect();
            let bar = 4 * dstudio_core::PPQ;
            let on = args.midi_state == 16;
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetMidiLoop {
                clip: id,
                clip_loop: Some(dstudio_core::midi::ClipLoop { on, ..dstudio_core::midi::ClipLoop::whole(bar) }),
                length: if on { 2 * bar } else { bar },
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
        }
        if (3..=4).contains(&args.midi_state) {
            // REVIEW STATE: a loosely played line (16ths, up to 40 ticks off), a ghost octave
            // and a blip, then (state 4) the toolbar's Smart Quantize on it.
            let jitter: [(u8, i64); 16] = [
                (60, 0),
                (63, 31),
                (67, -22),
                (70, 38),
                (72, -12),
                (70, 27),
                (67, -35),
                (63, 18),
                (60, 9),
                (63, -28),
                (67, 36),
                (70, -15),
                (72, 24),
                (75, -38),
                (72, 11),
                (67, -20),
            ];
            let mut notes: Vec<dstudio_core::midi::Note> = jitter
                .iter()
                .enumerate()
                .map(|(i, &(pitch, j))| dstudio_core::midi::Note {
                    id: i as u32 + 1,
                    pitch,
                    start: (i as i64 * 240 + j).max(0),
                    length: 200 + (i as i64 % 3) * 25,
                    velocity: 96,
                })
                .collect();
            notes.push(dstudio_core::midi::Note { id: 17, pitch: 84, start: 4 * 240 + 15, length: 180, velocity: 30 });
            notes.push(dstudio_core::midi::Note { id: 18, pitch: 55, start: 2210, length: 30, velocity: 8 });
            if let Some(clip) = clip {
                c.execute(dstudio_core::Command::SetMidiNotes { clip, notes });
            }
            c.select_clip(clip);
            c.seek_beats(22.0);
            if args.midi_state == 4 {
                c.pr_action("smart_quantize");
            }
        }
    }
    if args.midi_state == 10 {
        // REVIEW STATE: the scale state with the keyboard focus on the footer's Root note (Tab,
        // once the window is up and its shortcuts have taken the focus).
        let aw = app.as_weak();
        slint::Timer::single_shot(Duration::from_millis(400), move || {
            let Some(app) = aw.upgrade() else { return };
            for _ in 0..60 {
                if app.global::<Studio>().get_footer_focus() == 2 {
                    break;
                }
                app.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: slint::platform::Key::Tab.into() });
                app.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: slint::platform::Key::Tab.into() });
            }
        });
    }
    if args.synth_state {
        // reference-synth: default project, Instrument track selected (playhead at bar 6), Devices tab,
        // Oscillators page. The oscillator values come from a TEST-STATE preset built here (not a
        // factory preset) so the displays show a fixed, known state.
        let mut c = ctl.borrow_mut();
        let inst = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let Some(t) = inst {
            c.select_track(t);
            let device = c.project().track(t).and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.id);
            if let Some(device) = device {
                c.execute(synth_test_state(device));
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.synth_page(args.synth_page.unwrap_or(0));
        c.seek_beats(20.0);
        if args.synth_presets_review {
            c.synth_pill(synth::act::PRESETS, 0, 1020.0, 520.0, 160.0);
        }
        if args.instrument_sounds_review {
            c.browser_tab(0);
            for k in ["i/builtin", "i/b/synth", "i/b/synth/Bass"] {
                c.devices.expanded.insert(k.into());
            }
            c.devices.selected = Some("i/b/synth/Bass/Rubber Acid".into());
            if args.sound_preview_review {
                c.devices.expanded.remove("i/b/synth/Bass");
                c.devices.expanded.insert("i/b/synth/Drums".into());
                c.devices.selected = Some("i/b/synth/Drums/Analog Kick".into());
                // Drums is the tenth category: scroll it to the top of the tree.
                c.devices.tree_scroll = 11.0 * devices::TREE_ROW;
                let factory = &dstudio_core::builtin::synth_v2::SYNTH_V2.factory;
                if let Some(i) = factory.iter().position(|f| f.name == "Analog Kick") {
                    c.preview_sound(i);
                }
            }
        }
    }
    if args.input_menu_state || (args.settings_state && !args.settings_devices_review) {
        // SCREENSHOT-ONLY fake device listing (recording::screenshot_fake_devices), never
        // configured on the engine: "Built-in Speakers" / "Built-in Microphone", 48 kHz, 1024.
        let mut c = ctl.borrow_mut();
        c.settings.fake_devices = true;
        let a = &mut c.settings.prefs.audio;
        (a.output, a.output_name) = (Some("fake:speakers".into()), Some("Built-in Speakers".into()));
        (a.input, a.input_name) = (Some("fake:microphone".into()), Some("Built-in Microphone".into()));
        (a.sample_rate, a.buffer_size) = (48_000.0, 1024);
    }
    if args.input_menu_state {
        // reference-input-menu: Instrument track 1 (1-bar MIDI clip at bar 6), Audio track 2 selected,
        // playhead 00:11.000, Devices tab, "In" popup open ("None ✓", "Input 1 (Mono)").
        let mut p = Project::default();
        p.tracks.swap(0, 1);
        let mut c = ctl.borrow_mut();
        c.replace_project(p);
        let inst = c.project().tracks[0].id;
        let audio = c.project().tracks[1].id;
        c.select_track(inst);
        c.seek_beats(20.0);
        c.insert_midi_clip();
        c.select_track(audio);
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(22.0);
        c.open_input_menu();
    }
    CLIP_MENU_AUDIO.store(args.clip_menu_audio, std::sync::atomic::Ordering::Relaxed);
    if CLIP_FADES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) || args.clip_menu_audio {
        // A 4 s pad (three detuned sines) on the Audio track at bar 2 (review-clip-menu opens its menu).
        let dir = std::env::temp_dir().join("wav0-studio-review");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Pad.wav");
        let pad: Vec<f32> = (0..192_000)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                [220.0f32, 277.2, 329.6].iter().map(|f| 0.18 * (std::f32::consts::TAU * f * t).sin()).sum::<f32>()
                    * (1.0 + 0.3 * (std::f32::consts::TAU * 0.75 * t).sin())
            })
            .collect();
        if wavgen::write_wav_pcm(&path, 48_000, 1, 24, &pad).is_ok() {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
                c.import_files(vec![path], controller::ImportTarget::Track(t), Some(4 * dstudio_core::PPQ));
            }
        }
    }
    if CLIP_TAKES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
        // Three 2 s passes of a plucked phrase, each louder than the last, as one file.
        let dir = std::env::temp_dir().join("wav0-studio-review");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Loop take.wav");
        let take: Vec<f32> = (0..288_000)
            .map(|i| {
                let (pass, j) = (i / 96_000, i % 96_000);
                let (note, k) = (j / 12_000, (j % 12_000) as f32 / 48_000.0);
                let f = [220.0f32, 261.6, 329.6, 392.0][(note + pass) % 4];
                [0.25f32, 0.5, 0.8][pass] * (-k * 9.0).exp() * (std::f32::consts::TAU * f * k).sin()
            })
            .collect();
        if wavgen::write_wav_pcm(&path, 48_000, 1, 24, &take).is_ok() {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
                c.import_files(vec![path], controller::ImportTarget::Track(t), Some(4 * dstudio_core::PPQ));
            }
        }
    }
    if args.clip_menu_state {
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            c.seek_beats(20.0);
            if let Some(id) = c.insert_midi_clip() {
                c.open_clip_menu(id, 700.0, 215.0, (10_000.0, 10_000.0));
            }
        }
    }
    if let Some(state) = args.patterns_state {
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            if state == 2 {
                c.execute(dstudio_core::Command::SetInstrumentPlugin {
                    track: inst,
                    device: Some(dstudio_core::builtin::drum_rack::DRUM_RACK.instantiate()),
                });
            }
            c.seek_beats(20.0);
            if let Some(id) = c.insert_midi_clip() {
                c.select_clip(Some(id));
                if state >= 1 {
                    c.composer_create();
                }
                if state == 3 {
                    // Shape tab on a lead: two voices, shorter notes, a little late, eighth repeats.
                    c.composer_type(2);
                    c.composer_tab(true);
                    c.composer_shape(1, 4, 1.0);
                    c.composer_shape(3, 0, 0.3);
                    c.composer_shape(3, 2, 0.0);
                    c.composer_shape(6, 0, 0.6);
                    c.composer_shape(6, 2, 0.0);
                    c.composer_shape(7, 3, 1.0);
                    c.composer_shape(7, 3, 1.0);
                }
                if state == 4 {
                    c.clip_menu_open(5);
                }
                if state == 5 {
                    // Shape curves on chords: Velocity ramps up (edited), Density drawn beat by beat.
                    use dstudio_core::shape::ShapeKey;
                    c.composer_tab(true);
                    c.shape_draw_toggle();
                    c.shape_stroke(ShapeKey::Density, 1, &[(0.0, 1.0), (1.0, 0.55), (2.0, 0.9), (3.0, 0.4), (3.9, 0.4)]);
                    c.shape_stroke(ShapeKey::Velocity, 2, &[(0.0, 0.3), (2.0, 0.6), (4.0, 1.0)]);
                }
                if state == 6 {
                    // Chord controls and the arp: Air, Tension drawn per beat, a sixteenth arp.
                    use dstudio_core::shape::ShapeKey;
                    c.composer_tab(true);
                    c.composer_shape(8, 0, 0.67);
                    c.composer_shape(8, 2, 0.0);
                    for _ in 0..3 {
                        c.composer_shape(13, 3, 1.0);
                    }
                    c.shape_draw_toggle();
                    c.shape_stroke(ShapeKey::Tension, 1, &[(0.0, 0.0), (1.0, 0.0), (2.0, 0.5), (3.0, 0.9), (3.9, 0.9)]);
                    if let Some(mid) = c
                        .pr_clip()
                        .filter(|m| !m.notes.is_empty())
                        .map(|m| m.notes.iter().map(|n| n.pitch as f32).sum::<f32>() / m.notes.len() as f32)
                    {
                        use crate::pianoroll::{GRID_Y, ROW_H};
                        c.pr.scroll = (127.0 - mid) * ROW_H + ROW_H / 2.0 - (c.pr.size.1 - GRID_Y) / 2.0;
                    }
                }
            }
        }
    }
    if let Some(lane) = args.seq_state {
        // Drum Rack track with a one-bar drum pattern (Pad 1 on steps 1, 5, 9, 13, Pad 2 on 5, Pad 3 on 9), plus lane values to show.
        use dstudio_core::steps::StepLane;
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            c.execute(dstudio_core::Command::SetInstrumentPlugin {
                track: inst,
                device: Some(dstudio_core::builtin::drum_rack::DRUM_RACK.instantiate()),
            });
            c.seek_beats(16.0);
            if let Some(id) = c.insert_midi_clip() {
                let mut p = c.project().midi_clip(id).and_then(|m| m.pattern.clone()).unwrap_or_default();
                for (key, step) in [(36, 0), (36, 4), (36, 8), (36, 12), (37, 4), (38, 8)] {
                    p = p.toggled(key, step);
                }
                if lane == 5 {
                    // An 80-step pattern (a 20-beat clip converted past the 64-step Length choices),
                    // playing on step 69: Follow playhead shows page 3 with the ring on step 69.
                    let mut long = dstudio_core::steps::StepPattern { steps: 80, ..p.clone() };
                    for bar in 1..5 {
                        for c in &p.cells {
                            long = long.toggled(c.key, c.step + bar * 16);
                        }
                    }
                    p = long.toggled(42, 68).toggled(42, 70);
                    if let Some(m) = c.project().midi_clip(id).cloned() {
                        c.execute(dstudio_core::Command::ResizeMidiClip { clip: id, start: m.start, length: p.length() });
                    }
                }
                if (1..5).contains(&lane) || lane == 6 {
                    p = p.toggled(42, 2).toggled(42, 6).toggled(42, 10).toggled(42, 14).with_row_flag(39, false);
                    p = p.with_lane(42, 2, StepLane::Velocity, 60).with_lane(42, 10, StepLane::Velocity, 30);
                    p = p.with_lane(42, 6, StepLane::Offset, 25).with_lane(42, 14, StepLane::Offset, -20);
                    p = p.with_lane(37, 4, StepLane::Repeat, 3).with_lane(38, 8, StepLane::Tie, 2);
                }
                c.execute(dstudio_core::Command::SetStepPattern { clip: id, pattern: Some(p) });
                c.select_clip(Some(id));
                c.seq_lane(match lane {
                    5 => 0,
                    6 => 1,
                    l => l,
                });
                if lane == 5 {
                    c.seek_beats(16.0 + 17.0);
                    let _ = c.engine.play();
                }
                if lane == 6 {
                    // The Velocity tab's tooltip, as after a second of hover.
                    let s = app.global::<Studio>();
                    s.set_seq_tip(StepLane::Velocity.spec().tip.into());
                    s.set_seq_tip_ax(208.0 - 13.35);
                    s.set_seq_tip_ay(24.0);
                    s.set_seq_tip_on(true);
                }
            }
        }
    }
    if args.automation_state {
        // reference-automation: same project layout as reference-input-menu (Instrument 1 with a MIDI clip at bar 6, Audio 2
        // selected, playhead 00:11.000, Devices tab) with the automation lanes shown.
        let mut p = Project::default();
        p.tracks.swap(0, 1);
        let mut c = ctl.borrow_mut();
        c.replace_project(p);
        let inst = c.project().tracks[0].id;
        let audio = c.project().tracks[1].id;
        c.select_track(inst);
        c.seek_beats(20.0);
        c.insert_midi_clip();
        c.select_track(audio);
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(22.0);
        c.auto_toggle_shown();
    }
    if args.live_state {
        let mut c = ctl.borrow_mut();
        let first = c.project().tracks[0].id;
        c.select_track(first);
        c.auto_toggle_shown();
    }
    if args.splitters_review == 1 {
        let mut c = ctl.borrow_mut();
        let ids: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
        for (track, height) in ids.into_iter().zip([0.25, 0.5, 2.0]) {
            let _ = c.doc.set_track_height(track, height);
        }
    }
    if args.sections_review > 0 {
        let mut c = ctl.borrow_mut();
        for _ in 0..args.sections_review.min(2) {
            c.insert_section(None);
        }
        if args.sections_review == 3 {
            // The first marker's menu with Color › open (window size of the review screenshots).
            if let Some(id) = c.project().sections.first().map(|s| s.id) {
                use controller::MenuAction::*;
                let items = [Cut, Copy, Paste, Duplicate, SectionRename, SectionColor, SectionInsert, SectionDelete, SectionClear];
                c.open_menu(items.iter().map(|&a| (a, a != Paste)).collect(), 560.0, 200.0, (1440.0, 820.0));
                c.menu.section = Some(id);
                c.menu.sub_for = Some(SectionColor);
                c.menu.sub_open = true;
            }
        }
        c.ui_dirty = true;
    }
    if args.splitters_review == 2 {
        ctl.borrow_mut().doc.set_bottom_panel_height("devices", Some(0.0));
    }
    if args.files_review > 0 {
        // Generated media and projects in a temporary folder, never the user's own files.
        let root = std::env::temp_dir().join(format!("dstudio-review-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let projects = root.join("Projects");
        let _ = std::fs::create_dir_all(&projects);
        let audio = root.join("audio");
        let _ = std::fs::create_dir_all(&audio);
        let rate = 48_000;
        let steady: Vec<f32> = (0..rate * 2).map(|i| 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / rate as f32).sin()).collect();
        let _ = wavgen::write_wav(&audio.join("sine-a220-steady.wav"), rate as u32, 1, &steady);
        let _ = wavgen::write_wav(&audio.join("sine-a440-pulsed.wav"), rate as u32, 1, &wavgen::sine_bursts(rate as u32));
        let mut c = ctl.borrow_mut();
        c.files.projects_dir = Some(projects.clone());
        if args.files_review == 3 {
            let mut p = c.project().clone();
            p.assets.push(dstudio_core::Asset {
                id: dstudio_core::AssetId(p.next_id),
                relative_path: None,
                absolute_path: audio.join("sine-a220-steady.wav").to_string_lossy().into_owned(),
                sample_rate: rate as f64,
                channels: 1,
                frames: rate as u64 * 2,
            });
            p.next_id += 1;
            p.tracks[1].midi_clips.push(dstudio_core::MidiClip::empty(0, 4 * dstudio_core::PPQ));
            let song = projects.join(format!("Song.{}", dstudio_core::persist::EXTENSION));
            let _ = dstudio_core::persist::save(&p, &song);
            c.browser_section(files::SECTION_FILES);
            c.files_tab(files::TAB_PROJECTS);
            c.files_expand(files::FileItem::Project(song));
        } else if args.files_review >= 2 {
            c.files_add_folder(&audio);
            c.files_expand(files::FileItem::Folder(audio.clone()));
            c.files.sort_open = args.files_review == 5;
            if args.files_review == 4 {
                // Preview of the pulsed file, shown 30 % in (no audio device: the voice never advances).
                let path = audio.join("sine-a440-pulsed.wav");
                let loaded = c.engine.load_file(&path).map_err(|e| e.to_string());
                c.files.selected = Some(path.to_string_lossy().into_owned());
                c.files.audition.loading = Some(path.clone());
                c.finish_audition(path, loaded);
                if let Some((id, frames)) = c.files.audition.asset {
                    c.audition_play(id, frames * 3 / 10);
                }
            }
        } else {
            c.browser_section(files::SECTION_FILES);
            c.files_tab(files::TAB_PROJECTS);
        }
    }
    if args.automation_review > 0 {
        use dstudio_core::{AutoPoint, AutomationLane, AutomationTarget, SynthParam};
        let pt = |beat: i64, value: f32, curve: f32| AutoPoint { time: beat * dstudio_core::PPQ, value, curve };
        let mut c = ctl.borrow_mut();
        let (audio, inst) = (c.project().tracks[0].id, c.project().tracks[1].id);
        c.select_track(inst);
        c.seek_beats(20.0);
        c.insert_midi_clip();
        let lanes = [
            (
                Some(audio),
                AutomationLane {
                    target: AutomationTarget::Volume,
                    enabled: true,
                    points: vec![pt(0, -24.0, 0.0), pt(8, 0.0, -0.6), pt(16, -12.0, 0.0), pt(24, -6.0, 0.5), pt(32, -60.0, 0.0)],
                },
            ),
            (
                Some(audio),
                AutomationLane { target: AutomationTarget::Pan, enabled: false, points: vec![pt(4, -0.5, 0.0), pt(20, 0.5, 0.0)] },
            ),
            (
                Some(inst),
                AutomationLane {
                    target: AutomationTarget::Synth { param: SynthParam::FilterCutoff },
                    enabled: true,
                    points: vec![pt(0, 200.0, 0.0), pt(16, 8000.0, 0.0), pt(20, 800.0, 0.0)],
                },
            ),
            (
                None,
                AutomationLane {
                    target: AutomationTarget::Volume,
                    enabled: true,
                    points: vec![pt(0, 0.0, 0.0), pt(28, 0.0, 0.0), pt(36, -60.0, 0.4)],
                },
            ),
        ];
        for (key, lane) in lanes {
            c.auto_commit(key, lane);
        }
        c.auto.targets.insert(Some(inst), AutomationTarget::Synth { param: SynthParam::FilterCutoff });
        c.auto.expanded.insert(audio);
        c.auto_toggle_shown();
        c.auto.sel = Some((Some(audio), AutomationTarget::Volume, vec![1]));
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(22.0);
        if args.automation_review == 2 {
            let y = 78.0 + 66.5 + c.view.track_offset(1) + 48.5 + 17.0;
            c.auto_open_picker(Some(inst), 262.0 + 42.0, y);
            c.auto_picker_pick(1);
        }
        // Audio's rows: Pan (it has points), then + adds Mute below it; the first row shows
        // its × and + (4), or its menu is open (5).
        if args.automation_review >= 4 {
            c.auto_add_extra(audio, 0);
            if args.automation_review == 4 {
                app.global::<Studio>().set_auto_extra_shown_hot(0);
            }
            if args.automation_review == 5 {
                let y = 78.0 + 66.5 + c.view.track_offset(0) + c.view.pitch(0) + 20.0;
                c.open_auto_lane_menu(audio, 0, 380.0, y);
            }
        }
        if args.automation_review == 3
            && let Some(dev) = c.synth_device()
        {
            let def = &dstudio_core::builtin::synth_v2::SYNTH_V2;
            let target = AutomationTarget::Builtin { device: dev, device_type: def.id.into(), param: "cutoff".into() };
            let points = vec![pt(0, 300.0, 0.0), pt(12, 4000.0, 0.0), pt(20, 900.0, 0.0)];
            c.auto_commit(Some(inst), AutomationLane { target: target.clone(), enabled: true, points });
            c.auto.targets.insert(Some(inst), target.clone());
            c.auto.hover = Some((Some(inst), target, 1));
            // Audio's lanes folded so the Instrument row (and its lane in Hz) is in view.
            c.auto.expanded.remove(&audio);
            if let Some(i) = def.index_of("cutoff") {
                c.synth_knob_menu(i, 560.0, 640.0);
            }
        }
    }
    // The dropdown opens once its editor is on screen (the audio clip state imports first).
    let clip_menu_timer = slint::Timer::default();
    if let Some(m) = args.clip_menu {
        let ctl = ctl.clone();
        // Opens after its editor has been on screen for 10 ticks, so the editor is drawn first.
        let shown_ticks = std::cell::Cell::new(0u32);
        let started = Instant::now();
        clip_menu_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            if shown_ticks.get() < 10 && started.elapsed() > Duration::from_secs(3) {
                eprintln!("wav0-studio: --clip-menu {m}: its editor never appeared; use a --state that shows it (0, 1: an audio clip; 3, 4, 5: a MIDI clip)");
                std::process::exit(2);
            }
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            if shown_ticks.get() > 10 || !c.clip_menu_shown(m) {
                shown_ticks.set(if c.clip_menu_shown(m) { shown_ticks.get() } else { 0 });
                return;
            }
            shown_ticks.set(shown_ticks.get() + 1);
            if shown_ticks.get() == 10 {
                c.clip_menu_open(m);
            }
        });
    }
    if args.settings_state {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        if args.settings_general_state {
            c.settings_page(0);
        }
        if args.settings_devices_review {
            c.settings_dropdown(0);
        }
        if args.rec_offset_review {
            c.settings_set_rec_offset(4.5); // the fake input; --state runs never save preferences
        }
    }
    if args.plugins_page_review {
        let mut c = ctl.borrow_mut();
        if args.plugin_folders_review {
            // Review only: the preferences are not saved in --state runs.
            let kept = std::env::temp_dir().join("Studio Plugins");
            let _ = std::fs::create_dir_all(&kept);
            let gone = std::env::temp_dir().join("Old Drive").join("Plugins");
            c.settings.prefs.plugin_folders = [kept, gone].iter().map(|d| d.to_string_lossy().into_owned()).collect();
        }
        c.open_settings();
        c.settings_page(3);
    }
    if args.devices_effects_state {
        // reference-devices-effects: default project, browser Devices › Effects (the catalogue as scanned).
        ctl.borrow_mut().browser_tab(1);
    }
    if args.chain_gaps_review > 0 {
        // Review only: two built-in effects after the instrument track's Synth (1) or on the
        // audio track (2), with fixed levels on the meters between the cards.
        let mut c = ctl.borrow_mut();
        let kind = if args.chain_gaps_review == 1 { dstudio_core::TrackKind::Instrument } else { dstudio_core::TrackKind::Audio };
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == kind).map(|t| t.id) {
            c.select_track(t);
            for id in ["channeleq", "compressor"] {
                if let Some(def) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(def), t, None);
                }
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.devices.windows.clear();
        c.review_chain_levels(vec![(0.5, 0.42), (0.32, 0.36), (0.2, 0.18)]);
    }
    if args.meter_clip_review {
        ctl.borrow_mut().review_meter_clip();
    }
    if args.device_chain_review {
        // Review only: Instrument track selected, Devices tab, the built-in
        // Synth followed by one Audio Unit effect (Apple's AULowpass, named by its AU identity).
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            let plugin = dstudio_core::PluginRef {
                format: dstudio_core::PluginFormat::AudioUnit,
                id: "aufx lpas appl".into(),
                path: None,
                name: "AULowpass".into(),
                vendor: "Apple".into(),
                version: String::new(),
                kind: dstudio_core::PluginKind::Effect,
            };
            c.trust_test_plugin(plugin.clone());
            c.add_item_to_track(&devices::Item::Plugin(plugin), t, None);
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(20.0);
    }
    if args.effect_selection_review {
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            for id in ["channeleq", "delay", "reverb"] {
                if let Some(d) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(d), t, None);
                }
            }
            let ids: Vec<_> = c.project().track(t).map(|t| t.devices.iter().map(|d| d.id).collect()).unwrap_or_default();
            if ids.len() >= 3 {
                c.effect_select(ids[ids.len() - 3], false);
                c.effect_select(ids[ids.len() - 2], true);
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.chain_scroll_by(10_000.0);
        c.seek_beats(20.0);
    }
    if args.transport_review > 0 {
        // REVIEW STATE: the transport bar's project fields set, one of their popups open.
        let mut c = ctl.borrow_mut();
        c.tempo_text("97.5");
        c.sig_menu_toggle();
        c.sig_menu_pick(8);
        c.key_menu_toggle();
        c.key_mode(true);
        c.key_pick(9);
        if args.transport_review == 1 {
            c.sig_menu_toggle();
        }
    }
    if args.track_rename_review {
        let mut c = ctl.borrow_mut();
        let id = c.project().tracks[0].id;
        c.select_track(id);
        c.rename_track(id, "Lead vox");
        app.global::<Studio>().set_review_rename(true);
    }
    if args.clip_selection_review {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            let n = c.project().next_id;
            let notes = |k: i64| {
                (0..8)
                    .map(|i| dstudio_core::Note {
                        id: i as u32 + 1,
                        pitch: 60 + ((i * 5 + k) % 12) as u8,
                        start: i * ppq / 2,
                        length: ppq / 2,
                        velocity: 100,
                    })
                    .collect()
            };
            let cmds = (0..3)
                .map(|k| dstudio_core::Command::AddMidiClip {
                    track: t,
                    clip: dstudio_core::MidiClip {
                        id: dstudio_core::ClipId(n + k as u64),
                        notes: notes(k),
                        ..dstudio_core::MidiClip::empty(k * 6 * ppq, 4 * ppq)
                    },
                })
                .collect();
            c.execute(dstudio_core::Command::Batch { label: "review".into(), commands: cmds });
            c.set_clip_selection(vec![dstudio_core::ClipId(n), dstudio_core::ClipId(n + 1)]);
            // A box being drawn (Shift held, so it adds to the two) over empty space on track 1.
            let (x0, x1) = (c.view.x_of(20.0), c.view.x_of(28.0));
            let y = c.view.track_top(0) + c.view.pitch(0) * 0.2;
            c.marquee_press(x1, y + 40.0, true);
            c.marquee_move(x0, y);
        }
    }
    if args.track_menu_review > 0 {
        let mut c = ctl.borrow_mut();
        c.devices.win = (1440.0, 820.0);
        let id = c.project().tracks[0].id;
        let top = 78.2 + 66.5;
        if args.track_menu_review == 1 {
            c.open_track_menu(id, 120.0, top + 30.0);
        } else if args.track_menu_review == 3 {
            // Under the timeline's Add track button.
            c.open_add_track_menu(20.0, 78.2 + 27.5 + 30.0);
        } else if args.track_menu_review == 4 {
            // An empty spot on the instrument track's lane, at bar 5.
            let row = c.project().tracks.iter().position(|t| t.kind == dstudio_core::TrackKind::Instrument).unwrap_or(1);
            let x = c.view.x_of(16.0);
            let y = c.view.track_top(row) + c.view.pitch(row) * 0.6;
            c.lane_context(x, y, 262.65 + 191.0 + x, 78.2 + 27.5 + y, (1440.0, 820.0));
        } else {
            let (y0, y1) = (top + c.view.pitch(0) / 2.0, top + c.view.track_offset(1) + c.view.pitch(1) * 0.8);
            c.track_drag(id, 0, y0);
            c.track_drag(id, 1, y1);
        }
    }
    if args.relink_review {
        // Missing media after opening a project whose audio moved, one folder already searched.
        let mut c = ctl.borrow_mut();
        let rows = [
            ("Lead Vocal.wav", "/Users/me/Music/Night Drive/Recordings"),
            ("Drums Bus.wav", "/Users/me/Music/Night Drive/Bounces"),
            ("Pad Texture.wav", "/Volumes/Samples/Pads"),
        ];
        c.relink = relink::Relink {
            open: true,
            rows: rows
                .iter()
                .enumerate()
                .map(|(i, (name, was))| relink::Row {
                    asset: dstudio_core::AssetId(i as u64 + 1),
                    name: (*name).into(),
                    was: (*was).into(),
                })
                .collect(),
            searching: false,
            note: "Found 2 in /Users/me/Desktop/Old media. Locate the other 3 in another folder, or skip them.".into(),
        };
    }
    if args.key_change_review {
        // A project in C Major with two MIDI clips, then D Minor picked: the prompt asks.
        let mut c = ctl.borrow_mut();
        c.execute(dstudio_core::Command::SetProjectKey { key: Some(dstudio_core::model::ProjectKey { root: 0, minor: false }) });
        if let Some(track) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            for start in [0, 8] {
                let clip = dstudio_core::MidiClip::empty(start * 4 * dstudio_core::PPQ, 4 * 4 * dstudio_core::PPQ);
                c.execute(dstudio_core::Command::AddMidiClip { track, clip });
            }
        }
        c.key_menu_toggle();
        c.key_mode(true);
        c.key_pick(2);
    }
    if args.smart_fill_review > 0 {
        let mut c = ctl.borrow_mut();
        let tpb = c.project().ticks_per_bar();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.smart.on = true;
            c.tools.range = Some(dstudio_core::range::TimeRange { start: 4 * tpb, end: 6 * tpb, tracks: vec![t] });
            c.smart.fill = Some(smart_fill::FillBox {
                track: t,
                start: 4 * tpb,
                end: 6 * tpb,
                tab: if args.smart_fill_review == 3 { 1 } else { 0 },
                text: String::new(),
                part: 0,
                genre: 0,
                menu: if args.smart_fill_review == 2 { 1 } else { 0 },
                query: String::new(),
                looping: false,
            });
        }
    }
    if args.tools_review == 1 {
        // Opened below the tool button of the default 1440 x 820 window (anchors are not measured yet).
        ctl.borrow_mut().tool_menu_toggle(969.0, 98.0);
    }
    if args.tools_review == 2 {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        let p = c.project();
        let (n, tracks): (u64, Vec<dstudio_core::TrackId>) = (p.next_id, p.tracks.iter().map(|t| t.id).collect());
        if let Some(&inst) = tracks.get(1) {
            let notes = (0..8).map(|i| dstudio_core::Note {
                id: i + 1,
                pitch: 60 + (i as u8 * 3) % 12,
                start: i as i64 * ppq,
                length: ppq / 2,
                velocity: 100,
            });
            c.execute(dstudio_core::Command::AddMidiClip {
                track: inst,
                clip: dstudio_core::MidiClip {
                    id: dstudio_core::ClipId(n),
                    notes: notes.collect(),
                    ..dstudio_core::MidiClip::empty(0, 8 * ppq)
                },
            });
        }
        c.set_tool(tools::Tool::Marquee);
        c.tools.range = Some(dstudio_core::range::TimeRange { start: 4 * ppq, end: 12 * ppq, tracks });
    }
    if args.title_rename_review {
        app.global::<Studio>().set_title_editing(true);
    }
    if args.snap_menu_review {
        let mut c = ctl.borrow_mut();
        c.snap.pick(5);
        c.snap_menu_toggle(1211.0, 98.0);
    }
    if args.tempo_review {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        let tp = |beat: i64, bpm: f64, ramp: bool| dstudio_core::TempoPoint { time: beat * ppq, bpm, ramp };
        c.execute(dstudio_core::Command::SetTempoMap {
            points: vec![tp(0, 120.0, false), tp(8, 140.0, true), tp(16, 96.0, false)],
            bpm: None,
        });
        let p = c.project();
        let (n, inst) = (p.next_id, p.tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id));
        if let Some(inst) = inst {
            let notes = (0..24).map(|i| dstudio_core::Note {
                id: i + 1,
                pitch: 60 + (i as u8 * 5) % 12,
                start: i as i64 * ppq,
                length: ppq / 2,
                velocity: 100,
            });
            c.execute(dstudio_core::Command::AddMidiClip {
                track: inst,
                clip: dstudio_core::MidiClip {
                    id: dstudio_core::ClipId(n),
                    notes: notes.collect(),
                    ..dstudio_core::MidiClip::empty(0, 24 * ppq)
                },
            });
        }
        if !c.auto.shown {
            c.auto_toggle_shown();
        }
        c.auto_choose(None, dstudio_core::AutomationTarget::Tempo);
        c.seek_beats(12.0);
    }
    if args.count_in_menu_review {
        // Opened just below the record button of the default 1440 x 820 window (layout anchors are not
        // measured yet at this point).
        let mut c = ctl.borrow_mut();
        c.set_count_in_bars(1);
        c.open_count_in_menu(306.0, 51.0);
    }
    if args.devices_minimap_review {
        // Review and benchmark: the Instrument track's Synth followed by ten built-in effects, so the chain is
        // several panels wide.
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            for id in ["compressor", "channeleq", "delay", "reverb", "chorus", "auto-filter", "limiter", "utility", "widener", "phaser"] {
                if let Some(def) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(def), t, None);
                }
            }
            c.devices.chain_scroll = 700.0;
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(20.0);
    }
    if let Some(id) = args.device_state {
        // reference-<id>: the built-in device at its
        // defaults, alone in an audio track's chain (an instrument on an instrument track),
        // transport stopped.
        let mut c = ctl.borrow_mut();
        let def = dstudio_core::builtin::find(id).expect("built-in is registered");
        let kind = if def.kind == dstudio_core::PluginKind::Instrument {
            dstudio_core::TrackKind::Instrument
        } else {
            dstudio_core::TrackKind::Audio
        };
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == kind).map(|t| t.id) {
            c.select_track(t);
            c.add_item_to_track(&devices::Item::Builtin(def), t, None);
            let added = c.project().track(t).and_then(|t| t.instrument_plugin.as_ref().filter(|_| id == "synth-v2")).map(|d| d.id);
            if let Some(device) = added {
                c.execute(synth_test_state(device));
            }
            if args.device_window
                && let Some(d) = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id)
            {
                if let Some((param, value)) = args.window_param {
                    c.execute(dstudio_core::Command::SetDeviceParam { device: d, param: param.into(), value });
                }
                c.device_window(d);
            }
            if args.window_signal {
                // The test signal (WindowSignal) is injected as the track's monitored input and
                // rendered offline: one second now, then 30 ms every 30 ms until exit, the window
                // polled after each step, so its meters and analyser read as live.
                c.rec.policy = recording::InputPolicy::InjectedOnly;
                c.execute(dstudio_core::Command::SetTrackMonitor { track: t, monitor: true });
                c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
                let mut sig = WindowSignal::default();
                // Spectrum renders long enough to fill its window's 128-frame history.
                let pre = if id == "spectrum" { 160 } else { 33 };
                let mut at = Instant::now() - Duration::from_millis(30 * pre as u64);
                for _ in 0..pre {
                    sig.step(&mut c, at);
                    at += Duration::from_millis(30);
                }
                let ctl2 = ctl.clone();
                let sig = RefCell::new(sig);
                let timer = slint::Timer::default();
                timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
                    if let Ok(mut c) = ctl2.try_borrow_mut() {
                        sig.borrow_mut().step(&mut c, Instant::now());
                    }
                });
                std::mem::forget(timer); // runs until the review exits
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(8.0);
    }
    if args.analyzers_review {
        // Offline engine + injected input monitored through the audio track: a harmonic line
        // (A3 +35 ct with vibrato, then C4 -30 ct) through Pitch Corrector (C major, fast),
        // Tuner and Spectrum, rendered in 30 ms steps with the views polled after each step.
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            for id in ["pitch-corrector", "tuner", "spectrum"] {
                let def = dstudio_core::builtin::find(id).expect("built-in is registered");
                c.add_item_to_track(&devices::Item::Builtin(def), t, None);
            }
            let pc = c.project().track(t).and_then(|tr| tr.devices.first()).map(|d| d.id);
            if let Some(d) = pc {
                for (param, value) in [("key_follow", 0.0), ("scale", 1.0), ("speed", 100.0), ("retune_speed_ms", 20.0), ("humanize", 15.0)]
                {
                    c.execute(dstudio_core::Command::SetDeviceParam { device: d, param: param.into(), value });
                }
            }
            c.execute(dstudio_core::Command::SetTrackMonitor { track: t, monitor: true });
            c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
        }
        c.set_bottom_tab(BottomTab::Devices);
        let rate = 48_000.0f64;
        let mut phase = 0.0f64;
        let mut at = std::time::Instant::now() - std::time::Duration::from_secs(2);
        let step = 1440usize;
        for k in 0..(2 * 48_000 / step) {
            let input: Vec<f32> = (0..step)
                .map(|i| {
                    let t = (k * step + i) as f64 / rate;
                    let midi = if t < 1.0 { 57.35 + 0.25 * (std::f64::consts::TAU * 5.0 * t).sin() } else { 59.7 };
                    phase += std::f64::consts::TAU * 440.0 * 2f64.powf((midi - 69.0) / 12.0) / rate;
                    ((1..=8).map(|h| (phase * h as f64).sin() / h as f64).sum::<f64>() * 0.2) as f32
                })
                .collect();
            let mut out = vec![0f32; 2 * step];
            if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
                c.set_status(format!("review-analyzers: {e}"), 10);
                break;
            }
            at += std::time::Duration::from_millis(30);
            c.panel_poll_views_at(at);
        }
    }
    if args.modulation_state > 0 {
        // reference-lfo / reference-chain.
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            let comp = dstudio_core::builtin::find("compressor").expect("compressor is registered");
            if args.modulation_state >= 3 {
                c.browser_tab(2);
                c.devices.expanded.insert("c/Vocals".into());
                if args.modulation_state == 3 {
                    let r = chain_presets::ChainRef { user: false, name: "Lead Vocal Polish".into() };
                    c.add_item_to_track(&devices::Item::Chain(r), t, None);
                    let head = c.project().track(t).and_then(|t| t.devices.first()).map(|d| d.id);
                    if let Some(head) = head {
                        c.chain_card_menu(head, 300.0, 400.0);
                    }
                } else {
                    c.chain_folder_menu(None, "Vocals", 470.0, 540.0);
                }
            } else if args.modulation_state == 1 {
                c.add_item_to_track(&devices::Item::Builtin(comp), t, None);
                let id = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id);
                if let Some(id) = id {
                    c.mod_new_lfo(id, dstudio_core::ModParam::Builtin("threshold".into()));
                }
            } else {
                c.add_item_to_track(&devices::Item::Builtin(&dstudio_core::builtin::rack::RACK), t, None);
                let head = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id);
                if let Some(head) = head {
                    c.add_to_chain(head, devices::Item::Builtin(comp));
                    let gain = dstudio_core::PluginRef {
                        format: dstudio_core::PluginFormat::Clap,
                        id: "studio.dstudio.test.gain".into(),
                        path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned()),
                        name: "DStudio Test Gain".into(),
                        vendor: "DStudio".into(),
                        version: "1.0.0".into(),
                        kind: dstudio_core::PluginKind::Effect,
                    };
                    c.trust_test_plugin(gain.clone());
                    c.add_to_chain(head, devices::Item::Plugin(gain));
                    let ids: Vec<dstudio_core::DeviceId> =
                        c.project().track(t).map(|t| t.devices.iter().map(|d| d.id).collect()).unwrap_or_default();
                    if let [_, comp, plug] = ids[..] {
                        if let Some(p) = c.engine.plugin_params(plug).first().map(|p| p.id) {
                            c.card_toggle_param(plug, p);
                        }
                        c.mod_link(head, 0, comp, dstudio_core::ModParam::Builtin("threshold".into()));
                        c.macro_select(head, 0);
                    }
                }
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(8.0);
    }
    if !args.load_sample.is_empty() {
        ctl.borrow_mut().drop_files(args.load_sample.clone());
    }
    if let Some(tab) = args.sampler_tab {
        let mut c = ctl.borrow_mut();
        if let Some(d) = c.selected_sampler() {
            c.sampler_tab(d, tab);
        }
    }
    if args.returns_review > 0 {
        let mut c = ctl.borrow_mut();
        let ids: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
        if let [audio, inst, ..] = ids[..]
            && args.returns_review != 3
        {
            let a = c.new_return_with_send(audio);
            let b = c.new_return_with_send(audio);
            if let (Some(a), Some(b)) = (a, b) {
                c.set_send_level(audio, a, dstudio_core::db_to_gain(-6.0));
                c.send_gesture_end();
                c.set_send_level(audio, b, dstudio_core::db_to_gain(-12.0));
                c.send_gesture_end();
                c.toggle_send_pre(audio, b);
                c.add_send(inst, a);
                c.set_send_level(inst, a, dstudio_core::db_to_gain(-3.5));
                c.send_gesture_end();
                c.set_track_gain(b, dstudio_core::db_to_gain(-4.0));
                if args.returns_review == 4 {
                    // Anchored under the B tag of the Audio strip's Sends section.
                    c.open_send_options(audio, b, 16.0, 387.0);
                }
                if matches!(args.returns_review, 5 | 6) {
                    // Spec 016: Return A sends into Return B.
                    c.set_send_level(a, b, dstudio_core::db_to_gain(-6.0));
                    c.send_gesture_end();
                }
            }
            c.routing.sends_open = matches!(args.returns_review, 1 | 4 | 5);
        }
        let first_return = c.project().returns().next().map(|r| r.id);
        if let Some(id) = if matches!(args.returns_review, 5 | 6) { first_return } else { ids.first().copied() } {
            c.select_track(id);
        }
        if matches!(args.returns_review, 2 | 3 | 6) {
            app.global::<Studio>().set_strip_tab(1);
        }
    }
    if args.groups_review > 0 {
        let mut c = ctl.borrow_mut();
        // Parts on the instrument tracks so the group row shows its summary.
        c.add_instrument_track();
        let inst: Vec<_> = c.project().tracks.iter().filter(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id).collect();
        let bar = 4 * dstudio_core::PPQ;
        for (k, track) in inst.into_iter().enumerate() {
            for (start, len) in [(k as i64 * 2 * bar, 4 * bar), ((8 + k as i64 * 2) * bar, 4 * bar)] {
                let mut clip = dstudio_core::MidiClip::empty(start, len);
                clip.name = format!("Part {}", start / bar + 1);
                c.execute(dstudio_core::Command::AddMidiClip { track, clip });
            }
        }
        let ids: Vec<_> = c.project().tracks.iter().filter(|t| !t.is_return()).map(|t| t.id).collect();
        if let Some(g) = c.group_tracks(&ids)
            && args.groups_review == 2
        {
            c.toggle_group_folded(g);
        }
        // The group sends half its signal into a new return.
        if args.groups_review == 4
            && let Some(g) = c.project().tracks.iter().find(|t| t.is_group()).map(|t| t.id)
            && let Some(r) = c.add_return_track(false)
        {
            c.set_send_level(g, r, 0.5);
            c.routing.sends_open = true;
            c.send_gesture_end();
            c.select_track(g);
        }
    }
    if args.strip_review {
        let mut c = ctl.borrow_mut();
        let audio = c.project().tracks[0].id;
        c.set_track_trim(audio, -6.0);
        c.strip_gesture_end();
        c.set_track_width(audio, 1.5);
        c.strip_gesture_end();
        c.toggle_track_mono(audio);
        c.select_track(audio);
    }
    if args.recording_review {
        // Offline engine + injected input (no input device): track 1 armed on Input 1,
        // recording from bar 2 with 3 s of a decaying 220 Hz tone rendered so far.
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        c.rec.dir_override = Some(std::env::temp_dir().join(format!("dstudio-review-rec-{}", std::process::id())));
        let t = c.project().tracks[0].id;
        c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
        c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
        c.seek_beats(4.0);
        c.start_recording();
        if c.rec.recording {
            let n = 3 * 48_000;
            let input: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / 48_000.0;
                    0.8 * (0.25 + 0.75 * (-(t * 2.0).fract() * 4.0).exp()) * (std::f32::consts::TAU * 220.0 * t).sin()
                })
                .collect();
            let mut out = vec![0f32; 2 * n];
            if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
                c.set_status(format!("review-recording: {e}"), 10);
            }
        }
    }
    if args.midi_recording_review {
        // Offline engine + injected MIDI: the Instrument track armed and selected, recording
        // from bar 2 with a short phrase played so far (two beats rendered after the last note).
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
        }
        c.seek_beats(4.0);
        c.midi_tick();
        c.start_recording();
        if c.rec.recording {
            let beat = 24_000usize;
            let mut out = vec![0f32; 2 * beat / 2];
            for (pitch, vel) in [(60u8, 100u8), (64, 90), (67, 96), (72, 110), (67, 80), (64, 92)] {
                let _ = c.engine.midi_inject(0x90, pitch, vel);
                let _ = c.engine.render_offline(&mut out);
                let _ = c.engine.midi_inject(0x80, pitch, 0);
            }
            let _ = c.engine.midi_inject(0x90, 60, 100);
            for _ in 0..3 {
                let _ = c.engine.render_offline(&mut out);
            }
            c.midi_tick();
        }
    }
    if args.shortcuts_review > 0 {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(shortcuts::SHORTCUTS_PAGE);
        if args.shortcuts_review == 2 {
            c.settings.keys.recording = Some("transport.tap_tempo");
        }
        // Searches that show the Tracks section, the piano roll's note keys, the clip transpose
        // keys, the strip and track selection keys, the zoom keys and the move keys.
        match args.shortcuts_review {
            4 => c.shortcuts_search("track"),
            5 => c.shortcuts_search("notes"),
            6 => c.shortcuts_search("transpose"),
            7 => c.shortcuts_search("strip"),
            8 => c.shortcuts_search("zoom"),
            9 => c.shortcuts_search("move"),
            10 => c.shortcuts_search("mouse"),
            // The Preset menu open; Logic Pro's keys in use (prefs are never saved in --state runs).
            11 => c.settings_dropdown(4),
            12 => c.shortcuts_set_preset("Logic Pro"),
            _ => {}
        }
        if args.shortcuts_review == 3 {
            // SCREENSHOT-ONLY: a changed keymap (prefs are never saved in --state runs).
            c.settings.keys.map.set_chords("transport.tap_tempo", Vec::new());
            c.settings.prefs.shortcuts = shortcuts::changes(&c.settings.keys.map, &c.settings.prefs.shortcut_preset);
        }
    }
    if let Some(page) = args.settings_page_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(page);
        match args.speech_model_review {
            Some(true) => c.voice.ready = Some(true),
            Some(false) => {
                c.voice.download = Some(assistant_voice::ModelDownload {
                    progress: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(31_400_000)),
                    cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                });
            }
            None => {}
        }
    }
    if args.settings_help_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(1);
        drop(c);
        // Hover Buffer size's (i) as a person would: the pointer runs along the label until the
        // tip shows (window coordinates: below any in-window menu bar).
        let aw = app.as_weak();
        slint::Timer::single_shot(Duration::ZERO, move || {
            use slint::platform::WindowEvent;
            let Some(a) = aw.upgrade() else { return };
            let g = a.get_anchors();
            let full = a.window().size().to_logical(a.window().scale_factor()).height;
            let y = g.settings_y + 292.5 + 7.0 + (full - a.get_content_height()).max(0.0);
            for dx in 0..300 {
                let position = slint::LogicalPosition::new(g.settings_x + 187.0 + 20.5 + dx as f32, y);
                a.window().dispatch_event(WindowEvent::PointerMoved { position });
                if !a.global::<Studio>().get_settings_tip().is_empty() {
                    break;
                }
            }
        });
    }
    if let Some(q) = args.settings_search_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(1);
        c.settings_search(q);
        drop(c);
        app.global::<Studio>().set_settings_search(q.into());
    }
    if args.settings_midi_review {
        // SCREENSHOT-ONLY fake MIDI inputs (midi_in::screenshot_fake_ports), never opened:
        // "USB Keyboard" on and sending (light lit), "Pad Controller" switched off.
        let mut c = ctl.borrow_mut();
        c.midi_in.fake_ports = true;
        let mut ports = midi_in::screenshot_fake_ports();
        ports[0].lit_until = Some(Instant::now() + Duration::from_secs(3600));
        c.midi_in.ports = ports;
        c.settings.prefs.midi.disabled_inputs = vec!["fake:pads".into()];
        c.open_settings();
        c.settings_page(midi_in::MIDI_PAGE);
        if args.default_instrument_review > 0 {
            // SCREENSHOT-ONLY fake instrument plugins (never loaded); with 2, the choice is a
            // plugin no scan found.
            let fake = |name: &str, format| dstudio_core::PluginRef {
                format,
                id: format!("screenshot.{}", name.to_lowercase().replace(' ', "-")),
                path: None,
                name: name.into(),
                vendor: "Screenshot".into(),
                version: "1.0".into(),
                kind: dstudio_core::PluginKind::Instrument,
            };
            let plugins = [fake("Glass Keys", dstudio_core::PluginFormat::Clap), fake("Tape Choir", dstudio_core::PluginFormat::Vst3)];
            c.devices.catalog.plugins = plugins
                .iter()
                .map(|p| dstudio_engine::PluginInfo { plugin: p.clone(), has_editor: false, audio_inputs: 0, audio_outputs: 2 })
                .collect();
            c.settings.prefs.midi.default_instrument = Some(if args.default_instrument_review == 2 {
                prefs::InstrumentChoice::Plugin { plugin: fake("Felt Upright", dstudio_core::PluginFormat::Clap) }
            } else {
                prefs::InstrumentChoice::Builtin { id: "drum-rack".into() }
            });
            if args.default_instrument_review == 1 {
                c.settings_dropdown(5);
            }
        }
    }
    // Push view models once before the first frame, so conditional panels are built
    // for the initial state (setting them from inside the first BeforeRendering is
    // too late for that frame's item tree).
    ctl.borrow_mut().update_ui(&app);
    if args.reference_default || args.screenshot.is_some() {
        ctl.borrow_mut().show_status = !args.reference_default;
    }
    if let Some(e) = &prefs_error {
        ctl.borrow_mut().set_status(e.clone(), 8);
    }
    if let Some(e) = &device_error {
        ctl.borrow_mut().set_status(format!("Audio device unavailable ({e}); running offline"), 8);
    }

    // ---- callbacks: every edit becomes a Command or a transport call ----
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let ctl = ctl.clone();
            let aw = app.as_weak();
            studio.$setter(move |$($a: $t),*| {
                {
                    let mut guard = ctl.borrow_mut();
                    let $c = &mut *guard;
                    $body;
                }
                // Push view models now (outside the rendering notifier), so conditional
                // panels (`if` in Slint) are rebuilt for this state before the next frame.
                if let Some(a) = aw.upgrade() {
                    if let Ok(mut c) = ctl.try_borrow_mut() { c.update_ui(&a); }
                    a.window().request_redraw();
                }
            });
        }};
    }
    on!(on_play_toggle, |c| c.play_toggle());
    on!(on_stop_return, |c| c.stop_return());
    on!(on_toggle_loop, |c| c.toggle_loop());
    on!(on_render_cancel, |c| c.cancel_clip_render());
    on!(on_toggle_metronome, |c| c.toggle_metronome());
    on!(on_record, |c| c.record_toggle());
    on!(on_track_arm, |c, id: i32| c.toggle_arm(TrackId(id as u64)));
    on!(on_track_monitor, |c, id: i32| c.toggle_monitor(TrackId(id as u64)));
    on!(on_open_input_menu, |c| c.open_input_menu());
    // Return tracks, sends and Out (src/routing.rs).
    on!(on_toggle_returns, |c| c.toggle_returns());
    on!(on_toggle_sends_open, |c| c.toggle_sends_open());
    on!(on_sends_add_return, |c, id: i32| {
        c.sends_add_return(TrackId(id as u64));
    });
    on!(on_send_new_return, |c, id: i32| {
        c.new_return_with_send(TrackId(id as u64));
    });
    on!(on_open_send_options, |c, id: i32, target: i32, x: f32, y: f32| c.open_send_options(
        TrackId(id as u64),
        TrackId(target as u64),
        x,
        y
    ));
    on!(on_group_fold, |c, id: i32| c.toggle_group_folded(dstudio_core::TrackId(id as u64)));
    on!(on_open_out_menu, |c, x: f32, y: f32| c.open_out_menu(x, y));
    on!(on_open_add_track_menu, |c, x: f32, y: f32| c.open_add_track_menu(x, y));
    on!(on_route_menu_pick, |c, i: i32| c.route_menu_pick(i.max(0) as usize));
    on!(on_route_menu_dismiss, |c| c.route_menu_close());
    on!(on_send_pos, |c, id: i32, target: i32, p: f32| {
        c.set_send_pos(TrackId(id as u64), TrackId(target as u64), p);
    });
    on!(on_send_reset, |c, id: i32, target: i32| {
        c.set_send_level(TrackId(id as u64), TrackId(target as u64), 1.0);
        c.send_gesture_end();
    });
    on!(on_send_toggle_pre, |c, id: i32, target: i32| {
        c.toggle_send_pre(TrackId(id as u64), TrackId(target as u64));
    });
    on!(on_send_gesture_end, |c| c.send_gesture_end());
    on!(on_input_menu_pick, |c, i: i32| c.input_menu_pick(i.max(0) as usize));
    on!(on_input_menu_dismiss, |c| c.input_menu_close());
    on!(on_toggle_settings, |c| c.toggle_settings());
    on!(on_close_settings, |c| c.close_settings());
    on!(on_export_close, |c| c.dialogs_close());
    on!(on_export_run, |c| c.export_run());
    on!(on_export_bits, |c, b: bool| c.export_set_bits(b));
    on!(on_export_rate, |c, b: bool| c.export_set_rate(b));
    on!(on_export_format, |c, b: bool| c.export_set_mp3(b));
    on!(on_export_kbps, |c, b: bool| c.export_set_kbps(b));
    on!(on_export_pick_recipe, |c, i: i32| c.export_pick_recipe(i));
    on!(on_export_toggle_tracks, |c| c.export_toggle_tracks_menu());
    on!(on_export_toggle_range, |c| c.export_toggle_range_menu());
    on!(on_export_toggle_fx, |c| c.export_toggle_fx_menu());
    on!(on_export_pick_fx, |c, row: i32| c.export_pick_fx(row));
    on!(on_smart_toggle, |c| c.smart_fill_toggle());
    on!(on_smart_close, |c| {
        c.smart_close();
    });
    on!(on_smart_pick_tab, |c, tab: i32| c.smart_tab(tab as u8));
    on!(on_smart_edited, |c, text: slint::SharedString| c.smart_text(&text));
    on!(on_smart_open_menu, |c, which: i32| c.smart_menu(which as u8));
    on!(on_smart_pick, |c, row: i32| {
        if c.smart.fill.as_ref().is_some_and(|f| f.menu == 2) { c.smart_pick_genre(row as usize) } else { c.smart_pick_type(row as usize) }
    });
    on!(on_smart_query, |c, text: slint::SharedString| c.smart_genre_query(&text));
    on!(on_smart_switch, |c, which: i32| c.smart_switch(which as u8));
    on!(on_smart_create, |c| c.smart_create());
    on!(on_smart_record, |c| c.smart_record());
    on!(on_export_pick_range, |c, row: i32| c.export_pick_range(row));
    on!(on_export_pick_tracks, |c, i: i32| c.export_pick_tracks(i));
    on!(on_export_name_edited, |c, t: slint::SharedString| c.export_set_name(t.as_str()));
    on!(on_unsaved_cancel, |c| c.dialogs_close());
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_unsaved_dont_save(move || {
            let quit = {
                let mut c = ctl.borrow_mut();
                c.unsaved_continue();
                c.quit_confirmed
            };
            if quit {
                let _ = slint::quit_event_loop();
            } else if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    // The window's close button, ⌘Q (appmenu.rs) and Alt-F4: ask first about unsaved changes.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        app.window().on_close_requested(move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return slint::CloseRequestResponse::KeepWindowShown };
            if c.close_request() {
                return slint::CloseRequestResponse::HideWindow;
            }
            drop(c);
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }
    // Missing media › Locate… (src/relink.rs): the folder picker runs with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_relink_locate(move || {
            let start = ctl.borrow().project_dir.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf);
            let mut dialog = rfd::FileDialog::new().set_title("Locate missing media in");
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            if let Some(dir) = dialog.pick_folder() {
                ctl.borrow_mut().relink_locate(dir);
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    on!(on_relink_close, |c| c.relink_close());
    // Folder picker and Save run their native dialogs with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_export_choose_dir(move || {
            let start = ctl.borrow().export.dir.clone();
            if let Some(dir) = rfd::FileDialog::new().set_title("Export to").set_directory(&start).pick_folder() {
                ctl.borrow_mut().export_set_dir(dir);
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_unsaved_save(move || {
            let existing = ctl.borrow().project_dir.clone();
            let projects = ctl.borrow().files.projects_dir.clone();
            let name = ctl.borrow().project().name.clone();
            if let Some(dir) = existing.or_else(|| pick_project_dir(true, projects, &name)) {
                let mut c = ctl.borrow_mut();
                c.save_to(&dir);
                if !c.doc.is_dirty() {
                    c.unsaved_continue();
                }
                if c.quit_confirmed {
                    let _ = slint::quit_event_loop();
                    return;
                }
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
            }
        });
    }
    // Import Ableton Live Set… runs its file dialog with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_menu_action(move |id| {
            if id == "file.import_ableton" {
                // Like every menu action, nothing while a dialog is open.
                if ctl.borrow().modal_open() {
                    return;
                }
                if let Some(file) =
                    rfd::FileDialog::new().set_title("Import Ableton Live Set").add_filter("Ableton Live Set", &["als"]).pick_file()
                {
                    ctl.borrow_mut().import_live_set_request(file);
                }
            } else {
                ctl.borrow_mut().menu_action(&id);
            }
            if let Some(a) = aw.upgrade() {
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
        });
    }
    on!(on_open_recent, |c, i: i32| c.open_recent(i as usize));
    on!(on_updates_close, |c| c.dialogs_close());
    on!(on_updates_download_clicked, |c| c.updates_download());
    on!(on_update_pill_clicked, |c| c.update_pill_clicked());
    on!(on_key_change_choose, |c, i: i32| c.key_change_choice(match i {
        2 => transport_fields::KeyChoice::Transpose,
        1 => transport_fields::KeyChoice::Keep,
        _ => transport_fields::KeyChoice::Cancel,
    }));
    on!(on_general_toggle, |c, i: i32| c.general_toggle(i));
    on!(on_ai_apps_copy, |c| c.mcp_copied());
    on!(on_ai_apps_connect_hyperjam, |c| c.mcp_connect_hyperjam());
    on!(on_mcp_answer, |c, allow: bool| c.mcp_answer(allow));
    on!(on_privacy_toggle_crash_reports, |c| c.privacy_toggle_crash_reports());
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_general_choose_projects_folder(move || {
            let start = ctl.borrow().files.projects_dir.clone();
            let dialog = rfd::FileDialog::new().set_title("Choose projects folder");
            let dialog = match start.filter(|d| d.is_dir()) {
                Some(d) => dialog.set_directory(d),
                None => dialog,
            };
            if let Some(dir) = dialog.pick_folder() {
                let mut c = ctl.borrow_mut();
                c.set_projects_folder(dir);
                if let Some(a) = aw.upgrade() {
                    c.update_ui(&a);
                }
            }
        });
    }
    on!(on_general_stop_mode, |c, on: bool| c.general_stop_in_place(on));
    on!(on_undo_history_close, |c| c.dialogs_close());
    on!(on_undo_history_travel, |c, row: i32| c.undo_history_travel(row));
    {
        // A menu item with a shortcut takes that keystroke away from the window (macOS key
        // equivalents), so replay it: a focused text field, the modal gating and the keymap
        // then handle it exactly as if the key had been pressed. Deferred, so the replay
        // runs outside the menu's own event.
        let aw = app.as_weak();
        studio.on_menu_key(move |text, primary, shift| {
            let aw = aw.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                use slint::platform::{Key, WindowEvent};
                let Some(a) = aw.upgrade() else { return };
                let s = a.global::<Studio>();
                s.set_menu_replay(true);
                let w = a.window();
                let mods: Vec<slint::SharedString> =
                    [(primary, Key::Control), (shift, Key::Shift)].into_iter().filter(|m| m.0).map(|m| m.1.into()).collect();
                for m in &mods {
                    w.dispatch_event(WindowEvent::KeyPressed { text: m.clone() });
                }
                w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                w.dispatch_event(WindowEvent::KeyReleased { text: text.clone() });
                for m in mods.iter().rev() {
                    w.dispatch_event(WindowEvent::KeyReleased { text: m.clone() });
                }
                s.set_menu_replay(false);
            });
        });
    }
    on!(on_settings_page_select, |c, i: i32| c.settings_page(i.max(0) as usize));
    on!(on_shortcut_record, |c, row: i32| c.shortcut_record(row.max(0) as usize));
    on!(on_shortcut_clear, |c, row: i32| c.shortcut_clear(row.max(0) as usize));
    on!(on_shortcuts_reset, |c| c.shortcuts_reset());
    on!(on_shortcuts_search, |c, text: slint::SharedString| c.shortcuts_search(text.as_str()));
    on!(on_settings_search_edited, |c, text: slint::SharedString| c.settings_search(text.as_str()));
    studio.on_settings_row_hit(|query, label| settings_search::row_hit(&query, &label));
    studio.on_settings_help(|label| settings_search::help(&label).into());
    on!(on_settings_dropdown, |c, f: i32| c.settings_dropdown(f));
    on!(on_settings_menu_pick, |c, i: i32| c.settings_menu_pick(i.max(0) as usize));
    on!(on_settings_menu_dismiss, |c| c.settings_menu_dismiss());
    on!(on_settings_toggle_mute, |c| c.settings_toggle_mute());
    on!(on_settings_toggle_pdc, |c| c.settings_toggle_pdc());
    on!(on_settings_rec_offset_nudge, |c, d: i32| c.settings_rec_offset_nudge(d));
    on!(on_settings_rec_offset_typed, |c, t: slint::SharedString| c.settings_rec_offset_typed(&t));
    on!(on_settings_midi_toggle, |c, i: i32| c.midi_toggle_input(i.max(0) as usize));
    on!(on_settings_test, |c| c.settings_test());
    on!(on_add_track, |c| c.add_audio_track());
    on!(on_select_track, |c, id: i32| c.select_track(TrackId(id as u64)));
    on!(on_track_menu, |c, id: i32, x: f32, y: f32| c.open_track_menu(TrackId(id as u64), x, y));
    on!(on_record_menu, |c, x: f32, y: f32| c.open_count_in_menu(x, y));
    on!(on_track_drag, |c, id: i32, phase: i32, y: f32| c.track_drag(TrackId(id as u64), phase, y));
    on!(on_track_mute, |c, id: i32| c.toggle_mute(TrackId(id as u64)));
    on!(on_track_solo, |c, id: i32| c.toggle_solo(TrackId(id as u64)));
    on!(on_track_volume, |c, id: i32, p: f32| c.set_track_gain(TrackId(id as u64), gain_from_slider(p)));
    on!(on_track_pan, |c, id: i32, p: f32| c.set_track_pan(TrackId(id as u64), p));
    // A field opened in a project that has since been replaced renames nothing.
    on!(on_track_rename, |c, id: i32, t: slint::SharedString, epoch: i32| {
        if epoch == c.doc_epoch as i32 {
            c.rename_track(TrackId(id as u64), t.as_str());
        }
    });
    {
        // Typing in a name field only records the draft: no model push per keystroke.
        let ctl2 = ctl.clone();
        studio.on_track_rename_draft(move |id, t, epoch| {
            if let Ok(mut c) = ctl2.try_borrow_mut()
                && epoch == c.doc_epoch as i32
            {
                c.rename_draft = Some((TrackId(id as u64), t.to_string()));
            }
        });
        let ctl2 = ctl.clone();
        studio.on_track_rename_cancel(move || {
            if let Ok(mut c) = ctl2.try_borrow_mut() {
                c.rename_draft = None;
            }
        });
    }
    on!(on_track_pan_text, |c, id: i32, t: slint::SharedString| {
        if let Some(p) = controller::parse_pan_text(&t) {
            c.set_track_pan(TrackId(id as u64), p);
        }
    });
    on!(on_track_trim, |c, id: i32, db: f32| {
        c.set_track_trim(TrackId(id as u64), db);
    });
    on!(on_track_width, |c, id: i32, w: f32| {
        c.set_track_width(TrackId(id as u64), w);
    });
    on!(on_track_mono, |c, id: i32| {
        c.toggle_track_mono(TrackId(id as u64));
    });
    on!(on_strip_gesture_end, |c| c.strip_gesture_end());
    on!(on_master_volume, |c, p: f32| c.set_master_gain(gain_from_slider(p)));
    on!(on_sel_fader_moved, |c, f: f32| {
        if let Some(t) = c.selected_track {
            c.set_track_gain(t, db_to_gain(controller::db_from_fader(f)))
        }
    });
    on!(on_gesture_end, |c| {
        // Track / master control gesture end: finish write passes of those controls.
        c.auto_write_end(|w| matches!(w.target, dstudio_core::AutomationTarget::Volume | dstudio_core::AutomationTarget::Pan));
        c.ui_dirty = true
    });
    on!(on_chat_resize, |c, phase: i32, x: f32| c.chat_resize(phase, x));
    on!(on_chat_resize_reset, |c| c.chat_resize_reset());
    on!(on_bottom_resize, |c, phase: i32, y: f32| c.bottom_resize(phase, y));
    on!(on_track_resize, |c, id: i32, phase: i32, y: f32| c.track_resize_drag(id, phase, y));
    on!(on_auto_toggle_shown, |c| c.auto_toggle_shown());
    on!(on_auto_toggle_draw, |c| c.auto_toggle_draw());
    on!(on_auto_toggle_arm, |c| c.auto_toggle_arm());
    on!(on_auto_power, |c, id: i32, extra: i32| c
        .auto_power((id >= 0).then_some(TrackId(id as u64)), (extra >= 0).then_some(extra as usize)));
    on!(on_auto_expand, |c, id: i32| c.auto_toggle_expanded(TrackId(id as u64)));
    on!(on_auto_show_extra, |c, id: i32, i: i32| c.auto_show_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_open_extra_picker, |c, id: i32, i: i32, x: f32, y: f32| c.auto_open_extra_picker(
        TrackId(id as u64),
        i.max(0) as usize,
        x,
        y
    ));
    on!(on_auto_add_extra, |c, id: i32, i: i32| c.auto_add_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_close_extra, |c, id: i32, i: i32| c.auto_close_extra(TrackId(id as u64), i.max(0) as usize));
    on!(on_auto_lane_menu, |c, id: i32, i: i32, x: f32, y: f32| c.open_auto_lane_menu(TrackId(id as u64), i.max(0) as usize, x, y));
    on!(on_auto_open_picker, |c, id: i32, x: f32, y: f32| c.auto_open_picker((id >= 0).then_some(TrackId(id as u64)), x, y));
    on!(on_picker_edited, |c, t: slint::SharedString| c.auto_picker_query(t.as_str()));
    on!(on_picker_pick, |c, i: i32| c.auto_picker_pick(i.max(0) as usize));
    on!(on_picker_sub_pick, |c, i: i32| c.auto_picker_sub_pick(i.max(0) as usize));
    on!(on_picker_dismiss, |c| c.auto_picker_close());
    on!(on_toggle_mixer, |c| c.toggle_mixer());
    on!(on_toggle_assistant, |c| c.toggle_assistant());
    on!(on_mixer_fader, |c, id: i32, f: f32| c.set_mixer_fader(TrackId(id as u64), f));
    on!(on_master_fader_moved, |c, f: f32| c.set_master_fader(f));
    on!(on_master_mute_toggle, |c| c.toggle_master_mute());
    on!(on_bottom_collapse_toggle, |c| c.toggle_bottom_collapse());
    on!(on_reset_peaks, |c| c.reset_peaks());
    on!(on_chat_send, |c, text: slint::SharedString| {
        c.assistant_send(text.as_str());
    });
    on!(on_chat_new, |c| c.assistant_new_chat());
    on!(on_chat_set_mode, |c, teach: bool| c.assistant_set_mode(teach));
    on!(on_chat_save_key, |c, key: slint::SharedString| {
        c.assistant_save_key(key.as_str());
    });
    on!(on_chat_remove_key, |c| c.assistant_remove_key());
    on!(on_chat_toggle_full, |c| c.assistant_toggle_full());
    on!(on_project_rename, |c, name: slint::SharedString| {
        c.rename_project(name.as_str());
    });
    on!(on_chat_dismiss_notice, |c| c.assistant_dismiss_notice());
    on!(on_tour_action, |c, a: slint::SharedString| c.tour_action(a.as_str()));
    on!(on_chat_toggle_entry, |c, i: i32| c.assistant_toggle_entry(i.max(0) as usize));
    on!(on_chat_remove_context, |c| c.assistant_remove_context());
    on!(on_ac_resample, |c| c.resample_open_clip());
    on!(on_chat_placeholder, |c, what: slint::SharedString| c.set_status(format!("{what}: not implemented yet"), 3));
    // Voice input (spec 024): the mic, the talk key and the speech model download.
    on!(on_voice_mic, |c| c.voice_mic());
    on!(on_dl_speech_action, |c| c.speech_model_action());
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_voice_talk_key(move |text, pressed, ctrl, alt, meta| {
            let Ok(mut c) = ctl.try_borrow_mut() else { return false };
            let (was, state) = (c.voice.key_down, c.voice.ui_state());
            let used = c.voice_key(text.as_str(), pressed, ctrl, alt, meta);
            if (was != c.voice.key_down || state != c.voice.ui_state())
                && let Some(a) = aw.upgrade()
            {
                c.update_ui(&a);
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_lane_pointer, |c, kind: i32, x: f32, y: f32, shift: bool, cmd: bool, alt: bool| {
        // The Marquee tool and Scissors take lane presses before anything else (src/tools.rs).
        if kind == 0 {
            c.snap.bypass = cmd;
        }
        if c.smart_pointer(kind, x, y) || c.tool_pointer(kind, x, y) {
            return;
        }
        // A second press that completes a double-click acts on its own, and so do its moves and
        // release (src/clipedit.rs). It leaves press_epoch alone: a bump moves keyboard focus back
        // to the main area, away from a rename field the double-click just opened.
        if kind == 0 {
            c.snap.bypass = cmd;
            c.lane_press_used = c.lane_press_double(x, y);
            if !c.lane_press_used {
                c.press_epoch = c.press_epoch.wrapping_add(1);
            }
        } else if kind == 2 {
            c.lane_release(x, y);
        }
        if !c.lane_press_used {
            c.pointer_mods(kind, x, y, shift, alt)
        }
        if kind == 2 {
            c.lane_press_used = false;
        }
    });
    on!(on_snap_toggle, |c| c.snap_toggle());
    on!(on_tool_menu_toggle, |c, x: f32, y: f32| c.tool_menu_toggle(x, y));
    on!(on_tool_menu_dismiss, |c| c.tool_menu_dismiss());
    on!(on_tool_pick, |c, i: i32| c.set_tool(tools::Tool::ALL.get(i.max(0) as usize).copied().unwrap_or_default()));
    on!(on_snap_menu_toggle, |c, x: f32, y: f32| c.snap_menu_toggle(x, y));
    on!(on_snap_menu_pick, |c, i: i32| c.snap_menu_pick(i.max(0) as usize));
    on!(on_snap_menu_dismiss, |c| {
        c.snap.menu = None;
        c.ui_dirty = true;
    });
    on!(on_tempo_drag, |c, phase: i32, dx: f32, dy: f32| c.tempo_drag(phase, dx, dy));
    on!(on_tempo_text, |c, t: slint::SharedString| c.tempo_text(t.as_str()));
    on!(on_tap_tempo, |c| c.tap_tempo());
    on!(on_tempo_step, |c, delta: i32| c.tempo_step(delta));
    on!(on_sig_menu_toggle, |c| c.sig_menu_toggle());
    on!(on_sig_menu_pick, |c, i: i32| c.sig_menu_pick(i.max(0) as usize));
    on!(on_key_menu_toggle, |c| c.key_menu_toggle());
    on!(on_key_pick, |c, i: i32| c.key_pick(i.clamp(0, 11) as u8));
    on!(on_key_mode, |c, minor: bool| c.key_mode(minor));
    on!(on_key_clear, |c| c.key_clear());
    on!(on_transport_menus_dismiss, |c| {
        c.transport_menus_dismiss();
    });
    on!(on_minimap_pointer, |c, kind: i32, x: f32, y: f32, w: f32, ox: f32, oy: f32| c.minimap_pointer(kind, x, y, w, ox, oy));
    on!(on_devmm_pointer, |c, kind: i32, x: f32, y: f32, ox: f32, oy: f32| c.devmm_pointer(kind, x, y, ox, oy));
    on!(on_devmm_scroll, |c, dx: f32, dy: f32| c.devmm_wheel(dx, dy));
    on!(on_minimap_double, |c| c.minimap_fit());
    on!(on_minimap_scroll, |c, dx: f32, dy: f32, x: f32, w: f32, zoom: bool| c.minimap_scroll(dx, dy, x, w, zoom));
    on!(on_lane_scroll, |c, dx: f32, dy: f32, x: f32, mode: i32| if mode == 2 {
        c.zoom_track_heights(dy)
    } else {
        c.scroll(dx, dy, x, mode == 1)
    });
    on!(on_set_bottom_tab, |c, t: i32| c.set_bottom_tab(if t == 1 { BottomTab::Clip } else { BottomTab::Devices }));
    on!(on_synth_page_select, |c, i: i32| c.synth_page(i.max(0) as usize));
    on!(on_synth_param, |c, id: i32, norm: f32| c.synth_param(id.max(0) as usize, norm));
    on!(on_synth_param_end, |c, id: i32, moved: bool| c.synth_param_end(id.max(0) as usize, moved));
    on!(on_synth_param_reset, |c, id: i32| c.synth_param_reset(id.max(0) as usize));
    on!(on_synth_set, |c, id: i32, v: f32| c.synth_set(id.max(0) as usize, v));
    on!(on_synth_toggle, |c, id: i32| c.synth_toggle(id.max(0) as usize));
    on!(on_synth_pill, |c, action: i32, arg: i32, x: f32, y: f32, w: f32| c.synth_pill(action, arg.max(0) as usize, x, y, w));
    on!(on_synth_remove, |c, kind: i32, slot: i32| c.synth_remove(kind, slot.max(0) as usize));
    on!(on_synth_knob_menu, |c, id: i32, x: f32, y: f32| c.synth_knob_menu(id.max(0) as usize, x, y));
    on!(on_strip_menu, |c, track: i32, kind: i32, x: f32, y: f32| c.strip_menu(track, kind, x, y));
    on!(on_synth_pill_menu, |c, action: i32, arg: i32, x: f32, y: f32| c.synth_pill_menu(action, arg.max(0) as usize, x, y));
    on!(on_synth_rail, |c, src: i32, phase: i32, x: f32, y: f32| c.synth_rail(src.max(0) as usize, phase, x, y));
    on!(on_synth_scope_drag, |c, slot: i32, phase: i32, x: f32, y: f32| c.synth_scope_drag(slot.max(0) as usize, phase, x, y));
    on!(on_synth_macro_select, |c, m: i32| c.synth_macro_select(m.max(0) as usize));
    on!(on_synth_bypass, |c| c.synth_bypass());
    on!(on_synth_menu_pick, |c, i: i32| c.synth_menu_pick(i.max(0) as usize));
    on!(on_synth_menu_dismiss, |c| c.synth_menu_dismiss());
    on!(on_synth_preset_step, |c, dir: i32| c.synth_preset_step(dir));
    on!(on_synth_placeholder, |c, what: slint::SharedString| c.set_status(format!("{what}: not implemented yet"), 3));
    on!(on_toggle_clip_devices, |c| {
        let tab = if c.bottom_tab == BottomTab::Clip { BottomTab::Devices } else { BottomTab::Clip };
        c.set_bottom_tab(tab)
    });
    on!(on_pr_pointer, |c, kind: i32, x: f32, y: f32, shift: bool, alt: bool, command: bool| {
        if kind == 0 {
            c.press_epoch = c.press_epoch.wrapping_add(1);
        }
        c.pr_pointer(kind, x, y, shift, alt, command)
    });
    on!(on_pr_scroll, |c, dx: f32, dy: f32, x: f32, y: f32, shift: bool, alt: bool, ctrl: bool| c.pr_wheel(dx, dy, x, y, shift, alt, ctrl));
    on!(on_pr_pinch, |c, scale: f32, x: f32, y: f32| c.pr_zoom_at(scale as f64, 1.0, x, y));
    on!(on_typing_release, |c| c.typing_release_all());
    on!(on_toggle_typing, |c| c.typing_toggle());
    {
        let (ctl, aw) = (ctl.clone(), app.as_weak());
        studio.on_typing_key(move |text, down, repeat, modified| {
            let Ok(mut c) = ctl.try_borrow_mut() else { return false };
            if !down && !c.typing.is_holding() || app_text_focused(&aw) && down {
                return false;
            }
            let used = c.typing_key(text.as_str(), down, repeat, modified);
            if used && let Some(a) = aw.upgrade() {
                c.update_ui(&a);
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_pr_zoom, |c, axis: i32, z: f32| c.pr_zoom(axis, z));
    on!(on_pr_zoom_reset, |c, axis: i32| c.pr_zoom_reset(axis));
    on!(on_tl_zoom, |c, axis: i32, z: f32| c.timeline_zoom(axis, z));
    on!(on_tl_zoom_reset, |c, axis: i32| c.timeline_zoom_reset(axis));
    on!(on_pr_action, |c, a: slint::SharedString| c.pr_action(a.as_str()));
    on!(on_clip_menu_open, |c, m: i32| c.clip_menu_open(m));
    on!(on_pr_scale_step, |c, m: i32, s: i32| c.pr_scale_step(m, s));
    on!(on_clip_menu_pick, |c, i: i32| c.clip_menu_pick(i));
    on!(on_ac_bpm_drag, |c, phase: i32, dx: f32, dy: f32| c.ac_bpm_drag(phase, dx, dy));
    on!(on_ac_reverse_toggle, |c| c.ac_reverse_toggle());
    on!(on_ac_transpose_drag, |c, phase: i32, dx: f32, dy: f32| c.ac_transpose_drag(phase, dx, dy));
    on!(on_ac_edit_start, |c, f: i32| c.ac_edit_start(if f == 0 { warpedit::AcEdit::OriginalBpm } else { warpedit::AcEdit::Transpose }));
    on!(on_ac_edit_commit, |c, text: slint::SharedString| c.ac_edit_commit(&text));
    on!(on_ac_edit_cancel, |c| c.ac_edit_cancel());
    on!(on_pr_value, |c, f: i32, phase: i32, dy: f32| c.pr_value(f, phase, dy));
    on!(on_seq_tab, |c, piano: bool| c.seq_tab(piano));
    on!(on_seq_lane_pick, |c, i: i32| c.seq_lane(i));
    on!(on_seq_action, |c, a: slint::SharedString| c.seq_action(a.as_str()));
    on!(on_seq_pointer, |c, kind: i32, x: f32, y: f32| {
        if kind == 0 {
            c.press_epoch = c.press_epoch.wrapping_add(1);
        }
        c.seq_pointer(kind, x, y)
    });
    on!(on_seq_scroll, |c, dy: f32| c.seq_scroll(dy));
    on!(on_seq_swing, |c, phase: i32, dy: f32| c.seq_swing(phase, dy));
    on!(on_seq_page_pick, |c, i: i32| c.seq_page(i));
    on!(on_seq_follow_toggle, |c| c.seq_follow());
    on!(on_composer_create, |c| c.composer_create());
    on!(on_composer_load, |c, i: i32| c.composer_load(i.max(0) as usize));
    on!(on_composer_original_pick, |c| c.composer_original());
    // Export audio and Export MIDI ask for a file with the controller NOT borrowed.
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_menu_activate(move |i: i32| {
            ctl.borrow_mut().menu_activate(i.max(0) as usize);
            let request = ctl.borrow_mut().clip_render.dialog_request.take();
            if let Some((id, name)) = request {
                let start = ctl.borrow().export.dir.clone();
                let picked = rfd::FileDialog::new()
                    .set_title("Export audio")
                    .add_filter("WAV", &["wav"])
                    .set_file_name(name)
                    .set_directory(&start)
                    .save_file();
                if let Some(path) = picked {
                    let is_wav = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
                    let path = if is_wav {
                        path
                    } else {
                        let mut name = path.into_os_string();
                        name.push(".wav");
                        name.into()
                    };
                    ctl.borrow_mut().export_clip(id, &path, true);
                }
            }
            let request = ctl.borrow_mut().midi_dialog_request.take();
            if let Some((id, name)) = request {
                let start = ctl.borrow().export.dir.clone();
                let picked = rfd::FileDialog::new()
                    .set_title("Export MIDI")
                    .add_filter("MIDI", &["mid", "midi"])
                    .set_file_name(name)
                    .set_directory(&start)
                    .save_file();
                if let Some(path) = picked {
                    ctl.borrow_mut().export_midi(id, &midi_export::with_mid_extension(path), true);
                }
            }
            if let Some(a) = aw.upgrade() {
                ctl.borrow_mut().update_ui(&a);
                a.window().request_redraw();
            }
        });
    }
    on!(on_composer_tab, |c, shape: bool| c.composer_tab(shape));
    on!(on_composer_shape, |c, row: i32, op: i32, value: f32| c.composer_shape(row, op, value));
    on!(on_shape_draw_toggle, |c| c.shape_draw_toggle());
    on!(on_shape_brush_pick, |c, brush: i32| c.shape_brush(brush));
    on!(on_shape_reset, |c| c.shape_reset());
    on!(on_sub_activate, |c, i: i32| c.submenu_activate(i.max(0) as usize));
    on!(on_menu_swatch_pick, |c, i: i32| c.menu_swatch_pick(i.max(0) as usize));
    on!(on_menu_dismiss, |c| c.menu_close());
    on!(on_rename_commit, |c, t: slint::SharedString| {
        if let Some(id) = c.rename_section {
            c.rename_section(id, t.as_str());
        } else if let Some(id) = c.rename {
            c.rename_clip(id, t.as_str());
        }
    });
    on!(on_rename_cancel, |c| {
        c.rename = None;
        c.rename_section = None;
        c.ui_dirty = true;
    });
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_lane_context(move |x, y, wx, wy| {
            let Some(a) = aw.upgrade() else { return };
            let scale = a.window().scale_factor();
            let sz = a.window().size();
            ctl.borrow_mut().lane_context(x, y, wx, wy, (sz.width as f32 / scale, sz.height as f32 / scale));
            ctl.borrow_mut().update_ui(&a);
            a.window().request_redraw();
        });
    }
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        studio.on_ac_context(move |x, y, wx, wy| {
            let Some(a) = aw.upgrade() else { return };
            let scale = a.window().scale_factor();
            let sz = a.window().size();
            ctl.borrow_mut().ac_context(x, y, wx, wy, (sz.width as f32 / scale, sz.height as f32 / scale));
            ctl.borrow_mut().update_ui(&a);
            a.window().request_redraw();
        });
    }
    // ---- plugin devices (src/devices.rs) ----
    on!(on_browser_tab_select, |c, i: i32| c.browser_tab(i.max(0) as usize));
    on!(on_browser_search_edited, |c, t: slint::SharedString| c.browser_search(t.as_str()));
    on!(on_tree_click, |c, i: i32| c.tree_click(i.max(0) as usize));
    on!(on_tree_activate, |c, i: i32| c.tree_activate(i.max(0) as usize));
    on!(on_tree_drag, |c, i: i32, phase: i32, x: f32, y: f32| c.tree_drag(i.max(0) as usize, phase, x, y));
    on!(on_tree_scroll_by, |c, dy: f32| c.tree_scroll_by(dy));
    // ---- browser sections, Back / Forward, Files (src/files.rs) ----
    on!(on_browser_section_select, |c, i: i32| c.browser_section(i.max(0) as usize));
    on!(on_browser_top_select, |c, i: i32| c.browser_top(i.max(0) as usize));
    on!(on_browser_back, |c| c.browser_back());
    on!(on_browser_forward, |c| c.browser_forward());
    on!(on_files_tab_select, |c, i: i32| c.files_tab(i.max(0) as usize));
    on!(on_files_sort_open_menu, |c, open: bool| c.files_sort_open_menu(open));
    on!(on_files_sort_pick, |c, i: i32| c.files_sort_pick(i.max(0) as usize));
    on!(on_files_click, |c, i: i32, chevron: bool| c.files_click(i.max(0) as usize, chevron));
    on!(on_files_activate, |c, i: i32| c.files_activate(i.max(0) as usize));
    on!(on_files_drag, |c, i: i32, phase: i32, x: f32, y: f32| c.files_drag(i.max(0) as usize, phase, x, y));
    on!(on_files_scroll_by, |c, dy: f32| c.files_scroll_by(dy));
    on!(on_preview_toggle, |c| c.audition_toggle());
    on!(on_preview_step, |c, dir: i32| c.audition_step(dir));
    on!(on_preview_volume_moved, |c, p: f32| c.audition_volume(p));
    on!(on_preview_volume_done, |c| c.save_prefs());
    on!(on_preview_solo_toggle, |c| c.audition_solo());
    on!(on_preview_reveal, |c| c.audition_reveal());
    {
        // The folder dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_files_add_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Add folder").pick_folder() {
                ctl.borrow_mut().files_add_folder(&dir);
            }
        });
    }
    on!(on_device_power, |c, id: i32| c.device_power(dstudio_core::DeviceId(id as u64)));
    on!(on_device_edit, |c, id: i32| c.device_edit(dstudio_core::DeviceId(id as u64)));
    on!(on_device_remove, |c, id: i32| c.device_remove(dstudio_core::DeviceId(id as u64)));
    on!(on_device_use_synth, |c| c.device_use_synth());
    on!(on_device_select, |c, id: i32, extend: bool| c.effect_select(dstudio_core::DeviceId(id as u64), extend));
    on!(on_device_drag, |c, id: i32, phase: i32, x: f32| c.device_drag(dstudio_core::DeviceId(id as u64), phase, x));
    on!(on_panel_drag, |c, id: i32, p: i32, phase: i32, dy: f32, rate: f32, fine: bool| c.panel_drag(
        dstudio_core::DeviceId(id as u64),
        p,
        phase,
        dy,
        rate,
        fine
    ));
    on!(on_panel_drag_pair, |c, id: i32, p: i32, q: i32, phase: i32, dy: f32, rate: f32, fine: bool| c.panel_drag_pair(
        dstudio_core::DeviceId(id as u64),
        p,
        q,
        phase,
        dy,
        rate,
        fine
    ));
    on!(on_panel_reset, |c, id: i32, p: i32| c.panel_reset(dstudio_core::DeviceId(id as u64), p));
    on!(on_panel_reset_xy, |c, id: i32, px: i32, py: i32| c.panel_reset_xy(dstudio_core::DeviceId(id as u64), [px, py]));
    on!(on_panel_step, |c, id: i32, p: i32, delta: i32, fine: bool| c.panel_step(dstudio_core::DeviceId(id as u64), p, delta, fine));
    on!(on_panel_drag_xy, |c, id: i32, px: i32, py: i32, phase: i32, dx: f32, dy: f32, rx: f32, ry: f32, fine: bool| c.panel_drag_xy(
        dstudio_core::DeviceId(id as u64),
        [px, py],
        phase,
        [dx, dy],
        [rx, ry],
        fine
    ));
    on!(on_panel_choice, |c, id: i32, p: i32, i: i32| c.panel_choice(dstudio_core::DeviceId(id as u64), p, i));
    on!(on_panel_text, |c, id: i32, p: i32, text: slint::SharedString| c.panel_text(dstudio_core::DeviceId(id as u64), p, &text));
    on!(on_panel_field, |c, id: i32, phase: i32, dx: f32, dy: f32, fine: bool| c.panel_field_drag(
        dstudio_core::DeviceId(id as u64),
        phase,
        dx,
        dy,
        fine
    ));
    on!(on_panel_menu, |c, id: i32, which: i32, x: f32, y: f32| c.panel_menu(dstudio_core::DeviceId(id as u64), which, x, y));
    on!(on_panel_preset_step, |c, id: i32, dir: i32| c.panel_preset_step(dstudio_core::DeviceId(id as u64), dir));
    on!(on_panel_latch, |c, id: i32, p: i32, phase: i32| c.panel_latch(dstudio_core::DeviceId(id as u64), p, phase));
    on!(on_panel_editor, |c, id: i32, kind: i32, x: f32, y: f32, wx: f32, wy: f32, shift: bool, alt: bool, wheel: f32| c
        .panel_editor(dstudio_core::DeviceId(id as u64), crate::device_editors::CanvasEvent { kind, x, y, wx, wy, shift, alt, wheel }));
    on!(on_panel_view, |c, id: i32, action: i32, v: f32| c.panel_view(dstudio_core::DeviceId(id as u64), action, v));
    {
        use dstudio_core::DeviceId as Id;
        let id = |i: i32| Id(i as u64);
        on!(on_device_fold, |c, d: i32| c.device_fold(id(d)));
        on!(on_device_ask, |c, d: i32| c.device_ask(id(d)));
        on!(on_device_window, |c, d: i32| c.device_window(id(d)));
        on!(on_device_window_moved, |c, d: i32, x: f32, y: f32| c.device_window_moved(id(d), x, y));
        on!(on_device_collapse, |c, d: i32| c.device_collapse(id(d)));
        on!(on_device_swap_menu, |c, d: i32, x: f32, y: f32| c.device_swap_menu(id(d), x, y));
        on!(on_device_rename, |c, d: i32, t: slint::SharedString| c.chain_rename_done(id(d), &t));
        on!(on_device_rename_cancel, |c| c.chain_rename_cancel());
        on!(on_device_rename_start, |c, d: i32| c.chain_pick(devices::MenuPick::ChainRename(id(d)), (0.0, 0.0)));
        on!(on_mod_menu, |c, d: i32, p: i32, x: f32, y: f32| c.mod_menu(id(d), p, x, y));
        on!(on_mod_map, |c, d: i32, slot: i32| c.mod_map(id(d), slot));
        on!(on_mod_add_menu, |c, d: i32, slot: i32, x: f32, y: f32| c.mod_add_menu(id(d), slot, x, y));
        on!(on_mod_amount_drag, |c, d: i32, i: i32, phase: i32, dy: f32, fine: bool| c.mod_amount_drag(
            id(d),
            i.max(0) as usize,
            phase,
            dy,
            fine
        ));
        on!(on_mod_amount_text, |c, d: i32, i: i32, t: slint::SharedString| c.mod_amount_text(id(d), i.max(0) as usize, &t));
        on!(on_mod_amount_step, |c, d: i32, i: i32, delta: i32, fine: bool| c.mod_amount_step(id(d), i.max(0) as usize, delta, fine));
        on!(on_mod_remove, |c, d: i32, i: i32| c.mod_remove(id(d), i.max(0) as usize));
        on!(on_macro_select, |c, d: i32, i: i32| c.macro_select(id(d), i));
        on!(on_macro_rename, |c, d: i32, i: i32, t: slint::SharedString| c.macro_rename(id(d), i, &t));
        on!(on_chain_add_effect, |c, d: i32, x: f32, y: f32| c.chain_add_effect(id(d), x, y));
        on!(on_chain_insert_menu, |c, g: i32, x: f32, y: f32| c.chain_insert_menu(g.max(0) as usize, x, y));
        on!(on_card_add_menu, |c, d: i32, x: f32, y: f32| c.card_add_menu(id(d), x, y));
        on!(on_card_page, |c, d: i32, dir: i32| c.card_page(id(d), dir));
    }
    on!(on_sampler_pad, |c, id: i32, which: i32, i: i32, down: bool| c.sampler_pad(dstudio_core::DeviceId(id as u64), which, i, down));
    on!(on_sampler_layer, |c, id: i32, dir: i32| c.sampler_layer(dstudio_core::DeviceId(id as u64), dir));
    on!(on_sampler_play, |c, id: i32, down: bool| c.sampler_play(dstudio_core::DeviceId(id as u64), down));
    on!(on_sampler_action, |c, id: i32, a: i32| c.sampler_action(dstudio_core::DeviceId(id as u64), a));
    on!(on_sampler_remove, |c, id: i32| c.sampler_remove(dstudio_core::DeviceId(id as u64)));
    on!(on_sampler_well, |c, id: i32, phase: i32, x: f32, tol: f32, alt: bool| c.sampler_well(
        dstudio_core::DeviceId(id as u64),
        phase,
        x,
        tol,
        alt
    ));
    on!(on_sampler_handle, |c, id: i32, i: i32, phase: i32, x: f32, y: f32| c.sampler_handle(
        dstudio_core::DeviceId(id as u64),
        i,
        phase,
        x,
        y
    ));
    {
        // The file dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_sampler_load(move |id| {
            let target = ctl.borrow().sampler_load_target(dstudio_core::DeviceId(id as u64));
            let Some(target) = target else { return };
            if let Some(file) =
                rfd::FileDialog::new().set_title("Choose audio file").add_filter("Audio", &crate::files::dialog_exts()).pick_file()
            {
                ctl.borrow_mut().import_files(vec![file], target, None);
            }
        });
    }
    {
        // Files dropped from Finder: onto the selected track's sampler, else imported as clips.
        // AppKit lays the titlebar out again on resize, focus and display changes: put the
        // window buttons back on the header's title row.
        use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
        let ctl = ctl.clone();
        let zm = zoom.clone();
        app.window().on_winit_window_event(move |window, ev| {
            match ev {
                WindowEvent::DroppedFile(path) => {
                    if let Ok(mut c) = ctl.try_borrow_mut() {
                        c.drop_files(vec![path.clone()]);
                    }
                }
                WindowEvent::Resized(_) | WindowEvent::Focused(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if let Ok(z) = zm.try_borrow() {
                        window_buttons::place(window, z.percent);
                    }
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }
    on!(on_panel_graph, |c, id: i32, phase: i32, x: f32, y: f32, fine: bool, alt: bool| {
        let id = dstudio_core::DeviceId(id as u64);
        if c.is_canvas_device(id) { c.panel_canvas(id, phase, x, y, alt, fine) } else { c.panel_graph(id, phase, x, y, fine, alt) }
    });
    on!(on_panel_graph_menu, |c, id: i32, x: f32, y: f32, wx: f32, wy: f32| {
        let id = dstudio_core::DeviceId(id as u64);
        if !c.is_canvas_device(id) {
            c.panel_graph_menu(id, x, y, wx, wy);
        }
    });
    on!(on_panel_eq, |c, id: i32, action: i32, value: i32| c.panel_eq(dstudio_core::DeviceId(id as u64), action, value));
    {
        // Which surface the next canvas event comes from: no view push, it is set before
        // every pointer event of a canvas.
        let ctl = ctl.clone();
        studio.on_canvas_surface(move |window: bool| {
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.devices.panel.canvas.window = window;
            }
        });
    }
    on!(on_win_choice, |c, id: i32, param: i32, choice: i32| c.win_choice(dstudio_core::DeviceId(id as u64), param, choice));
    on!(on_win_action, |c, id: i32, action: i32, value: i32| c.win_action(dstudio_core::DeviceId(id as u64), action, value));
    {
        // Canvas wheel / keys (EQ, Auto Filter) answer whether they used the event, so they cannot go through on!.
        let (ctl1, aw1) = (ctl.clone(), app.as_weak());
        studio.on_panel_graph_wheel(move |id, x, y, dy| {
            let used = ctl1.borrow_mut().panel_canvas_wheel(dstudio_core::DeviceId(id as u64), x, y, dy);
            if let Some(a) = aw1.upgrade() {
                if let Ok(mut c) = ctl1.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            used
        });
        let (ctl2, aw2) = (ctl.clone(), app.as_weak());
        studio.on_panel_graph_key(move |id, key, shift, alt| {
            let used = ctl2.borrow_mut().panel_canvas_key(dstudio_core::DeviceId(id as u64), key.as_str(), shift, alt);
            if let Some(a) = aw2.upgrade() {
                if let Ok(mut c) = ctl2.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            used
        });
    }
    on!(on_chain_scroll_by, |c, d: f32| c.chain_scroll_by(d));
    on!(on_add_category, |c, i: i32, x: f32, y: f32| c.add_category(i.max(0) as usize, x, y));
    on!(on_add_search_edited, |c, t: slint::SharedString| c.add_search(t.as_str()));
    on!(on_add_result_pick, |c, i: i32| c.add_result_pick(i.max(0) as usize));
    on!(on_open_inst_menu, |c, x: f32, y: f32| c.open_inst_menu(x, y));
    on!(on_devmenu_pick, |c, i: i32| c.devmenu_pick(i.max(0) as usize));
    on!(on_devmenu_dismiss, |c| c.devmenu_dismiss());
    on!(on_plugins_rescan, |c, rescan: bool| c.start_plugin_scan(rescan));
    on!(on_plugins_remove_folder, |c, dir: slint::SharedString| c.plugins_remove_folder(dir.as_str()));
    {
        // The folder dialog runs with the controller NOT borrowed (its modal loop keeps rendering).
        let ctl = ctl.clone();
        studio.on_plugins_add_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Add plugin folder").pick_folder() {
                ctl.borrow_mut().plugins_add_folder(&dir);
            }
        });
    }
    on!(on_placeholder, |c, what: slint::SharedString| c.set_status(format!("{what}: not implemented yet"), 3));
    // "Report a bug" / "Share your feedback" (top bar): the feedback form (feedback.rs).
    on!(on_report_bug, |c| c.feedback_open(feedback::Kind::Bug));
    on!(on_feedback, |c| c.feedback_open(feedback::Kind::Feedback));
    on!(on_feedback_close, |c| c.feedback_close());
    on!(on_feedback_toggle_system, |c| c.feedback_toggle_system());
    on!(on_feedback_send, |c, message: slint::SharedString, email: slint::SharedString| c.feedback_send(message.as_str(), email.as_str()));
    {
        let ctl = ctl.clone();
        studio.on_lane_hover(move |x, y| {
            if let Ok(c) = ctl.try_borrow() {
                let cur = c.hover(x, y);
                drop(c);
                // Studio global is reachable through any component handle; avoid holding a strong ref.
                LANE_CURSOR.with(|lc| lc.set(cur));
            }
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.auto_hover(x, y);
                c.clip_hover(x, y);
                c.tool_hover(x, y);
            }
        });
    }
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        let zm = zoom.clone();
        studio.on_key(move |text, primary, shift, alt, ctrl, repeat| {
            let key = match option_base(text.as_str()).filter(|_| alt) {
                Some(k) => k.to_string(),
                None => match key_name(text.as_str()) {
                    Some(k) => k,
                    None => return false,
                },
            };
            // ⌘+ is ⇧= on most layouts: the chord is "⌘ +", without the shift.
            let shift = shift && key != "+";
            let chord = Chord { key, primary, shift, alt, ctrl };
            // Settings › Shortcuts is recording keys for an action: this chord is them.
            if !repeat
                && let Ok(mut c) = ctl.try_borrow_mut()
                && c.shortcut_key(&chord)
            {
                if let Some(a) = aw.upgrade() {
                    c.update_ui(&a);
                }
                return true;
            }
            // View › Zoom In (⌘= / ⌘+ / ⌃=), Zoom Out (⌘- / ⌃-), Reset Zoom (⌘0 / ⌃0): any time,
            // Settings included.
            {
                let zoom_action = ctl.try_borrow().ok().and_then(|c| {
                    c.settings
                        .keys
                        .map
                        .resolve(&chord, &Context { text_input_focused: app_text_focused(&aw), ..Default::default() })
                        .map(str::to_owned)
                });
                let step = match zoom_action.as_deref() {
                    Some("view.ui_zoom_in") => Some(1),
                    Some("view.ui_zoom_out") => Some(-1),
                    Some("view.ui_zoom_reset") => Some(0),
                    _ => None,
                };
                if let Some(step) = step {
                    let percent = {
                        let mut z = zm.borrow_mut();
                        if step == 0 {
                            z.reset()
                        } else {
                            z.step(step)
                        }
                        z.percent
                    };
                    if let Some(a) = aw.upgrade() {
                        zm.borrow_mut().sync(a.window());
                        window_buttons::place(a.window(), percent);
                        a.window().request_redraw();
                    }
                    if let Ok(mut c) = ctl.try_borrow_mut() {
                        c.set_interface_zoom(percent);
                    }
                    return true;
                }
            }
            // The open Sig menu or key picker takes arrows, Enter, Space (and M, Delete in the picker).
            // (Not behind a modal: Settings and the dialogs keep their keys.)
            if !primary && !alt && !ctrl {
                let used = ctl.try_borrow_mut().is_ok_and(|mut c| {
                    let modal = c.modal_open();
                    !modal && c.transport_menu_key(&chord.key)
                });
                if used {
                    if let Some(a) = aw.upgrade()
                        && let Ok(mut c) = ctl.try_borrow_mut()
                    {
                        c.update_ui(&a);
                    }
                    return true;
                }
            }
            // ⌘F with Settings open: the cursor goes to Search settings (spec 014).
            if primary && !shift && !alt && !ctrl && chord.key.eq_ignore_ascii_case("f") && ctl.borrow().settings.open {
                if let Some(a) = aw.upgrade() {
                    let s = a.global::<Studio>();
                    s.set_settings_search_focus(s.get_settings_search_focus() + 1);
                }
                return true;
            }
            let cx = {
                let c = ctl.borrow();
                Context {
                    mixer_open: c.mixer_open,
                    text_input_focused: app_text_focused(&aw),
                    // A selected clip counts as its track selected (0 / M mute the clip then).
                    track_selected: c.selected_track.is_some() || !c.selected_clips().is_empty(),
                    track_header_selected: c.selected_track.is_some() && c.selected_clip.is_none() && !c.pr.focused,
                    clips_selected: c.selected_clips().len(),
                    midi_clip_selected: c.selected_clips().iter().any(|id| c.project().midi_clip(*id).is_some()),
                    midi_editor_focused: c.pr_visible() && c.pr.focused,
                    section_selected: c.selected_section.is_some(),
                    range_selected: c.tools.range.is_some(),
                    fx_slot_selected: c.fx_slot_selected(),
                    clip_or_devices_focused: c.bottom_panel_shown(),
                    ..Default::default()
                }
            };
            let Some(action) = ctl.borrow().settings.keys.map.resolve(&chord, &cx).map(str::to_owned) else { return false };
            // A held key repeats: tap tempo counts only real presses.
            if repeat && !repeats(&action) {
                return true;
            }
            // Settings is modal: only Escape and ⌘, reach the app while it is open.
            if ctl.borrow().settings.open && action != "view.escape" && action != "app.settings" {
                return true;
            }
            // The export dialog and the unsaved-changes prompt are modal: Escape closes them (Cancel).
            {
                let mut c = ctl.borrow_mut();
                if c.export.open || c.unsaved_open || c.updates_open || c.undo_history_open || c.key_change.is_some() || c.feedback.open {
                    if c.key_change.is_some() && chord.key == "Enter" {
                        c.key_change_choice(crate::transport_fields::KeyChoice::Transpose);
                    } else if action == "view.escape" && !c.export_close_menu() {
                        c.dialogs_close();
                    }
                    drop(c);
                    if let Some(a) = aw.upgrade()
                        && let Ok(mut c) = ctl.try_borrow_mut()
                    {
                        c.update_ui(&a);
                    }
                    return true;
                }
            }
            let handled = run_action(&ctl, &action);
            if let Some(a) = aw.upgrade() {
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.update_ui(&a);
                }
                a.window().request_redraw();
            }
            handled
        });
    }

    // ---- startup work ----
    if let Some(dir) = &args.open {
        ctl.borrow_mut().open(dir);
    }
    // After --open, which resets the view.
    if let Some(pct) = args.timeline_zoom {
        let mut c = ctl.borrow_mut();
        c.view.px_per_beat = (timeline::DEFAULT_PX_PER_BEAT * pct / 100.0).clamp(timeline::MIN_PX_PER_BEAT, timeline::MAX_PX_PER_BEAT);
        c.ui_dirty = true;
    }
    // After --open (and --timeline-zoom), which reset the view.
    if let Some(view) = &args.showcase {
        let mut c = ctl.borrow_mut();
        showcase::apply(&mut c, view)?;
        c.show_status = false;
        // Builds conditional panels (the piano roll) for the first frame.
        c.update_ui(&app);
    }
    // After --open, so the held voice sounds on the project's own Synth.
    if let Some(pitch) = args.hold_note {
        let c = ctl.borrow();
        if let Some(d) = c.synth_device() {
            let mut out = vec![0f32; 2 * 36_000];
            if let Err(e) = c.engine.builtin_note(d.0, pitch, 100).and_then(|_| c.engine.render_offline(&mut out)) {
                eprintln!("--hold-note: {e}");
            }
        }
    }
    if args.demo {
        let dir = if args.self_test {
            selftest::run_dir().join("demo")
        } else {
            std::env::temp_dir().join(format!("dstudio-demo-{}", std::process::id()))
        };
        std::fs::create_dir_all(&dir)?;
        let sine = dir.join("sine-bursts.wav");
        let noise = dir.join("noise-stereo.wav");
        wavgen::write_wav(&sine, 44_100, 1, &wavgen::sine_bursts(44_100))?;
        wavgen::write_wav(&noise, 44_100, 2, &wavgen::noise(44_100))?;
        eprintln!("demo: wrote {} and {}", sine.display(), noise.display());
        let mut c = ctl.borrow_mut();
        c.import_files(vec![sine], ImportTarget::Selected, Some(0));
        // Second clip at bar 3 beat 3; leave the playhead there too.
        c.import_files(vec![noise], ImportTarget::NewTrack, Some(10 * dstudio_core::PPQ));
        c.seek_beats(10.0);
    }
    // Autosave (src/autosave.rs): backups next to the preferences, so never in self-tests or
    // screenshot runs. A backup a crashed session left opens instead of the last session.
    {
        let mut c = ctl.borrow_mut();
        let support = c.settings.prefs_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        c.autosave.dir = support.as_ref().map(|d| d.join("Autosave"));
        // Takes and renders of a project not saved yet: kept where a restart doesn't wipe
        // them, and removed once nobody saved them for a month.
        if let Some(d) = support {
            c.unsaved_root = crate::unsaved_media::data_root(&d);
            let root = c.unsaved_root.clone();
            std::thread::spawn(move || crate::unsaved_media::prune(&root, crate::unsaved_media::KEEP_UNSAVED));
        }
    }
    let recovered = use_prefs && args.open.is_none() && ctl.borrow_mut().autosave_recover();
    let autosave_timer = slint::Timer::default();
    {
        let ctl = ctl.clone();
        autosave_timer.start(slint::TimerMode::Repeated, Duration::from_secs(5), move || {
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.autosave_tick();
            }
        });
    }
    // Settings › General › Always load last session.
    if use_prefs && !recovered && args.import.is_empty() && args.load_sample.is_empty() && args.open.is_none() && !args.demo {
        let last = ctl
            .borrow()
            .settings
            .prefs
            .general
            .load_last_session
            .then(|| ctl.borrow().settings.prefs.recent_projects.first().cloned())
            .flatten();
        if let Some(dir) = last {
            ctl.borrow_mut().open_recent(0);
            eprintln!("startup: reopened {dir}");
        }
    }
    if !args.import.is_empty() {
        ctl.borrow_mut().import_files(args.import.clone(), ImportTarget::Selected, None);
    }
    // Dialog states (reference-export, reference-unsaved, ...): an 8 s sine clip
    // at bar 3 of the Audio track (the export covers bars 1–6), then the dialog.
    let app_menu_timer = slint::Timer::default();
    app_menu_timer.start(slint::TimerMode::Repeated, Duration::from_millis(16), appmenu::adopt_items);
    slint::Timer::single_shot(Duration::ZERO, appmenu::set_dock_icon);
    let dialog_timer = slint::Timer::default();
    // Updates (updates.rs): a real run checks once at launch, in the background and quietly.
    // Self-tests and review states never use the network: their checks answer at once.
    {
        let mut c = ctl.borrow_mut();
        if use_prefs {
            c.updates.saved_path = updates::saved_path();
        } else {
            let latest = if args.update_review {
                updates::sample_release()
            } else {
                updates::Release { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() }
            };
            c.updates.check_override = Some(Ok(Some(latest)));
        }
        c.updates_check(false);
    }
    if args.dialog_state > 0 {
        let dir = std::env::temp_dir().join(format!("dstudio-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("sine-a220-steady.wav");
        let samples: Vec<f32> = (0..8 * 44_100).map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * 0.5).collect();
        wavgen::write_wav(&path, 44_100, 1, &samples)?;
        ctl.borrow_mut().import_files(vec![path], ImportTarget::Selected, Some(8 * dstudio_core::PPQ));
        let ctl = ctl.clone();
        let state = args.dialog_state;
        dialog_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            let imported = c.project().tracks.iter().any(|t| !t.clips.is_empty());
            if imported && !c.modal_open() {
                if state == 6 {
                    c.menu_action("options.check_updates");
                } else if state == 7 {
                    let tracks: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
                    for t in tracks {
                        c.toggle_solo(t);
                    }
                    c.undo();
                    c.menu_action("edit.undo_history");
                } else if state != 2 {
                    c.export_open();
                    if (3..=5).contains(&state) || state == 11 {
                        c.export_pick_recipe(if state == 4 || state == 3 { 1 } else { 2 });
                    }
                    if state == 11 {
                        c.export_pick_fx(1);
                        c.export_toggle_fx_menu();
                    }
                    if state == 4 {
                        c.export_toggle_tracks_menu();
                    }
                    if state == 8 {
                        c.export_set_rate(false);
                    }
                    if state == 10 {
                        c.export_set_mp3(true);
                    }
                    if state == 9 {
                        let tpb = c.project().ticks_per_bar();
                        let _ = c.doc.execute(
                            dstudio_core::Command::SetLoop { enabled: true, start: 2 * tpb, end: 4 * tpb },
                            dstudio_core::Origin::User,
                        );
                        c.after_change();
                        c.export_pick_range(1);
                        c.export_toggle_range_menu();
                    }
                } else {
                    c.new_project_request();
                }
            }
        });
    }
    // reference-audio-clip: a 4-bar 220 Hz sine clip at bar 4 on the
    // Audio track, opened in the Clip tab once the import lands; playhead at bar 6.
    let audio_clip_timer = slint::Timer::default();
    if args.audio_clip_state {
        let dir = std::env::temp_dir().join(format!("dstudio-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("sine-a220-steady.wav");
        let hit = |i: usize| {
            if args.warp_state {
                (-((i % 22_050) as f32) / 900.0).exp() * (std::f32::consts::TAU * 90.0 * (i % 22_050) as f32 / 44_100.0).sin() * 0.6
            } else {
                0.0
            }
        };
        let samples: Vec<f32> = (0..8 * 44_100)
            .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * if args.warp_state { 0.15 } else { 0.5 } + hit(i))
            .collect();
        if args.stereo_state {
            let lr: Vec<f32> = samples.iter().enumerate().flat_map(|(i, &s)| [s, s - hit(i)]).collect();
            wavgen::write_wav(&path, 44_100, 2, &lr)?;
        } else {
            wavgen::write_wav(&path, 44_100, 1, &samples)?;
        }
        let mut c = ctl.borrow_mut();
        c.import_files(vec![path], ImportTarget::Selected, Some(12 * dstudio_core::PPQ));
        c.seek_beats(20.0);
        drop(c);
        let ctl = ctl.clone();
        let warp = args.warp_state;
        let reverse = args.reverse_state;
        let mut resample = args.resample_state;
        let looped = args.audio_loop_state;
        let mut loop_drag = args.audio_loop_drag;
        let mut menu = args.clip_menu.filter(|_| warp);
        let mut edit = args.ac_edit.filter(|_| warp);
        let mut warp_hover = args.warp_hover;
        let mut warp_off = args.warp_off;
        // Warps the clip once (review-warp-off switches it off again afterwards).
        let mut warped = false;
        // Selects the clip once, after the import lands; later tab changes are the user's.
        let done = std::cell::Cell::new(false);
        audio_clip_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            let clip = c.project().tracks.iter().flat_map(|t| t.clips.iter()).next().cloned();
            if clip.is_some() && !done.get() {
                c.select_clip(clip.as_ref().map(|cl| cl.id));
                c.set_bottom_tab(BottomTab::Clip);
                done.set(true);
            } else if resample && c.ac_clip().is_some() {
                resample = false;
                c.resample_open_clip();
            }
            if let Some(cl) = clip.filter(|cl| warp && !warped && !cl.warp.enabled) {
                warped = true;
                let mut w = dstudio_core::ClipWarp {
                    enabled: true,
                    mode: dstudio_core::WarpMode::Drums,
                    speed: 1.5,
                    original_bpm: 120.0,
                    reverse,
                    transpose: 3,
                    ..Default::default()
                };
                w.set_marker(0, 0.0);
                w.set_marker(4 * 44_100, 9.0);
                c.execute(dstudio_core::Command::SetClipWarp { clip: cl.id, warp: w, label: "Set clip speed".into() });
            }
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled) && std::mem::take(&mut warp_hover) {
                // REVIEW STATE: the pointer rests on the second warp marker.
                c.pr.ac_hover = Some(4 * 44_100);
            }
            if let Some(cl) = c.ac_clip().filter(|cl| cl.warp.enabled).cloned()
                && std::mem::take(&mut warp_off)
            {
                let warp = dstudio_core::ClipWarp { enabled: false, ..cl.warp.clone() };
                c.execute(dstudio_core::Command::SetClipWarp { clip: cl.id, warp, label: "Set clip warp mode".into() });
            }
            if let Some(cl) = c.ac_clip().filter(|cl| looped && cl.warp.enabled && cl.clip_loop.is_none()).cloned() {
                let content = c.project().content_length_ticks(&cl);
                let l = dstudio_core::model::AudioLoop { on: true, start: content / 4, end: content / 2, length: 2 * content };
                c.execute(dstudio_core::Command::SetClipLoop { clip: cl.id, clip_loop: Some(l) });
            }
            if let Some(l) = c.ac_clip().and_then(|cl| cl.clip_loop).filter(|_| loop_drag) {
                // REVIEW STATE: press the middle of the loop bar and drag it an eighth of the content later.
                loop_drag = false;
                let content = c.ac_clip().map_or(0, |cl| c.project().content_length_ticks(cl));
                let v = c.pr_view();
                let mid = (l.start + l.end) / 2;
                if c.pr_loop_press(&v, v.x_of(mid as f64 / dstudio_core::PPQ as f64), 20.5, mid) {
                    c.pr_loop_move(mid + content / 8);
                }
            }
            // review-warp + --clip-menu: open the dropdown once the warped clip is shown.
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled)
                && let Some(m) = menu.take()
            {
                c.clip_menu_open(m);
            }
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled)
                && let Some(f) = edit.take()
            {
                c.ac_edit_start(if f == 0 { warpedit::AcEdit::OriginalBpm } else { warpedit::AcEdit::Transpose });
            }
        });
    }

    // ---- job polling (imports finish on worker threads) ----
    let poll_timer = slint::Timer::default();
    {
        let ctl = ctl.clone();
        let aw = app.as_weak();
        poll_timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            c.poll_test_tone();
            c.midi_tick();
            c.voice_tick();
            c.device_poll();
            c.auto_poll();
            if !c.pr.preview_offs.is_empty() {
                c.pr_retry_note_offs();
            }
            c.pr_preview_tick();
            if c.pending_jobs > 0 || c.mcp.server.is_some() {
                c.poll_jobs();
                if let Some(a) = aw.upgrade() {
                    a.window().request_redraw();
                }
            }
            // Keep view models current outside the rendering notifier (see the `on!` macro).
            if c.ui_dirty
                && let Some(a) = aw.upgrade()
            {
                c.update_ui(&a);
            }
            drop(c);
            if let Some(a) = aw.upgrade() {
                let cur = LANE_CURSOR.with(|lc| lc.get());
                let s = a.global::<Studio>();
                if s.get_lane_cursor() != cur {
                    s.set_lane_cursor(cur);
                }
            }
        });
    }
    // Linux plugin windows: plugins there have no system event loop, so the
    // engine runs their X11 fds and timers from se_plugin_idle. While a
    // window is open, idle at ~60 Hz so their input and repaints keep up.
    #[cfg(target_os = "linux")]
    let _editor_timer = {
        let t = slint::Timer::default();
        let ctl = ctl.clone();
        t.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
            if let Ok(c) = ctl.try_borrow()
                && c.has_open_editors()
            {
                c.engine.plugin_idle();
            }
        });
        t
    };

    // ---- rendering notifier: the wgpu integration point (ADR 0001) ----
    let frame = Rc::new(RefCell::new(Frame {
        renderer: None,
        dl: gpu::DrawList::default(),
        pr_renderer: None,
        pr_dl: gpu::DrawList::default(),
        pr_visible: false,
        adapter,
        interval: Series::default(),
        ours: Series::default(),
        slint: Series::default(),
        last_before: None,
        slint_start: None,
        ready_frames: 0,
        setup_done: false,
        shot_taken: false,
        saved: false,
        tex: (0, 0),
        phase: 0,
        phase_from: 0,
        phases: Default::default(),
        bench: args.bench_clip_render.is_some(),
    }));
    let measure = args.demo || args.frame_stats || args.exit_after_frames.is_some();
    let bench_clip = args.bench_clip_render.map(|bounce| (bounce, clip_bench::setup(&mut ctl.borrow_mut())));
    let screenshot = args.screenshot.clone();
    let exit_after = args.exit_after_frames;
    let want_menu = args.clip_menu;
    let save_to = args.save_to.clone();
    {
        let aw = app.as_weak();
        let ctl = ctl.clone();
        let fr = frame.clone();
        let zm = zoom.clone();
        app.window().set_rendering_notifier(move |state, api| {
            let Some(app) = aw.upgrade() else { return };
            match state {
                slint::RenderingState::RenderingSetup => {
                    let r = gpu::with_wgpu(api, gpu::Renderer::new);
                    if r.is_none() {
                        eprintln!("RenderingSetup: unexpected graphics API (expected wgpu 30)");
                    }
                    let mut f = fr.borrow_mut();
                    f.pr_renderer = gpu::with_wgpu(api, gpu::Renderer::new);
                    f.renderer = r;
                }
                slint::RenderingState::BeforeRendering => {
                    // Interface zoom: re-apply when the window is new or changed display.
                    if zm.borrow().needs_sync(app.window().scale_factor()) {
                        zm.borrow_mut().pending = true;
                        let (aw, zm) = (app.as_weak(), zm.clone());
                        slint::Timer::single_shot(Duration::ZERO, move || {
                            if let Some(a) = aw.upgrade() {
                                zm.borrow_mut().sync(a.window());
                                window_buttons::place(a.window(), zm.borrow().percent);
                                a.window().request_redraw();
                            }
                        });
                    }
                    let t0 = Instant::now();
                    let Ok(mut c) = ctl.try_borrow_mut() else { return };
                    let mut f = fr.borrow_mut();
                    if let Some(last) = f.last_before
                        && f.ready_frames > 2
                    {
                        let ms = (t0 - last).as_secs_f64() * 1e3;
                        f.interval.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][0].0.push(ms);
                    }
                    f.last_before = Some(t0);
                    c.poll_jobs();
                    if c.pending_jobs == 0 && CLIP_MENU_AUDIO.load(std::sync::atomic::Ordering::Relaxed) {
                        let found = c
                            .project()
                            .tracks
                            .iter()
                            .find_map(|t| t.clips.first().map(|k| (k.id, k.start, c.project().clip_length_ticks(k))));
                        if let Some((id, start, len)) = found {
                            CLIP_MENU_AUDIO.store(false, std::sync::atomic::Ordering::Relaxed);
                            c.seek_beats((start + len / 2) as f64 / dstudio_core::PPQ as f64);
                            c.open_clip_menu(id, 700.0, 215.0, (10_000.0, 10_000.0));
                            if CLIP_MENU_BOUNCE.load(std::sync::atomic::Ordering::Relaxed) {
                                c.menu.sub_open = true;
                                c.menu.sub_for = Some(controller::MenuAction::Bounce);
                            }
                        }
                    }
                    if c.pending_jobs == 0 && CLIP_FADES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
                        let found =
                            c.project().tracks.iter().find_map(|t| t.clips.first().map(|k| (t.id, k.id, c.project().clip_length_ticks(k))));
                        if let Some((track, id, len)) = found {
                            CLIP_FADES_REVIEW.store(false, std::sync::atomic::Ordering::Relaxed);
                            let fades = dstudio_core::ClipFades { fade_in: len / 5, fade_out: len / 3 };
                            c.execute(dstudio_core::Command::SetClipFades { clip: id, fades });
                            c.select_track(track);
                            c.select_clip(Some(id));
                            c.view.px_per_beat = 48.0;
                        }
                    }
                    if c.pending_jobs == 0 && CLIP_TAKES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
                        let found = c.project().tracks.iter().find_map(|t| t.clips.first().map(|k| (t.id, k.clone())));
                        if let Some((track, k)) = found {
                            CLIP_TAKES_REVIEW.store(false, std::sync::atomic::Ordering::Relaxed);
                            // As a looped recording leaves it: the loop, playing the last pass.
                            let clip = dstudio_core::Clip {
                                source_offset: 192_000,
                                source_length: 96_000,
                                takes: vec![-192_000, -96_000, 0],
                                ..k.clone()
                            };
                            let (start, end) = (4 * dstudio_core::PPQ, 8 * dstudio_core::PPQ);
                            c.execute(dstudio_core::Command::Batch {
                                label: "Record".into(),
                                commands: vec![
                                    dstudio_core::Command::RemoveClip { clip: k.id },
                                    dstudio_core::Command::AddClip { track, clip },
                                    dstudio_core::Command::SetLoop { enabled: true, start, end },
                                ],
                            });
                            c.select_track(track);
                            c.view.px_per_beat = 60.0;
                            c.open_clip_menu(k.id, 700.0, 215.0, (10_000.0, 10_000.0));
                            c.menu.sub_open = true;
                            c.menu.sub_for = Some(controller::MenuAction::Takes);
                        }
                    }
                    c.lanes_size = (app.get_lanes_width(), app.get_lanes_height());
                    let zf = ZOOM_FIT_REVIEW.load(std::sync::atomic::Ordering::Relaxed);
                    if zf > 3 {
                        // Fit once the panels have settled (selecting a track opens its devices).
                        ZOOM_FIT_REVIEW.store(zf - 1, std::sync::atomic::Ordering::Relaxed);
                        app.window().request_redraw();
                    } else if zf == 3 {
                        ZOOM_FIT_REVIEW.store(0, std::sync::atomic::Ordering::Relaxed);
                        c.zoom_to_fit_width();
                        c.zoom_to_fit_height();
                    } else if zf > 0 {
                        ZOOM_FIT_REVIEW.store(if zf == 1 { 8 } else { 0 }, std::sync::atomic::Ordering::Relaxed);
                        // Two instrument rows with parts out to bar 17 (run once the lanes have their size).
                        c.add_instrument_track();
                        c.add_instrument_track();
                        let ids: Vec<_> = c
                            .project()
                            .tracks
                            .iter()
                            .filter(|t| t.kind == dstudio_core::TrackKind::Instrument)
                            .map(|t| (t.id, t.kind))
                            .collect();
                        let bar = 4 * dstudio_core::PPQ;
                        for (k, (track, _)) in ids.iter().enumerate() {
                            for (start, len) in [(k as i64 * 2 * bar, 4 * bar), ((8 + k as i64 * 3) * bar, 6 * bar)] {
                                let mut clip = dstudio_core::MidiClip::empty(start, len);
                                clip.name = format!("Part {}", start / bar + 1);
                                c.execute(dstudio_core::Command::AddMidiClip { track: *track, clip });
                            }
                        }
                        c.view.px_per_beat = 90.0;
                        c.view.start_beats = 0.0;
                        c.rebuild_vis();
                    }
                    c.update_ui(&app);
                    c.rebuild_vis();
                    let scale = app.window().scale_factor();
                    let size = ((c.lanes_size.0 * scale).round() as u32, (c.lanes_size.1 * scale).round() as u32);
                    let f = &mut *f;
                    if let Some(r) = f.renderer.as_mut() {
                        r.ensure_target(size);
                        f.tex = r.target_size();
                        r.sync_peaks(c.peaks.generation, &c.peaks.data);
                        let auto = c.auto_scene(scale);
                        let mut sc = c.scene(scale);
                        sc.auto = auto.as_ref();
                        timeline::build(&mut f.dl, &sc);
                        if let Some(tex) = r.render(&f.dl) {
                            match gpu::to_slint_image(tex) {
                                Ok(img) => app.global::<Studio>().set_timeline_image(img),
                                Err(e) => eprintln!("timeline texture import failed: {e}"),
                            }
                        }
                    }
                    // Clip editor texture (only while a MIDI or audio clip is open in the Clip tab).
                    let pr_vis = c.clip_editor_visible();
                    if pr_vis {
                        // The step sequencer draws in Slint; the texture keeps its size for the piano roll tab.
                        let win = app.window().size();
                        let size = ((win.width as f32 / scale) - 10.0 - pianoroll::PANEL_ORIGIN.0 - 0.5, c.pr_panel_h());
                        if c.pr.size != size {
                            c.pr.size = size;
                            c.ui_dirty = true;
                        }
                        let notes = c.pr_notes();
                        if let (false, Some(r), Some(sc)) = (c.seq_visible(), f.pr_renderer.as_mut(), c.pr_scene(scale, &notes)) {
                            let phys = ((size.0 * scale).round() as u32, (size.1 * scale).round() as u32);
                            r.ensure_target(phys);
                            r.sync_peaks(c.peaks.generation, &c.peaks.data);
                            pianoroll::build(&mut f.pr_dl, &sc);
                            if let Some(tex) = r.render(&f.pr_dl) {
                                match gpu::to_slint_image(tex) {
                                    Ok(img) => app.global::<Studio>().set_pr_image(img),
                                    Err(e) => eprintln!("piano roll texture import failed: {e}"),
                                }
                            }
                        }
                    }
                    f.pr_visible = pr_vis;
                    let t1 = Instant::now();
                    if f.ready_frames > 2 {
                        let ms = (t1 - t0).as_secs_f64() * 1e3;
                        f.ours.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][1].0.push(ms);
                    }
                    f.slint_start = Some(t1);
                }
                slint::RenderingState::AfterRendering => {
                    let now = Instant::now();
                    let mut f = fr.borrow_mut();
                    if let Some(r) = f.renderer.as_mut() {
                        r.end_frame();
                    }
                    if let Some(t) = f.slint_start.take()
                        && f.ready_frames > 2
                    {
                        let ms = (now - t).as_secs_f64() * 1e3;
                        f.slint.0.push(ms);
                        let ph = f.phase;
                        f.phases[ph][2].0.push(ms);
                    }
                    let (animating, ready) = match ctl.try_borrow() {
                        Ok(c) => (
                            c.pending_jobs > 0
                                || c.engine.transport().playing
                                || c.files.audition.animating
                                || !c.assistant.highlights.is_empty()
                                || c.rec.recording
                                || c.devmm_animating(),
                            c.pending_jobs == 0 && want_menu.is_none_or(|m| c.pr.menu == m),
                        ),
                        Err(_) => (true, false),
                    };
                    if ready {
                        f.setup_done = true;
                    }
                    if f.setup_done {
                        f.ready_frames += 1;
                    }
                    if let Some((bounce, clip)) = bench_clip
                        && f.setup_done
                    {
                        if f.phase == 0 && f.ready_frames >= clip_bench::WARMUP_FRAMES {
                            f.phase = 1;
                            f.phase_from = f.ready_frames;
                            if bounce && let Ok(mut c) = ctl.try_borrow_mut() {
                                c.bounce_clip(clip);
                            }
                        } else if f.phase == 1 {
                            let busy = ctl.try_borrow().map(|c| c.clip_render.busy() || c.pending_jobs > 0).unwrap_or(true);
                            if (bounce && !busy && f.ready_frames > f.phase_from + 1)
                                || (!bounce && f.ready_frames >= f.phase_from + clip_bench::IDLE_WINDOW)
                            {
                                f.phase = 2;
                            }
                        }
                    }
                    if f.setup_done
                        && !f.saved
                        && let Some(dir) = &save_to
                    {
                        f.saved = true;
                        if let Ok(mut c) = ctl.try_borrow_mut() {
                            c.save_to(dir);
                        }
                    }
                    if let Some(n) = exit_after
                        && f.ready_frames >= n
                        && !f.shot_taken
                    {
                        f.shot_taken = true;
                        let aw2 = app.as_weak();
                        let shot = screenshot.clone();
                        let report = stats_json(&f, &app);
                        // take_snapshot is not re-entrant inside the notifier: defer to the event loop.
                        slint::Timer::single_shot(Duration::from_millis(0), move || {
                            if let (Some(a), Some(path)) = (aw2.upgrade(), shot) {
                                save_snapshot(&a, &path);
                            }
                            println!("{report}");
                            let _ = slint::quit_event_loop();
                        });
                    }
                    drop(f);
                    if animating || measure {
                        app.window().request_redraw();
                    }
                }
                slint::RenderingState::RenderingTeardown => {
                    let mut f = fr.borrow_mut();
                    f.renderer = None;
                    f.pr_renderer = None;
                }
                _ => {}
            }
        })?;
    }

    if args.self_test {
        selftest::start(&app, ctl.clone(), args.self_test_part);
    }
    // Fallback for --screenshot when the window never presents frames (occluded window
    // or locked screen: macOS stops redraws). `take_snapshot()` renders offscreen and
    // runs the rendering notifier, so the wgpu timeline is included. A few warm-up
    // renders let models/text layout settle before the saved one.
    if let Some(path) = args.screenshot.clone() {
        let aw = app.as_weak();
        let fr = frame.clone();
        let ctl2 = ctl.clone();
        let zm = zoom.clone();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            if fr.borrow().shot_taken {
                return;
            }
            let Some(a) = aw.upgrade() else { return };
            if ctl2.try_borrow().map(|c| c.pending_jobs > 0).unwrap_or(true) {
                eprintln!("screenshot: jobs still pending at the offscreen fallback");
            }
            eprintln!("screenshot: no frames presented (occluded/locked?), rendering offscreen");
            fr.borrow_mut().shot_taken = true;
            // No frame ran, so the zoom was never applied: apply it before the snapshot.
            zm.borrow_mut().sync(a.window());
            for _ in 0..3 {
                let _ = a.window().take_snapshot();
            }
            save_snapshot(&a, &path);
            let _ = slint::quit_event_loop();
        });
    }
    if args.render_bench > 0 {
        let aw = app.as_weak();
        let zm = zoom.clone();
        let n = args.render_bench as usize;
        let drag = args.drag_bench.clone();
        let dc = ctl.clone();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            let Some(a) = aw.upgrade() else { return };
            zm.borrow_mut().sync(a.window());
            let mut ms = Vec::with_capacity(n);
            let mut ui_ms = 0.0;
            let track = dc.borrow().project().tracks[0].id.0 as i32;
            match drag.as_deref() {
                Some("track") => dc.borrow_mut().track_resize_drag(track, 0, 200.0),
                Some("bottom") => dc.borrow_mut().bottom_resize(0, 500.0),
                _ => {}
            }
            for i in 0..n + 5 {
                let t = Instant::now();
                let dy = (i % 40) as f32 * 2.0;
                match drag.as_deref() {
                    Some("track") => dc.borrow_mut().track_resize_drag(track, 1, 200.0 + dy),
                    Some("bottom") => dc.borrow_mut().bottom_resize(1, 500.0 - dy),
                    Some(m @ ("devmm" | "devmm-still")) if i % 24 == 0 => dc.borrow_mut().devmm_bench_toggle(m == "devmm-still"),
                    _ => {}
                }
                if drag.is_some() {
                    let t_ui = Instant::now();
                    dc.borrow_mut().update_ui(&a);
                    if i >= 5 {
                        ui_ms += t_ui.elapsed().as_secs_f64() * 1e3;
                    }
                }
                if let Err(e) = a.window().take_snapshot() {
                    eprintln!("--render-bench: snapshot failed: {e}");
                    std::process::exit(1);
                }
                if i >= 5 {
                    ms.push(t.elapsed().as_secs_f64() * 1e3);
                }
            }
            ms.sort_by(f64::total_cmp);
            let mean = ms.iter().sum::<f64>() / n as f64;
            let median = if n.is_multiple_of(2) { (ms[n / 2 - 1] + ms[n / 2]) / 2.0 } else { ms[n / 2] };
            println!(
                "{{\"renders\":{n},\"mean_ms\":{mean:.3},\"median_ms\":{median:.3},\"p95_ms\":{:.3},\"update_ui_mean_ms\":{:.3}}}",
                ms[(n * 95 / 100).min(n - 1)],
                ui_ms / n as f64
            );
            let _ = slint::quit_event_loop();
        });
    }
    // The OS window is 1440×820 pt; interface zoom then sets how much
    // of the (85 %-unit) layout fits in it, see `zoom.rs`.
    app.window().set_size(slint::LogicalSize::new(args.window_width.unwrap_or(1440.0), args.window_height.unwrap_or(820.0)));
    app.run()?;
    // A normal quit: unsaved changes were saved or thrown away on purpose, so no backup stays.
    // A pass still recording (a quit that skipped the prompt) is stopped first, so its takes
    // are finished on disk.
    ctl.borrow_mut().land_takes();
    ctl.borrow_mut().autosave_finish();
    if args.frame_stats && exit_after.is_none() {
        println!("{}", stats_json(&frame.borrow(), &app));
    }
    let _ = engine.stop_device();
    Ok(())
}

thread_local! {
    static LANE_CURSOR: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// The per-phase statistics of --bench-clip-render, as a JSON member.
fn phases_json(f: &Frame) -> String {
    let one = |name: &str, p: &[Series; 3]| {
        format!(
            "\"{name}\":{{\"frames\":{},\"frame_interval_ms\":{},\"our_cpu_ms\":{},\"slint_render_cpu_ms\":{}}}",
            p[0].0.len(),
            p[0].summary(),
            p[1].summary(),
            p[2].summary()
        )
    };
    format!(",\"phases\":{{{},{},{}}}", one("before", &f.phases[0]), one("during", &f.phases[1]), one("after", &f.phases[2]))
}

fn stats_json(f: &Frame, app: &AppWindow) -> String {
    let w = app.window();
    let sz = w.size();
    let rc = f.renderer.as_ref().map(|r| r.last_counts).unwrap_or((0, 0, 0));
    format!(
        "{{\"adapter\":\"{}\",\"scale_factor\":{},\"window_physical\":[{},{}],\"timeline_tex\":[{},{}],\"instances\":{{\"base_rects\":{},\"waves\":{},\"over_rects\":{}}},\"frames\":{},\"frame_interval_ms\":{},\"our_cpu_ms\":{},\"slint_render_cpu_ms\":{},\"gpu_throttled_frames\":{},\"gpu_throttle_ms\":{:.1}{}}}",
        f.adapter,
        w.scale_factor(),
        sz.width,
        sz.height,
        f.tex.0,
        f.tex.1,
        rc.0,
        rc.1,
        rc.2,
        f.interval.0.len(),
        f.interval.summary(),
        f.ours.summary(),
        f.slint.summary(),
        f.renderer.as_ref().map(|r| r.throttled.0).unwrap_or(0),
        f.renderer.as_ref().map(|r| r.throttled.1.as_secs_f64() * 1e3).unwrap_or(0.0),
        if f.bench { phases_json(f) } else { String::new() }
    )
}

fn save_snapshot(app: &AppWindow, path: &std::path::Path) {
    match app.window().take_snapshot() {
        Ok(buf) => {
            let res = (|| -> Result<(), Box<dyn std::error::Error>> {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let f = std::fs::File::create(path)?;
                let mut enc = png::Encoder::new(std::io::BufWriter::new(f), buf.width(), buf.height());
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()?.write_image_data(buf.as_bytes())?;
                Ok(())
            })();
            match res {
                Ok(()) => eprintln!("screenshot: wrote {} ({}x{})", path.display(), buf.width(), buf.height()),
                Err(e) => eprintln!("screenshot: write failed: {e}"),
            }
        }
        Err(e) => eprintln!("screenshot: take_snapshot failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn option_characters_map_back_to_their_keys() {
        assert_eq!(super::option_base("µ"), Some("M"));
        assert_eq!(super::option_base("¢"), Some("4"));
        assert_eq!(super::option_base("m"), None);
    }

    #[test]
    fn app_keymap_adds_panel_toggles_without_conflicts() {
        let k = super::app_keymap();
        assert!(k.conflicts().is_empty(), "{:?}", k.conflicts());
        assert_eq!(k.chords_for("view.toggle_mixer").len(), 1);
        assert_eq!(k.chords_for("view.toggle_assistant").len(), 1);
        assert_eq!(k.chords_for("track.arm").len(), 1);
        assert_eq!(k.chords_for("track.monitor").len(), 1);
        assert_eq!(k.chords_for("track.rename").len(), 1);
        assert_eq!(k.chords_for("transport.record").len(), 1);
        assert_eq!(k.chords_for("app.settings").len(), 1);
    }

    #[test]
    fn piano_roll_keys_win_over_the_selected_clips() {
        use dstudio_core::keymap::{Chord, Context};
        let k = super::app_keymap();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let timeline = Context { track_selected: true, clips_selected: 1, midi_clip_selected: true, ..Default::default() };
        let editor = Context { midi_editor_focused: true, ..timeline };
        assert_eq!(k.resolve(&ch("shift+up"), &timeline), Some("clip.transpose_up"));
        assert_eq!(k.resolve(&ch("shift+up"), &editor), Some("midi.octave_up"));
        assert_eq!(k.resolve(&ch("primary+shift+down"), &timeline), Some("clip.octave_down"));
        assert_eq!(k.resolve(&ch("up"), &timeline), Some("track.select_prev"));
        assert_eq!(k.resolve(&ch("up"), &editor), Some("midi.transpose_up"));
        assert_eq!(k.resolve(&ch("q"), &timeline), Some("clip.quantize"));
        let header = Context { track_selected: true, track_header_selected: true, ..Default::default() };
        assert_eq!(k.resolve(&ch("primary+d"), &header), Some("track.duplicate"));
        assert_eq!(k.resolve(&ch("primary+d"), &timeline), Some("clip.duplicate"));
        assert_eq!(k.resolve(&ch("i"), &header), Some("track.monitor"));
        assert_eq!(k.resolve(&ch("primary+alt+m"), &Context::default()), Some("view.toggle_mixer"));
    }

    #[test]
    fn a_held_key_repeats_every_action_but_tap_tempo() {
        assert!(!super::repeats("transport.tap_tempo"));
        assert!(super::repeats("edit.undo"));
        assert!(super::repeats("timeline.zoom_in"));
    }
}
