//! Re-exports the canonical deterministic `std.run_rhai` host bridge from [`vn_player`]
//! and adapts [`vn_player::load_project_rhai_scripts`] into [`EditorError`].

use std::collections::BTreeMap;
use std::path::Path;

pub use vn_player::{
    apply_script_mutations_transactional, build_script_snapshot, build_script_snapshot_with_sim,
    register_rhai_host, script_value_to_vn, STD_RUN_RHAI,
};

use crate::workspace::EditorError;

/// Safely loads all `scripts/*.rhai` files from `project_root` into a deterministic map
/// keyed by file stem, mapping path-jail or filesystem errors into [`EditorError::Io`].
pub fn load_project_rhai_scripts(
    project_root: &Path,
) -> Result<BTreeMap<String, String>, EditorError> {
    vn_player::load_project_rhai_scripts(project_root).map_err(|e| EditorError::Io {
        path: e.path,
        message: e.message,
    })
}
