//! Virtualized multilingual localization table panel supporting arbitrary BCP-47 locales
//! (Arabic RTL, English, French, Simplified/Traditional Chinese, Japanese, Korean, Russian, etc.)
//! plus lossless CSV and JSON round-trip export/import.

use egui::{Align, Color32, Layout, Ui};
use egui_extras::{Column, TableBuilder};
use vn_editor_core::{EditorCommand, I18nDoc, I18nFilter, I18nRowStatus, Workspace};
use vn_i18n::{plural_category, Direction, Locale};

/// Active cell edit buffer tracked across frames so IME preedit frames never
/// spam the undo stack, blur during preedit never commits half-composed text,
/// and switching directly from Cell A to Cell B never drops Cell A's edit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveCell {
    key: String,
    locale: String,
    live_text: String,
    /// Last text observed outside an active IME preedit.
    clean_text: String,
    original_before: Option<String>,
    ime_composing: bool,
}

/// Snapshot of a single widget's edit events on the current frame.
#[derive(Debug, Clone, Copy)]
struct CellFrameInput<'a> {
    key: &'a str,
    locale: &'a str,
    existing: Option<&'a str>,
    buf: &'a str,
    gained_focus: bool,
    has_focus: bool,
    changed: bool,
    lost_focus: bool,
    ime_composing: bool,
    ime_cancelled_on_blur: bool,
}

/// Pure state machine managing active cell edits, IME preedit safety, and cell switching.
#[derive(Debug, Default)]
struct CellEditTracker {
    active_cell: Option<ActiveCell>,
}

impl CellEditTracker {
    fn is_active(&self, key: &str, locale: &str) -> bool {
        self.active_cell
            .as_ref()
            .is_some_and(|c| c.key == key && c.locale == locale)
    }

    fn buffer_for(&self, key: &str, locale: &str, existing: Option<&str>) -> String {
        if let Some(c) = &self.active_cell {
            if c.key == key && c.locale == locale {
                return c.live_text.clone();
            }
        }
        existing.unwrap_or_default().to_string()
    }

    fn finalize_cell(cell: ActiveCell, discard_preedit: bool) -> Option<EditorCommand> {
        let committed_text = if discard_preedit || cell.ime_composing {
            cell.clean_text
        } else {
            cell.live_text
        };
        let after = if committed_text.is_empty() {
            None
        } else {
            Some(committed_text)
        };
        if after != cell.original_before {
            Some(EditorCommand::EditI18nCell {
                key: cell.key,
                locale: cell.locale,
                before: cell.original_before,
                after,
            })
        } else {
            None
        }
    }

    fn process_cell(&mut self, input: CellFrameInput<'_>) -> Option<EditorCommand> {
        let mut flushed_cmd: Option<EditorCommand> = None;
        let matches_active = self.is_active(input.key, input.locale);

        if (input.gained_focus || input.changed) && !matches_active {
            if let Some(prev) = self.active_cell.take() {
                flushed_cmd = Self::finalize_cell(prev, false);
            }
            let clean_text = if input.ime_composing || input.ime_cancelled_on_blur {
                input.existing.unwrap_or_default().to_string()
            } else {
                input.buf.to_string()
            };
            self.active_cell = Some(ActiveCell {
                key: input.key.to_string(),
                locale: input.locale.to_string(),
                live_text: input.buf.to_string(),
                clean_text,
                original_before: input.existing.map(ToOwned::to_owned),
                ime_composing: input.ime_composing,
            });
        }

        if let Some(cell) = self.active_cell.as_mut() {
            if cell.key == input.key && cell.locale == input.locale {
                if input.changed || input.has_focus || input.ime_composing {
                    cell.live_text.clear();
                    cell.live_text.push_str(input.buf);
                }
                cell.ime_composing = input.ime_composing;
                if !input.ime_composing && !input.ime_cancelled_on_blur {
                    cell.clean_text.clear();
                    cell.clean_text.push_str(input.buf);
                }
            }
        }

        let should_finalize_matching = self.is_active(input.key, input.locale)
            && !input.ime_composing
            && (input.lost_focus || (input.changed && !input.has_focus));

        if should_finalize_matching {
            if let Some(cell) = self.active_cell.take() {
                if let Some(cmd) = Self::finalize_cell(cell, input.ime_cancelled_on_blur) {
                    flushed_cmd = Some(cmd);
                }
            }
        }

        flushed_cmd
    }
}

/// UI state for the multilingual i18n table panel.
#[derive(Debug, Default)]
pub struct I18nPanelState {
    filter: I18nFilter,
    new_locale: String,
    new_key: String,
    plural_sample_n: u64,
    tracker: CellEditTracker,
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

        let mut pending_edits: Vec<EditorCommand> = Vec::new();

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
                        let mut buf = self.tracker.buffer_for(&item.key, loc, existing.as_deref());
                        row.col(|ui| {
                            let edit = crate::rtl_text::rtl_singleline_edit(
                                ui,
                                &mut buf,
                                is_rtl,
                                ui.available_width(),
                            );
                            if let Some(cmd) = self.tracker.process_cell(CellFrameInput {
                                key: &item.key,
                                locale: loc,
                                existing: existing.as_deref(),
                                buf: &buf,
                                gained_focus: edit.response.gained_focus(),
                                has_focus: edit.response.has_focus(),
                                changed: edit.response.changed(),
                                lost_focus: edit.response.lost_focus(),
                                ime_composing: edit.ime_composing,
                                ime_cancelled_on_blur: edit.ime_cancelled_on_blur,
                            }) {
                                pending_edits.push(cmd);
                            }
                        });
                    }
                });
            });

        for cmd in pending_edits {
            if ws.execute(cmd).is_ok() {
                changed = true;
            }
        }

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_cell_a_to_b_preserves_a_edit_regardless_of_iteration_order() {
        // Order 1: Cell B is visited BEFORE Cell A on the switch frame (the bug case where
        // naive active_cell overwrote A and then A's lost_focus took B).
        let mut tracker = CellEditTracker::default();

        // Frame 1: Focus and edit Cell A ("line.2", "ar").
        let edited_a = "\u{0633}\u{0644}\u{0627}\u{0645}";
        assert!(tracker
            .process_cell(CellFrameInput {
                key: "line.2",
                locale: "ar",
                existing: Some("\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}"),
                buf: edited_a,
                gained_focus: true,
                has_focus: true,
                changed: true,
                lost_focus: false,
                ime_composing: false,
                ime_cancelled_on_blur: false,
            })
            .is_none());

        // Frame 2: User clicks Cell B ("line.1", "ar"), which iterates BEFORE Cell A.
        let cmd_from_b = tracker.process_cell(CellFrameInput {
            key: "line.1",
            locale: "ar",
            existing: Some("orig_b"),
            buf: "orig_b",
            gained_focus: true,
            has_focus: true,
            changed: false,
            lost_focus: false,
            ime_composing: false,
            ime_cancelled_on_blur: false,
        });
        assert!(
            matches!(
                cmd_from_b,
                Some(EditorCommand::EditI18nCell {
                    ref key,
                    ref locale,
                    after: Some(ref after),
                    ..
                }) if key == "line.2" && locale == "ar" && after == edited_a
            ),
            "switching to B must flush and preserve A's pending edit, got {cmd_from_b:?}"
        );

        // Later on Frame 2: Cell A sees lost_focus — must NOT clobber Cell B's active session.
        let cmd_from_a = tracker.process_cell(CellFrameInput {
            key: "line.2",
            locale: "ar",
            existing: Some("\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}"),
            buf: "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}",
            gained_focus: false,
            has_focus: false,
            changed: false,
            lost_focus: true,
            ime_composing: false,
            ime_cancelled_on_blur: false,
        });
        assert!(cmd_from_a.is_none());
        assert!(
            tracker.is_active("line.1", "ar"),
            "Cell B must remain active after Cell A's lost_focus fires"
        );
    }

    #[test]
    fn switching_cell_a_to_b_top_to_bottom_commits_a_and_activates_b() {
        let mut tracker = CellEditTracker::default();
        assert!(tracker
            .process_cell(CellFrameInput {
                key: "line.1",
                locale: "en",
                existing: Some("old"),
                buf: "new_a",
                gained_focus: true,
                has_focus: true,
                changed: true,
                lost_focus: false,
                ime_composing: false,
                ime_cancelled_on_blur: false,
            })
            .is_none());

        // Frame 2: Cell A loses focus first, then Cell B gains focus.
        let cmd_a = tracker.process_cell(CellFrameInput {
            key: "line.1",
            locale: "en",
            existing: Some("old"),
            buf: "new_a",
            gained_focus: false,
            has_focus: false,
            changed: false,
            lost_focus: true,
            ime_composing: false,
            ime_cancelled_on_blur: false,
        });
        assert!(matches!(
            cmd_a,
            Some(EditorCommand::EditI18nCell {
                ref key,
                after: Some(ref after),
                ..
            }) if key == "line.1" && after == "new_a"
        ));

        let cmd_b = tracker.process_cell(CellFrameInput {
            key: "line.2",
            locale: "en",
            existing: Some("b_orig"),
            buf: "b_orig",
            gained_focus: true,
            has_focus: true,
            changed: false,
            lost_focus: false,
            ime_composing: false,
            ime_cancelled_on_blur: false,
        });
        assert!(cmd_b.is_none());
        assert!(tracker.is_active("line.2", "en"));
    }

    #[test]
    fn ime_preedit_never_commits_on_focus_loss_and_commits_after_real_commit() {
        let mut tracker = CellEditTracker::default();

        // Frame 1: Cell gains focus with active IME preedit.
        assert!(tracker
            .process_cell(CellFrameInput {
                key: "k1",
                locale: "ja",
                existing: Some("base"),
                buf: "baseka",
                gained_focus: true,
                has_focus: true,
                changed: true,
                lost_focus: false,
                ime_composing: true,
                ime_cancelled_on_blur: false,
            })
            .is_none());

        // Frame 2: Focus lost while preedit was still uncommitted -> must NOT commit "baseka".
        let blur_cmd = tracker.process_cell(CellFrameInput {
            key: "k1",
            locale: "ja",
            existing: Some("base"),
            buf: "baseka",
            gained_focus: false,
            has_focus: false,
            changed: false,
            lost_focus: true,
            ime_composing: false,
            ime_cancelled_on_blur: true,
        });
        assert!(
            blur_cmd.is_none(),
            "uncommitted IME preedit must never be committed on focus loss"
        );

        // Now test real IME commit followed by focus loss.
        assert!(tracker
            .process_cell(CellFrameInput {
                key: "k1",
                locale: "ja",
                existing: Some("base"),
                buf: "baseka",
                gained_focus: true,
                has_focus: true,
                changed: true,
                lost_focus: false,
                ime_composing: true,
                ime_cancelled_on_blur: false,
            })
            .is_none());

        // Frame N: IME commits final text while still focused.
        assert!(tracker
            .process_cell(CellFrameInput {
                key: "k1",
                locale: "ja",
                existing: Some("base"),
                buf: "base\u{304b}",
                gained_focus: false,
                has_focus: true,
                changed: true,
                lost_focus: false,
                ime_composing: false,
                ime_cancelled_on_blur: false,
            })
            .is_none());

        // Frame N+1: User blurs cell -> commits final committed text.
        let final_cmd = tracker.process_cell(CellFrameInput {
            key: "k1",
            locale: "ja",
            existing: Some("base"),
            buf: "base\u{304b}",
            gained_focus: false,
            has_focus: false,
            changed: false,
            lost_focus: true,
            ime_composing: false,
            ime_cancelled_on_blur: false,
        });
        assert!(matches!(
            final_cmd,
            Some(EditorCommand::EditI18nCell {
                ref key,
                after: Some(ref after),
                ..
            }) if key == "k1" && after == "base\u{304b}"
        ));
    }
}
