//! Data-driven drag-drop `vn-ui` Screen Designer (`Phase 5`).
//!
//! Renders the real `vn_ui::resolve` + `vn_ui::draw_list` output directly onto a
//! scaled device-frame canvas so layout math, RTL/LTR mirroring, and text alignment
//! match standalone `vn-app` with zero divergence.

use std::collections::BTreeMap;
use std::path::Path;

use egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect as EguiRect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use vn_editor_core::{
    PlaySession, ScreenTemplate, ThemeDoc, UiDoc, UiNodeDoc, UiSizeMode, Workspace, WIDGET_KINDS,
};
use vn_ui::{Align as UiAlign, Direction as UiDirection, DrawCmd};

/// Preview viewport resolution preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DevicePreset {
    Desktop,
    Tablet,
    PhonePortrait,
    PhoneLandscape,
}

impl DevicePreset {
    const ALL: [Self; 4] = [
        Self::Desktop,
        Self::Tablet,
        Self::PhonePortrait,
        Self::PhoneLandscape,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop 1280×720",
            Self::Tablet => "Tablet 1024×768",
            Self::PhonePortrait => "Phone 390×844",
            Self::PhoneLandscape => "Phone Land 844×390",
        }
    }

    const fn dims(self) -> (f32, f32) {
        match self {
            Self::Desktop => (1280.0, 720.0),
            Self::Tablet => (1024.0, 768.0),
            Self::PhonePortrait => (390.0, 844.0),
            Self::PhoneLandscape => (844.0, 390.0),
        }
    }
}

/// Direction override for instant RTL/LTR mirror verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirMode {
    Auto,
    Ltr,
    Rtl,
}

/// Persistent state for the `vn-ui` Designer tab.
pub struct UiDesignerPanel {
    doc: UiDoc,
    theme: ThemeDoc,
    screen_name: String,
    selected_id: String,
    device: DevicePreset,
    dir_mode: DirMode,
    loaded_project: String,
    drag_resize_origin: Option<(f32, f32)>,
    textures: BTreeMap<String, Option<TextureHandle>>,
}

impl Default for UiDesignerPanel {
    fn default() -> Self {
        Self {
            doc: UiDoc::default_dialogue_screen(),
            theme: ThemeDoc::default(),
            screen_name: "dialogue.json".to_string(),
            selected_id: "dialogue_panel".to_string(),
            device: DevicePreset::Desktop,
            dir_mode: DirMode::Auto,
            loaded_project: String::new(),
            drag_resize_origin: None,
            textures: BTreeMap::new(),
        }
    }
}

impl UiDesignerPanel {
    /// Resets cached screen state when switching projects.
    pub fn reset(&mut self) {
        self.loaded_project.clear();
        self.textures.clear();
    }

    fn resolve_texture(
        &mut self,
        ctx: &egui::Context,
        project_root: &Path,
        asset_id: &str,
    ) -> Option<&TextureHandle> {
        if asset_id.is_empty() {
            return None;
        }
        if !self.textures.contains_key(asset_id) {
            let handle = load_project_image_texture(ctx, project_root, asset_id, "ui_img");
            self.textures.insert(asset_id.to_string(), handle);
        }
        self.textures.get(asset_id).and_then(Option::as_ref)
    }

    fn ensure_loaded(&mut self, ws: &Workspace) {
        if self.loaded_project == ws.summary().game_id {
            return;
        }
        self.loaded_project = ws.summary().game_id.clone();
        self.theme = load_safe_theme(ws.root());
        if let Ok(path) = resolve_safe_screen_path(ws.root(), &self.screen_name) {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(doc) = UiDoc::from_json(&self.screen_name, &raw) {
                    self.selected_id = doc.root.id.clone();
                    self.doc = doc;
                    return;
                }
            }
        }
        self.doc = UiDoc::default_dialogue_screen();
        self.selected_id = "dialogue_panel".to_string();
    }

    /// Renders the 3-column designer: Palette+Hierarchy | Live Canvas | Inspector.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        play_session: Option<&PlaySession>,
        status_msg: &mut String,
    ) {
        self.ensure_loaded(ws);
        let active_locale = play_session
            .map(|p| p.active_locale().code().to_string())
            .unwrap_or_else(|| ws.summary().default_locale.clone());
        let ui_dir = match self.dir_mode {
            DirMode::Ltr => UiDirection::Ltr,
            DirMode::Rtl => UiDirection::Rtl,
            DirMode::Auto => {
                let loc = vn_i18n::Locale::new(&active_locale);
                match loc.direction() {
                    vn_i18n::Direction::Rtl => UiDirection::Rtl,
                    vn_i18n::Direction::Ltr => UiDirection::Ltr,
                }
            }
        };

        // Top toolbar.
        ui.horizontal_wrapped(|ui| {
            ui.label("Screen:");
            ui.add(egui::TextEdit::singleline(&mut self.screen_name).desired_width(130.0));
            egui::ComboBox::from_id_salt("ui_device_preset")
                .selected_text(self.device.label())
                .show_ui(ui, |ui| {
                    for p in DevicePreset::ALL {
                        ui.selectable_value(&mut self.device, p, p.label());
                    }
                });
            ui.separator();
            ui.selectable_value(&mut self.dir_mode, DirMode::Auto, "Auto");
            ui.selectable_value(&mut self.dir_mode, DirMode::Ltr, "LTR");
            ui.selectable_value(&mut self.dir_mode, DirMode::Rtl, "RTL");
            ui.separator();
            if ui.button("Save & Validate").clicked() {
                match resolve_safe_screen_path(ws.root(), &self.screen_name) {
                    Ok(target) => {
                        let json = self.doc.to_json();
                        match vn_tools::write_json_atomic(&target, &json) {
                            Ok(()) => {
                                let diags = ws.revalidate();
                                *status_msg = format!(
                                    "Saved {} ({} errors, {} warnings)",
                                    target.display(),
                                    diags.error_count(),
                                    diags.warning_count()
                                );
                            }
                            Err(e) => *status_msg = format!("UI save failed: {e}"),
                        }
                    }
                    Err(e) => *status_msg = format!("Invalid screen path: {e}"),
                }
            }
            if ui.button("Load").clicked() {
                match resolve_safe_screen_path(ws.root(), &self.screen_name)
                    .map_err(|e| e.to_string())
                    .and_then(|target| {
                        std::fs::read_to_string(&target)
                            .map_err(|e| e.to_string())
                            .and_then(|raw| {
                                UiDoc::from_json(&self.screen_name, &raw)
                                    .map(|doc| (target, doc))
                                    .map_err(|e| e.to_string())
                            })
                    }) {
                    Ok((target, doc)) => {
                        self.selected_id = doc.root.id.clone();
                        self.doc = doc;
                        *status_msg = format!("Loaded {}", target.display());
                    }
                    Err(e) => *status_msg = format!("UI load failed: {e}"),
                }
            }
            if ui.button("Reset Template").clicked() {
                self.doc = UiDoc::default_dialogue_screen();
                self.selected_id = "dialogue_panel".to_string();
                *status_msg = "Reset UI designer to dialogue template".to_string();
            }
            ui.menu_button("Templates ▾", |ui| {
                for tpl in ScreenTemplate::ALL {
                    if ui.button(tpl.label()).clicked() {
                        ui.close();
                        self.doc = tpl.build();
                        self.screen_name = tpl.filename().to_string();
                        self.selected_id = self.doc.root.id.clone();
                        *status_msg = format!("Loaded {} template", tpl.label());
                    }
                }
            });
        });
        ui.separator();

        let def_loc = ws.summary().default_locale.clone();
        let i18n_snapshot = ws.i18n().clone();
        let resolve_text = move |raw: &str| -> String {
            i18n_snapshot
                .get(raw, &active_locale)
                .or_else(|| i18n_snapshot.get(raw, &def_loc))
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| raw.to_string())
        };

        let avail = ui.available_size();
        let left_w = 220.0_f32.min(avail.x * 0.25);
        let right_w = 250.0_f32.min(avail.x * 0.27);
        let center_w = (avail.x - left_w - right_w - 24.0).max(200.0);

        ui.horizontal_top(|ui| {
            // Left: Widget Palette + Hierarchy Tree.
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.strong("Palette (click / drag)");
                ui.horizontal_wrapped(|ui| {
                    for &kind in WIDGET_KINDS {
                        let resp = ui.add(egui::Button::new(kind).sense(Sense::click_and_drag()));
                        if resp.drag_started() {
                            egui::DragAndDrop::set_payload(ui.ctx(), format!("palette:{kind}"));
                        }
                        if resp.clicked() {
                            let parent = self.selected_id.clone();
                            let id = self.doc.add_child(&parent, kind);
                            self.selected_id = id;
                        }
                    }
                });
                ui.separator();
                ui.strong("Hierarchy");
                let mut action: Option<TreeAction> = None;
                egui::ScrollArea::vertical()
                    .id_salt("ui_hierarchy_scroll")
                    .max_height((avail.y - 160.0).max(160.0))
                    .show(ui, |ui| {
                        render_tree_node(ui, &self.doc.root, 0, &mut self.selected_id, &mut action);
                    });
                if let Some(act) = action {
                    match act {
                        TreeAction::MoveUp(id) => {
                            let _ = self.doc.move_sibling(&id, -1);
                        }
                        TreeAction::MoveDown(id) => {
                            let _ = self.doc.move_sibling(&id, 1);
                        }
                        TreeAction::Delete(id) => {
                            if self.doc.remove_node(&id) && self.selected_id == id {
                                self.selected_id = self.doc.root.id.clone();
                            }
                        }
                        TreeAction::DropPalette { kind, parent_id } => {
                            let id = self.doc.add_child(&parent_id, &kind);
                            self.selected_id = id;
                        }
                        TreeAction::Reparent { node_id, parent_id } => {
                            let _ = self.doc.reparent_node(&node_id, &parent_id);
                        }
                    }
                }
            });

            ui.separator();

            // Center: Live vn-ui Preview Canvas with Selection & Resize Handle.
            ui.vertical(|ui| {
                ui.set_width(center_w);
                let (dev_w, dev_h) = self.device.dims();
                let vn_theme = self.theme.to_vn_ui_theme();
                let (clear_col, cmds, placed) = self.doc.render_draw_list_with_theme(
                    dev_w,
                    dev_h,
                    ui_dir,
                    &vn_theme,
                    &resolve_text,
                );
                let canvas_h = (avail.y - 24.0).max(200.0);
                let scale = (center_w / dev_w).min(canvas_h / dev_h).clamp(0.1, 2.0);
                let draw_size = Vec2::new(dev_w * scale, dev_h * scale);

                let (canvas_rect, resp) =
                    ui.allocate_exact_size(draw_size, Sense::click_and_drag());
                let painter = ui.painter_at(canvas_rect);
                painter.rect_filled(canvas_rect, CornerRadius::ZERO, to_egui_color(clear_col));

                let project_root = ws.root().to_path_buf();
                let egui_ctx = ui.ctx().clone();
                for cmd in &cmds {
                    if let DrawCmd::Image { asset, .. } = cmd {
                        let _ = self.resolve_texture(&egui_ctx, &project_root, asset);
                    }
                }
                for cmd in &cmds {
                    paint_draw_cmd(&painter, canvas_rect.min, scale, cmd, &self.textures);
                }

                // Device frame border.
                painter.rect_stroke(
                    canvas_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, Color32::from_gray(110)),
                    StrokeKind::Inside,
                );

                // Click-to-select deepest placed node.
                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let lx = (pos.x - canvas_rect.min.x) / scale;
                        let ly = (pos.y - canvas_rect.min.y) / scale;
                        let mut best: Option<(&str, usize)> = None;
                        for p in &placed {
                            if lx >= p.rect.x
                                && lx <= p.rect.right()
                                && ly >= p.rect.y
                                && ly <= p.rect.bottom()
                                && best.is_none_or(|(_, d)| p.depth >= d)
                            {
                                best = Some((&p.id, p.depth));
                            }
                        }
                        if let Some((hit_id, _)) = best {
                            self.selected_id = hit_id.to_string();
                        }
                    }
                }

                // Accept palette drag-drops straight onto the canvas.
                if let Some(payload) = resp.dnd_release_payload::<String>() {
                    if let Some(kind) = payload.strip_prefix("palette:") {
                        let parent = self.selected_id.clone();
                        let id = self.doc.add_child(&parent, kind);
                        self.selected_id = id;
                    }
                }

                // Selection outline + bottom-right resize grip.
                if let Some(sel) = placed.iter().find(|p| p.id == self.selected_id) {
                    let sr = to_egui_rect(canvas_rect.min, scale, sel.rect);
                    painter.rect_stroke(
                        sr,
                        CornerRadius::ZERO,
                        Stroke::new(2.0, Color32::from_rgb(70, 175, 255)),
                        StrokeKind::Outside,
                    );
                    let grip = EguiRect::from_center_size(sr.max, Vec2::splat(10.0));
                    painter.rect_filled(
                        grip,
                        CornerRadius::same(2),
                        Color32::from_rgb(70, 175, 255),
                    );
                    let grip_resp = ui.interact(
                        grip.expand(4.0),
                        ui.scope_id().with("ui_resize_grip"),
                        Sense::drag(),
                    );
                    if grip_resp.drag_started() {
                        if let Some(n) = self.doc.find(&self.selected_id) {
                            let start_y = grip_resp.interact_pointer_pos().map_or(0.0, |p| p.y);
                            self.drag_resize_origin = Some((start_y, n.size_val));
                        }
                    }
                    if grip_resp.dragged() {
                        if let (Some((start_y, orig_size)), Some(pos)) =
                            (self.drag_resize_origin, grip_resp.interact_pointer_pos())
                        {
                            let delta_logical = (pos.y - start_y) / scale;
                            if let Some(n) = self.doc.find_mut(&self.selected_id) {
                                n.size_mode = UiSizeMode::Fixed;
                                n.size_val = (orig_size + delta_logical).clamp(12.0, 960.0);
                            }
                        }
                    }
                    if grip_resp.drag_stopped() {
                        self.drag_resize_origin = None;
                    }
                }
            });

            ui.separator();

            // Right: Inspector.
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.strong("Inspector");
                let sel_id = self.selected_id.clone();
                if let Some(node) = self.doc.find_mut(&sel_id) {
                    egui::ScrollArea::vertical()
                        .id_salt("ui_inspector_scroll")
                        .show(ui, |ui| {
                            ui.label(format!("Kind: {}", node.kind));
                            ui.horizontal(|ui| {
                                ui.label("ID:");
                                let prev = node.id.clone();
                                ui.text_edit_singleline(&mut node.id);
                                if node.id != prev {
                                    self.selected_id = node.id.clone();
                                }
                            });
                            ui.separator();
                            if node.is_container() {
                                ui.horizontal(|ui| {
                                    ui.label("Layout:");
                                    for l in ["column", "row", "stack"] {
                                        if ui.selectable_label(node.layout == l, l).clicked() {
                                            node.layout = l.to_string();
                                        }
                                    }
                                });
                                ui.add(
                                    egui::Slider::new(&mut node.padding, 0.0..=64.0)
                                        .text("Padding"),
                                );
                                ui.add(egui::Slider::new(&mut node.gap, 0.0..=48.0).text("Gap"));
                            }
                            if node.kind == "panel" {
                                ui.add(
                                    egui::Slider::new(&mut node.radius, 0.0..=36.0).text("Radius"),
                                );
                            }
                            ui.horizontal(|ui| {
                                ui.label("Size:");
                                ui.selectable_value(
                                    &mut node.size_mode,
                                    UiSizeMode::Fixed,
                                    "Fixed",
                                );
                                ui.selectable_value(&mut node.size_mode, UiSizeMode::Flex, "Flex");
                            });
                            let range = match node.size_mode {
                                UiSizeMode::Fixed => 4.0..=720.0,
                                UiSizeMode::Flex => 0.1..=8.0,
                            };
                            ui.add(egui::Slider::new(&mut node.size_val, range).text("Value"));

                            if matches!(
                                node.kind.as_str(),
                                "label" | "button" | "toggle" | "text_input"
                            ) {
                                ui.separator();
                                ui.label("Text / i18n key:");
                                ui.text_edit_singleline(&mut node.text);
                                let preview = resolve_text(&node.text);
                                if preview != node.text {
                                    ui.weak(format!("Preview: {preview}"));
                                }
                            }
                            if node.kind == "label" {
                                ui.add(
                                    egui::Slider::new(&mut node.font_size, 10.0..=56.0)
                                        .text("Font"),
                                );
                                ui.horizontal(|ui| {
                                    ui.label("Align:");
                                    for a in ["start", "center", "end"] {
                                        if ui.selectable_label(node.align == a, a).clicked() {
                                            node.align = a.to_string();
                                        }
                                    }
                                });
                            }
                            if node.kind == "text_input" {
                                ui.label("Placeholder:");
                                ui.text_edit_singleline(&mut node.placeholder);
                            }
                            if node.kind == "image" {
                                ui.label("Asset ID:");
                                ui.text_edit_singleline(&mut node.asset);
                            }
                            if matches!(
                                node.kind.as_str(),
                                "button" | "slider" | "toggle" | "text_input"
                            ) {
                                ui.checkbox(&mut node.enabled, "Enabled");
                            }
                            if node.kind == "toggle" {
                                ui.checkbox(&mut node.checked, "Checked");
                            }
                            if matches!(node.kind.as_str(), "slider" | "progress_bar") {
                                ui.add(egui::Slider::new(&mut node.value, 0.0..=1.0).text("Value"));
                            }
                        });
                } else {
                    ui.weak("Select a widget in Hierarchy or Canvas.");
                }
                ui.separator();
                ui.collapsing("Theme (ui/theme.json)", |ui| {
                    let mut color_row = |label: &str, rgba: &mut [u8; 4]| {
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba_unmultiplied(rgba);
                            ui.label(label);
                        });
                    };
                    color_row("Clear", &mut self.theme.clear);
                    color_row("Panel", &mut self.theme.panel);
                    color_row("Border", &mut self.theme.border);
                    color_row("Text", &mut self.theme.text);
                    color_row("Accent", &mut self.theme.accent);
                    color_row("Button", &mut self.theme.button);
                    ui.add(
                        egui::Slider::new(&mut self.theme.border_width, 0.0..=6.0)
                            .text("Border px"),
                    );
                    if ui.button("Save theme.json").clicked() {
                        let path = ws.root().join("ui").join("theme.json");
                        match vn_tools::write_json_atomic(&path, &self.theme.to_json()) {
                            Ok(()) => {
                                let d = ws.revalidate();
                                *status_msg = format!(
                                    "Saved ui/theme.json ({} errors, {} warnings)",
                                    d.error_count(),
                                    d.warning_count()
                                );
                            }
                            Err(e) => *status_msg = format!("Theme save failed: {e}"),
                        }
                    }
                });
            });
        });
    }
}

enum TreeAction {
    MoveUp(String),
    MoveDown(String),
    Delete(String),
    DropPalette { kind: String, parent_id: String },
    Reparent { node_id: String, parent_id: String },
}

fn render_tree_node(
    ui: &mut Ui,
    node: &UiNodeDoc,
    depth: usize,
    selected_id: &mut String,
    action: &mut Option<TreeAction>,
) {
    let indent = depth as f32 * 12.0;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let is_sel = *selected_id == node.id;
        let label = format!("{} [{}]", node.id, node.kind);
        let resp = ui.add(egui::Button::selectable(is_sel, label).sense(Sense::click_and_drag()));
        if resp.clicked() {
            *selected_id = node.id.clone();
        }
        if depth > 0 && resp.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), format!("node:{}", node.id));
        }
        if let Some(payload) = resp.dnd_release_payload::<String>() {
            if let Some(kind) = payload.strip_prefix("palette:") {
                *action = Some(TreeAction::DropPalette {
                    kind: kind.to_string(),
                    parent_id: node.id.clone(),
                });
            } else if let Some(src_id) = payload.strip_prefix("node:") {
                *action = Some(TreeAction::Reparent {
                    node_id: src_id.to_string(),
                    parent_id: node.id.clone(),
                });
            }
        }
        if depth > 0 {
            if ui.small_button("↑").clicked() {
                *action = Some(TreeAction::MoveUp(node.id.clone()));
            }
            if ui.small_button("↓").clicked() {
                *action = Some(TreeAction::MoveDown(node.id.clone()));
            }
            if ui.small_button("×").clicked() {
                *action = Some(TreeAction::Delete(node.id.clone()));
            }
        }
    });
    for child in &node.children {
        render_tree_node(ui, child, depth + 1, selected_id, action);
    }
}

fn to_egui_color(c: vn_ui::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn to_egui_rect(origin: Pos2, scale: f32, r: vn_ui::Rect) -> EguiRect {
    EguiRect::from_min_size(
        Pos2::new(origin.x + r.x * scale, origin.y + r.y * scale),
        Vec2::new((r.w * scale).max(0.0), (r.h * scale).max(0.0)),
    )
}

fn paint_draw_cmd(
    painter: &egui::Painter,
    origin: Pos2,
    scale: f32,
    cmd: &DrawCmd,
    textures: &BTreeMap<String, Option<TextureHandle>>,
) {
    match cmd {
        DrawCmd::PushClip { .. } | DrawCmd::PopClip => {}
        DrawCmd::Rect {
            rect,
            fill_top,
            radius,
            border,
            border_width,
            ..
        } => {
            let er = to_egui_rect(origin, scale, *rect);
            let cr = CornerRadius::same((radius * scale).clamp(0.0, 255.0) as u8);
            painter.rect_filled(er, cr, to_egui_color(*fill_top));
            if let Some(bc) = border {
                painter.rect_stroke(
                    er,
                    cr,
                    Stroke::new((border_width * scale).max(1.0), to_egui_color(*bc)),
                    StrokeKind::Inside,
                );
            }
        }
        DrawCmd::Image {
            asset,
            rect,
            opacity,
            ..
        } => {
            let er = to_egui_rect(origin, scale, *rect);
            if let Some(Some(tex)) = textures.get(asset) {
                let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
                let uv = EguiRect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
                painter.image(tex.id(), er, uv, tint);
            } else {
                painter.rect_stroke(
                    er,
                    CornerRadius::same(2),
                    Stroke::new(1.5, Color32::from_rgb(220, 90, 90)),
                    StrokeKind::Inside,
                );
                let msg = if asset.is_empty() {
                    "Unset image asset".to_string()
                } else {
                    format!("Missing asset: {asset}")
                };
                painter.text(
                    er.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional((12.0 * scale).max(8.0)),
                    Color32::from_rgb(235, 130, 130),
                );
            }
        }
        DrawCmd::Text {
            text,
            rect,
            size,
            color,
            align,
            direction,
            ..
        } => {
            let er = to_egui_rect(origin, scale, *rect);
            let (anchor, pos) = match (align, direction) {
                (UiAlign::Center, _) => (Align2::CENTER_CENTER, er.center()),
                (UiAlign::Start, UiDirection::Rtl) | (UiAlign::End, UiDirection::Ltr) => (
                    Align2::RIGHT_CENTER,
                    Pos2::new(er.right() - 2.0, er.center().y),
                ),
                _ => (
                    Align2::LEFT_CENTER,
                    Pos2::new(er.left() + 2.0, er.center().y),
                ),
            };
            painter.text(
                pos,
                anchor,
                text,
                FontId::proportional((*size * scale).max(7.0)),
                to_egui_color(*color),
            );
        }
        DrawCmd::Icon {
            cx,
            cy,
            size,
            color,
            ..
        } => {
            let p = Pos2::new(origin.x + cx * scale, origin.y + cy * scale);
            painter.circle_filled(p, (size * scale * 0.4).max(2.0), to_egui_color(*color));
        }
    }
}

fn load_project_image_texture(
    ctx: &egui::Context,
    project_root: &Path,
    asset_id: &str,
    prefix: &str,
) -> Option<TextureHandle> {
    let by_id = vn_player::load_safe_audio_asset_map(project_root);
    let path = by_id.get(asset_id)?;
    let bytes = std::fs::read(path).ok()?;
    let decoded = vn_media::decode_image(asset_id, &bytes).ok()?;
    let img = ColorImage::from_rgba_unmultiplied(
        [decoded.width as usize, decoded.height as usize],
        &decoded.rgba,
    );
    Some(ctx.load_texture(format!("{prefix}_{asset_id}"), img, TextureOptions::LINEAR))
}

fn load_safe_theme(project_root: &std::path::Path) -> ThemeDoc {
    vn_tools::resolve_safe_relative_path(project_root, "ui/theme.json")
        .ok()
        .and_then(|theme_path| std::fs::read_to_string(&theme_path).ok())
        .and_then(|raw| ThemeDoc::from_json(&raw).ok())
        .unwrap_or_default()
}

fn resolve_safe_screen_path(
    project_root: &std::path::Path,
    screen_name: &str,
) -> std::io::Result<std::path::PathBuf> {
    let screens_dir = project_root.join("ui").join("screens");
    let _ = vn_tools::resolve_safe_relative_path(&screens_dir, screen_name)?;
    let rel = format!("ui/screens/{screen_name}");
    let resolved = vn_tools::resolve_safe_relative_path(project_root, &rel)?;
    if let (Ok(canon_root), Ok(canon_screens)) = (
        std::fs::canonicalize(project_root),
        std::fs::canonicalize(&screens_dir),
    ) {
        if !canon_screens.starts_with(&canon_root) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "ui/screens directory escapes project root via symlink",
            ));
        }
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::{load_safe_theme, resolve_safe_screen_path};

    #[cfg(unix)]
    #[test]
    fn ui_designer_rejects_symlinked_screens_and_theme_outside_project() {
        let base = std::env::temp_dir().join(format!(
            "vn_editor_ui_symlink_screens_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let project = base.join("project");
        let outside = base.join("outside_ui");
        std::fs::create_dir_all(project.join("ui")).expect("create project ui");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::fs::write(outside.join("dialogue.json"), r#"{"name":"evil"}"#).expect("write screen");
        std::fs::write(outside.join("theme.json"), r#"{"accent":[1,2,3,255]}"#)
            .expect("write theme");
        std::os::unix::fs::symlink(&outside, project.join("ui/screens")).expect("symlink screens");
        std::os::unix::fs::symlink(outside.join("theme.json"), project.join("ui/theme.json"))
            .expect("symlink theme");

        assert!(
            resolve_safe_screen_path(&project, "dialogue.json").is_err(),
            "symlinked ui/screens/ outside project root must be rejected"
        );
        assert!(
            resolve_safe_screen_path(&project, "new_screen.json").is_err(),
            "writing new screen inside symlinked ui/screens/ outside project root must be rejected"
        );
        let theme = load_safe_theme(&project);
        assert_ne!(
            theme.accent,
            [1, 2, 3, 255],
            "symlinked ui/theme.json outside project root must not be loaded"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
