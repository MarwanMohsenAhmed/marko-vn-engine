//! Schema-driven Catalog Editors (`actors.json`, `world.json`, `sim.json`, `achievements.json`)
//! including an interactive 6-layer doll preview & budget indicator (`Phase 6`).

use egui::{Color32, CornerRadius, Rect, Stroke, StrokeKind, Ui, Vec2};
use vn_editor_core::{CatalogsDoc, PlaySession, Workspace, MAX_DOLL_LAYERS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CatalogTab {
    Actors,
    World,
    Sim,
    Achievements,
}

/// Persistent UI state for the Catalogs editor tab.
pub struct CatalogsPanel {
    doc: CatalogsDoc,
    loaded_project: String,
    active_tab: CatalogTab,
    selected_actor: usize,
    selected_outfit: usize,
    selected_pose: usize,
}

impl Default for CatalogsPanel {
    fn default() -> Self {
        Self {
            doc: CatalogsDoc::default(),
            loaded_project: String::new(),
            active_tab: CatalogTab::Actors,
            selected_actor: 0,
            selected_outfit: 0,
            selected_pose: 0,
        }
    }
}

impl CatalogsPanel {
    /// Clears cached catalog state when opening another project.
    pub fn reset(&mut self) {
        self.loaded_project.clear();
        self.selected_actor = 0;
        self.selected_outfit = 0;
        self.selected_pose = 0;
    }

    fn ensure_loaded(&mut self, ws: &Workspace) {
        if self.loaded_project == ws.summary().game_id {
            return;
        }
        self.loaded_project = ws.summary().game_id.clone();
        if let Ok(doc) = CatalogsDoc::load_from_project(ws.root()) {
            self.doc = doc;
            self.selected_actor = 0;
            self.selected_outfit = 0;
            self.selected_pose = 0;
        }
    }

    /// Renders the 4 catalog sub-tabs with live multilingual key resolution and save actions.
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
        let def_loc = ws.summary().default_locale.clone();

        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.active_tab, CatalogTab::Actors, "Actors");
            ui.selectable_value(&mut self.active_tab, CatalogTab::World, "World");
            ui.selectable_value(&mut self.active_tab, CatalogTab::Sim, "Sim / Economy");
            ui.selectable_value(
                &mut self.active_tab,
                CatalogTab::Achievements,
                "Achievements",
            );
            ui.separator();
            if ui.button("Reload").clicked() {
                match CatalogsDoc::load_from_project(ws.root()) {
                    Ok(doc) => {
                        self.doc = doc;
                        *status_msg = "Reloaded catalogs from disk".to_string();
                    }
                    Err(e) => *status_msg = format!("Catalog reload failed: {e}"),
                }
            }
            let warnings = self.doc.doll_layer_budget_warnings();
            if !warnings.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(235, 95, 95),
                    format!("{} layer cap warning(s)", warnings.len()),
                );
            }
        });
        ui.separator();

        match self.active_tab {
            CatalogTab::Actors => self.show_actors(ui, ws, &active_locale, &def_loc, status_msg),
            CatalogTab::World => self.show_world(ui, ws, &active_locale, &def_loc, status_msg),
            CatalogTab::Sim => self.show_sim(ui, ws, &active_locale, &def_loc, status_msg),
            CatalogTab::Achievements => {
                self.show_achievements(ui, ws, &active_locale, &def_loc, status_msg)
            }
        }
    }

    fn resolve_label(ws: &Workspace, key: &str, active_locale: &str, def_loc: &str) -> String {
        ws.i18n()
            .get(key, active_locale)
            .or_else(|| ws.i18n().get(key, def_loc))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| key.to_string())
    }

    fn show_actors(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        active_locale: &str,
        def_loc: &str,
        status_msg: &mut String,
    ) {
        if self.doc.actors.is_empty() {
            ui.weak("No actors found in catalogs/actors.json.");
            return;
        }
        if self.selected_actor >= self.doc.actors.len() {
            self.selected_actor = 0;
        }
        let actor_labels: Vec<(String, String)> = self
            .doc
            .actors
            .iter()
            .map(|a| {
                (
                    a.id.clone(),
                    Self::resolve_label(ws, &a.name_key, active_locale, def_loc),
                )
            })
            .collect();
        let mut save_actors = false;
        ui.horizontal_top(|ui| {
            // Actor list.
            ui.vertical(|ui| {
                ui.set_width(180.0);
                ui.strong("Actors");
                for (i, (id, display)) in actor_labels.iter().enumerate() {
                    if ui
                        .selectable_label(self.selected_actor == i, format!("{display} ({id})"))
                        .clicked()
                    {
                        self.selected_actor = i;
                        self.selected_outfit = 0;
                        self.selected_pose = 0;
                    }
                }
                ui.separator();
                if ui.button("Save actors.json").clicked() {
                    save_actors = true;
                }
            });
            ui.separator();

            // Actor details & 6-layer doll preview card.
            let display = actor_labels[self.selected_actor].1.clone();
            let actor = &mut self.doc.actors[self.selected_actor];
            ui.vertical(|ui| {
                ui.heading(format!("{display}  [{}]", actor.id));
                ui.horizontal(|ui| {
                    ui.label("name_key:");
                    ui.text_edit_singleline(&mut actor.name_key);
                });
                ui.horizontal(|ui| {
                    ui.label("default_outfit:");
                    ui.text_edit_singleline(&mut actor.default_outfit);
                    ui.label("default_pose:");
                    ui.text_edit_singleline(&mut actor.default_pose);
                });
                ui.horizontal(|ui| {
                    ui.label("default_location:");
                    ui.text_edit_singleline(&mut actor.default_location);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Outfit preview:");
                    for (oi, outfit) in actor.outfits.iter().enumerate() {
                        if ui
                            .selectable_label(self.selected_outfit == oi, &outfit.id)
                            .clicked()
                        {
                            self.selected_outfit = oi;
                        }
                    }
                    ui.separator();
                    ui.label("Pose:");
                    for (pi, (pid, _)) in actor.poses.iter().enumerate() {
                        if ui.selectable_label(self.selected_pose == pi, pid).clicked() {
                            self.selected_pose = pi;
                        }
                    }
                });

                if let Some(outfit) = actor.outfits.get(self.selected_outfit) {
                    let count = outfit.layers.len();
                    let ok = count <= MAX_DOLL_LAYERS;
                    ui.colored_label(
                        if ok {
                            Color32::from_rgb(95, 200, 120)
                        } else {
                            Color32::from_rgb(235, 95, 95)
                        },
                        format!("Doll layer stack: {count} / {MAX_DOLL_LAYERS} layers"),
                    );

                    // Visual layered doll stack diagram.
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(280.0, 180.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(36, 40, 48));
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, Color32::from_gray(90)),
                        StrokeKind::Inside,
                    );
                    for (idx, layer) in outfit.layers.iter().enumerate() {
                        let y = rect.bottom() - 28.0 - (idx as f32 * 24.0);
                        let layer_rect = Rect::from_min_max(
                            egui::pos2(rect.left() + 14.0, y),
                            egui::pos2(rect.right() - 14.0, y + 20.0),
                        );
                        painter.rect_filled(
                            layer_rect,
                            CornerRadius::same(4),
                            Color32::from_rgb(65 + (idx as u8 * 18) % 100, 110, 155),
                        );
                        painter.text(
                            layer_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("z={} {} → {}", layer.z, layer.slot, layer.asset),
                            egui::FontId::proportional(11.0),
                            Color32::WHITE,
                        );
                    }
                    if let Some((pid, passet)) = actor.poses.get(self.selected_pose) {
                        painter.text(
                            egui::pos2(rect.center().x, rect.top() + 14.0),
                            egui::Align2::CENTER_CENTER,
                            format!("pose: {pid} ({passet})"),
                            egui::FontId::proportional(11.0),
                            Color32::LIGHT_GRAY,
                        );
                    }
                }
                if !actor.stats.is_empty() {
                    ui.separator();
                    ui.strong("Stats");
                    for (sid, min, max, def) in &actor.stats {
                        ui.monospace(format!("  {sid}: default={def} [{min}..={max}]"));
                    }
                }
            });
        });

        if save_actors {
            let path = ws.root().join("catalogs").join("actors.json");
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|raw| self.doc.patch_actors_json(&raw).map_err(|e| e.to_string()))
                .and_then(|patched| {
                    vn_tools::write_json_atomic(&path, &patched).map_err(|e| e.to_string())
                }) {
                Ok(()) => {
                    let diags = ws.revalidate();
                    *status_msg = format!(
                        "Saved actors.json ({} errors, {} warnings)",
                        diags.error_count(),
                        diags.warning_count()
                    );
                }
                Err(e) => *status_msg = format!("actors.json save failed: {e}"),
            }
        }
    }

    fn show_world(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        active_locale: &str,
        def_loc: &str,
        status_msg: &mut String,
    ) {
        let mut save_world = false;
        if ui.button("Save world.json & Revalidate").clicked() {
            save_world = true;
        }
        ui.separator();
        let loc_names: Vec<String> = self
            .doc
            .locations
            .iter()
            .map(|l| Self::resolve_label(ws, &l.name_key, active_locale, def_loc))
            .collect();
        let quest_names: Vec<String> = self
            .doc
            .quests
            .iter()
            .map(|q| Self::resolve_label(ws, &q.title_key, active_locale, def_loc))
            .collect();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.strong(format!("Locations ({})", self.doc.locations.len()));
            for (loc, name) in self.doc.locations.iter_mut().zip(loc_names.iter()) {
                ui.horizontal_wrapped(|ui| {
                    ui.monospace(format!("{} ({name})", loc.id));
                    ui.label("bg:");
                    ui.add(
                        egui::TextEdit::singleline(&mut loc.background_asset).desired_width(140.0),
                    );
                    ui.label("key:");
                    ui.add(egui::TextEdit::singleline(&mut loc.name_key).desired_width(160.0));
                    ui.weak(format!("exits: {}", loc.exit_count));
                });
            }
            ui.separator();
            ui.strong(format!("Quests ({})", self.doc.quests.len()));
            for (q, title) in self.doc.quests.iter_mut().zip(quest_names.iter()) {
                ui.horizontal_wrapped(|ui| {
                    ui.monospace(format!("{} ({title})", q.id));
                    ui.label("title_key:");
                    ui.add(egui::TextEdit::singleline(&mut q.title_key).desired_width(180.0));
                    ui.weak(format!("{} stage(s)", q.stage_count));
                });
            }
            ui.separator();
            ui.label(format!(
                "Clues: {}  |  Triggers: {}",
                self.doc.clue_count, self.doc.trigger_count
            ));
        });
        if save_world {
            let path = ws.root().join("catalogs").join("world.json");
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|raw| self.doc.patch_world_json(&raw).map_err(|e| e.to_string()))
                .and_then(|patched| {
                    vn_tools::write_json_atomic(&path, &patched).map_err(|e| e.to_string())
                }) {
                Ok(()) => {
                    let diags = ws.revalidate();
                    *status_msg = format!(
                        "Saved world.json ({} errors, {} warnings)",
                        diags.error_count(),
                        diags.warning_count()
                    );
                }
                Err(e) => *status_msg = format!("world.json save failed: {e}"),
            }
        }
    }

    fn show_sim(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        active_locale: &str,
        def_loc: &str,
        status_msg: &mut String,
    ) {
        let mut save = false;
        ui.horizontal(|ui| {
            if ui.button("Save sim.json & Revalidate").clicked() {
                save = true;
            }
            ui.label(format!(
                "Recipes: {} | Shops: {} | Loot Tables: {}",
                self.doc.recipe_count, self.doc.shop_count, self.doc.loot_table_count
            ));
        });
        ui.separator();

        let sim_names: Vec<(String, String)> = self
            .doc
            .currencies
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    Self::resolve_label(ws, &c.name_key, active_locale, def_loc),
                )
            })
            .collect();
        let item_names: Vec<(String, String)> = self
            .doc
            .items
            .iter()
            .map(|it| {
                (
                    it.id.clone(),
                    Self::resolve_label(ws, &it.name_key, active_locale, def_loc),
                )
            })
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.strong("Currencies");
            for (c, (_, name)) in self.doc.currencies.iter_mut().zip(sim_names.iter()) {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{} ({name})", c.id));
                    ui.add(egui::DragValue::new(&mut c.default_balance).prefix("start: "));
                    ui.add(egui::DragValue::new(&mut c.max_balance).prefix("max: "));
                });
            }
            ui.separator();
            ui.strong("Items");
            for (it, (_, name)) in self.doc.items.iter_mut().zip(item_names.iter()) {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{} ({name})", it.id));
                    ui.add(egui::DragValue::new(&mut it.base_price).prefix("price: "));
                    ui.add(egui::DragValue::new(&mut it.default_count).prefix("start: "));
                    ui.add(egui::DragValue::new(&mut it.max_stack).prefix("max: "));
                });
            }
        });

        if save {
            let path = ws.root().join("catalogs").join("sim.json");
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|raw| self.doc.patch_sim_json(&raw).map_err(|e| e.to_string()))
                .and_then(|patched| {
                    vn_tools::write_json_atomic(&path, &patched).map_err(|e| e.to_string())
                }) {
                Ok(()) => {
                    let diags = ws.revalidate();
                    *status_msg = format!(
                        "Saved sim.json ({} errors, {} warnings)",
                        diags.error_count(),
                        diags.warning_count()
                    );
                }
                Err(e) => *status_msg = format!("sim.json save failed: {e}"),
            }
        }
    }

    fn show_achievements(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        active_locale: &str,
        def_loc: &str,
        status_msg: &mut String,
    ) {
        let mut save = false;
        if ui.button("Save achievements.json & Revalidate").clicked() {
            save = true;
        }
        ui.separator();
        let previews: Vec<String> = self
            .doc
            .achievements
            .iter()
            .map(|a| Self::resolve_label(ws, &a.title_key, active_locale, def_loc))
            .collect();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (ach, preview) in self.doc.achievements.iter_mut().zip(previews.iter()) {
                ui.group(|ui| {
                    ui.strong(format!("{} — {preview}", ach.id));
                    ui.horizontal(|ui| {
                        ui.label("title_key:");
                        ui.text_edit_singleline(&mut ach.title_key);
                    });
                    ui.horizontal(|ui| {
                        ui.label("condition:");
                        ui.add(egui::TextEdit::singleline(&mut ach.condition).desired_width(280.0));
                    });
                    ui.weak(format!("Rewards: {}", ach.reward_count));
                });
            }
        });
        if save {
            let path = ws.root().join("catalogs").join("achievements.json");
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|raw| {
                    self.doc
                        .patch_achievements_json(&raw)
                        .map_err(|e| e.to_string())
                })
                .and_then(|patched| {
                    vn_tools::write_json_atomic(&path, &patched).map_err(|e| e.to_string())
                }) {
                Ok(()) => {
                    let diags = ws.revalidate();
                    *status_msg = format!(
                        "Saved achievements.json ({} errors, {} warnings)",
                        diags.error_count(),
                        diags.warning_count()
                    );
                }
                Err(e) => *status_msg = format!("achievements.json save failed: {e}"),
            }
        }
    }
}
