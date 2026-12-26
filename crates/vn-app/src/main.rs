//! `vn-app` — Standalone reference desktop game player (`P0.7`).
//!
//! Launches any Marko VN Engine project directory directly on `winit` + `vn-gpu`
//! (`wgpu 30`) + `vn-ui` + `vn-runtime` + `vn-i18n` with zero editor chrome.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use vn_audio::desktop::{AudioAssetLoader, FileAssetLoader, RodioBackend};
use vn_audio::{AudioError, AudioMixer};
use vn_editor_core::{load_project_rhai_scripts, PlaySession, Workspace};
use vn_gpu::GpuRenderer;
use vn_story::FrameKind;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

struct MappedAudio {
    by_id: BTreeMap<String, PathBuf>,
    files: FileAssetLoader,
}

impl AudioAssetLoader for MappedAudio {
    fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError> {
        if let Some(p) = self.by_id.get(track) {
            return std::fs::read(p).map_err(|e| AudioError::Backend {
                message: format!("audio read '{}': {e}", p.display()),
            });
        }
        self.files.load_bytes(track)
    }
}

struct PlayerApp {
    project_dir: PathBuf,
    locale_override: Option<String>,
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    session: Option<PlaySession>,
    audio: Option<AudioMixer<RodioBackend>>,
}

impl PlayerApp {
    fn new(project_dir: PathBuf, locale_override: Option<String>) -> Self {
        Self {
            project_dir,
            locale_override,
            window: None,
            renderer: None,
            session: None,
            audio: None,
        }
    }

    fn init_session(&mut self) -> Result<(), String> {
        let ws = Workspace::open(&self.project_dir).map_err(|e| e.to_string())?;
        let compiled = ws.compile().map_err(|e| e.to_string())?;
        let locale = self
            .locale_override
            .clone()
            .unwrap_or_else(|| ws.summary().default_locale.clone());
        let scripts = load_project_rhai_scripts(&self.project_dir).map_err(|e| e.to_string())?;
        let mut session = PlaySession::from_compiled_with_scripts(
            &compiled,
            ws.i18n().to_localizer(),
            &locale,
            1,
            scripts,
        )
        .map_err(|e| e.to_string())?;
        session.register_project_assets(&self.project_dir);

        // Best-effort live desktop audio playback (runs silently if no output device).
        let by_id = load_safe_audio_asset_map(&self.project_dir);
        if let Ok(backend) = RodioBackend::try_new(MappedAudio {
            by_id,
            files: FileAssetLoader::new(&self.project_dir),
        }) {
            let mut mixer = AudioMixer::new(backend);
            let _ = mixer.sync_from_stage_audio(
                session.engine().stage().audio(),
                session.engine().interner(),
            );
            self.audio = Some(mixer);
        }

        self.session = Some(session);
        Ok(())
    }

    fn advance(&mut self) {
        if let Some(session) = &mut self.session {
            let kind = session.engine().current_frame().map(|f| f.kind);
            let res = match kind {
                Some(FrameKind::Menu) => session.choose(0),
                _ => session.continue_step(),
            };
            if let Err(err) = res {
                eprintln!("vn-app step error: {err}");
            }
            if let Some(mixer) = &mut self.audio {
                let _ = mixer.sync_from_stage_audio(
                    session.engine().stage().audio(),
                    session.engine().interner(),
                );
            }
        }
    }

    fn render(&mut self) {
        let (Some(window), Some(renderer), Some(session)) =
            (&self.window, &mut self.renderer, &self.session)
        else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        for (asset_id, path) in session.active_image_assets() {
            if !renderer.has_image(&asset_id) {
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(decoded) = vn_media::decode_image(&asset_id, &bytes) {
                        renderer.ensure_image(&asset_id, &decoded);
                    }
                }
            }
        }
        let (clear, cmds) = session.render_draw_list(size.width as f32, size.height as f32);
        if let Err(err) = renderer.render_to_surface(&cmds, clear, size.width, size.height) {
            eprintln!("vn-app render error: {err}");
        }
    }
}

impl ApplicationHandler for PlayerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if let Err(err) = self.init_session() {
            eprintln!("vn-app failed to load project: {err}");
            event_loop.exit();
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Marko VN Player")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                let size = win.inner_size();
                match GpuRenderer::new_windowed(
                    Arc::clone(&win),
                    size.width.max(1),
                    size.height.max(1),
                ) {
                    Ok(r) => {
                        self.renderer = Some(r);
                        self.window = Some(win);
                        self.render();
                    }
                    Err(err) => {
                        eprintln!("vn-app GPU init failed: {err}");
                        event_loop.exit();
                    }
                }
            }
            Err(err) => {
                eprintln!("vn-app window init failed: {err}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(new_size.width.max(1), new_size.height.max(1));
                }
                self.render();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.advance();
                self.render();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Pressed,
                        logical_key,
                        ..
                    },
                ..
            } => match logical_key {
                Key::Named(NamedKey::Space | NamedKey::Enter) => {
                    self.advance();
                    self.render();
                }
                Key::Named(NamedKey::Backspace) => {
                    if let Some(session) = &mut self.session {
                        let _ = session.undo();
                    }
                    self.render();
                }
                Key::Named(NamedKey::Escape) => event_loop.exit(),
                _ => {}
            },
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let project_dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("examples/last-night-cafe-slice"));
    let locale_override = args.next();

    let event_loop = match EventLoop::new() {
        Ok(ev) => ev,
        Err(err) => {
            eprintln!("vn-app event loop error: {err}");
            std::process::exit(1);
        }
    };
    let mut app = PlayerApp::new(project_dir, locale_override);
    if let Err(err) = event_loop.run_app(&mut app) {
        eprintln!("vn-app runtime error: {err}");
        std::process::exit(1);
    }
}

fn load_safe_audio_asset_map(project_root: &std::path::Path) -> BTreeMap<String, PathBuf> {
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
            std::env::temp_dir().join(format!("vn_app_symlink_assets_{}", std::process::id()));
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
