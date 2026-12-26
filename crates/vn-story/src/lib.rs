//! `vn-story` — Deterministic, pure visual-novel story virtual machine for the
//! Marko VN Engine.
//!
//! This crate depends only on `vn-core` and `vn-state` (plus `std`) and provides:
//! - [`program`]: Immutable, validated [`Program`] content with stable authoring-time
//!   node [`vn_core::Id`]s, parameterized [`LabelDef`] subroutines, canonical
//!   [`Program::content_hash`], static read/write variable analysis
//!   ([`Program::written_vars`], [`Program::read_vars`], [`Program::local_vars`], [`Program::referenced_vars`]),
//!   and reachability warnings ([`Program::validation_report`]).
//! - [`machine`]: Pure blocking-instruction [`StoryMachine`] operating over
//!   [`vn_state::GameState`] and [`vn_state::PersistentProfile`] with strict
//!   visible-option choice indexing, ordered effect execution, parameterized
//!   call/return nesting with frame-scoped locals and optional stage preservation,
//!   first-match `Switch`, checked `AddVar`, blocking `StartMinigame` requests,
//!   and deterministic step limits.
//! - [`snapshot`]: Plain-data [`StorySnapshot`] and [`CallFrame`] DTOs carrying
//!   `program`, `program_hash`, and `call_stack` with both strict
//!   ([`StorySnapshot::validate`]) and patch-tolerant
//!   ([`StorySnapshot::validate_compatible`]) validation.
//! - [`error`]: Strongly typed [`ProgramError`] and [`StoryError`] enums without
//!   stringly-typed error payloads.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
pub mod machine;
pub mod program;
pub mod snapshot;

pub use crate::error::{ProgramError, StoryError};
pub use crate::machine::{
    Frame, FrameKind, FrameOption, HostCommand, Input, StepOutcome, StoryMachine,
    DEFAULT_MAX_CALL_DEPTH, DEFAULT_STEP_LIMIT,
};
pub use crate::program::{
    Cue, Effect, Instruction, LabelDef, MenuOption, Node, Program, ProgramBuilder, SwitchCase,
    ValidationReport,
};
pub use crate::snapshot::{CallFrame, StorySnapshot};
