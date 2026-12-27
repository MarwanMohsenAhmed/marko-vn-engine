//! `vn-app` — Standalone reference desktop game player (`P0.7` / Phase C).
//!
//! Launches any Marko VN Engine source project directory (`project.json`) or exported
//! build folder (`.vnbundle` + `.vnpak`) directly on `winit` + `vn-gpu` (`wgpu 30`) +
//! `vn-ui` + `vn-player` with zero editor dependency.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vn_audio::desktop::{AudioAssetLoader, FileAssetLoader, RodioBackend};
use vn_audio::{AudioError, AudioMixer};
use vn_gpu::GpuRenderer;
use vn_player::{load_safe_audio_asset_map, PlaySession};
use vn_story::FrameKind;
use vn_ui::UiState;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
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
    cursor_pos: Option<(f32, f32)>,
    hovered_choice: Option<usize>,
    focused_choice: usize,
    last_tick: Instant,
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
            cursor_pos: None,
            hovered_choice: None,
            focused_choice: 0,
            last_tick: Instant::now(),
        }
    }

    fn init_session(&mut self) -> Result<(), String> {
        let session = PlaySession::open_project_or_bundle(
            &self.project_dir,
            self.locale_override.as_deref(),
            1,
        )
        .map_err(|e| e.to_string())?;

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
        self.focused_choice = 0;
        self.hovered_choice = None;
        Ok(())
    }

    fn sync_audio(&mut self) {
        if let (Some(session), Some(mixer)) = (&self.session, &mut self.audio) {
            let _ = mixer.sync_from_stage_audio(
                session.engine().stage().audio(),
                session.engine().interner(),
            );
        }
    }

    fn choose_index(&mut self, index: usize) {
        let Some(session) = &mut self.session else {
            return;
        };
        if index >= session.menu_option_count() {
            return;
        }
        if let Err(err) = session.choose(index) {
            eprintln!("vn-app choose({index}) error: {err}");
        }
        self.focused_choice = 0;
        self.hovered_choice = None;
        self.sync_audio();
    }

    fn advance_non_menu(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        if session.engine().current_frame().map(|f| f.kind) == Some(FrameKind::Menu) {
            return;
        }
        match session.advance_or_complete() {
            Ok(true) => {
                self.focused_choice = 0;
                self.hovered_choice = None;
                self.sync_audio();
            }
            Ok(false) => {}
            Err(err) => eprintln!("vn-app step error: {err}"),
        }
    }

    fn handle_left_click(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if session.engine().current_frame().map(|f| f.kind) == Some(FrameKind::Menu) {
            let hit = self.window.as_ref().and_then(|win| {
                let size = win.inner_size();
                let scale = win.scale_factor() as f32;
                let (cx, cy) = self.cursor_pos?;
                session.hit_test_menu_choice_scaled(
                    cx,
                    cy,
                    size.width as f32,
                    size.height as f32,
                    scale,
                )
            });
            if let Some(idx) = hit {
                self.choose_index(idx);
            }
        } else {
            self.advance_non_menu();
        }
    }

    fn handle_confirm_key(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let count = session.menu_option_count();
        if count > 0 {
            let idx = self.focused_choice.min(count - 1);
            self.choose_index(idx);
        } else {
            self.advance_non_menu();
        }
    }

    fn move_menu_focus(&mut self, delta: isize) {
        let Some(session) = &self.session else {
            return;
        };
        let count = session.menu_option_count();
        if count == 0 {
            return;
        }
        let next = (self.focused_choice as isize + delta).rem_euclid(count as isize) as usize;
        self.focused_choice = next;
    }

    fn current_ui_state(&self) -> UiState {
        let mut state = UiState::default();
        if let Some(session) = &self.session {
            let count = session.menu_option_count();
            if count > 0 {
                let focus_idx = self.focused_choice.min(count - 1);
                state.focused = Some(format!("opt_{focus_idx}"));
                if let Some(hov) = self.hovered_choice.filter(|&i| i < count) {
                    state.hovered = Some(format!("opt_{hov}"));
                }
            }
        }
        state
    }

    fn render(&mut self) {
        let ui_state = self.current_ui_state();
        let (Some(window), Some(renderer), Some(session)) =
            (&self.window, &mut self.renderer, &self.session)
        else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        for asset_id in session.active_image_asset_ids() {
            if !renderer.has_image(&asset_id) {
                if let Some(bytes) = session.read_asset_bytes(&asset_id) {
                    if let Ok(decoded) = vn_media::decode_image(&asset_id, &bytes) {
                        renderer.ensure_image(&asset_id, &decoded);
                    }
                }
            }
        }
        let scale = window.scale_factor() as f32;
        let measurer = renderer.text_measurer();
        let (clear, cmds) = session.render_draw_list_scaled(
            size.width as f32,
            size.height as f32,
            scale,
            &ui_state,
            Some(&measurer),
        );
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
            WindowEvent::CursorMoved { position, .. } => {
                let cx = position.x as f32;
                let cy = position.y as f32;
                self.cursor_pos = Some((cx, cy));
                let next_hover = match (&self.window, &self.session) {
                    (Some(win), Some(session)) => {
                        let size = win.inner_size();
                        let scale = win.scale_factor() as f32;
                        session.hit_test_menu_choice_scaled(
                            cx,
                            cy,
                            size.width as f32,
                            size.height as f32,
                            scale,
                        )
                    }
                    _ => None,
                };
                if next_hover != self.hovered_choice {
                    self.hovered_choice = next_hover;
                    if let Some(idx) = next_hover {
                        self.focused_choice = idx;
                    }
                    self.render();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.handle_left_click();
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
                    self.handle_confirm_key();
                    self.render();
                }
                Key::Named(NamedKey::ArrowUp) => {
                    self.move_menu_focus(-1);
                    self.render();
                }
                Key::Named(NamedKey::ArrowDown) => {
                    self.move_menu_focus(1);
                    self.render();
                }
                Key::Character(ref s) if s.len() == 1 => {
                    let b = s.as_bytes()[0];
                    if (b'1'..=b'9').contains(&b) {
                        let idx = usize::from(b - b'1');
                        self.choose_index(idx);
                        self.render();
                    }
                }
                Key::Named(NamedKey::Backspace) => {
                    if let Some(session) = &mut self.session {
                        let _ = session.undo();
                    }
                    self.focused_choice = 0;
                    self.hovered_choice = None;
                    self.sync_audio();
                    self.render();
                }
                Key::Named(NamedKey::Escape) => event_loop.exit(),
                _ => {}
            },
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        let mut animating = false;
        let mut changed = false;
        if let Some(session) = &mut self.session {
            changed = session.tick_typewriter(dt);
            animating = !session.is_reveal_complete();
        }
        if changed {
            if let Some(win) = &self.window {
                win.request_redraw();
            }
        }
        if animating {
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(16)));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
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
