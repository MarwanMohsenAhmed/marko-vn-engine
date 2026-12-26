//! Asset Browser, Path-Jailed Asset Import, Weak-Android Budget Audit & Real Windows Export.

use std::path::PathBuf;

use crate::audio::EditorAudio;
use egui::{Color32, Ui};
use vn_editor_core::{
    audit_project_assets, build_and_export_windows_package, import_asset, BudgetLimits,
    BudgetReport, WindowsBuildOptions, Workspace,
};

/// Persistent UI state for the Assets & Export tab.
pub struct AssetsPanel {
    loaded_project: String,
    report: Option<BudgetReport>,
    vn_app_exe_path: String,
    release_build: bool,
}

impl Default for AssetsPanel {
    fn default() -> Self {
        Self {
            loaded_project: String::new(),
            report: None,
            vn_app_exe_path: String::new(),
            release_build: true,
        }
    }
}

impl AssetsPanel {
    /// Clears cached audit state when opening another project.
    pub fn reset(&mut self) {
        self.loaded_project.clear();
        self.report = None;
    }

    fn ensure_loaded(&mut self, ws: &Workspace) {
        if self.loaded_project != ws.summary().game_id {
            self.loaded_project = ws.summary().game_id.clone();
            self.report = Some(audit_project_assets(ws.root(), &BudgetLimits::default()));
        }
    }

    /// Renders asset inventory, asset import, audio preview, budget status, and export controls.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        audio: &mut EditorAudio,
        status_msg: &mut String,
    ) {
        self.ensure_loaded(ws);
        let limits = BudgetLimits::default();

        ui.horizontal_wrapped(|ui| {
            if ui.button("Rescan Assets").clicked() {
                self.report = Some(audit_project_assets(ws.root(), &limits));
                *status_msg = "Rescanned assets and weak-device budgets".to_string();
            }
            if ui.button("Import Asset...").clicked() {
                if let Some(src) = rfd::FileDialog::new()
                    .add_filter("VN Assets", &["png", "webp", "jpg", "jpeg", "ogg", "wav"])
                    .pick_file()
                {
                    match import_asset(ws.root(), &src, None, None, &limits) {
                        Ok(imported) => {
                            self.report = Some(audit_project_assets(ws.root(), &limits));
                            let _ = ws.revalidate();
                            *status_msg = format!(
                                "Imported '{}' -> {} ({}, {} B)",
                                imported.id, imported.rel_path, imported.kind, imported.file_bytes
                            );
                        }
                        Err(e) => *status_msg = format!("Asset import rejected: {e}"),
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut self.release_build, "Release");
            if ui.button("Build & Export Windows...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let prebuilt_exe = if self.vn_app_exe_path.trim().is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(self.vn_app_exe_path.trim()))
                    };
                    let opts = WindowsBuildOptions {
                        cargo_manifest_dir: None,
                        prebuilt_exe,
                        release: self.release_build,
                        target: None,
                        include_assets_dir: true,
                    };
                    match build_and_export_windows_package(ws, &dir, &opts, &limits) {
                        Ok(res) => {
                            *status_msg = format!(
                                "Exported runnable Windows package '{}' to {} (exe={}, {} assets)",
                                ws.summary().game_id,
                                dir.display(),
                                res.exe_path
                                    .as_ref()
                                    .and_then(|p| p.file_name())
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("none"),
                                res.copied_assets_count
                            );
                        }
                        Err(e) => *status_msg = format!("Windows export failed: {e}"),
                    }
                }
            }
            ui.add_enabled(false, egui::Button::new("Web Export (Unsupported)"))
                .on_disabled_hover_text(
                    "No runnable WASM/WebGPU player runtime exists yet; empty HTML shells are disabled.",
                );
            ui.add_enabled(false, egui::Button::new("Android APK (Unsupported)"))
                .on_disabled_hover_text(
                    "No runnable Android Gradle/JNI player shell exists yet; stub build scripts are disabled.",
                );
        });

        ui.horizontal(|ui| {
            ui.label("Prebuilt vn-app.exe (optional; empty = cargo build):");
            ui.add(egui::TextEdit::singleline(&mut self.vn_app_exe_path).desired_width(280.0));
            if ui.button("Browse...").clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("Executable", &["exe"])
                    .pick_file()
                {
                    self.vn_app_exe_path = f.display().to_string();
                }
            }
        });
        ui.separator();

        let Some(report) = &self.report else {
            return;
        };

        // Summary bar.
        let rgba_mib = report.total_est_rgba_bytes as f64 / (1024.0 * 1024.0);
        let cap_mib = limits.max_total_rgba_bytes as f64 / (1024.0 * 1024.0);
        let disk_kib = report.total_disk_bytes as f64 / 1024.0;
        ui.horizontal_wrapped(|ui| {
            if report.passed() {
                ui.colored_label(Color32::from_rgb(95, 200, 120), "BUDGET GATE: PASS");
            } else {
                ui.colored_label(
                    Color32::from_rgb(235, 95, 95),
                    format!("BUDGET GATE: FAIL ({})", report.violations.len()),
                );
            }
            ui.separator();
            ui.monospace(format!(
                "{} file(s) | Disk: {disk_kib:.1} KiB | Est. RGBA RAM: {rgba_mib:.2} / {cap_mib:.0} MiB",
                report.assets.len()
            ));
        });

        for v in &report.violations {
            ui.colored_label(Color32::from_rgb(235, 95, 95), format!("ERROR: {v}"));
        }
        if !report.warnings.is_empty() {
            ui.colored_label(
                Color32::from_rgb(230, 180, 75),
                format!("{} invalid-header warning(s)", report.warnings.len()),
            );
        }
        ui.separator();

        // Asset table.
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("assets_grid")
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Path");
                    ui.strong("Kind");
                    ui.strong("Disk");
                    ui.strong("Dims");
                    ui.strong("Est. RAM");
                    ui.strong("Header");
                    ui.strong("Audio");
                    ui.end_row();

                    for a in &report.assets {
                        ui.monospace(&a.rel_path);
                        ui.label(&a.kind);
                        ui.monospace(format!("{} B", a.file_bytes));
                        match a.dimensions {
                            Some((w, h)) => ui.monospace(format!("{w}×{h}")),
                            None => ui.weak("-"),
                        };
                        if a.est_rgba_bytes > 0 {
                            ui.monospace(format!(
                                "{:.2} MiB",
                                a.est_rgba_bytes as f64 / (1024.0 * 1024.0)
                            ));
                        } else {
                            ui.weak("-");
                        }
                        if a.header_valid {
                            ui.colored_label(Color32::from_rgb(95, 200, 120), "OK");
                        } else {
                            ui.colored_label(Color32::from_rgb(230, 180, 75), "Invalid");
                        }
                        if a.kind == "audio" {
                            let is_playing = audio.last_preview() == Some(a.rel_path.as_str());
                            if is_playing {
                                if ui.small_button("■ Stop").clicked() {
                                    audio.stop_preview();
                                }
                            } else if ui.small_button("▶ Play").clicked() {
                                match audio.preview_file(&a.rel_path) {
                                    Ok(()) => *status_msg = format!("Previewing {}", a.rel_path),
                                    Err(e) => *status_msg = format!("Audio error: {e}"),
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    }
}
