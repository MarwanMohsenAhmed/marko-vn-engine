//! Path-jailed project audio asset map loader shared by `vn-app` and `vn-editor-app`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Loads `<project_root>/assets/assets.json` into a deterministic `id -> canonical PathBuf`
/// map while rejecting symlinks or traversal paths escaping `project_root` or `assets/`.
#[must_use]
pub fn load_safe_audio_asset_map(project_root: &Path) -> BTreeMap<String, PathBuf> {
    let mut by_id = BTreeMap::new();
    let Ok(canon_project) = std::fs::canonicalize(project_root) else {
        return by_id;
    };
    let assets_dir = project_root.join("assets");
    let Ok(canon_assets) = std::fs::canonicalize(&assets_dir) else {
        return by_id;
    };
    if !canon_assets.starts_with(&canon_project) {
        return by_id;
    }
    let Ok(manifest_path) =
        vn_tools::resolve_safe_relative_path(project_root, "assets/assets.json")
    else {
        return by_id;
    };
    let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
        return by_id;
    };
    let Ok(json) = vn_tools::json::parse_json_str("assets/assets.json", &raw) else {
        return by_id;
    };
    if let Some(arr) = json
        .as_object()
        .and_then(|o| o.get("assets"))
        .and_then(|e| e.value.as_array())
    {
        for item in arr {
            if let Some(obj) = item.as_object() {
                if let (Some(id), Some(rel)) = (
                    obj.get("id").and_then(|e| e.value.as_str()),
                    obj.get("path").and_then(|e| e.value.as_str()),
                ) {
                    if let Ok(safe) = vn_tools::resolve_safe_relative_path(&canon_assets, rel) {
                        if safe.starts_with(&canon_project) {
                            by_id.insert(id.to_string(), safe);
                        }
                    }
                }
            }
        }
    }
    by_id
}

#[cfg(test)]
mod tests {
    use super::load_safe_audio_asset_map;

    #[cfg(unix)]
    #[test]
    fn audio_asset_map_rejects_symlinked_assets_root() {
        let base =
            std::env::temp_dir().join(format!("vn_player_symlink_assets_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let project = base.join("project");
        let outside = base.join("outside_assets");
        std::fs::create_dir_all(&project).expect("create project");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::fs::write(outside.join("bgm.ogg"), b"OggS").expect("write ogg");
        std::fs::write(
            outside.join("assets.json"),
            r#"{"assets":[{"id":"bgm","path":"bgm.ogg"}]}"#,
        )
        .expect("write outside assets.json");
        std::os::unix::fs::symlink(&outside, project.join("assets")).expect("symlink assets");

        let map = load_safe_audio_asset_map(&project);
        assert!(
            map.is_empty(),
            "symlinked assets/ outside project root must not register assets"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
