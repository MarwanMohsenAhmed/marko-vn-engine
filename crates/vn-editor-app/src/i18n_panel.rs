//! Virtualized multilingual localization table panel supporting arbitrary BCP-47 locales
//! (Arabic RTL, English, French, Simplified/Traditional Chinese, Japanese, Korean, Russian, etc.)
//! plus lossless CSV and JSON round-trip export/import.

use egui::{Align, Color32, Layout, Ui};
use egui_extras::{Column, TableBuilder};
use vn_editor_core::{EditorCommand, I18nDoc, I18nFilter, I18nRowStatus, Workspace};
use vn_i18n::{plural_category, Direction, Locale};

/// UI state for the multilingual i18n table panel.
#[derive(Debug, Default)]
pub struct I18nPanelState {
    filter: I18nFilter,
    new_locale: String,
    new_key: String,
    plural_sample_n: u64,
}

impl I18nPanelState {
    /// Renders the multilingual localization editor table.
    ///
    /// Returns `true` if any translation changed (so PlaySession can hot-reload).
    pub fn show(&mut self, ui: &mut Ui, ws: &mut Workspace, status_msg: &mut String) -> bool {
        let mut changed = false;

        // Top toolbar: search, filters, add locale, add key, CSV/JSON round-trip.
        ui.horizontal_wrapped(|ui| {
            ui.label("Search:");
            ui.add(egui::TextEdit::singleline(&mut self.filter.query).desired_width(160.0));
            ui.checkbox(&mut self.filter.only_missing, "Missing only");
            ui.checkbox(
                &mut self.filter.only_placeholder_errors,
                "Placeholder errors",
            );

            ui.separator();
            ui.label("Add locale:");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_locale)
                    .hint_text("fr, zh-Hans, ja...")
                    .desired_width(105.0),
            );
            if ui.button("+ Locale").clicked() && !self.new_locale.trim().is_empty() {
                let code = self.new_locale.trim().to_string();
                match ws.add_locale(&code) {
                    Ok(true) => {
                        *status_msg = format!("Added locale '{code}'");
                        self.new_locale.clear();
                        changed = true;
                    }
                    Ok(false) => *status_msg = format!("Locale '{code}' already exists"),
                    Err(e) => *status_msg = format!("{e}"),
                }
            }

            ui.separator();
            ui.label("Add key:");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_key)
                    .hint_text("menu.start")
                    .desired_width(115.0),
            );
            if ui.button("+ Key").clicked() && !self.new_key.trim().is_empty() {
                let key = self.new_key.trim().to_string();
                let default_loc = ws.summary().default_locale.clone();
                if ws
                    .execute(EditorCommand::AddI18nKey {
                        key: key.clone(),
                        locale: default_loc,
                        value: String::new(),
                    })
                    .is_ok()
                {
                    *status_msg = format!("Added key '{key}'");
                    self.new_key.clear();
                    changed = true;
                }
            }

            ui.separator();
            if ui.button("Export CSV...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("translations.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                {
                    let csv = ws.i18n().export_csv();
                    match vn_tools::write_atomic_bytes(&path, csv.as_bytes()) {
                        Ok(()) => *status_msg = format!("Exported CSV to {}", path.display()),
                        Err(e) => *status_msg = format!("CSV export failed: {e}"),
                    }
                }
            }
            if ui.button("Import CSV...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|raw| ws.i18n_mut().import_csv(&raw).map_err(|e| e.to_string()))
                    {
                        Ok(rep) => {
                            changed = true;
                            *status_msg = format!(
                                "CSV imported: {} updated, {} unchanged, {} missing key(s), {} extra key(s), {} warning(s)",
                                rep.updated_cells,
                                rep.unchanged_cells,
                                rep.missing_keys.len(),
                                rep.extra_keys.len(),
                                rep.placeholder_warnings.len()
                            );
                        }
                        Err(e) => *status_msg = format!("CSV import failed: {e}"),
                    }
                }
            }
            if ui.button("Export JSON...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("translations.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                {
                    let json = ws.i18n().export_bundle_json();
                    match vn_tools::write_json_atomic(&path, &json) {
                        Ok(()) => *status_msg = format!("Exported JSON to {}", path.display()),
                        Err(e) => *status_msg = format!("JSON export failed: {e}"),
                    }
                }
            }
            if ui.button("Import JSON...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|raw| {
                            ws.i18n_mut()
                                .import_bundle_json(&raw)
                                .map_err(|e| e.to_string())
                        }) {
                        Ok(rep) => {
                            changed = true;
                            *status_msg = format!(
                                "JSON imported: {} updated, {} unchanged, {} missing key(s), {} extra key(s), {} warning(s)",
                                rep.updated_cells,
                                rep.unchanged_cells,
                                rep.missing_keys.len(),
                                rep.extra_keys.len(),
                                rep.placeholder_warnings.len()
                            );
                        }
                        Err(e) => *status_msg = format!("JSON import failed: {e}"),
                    }
                }
            }
        });

        // Plural category preview helper across all loaded locales.
        ui.horizontal_wrapped(|ui| {
            ui.label("CLDR plural preview n =");
            ui.add(egui::DragValue::new(&mut self.plural_sample_n).range(0..=10_000_000));
            for loc_code in ws.i18n().locales() {
                let cat = plural_category(&Locale::new(loc_code), self.plural_sample_n);
                ui.monospace(format!("{loc_code}:{cat:?}"));
            }
        });

        ui.separator();

        let locales: Vec<String> = ws.i18n().locales().to_vec();
        let rows = ws.i18n().filtered_rows(&self.filter);
        let total = rows.len();
        ui.label(format!(
            "Showing {total} / {} keys across {} locale(s)",
            ws.i18n().key_count(),
            locales.len()
        ));

        let mut pending_edit: Option<EditorCommand> = None;

        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(64.0).at_least(52.0).resizable(false)) // Status
            .column(Column::initial(220.0).at_least(120.0)); // Key

        for _ in &locales {
            builder = builder.column(Column::remainder().at_least(200.0).clip(true));
        }

        builder
            .header(24.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Status");
                });
                header.col(|ui| {
                    ui.strong("Key");
                });
                for loc in &locales {
                    let dir = match I18nDoc::direction_for(loc) {
                        Direction::Rtl => "RTL",
                        Direction::Ltr => "LTR",
                    };
                    header.col(|ui| {
                        ui.strong(format!("{loc} ({dir})"));
                    });
                }
            })
            .body(|body| {
                body.rows(28.0, total, |mut row| {
                    let item = &rows[row.index()];
                    row.col(|ui| match item.status {
                        I18nRowStatus::Ok => {
                            ui.colored_label(Color32::from_rgb(90, 195, 110), "OK");
                        }
                        I18nRowStatus::Missing => {
                            ui.colored_label(Color32::from_rgb(230, 175, 75), "MISS");
                        }
                        I18nRowStatus::PlaceholderError => {
                            ui.colored_label(Color32::from_rgb(230, 90, 90), "ARGS!");
                        }
                    });
                    row.col(|ui| {
                        ui.monospace(&item.key);
                    });

                    for loc in &locales {
                        let is_rtl = I18nDoc::direction_for(loc) == Direction::Rtl;
                        let existing = ws.i18n().get(&item.key, loc).map(ToOwned::to_owned);
                        let mut buf = existing.clone().unwrap_or_default();
                        row.col(|ui| {
                            let resp = if is_rtl {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut buf)
                                            .desired_width(ui.available_width()),
                                    )
                                })
                                .inner
                            } else {
                                ui.add(
                                    egui::TextEdit::singleline(&mut buf)
                                        .desired_width(ui.available_width()),
                                )
                            };
                            if resp.changed() {
                                let after = if buf.is_empty() { None } else { Some(buf) };
                                pending_edit = Some(EditorCommand::EditI18nCell {
                                    key: item.key.clone(),
                                    locale: loc.clone(),
                                    before: existing,
                                    after,
                                });
                            }
                        });
                    }
                });
            });

        if let Some(cmd) = pending_edit {
            if ws.execute(cmd).is_ok() {
                changed = true;
            }
        }

        changed
    }
}
