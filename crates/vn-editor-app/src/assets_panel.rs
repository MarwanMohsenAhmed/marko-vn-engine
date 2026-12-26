//! Asset Browser, Weak-Android RAM/Dimension Budget Audit & Windows Export (`Phases 7 & 8a`).

use std::path::PathBuf;

use crate::audio::EditorAudio;
use egui::{Color32, Ui};
use vn_editor_core::{
    audit_project_assets, export_android_pack, export_web_pack, export_windows_bundle,
    BudgetLimits, BudgetReport, Workspace,
};

/// Persistent UI state for the Assets & Export tab.
#[derive(Default)]
pub struct AssetsPanel {
    loaded_project: String,
    report: Option<BudgetReport>,
    vn_app_exe_path: String,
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

    /// Renders asset inventory, audio preview buttons, budget status, and export buttons.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ws: &Workspace,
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
            ui.separator();
            if ui.button("Export Windows Folder...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let exe_opt = if self.vn_app_exe_path.trim().is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(self.vn_app_exe_path.trim()))
                    };
                    match export_windows_bundle(ws, &dir, exe_opt.as_deref(), &limits) {
                        Ok(res) => {
                            *status_msg = format!(
                                "Exported {} ({} + report){}",
                                dir.display(),
                                ws.summary().game_id,
                                if res.exe_path.is_some() {
                                    " + vn-app.exe"
                                } else {
                                    ""
                                }
                            );
                        }
                        Err(e) => *status_msg = format!("Export blocked: {e}"),
                    }
                }
            }
            if ui.button("Export Web Pack...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    match export_web_pack(ws, &dir, &limits) {
                        Ok(_) => *status_msg = format!("Exported Web pack to {}", dir.display()),
                        Err(e) => *status_msg = format!("Web export blocked: {e}"),
                    }
                }
            }
            if ui.button("Export Android Pack...").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    match export_android_pack(ws, &dir, &limits) {
                        Ok(_) => {
                            *status_msg = format!("Exported Android pack to {}", dir.display());
                        }
                        Err(e) => *status_msg = format!("Android export blocked: {e}"),
                    }
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("Optional vn-app.exe:");
            ui.add(egui::TextEdit::singleline(&mut self.vn_app_exe_path).desired_width(300.0));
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
                format!(
                    "{} stub/placeholder warning(s) (non-blocking for slice)",
                    report.warnings.len()
                ),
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
                            ui.colored_label(Color32::from_rgb(230, 180, 75), "Stub");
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
