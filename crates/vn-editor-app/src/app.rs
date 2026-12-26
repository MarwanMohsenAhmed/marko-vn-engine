//! Main docked `egui` editor shell (`EditorApp`).

use std::path::PathBuf;
use std::time::Duration;

use egui::{Color32, CornerRadius, Margin, Stroke, Ui};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use vn_editor_core::{EditorCommand, NewProjectOptions, PlaySession, ProjectWatcher, Workspace};
use vn_tools::Severity;

use crate::assets_panel::AssetsPanel;
use crate::audio::EditorAudio;
use crate::catalogs_panel::CatalogsPanel;
use crate::graph_panel::StoryGraphPanel;
use crate::i18n_panel::I18nPanelState;
use crate::script_panel::ScriptPanelState;
use crate::theme;
use crate::ui_designer_panel::UiDesignerPanel;
use crate::viewport::ViewportState;

/// Dockable panel tabs in the Unity-style editor workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTab {
    /// Unity-style left scene/project tree (`Hierarchy`).
    Hierarchy,
    /// Live `vn-gpu` game preview (`Game`).
    Viewport,
    /// `egui-snarl` Blueprint Story Graph (`story.json` / `graph.json`).
    StoryGraph,
    /// Drag-drop `vn-ui` Screen Designer (`ui/screens/*.json`).
    UiDesigner,
    /// Sandboxed deterministic Rhai script editor (`vn-script`).
    RhaiScripts,
    /// Virtualized multilingual i18n table (arbitrary locales).
    Localization,
    /// Schema-driven catalog editors (`actors`, `world`, `sim`, `achievements`).
    Catalogs,
    /// Asset browser, weak-Android budget audit & Windows `.exe` export (`Project`).
    Assets,
    /// Live `vn-tools` diagnostics list (`Console`).
    Problems,
    /// Live `GameState` inspector & debugger (`Inspector`).
    Debugger,
    /// Raw JSON file viewer/editor for project sources (`JSON`).
    JsonFiles,
}

impl EditorTab {
    fn title(self) -> &'static str {
        match self {
            Self::Hierarchy => "Hierarchy",
            Self::Viewport => "Game",
            Self::StoryGraph => "Story Graph",
            Self::UiDesigner => "UI Designer",
            Self::RhaiScripts => "Rhai Scripts",
            Self::Localization => "Localization",
            Self::Catalogs => "Catalogs",
            Self::Assets => "Project",
            Self::Problems => "Console",
            Self::Debugger => "Inspector",
            Self::JsonFiles => "JSON",
        }
    }
}

/// Dock layout preset persisted to `<project>/.vn-editor/layout.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockPreset {
    PlayAndDebug,
    StoryGraph,
    UiDesigner,
    Localization,
}

impl DockPreset {
    const fn as_str(self) -> &'static str {
        match self {
            Self::PlayAndDebug => "play_and_debug",
            Self::StoryGraph => "story_graph",
            Self::UiDesigner => "ui_designer",
            Self::Localization => "localization",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "story_graph" => Self::StoryGraph,
            "ui_designer" => Self::UiDesigner,
            "localization" => Self::Localization,
            _ => Self::PlayAndDebug,
        }
    }

    fn build(self) -> DockState<EditorTab> {
        match self {
            Self::PlayAndDebug => EditorApp::default_dock(),
            Self::StoryGraph => EditorApp::preset_story_graph(),
            Self::UiDesigner => EditorApp::preset_ui_designer(),
            Self::Localization => EditorApp::preset_localization(),
        }
    }
}

/// Modal state for the "New Project..." creation dialog.
struct NewProjectDialog {
    open: bool,
    target_dir: String,
    game_id: String,
    title: String,
    default_locale: String,
    extra_locales: String,
    use_graph_file: bool,
    overwrite: bool,
    error: Option<String>,
}

impl Default for NewProjectDialog {
    fn default() -> Self {
        Self {
            open: false,
            target_dir: String::new(),
            game_id: "my_vn_project".to_string(),
            title: "My Visual Novel".to_string(),
            default_locale: "en".to_string(),
            extra_locales: String::new(),
            use_graph_file: false,
            overwrite: false,
            error: None,
        }
    }
}

/// Top-level `eframe::App` state.
pub struct EditorApp {
    dock: DockState<EditorTab>,
    active_preset: DockPreset,
    workspace: Option<Workspace>,
    watcher: Option<ProjectWatcher>,
    play_session: Option<PlaySession>,
    audio: EditorAudio,
    viewport: ViewportState,
    story_graph: StoryGraphPanel,
    ui_designer: UiDesignerPanel,
    catalogs_panel: CatalogsPanel,
    assets_panel: AssetsPanel,
    script_panel: ScriptPanelState,
    i18n_panel: I18nPanelState,
    selected_json_file: String,
    dbg_var_name: String,
    dbg_var_value: String,
    status_msg: String,
    new_project_dialog: NewProjectDialog,
}

impl EditorApp {
    /// Creates a new editor instance, optionally opening `initial_project`.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_project: Option<PathBuf>) -> Self {
        let font_count = crate::fonts::install_multilingual_fonts(&cc.egui_ctx);
        theme::apply_unity_dark_theme(&cc.egui_ctx);
        let render_state = cc.wgpu_render_state.clone();
        let mode_label = if render_state.is_some() {
            "zero-copy wgpu"
        } else {
            "readback"
        };
        let mut app = Self {
            dock: Self::default_dock(),
            active_preset: DockPreset::PlayAndDebug,
            workspace: None,
            watcher: None,
            play_session: None,
            audio: EditorAudio::default(),
            viewport: ViewportState::new(render_state),
            story_graph: StoryGraphPanel::default(),
            ui_designer: UiDesignerPanel::default(),
            catalogs_panel: CatalogsPanel::default(),
            assets_panel: AssetsPanel::default(),
            script_panel: ScriptPanelState::default(),
            i18n_panel: I18nPanelState::default(),
            selected_json_file: "project.json".to_string(),
            dbg_var_name: String::new(),
            dbg_var_value: String::new(),
            status_msg: format!(
                "Ready ({font_count} fallback font(s), {mode_label}) — open a project."
            ),
            new_project_dialog: NewProjectDialog::default(),
        };

        // Auto-open CLI path or default showcase slice if present.
        let target = initial_project.or_else(|| {
            let p = PathBuf::from("examples/last-night-cafe-slice");
            p.join("project.json").is_file().then_some(p)
        });
        if let Some(dir) = target {
            app.open_project(dir);
        }
        app
    }

    /// Classic Unity 4-zone layout:
    /// Left: `Hierarchy` | Center-Top: `Game` / `Story Graph` / `UI Designer` / `Localization` / `Catalogs`
    /// Center-Bottom: `Project` / `Console` / `Rhai Scripts` / `JSON` | Right: `Inspector`.
    fn default_dock() -> DockState<EditorTab> {
        let mut dock = DockState::new(vec![
            EditorTab::Viewport,
            EditorTab::StoryGraph,
            EditorTab::UiDesigner,
            EditorTab::Catalogs,
            EditorTab::Localization,
        ]);
        let [center, _bottom] = dock.main_surface_mut().split_below(
            NodeIndex::root(),
            0.68,
            vec![
                EditorTab::Assets,
                EditorTab::Problems,
                EditorTab::RhaiScripts,
                EditorTab::JsonFiles,
            ],
        );
        let [main, _inspector] =
            dock.main_surface_mut()
                .split_right(center, 0.74, vec![EditorTab::Debugger]);
        let [_, _] = dock
            .main_surface_mut()
            .split_left(main, 0.22, vec![EditorTab::Hierarchy]);
        dock
    }

    fn preset_story_graph() -> DockState<EditorTab> {
        let mut dock = DockState::new(vec![EditorTab::StoryGraph, EditorTab::Viewport]);
        let [center, _bottom] = dock.main_surface_mut().split_below(
            NodeIndex::root(),
            0.76,
            vec![
                EditorTab::Problems,
                EditorTab::RhaiScripts,
                EditorTab::Assets,
                EditorTab::JsonFiles,
            ],
        );
        let [main, _] =
            dock.main_surface_mut()
                .split_right(center, 0.76, vec![EditorTab::Debugger]);
        let [_, _] = dock
            .main_surface_mut()
            .split_left(main, 0.20, vec![EditorTab::Hierarchy]);
        dock
    }

    fn preset_ui_designer() -> DockState<EditorTab> {
        let mut dock = DockState::new(vec![EditorTab::UiDesigner, EditorTab::Viewport]);
        let [_, _] = dock.main_surface_mut().split_below(
            NodeIndex::root(),
            0.78,
            vec![EditorTab::Assets, EditorTab::Problems, EditorTab::JsonFiles],
        );
        dock
    }

    fn preset_localization() -> DockState<EditorTab> {
        let mut dock = DockState::new(vec![EditorTab::Localization, EditorTab::Viewport]);
        let [_, _] = dock.main_surface_mut().split_below(
            NodeIndex::root(),
            0.78,
            vec![
                EditorTab::Problems,
                EditorTab::RhaiScripts,
                EditorTab::JsonFiles,
            ],
        );
        dock
    }

    fn open_project(&mut self, dir: PathBuf) {
        match Workspace::open(&dir) {
            Ok(ws) => {
                let first_file = ws
                    .text_buffers()
                    .keys()
                    .next()
                    .cloned()
                    .unwrap_or_else(|| "project.json".to_string());
                self.selected_json_file = first_file;
                self.story_graph.reset();
                self.ui_designer.reset();
                self.catalogs_panel.reset();
                self.assets_panel.reset();
                let preset = load_dock_preset(&dir);
                self.active_preset = preset;
                self.dock = preset.build();
                self.status_msg = format!(
                    "Opened '{}' ({} errors, {} warnings)",
                    ws.summary().game_id,
                    ws.diagnostics().error_count(),
                    ws.diagnostics().warning_count()
                );
                self.watcher = Some(ProjectWatcher::new(
                    ws.root().to_path_buf(),
                    Duration::from_millis(600),
                ));
                self.audio.open_for_project(ws.root());
                self.workspace = Some(ws);
                self.start_play_session();
            }
            Err(e) => {
                self.status_msg = format!("Failed to open project: {e}");
            }
        }
    }

    fn start_play_session(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        match ws.compile() {
            Ok(compiled) => {
                let locale = ws.summary().default_locale.clone();
                let scripts = match vn_editor_core::load_project_rhai_scripts(ws.root()) {
                    Ok(s) => s,
                    Err(e) => {
                        self.status_msg = format!("Failed to load scripts: {e}");
                        return;
                    }
                };
                match PlaySession::from_compiled_with_scripts(
                    &compiled,
                    ws.i18n().to_localizer(),
                    &locale,
                    1,
                    scripts,
                ) {
                    Ok(mut session) => {
                        session.register_project_assets(ws.root());
                        self.audio.sync_stage(&session);
                        self.play_session = Some(session);
                        self.viewport.mark_dirty();
                    }
                    Err(e) => self.status_msg = format!("Play init error: {e}"),
                }
            }
            Err(e) => self.status_msg = format!("Compile failed:\n{e}"),
        }
    }

    fn save_all(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        match ws.save_all() {
            Ok(n) => {
                self.status_msg = format!(
                    "Saved {n} file(s) — {} errors, {} warnings",
                    ws.diagnostics().error_count(),
                    ws.diagnostics().warning_count()
                );
                if let Some(session) = &mut self.play_session {
                    session.set_localizer(ws.i18n().to_localizer());
                    self.viewport.mark_dirty();
                }
            }
            Err(e) => self.status_msg = format!("Save error: {e}"),
        }
    }

    fn export_bundles(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        if let Some(out_dir) = rfd::FileDialog::new().pick_folder() {
            match ws.export_bundles(&out_dir) {
                Ok(summary) => {
                    self.status_msg = format!(
                        "Exported .vnbundle ({} B) & .vnpak ({} B) to {}",
                        summary.bundle_bytes,
                        summary.pak_bytes,
                        out_dir.display()
                    );
                }
                Err(e) => self.status_msg = format!("Export failed: {e}"),
            }
        }
    }

    fn apply_preset(&mut self, preset: DockPreset) {
        self.active_preset = preset;
        self.dock = preset.build();
        if let Some(ws) = &self.workspace {
            let path = ws.root().join(".vn-editor").join("layout.json");
            let json = format!("{{\"preset\": \"{}\"}}\n", preset.as_str());
            let _ = vn_tools::write_json_atomic(&path, &json);
        }
    }

    fn sync_localizer_to_play(&mut self) {
        if let (Some(ws), Some(session)) = (&self.workspace, &mut self.play_session) {
            session.set_localizer(ws.i18n().to_localizer());
            self.viewport.mark_dirty();
        }
    }
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.audio.tick(16);
        // Phase 7: Poll external project file edits for live hot reload.
        if let Some(changed) = self.watcher.as_mut().and_then(ProjectWatcher::poll_if_due) {
            let mut i18n_touched = false;
            if let Some(ws) = &mut self.workspace {
                i18n_touched = changed.iter().any(|p| p.starts_with("i18n/"));
                let _ = ws.revalidate();
            }
            if i18n_touched {
                self.sync_localizer_to_play();
            }
            self.status_msg = format!("Hot-reloaded {} changed file(s)", changed.len());
        }

        // Unity-style top menu bar.
        egui::Panel::top("top_menu")
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_WELL)
                    .inner_margin(Margin::symmetric(8, 2))
                    .stroke(Stroke::new(1.0, theme::BORDER_DARK)),
            )
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("New Project...").clicked() {
                            ui.close();
                            self.new_project_dialog.open = true;
                            self.new_project_dialog.error = None;
                        }
                        if ui.button("Open Project...").clicked() {
                            ui.close();
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.open_project(dir);
                            }
                        }
                        if ui.button("Save All").clicked() {
                            ui.close();
                            self.save_all();
                        }
                        if ui.button("Export .vnbundle + .vnpak...").clicked() {
                            ui.close();
                            self.export_bundles();
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        let can_undo = self
                            .workspace
                            .as_ref()
                            .is_some_and(|w| w.undo_stack().can_undo());
                        let can_redo = self
                            .workspace
                            .as_ref()
                            .is_some_and(|w| w.undo_stack().can_redo());
                        if ui
                            .add_enabled(can_undo, egui::Button::new("Undo"))
                            .clicked()
                        {
                            ui.close();
                            if let Some(ws) = &mut self.workspace {
                                if let Ok(Some(label)) = ws.undo() {
                                    self.status_msg = format!("Undid: {label}");
                                }
                            }
                            self.sync_localizer_to_play();
                        }
                        if ui
                            .add_enabled(can_redo, egui::Button::new("Redo"))
                            .clicked()
                        {
                            ui.close();
                            if let Some(ws) = &mut self.workspace {
                                if let Ok(Some(label)) = ws.redo() {
                                    self.status_msg = format!("Redid: {label}");
                                }
                            }
                            self.sync_localizer_to_play();
                        }
                    });

                    ui.menu_button("Project", |ui| {
                        if ui.button("Revalidate").clicked() {
                            ui.close();
                            if let Some(ws) = &mut self.workspace {
                                let d = ws.revalidate();
                                self.status_msg = format!(
                                    "Validated: {} errors, {} warnings",
                                    d.error_count(),
                                    d.warning_count()
                                );
                            }
                        }
                        if ui.button("Recompile & Restart Play").clicked() {
                            ui.close();
                            self.start_play_session();
                        }
                    });

                    ui.menu_button("Layout", |ui| {
                        if ui.button("Default (Unity 4-Zone)").clicked() {
                            ui.close();
                            self.apply_preset(DockPreset::PlayAndDebug);
                        }
                        if ui.button("Story Graph").clicked() {
                            ui.close();
                            self.apply_preset(DockPreset::StoryGraph);
                        }
                        if ui.button("UI Designer").clicked() {
                            ui.close();
                            self.apply_preset(DockPreset::UiDesigner);
                        }
                        if ui.button("Localization").clicked() {
                            ui.close();
                            self.apply_preset(DockPreset::Localization);
                        }
                    });

                    ui.separator();
                    if let Some(ws) = &self.workspace {
                        let dirty_mark = if ws.is_dirty() { "*" } else { "" };
                        ui.colored_label(
                            theme::TEXT_MUTED,
                            format!(
                                "{}{dirty_mark}  •  {} locale(s)",
                                ws.summary().game_id,
                                ws.i18n().locales().len()
                            ),
                        );
                    }
                });
            });

        // Iconic Unity-style Play / Step / Undo / Redo transport toolbar.
        egui::Panel::top("unity_toolbar")
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(50, 50, 50))
                    .inner_margin(Margin::symmetric(8, 4))
                    .stroke(Stroke::new(1.0, theme::BORDER_DARK)),
            )
            .show(ui, |ui| {
                ui.columns(3, |cols| {
                    // Left: quick actions & preset pills.
                    cols[0].horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            self.save_all();
                        }
                        if ui.button("Check").clicked() {
                            if let Some(ws) = &mut self.workspace {
                                let d = ws.revalidate();
                                self.status_msg = format!(
                                    "Validated: {} errors, {} warnings",
                                    d.error_count(),
                                    d.warning_count()
                                );
                            }
                        }
                        ui.separator();
                        for (preset, lbl) in [
                            (DockPreset::PlayAndDebug, "Play"),
                            (DockPreset::StoryGraph, "Graph"),
                            (DockPreset::UiDesigner, "UI"),
                            (DockPreset::Localization, "i18n"),
                        ] {
                            let active = self.active_preset == preset;
                            let btn = egui::Button::new(lbl).fill(if active {
                                theme::UNITY_BLUE
                            } else {
                                theme::BG_INPUT
                            });
                            if ui.add(btn).clicked() {
                                self.apply_preset(preset);
                            }
                        }
                    });

                    // Center: Unity Play / Step / Undo / Redo / Restart controls.
                    cols[1].centered_and_justified(|ui| {
                        egui::Frame::NONE
                            .fill(theme::BG_INPUT)
                            .corner_radius(CornerRadius::same(4))
                            .stroke(Stroke::new(1.0, theme::BORDER_DARK))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let has_play = self.play_session.is_some();
                                    let play_btn = egui::Button::new("▶ Step").fill(if has_play {
                                        theme::UNITY_BLUE
                                    } else {
                                        theme::BG_WIDGET
                                    });
                                    if ui.add_enabled(has_play, play_btn).clicked() {
                                        if let Some(s) = &mut self.play_session {
                                            match s.continue_step() {
                                                Ok(_) => {
                                                    self.audio.sync_stage(s);
                                                    self.viewport.mark_dirty();
                                                }
                                                Err(e) => {
                                                    self.status_msg = format!("Step error: {e}")
                                                }
                                            }
                                        }
                                    }
                                    let can_undo = self
                                        .play_session
                                        .as_ref()
                                        .is_some_and(|s| s.engine().can_undo());
                                    if ui
                                        .add_enabled(can_undo, egui::Button::new("↶"))
                                        .on_hover_text("Play Undo")
                                        .clicked()
                                    {
                                        if let Some(s) = &mut self.play_session {
                                            let _ = s.undo();
                                            self.audio.sync_stage(s);
                                            self.viewport.mark_dirty();
                                        }
                                    }
                                    let can_redo = self
                                        .play_session
                                        .as_ref()
                                        .is_some_and(|s| s.engine().can_redo());
                                    if ui
                                        .add_enabled(can_redo, egui::Button::new("↷"))
                                        .on_hover_text("Play Redo")
                                        .clicked()
                                    {
                                        if let Some(s) = &mut self.play_session {
                                            let _ = s.redo();
                                            self.audio.sync_stage(s);
                                            self.viewport.mark_dirty();
                                        }
                                    }
                                    if ui
                                        .add_enabled(has_play, egui::Button::new("↺"))
                                        .on_hover_text("Restart Play")
                                        .clicked()
                                    {
                                        if let Some(s) = &mut self.play_session {
                                            let _ = s.new_game(1);
                                            self.audio.sync_stage(s);
                                            self.viewport.mark_dirty();
                                        }
                                    }
                                    if ui
                                        .add_enabled(has_play, egui::Button::new("⊘"))
                                        .on_hover_text("Rollback Barrier")
                                        .clicked()
                                    {
                                        if let Some(s) = &mut self.play_session {
                                            s.rollback_barrier();
                                            self.status_msg = "Rollback barrier set".to_string();
                                        }
                                    }
                                    let mute_lbl = if self.audio.is_muted() {
                                        "🔇"
                                    } else {
                                        "🔊"
                                    };
                                    if ui
                                        .button(mute_lbl)
                                        .on_hover_text("Toggle Audio Mute")
                                        .clicked()
                                    {
                                        self.audio.set_muted(!self.audio.is_muted());
                                    }
                                });
                            });
                    });

                    // Right: Locale selector + diagnostics pill.
                    cols[2].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(ws) = &self.workspace {
                            let errs = ws.diagnostics().error_count();
                            let warns = ws.diagnostics().warning_count();
                            let badge_col = if errs > 0 {
                                theme::STATUS_ERR
                            } else if warns > 0 {
                                theme::STATUS_WARN
                            } else {
                                theme::STATUS_OK
                            };
                            ui.colored_label(badge_col, format!("E:{errs} W:{warns}"));
                        }
                        if let (Some(ws), Some(session)) = (&self.workspace, &mut self.play_session)
                        {
                            let cur = session.active_locale().code().to_string();
                            let cur_dir = if session.direction() == vn_i18n::Direction::Rtl {
                                "RTL"
                            } else {
                                "LTR"
                            };
                            let mut next_loc: Option<String> = None;
                            egui::ComboBox::from_id_salt("unity_toolbar_locale")
                                .width(110.0)
                                .selected_text(format!("{cur} ({cur_dir})"))
                                .show_ui(ui, |ui| {
                                    for code in ws.i18n().locales() {
                                        let dir = match vn_i18n::Locale::new(code).direction() {
                                            vn_i18n::Direction::Rtl => "RTL",
                                            vn_i18n::Direction::Ltr => "LTR",
                                        };
                                        if ui
                                            .selectable_label(
                                                code == &cur,
                                                format!("{code} ({dir})"),
                                            )
                                            .clicked()
                                        {
                                            next_loc = Some(code.clone());
                                        }
                                    }
                                });
                            if let Some(loc) = next_loc {
                                session.set_locale(&loc);
                                self.viewport.mark_dirty();
                            }
                        }
                    });
                });
            });

        // Unity-style compact bottom status bar.
        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_WELL)
                    .inner_margin(Margin::symmetric(8, 3))
                    .stroke(Stroke::new(1.0, theme::BORDER_DARK)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let dot_color = self.workspace.as_ref().map_or(theme::TEXT_MUTED, |ws| {
                        if ws.diagnostics().error_count() > 0 {
                            theme::STATUS_ERR
                        } else if ws.diagnostics().warning_count() > 0 {
                            theme::STATUS_WARN
                        } else {
                            theme::STATUS_OK
                        }
                    });
                    ui.colored_label(dot_color, "●");
                    ui.label(&self.status_msg);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode = if self.viewport.is_zero_copy() {
                            "zero-copy"
                        } else {
                            "readback"
                        };
                        ui.colored_label(
                            theme::TEXT_MUTED,
                            format!("vn-gpu ({mode}): {:.1} ms", self.viewport.last_render_ms()),
                        );
                    });
                });
            });

        // Docked central workspace.
        let mut i18n_changed = false;
        let mut jump_to_node: Option<String> = None;
        let mut viewer = EditorTabViewer {
            workspace: self.workspace.as_mut(),
            play_session: self.play_session.as_mut(),
            viewport: &mut self.viewport,
            story_graph: &mut self.story_graph,
            ui_designer: &mut self.ui_designer,
            catalogs_panel: &mut self.catalogs_panel,
            assets_panel: &mut self.assets_panel,
            audio: &mut self.audio,
            script_panel: &mut self.script_panel,
            i18n_panel: &mut self.i18n_panel,
            selected_json_file: &mut self.selected_json_file,
            dbg_var_name: &mut self.dbg_var_name,
            dbg_var_value: &mut self.dbg_var_value,
            status_msg: &mut self.status_msg,
            i18n_changed: &mut i18n_changed,
            jump_to_node: &mut jump_to_node,
        };
        let style = theme::unity_dock_style(ui.style().as_ref());
        DockArea::new(&mut self.dock)
            .style(style)
            .show_inside(ui, &mut viewer);

        if i18n_changed {
            self.sync_localizer_to_play();
        }

        if self.new_project_dialog.open {
            let mut created_dir: Option<PathBuf> = None;
            let mut open = self.new_project_dialog.open;
            egui::Window::new("New Project")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Folder:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_project_dialog.target_dir)
                                .desired_width(260.0),
                        );
                        if ui.button("Browse...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.new_project_dialog.target_dir = dir.display().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Game ID:");
                        ui.text_edit_singleline(&mut self.new_project_dialog.game_id);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Title:");
                        ui.text_edit_singleline(&mut self.new_project_dialog.title);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Default locale:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_project_dialog.default_locale)
                                .desired_width(80.0),
                        );
                        ui.label("Extra locales (comma):");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_project_dialog.extra_locales)
                                .hint_text("ar, fr, ja")
                                .desired_width(120.0),
                        );
                    });
                    ui.checkbox(
                        &mut self.new_project_dialog.use_graph_file,
                        "Use visual graph.json instead of linear story.json",
                    );
                    ui.checkbox(
                        &mut self.new_project_dialog.overwrite,
                        "Allow overwriting a non-empty folder",
                    );
                    if let Some(err) = &self.new_project_dialog.error {
                        ui.colored_label(theme::STATUS_ERR, err);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Create & Open").clicked() {
                            let target = self.new_project_dialog.target_dir.trim();
                            if target.is_empty() {
                                self.new_project_dialog.error =
                                    Some("Choose a destination folder first.".to_string());
                            } else {
                                let extra_locales: Vec<String> = self
                                    .new_project_dialog
                                    .extra_locales
                                    .split(',')
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(ToOwned::to_owned)
                                    .collect();
                                let opts = NewProjectOptions {
                                    game_id: self.new_project_dialog.game_id.clone(),
                                    title: self.new_project_dialog.title.clone(),
                                    default_locale: self.new_project_dialog.default_locale.clone(),
                                    extra_locales,
                                    use_graph_file: self.new_project_dialog.use_graph_file,
                                    overwrite: self.new_project_dialog.overwrite,
                                };
                                let dir = PathBuf::from(target);
                                match Workspace::create(&dir, &opts) {
                                    Ok(_) => {
                                        created_dir = Some(dir);
                                        self.new_project_dialog.error = None;
                                    }
                                    Err(e) => {
                                        self.new_project_dialog.error = Some(e.to_string());
                                    }
                                }
                            }
                        }
                    });
                });
            self.new_project_dialog.open = open;
            if let Some(dir) = created_dir {
                self.new_project_dialog.open = false;
                self.open_project(dir);
            }
        }

        if let Some(node_name) = jump_to_node {
            if let Some(session) = &mut self.play_session {
                match session.jump_to_node_name(&node_name) {
                    Ok(_) => {
                        self.audio.sync_stage(session);
                        self.viewport.mark_dirty();
                        self.status_msg = format!("Jumped Play Mode to '{node_name}'");
                    }
                    Err(e) => self.status_msg = format!("Jump failed: {e}"),
                }
            }
        }
    }
}

struct EditorTabViewer<'a> {
    workspace: Option<&'a mut Workspace>,
    play_session: Option<&'a mut PlaySession>,
    viewport: &'a mut ViewportState,
    story_graph: &'a mut StoryGraphPanel,
    ui_designer: &'a mut UiDesignerPanel,
    catalogs_panel: &'a mut CatalogsPanel,
    assets_panel: &'a mut AssetsPanel,
    audio: &'a mut EditorAudio,
    script_panel: &'a mut ScriptPanelState,
    i18n_panel: &'a mut I18nPanelState,
    selected_json_file: &'a mut String,
    dbg_var_name: &'a mut String,
    dbg_var_value: &'a mut String,
    status_msg: &'a mut String,
    i18n_changed: &'a mut bool,
    jump_to_node: &'a mut Option<String>,
}

impl TabViewer for EditorTabViewer<'_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(tab.title())
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            EditorTab::Hierarchy => {
                if let Some(ws) = &self.workspace {
                    let active_node = self
                        .play_session
                        .as_deref()
                        .and_then(PlaySession::active_node_name);
                    egui::ScrollArea::vertical()
                        .id_salt("unity_hierarchy_scroll")
                        .show(ui, |ui| {
                            ui.strong(ws.summary().game_id.as_str());
                            ui.colored_label(
                                theme::TEXT_MUTED,
                                format!("Entry: {}", ws.summary().entry_label),
                            );
                            ui.separator();
                            egui::CollapsingHeader::new(format!(
                                "Story Labels ({})",
                                ws.graph().labels.len()
                            ))
                            .default_open(true)
                            .show(ui, |ui| {
                                for lbl in &ws.graph().labels {
                                    let is_active =
                                        active_node.as_deref() == Some(lbl.target.as_str());
                                    if ui
                                        .selectable_label(is_active, format!("▸ {}", lbl.name))
                                        .on_hover_text(format!("Jump to node '{}'", lbl.target))
                                        .clicked()
                                    {
                                        *self.jump_to_node = Some(lbl.target.clone());
                                    }
                                }
                            });
                            egui::CollapsingHeader::new(format!(
                                "Locales ({})",
                                ws.i18n().locales().len()
                            ))
                            .default_open(true)
                            .show(ui, |ui| {
                                for code in ws.i18n().locales() {
                                    let dir = match vn_i18n::Locale::new(code).direction() {
                                        vn_i18n::Direction::Rtl => "RTL",
                                        vn_i18n::Direction::Ltr => "LTR",
                                    };
                                    ui.monospace(format!("  {code} ({dir})"));
                                }
                            });
                            egui::CollapsingHeader::new(format!(
                                "Project Files ({})",
                                ws.text_buffers().len()
                            ))
                            .default_open(false)
                            .show(ui, |ui| {
                                for rel in ws.text_buffers().keys() {
                                    if ui
                                        .selectable_label(self.selected_json_file == rel, rel)
                                        .clicked()
                                    {
                                        *self.selected_json_file = rel.clone();
                                    }
                                }
                            });
                        });
                } else {
                    ui.colored_label(theme::TEXT_MUTED, "No project open.");
                }
            }
            EditorTab::Viewport => {
                let locales: Vec<String> = self
                    .workspace
                    .as_ref()
                    .map(|w| w.i18n().locales().to_vec())
                    .unwrap_or_default();
                self.viewport.show(
                    ui,
                    self.play_session.as_deref_mut(),
                    &locales,
                    self.status_msg,
                );
            }
            EditorTab::StoryGraph => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    if let Some(target) =
                        self.story_graph
                            .show(ui, ws, self.play_session.as_deref(), self.status_msg)
                    {
                        *self.jump_to_node = Some(target);
                    }
                } else {
                    ui.label("Open a project to view its Story Graph.");
                }
            }
            EditorTab::UiDesigner => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    self.ui_designer
                        .show(ui, ws, self.play_session.as_deref(), self.status_msg);
                } else {
                    ui.label("Open a project to design UI screens.");
                }
            }
            EditorTab::RhaiScripts => {
                self.script_panel.show(ui, self.play_session.as_deref_mut());
            }
            EditorTab::Localization => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    if self.i18n_panel.show(ui, ws, self.status_msg) {
                        *self.i18n_changed = true;
                    }
                } else {
                    ui.label("Open a project to edit localization tables.");
                }
            }
            EditorTab::Catalogs => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    self.catalogs_panel
                        .show(ui, ws, self.play_session.as_deref(), self.status_msg);
                } else {
                    ui.label("Open a project to edit catalogs.");
                }
            }
            EditorTab::Assets => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    self.assets_panel.show(ui, ws, self.audio, self.status_msg);
                } else {
                    ui.label("Open a project to inspect assets & export.");
                }
            }
            EditorTab::Problems => {
                if let Some(ws) = &self.workspace {
                    let items = ws.diagnostics().items();
                    if items.is_empty() {
                        ui.colored_label(
                            Color32::from_rgb(100, 195, 115),
                            "No errors or warnings.",
                        );
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for d in items {
                                let color = match d.severity {
                                    Severity::Error => Color32::from_rgb(235, 95, 95),
                                    Severity::Warning => Color32::from_rgb(230, 180, 75),
                                };
                                ui.colored_label(
                                    color,
                                    format!(
                                        "[{}] {} ({}:{}:{}) {}",
                                        d.code, d.file, d.line, d.column, d.path, d.message
                                    ),
                                );
                            }
                        });
                    }
                } else {
                    ui.label("No project open.");
                }
            }
            EditorTab::Debugger => {
                if let Some(session) = self.play_session.as_deref_mut() {
                    ui.label(format!("Mode: {:?}", session.engine().mode()));
                    ui.monospace(format!(
                        "undo: {} | redo: {} | hash: 0x{:016x}",
                        session.engine().undo_len(),
                        session.engine().redo_len(),
                        session.engine().state_hash()
                    ));
                    ui.separator();
                    ui.strong("Override Variable");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(self.dbg_var_name)
                                .hint_text("var_name")
                                .desired_width(120.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(self.dbg_var_value)
                                .hint_text("value (int/bool/str)")
                                .desired_width(110.0),
                        );
                        if ui.button("Set").clicked() {
                            let name = self.dbg_var_name.trim();
                            let raw = self.dbg_var_value.trim();
                            match session.set_var_override_str(name, raw) {
                                Ok(()) => {
                                    *self.status_msg = format!("Set {name} = {raw}");
                                }
                                Err(e) => *self.status_msg = format!("Override error: {e}"),
                            }
                        }
                    });
                    ui.separator();
                    ui.strong("GameState Variables (click to edit)");
                    let vars = session.inspect_vars();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (name, val) in vars {
                            ui.horizontal(|ui| {
                                if ui.small_button(&name).clicked() {
                                    *self.dbg_var_name = name.clone();
                                    *self.dbg_var_value = val.clone();
                                }
                                ui.label("=");
                                ui.monospace(val);
                            });
                        }
                    });
                } else {
                    ui.label("No active play session.");
                }
            }
            EditorTab::JsonFiles => {
                if let Some(ws) = self.workspace.as_deref_mut() {
                    let keys: Vec<String> = ws.text_buffers().keys().cloned().collect();
                    ui.horizontal(|ui| {
                        ui.label("File:");
                        egui::ComboBox::from_id_salt("json_file_select")
                            .selected_text(self.selected_json_file.as_str())
                            .show_ui(ui, |ui| {
                                for k in &keys {
                                    ui.selectable_value(
                                        self.selected_json_file,
                                        k.clone(),
                                        k.as_str(),
                                    );
                                }
                            });
                    });
                    if let Some(orig) = ws.text_buffers().get(self.selected_json_file).cloned() {
                        let mut text = orig.clone();
                        let resp = egui::ScrollArea::vertical()
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut text)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(20),
                                )
                            })
                            .inner;
                        if resp.changed() {
                            let _ = ws.execute(EditorCommand::EditTextBuffer {
                                rel_path: self.selected_json_file.clone(),
                                before: orig,
                                after: text,
                            });
                        }
                    }
                } else {
                    ui.label("No project open.");
                }
            }
        }
    }
}

fn load_dock_preset(project_dir: &std::path::Path) -> DockPreset {
    let path = project_dir.join(".vn-editor").join("layout.json");
    let Ok(bytes) = std::fs::read(&path) else {
        return DockPreset::PlayAndDebug;
    };
    let Ok(parsed) = vn_tools::json::parse_json_bytes("layout.json", &bytes) else {
        return DockPreset::PlayAndDebug;
    };
    parsed
        .as_object()
        .and_then(|o| o.get("preset"))
        .and_then(|e| e.value.as_str())
        .map(DockPreset::parse)
        .unwrap_or(DockPreset::PlayAndDebug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_preset_roundtrips_and_defaults_safely() {
        for preset in [
            DockPreset::PlayAndDebug,
            DockPreset::StoryGraph,
            DockPreset::Localization,
        ] {
            assert_eq!(DockPreset::parse(preset.as_str()), preset);
            let _dock = preset.build();
        }
        assert_eq!(DockPreset::parse("unknown"), DockPreset::PlayAndDebug);
    }
}
