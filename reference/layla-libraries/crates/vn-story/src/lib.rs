//! vn-story — the story sub-engine of our own visual-novel engine
//! (architecture v2 stage 2, `docs/engine-architecture-v2.md`).
//!
//! Knows: scene programs as plain data ([`program`]: say/menu/
//! jump/call/set/scene/show/hide/audio instructions, stage, the
//! descriptive [`Frame`] shells render), the script [`Vm`] (pc,
//! call stack, variables, named host effects via
//! [`HostHandler`], seen/history). Screen data lives in `vn-ui`
//! and audio cue data in `vn-media` (stage 3); the VM rests on
//! those descriptive types.
//!
//! Depends on `vn-core`/`vn-ui`/`vn-media`. It does not know any specific game,
//! any filesystem, or any rendering/audio hardware: shells render
//! a `Frame` and drain audio cues; vn-save serializes
//! [`VmSnapshot`].

pub mod program;
pub mod vm;

pub use program::{
    encode_cues, AudioAction, AudioChannel, AudioCue, Effect, Frame, FrameKind, Instruction,
    MenuOption, Program, Sprite, Stage,
};
pub use vn_ui::screen::{Rect, Screen, ScreenAction, ScreenView, Widget, WidgetView};
pub use vm::{
    HistoryEntry, HostAction, HostHandler, HostOutcome, Vm, VmSnapshot, DEFAULT_STEP_LIMIT,
    HISTORY_LIMIT, HOST_UNHANDLED,
};
