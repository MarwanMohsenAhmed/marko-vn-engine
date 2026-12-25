//! vn-save — the save sub-engine of our own visual-novel engine
//! (architecture v2 stage 2, `docs/engine-architecture-v2.md`).
//!
//! Two lifetimes, kept apart ([`profile`]):
//! - **Run** ([`save`]): one playthrough slot — versioned JSON of
//!   the full VM snapshot (pc, call stack, typed variables, stage,
//!   audio, history, seen), via the [`RunSave`] trait on
//!   `vn_story::Vm`. Old saves keep loading: missing fields derive
//!   or default, unknown fields are ignored, a different major
//!   version is rejected until a migration exists.
//! - **Profile** ([`Profile`]): survives runs — [`Settings`]
//!   (language, volumes, text speed…) plus the cross-playthrough
//!   [`PersistentStore`] (achievements, `persistent.*` vars).
//!
//! [`store`] is the one file-persistence implementation: atomic
//! write (tmp + fsync + rename), `.bak` backup of the previous
//! payload, FNV-1a checksum envelope that pre-stage-2 plain saves
//! pass through unchanged.
//!
//! Depends on `vn-core` + `vn-story` only. Zero external crates:
//! JSON is the small integer-only parser in `json.rs`, shared by
//! slots, persistent store and settings.

mod json;
pub mod profile;
pub mod save;
pub mod settings;
pub mod store;

pub use profile::{Profile, PROFILE_VERSION};
pub use save::{PersistentStore, RunSave, PERSISTENT_VERSION, SAVE_VERSION};
pub use settings::{Settings, SETTINGS_VERSION};
