//! wav0 Studio application core.
//!
//! * [`model`]: the authoritative project data model (application thread only)
//! * [`command`]: validated, invertible, serialisable edit commands
//! * [`history`]: undo/redo document wrapper
//! * [`persist`]: versioned project files with external media references
//! * [`snapshot`]: derivation of immutable engine session descriptions
//! * [`tempo`]: the tempo map (tempo changes during a song) and every time conversion
//! * [`warp`]: audio clip warping (tempo following, speed, markers, transients)

pub mod assistant;
pub mod automation;
pub mod builtin;
pub mod chains;
pub mod command;
pub mod device;
pub mod effect_edit;
pub mod history;
pub mod import;
pub mod instrument;
pub mod key_change;
pub mod keymap;
pub mod library;
pub mod listen;
pub mod midi;
pub mod midi_record;
pub mod model;
pub mod modulation;
pub mod persist;
pub mod range;
pub mod render_plan;
pub mod scale;
pub mod section_follow;
pub mod shape;
pub mod smart_quantize;
pub mod smf;
pub mod snapshot;
pub mod steps;
pub mod tempo;
pub mod warp;

pub use automation::{AutoPoint, AutomationLane, AutomationTarget, SynthParam};
pub use command::{Command, EditError};
pub use device::{Device, DeviceId, DeviceSample, ModLink, ModParam, PluginFormat, PluginKind, PluginRef, Slice};
pub use history::{Document, Origin};
pub use instrument::SynthParams;
pub use midi::{MidiClip, Note};
pub use model::*;
pub use steps::{StepCell, StepLane, StepPattern, StepRate, StepRows};
pub use tempo::{TempoMap, TempoPoint};
pub use warp::{ClipWarp, Transient, WarpMarker, WarpMode};
