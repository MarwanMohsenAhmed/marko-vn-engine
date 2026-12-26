//! Dockable Rhai Script editor & live deterministic sandbox evaluator (`Phase 4` / `Phase C`).
//!
//! Uses the single canonical `PlaySession::eval_rhai` path (populated with real `GameState`,
//! `SimCatalog` currencies/items, clock `day`/`time_slot`, and `state_hash`) for both dry runs
//! and transactional commits — never an empty/dummy `ScriptSnapshot::default()`.

use egui::{Color32, Ui};
use vn_editor_core::PlaySession;
use vn_script::{compile_script, ScriptMutation};

const DEFAULT_SCRIPT: &str = r#"// Deterministic integer-only Rhai sandbox (no float, no OS/FS/clock).
let roll = rng_range(1, 6);
let bonus = if roll >= 4 { 20 } else { 5 };
add_currency("egp", bonus);
set_var("script_roll", roll);
bonus + roll
"#;

/// UI state for the live Rhai script node editor & dry-run evaluator.
pub struct ScriptPanelState {
    code: String,
    compile_error: Option<String>,
    last_result: Option<String>,
    last_mutations: Vec<String>,
}

impl Default for ScriptPanelState {
    fn default() -> Self {
        Self {
            code: DEFAULT_SCRIPT.to_string(),
            compile_error: None,
            last_result: None,
            last_mutations: Vec::new(),
        }
    }
}

impl ScriptPanelState {
    /// Renders the Rhai script editor, live AST check, dry-run evaluation, and transactional apply.
    pub fn show(&mut self, ui: &mut Ui, mut play_session: Option<&mut PlaySession>) {
        let has_session = play_session.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Rhai Deterministic Sandbox");
            ui.separator();
            if self.compile_error.is_some() {
                ui.colored_label(Color32::from_rgb(235, 95, 95), "Syntax error");
            } else {
                ui.colored_label(Color32::from_rgb(95, 200, 120), "AST OK");
            }
            if ui
                .add_enabled(has_session, egui::Button::new("Eval (Dry Run)"))
                .on_disabled_hover_text("Open a project with an active Play Session to evaluate")
                .clicked()
            {
                if let Some(session) = play_session.as_deref_mut() {
                    match session.eval_rhai(&self.code, false) {
                        Ok(out) => {
                            self.last_result = Some(format!(
                                "Dry Run Return: {:?}  |  Next RNG seed: 0x{:016x}  |  Live state unchanged",
                                out.value, out.next_rng_seed
                            ));
                            self.last_mutations = format_mutations(out.mutations);
                        }
                        Err(e) => {
                            self.last_result = Some(format!("Error: {e}"));
                            self.last_mutations.clear();
                        }
                    }
                }
            }
            if ui
                .add_enabled(has_session, egui::Button::new("Apply to Play"))
                .on_disabled_hover_text("Open a project with an active Play Session to apply")
                .clicked()
            {
                if let Some(session) = play_session {
                    match session.eval_rhai(&self.code, true) {
                        Ok(out) => {
                            self.last_result = Some(format!(
                                "Applied Return: {:?}  |  New state_hash: 0x{:016x}",
                                out.value,
                                session.engine().state_hash()
                            ));
                            self.last_mutations = format_mutations(out.mutations);
                        }
                        Err(e) => {
                            self.last_result = Some(format!("Apply failed (rolled back): {e}"));
                            self.last_mutations.clear();
                        }
                    }
                }
            }
        });

        if !has_session {
            ui.colored_label(
                Color32::from_rgb(230, 180, 75),
                "No active Play Session — open a valid project to evaluate against live GameState & SimCatalog.",
            );
        }

        let resp = egui::ScrollArea::vertical()
            .id_salt("rhai_editor_scroll")
            .max_height(260.0)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.code)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(12),
                )
            })
            .inner;

        if resp.changed() || self.compile_error.is_none() && self.last_result.is_none() {
            self.compile_error = compile_script(&self.code).err().map(|e| e.to_string());
        }

        if let Some(err) = &self.compile_error {
            ui.colored_label(Color32::from_rgb(235, 95, 95), err);
        }

        if let Some(res) = &self.last_result {
            ui.separator();
            ui.monospace(res);
        }
        if !self.last_mutations.is_empty() {
            ui.strong("Transactional Mutations:");
            for m in &self.last_mutations {
                ui.monospace(format!("  • {m}"));
            }
        }
    }
}

fn format_mutations(mutations: Vec<ScriptMutation>) -> Vec<String> {
    mutations
        .into_iter()
        .map(|m| match m {
            ScriptMutation::SetVar { name, value } => format!("set_var({name}, {value:?})"),
            ScriptMutation::AddVar { name, delta } => format!("add_var({name}, {delta:+})"),
            ScriptMutation::AddCurrency { currency, delta } => {
                format!("add_currency({currency}, {delta:+})")
            }
            ScriptMutation::GiveItem { item, count } => format!("give_item({item}, {count:+})"),
        })
        .collect()
}
