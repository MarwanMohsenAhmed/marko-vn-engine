//! `vn-player` — Shared headless playback session, canonical `vn-ui` draw-list &
//! menu hit-test path, safe project/bundle asset loader, and deterministic Rhai host
//! bridge used by both standalone `vn-app` and `vn-editor-core`.
//!
//! This crate enforces the Godot/Unity-style architectural boundary:
//! `vn-app` depends on `vn-player` (and never on `vn-editor-core` or `vn-editor-app`),
//! while `vn-editor-core` also consumes `vn-player` so editor Play Mode preview and
//! standalone playback execute the exact same runtime, Rhai, and UI draw paths.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod audio_assets;
pub mod play_session;
pub mod rhai_host;

pub use crate::audio_assets::load_safe_audio_asset_map;
pub use crate::play_session::{PlayError, PlaySession};
pub use crate::rhai_host::{
    apply_script_mutations_transactional, build_script_snapshot, build_script_snapshot_with_sim,
    load_project_rhai_scripts, register_rhai_host, script_value_to_vn, ScriptLoadError,
    STD_RUN_RHAI,
};
