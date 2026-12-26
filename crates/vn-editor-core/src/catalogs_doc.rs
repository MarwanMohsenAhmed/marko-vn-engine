//! Lossless catalog document loader/editor (`actors.json`, `world.json`, `sim.json`,
//! `achievements.json`) backing the Phase 6 Catalog Editors & 6-layer doll preview.

use std::collections::BTreeMap;
use std::path::Path;

use vn_tools::json::{parse_json_str, write_json_str, JsonNumber, JsonValue, SpannedEntry};

use crate::workspace::EditorError;

/// Maximum recommended doll layers per outfit on weak Android devices.
pub const MAX_DOLL_LAYERS: usize = 6;

/// Single layer entry inside an actor outfit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DollLayerEntry {
    /// Logical slot name (`"body"`, `"hair"`, `"eyes"`, etc.).
    pub slot: String,
    /// Asset ID rendered in this slot.
    pub asset: String,
    /// Draw order (`z`).
    pub z: i64,
}

/// Outfit definition inside `catalogs/actors.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutfitEntry {
    /// Outfit identifier.
    pub id: String,
    /// Ordered doll layers.
    pub layers: Vec<DollLayerEntry>,
}

/// Actor record summary from `catalogs/actors.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorEntry {
    /// Actor ID.
    pub id: String,
    /// Localization key for display name.
    pub name_key: String,
    /// Default outfit ID.
    pub default_outfit: String,
    /// Default pose ID.
    pub default_pose: String,
    /// Default location ID.
    pub default_location: String,
    /// Outfits defined for this actor.
    pub outfits: Vec<OutfitEntry>,
    /// Pose IDs defined for this actor.
    pub poses: Vec<(String, String)>,
    /// Stat IDs defined for this actor.
    pub stats: Vec<(String, i64, i64, i64)>,
}

/// Location summary from `catalogs/world.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationEntry {
    /// Location ID.
    pub id: String,
    /// Localization key for display name.
    pub name_key: String,
    /// Background asset ID.
    pub background_asset: String,
    /// Number of exits.
    pub exit_count: usize,
}

/// Quest summary from `catalogs/world.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestEntry {
    /// Quest ID.
    pub id: String,
    /// Localization key for title.
    pub title_key: String,
    /// Number of stages.
    pub stage_count: usize,
}

/// Currency summary from `catalogs/sim.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrencyEntry {
    /// Currency ID.
    pub id: String,
    /// Localization key for currency name.
    pub name_key: String,
    /// Starting balance.
    pub default_balance: i64,
    /// Maximum allowed balance.
    pub max_balance: i64,
}

/// Item summary from `catalogs/sim.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEntry {
    /// Item ID.
    pub id: String,
    /// Localization key for item name.
    pub name_key: String,
    /// Base buy price.
    pub base_price: i64,
    /// Default starting count.
    pub default_count: i64,
    /// Maximum stack size.
    pub max_stack: i64,
}

/// Achievement summary from `catalogs/achievements.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementEntry {
    /// Achievement ID.
    pub id: String,
    /// Localization key for title.
    pub title_key: String,
    /// Trigger condition expression.
    pub condition: String,
    /// Number of reward entries.
    pub reward_count: usize,
}

/// Loaded snapshot of a project's 4 catalog JSON files.
#[derive(Debug, Clone, Default)]
pub struct CatalogsDoc {
    /// Actors from `catalogs/actors.json`.
    pub actors: Vec<ActorEntry>,
    /// Locations from `catalogs/world.json`.
    pub locations: Vec<LocationEntry>,
    /// Quests from `catalogs/world.json`.
    pub quests: Vec<QuestEntry>,
    /// Clue count from `catalogs/world.json`.
    pub clue_count: usize,
    /// Trigger count from `catalogs/world.json`.
    pub trigger_count: usize,
    /// Currencies from `catalogs/sim.json`.
    pub currencies: Vec<CurrencyEntry>,
    /// Items from `catalogs/sim.json`.
    pub items: Vec<ItemEntry>,
    /// Recipe count from `catalogs/sim.json`.
    pub recipe_count: usize,
    /// Shop count from `catalogs/sim.json`.
    pub shop_count: usize,
    /// Loot table count from `catalogs/sim.json`.
    pub loot_table_count: usize,
    /// Achievements from `catalogs/achievements.json`.
    pub achievements: Vec<AchievementEntry>,
}

impl CatalogsDoc {
    /// Loads all present catalog files from `<project_root>/catalogs/`.
    ///
    /// Every catalog path is validated through `vn_tools::resolve_safe_relative_path`
    /// so symlinks or traversal segments cannot escape `root`.
    pub fn load_from_project(root: &Path) -> Result<Self, EditorError> {
        let mut doc = Self::default();

        if let Some(raw) = read_optional_catalog(root, "catalogs/actors.json")? {
            let json = parse_json_str("catalogs/actors.json", &raw).map_err(|d| {
                EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message))
            })?;
            if let Some(arr) = json
                .as_object()
                .and_then(|o| o.get("actors"))
                .and_then(|e| e.value.as_array())
            {
                for item in arr {
                    let Some(ao) = item.as_object() else {
                        continue;
                    };
                    let outfits = ao
                        .get("outfits")
                        .and_then(|e| e.value.as_array())
                        .map(|oa| {
                            oa.iter()
                                .filter_map(|v| v.as_object())
                                .map(|oo| {
                                    let mut layers: Vec<DollLayerEntry> = oo
                                        .get("layers")
                                        .and_then(|e| e.value.as_array())
                                        .map(|la| {
                                            la.iter()
                                                .filter_map(|lv| lv.as_object())
                                                .map(|lo| DollLayerEntry {
                                                    slot: obj_str(lo, "slot").unwrap_or_default(),
                                                    asset: obj_str(lo, "asset").unwrap_or_default(),
                                                    z: obj_i64(lo, "z").unwrap_or(0),
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    layers.sort_by_key(|l| l.z);
                                    OutfitEntry {
                                        id: obj_str(oo, "id").unwrap_or_default(),
                                        layers,
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let poses = ao
                        .get("poses")
                        .and_then(|e| e.value.as_array())
                        .map(|pa| {
                            pa.iter()
                                .filter_map(|v| v.as_object())
                                .map(|po| {
                                    (
                                        obj_str(po, "id").unwrap_or_default(),
                                        obj_str(po, "asset").unwrap_or_default(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let stats = ao
                        .get("stats")
                        .and_then(|e| e.value.as_array())
                        .map(|sa| {
                            sa.iter()
                                .filter_map(|v| v.as_object())
                                .map(|so| {
                                    (
                                        obj_str(so, "id").unwrap_or_default(),
                                        obj_i64(so, "min").unwrap_or(0),
                                        obj_i64(so, "max").unwrap_or(10),
                                        obj_i64(so, "default").unwrap_or(0),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    doc.actors.push(ActorEntry {
                        id: obj_str(ao, "id").unwrap_or_default(),
                        name_key: obj_str(ao, "name_key").unwrap_or_default(),
                        default_outfit: obj_str(ao, "default_outfit").unwrap_or_default(),
                        default_pose: obj_str(ao, "default_pose").unwrap_or_default(),
                        default_location: obj_str(ao, "default_location").unwrap_or_default(),
                        outfits,
                        poses,
                        stats,
                    });
                }
            }
        }

        if let Some(raw) = read_optional_catalog(root, "catalogs/world.json")? {
            let json = parse_json_str("catalogs/world.json", &raw).map_err(|d| {
                EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message))
            })?;
            if let Some(root_obj) = json.as_object() {
                if let Some(arr) = root_obj.get("locations").and_then(|e| e.value.as_array()) {
                    for v in arr {
                        if let Some(lo) = v.as_object() {
                            doc.locations.push(LocationEntry {
                                id: obj_str(lo, "id").unwrap_or_default(),
                                name_key: obj_str(lo, "name_key").unwrap_or_default(),
                                background_asset: obj_str(lo, "background_asset")
                                    .unwrap_or_default(),
                                exit_count: lo
                                    .get("exits")
                                    .and_then(|e| e.value.as_array())
                                    .map_or(0, <[_]>::len),
                            });
                        }
                    }
                }
                if let Some(arr) = root_obj.get("quests").and_then(|e| e.value.as_array()) {
                    for v in arr {
                        if let Some(qo) = v.as_object() {
                            doc.quests.push(QuestEntry {
                                id: obj_str(qo, "id").unwrap_or_default(),
                                title_key: obj_str(qo, "title_key").unwrap_or_default(),
                                stage_count: qo
                                    .get("stages")
                                    .and_then(|e| e.value.as_array())
                                    .map_or(0, <[_]>::len),
                            });
                        }
                    }
                }
                doc.clue_count = root_obj
                    .get("clues")
                    .and_then(|e| e.value.as_array())
                    .map_or(0, <[_]>::len);
                doc.trigger_count = root_obj
                    .get("triggers")
                    .and_then(|e| e.value.as_array())
                    .map_or(0, <[_]>::len);
            }
        }

        if let Some(raw) = read_optional_catalog(root, "catalogs/sim.json")? {
            let json = parse_json_str("catalogs/sim.json", &raw).map_err(|d| {
                EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message))
            })?;
            if let Some(root_obj) = json.as_object() {
                if let Some(arr) = root_obj.get("currencies").and_then(|e| e.value.as_array()) {
                    for v in arr {
                        if let Some(co) = v.as_object() {
                            doc.currencies.push(CurrencyEntry {
                                id: obj_str(co, "id").unwrap_or_default(),
                                name_key: obj_str(co, "name_key").unwrap_or_default(),
                                default_balance: obj_i64(co, "default_balance").unwrap_or(0),
                                max_balance: obj_i64(co, "max_balance").unwrap_or(9999),
                            });
                        }
                    }
                }
                if let Some(arr) = root_obj.get("items").and_then(|e| e.value.as_array()) {
                    for v in arr {
                        if let Some(io) = v.as_object() {
                            doc.items.push(ItemEntry {
                                id: obj_str(io, "id").unwrap_or_default(),
                                name_key: obj_str(io, "name_key").unwrap_or_default(),
                                base_price: obj_i64(io, "base_price").unwrap_or(0),
                                default_count: obj_i64(io, "default_count").unwrap_or(0),
                                max_stack: obj_i64(io, "max_stack").unwrap_or(99),
                            });
                        }
                    }
                }
                doc.recipe_count = root_obj
                    .get("recipes")
                    .and_then(|e| e.value.as_array())
                    .map_or(0, <[_]>::len);
                doc.shop_count = root_obj
                    .get("shops")
                    .and_then(|e| e.value.as_array())
                    .map_or(0, <[_]>::len);
                doc.loot_table_count = root_obj
                    .get("loot_tables")
                    .and_then(|e| e.value.as_array())
                    .map_or(0, <[_]>::len);
            }
        }

        if let Some(raw) = read_optional_catalog(root, "catalogs/achievements.json")? {
            let json = parse_json_str("catalogs/achievements.json", &raw).map_err(|d| {
                EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message))
            })?;
            if let Some(arr) = json
                .as_object()
                .and_then(|o| o.get("achievements"))
                .and_then(|e| e.value.as_array())
            {
                for v in arr {
                    if let Some(ao) = v.as_object() {
                        doc.achievements.push(AchievementEntry {
                            id: obj_str(ao, "id").unwrap_or_default(),
                            title_key: obj_str(ao, "title_key").unwrap_or_default(),
                            condition: obj_str(ao, "condition").unwrap_or_default(),
                            reward_count: ao
                                .get("reward")
                                .and_then(|e| e.value.as_array())
                                .map_or(0, <[_]>::len),
                        });
                    }
                }
            }
        }

        Ok(doc)
    }

    /// Reports any actor outfit exceeding [`MAX_DOLL_LAYERS`] (weak-Android budget gate).
    #[must_use]
    pub fn doll_layer_budget_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        for actor in &self.actors {
            for outfit in &actor.outfits {
                if outfit.layers.len() > MAX_DOLL_LAYERS {
                    warnings.push(format!(
                        "Actor '{}' outfit '{}' has {} layers (cap is {MAX_DOLL_LAYERS})",
                        actor.id,
                        outfit.id,
                        outfit.layers.len()
                    ));
                }
            }
        }
        warnings
    }

    /// Losslessly updates `items[*].base_price`, `max_stack`, `default_count`, and
    /// `currencies[*].default_balance`, `max_balance` inside the original `sim.json` text.
    pub fn patch_sim_json(&self, original_raw: &str) -> Result<String, EditorError> {
        let mut parsed = parse_json_str("catalogs/sim.json", original_raw)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        if let JsonValue::Object(ref mut root) = parsed.value {
            if let Some(curr_entry) = root.get_mut("currencies") {
                if let JsonValue::Array(ref mut arr) = curr_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut co) = elem.value {
                            if let Some(id) = obj_str(co, "id") {
                                if let Some(ed) = self.currencies.iter().find(|c| c.id == id) {
                                    set_i64_field(co, "default_balance", ed.default_balance);
                                    set_i64_field(co, "max_balance", ed.max_balance);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(items_entry) = root.get_mut("items") {
                if let JsonValue::Array(ref mut arr) = items_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut io) = elem.value {
                            if let Some(id) = obj_str(io, "id") {
                                if let Some(ed) = self.items.iter().find(|i| i.id == id) {
                                    set_i64_field(io, "base_price", ed.base_price);
                                    set_i64_field(io, "default_count", ed.default_count);
                                    set_i64_field(io, "max_stack", ed.max_stack);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        write_pretty_json(&mut out, &parsed.value, 0);
        out.push('\n');
        Ok(out)
    }

    /// Losslessly updates `achievements[*].title_key` and `condition` inside `achievements.json`.
    pub fn patch_achievements_json(&self, original_raw: &str) -> Result<String, EditorError> {
        let mut parsed = parse_json_str("catalogs/achievements.json", original_raw)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        if let JsonValue::Object(ref mut root) = parsed.value {
            if let Some(ach_entry) = root.get_mut("achievements") {
                if let JsonValue::Array(ref mut arr) = ach_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut ao) = elem.value {
                            if let Some(id) = obj_str(ao, "id") {
                                if let Some(ed) = self.achievements.iter().find(|a| a.id == id) {
                                    set_str_field(ao, "title_key", &ed.title_key);
                                    set_str_field(ao, "condition", &ed.condition);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        write_pretty_json(&mut out, &parsed.value, 0);
        out.push('\n');
        Ok(out)
    }

    /// Losslessly updates `actors[*]` (`name_key`, `default_outfit`, `default_pose`,
    /// `default_location`) inside `catalogs/actors.json`.
    pub fn patch_actors_json(&self, original_raw: &str) -> Result<String, EditorError> {
        let mut parsed = parse_json_str("catalogs/actors.json", original_raw)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        if let JsonValue::Object(ref mut root) = parsed.value {
            if let Some(actors_entry) = root.get_mut("actors") {
                if let JsonValue::Array(ref mut arr) = actors_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut ao) = elem.value {
                            if let Some(id) = obj_str(ao, "id") {
                                if let Some(ed) = self.actors.iter().find(|a| a.id == id) {
                                    set_str_field(ao, "name_key", &ed.name_key);
                                    set_str_field(ao, "default_outfit", &ed.default_outfit);
                                    set_str_field(ao, "default_pose", &ed.default_pose);
                                    set_str_field(ao, "default_location", &ed.default_location);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        write_pretty_json(&mut out, &parsed.value, 0);
        out.push('\n');
        Ok(out)
    }

    /// Losslessly updates `locations[*]` (`name_key`, `background_asset`) and
    /// `quests[*].title_key` inside `catalogs/world.json`.
    pub fn patch_world_json(&self, original_raw: &str) -> Result<String, EditorError> {
        let mut parsed = parse_json_str("catalogs/world.json", original_raw)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        if let JsonValue::Object(ref mut root) = parsed.value {
            if let Some(locs_entry) = root.get_mut("locations") {
                if let JsonValue::Array(ref mut arr) = locs_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut lo) = elem.value {
                            if let Some(id) = obj_str(lo, "id") {
                                if let Some(ed) = self.locations.iter().find(|l| l.id == id) {
                                    set_str_field(lo, "name_key", &ed.name_key);
                                    set_str_field(lo, "background_asset", &ed.background_asset);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(quests_entry) = root.get_mut("quests") {
                if let JsonValue::Array(ref mut arr) = quests_entry.value.value {
                    for elem in arr.iter_mut() {
                        if let JsonValue::Object(ref mut qo) = elem.value {
                            if let Some(id) = obj_str(qo, "id") {
                                if let Some(ed) = self.quests.iter().find(|q| q.id == id) {
                                    set_str_field(qo, "title_key", &ed.title_key);
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        write_pretty_json(&mut out, &parsed.value, 0);
        out.push('\n');
        Ok(out)
    }
}

fn set_i64_field(obj: &mut BTreeMap<String, SpannedEntry>, key: &str, value: i64) {
    if let Some(e) = obj.get_mut(key) {
        e.value.value = JsonValue::Number(JsonNumber::Int(value));
    }
}

fn set_str_field(obj: &mut BTreeMap<String, SpannedEntry>, key: &str, value: &str) {
    if let Some(e) = obj.get_mut(key) {
        e.value.value = JsonValue::Str(value.to_string());
    }
}

fn obj_str(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|e| e.value.as_str())
        .map(ToOwned::to_owned)
}

fn obj_i64(obj: &BTreeMap<String, SpannedEntry>, key: &str) -> Option<i64> {
    obj.get(key).and_then(|e| match e.value.value {
        JsonValue::Number(JsonNumber::Int(i)) => Some(i),
        JsonValue::Number(JsonNumber::UInt(u)) => i64::try_from(u).ok(),
        _ => None,
    })
}

fn write_pretty_json(out: &mut String, val: &JsonValue, indent: usize) {
    match val {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Number(JsonNumber::Int(i)) => out.push_str(&i.to_string()),
        JsonValue::Number(JsonNumber::UInt(u)) => out.push_str(&u.to_string()),
        JsonValue::Number(JsonNumber::Float(f)) => {
            if f.is_finite() {
                out.push_str(&format!("{f}"));
            } else {
                out.push('0');
            }
        }
        JsonValue::Str(s) => write_json_str(out, s),
        JsonValue::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            let pad = "  ".repeat(indent);
            let inner = "  ".repeat(indent + 1);
            out.push_str("[\n");
            for (i, item) in arr.iter().enumerate() {
                out.push_str(&inner);
                write_pretty_json(out, &item.value, indent + 1);
                if i + 1 < arr.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push(']');
        }
        JsonValue::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let pad = "  ".repeat(indent);
            let inner = "  ".repeat(indent + 1);
            out.push_str("{\n");
            for (i, (k, entry)) in map.iter().enumerate() {
                out.push_str(&inner);
                write_json_str(out, k);
                out.push_str(": ");
                write_pretty_json(out, &entry.value.value, indent + 1);
                if i + 1 < map.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad);
            out.push('}');
        }
    }
}

fn read_optional_catalog(root: &Path, rel: &str) -> Result<Option<String>, EditorError> {
    let safe_path =
        vn_tools::resolve_safe_relative_path(root, rel).map_err(|e| EditorError::Io {
            path: root.join(rel),
            message: e.to_string(),
        })?;
    match std::fs::read_to_string(&safe_path) {
        Ok(raw) => Ok(Some(raw)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(EditorError::Io {
            path: safe_path,
            message: e.to_string(),
        }),
    }
}
