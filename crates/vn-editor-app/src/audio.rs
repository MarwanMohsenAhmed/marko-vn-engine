//! Desktop live audio playback & rollback-safe stage sync (`Sprint 2`).
//!
//! Wraps `vn_audio::AudioMixer<RodioBackend>` and fails gracefully on headless
//! machines without an audio output device.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use vn_audio::desktop::{AudioAssetLoader, FileAssetLoader, RodioBackend};
use vn_audio::{AudioChannel, AudioError, AudioMixer};
use vn_editor_core::PlaySession;

/// Asset loader resolving logical cue IDs (from `assets/assets.json`) OR relative paths.
struct MappedAudioLoader {
    by_id: BTreeMap<String, PathBuf>,
    files: FileAssetLoader,
}

impl AudioAssetLoader for MappedAudioLoader {
    fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError> {
        if let Some(full) = self.by_id.get(track) {
            return std::fs::read(full).map_err(|e| AudioError::Backend {
                message: format!("failed to read '{}': {e}", full.display()),
            });
        }
        self.files.load_bytes(track)
    }
}

/// Editor audio controller managing stage BGM/Ambience/Voice sync and asset previews.
#[derive(Default)]
pub struct EditorAudio {
    mixer: Option<AudioMixer<RodioBackend>>,
    muted: bool,
    last_preview: Option<String>,
    init_error: Option<String>,
}

impl EditorAudio {
    /// Opens a fresh `rodio` mixer rooted at `<project_root>/assets/`.
    pub fn open_for_project(&mut self, project_root: &Path) {
        let by_id = load_safe_audio_asset_map(project_root);
        let loader = MappedAudioLoader {
            by_id,
            files: FileAssetLoader::new(project_root),
        };
        match RodioBackend::try_new(loader) {
            Ok(backend) => {
                let mut mixer = AudioMixer::new(backend);
                let _ = mixer.set_master_mute(self.muted);
                self.mixer = Some(mixer);
                self.init_error = None;
                self.last_preview = None;
            }
            Err(e) => {
                self.mixer = None;
                self.init_error = Some(e.to_string());
            }
        }
    }

    /// Returns `true` when audio is muted or unavailable.
    #[must_use]
    pub const fn is_muted(&self) -> bool {
        self.muted
    }

    /// Returns the currently previewing relative path, if any.
    #[must_use]
    pub fn last_preview(&self) -> Option<&str> {
        self.last_preview.as_deref()
    }

    /// Toggles master mute.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(mixer) = &mut self.mixer {
            let _ = mixer.set_master_mute(muted);
        }
    }

    /// Synchronizes active BGM/Ambience/SFX/Voice channels with `session.engine().stage().audio()`.
    pub fn sync_stage(&mut self, session: &PlaySession) {
        if let Some(mixer) = &mut self.mixer {
            let _ = mixer.sync_from_stage_audio(
                session.engine().stage().audio(),
                session.engine().interner(),
            );
        }
    }

    /// Plays a one-shot preview of `rel_path` (e.g. `"assets/bgm_corniche.ogg"`) on SFX.
    pub fn preview_file(&mut self, rel_path: &str) -> Result<(), String> {
        let Some(mixer) = &mut self.mixer else {
            return Err(self
                .init_error
                .clone()
                .unwrap_or_else(|| "Audio device unavailable".to_string()));
        };
        mixer
            .play(AudioChannel::Sfx, rel_path, false, 0, 1.0)
            .map_err(|e| e.to_string())?;
        self.last_preview = Some(rel_path.to_string());
        Ok(())
    }

    /// Stops any active asset preview.
    pub fn stop_preview(&mut self) {
        if let Some(mixer) = &mut self.mixer {
            let _ = mixer.stop(AudioChannel::Sfx, 0);
        }
        self.last_preview = None;
    }

    /// Advances active crossfades & ducking smoothly.
    pub fn tick(&mut self, dt_ms: u32) {
        if let Some(mixer) = &mut self.mixer {
            let _ = mixer.tick(dt_ms);
        }
    }
}

fn load_safe_audio_asset_map(project_root: &Path) -> BTreeMap<String, PathBuf> {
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
    fn editor_audio_rejects_symlinked_assets_root() {
        let base = std::env::temp_dir().join(format!(
            "vn_editor_audio_symlink_assets_{}",
            std::process::id()
        ));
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
            "symlinked assets/ outside project root must not register editor audio assets"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
