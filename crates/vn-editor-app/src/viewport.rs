//! Live `vn-gpu` preview viewport rendering `vn_editor_core::PlaySession` frames
//! directly on `eframe`'s shared `wgpu::Device` (zero CPU readback) with dynamic
//! multilingual locale & RTL/LTR switching.

use std::time::Instant;

use egui::{ColorImage, TextureHandle, TextureId, TextureOptions, Ui, Vec2};
use vn_editor_core::PlaySession;
use vn_gpu::GpuRenderer;
use vn_i18n::Direction;
use vn_story::FrameKind;

struct SharedTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    egui_id: TextureId,
}

/// Manages the `vn-gpu` renderer and cached `egui` viewport texture.
///
/// Uses zero-copy `wgpu::Texture` sharing when `eframe`'s `wgpu_render_state` is
/// available, falling back cleanly to `render_to_rgba` otherwise.
pub struct ViewportState {
    render_state: Option<eframe::egui_wgpu::RenderState>,
    renderer: Option<GpuRenderer>,
    renderer_locale: String,
    renderer_error: Option<String>,
    shared: Option<SharedTarget>,
    fallback_tex: Option<TextureHandle>,
    dirty: bool,
    width: u32,
    height: u32,
    last_render_ms: f32,
    zero_copy: bool,
}

impl ViewportState {
    /// Creates a viewport state, enabling zero-copy `wgpu` sharing when `render_state` is `Some`.
    pub fn new(render_state: Option<eframe::egui_wgpu::RenderState>) -> Self {
        let zero_copy = render_state.is_some();
        Self {
            render_state,
            renderer: None,
            renderer_locale: String::new(),
            renderer_error: None,
            shared: None,
            fallback_tex: None,
            dirty: true,
            width: 960,
            height: 540,
            last_render_ms: 0.0,
            zero_copy,
        }
    }

    /// Marks the viewport texture as needing re-render on the next frame.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Last GPU render time in milliseconds.
    #[must_use]
    pub const fn last_render_ms(&self) -> f32 {
        self.last_render_ms
    }

    /// Whether zero-copy shared `wgpu::Device` rendering is active.
    #[must_use]
    pub const fn is_zero_copy(&self) -> bool {
        self.zero_copy
    }

    fn ensure_renderer(&mut self, locale: &str) {
        if (self.renderer.is_some() || self.renderer_error.is_some())
            && self.renderer_locale == locale
        {
            return;
        }
        self.renderer_locale = locale.to_string();

        if let Some(rs) = self.render_state.clone() {
            let format = wgpu::TextureFormat::Rgba8Unorm;
            match GpuRenderer::from_shared_device(
                rs.device.clone(),
                rs.queue.clone(),
                format,
                self.width,
                self.height,
                None,
                Some(locale),
            ) {
                Ok(r) => {
                    self.ensure_shared_target(&rs, format);
                    self.renderer = Some(r);
                    self.renderer_error = None;
                    self.zero_copy = true;
                    self.dirty = true;
                    return;
                }
                Err(err) => {
                    self.zero_copy = false;
                    self.renderer_error = Some(err.to_string());
                    self.renderer = None;
                    return;
                }
            }
        }

        self.zero_copy = false;
        match GpuRenderer::new_headless(self.width, self.height) {
            Ok(r) => {
                self.renderer = Some(r);
                self.renderer_error = None;
                self.dirty = true;
            }
            Err(err) => {
                self.renderer = None;
                self.renderer_error = Some(err.to_string());
            }
        }
    }

    fn ensure_shared_target(
        &mut self,
        rs: &eframe::egui_wgpu::RenderState,
        format: wgpu::TextureFormat,
    ) {
        if self.shared.is_some() {
            return;
        }
        let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vn_editor_viewport_tex"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let egui_id = rs.renderer.write().register_native_texture(
            &rs.device,
            &view,
            wgpu::FilterMode::Linear,
        );
        self.shared = Some(SharedTarget {
            _texture: texture,
            view,
            egui_id,
        });
    }

    /// Renders the live preview toolbar and viewport image.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        session: Option<&mut PlaySession>,
        locales: &[String],
        status_msg: &mut String,
    ) {
        let Some(session) = session else {
            ui.centered_and_justified(|ui| {
                ui.label("No active Play Session. Open a project and click Play.");
            });
            return;
        };

        // Advance shared PlaySession typewriter reveal clock on every preview frame.
        let dt = ui.input(|i| i.stable_dt);
        if session.tick_typewriter(dt) {
            self.dirty = true;
        }
        if !session.is_reveal_complete() {
            ui.ctx().request_repaint();
        }

        // Transport & multilingual preview bar.
        ui.horizontal_wrapped(|ui| {
            if ui.button("Continue").clicked() {
                match session.advance_or_complete() {
                    Ok(_) => self.dirty = true,
                    Err(e) => *status_msg = format!("Step error: {e}"),
                }
            }
            if ui
                .add_enabled(session.engine().can_undo(), egui::Button::new("Undo"))
                .clicked()
            {
                match session.undo() {
                    Ok(_) => self.dirty = true,
                    Err(e) => *status_msg = format!("Undo error: {e}"),
                }
            }
            if ui
                .add_enabled(session.engine().can_redo(), egui::Button::new("Redo"))
                .clicked()
            {
                match session.redo() {
                    Ok(_) => self.dirty = true,
                    Err(e) => *status_msg = format!("Redo error: {e}"),
                }
            }
            if ui.button("Restart").clicked() {
                match session.new_game(1) {
                    Ok(_) => self.dirty = true,
                    Err(e) => *status_msg = format!("Restart error: {e}"),
                }
            }
            if ui.button("Rollback Barrier").clicked() {
                session.rollback_barrier();
                *status_msg = "Rollback barrier applied (undo/redo cleared)".to_string();
            }

            ui.separator();
            ui.label("Locale:");
            let current = session.active_locale().code().to_string();
            let dir_badge = match session.direction() {
                Direction::Rtl => "RTL",
                Direction::Ltr => "LTR",
            };
            egui::ComboBox::from_id_salt("viewport_locale")
                .selected_text(format!("{current} ({dir_badge})"))
                .show_ui(ui, |ui| {
                    for loc in locales {
                        let d = match vn_i18n::Locale::new(loc).direction() {
                            Direction::Rtl => "RTL",
                            Direction::Ltr => "LTR",
                        };
                        if ui
                            .selectable_label(
                                loc.eq_ignore_ascii_case(&current),
                                format!("{loc} ({d})"),
                            )
                            .clicked()
                        {
                            session.set_locale(loc);
                            self.dirty = true;
                        }
                    }
                });

            ui.separator();
            ui.monospace(format!("hash: 0x{:016x}", session.engine().state_hash()));
        });

        // Show menu choice buttons when paused on a Menu frame.
        if let Some(frame) = session.engine().current_frame() {
            if frame.kind == FrameKind::Menu {
                ui.separator();
                let mut picked = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, opt) in frame.options.iter().enumerate() {
                        let label = session
                            .engine()
                            .interner()
                            .resolve(opt.label)
                            .map(|k| session.resolve_key(k))
                            .unwrap_or_else(|| format!("Option {i}"));
                        if ui.button(format!("[{i}] {label}")).clicked() {
                            picked = Some(i);
                        }
                    }
                });
                if let Some(idx) = picked {
                    match session.choose(idx) {
                        Ok(_) => self.dirty = true,
                        Err(e) => *status_msg = format!("Choice error: {e}"),
                    }
                }
            }
        }

        ui.separator();

        // Render via vn-gpu (zero-copy shared wgpu device when available).
        let active_loc = session.active_locale().code().to_string();
        self.ensure_renderer(&active_loc);

        if let Some(err) = &self.renderer_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 90, 90),
                format!("vn-gpu unavailable: {err}"),
            );
            return;
        }

        if self.dirty {
            if let Some(renderer) = &mut self.renderer {
                let start = Instant::now();
                // Sprint 1: Decode and upload any newly referenced scene/doll WebP/PNG assets.
                for (asset_id, path) in session.active_image_assets() {
                    if !renderer.has_image(&asset_id) {
                        if let Ok(bytes) = std::fs::read(&path) {
                            if let Ok(decoded) = vn_media::decode_image(&asset_id, &bytes) {
                                renderer.ensure_image(&asset_id, &decoded);
                            }
                        }
                    }
                }
                let preview_scale = (self.width as f32 / 1280.0).max(0.5);
                let (clear, cmds) = {
                    let measurer = renderer.text_measurer();
                    session.render_draw_list_scaled(
                        self.width as f32,
                        self.height as f32,
                        preview_scale,
                        &vn_ui::UiState::default(),
                        Some(&measurer),
                    )
                };

                if let (Some(_rs), Some(target)) = (&self.render_state, &self.shared) {
                    renderer.render_to_texture_view(
                        &target.view,
                        &cmds,
                        &[],
                        clear,
                        self.width,
                        self.height,
                    );
                    self.last_render_ms = start.elapsed().as_secs_f32() * 1000.0;
                    self.dirty = false;
                } else {
                    match renderer.render_to_rgba(&cmds, clear, self.width, self.height) {
                        Ok(rgba) => {
                            let img = ColorImage::from_rgba_unmultiplied(
                                [self.width as usize, self.height as usize],
                                &rgba,
                            );
                            match &mut self.fallback_tex {
                                Some(tex) => tex.set(img, TextureOptions::LINEAR),
                                None => {
                                    self.fallback_tex = Some(ui.ctx().load_texture(
                                        "vn_gpu_viewport",
                                        img,
                                        TextureOptions::LINEAR,
                                    ));
                                }
                            }
                            self.last_render_ms = start.elapsed().as_secs_f32() * 1000.0;
                            self.dirty = false;
                        }
                        Err(e) => {
                            *status_msg = format!("Render error: {e}");
                        }
                    }
                }
            }
        }

        let tex_id = self
            .shared
            .as_ref()
            .map(|t| t.egui_id)
            .or_else(|| self.fallback_tex.as_ref().map(TextureHandle::id));

        if let Some(id) = tex_id {
            let avail = ui.available_size();
            let aspect = self.width as f32 / self.height.max(1) as f32;
            let mut draw_w = avail.x.max(100.0);
            let mut draw_h = draw_w / aspect;
            if draw_h > avail.y.max(100.0) {
                draw_h = avail.y.max(100.0);
                draw_w = draw_h * aspect;
            }
            ui.centered_and_justified(|ui| {
                let resp = ui.add(
                    egui::Image::new((id, Vec2::new(draw_w, draw_h))).sense(egui::Sense::click()),
                );
                if resp.clicked()
                    && session.engine().current_frame().map(|f| f.kind) != Some(FrameKind::Menu)
                {
                    match session.advance_or_complete() {
                        Ok(_) => self.dirty = true,
                        Err(e) => *status_msg = format!("Step error: {e}"),
                    }
                }
            });
        }
    }
}
