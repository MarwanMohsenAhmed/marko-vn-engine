//! Project v1 raw AST types with source spans and strict JSON loaders.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vn_core::Value;
use vn_runtime::ArgKind;

use crate::assets::{discover_assets, AssetBudgets, AssetKind, BudgetPolicy, RawAssetEntry};
use crate::diagnostic::{code, Diagnostic, Diagnostics};

/// Raw parsed locale file with per-key source positions for diagnostics.
#[derive(Debug, Clone)]
pub(crate) struct RawLocaleTable {
    pub file: String,
    pub entries: BTreeMap<String, (SourcePos, String)>,
}
use crate::json::{
    check_known_fields, parse_json_bytes, JsonNumber, JsonValue, SourceLoc, SourcePos,
    SpannedEntry, SpannedJson,
};

/// Current supported project format version.
pub const PROJECT_FORMAT_VERSION: u32 = 1;

/// Built-in `vn-runtime::host::builtin` binding declared on a `required_effects` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinEffectSpec {
    /// `builtin::give_item(item)` (`ArgKind::Int`).
    GiveItem {
        /// Item ID.
        item: String,
    },
    /// `builtin::give_item_fixed(item, qty)` (`ArgKind::None`).
    GiveItemFixed {
        /// Item ID.
        item: String,
        /// Fixed quantity (`>= 1`).
        qty: u32,
    },
    /// `builtin::remove_item(item)` (`ArgKind::Int`).
    RemoveItem {
        /// Item ID.
        item: String,
    },
    /// `builtin::remove_item_fixed(item, qty)` (`ArgKind::None`).
    RemoveItemFixed {
        /// Item ID.
        item: String,
        /// Fixed quantity (`>= 1`).
        qty: u32,
    },
    /// `builtin::add_currency(currency)` (`ArgKind::Int`).
    AddCurrency {
        /// Currency ID.
        currency: String,
    },
    /// `builtin::add_currency_fixed(currency, amount)` (`ArgKind::None`).
    AddCurrencyFixed {
        /// Currency ID.
        currency: String,
        /// Fixed amount (`>= 1`).
        amount: i64,
    },
    /// `builtin::remove_currency(currency)` (`ArgKind::Int`).
    RemoveCurrency {
        /// Currency ID.
        currency: String,
    },
    /// `builtin::remove_currency_fixed(currency, amount)` (`ArgKind::None`).
    RemoveCurrencyFixed {
        /// Currency ID.
        currency: String,
        /// Fixed amount (`>= 1`).
        amount: i64,
    },
    /// `builtin::set_actor_stat(actor, stat)` (`ArgKind::Int`).
    SetActorStat {
        /// Actor ID.
        actor: String,
        /// Stat ID.
        stat: String,
    },
    /// `builtin::set_actor_stat_fixed(actor, stat, value)` (`ArgKind::None`).
    SetActorStatFixed {
        /// Actor ID.
        actor: String,
        /// Stat ID.
        stat: String,
        /// Fixed stat value.
        value: i64,
    },
    /// `builtin::add_actor_stat(actor, stat)` (`ArgKind::Int`).
    AddActorStat {
        /// Actor ID.
        actor: String,
        /// Stat ID.
        stat: String,
    },
    /// `builtin::add_actor_stat_fixed(actor, stat, delta)` (`ArgKind::None`).
    AddActorStatFixed {
        /// Actor ID.
        actor: String,
        /// Stat ID.
        stat: String,
        /// Fixed stat delta.
        delta: i64,
    },
    /// `builtin::set_outfit(actor)` (`ArgKind::Id`).
    SetOutfit {
        /// Actor ID.
        actor: String,
    },
    /// `builtin::set_outfit_fixed(actor, outfit)` (`ArgKind::None`).
    SetOutfitFixed {
        /// Actor ID.
        actor: String,
        /// Outfit ID.
        outfit: String,
    },
    /// `builtin::set_pose(actor)` (`ArgKind::Id`).
    SetPose {
        /// Actor ID.
        actor: String,
    },
    /// `builtin::set_pose_fixed(actor, pose)` (`ArgKind::None`).
    SetPoseFixed {
        /// Actor ID.
        actor: String,
        /// Pose ID.
        pose: String,
    },
    /// `builtin::set_actor_location(actor)` (`ArgKind::OptionalId`).
    SetActorLocation {
        /// Actor ID.
        actor: String,
    },
    /// `builtin::set_actor_location_fixed(actor, location)` (`ArgKind::None`).
    SetActorLocationFixed {
        /// Actor ID.
        actor: String,
        /// Optional location ID (`None` clears placement).
        location: Option<String>,
    },
    /// `builtin::advance_quest(quest)` (`ArgKind::Id`).
    AdvanceQuest {
        /// Quest ID.
        quest: String,
    },
    /// `builtin::advance_quest_to(quest, to_stage)` (`ArgKind::None`).
    AdvanceQuestTo {
        /// Quest ID.
        quest: String,
        /// Target stage ID.
        to_stage: String,
    },
    /// `builtin::travel()` (`ArgKind::Id`).
    Travel,
    /// `builtin::travel_to(to)` (`ArgKind::None`).
    TravelTo {
        /// Destination location ID.
        to: String,
    },
    /// `builtin::restock_shop()` (`ArgKind::Id`).
    RestockShop,
    /// `builtin::restock_shop_fixed(shop)` (`ArgKind::None`).
    RestockShopFixed {
        /// Shop ID.
        shop: String,
    },
    /// `builtin::roll_loot()` (`ArgKind::Id`).
    RollLoot,
    /// `builtin::roll_loot_fixed(table)` (`ArgKind::None`).
    RollLootFixed {
        /// Loot table ID.
        table: String,
    },
    /// `builtin::grant_bundle(grants)` (`ArgKind::None`).
    GrantBundle {
        /// Atomic grant bundle.
        grants: Vec<RawGrant>,
    },
    /// `builtin::advance_clock()` (`ArgKind::Int`).
    AdvanceClock,
    /// `builtin::advance_clock_fixed(minutes)` (`ArgKind::None`).
    AdvanceClockFixed {
        /// Fixed logical minutes to advance.
        minutes: u64,
    },
}

impl BuiltinEffectSpec {
    /// Returns the exact [`ArgKind`] required by the corresponding `vn-runtime` built-in handler.
    #[must_use]
    pub const fn expected_arg_kind(&self) -> ArgKind {
        match self {
            Self::GiveItem { .. }
            | Self::RemoveItem { .. }
            | Self::AddCurrency { .. }
            | Self::RemoveCurrency { .. }
            | Self::SetActorStat { .. }
            | Self::AddActorStat { .. }
            | Self::AdvanceClock => ArgKind::Int,
            Self::SetOutfit { .. }
            | Self::SetPose { .. }
            | Self::AdvanceQuest { .. }
            | Self::Travel
            | Self::RestockShop
            | Self::RollLoot => ArgKind::Id,
            Self::SetActorLocation { .. } => ArgKind::OptionalId,
            Self::GiveItemFixed { .. }
            | Self::RemoveItemFixed { .. }
            | Self::AddCurrencyFixed { .. }
            | Self::RemoveCurrencyFixed { .. }
            | Self::SetActorStatFixed { .. }
            | Self::AddActorStatFixed { .. }
            | Self::SetOutfitFixed { .. }
            | Self::SetPoseFixed { .. }
            | Self::SetActorLocationFixed { .. }
            | Self::AdvanceQuestTo { .. }
            | Self::TravelTo { .. }
            | Self::RestockShopFixed { .. }
            | Self::RollLootFixed { .. }
            | Self::GrantBundle { .. }
            | Self::AdvanceClockFixed { .. } => ArgKind::None,
        }
    }
}

/// Host effect declaration from `project.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEffectDecl {
    /// Logical host effect identifier.
    pub id: String,
    /// Declared [`ArgKind`] schema.
    pub arg_kind: ArgKind,
    /// Optional mapping to a `vn-runtime::host::builtin` constructor.
    pub builtin: Option<BuiltinEffectSpec>,
    /// Source location in `project.json`.
    pub loc: SourceLoc,
}

/// Parsed `project.json` manifest.
#[derive(Debug, Clone)]
pub(crate) struct RawProjectManifest {
    pub format_version: u32,
    pub game_id: String,
    pub title_key: String,
    pub title_key_loc: SourceLoc,
    pub entry_label: String,
    pub entry_label_loc: SourceLoc,
    pub story_source: StorySource,
    pub external_vars: Vec<(String, SourceLoc)>,
    pub required_effects: Vec<HostEffectDecl>,
    pub locales: Vec<String>,
    pub default_locale: String,
    pub asset_root: String,
    pub auto_assets: bool,
    pub asset_budgets: AssetBudgets,
    pub var_defaults: BTreeMap<String, (Value, SourceLoc)>,
}

/// Whether the project's story is authored as a linear story file or a node graph file.
#[derive(Debug, Clone)]
pub(crate) enum StorySource {
    StoryFile(String),
    GraphFile(String),
}

/// Raw cue instruction payload.
#[derive(Debug, Clone)]
pub(crate) enum RawCue {
    Background {
        asset: String,
        asset_loc: SourceLoc,
    },
    Scene {
        asset: String,
        asset_loc: SourceLoc,
    },
    Show {
        actor: String,
        asset: String,
        asset_loc: SourceLoc,
        layer: i32,
        x: i32,
        y: i32,
    },
    Hide {
        actor: String,
    },
    HideAll,
    Audio {
        channel: String,
        cue: String,
        cue_loc: SourceLoc,
    },
    StopAudio {
        channel: String,
    },
}

/// Raw menu option effect.
#[derive(Debug, Clone)]
pub(crate) enum RawEffect {
    Set {
        name: String,
        expr: String,
        loc: SourceLoc,
    },
    AddVar {
        name: String,
        delta: String,
        loc: SourceLoc,
    },
    Host {
        effect: String,
        args: BTreeMap<String, (String, SourceLoc)>,
        is_named_args: bool,
        loc: SourceLoc,
    },
}

/// Raw menu option.
#[derive(Debug, Clone)]
pub(crate) struct RawMenuOption {
    pub label_key: String,
    pub label_loc: SourceLoc,
    pub condition: Option<(String, SourceLoc)>,
    pub effects: Vec<RawEffect>,
    pub target: Option<(String, SourceLoc)>,
}

/// Raw switch match arm.
#[derive(Debug, Clone)]
pub(crate) struct RawSwitchCase {
    pub value: String,
    pub value_loc: SourceLoc,
    pub target: String,
    pub target_loc: SourceLoc,
}

/// Raw label definition with optional formal parameters for parameterized `Call`.
#[derive(Debug, Clone)]
pub(crate) struct RawLabelDef {
    pub name: String,
    pub target: String,
    pub params: Vec<String>,
    pub loc: SourceLoc,
}

/// Raw story instruction.
#[derive(Debug, Clone)]
pub(crate) enum RawInstruction {
    Say {
        speaker: Option<(String, SourceLoc)>,
        face: Option<String>,
        text: String,
        text_loc: SourceLoc,
        args: BTreeMap<String, (String, SourceLoc)>,
        voice: Option<(String, SourceLoc)>,
    },
    Menu {
        text: Option<(String, SourceLoc)>,
        options: Vec<RawMenuOption>,
    },
    Screen {
        screen: String,
    },
    StartMinigame {
        minigame: String,
        params: BTreeMap<String, (String, SourceLoc)>,
    },
    Set {
        name: String,
        expr: String,
        expr_loc: SourceLoc,
    },
    Let {
        name: String,
        expr: String,
        expr_loc: SourceLoc,
    },
    AddVar {
        name: String,
        delta: String,
        delta_loc: SourceLoc,
    },
    Host {
        effect: String,
        args: BTreeMap<String, (String, SourceLoc)>,
        is_named_args: bool,
    },
    Cue(RawCue),
    Jump {
        target: String,
        target_loc: SourceLoc,
    },
    JumpIf {
        condition: String,
        cond_loc: SourceLoc,
        target: String,
        target_loc: SourceLoc,
    },
    Switch {
        expr: String,
        expr_loc: SourceLoc,
        cases: Vec<RawSwitchCase>,
        default: Option<(String, SourceLoc)>,
    },
    Call {
        target: String,
        target_loc: SourceLoc,
        args: Vec<(String, SourceLoc)>,
        preserve_stage: bool,
    },
    Return,
    End,
}

/// Raw story node.
#[derive(Debug, Clone)]
pub(crate) struct RawStoryNode {
    pub id: String,
    pub loc: SourceLoc,
    pub instruction: RawInstruction,
}

/// Raw linear story file.
#[derive(Debug, Clone)]
pub(crate) struct RawStory {
    pub file: String,
    pub labels: Vec<RawLabelDef>,
    pub nodes: Vec<RawStoryNode>,
}

/// Raw graph edge port kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RawPortKind {
    Next,
    Option,
}

/// Raw node graph edge.
#[derive(Debug, Clone)]
pub(crate) struct RawGraphEdge {
    pub from: String,
    pub from_port: RawPortKind,
    pub to: String,
    pub loc: SourceLoc,
    pub label_key: Option<(String, SourceLoc)>,
    pub condition: Option<(String, SourceLoc)>,
    pub effects: Vec<RawEffect>,
    pub target_label: Option<(String, SourceLoc)>,
}

/// Raw node graph file.
#[derive(Debug, Clone)]
pub(crate) struct RawGraph {
    pub file: String,
    pub labels: Vec<RawLabelDef>,
    pub nodes: Vec<RawStoryNode>,
    pub edges: Vec<RawGraphEdge>,
}

/// Raw grant (used in achievements and `grant_bundle` built-ins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawGrant {
    /// Currency grant.
    Currency {
        /// Currency ID.
        currency: String,
        /// Amount (`>= 1`).
        amount: i64,
    },
    /// Item grant.
    Item {
        /// Item ID.
        item: String,
        /// Quantity (`>= 1`).
        qty: u32,
    },
}

/// Raw actor catalog types.
#[derive(Debug, Clone)]
pub(crate) struct RawLayer {
    pub slot: String,
    pub asset: String,
    pub asset_loc: SourceLoc,
    pub z: i32,
}

#[derive(Debug, Clone)]
pub(crate) struct RawOutfit {
    pub id: String,
    pub layers: Vec<RawLayer>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawPose {
    pub id: String,
    pub asset: String,
    pub asset_loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawStat {
    pub id: String,
    pub var: String,
    pub min: i64,
    pub max: i64,
    pub default: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct RawActor {
    pub id: String,
    pub name_key: String,
    pub name_key_loc: SourceLoc,
    pub outfit_var: String,
    pub pose_var: String,
    pub location_var: Option<String>,
    pub default_outfit: String,
    pub default_pose: String,
    pub default_location: Option<String>,
    pub outfits: Vec<RawOutfit>,
    pub poses: Vec<RawPose>,
    pub stats: Vec<RawStat>,
    pub loc: SourceLoc,
}

/// Raw world catalog types.
#[derive(Debug, Clone)]
pub(crate) struct RawExit {
    pub to: String,
    pub minutes: u32,
    pub condition: Option<(String, SourceLoc)>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawLocation {
    pub id: String,
    pub name_key: String,
    pub name_key_loc: SourceLoc,
    pub background_asset: Option<(String, SourceLoc)>,
    pub exits: Vec<RawExit>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawSchedule {
    pub actor: String,
    pub location: String,
    pub start_minute: u16,
    pub end_minute: u16,
    pub days: Vec<u8>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawQuestStage {
    pub id: String,
    pub title_key: String,
    pub title_key_loc: SourceLoc,
    pub objective_key: Option<(String, SourceLoc)>,
    pub next: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawQuest {
    pub id: String,
    pub title_key: String,
    pub title_key_loc: SourceLoc,
    pub stage_var: String,
    pub entry_stage: String,
    pub stages: Vec<RawQuestStage>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawTrigger {
    pub id: String,
    pub condition: String,
    pub cond_loc: SourceLoc,
    pub once: bool,
    pub fired_var: Option<String>,
    pub cooldown_minutes: u32,
    pub last_fired_var: Option<String>,
    pub command: String,
    pub command_loc: SourceLoc,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawClue {
    pub id: String,
    pub title_key: String,
    pub title_key_loc: SourceLoc,
    pub body_key: String,
    pub body_key_loc: SourceLoc,
    pub tags: Vec<String>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RawWorld {
    pub location_var: Option<String>,
    pub default_location: Option<String>,
    pub locations: Vec<RawLocation>,
    pub schedules: Vec<RawSchedule>,
    pub quests: Vec<RawQuest>,
    pub triggers: Vec<RawTrigger>,
    pub clues: Vec<RawClue>,
}

/// Raw sim catalog types.
#[derive(Debug, Clone)]
pub(crate) struct RawCurrency {
    pub id: String,
    pub name_key: String,
    pub name_key_loc: SourceLoc,
    pub balance_var: String,
    pub default_balance: i64,
    pub max_balance: i64,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawItem {
    pub id: String,
    pub name_key: String,
    pub name_key_loc: SourceLoc,
    pub description_key: Option<(String, SourceLoc)>,
    pub icon_asset: Option<(String, SourceLoc)>,
    pub count_var: String,
    pub default_count: u32,
    pub max_stack: u32,
    pub base_price: Option<i64>,
    pub sell_permille: u32,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) enum RawStock {
    Unlimited,
    Limited {
        stock_var: String,
        default_stock: u32,
        max_stock: u32,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct RawShopEntry {
    pub item: String,
    pub price_override: Option<i64>,
    pub stock: RawStock,
    pub condition: Option<(String, SourceLoc)>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawShop {
    pub id: String,
    pub name_key: String,
    pub name_key_loc: SourceLoc,
    pub currency: String,
    pub entries: Vec<RawShopEntry>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) enum RawLootReward {
    Item {
        item: String,
        min_qty: u32,
        max_qty: u32,
    },
    Currency {
        currency: String,
        min_qty: i64,
        max_qty: i64,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct RawLootEntry {
    pub reward: RawLootReward,
    pub weight: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct RawLootTable {
    pub id: String,
    pub entries: Vec<RawLootEntry>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone)]
pub(crate) struct RawRecipeItem {
    pub item: String,
    pub qty: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct RawRecipeCurrencyCost {
    pub currency: String,
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct RawRecipe {
    pub id: String,
    pub inputs: Vec<RawRecipeItem>,
    pub currency_costs: Vec<RawRecipeCurrencyCost>,
    pub outputs: Vec<RawRecipeItem>,
    pub time_cost: u32,
    pub condition: Option<(String, SourceLoc)>,
    pub loc: SourceLoc,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RawSim {
    pub currencies: Vec<RawCurrency>,
    pub items: Vec<RawItem>,
    pub shops: Vec<RawShop>,
    pub loot_tables: Vec<RawLootTable>,
    pub recipes: Vec<RawRecipe>,
}

/// Raw achievement definition.
#[derive(Debug, Clone)]
pub(crate) struct RawAchievement {
    pub id: String,
    pub title_key: String,
    pub title_key_loc: SourceLoc,
    pub condition: String,
    pub cond_loc: SourceLoc,
    pub reward: Vec<RawGrant>,
    pub loc: SourceLoc,
}

/// Complete loaded raw project AST before canonical interning and compilation.
#[derive(Debug, Clone)]
pub(crate) struct RawProject {
    pub manifest: RawProjectManifest,
    pub story: Option<RawStory>,
    pub graph: Option<RawGraph>,
    pub actors: Vec<RawActor>,
    pub world: RawWorld,
    pub sim: RawSim,
    pub achievements: Vec<RawAchievement>,
    pub assets: Vec<RawAssetEntry>,
    pub auto_assets_used: bool,
    pub locales: BTreeMap<String, RawLocaleTable>,
}

// ---------------------------------------------------------------------------
// JSON field extraction helpers
// ---------------------------------------------------------------------------

pub(crate) fn read_and_parse_json(
    vfs: &dyn crate::vfs::VirtualFs,
    root: &Path,
    rel_file: &str,
    required: bool,
    diags: &mut Diagnostics,
) -> Option<SpannedJson> {
    if !vfs.exists(root, rel_file) {
        if required {
            diags.push(Diagnostic::error(
                code::IO_READ_ERROR,
                rel_file,
                0,
                0,
                "$",
                format!("required file `{rel_file}` does not exist"),
            ));
        }
        return None;
    }
    let bytes = match vfs.read_bytes(root, rel_file) {
        Ok(b) => b,
        Err(e) => {
            diags.push(Diagnostic::error(
                code::IO_READ_ERROR,
                rel_file,
                0,
                0,
                "$",
                format!("failed to read `{rel_file}`: {e}"),
            ));
            return None;
        }
    };
    match parse_json_bytes(rel_file, &bytes) {
        Ok(v) => Some(v),
        Err(d) => {
            diags.push(d);
            None
        }
    }
}

fn require_obj<'a>(
    v: &'a SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<&'a BTreeMap<String, SpannedEntry>> {
    if let Some(m) = v.as_object() {
        Some(m)
    } else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            v.pos.line,
            v.pos.column,
            path,
            format!("expected object, found {}", v.value.type_name()),
        ));
        None
    }
}

fn require_field<'a>(
    obj: &'a BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<&'a SpannedJson> {
    if let Some(e) = obj.get(key) {
        Some(&e.value)
    } else {
        diags.push(Diagnostic::error(
            code::SCHEMA_MISSING_FIELD,
            file,
            parent_pos.line,
            parent_pos.column,
            format!("{path}.{key}"),
            format!("missing required field `{key}`"),
        ));
        None
    }
}

fn require_nonempty_str(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<(String, SourceLoc)> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    let field_path = format!("{path}.{key}");
    match val.as_str() {
        Some(s) if !s.is_empty() => {
            Some((s.to_string(), SourceLoc::new(file, val.pos, field_path)))
        }
        Some(_) => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                val.pos.line,
                val.pos.column,
                field_path,
                format!("field `{key}` must not be empty"),
            ));
            None
        }
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                val.pos.line,
                val.pos.column,
                field_path,
                format!(
                    "expected string for `{key}`, found {}",
                    val.value.type_name()
                ),
            ));
            None
        }
    }
}

fn opt_nonempty_str(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<(String, SourceLoc)> {
    let entry = obj.get(key)?;
    let val = &entry.value;
    if matches!(val.value, JsonValue::Null) {
        return None;
    }
    let field_path = format!("{path}.{key}");
    match val.as_str() {
        Some(s) if !s.is_empty() => {
            Some((s.to_string(), SourceLoc::new(file, val.pos, field_path)))
        }
        Some(_) => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                val.pos.line,
                val.pos.column,
                field_path,
                format!("field `{key}` must not be empty"),
            ));
            None
        }
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                val.pos.line,
                val.pos.column,
                field_path,
                format!(
                    "expected string for `{key}`, found {}",
                    val.value.type_name()
                ),
            ));
            None
        }
    }
}

fn require_i64(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<i64> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    match val.decode_i64() {
        Ok(v) => Some(v),
        Err(msg) => {
            diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.{key}"),
                msg,
            ));
            None
        }
    }
}

fn require_u64(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<u64> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    match val.decode_u64() {
        Ok(v) => Some(v),
        Err(msg) => {
            diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.{key}"),
                msg,
            ));
            None
        }
    }
}

fn require_u32(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<u32> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    match val.decode_u32() {
        Ok(v) => Some(v),
        Err(msg) => {
            diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.{key}"),
                msg,
            ));
            None
        }
    }
}

fn require_u16(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<u16> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    match val.decode_u16() {
        Ok(v) => Some(v),
        Err(msg) => {
            diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.{key}"),
                msg,
            ));
            None
        }
    }
}

fn require_i32(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<i32> {
    let val = require_field(obj, key, parent_pos, file, path, diags)?;
    match val.decode_i32() {
        Ok(v) => Some(v),
        Err(msg) => {
            diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.{key}"),
                msg,
            ));
            None
        }
    }
}

fn parse_arg_kind(s: &str) -> Option<ArgKind> {
    match s {
        "none" => Some(ArgKind::None),
        "int" => Some(ArgKind::Int),
        "float" => Some(ArgKind::Float),
        "bool" => Some(ArgKind::Bool),
        "str" => Some(ArgKind::Str),
        "id" => Some(ArgKind::Id),
        "optional_id" => Some(ArgKind::OptionalId),
        "any" => Some(ArgKind::Any),
        "named" => Some(ArgKind::Named),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Project loader
// ---------------------------------------------------------------------------

/// Loads and parses all project v1 JSON files from `project_root` through `vfs`, collecting all
/// syntax and schema diagnostics without panicking.
pub(crate) fn load_raw_project(
    project_root: &Path,
    vfs: &dyn crate::vfs::VirtualFs,
    diags: &mut Diagnostics,
) -> Option<RawProject> {
    let manifest_json = read_and_parse_json(vfs, project_root, "project.json", true, diags)?;
    let mut manifest = parse_manifest(&manifest_json, diags)?;

    if let Some(vj) = read_and_parse_json(vfs, project_root, "vars.json", false, diags) {
        parse_vars_object("vars.json", "vars", &vj, &mut manifest.var_defaults, diags);
    }

    let (story, graph) = match &manifest.story_source {
        StorySource::StoryFile(f) => {
            let s = read_and_parse_json(vfs, project_root, f, true, diags)
                .and_then(|j| parse_story(f, &j, diags));
            (s, None)
        }
        StorySource::GraphFile(f) => {
            let g = read_and_parse_json(vfs, project_root, f, true, diags)
                .and_then(|j| parse_graph(f, &j, diags));
            (None, g)
        }
    };

    let actors = read_and_parse_json(vfs, project_root, "catalogs/actors.json", false, diags)
        .map(|j| parse_actors("catalogs/actors.json", &j, diags))
        .unwrap_or_default();

    let world = read_and_parse_json(vfs, project_root, "catalogs/world.json", false, diags)
        .map(|j| parse_world("catalogs/world.json", &j, diags))
        .unwrap_or_default();

    let sim = read_and_parse_json(vfs, project_root, "catalogs/sim.json", false, diags)
        .map(|j| parse_sim("catalogs/sim.json", &j, diags))
        .unwrap_or_default();

    let achievements = read_and_parse_json(
        vfs,
        project_root,
        "catalogs/achievements.json",
        false,
        diags,
    )
    .map(|j| parse_achievements("catalogs/achievements.json", &j, diags))
    .unwrap_or_default();

    let assets_json_exists = vfs.exists(project_root, "assets/assets.json");
    let (assets, auto_assets_used) = if manifest.auto_assets || !assets_json_exists {
        (
            discover_assets(project_root, &manifest.asset_root, diags),
            true,
        )
    } else {
        let list = read_and_parse_json(vfs, project_root, "assets/assets.json", false, diags)
            .map(|j| parse_assets("assets/assets.json", &j, diags))
            .unwrap_or_default();
        (list, false)
    };

    let mut locales = BTreeMap::new();
    for locale in &manifest.locales {
        let rel = format!("i18n/{locale}.json");
        if let Some(j) = read_and_parse_json(vfs, project_root, &rel, true, diags) {
            if let Some(tbl) = parse_locale(&rel, locale, &j, diags) {
                locales.insert(locale.clone(), tbl);
            }
        }
    }

    Some(RawProject {
        manifest,
        story,
        graph,
        actors,
        world,
        sim,
        achievements,
        assets,
        auto_assets_used,
        locales,
    })
}

fn parse_manifest(root: &SpannedJson, diags: &mut Diagnostics) -> Option<RawProjectManifest> {
    let file = "project.json";
    let path = "project";
    let obj = require_obj(root, file, path, diags)?;
    check_known_fields(
        obj,
        &[
            "format_version",
            "game_id",
            "title_key",
            "entry_label",
            "story_file",
            "graph_file",
            "external_vars",
            "required_effects",
            "locales",
            "default_locale",
            "asset_root",
            "auto_assets",
            "asset_budgets",
            "vars",
        ],
        file,
        path,
        diags,
    );

    let format_version = require_u32(obj, "format_version", root.pos, file, path, diags)?;
    if format_version != PROJECT_FORMAT_VERSION {
        let pos = obj.get("format_version").map_or(root.pos, |e| e.value.pos);
        diags.push(Diagnostic::error(
            code::MANIFEST_UNSUPPORTED_VERSION,
            file,
            pos.line,
            pos.column,
            "project.format_version",
            format!(
                "unsupported format_version {format_version}; expected {PROJECT_FORMAT_VERSION}"
            ),
        ));
    }

    let (game_id, _) = require_nonempty_str(obj, "game_id", root.pos, file, path, diags)?;
    let (title_key, title_key_loc) =
        require_nonempty_str(obj, "title_key", root.pos, file, path, diags)?;
    let (entry_label, entry_label_loc) =
        require_nonempty_str(obj, "entry_label", root.pos, file, path, diags)?;

    let story_file = opt_nonempty_str(obj, "story_file", file, path, diags);
    let graph_file = opt_nonempty_str(obj, "graph_file", file, path, diags);
    let story_source = match (story_file, graph_file) {
        (Some((_, loc)), Some(_)) => {
            diags.push(Diagnostic::error(
                code::MANIFEST_AMBIGUOUS_STORY_SOURCE,
                file,
                loc.pos.line,
                loc.pos.column,
                "project.story_file",
                "cannot specify both `story_file` and `graph_file` in project.json",
            ));
            StorySource::StoryFile("story.json".to_string())
        }
        (Some((f, _)), None) => StorySource::StoryFile(f),
        (None, Some((f, _))) => StorySource::GraphFile(f),
        (None, None) => StorySource::StoryFile("story.json".to_string()),
    };

    // external_vars
    let mut external_vars = Vec::new();
    let mut seen_ext = BTreeSet::new();
    if let Some(entry) = obj.get("external_vars") {
        if let Some(arr) = entry.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let p = format!("project.external_vars[{i}]");
                match item.as_str() {
                    Some(s) if !s.is_empty() => {
                        if !seen_ext.insert(s.to_string()) {
                            diags.push(Diagnostic::error(
                                code::MANIFEST_DUPLICATE_ENTRY,
                                file,
                                item.pos.line,
                                item.pos.column,
                                &p,
                                format!("duplicate external_vars entry `{s}`"),
                            ));
                        } else {
                            external_vars.push((s.to_string(), SourceLoc::new(file, item.pos, p)));
                        }
                    }
                    _ => diags.push(Diagnostic::error(
                        code::SCHEMA_INVALID_VALUE,
                        file,
                        item.pos.line,
                        item.pos.column,
                        p,
                        "external_vars entries must be non-empty strings",
                    )),
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                "project.external_vars",
                "expected array for `external_vars`",
            ));
        }
    }

    // required_effects
    let mut required_effects = Vec::new();
    let mut seen_eff = BTreeSet::new();
    if let Some(entry) = obj.get("required_effects") {
        if let Some(arr) = entry.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let p = format!("project.required_effects[{i}]");
                if let Some(decl) = parse_host_effect_decl(item, file, &p, diags) {
                    if !seen_eff.insert(decl.id.clone()) {
                        diags.push(Diagnostic::error(
                            code::MANIFEST_DUPLICATE_ENTRY,
                            file,
                            decl.loc.pos.line,
                            decl.loc.pos.column,
                            &p,
                            format!("duplicate required_effects entry `{}`", decl.id),
                        ));
                    } else {
                        required_effects.push(decl);
                    }
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                "project.required_effects",
                "expected array for `required_effects`",
            ));
        }
    }

    // locales
    let mut locales = Vec::new();
    let mut seen_loc = BTreeSet::new();
    if let Some(val) = require_field(obj, "locales", root.pos, file, path, diags) {
        if let Some(arr) = val.as_array() {
            if arr.is_empty() {
                diags.push(Diagnostic::error(
                    code::SCHEMA_INVALID_VALUE,
                    file,
                    val.pos.line,
                    val.pos.column,
                    "project.locales",
                    "`locales` must contain at least one locale",
                ));
            }
            for (i, item) in arr.iter().enumerate() {
                let p = format!("project.locales[{i}]");
                match item.as_str() {
                    Some(s) if !s.is_empty() => {
                        if !seen_loc.insert(s.to_string()) {
                            diags.push(Diagnostic::error(
                                code::MANIFEST_DUPLICATE_ENTRY,
                                file,
                                item.pos.line,
                                item.pos.column,
                                p,
                                format!("duplicate locale `{s}`"),
                            ));
                        } else {
                            locales.push(s.to_string());
                        }
                    }
                    _ => diags.push(Diagnostic::error(
                        code::SCHEMA_INVALID_VALUE,
                        file,
                        item.pos.line,
                        item.pos.column,
                        p,
                        "locale entries must be non-empty strings",
                    )),
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                val.pos.line,
                val.pos.column,
                "project.locales",
                "expected array for `locales`",
            ));
        }
    }

    let (default_locale, def_loc) =
        require_nonempty_str(obj, "default_locale", root.pos, file, path, diags)?;
    if !locales.is_empty() && !locales.contains(&default_locale) {
        diags.push(Diagnostic::error(
            code::MANIFEST_INVALID_DEFAULT_LOCALE,
            file,
            def_loc.pos.line,
            def_loc.pos.column,
            "project.default_locale",
            format!("default_locale `{default_locale}` is not listed in `locales`"),
        ));
    }

    let asset_root = opt_nonempty_str(obj, "asset_root", file, path, diags)
        .map_or_else(|| ".".to_string(), |(s, _)| s);

    let auto_assets = if let Some(entry) = obj.get("auto_assets") {
        match entry.value.as_bool() {
            Some(b) => b,
            None => {
                diags.push(Diagnostic::error(
                    code::SCHEMA_TYPE_MISMATCH,
                    file,
                    entry.value.pos.line,
                    entry.value.pos.column,
                    "project.auto_assets",
                    "expected boolean for `auto_assets`",
                ));
                false
            }
        }
    } else {
        false
    };

    let asset_budgets = if let Some(entry) = obj.get("asset_budgets") {
        parse_asset_budgets(&entry.value, file, "project.asset_budgets", diags)
    } else {
        AssetBudgets::default()
    };

    let mut var_defaults = BTreeMap::new();
    if let Some(entry) = obj.get("vars") {
        parse_vars_object(file, "project.vars", &entry.value, &mut var_defaults, diags);
    }

    Some(RawProjectManifest {
        format_version,
        game_id,
        title_key,
        title_key_loc,
        entry_label,
        entry_label_loc,
        story_source,
        external_vars,
        required_effects,
        locales,
        default_locale,
        asset_root,
        auto_assets,
        asset_budgets,
        var_defaults,
    })
}

fn parse_asset_budgets(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> AssetBudgets {
    let mut budgets = AssetBudgets::default();
    let Some(obj) = require_obj(val, file, path, diags) else {
        return budgets;
    };
    check_known_fields(
        obj,
        &[
            "policy",
            "total_max_bytes",
            "per_kind_max_bytes",
            "total_max_decoded_ram_bytes",
            "per_kind_max_decoded_ram_bytes",
            "max_texture_dim",
        ],
        file,
        path,
        diags,
    );
    if let Some((pol, loc)) = opt_nonempty_str(obj, "policy", file, path, diags) {
        match pol.as_str() {
            "error" => budgets.policy = BudgetPolicy::Error,
            "warning" => budgets.policy = BudgetPolicy::Warning,
            _ => diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                loc.pos.line,
                loc.pos.column,
                loc.path,
                format!("invalid budget policy `{pol}`; expected `error` or `warning`"),
            )),
        }
    }
    if let Some(entry) = obj.get("total_max_bytes") {
        match entry.value.decode_u64() {
            Ok(v) => budgets.total_max_bytes = Some(v),
            Err(msg) => diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                format!("{path}.total_max_bytes"),
                msg,
            )),
        }
    }
    if let Some(entry) = obj.get("per_kind_max_bytes") {
        let p = format!("{path}.per_kind_max_bytes");
        if let Some(map) = require_obj(&entry.value, file, &p, diags) {
            for (k, e) in map {
                let kp = format!("{p}.{k}");
                let Some(kind) = AssetKind::parse(k) else {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_UNKNOWN_FIELD,
                        file,
                        e.key_pos.line,
                        e.key_pos.column,
                        kp,
                        format!("unknown asset kind `{k}` in per_kind_max_bytes"),
                    ));
                    continue;
                };
                match e.value.decode_u64() {
                    Ok(v) => {
                        budgets.per_kind_max_bytes.insert(kind, v);
                    }
                    Err(msg) => diags.push(Diagnostic::error(
                        code::JSON_NUMBER_INVALID,
                        file,
                        e.value.pos.line,
                        e.value.pos.column,
                        kp,
                        msg,
                    )),
                }
            }
        }
    }
    if let Some(entry) = obj.get("total_max_decoded_ram_bytes") {
        match entry.value.decode_u64() {
            Ok(v) => budgets.total_max_decoded_ram_bytes = Some(v),
            Err(msg) => diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                format!("{path}.total_max_decoded_ram_bytes"),
                msg,
            )),
        }
    }
    if let Some(entry) = obj.get("per_kind_max_decoded_ram_bytes") {
        let p = format!("{path}.per_kind_max_decoded_ram_bytes");
        if let Some(map) = require_obj(&entry.value, file, &p, diags) {
            for (k, e) in map {
                let kp = format!("{p}.{k}");
                let Some(kind) = AssetKind::parse(k) else {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_UNKNOWN_FIELD,
                        file,
                        e.key_pos.line,
                        e.key_pos.column,
                        kp,
                        format!("unknown asset kind `{k}` in per_kind_max_decoded_ram_bytes"),
                    ));
                    continue;
                };
                match e.value.decode_u64() {
                    Ok(v) => {
                        budgets.per_kind_max_decoded_ram_bytes.insert(kind, v);
                    }
                    Err(msg) => diags.push(Diagnostic::error(
                        code::JSON_NUMBER_INVALID,
                        file,
                        e.value.pos.line,
                        e.value.pos.column,
                        kp,
                        msg,
                    )),
                }
            }
        }
    }
    if let Some(entry) = obj.get("max_texture_dim") {
        match entry.value.decode_u32() {
            Ok(v) if v > 0 => budgets.max_texture_dim = Some(v),
            Ok(_) => diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                format!("{path}.max_texture_dim"),
                "max_texture_dim must be >= 1",
            )),
            Err(msg) => diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                format!("{path}.max_texture_dim"),
                msg,
            )),
        }
    }
    budgets
}

fn parse_vars_object(
    file: &str,
    path: &str,
    val: &SpannedJson,
    out: &mut BTreeMap<String, (Value, SourceLoc)>,
    diags: &mut Diagnostics,
) {
    let Some(map) = require_obj(val, file, path, diags) else {
        return;
    };
    for (name, e) in map {
        let kp = format!("{path}.{name}");
        if name.is_empty() {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.key_pos.line,
                e.key_pos.column,
                kp,
                "variable default name must not be empty",
            ));
            continue;
        }
        if out.contains_key(name) {
            diags.push(Diagnostic::error(
                code::MANIFEST_DUPLICATE_ENTRY,
                file,
                e.key_pos.line,
                e.key_pos.column,
                kp,
                format!("duplicate default variable `{name}`"),
            ));
            continue;
        }
        let parsed = match &e.value.value {
            JsonValue::Null => Some(Value::Null),
            JsonValue::Bool(b) => Some(Value::Bool(*b)),
            JsonValue::Str(s) => Some(Value::Str(s.clone())),
            JsonValue::Number(JsonNumber::Int(n)) => Some(Value::Int(*n)),
            JsonValue::Number(JsonNumber::UInt(u)) => match i64::try_from(*u) {
                Ok(n) => Some(Value::Int(n)),
                Err(_) => {
                    diags.push(Diagnostic::error(
                        code::JSON_NUMBER_INVALID,
                        file,
                        e.value.pos.line,
                        e.value.pos.column,
                        kp.clone(),
                        format!("integer default `{u}` overflows i64"),
                    ));
                    None
                }
            },
            JsonValue::Number(JsonNumber::Float(f)) => match Value::float(*f) {
                Ok(v) => Some(v),
                Err(_) => {
                    diags.push(Diagnostic::error(
                        code::JSON_NUMBER_INVALID,
                        file,
                        e.value.pos.line,
                        e.value.pos.column,
                        kp.clone(),
                        "float default must be finite",
                    ));
                    None
                }
            },
            _ => {
                diags.push(Diagnostic::error(
                    code::SCHEMA_TYPE_MISMATCH,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    kp.clone(),
                    format!(
                        "variable default for `{name}` must be null, bool, int, float, or string; found {}",
                        e.value.value.type_name()
                    ),
                ));
                None
            }
        };
        if let Some(v) = parsed {
            out.insert(name.clone(), (v, SourceLoc::new(file, e.value.pos, kp)));
        }
    }
}

fn parse_host_effect_decl(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<HostEffectDecl> {
    let obj = require_obj(val, file, path, diags)?;
    check_known_fields(obj, &["id", "arg_kind", "builtin"], file, path, diags);
    let (id, id_loc) = require_nonempty_str(obj, "id", val.pos, file, path, diags)?;
    let (ak_str, ak_loc) = require_nonempty_str(obj, "arg_kind", val.pos, file, path, diags)?;
    let Some(arg_kind) = parse_arg_kind(&ak_str) else {
        diags.push(Diagnostic::error(
            code::SCHEMA_INVALID_VALUE,
            file,
            ak_loc.pos.line,
            ak_loc.pos.column,
            ak_loc.path,
            format!("invalid arg_kind `{ak_str}`"),
        ));
        return None;
    };
    let builtin = if let Some(b) = obj.get("builtin") {
        if matches!(b.value.value, JsonValue::Null) {
            None
        } else {
            parse_builtin_spec(&b.value, file, &format!("{path}.builtin"), diags)
        }
    } else {
        None
    };
    if let Some(ref spec) = builtin {
        let expected = spec.expected_arg_kind();
        if expected != arg_kind {
            diags.push(Diagnostic::error(
                code::MANIFEST_INVALID_BUILTIN_EFFECT,
                file,
                ak_loc.pos.line,
                ak_loc.pos.column,
                ak_loc.path,
                format!(
                    "built-in effect `{id}` requires arg_kind `{expected:?}`, but manifest declared `{arg_kind:?}`"
                ),
            ));
        }
    }
    Some(HostEffectDecl {
        id,
        arg_kind,
        builtin,
        loc: id_loc,
    })
}

fn parse_builtin_spec(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<BuiltinEffectSpec> {
    let obj = require_obj(val, file, path, diags)?;
    let (kind, kloc) = require_nonempty_str(obj, "kind", val.pos, file, path, diags)?;
    match kind.as_str() {
        "give_item" => {
            check_known_fields(obj, &["kind", "item"], file, path, diags);
            let (item, _) = require_nonempty_str(obj, "item", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::GiveItem { item })
        }
        "give_item_fixed" => {
            check_known_fields(obj, &["kind", "item", "qty"], file, path, diags);
            let (item, _) = require_nonempty_str(obj, "item", val.pos, file, path, diags)?;
            let qty = require_u32(obj, "qty", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::GiveItemFixed { item, qty })
        }
        "remove_item" => {
            check_known_fields(obj, &["kind", "item"], file, path, diags);
            let (item, _) = require_nonempty_str(obj, "item", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RemoveItem { item })
        }
        "remove_item_fixed" => {
            check_known_fields(obj, &["kind", "item", "qty"], file, path, diags);
            let (item, _) = require_nonempty_str(obj, "item", val.pos, file, path, diags)?;
            let qty = require_u32(obj, "qty", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RemoveItemFixed { item, qty })
        }
        "add_currency" => {
            check_known_fields(obj, &["kind", "currency"], file, path, diags);
            let (currency, _) = require_nonempty_str(obj, "currency", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AddCurrency { currency })
        }
        "add_currency_fixed" => {
            check_known_fields(obj, &["kind", "currency", "amount"], file, path, diags);
            let (currency, _) = require_nonempty_str(obj, "currency", val.pos, file, path, diags)?;
            let amount = require_i64(obj, "amount", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AddCurrencyFixed { currency, amount })
        }
        "remove_currency" => {
            check_known_fields(obj, &["kind", "currency"], file, path, diags);
            let (currency, _) = require_nonempty_str(obj, "currency", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RemoveCurrency { currency })
        }
        "remove_currency_fixed" => {
            check_known_fields(obj, &["kind", "currency", "amount"], file, path, diags);
            let (currency, _) = require_nonempty_str(obj, "currency", val.pos, file, path, diags)?;
            let amount = require_i64(obj, "amount", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RemoveCurrencyFixed { currency, amount })
        }
        "set_actor_stat" => {
            check_known_fields(obj, &["kind", "actor", "stat"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (stat, _) = require_nonempty_str(obj, "stat", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetActorStat { actor, stat })
        }
        "set_actor_stat_fixed" => {
            check_known_fields(obj, &["kind", "actor", "stat", "value"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (stat, _) = require_nonempty_str(obj, "stat", val.pos, file, path, diags)?;
            let value = require_i64(obj, "value", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetActorStatFixed { actor, stat, value })
        }
        "add_actor_stat" => {
            check_known_fields(obj, &["kind", "actor", "stat"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (stat, _) = require_nonempty_str(obj, "stat", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AddActorStat { actor, stat })
        }
        "add_actor_stat_fixed" => {
            check_known_fields(obj, &["kind", "actor", "stat", "delta"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (stat, _) = require_nonempty_str(obj, "stat", val.pos, file, path, diags)?;
            let delta = require_i64(obj, "delta", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AddActorStatFixed { actor, stat, delta })
        }
        "set_outfit" => {
            check_known_fields(obj, &["kind", "actor"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetOutfit { actor })
        }
        "set_outfit_fixed" => {
            check_known_fields(obj, &["kind", "actor", "outfit"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (outfit, _) = require_nonempty_str(obj, "outfit", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetOutfitFixed { actor, outfit })
        }
        "set_pose" => {
            check_known_fields(obj, &["kind", "actor"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetPose { actor })
        }
        "set_pose_fixed" => {
            check_known_fields(obj, &["kind", "actor", "pose"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let (pose, _) = require_nonempty_str(obj, "pose", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetPoseFixed { actor, pose })
        }
        "set_actor_location" => {
            check_known_fields(obj, &["kind", "actor"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::SetActorLocation { actor })
        }
        "set_actor_location_fixed" => {
            check_known_fields(obj, &["kind", "actor", "location"], file, path, diags);
            let (actor, _) = require_nonempty_str(obj, "actor", val.pos, file, path, diags)?;
            let location = opt_nonempty_str(obj, "location", file, path, diags).map(|(s, _)| s);
            Some(BuiltinEffectSpec::SetActorLocationFixed { actor, location })
        }
        "advance_quest" => {
            check_known_fields(obj, &["kind", "quest"], file, path, diags);
            let (quest, _) = require_nonempty_str(obj, "quest", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AdvanceQuest { quest })
        }
        "advance_quest_to" => {
            check_known_fields(obj, &["kind", "quest", "to_stage"], file, path, diags);
            let (quest, _) = require_nonempty_str(obj, "quest", val.pos, file, path, diags)?;
            let (to_stage, _) = require_nonempty_str(obj, "to_stage", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AdvanceQuestTo { quest, to_stage })
        }
        "travel" => {
            check_known_fields(obj, &["kind"], file, path, diags);
            Some(BuiltinEffectSpec::Travel)
        }
        "travel_to" => {
            check_known_fields(obj, &["kind", "to"], file, path, diags);
            let (to, _) = require_nonempty_str(obj, "to", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::TravelTo { to })
        }
        "restock_shop" => {
            check_known_fields(obj, &["kind"], file, path, diags);
            Some(BuiltinEffectSpec::RestockShop)
        }
        "restock_shop_fixed" => {
            check_known_fields(obj, &["kind", "shop"], file, path, diags);
            let (shop, _) = require_nonempty_str(obj, "shop", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RestockShopFixed { shop })
        }
        "roll_loot" => {
            check_known_fields(obj, &["kind"], file, path, diags);
            Some(BuiltinEffectSpec::RollLoot)
        }
        "roll_loot_fixed" => {
            check_known_fields(obj, &["kind", "table"], file, path, diags);
            let (table, _) = require_nonempty_str(obj, "table", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::RollLootFixed { table })
        }
        "grant_bundle" => {
            check_known_fields(obj, &["kind", "grants"], file, path, diags);
            let grants = parse_grants_field(obj, "grants", val.pos, file, path, diags);
            Some(BuiltinEffectSpec::GrantBundle { grants })
        }
        "advance_clock" => {
            check_known_fields(obj, &["kind"], file, path, diags);
            Some(BuiltinEffectSpec::AdvanceClock)
        }
        "advance_clock_fixed" => {
            check_known_fields(obj, &["kind", "minutes"], file, path, diags);
            let minutes = require_u64(obj, "minutes", val.pos, file, path, diags)?;
            Some(BuiltinEffectSpec::AdvanceClockFixed { minutes })
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("unknown built-in effect kind `{kind}`"),
            ));
            None
        }
    }
}

fn parse_grants_field(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Vec<RawGrant> {
    let mut out = Vec::new();
    let Some(val) = require_field(obj, key, parent_pos, file, path, diags) else {
        return out;
    };
    let p = format!("{path}.{key}");
    let Some(arr) = val.as_array() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            val.pos.line,
            val.pos.column,
            p,
            "expected array of grants",
        ));
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let gp = format!("{p}[{i}]");
        if let Some(g) = parse_single_grant(item, file, &gp, diags) {
            out.push(g);
        }
    }
    out
}

pub(crate) fn parse_single_grant(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<RawGrant> {
    let obj = require_obj(val, file, path, diags)?;
    let (kind, kloc) = require_nonempty_str(obj, "kind", val.pos, file, path, diags)?;
    match kind.as_str() {
        "currency" => {
            check_known_fields(obj, &["kind", "currency", "amount"], file, path, diags);
            let (currency, _) = require_nonempty_str(obj, "currency", val.pos, file, path, diags)?;
            let amount = require_i64(obj, "amount", val.pos, file, path, diags)?;
            Some(RawGrant::Currency { currency, amount })
        }
        "item" => {
            check_known_fields(obj, &["kind", "item", "qty"], file, path, diags);
            let (item, _) = require_nonempty_str(obj, "item", val.pos, file, path, diags)?;
            let qty = require_u32(obj, "qty", val.pos, file, path, diags)?;
            Some(RawGrant::Item { item, qty })
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("invalid grant kind `{kind}`; expected `currency` or `item`"),
            ));
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Story & Graph parsers
// ---------------------------------------------------------------------------

fn parse_labels_map(
    obj: &BTreeMap<String, SpannedEntry>,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Vec<RawLabelDef> {
    let mut labels = Vec::new();
    let Some(entry) = obj.get("labels") else {
        return labels;
    };
    let lp = format!("{path}.labels");
    let Some(map) = require_obj(&entry.value, file, &lp, diags) else {
        return labels;
    };
    for (label_name, e) in map {
        let kp = format!("{lp}.{label_name}");
        if label_name.is_empty() {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.key_pos.line,
                e.key_pos.column,
                kp,
                "label name must not be empty",
            ));
            continue;
        }
        if let Some(target) = e.value.as_str() {
            if target.is_empty() {
                diags.push(Diagnostic::error(
                    code::SCHEMA_INVALID_VALUE,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    kp,
                    "label target must be a non-empty node ID string",
                ));
            } else {
                labels.push(RawLabelDef {
                    name: label_name.clone(),
                    target: target.to_string(),
                    params: Vec::new(),
                    loc: SourceLoc::new(file, e.value.pos, kp),
                });
            }
        } else if let Some(lobj) = e.value.as_object() {
            check_known_fields(lobj, &["target", "params"], file, &kp, diags);
            if let Some((target, _)) =
                require_nonempty_str(lobj, "target", e.value.pos, file, &kp, diags)
            {
                let mut params = Vec::new();
                let mut seen = BTreeSet::new();
                if let Some(pe) = lobj.get("params") {
                    if let Some(arr) = pe.value.as_array() {
                        for (pi, pitem) in arr.iter().enumerate() {
                            let pp = format!("{kp}.params[{pi}]");
                            match pitem.as_str() {
                                Some(s) if !s.is_empty() => {
                                    if !seen.insert(s.to_string()) {
                                        diags.push(Diagnostic::error(
                                            code::SCHEMA_INVALID_VALUE,
                                            file,
                                            pitem.pos.line,
                                            pitem.pos.column,
                                            pp,
                                            format!("duplicate label parameter `{s}`"),
                                        ));
                                    } else {
                                        params.push(s.to_string());
                                    }
                                }
                                _ => diags.push(Diagnostic::error(
                                    code::SCHEMA_INVALID_VALUE,
                                    file,
                                    pitem.pos.line,
                                    pitem.pos.column,
                                    pp,
                                    "label parameter must be a non-empty string",
                                )),
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            pe.value.pos.line,
                            pe.value.pos.column,
                            format!("{kp}.params"),
                            "expected array for label `params`",
                        ));
                    }
                }
                labels.push(RawLabelDef {
                    name: label_name.clone(),
                    target,
                    params,
                    loc: SourceLoc::new(file, e.value.pos, kp),
                });
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.value.pos.line,
                e.value.pos.column,
                kp,
                "label target must be a non-empty node ID string or `{target, params}` object",
            ));
        }
    }
    labels
}

fn parse_story(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> Option<RawStory> {
    let path = "story";
    let obj = require_obj(root, file, path, diags)?;
    check_known_fields(obj, &["labels", "nodes"], file, path, diags);
    let labels = parse_labels_map(obj, file, path, diags);
    let mut nodes = Vec::new();
    if let Some(nval) = require_field(obj, "nodes", root.pos, file, path, diags) {
        if let Some(arr) = nval.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let np = format!("story.nodes[{i}]");
                if let Some(node) = parse_story_node(item, file, &np, false, diags) {
                    nodes.push(node);
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                nval.pos.line,
                nval.pos.column,
                "story.nodes",
                "expected array for `nodes`",
            ));
        }
    }
    Some(RawStory {
        file: file.to_string(),
        labels,
        nodes,
    })
}

fn parse_graph(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> Option<RawGraph> {
    let path = "graph";
    let obj = require_obj(root, file, path, diags)?;
    check_known_fields(obj, &["labels", "nodes", "edges"], file, path, diags);
    let labels = parse_labels_map(obj, file, path, diags);
    let mut nodes = Vec::new();
    if let Some(nval) = require_field(obj, "nodes", root.pos, file, path, diags) {
        if let Some(arr) = nval.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let np = format!("graph.nodes[{i}]");
                if let Some(node) = parse_story_node(item, file, &np, true, diags) {
                    nodes.push(node);
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                nval.pos.line,
                nval.pos.column,
                "graph.nodes",
                "expected array for `nodes`",
            ));
        }
    }

    let mut edges = Vec::new();
    if let Some(eval) = require_field(obj, "edges", root.pos, file, path, diags) {
        if let Some(arr) = eval.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let ep = format!("graph.edges[{i}]");
                if let Some(edge) = parse_graph_edge(item, file, &ep, diags) {
                    edges.push(edge);
                }
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                eval.pos.line,
                eval.pos.column,
                "graph.edges",
                "expected array for `edges`",
            ));
        }
    }

    Some(RawGraph {
        file: file.to_string(),
        labels,
        nodes,
        edges,
    })
}

fn check_editor_coord(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) {
    if let Some(entry) = obj.get(key) {
        match entry.value.value {
            JsonValue::Number(JsonNumber::Int(_) | JsonNumber::UInt(_) | JsonNumber::Float(_))
            | JsonValue::Null => {}
            _ => diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                entry.value.pos.line,
                entry.value.pos.column,
                format!("{path}.{key}"),
                format!("editor coordinate `{key}` must be a number"),
            )),
        }
    }
}

fn parse_story_node(
    val: &SpannedJson,
    file: &str,
    path: &str,
    allow_editor_fields: bool,
    diags: &mut Diagnostics,
) -> Option<RawStoryNode> {
    let obj = require_obj(val, file, path, diags)?;
    let (id, id_loc) = require_nonempty_str(obj, "id", val.pos, file, path, diags)?;
    let (kind, kloc) = require_nonempty_str(obj, "kind", val.pos, file, path, diags)?;

    // Optional editor layout/annotation metadata (`editor_x`, `editor_y`, `comment`,
    // plus legacy bare `x`/`y` on non-cue nodes) is permitted on both `story.json` and
    // `graph.json` nodes so graph round-trips stay lossless; these fields are ignored
    // during compilation and never affect `Program::content_hash` or `state_hash`.
    // On `cue` nodes (`cue:show`), bare `x`/`y` are integer gameplay stage coordinates
    // and must never be conflated with editor canvas coordinates.
    let is_cue_show =
        kind == "cue" && obj.get("cue_kind").and_then(|e| e.value.as_str()) == Some("show");
    check_editor_coord(obj, "editor_x", file, path, diags);
    check_editor_coord(obj, "editor_y", file, path, diags);
    if !is_cue_show {
        check_editor_coord(obj, "x", file, path, diags);
        check_editor_coord(obj, "y", file, path, diags);
    }
    if let Some(c) = obj.get("comment") {
        if !matches!(c.value.value, JsonValue::Str(_) | JsonValue::Null) {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                c.value.pos.line,
                c.value.pos.column,
                format!("{path}.comment"),
                "editor `comment` must be a string",
            ));
        }
    }

    let extra: &[&str] = if is_cue_show {
        &["editor_x", "editor_y", "comment"]
    } else {
        &["editor_x", "editor_y", "x", "y", "comment"]
    };
    let check_fields = |base: &[&str], d: &mut Diagnostics| {
        let mut allowed: Vec<&str> = base.to_vec();
        allowed.extend_from_slice(extra);
        check_known_fields(obj, &allowed, file, path, d);
    };

    let instruction = match kind.as_str() {
        "say" => {
            check_fields(
                &["id", "kind", "speaker", "face", "text", "args", "voice"],
                diags,
            );
            let speaker = opt_nonempty_str(obj, "speaker", file, path, diags);
            let face = opt_nonempty_str(obj, "face", file, path, diags).map(|(s, _)| s);
            let (text, text_loc) = require_nonempty_str(obj, "text", val.pos, file, path, diags)?;
            let args = parse_expr_map_field(obj, "args", file, path, diags);
            let voice = opt_nonempty_str(obj, "voice", file, path, diags);
            RawInstruction::Say {
                speaker,
                face,
                text,
                text_loc,
                args,
                voice,
            }
        }
        "menu" => {
            if allow_editor_fields {
                check_fields(&["id", "kind", "text"], diags);
                let text = opt_nonempty_str(obj, "text", file, path, diags);
                RawInstruction::Menu {
                    text,
                    options: Vec::new(),
                }
            } else {
                check_fields(&["id", "kind", "text", "options"], diags);
                let text = opt_nonempty_str(obj, "text", file, path, diags);
                let mut options = Vec::new();
                if let Some(oval) = require_field(obj, "options", val.pos, file, path, diags) {
                    if let Some(arr) = oval.as_array() {
                        for (i, item) in arr.iter().enumerate() {
                            let op = format!("{path}.options[{i}]");
                            if let Some(opt) = parse_menu_option(item, file, &op, diags) {
                                options.push(opt);
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            oval.pos.line,
                            oval.pos.column,
                            format!("{path}.options"),
                            "expected array for `options`",
                        ));
                    }
                }
                RawInstruction::Menu { text, options }
            }
        }
        "screen" => {
            check_fields(&["id", "kind", "screen"], diags);
            let (screen, _) = require_nonempty_str(obj, "screen", val.pos, file, path, diags)?;
            RawInstruction::Screen { screen }
        }
        "minigame" | "start_minigame" => {
            check_fields(&["id", "kind", "minigame", "params"], diags);
            let (minigame, _) = require_nonempty_str(obj, "minigame", val.pos, file, path, diags)?;
            let params = parse_expr_map_field(obj, "params", file, path, diags);
            RawInstruction::StartMinigame { minigame, params }
        }
        "set" => {
            check_fields(&["id", "kind", "name", "expr"], diags);
            let (name, _) = require_nonempty_str(obj, "name", val.pos, file, path, diags)?;
            let (expr, expr_loc) = require_nonempty_str(obj, "expr", val.pos, file, path, diags)?;
            RawInstruction::Set {
                name,
                expr,
                expr_loc,
            }
        }
        "let" => {
            check_fields(&["id", "kind", "name", "expr"], diags);
            let (name, _) = require_nonempty_str(obj, "name", val.pos, file, path, diags)?;
            let (expr, expr_loc) = require_nonempty_str(obj, "expr", val.pos, file, path, diags)?;
            RawInstruction::Let {
                name,
                expr,
                expr_loc,
            }
        }
        "add_var" => {
            check_fields(&["id", "kind", "name", "delta"], diags);
            let (name, _) = require_nonempty_str(obj, "name", val.pos, file, path, diags)?;
            let (delta, delta_loc) =
                require_nonempty_str(obj, "delta", val.pos, file, path, diags)?;
            RawInstruction::AddVar {
                name,
                delta,
                delta_loc,
            }
        }
        "host" => {
            check_fields(&["id", "kind", "effect", "arg", "args"], diags);
            let (effect, _) = require_nonempty_str(obj, "effect", val.pos, file, path, diags)?;
            let (args, is_named_args) = parse_host_args(obj, file, path, diags);
            RawInstruction::Host {
                effect,
                args,
                is_named_args,
            }
        }
        "cue" => {
            let cue = parse_cue_fields(obj, val.pos, file, path, extra, diags)?;
            RawInstruction::Cue(cue)
        }
        "jump" => {
            check_fields(&["id", "kind", "target"], diags);
            let (target, target_loc) =
                require_nonempty_str(obj, "target", val.pos, file, path, diags)?;
            RawInstruction::Jump { target, target_loc }
        }
        "jump_if" => {
            check_fields(&["id", "kind", "condition", "target"], diags);
            let (condition, cond_loc) =
                require_nonempty_str(obj, "condition", val.pos, file, path, diags)?;
            let (target, target_loc) =
                require_nonempty_str(obj, "target", val.pos, file, path, diags)?;
            RawInstruction::JumpIf {
                condition,
                cond_loc,
                target,
                target_loc,
            }
        }
        "switch" => {
            check_fields(&["id", "kind", "expr", "cases", "default"], diags);
            let (expr, expr_loc) = require_nonempty_str(obj, "expr", val.pos, file, path, diags)?;
            let mut cases = Vec::new();
            if let Some(cval) = require_field(obj, "cases", val.pos, file, path, diags) {
                if let Some(arr) = cval.as_array() {
                    for (ci, citem) in arr.iter().enumerate() {
                        let cp = format!("{path}.cases[{ci}]");
                        if let Some(cobj) = require_obj(citem, file, &cp, diags) {
                            check_known_fields(cobj, &["value", "target"], file, &cp, diags);
                            if let (Some((value, value_loc)), Some((target, target_loc))) = (
                                require_nonempty_str(cobj, "value", citem.pos, file, &cp, diags),
                                require_nonempty_str(cobj, "target", citem.pos, file, &cp, diags),
                            ) {
                                cases.push(RawSwitchCase {
                                    value,
                                    value_loc,
                                    target,
                                    target_loc,
                                });
                            }
                        }
                    }
                } else {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_TYPE_MISMATCH,
                        file,
                        cval.pos.line,
                        cval.pos.column,
                        format!("{path}.cases"),
                        "expected array for `cases`",
                    ));
                }
            }
            let default = opt_nonempty_str(obj, "default", file, path, diags);
            RawInstruction::Switch {
                expr,
                expr_loc,
                cases,
                default,
            }
        }
        "call" => {
            check_fields(&["id", "kind", "target", "args", "preserve_stage"], diags);
            let (target, target_loc) =
                require_nonempty_str(obj, "target", val.pos, file, path, diags)?;
            let mut args = Vec::new();
            if let Some(ae) = obj.get("args") {
                if let Some(arr) = ae.value.as_array() {
                    for (ai, aitem) in arr.iter().enumerate() {
                        let ap = format!("{path}.args[{ai}]");
                        match aitem.as_str() {
                            Some(s) if !s.is_empty() => {
                                args.push((s.to_string(), SourceLoc::new(file, aitem.pos, ap)));
                            }
                            _ => diags.push(Diagnostic::error(
                                code::SCHEMA_INVALID_VALUE,
                                file,
                                aitem.pos.line,
                                aitem.pos.column,
                                ap,
                                "call argument must be a non-empty expression string",
                            )),
                        }
                    }
                } else {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_TYPE_MISMATCH,
                        file,
                        ae.value.pos.line,
                        ae.value.pos.column,
                        format!("{path}.args"),
                        "expected array for call `args`",
                    ));
                }
            }
            let preserve_stage = if let Some(pe) = obj.get("preserve_stage") {
                match pe.value.as_bool() {
                    Some(b) => b,
                    None => {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            pe.value.pos.line,
                            pe.value.pos.column,
                            format!("{path}.preserve_stage"),
                            "expected boolean for `preserve_stage`",
                        ));
                        false
                    }
                }
            } else {
                false
            };
            RawInstruction::Call {
                target,
                target_loc,
                args,
                preserve_stage,
            }
        }
        "return" => {
            check_fields(&["id", "kind"], diags);
            RawInstruction::Return
        }
        "end" => {
            check_fields(&["id", "kind"], diags);
            RawInstruction::End
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("unknown instruction kind `{kind}`"),
            ));
            return None;
        }
    };

    Some(RawStoryNode {
        id,
        loc: id_loc,
        instruction,
    })
}

fn parse_cue_fields(
    obj: &BTreeMap<String, SpannedEntry>,
    parent_pos: SourcePos,
    file: &str,
    path: &str,
    extra: &[&str],
    diags: &mut Diagnostics,
) -> Option<RawCue> {
    let (cue_kind, kloc) = require_nonempty_str(obj, "cue_kind", parent_pos, file, path, diags)?;
    let check_fields = |base: &[&str], d: &mut Diagnostics| {
        let mut allowed: Vec<&str> = base.to_vec();
        allowed.extend_from_slice(extra);
        check_known_fields(obj, &allowed, file, path, d);
    };
    match cue_kind.as_str() {
        "background" => {
            check_fields(&["id", "kind", "cue_kind", "asset"], diags);
            let (asset, asset_loc) =
                require_nonempty_str(obj, "asset", parent_pos, file, path, diags)?;
            Some(RawCue::Background { asset, asset_loc })
        }
        "scene" => {
            check_fields(&["id", "kind", "cue_kind", "asset"], diags);
            let (asset, asset_loc) =
                require_nonempty_str(obj, "asset", parent_pos, file, path, diags)?;
            Some(RawCue::Scene { asset, asset_loc })
        }
        "show" => {
            check_fields(
                &[
                    "id", "kind", "cue_kind", "actor", "asset", "layer", "x", "y",
                ],
                diags,
            );
            let (actor, _) = require_nonempty_str(obj, "actor", parent_pos, file, path, diags)?;
            let (asset, asset_loc) =
                require_nonempty_str(obj, "asset", parent_pos, file, path, diags)?;
            let layer = require_i32(obj, "layer", parent_pos, file, path, diags)?;
            let x = require_i32(obj, "x", parent_pos, file, path, diags)?;
            let y = require_i32(obj, "y", parent_pos, file, path, diags)?;
            Some(RawCue::Show {
                actor,
                asset,
                asset_loc,
                layer,
                x,
                y,
            })
        }
        "hide" => {
            check_fields(&["id", "kind", "cue_kind", "actor"], diags);
            let (actor, _) = require_nonempty_str(obj, "actor", parent_pos, file, path, diags)?;
            Some(RawCue::Hide { actor })
        }
        "hide_all" => {
            check_fields(&["id", "kind", "cue_kind"], diags);
            Some(RawCue::HideAll)
        }
        "audio" => {
            check_fields(&["id", "kind", "cue_kind", "channel", "cue"], diags);
            let (channel, _) = require_nonempty_str(obj, "channel", parent_pos, file, path, diags)?;
            let (cue, cue_loc) = require_nonempty_str(obj, "cue", parent_pos, file, path, diags)?;
            Some(RawCue::Audio {
                channel,
                cue,
                cue_loc,
            })
        }
        "stop_audio" => {
            check_fields(&["id", "kind", "cue_kind", "channel"], diags);
            let (channel, _) = require_nonempty_str(obj, "channel", parent_pos, file, path, diags)?;
            Some(RawCue::StopAudio { channel })
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("unknown cue_kind `{cue_kind}`"),
            ));
            None
        }
    }
}

fn parse_effects_array(
    obj: &BTreeMap<String, SpannedEntry>,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Vec<RawEffect> {
    let mut out = Vec::new();
    let Some(entry) = obj.get("effects") else {
        return out;
    };
    let ep = format!("{path}.effects");
    let Some(arr) = entry.value.as_array() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            entry.value.pos.line,
            entry.value.pos.column,
            ep,
            "expected array for `effects`",
        ));
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let p = format!("{ep}[{i}]");
        let Some(eobj) = require_obj(item, file, &p, diags) else {
            continue;
        };
        let Some((kind, kloc)) = require_nonempty_str(eobj, "kind", item.pos, file, &p, diags)
        else {
            continue;
        };
        match kind.as_str() {
            "set" => {
                check_known_fields(eobj, &["kind", "name", "expr"], file, &p, diags);
                if let (Some((name, _)), Some((expr, loc))) = (
                    require_nonempty_str(eobj, "name", item.pos, file, &p, diags),
                    require_nonempty_str(eobj, "expr", item.pos, file, &p, diags),
                ) {
                    out.push(RawEffect::Set { name, expr, loc });
                }
            }
            "add_var" => {
                check_known_fields(eobj, &["kind", "name", "delta"], file, &p, diags);
                if let (Some((name, _)), Some((delta, loc))) = (
                    require_nonempty_str(eobj, "name", item.pos, file, &p, diags),
                    require_nonempty_str(eobj, "delta", item.pos, file, &p, diags),
                ) {
                    out.push(RawEffect::AddVar { name, delta, loc });
                }
            }
            "host" => {
                check_known_fields(eobj, &["kind", "effect", "arg", "args"], file, &p, diags);
                if let Some((effect, loc)) =
                    require_nonempty_str(eobj, "effect", item.pos, file, &p, diags)
                {
                    let (args, is_named_args) = parse_host_args(eobj, file, &p, diags);
                    out.push(RawEffect::Host {
                        effect,
                        args,
                        is_named_args,
                        loc,
                    });
                }
            }
            _ => diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("unknown effect kind `{kind}`; expected `set`, `add_var`, or `host`"),
            )),
        }
    }
    out
}

fn parse_expr_map_field(
    obj: &BTreeMap<String, SpannedEntry>,
    field: &str,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> BTreeMap<String, (String, SourceLoc)> {
    let mut out = BTreeMap::new();
    let Some(entry) = obj.get(field) else {
        return out;
    };
    let fp = format!("{path}.{field}");
    let Some(map) = require_obj(&entry.value, file, &fp, diags) else {
        return out;
    };
    for (k, e) in map {
        let kp = format!("{fp}.{k}");
        if k.is_empty() {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.key_pos.line,
                e.key_pos.column,
                kp,
                format!("`{field}` key must not be empty"),
            ));
            continue;
        }
        match e.value.as_str() {
            Some(s) if !s.is_empty() => {
                out.insert(
                    k.clone(),
                    (s.to_string(), SourceLoc::new(file, e.value.pos, kp)),
                );
            }
            _ => diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.value.pos.line,
                e.value.pos.column,
                kp,
                format!("`{field}.{k}` must be a non-empty expression string"),
            )),
        }
    }
    out
}

fn parse_host_args(
    obj: &BTreeMap<String, SpannedEntry>,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> (BTreeMap<String, (String, SourceLoc)>, bool) {
    let has_arg = obj.contains_key("arg");
    let has_args = obj.contains_key("args");
    if has_arg && has_args {
        let pos = obj.get("args").map_or(SourcePos::ZERO, |e| e.value.pos);
        diags.push(Diagnostic::error(
            code::SCHEMA_INVALID_VALUE,
            file,
            pos.line,
            pos.column,
            format!("{path}.args"),
            "host invocation cannot specify both `arg` and `args`",
        ));
        return (BTreeMap::new(), true);
    }
    if has_args {
        (parse_expr_map_field(obj, "args", file, path, diags), true)
    } else if let Some((expr, loc)) = opt_nonempty_str(obj, "arg", file, path, diags) {
        let mut map = BTreeMap::new();
        map.insert("arg".to_string(), (expr, loc));
        (map, false)
    } else {
        (BTreeMap::new(), false)
    }
}

fn parse_menu_option(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<RawMenuOption> {
    let obj = require_obj(val, file, path, diags)?;
    check_known_fields(
        obj,
        &["label_key", "condition", "effects", "target"],
        file,
        path,
        diags,
    );
    let (label_key, label_loc) =
        require_nonempty_str(obj, "label_key", val.pos, file, path, diags)?;
    let condition = opt_nonempty_str(obj, "condition", file, path, diags);
    let effects = parse_effects_array(obj, file, path, diags);
    let target = opt_nonempty_str(obj, "target", file, path, diags);
    Some(RawMenuOption {
        label_key,
        label_loc,
        condition,
        effects,
        target,
    })
}

fn parse_graph_edge(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<RawGraphEdge> {
    let obj = require_obj(val, file, path, diags)?;
    check_known_fields(
        obj,
        &[
            "from",
            "from_port",
            "to",
            "to_port",
            "label_key",
            "condition",
            "effects",
            "target_label",
            "comment",
        ],
        file,
        path,
        diags,
    );
    let (from, from_loc) = require_nonempty_str(obj, "from", val.pos, file, path, diags)?;
    let (fp_str, fp_loc) = require_nonempty_str(obj, "from_port", val.pos, file, path, diags)?;
    let (to, _) = require_nonempty_str(obj, "to", val.pos, file, path, diags)?;
    let (tp_str, tp_loc) = require_nonempty_str(obj, "to_port", val.pos, file, path, diags)?;

    if tp_str != "in" {
        diags.push(Diagnostic::error(
            code::GRAPH_INVALID_PORT,
            file,
            tp_loc.pos.line,
            tp_loc.pos.column,
            tp_loc.path,
            format!("invalid target port `{tp_str}`; expected `in`"),
        ));
    }

    let from_port = match fp_str.as_str() {
        "next" => RawPortKind::Next,
        "option" => RawPortKind::Option,
        _ => {
            diags.push(Diagnostic::error(
                code::GRAPH_INVALID_PORT,
                file,
                fp_loc.pos.line,
                fp_loc.pos.column,
                fp_loc.path,
                format!("invalid source port `{fp_str}`; expected `next` or `option`"),
            ));
            return None;
        }
    };

    let label_key = opt_nonempty_str(obj, "label_key", file, path, diags);
    let condition = opt_nonempty_str(obj, "condition", file, path, diags);
    let effects = parse_effects_array(obj, file, path, diags);
    let target_label = opt_nonempty_str(obj, "target_label", file, path, diags);

    Some(RawGraphEdge {
        from,
        from_port,
        to,
        loc: from_loc,
        label_key,
        condition,
        effects,
        target_label,
    })
}

// ---------------------------------------------------------------------------
// Catalogs & i18n & Assets parsers
// ---------------------------------------------------------------------------

fn parse_actors(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> Vec<RawActor> {
    let mut out = Vec::new();
    let Some(obj) = require_obj(root, file, "actors", diags) else {
        return out;
    };
    check_known_fields(obj, &["actors", "pose_templates"], file, "actors", diags);
    let pose_templates = parse_pose_templates(obj, file, diags);
    let Some(arr_val) = require_field(obj, "actors", root.pos, file, "actors", diags) else {
        return out;
    };
    let Some(arr) = arr_val.as_array() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            arr_val.pos.line,
            arr_val.pos.column,
            "actors.actors",
            "expected array for `actors`",
        ));
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let ap = format!("actors.actors[{i}]");
        let Some(aobj) = require_obj(item, file, &ap, diags) else {
            continue;
        };
        check_known_fields(
            aobj,
            &[
                "id",
                "name_key",
                "outfit_var",
                "pose_var",
                "location_var",
                "default_outfit",
                "default_pose",
                "default_location",
                "outfits",
                "pose_template",
                "poses",
                "stats",
            ],
            file,
            &ap,
            diags,
        );
        let (
            Some((id, loc)),
            Some((name_key, name_key_loc)),
            Some((outfit_var, _)),
            Some((pose_var, _)),
            Some((default_outfit, _)),
            Some((default_pose, _)),
        ) = (
            require_nonempty_str(aobj, "id", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "name_key", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "outfit_var", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "pose_var", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "default_outfit", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "default_pose", item.pos, file, &ap, diags),
        )
        else {
            continue;
        };
        let location_var = opt_nonempty_str(aobj, "location_var", file, &ap, diags).map(|(s, _)| s);
        let default_location =
            opt_nonempty_str(aobj, "default_location", file, &ap, diags).map(|(s, _)| s);

        let mut outfits = Vec::new();
        if let Some(ov) = require_field(aobj, "outfits", item.pos, file, &ap, diags) {
            if let Some(oarr) = ov.as_array() {
                for (oi, oitem) in oarr.iter().enumerate() {
                    let op = format!("{ap}.outfits[{oi}]");
                    if let Some(oobj) = require_obj(oitem, file, &op, diags) {
                        check_known_fields(oobj, &["id", "layers"], file, &op, diags);
                        if let Some((oid, _)) =
                            require_nonempty_str(oobj, "id", oitem.pos, file, &op, diags)
                        {
                            let mut layers = Vec::new();
                            if let Some(lv) =
                                require_field(oobj, "layers", oitem.pos, file, &op, diags)
                            {
                                if let Some(larr) = lv.as_array() {
                                    for (li, litem) in larr.iter().enumerate() {
                                        let lp = format!("{op}.layers[{li}]");
                                        if let Some(lobj) = require_obj(litem, file, &lp, diags) {
                                            check_known_fields(
                                                lobj,
                                                &["slot", "asset", "z"],
                                                file,
                                                &lp,
                                                diags,
                                            );
                                            if let (
                                                Some((slot, _)),
                                                Some((asset, asset_loc)),
                                                Some(z),
                                            ) = (
                                                require_nonempty_str(
                                                    lobj, "slot", litem.pos, file, &lp, diags,
                                                ),
                                                require_nonempty_str(
                                                    lobj, "asset", litem.pos, file, &lp, diags,
                                                ),
                                                require_i32(lobj, "z", litem.pos, file, &lp, diags),
                                            ) {
                                                layers.push(RawLayer {
                                                    slot,
                                                    asset,
                                                    asset_loc,
                                                    z,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                            outfits.push(RawOutfit { id: oid, layers });
                        }
                    }
                }
            }
        }

        let mut poses = Vec::new();
        let template_name = opt_nonempty_str(aobj, "pose_template", file, &ap, diags);
        if let Some((ref tname, ref tloc)) = template_name {
            if let Some(entries) = pose_templates.get(tname) {
                for (pid, pattern) in entries {
                    let expanded = pattern.replace("{actor}", &id).replace("{pose}", pid);
                    if expanded.is_empty() || expanded.contains('{') || expanded.contains('}') {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_INVALID_VALUE,
                            file,
                            tloc.pos.line,
                            tloc.pos.column,
                            &tloc.path,
                            format!(
                                "pose template `{tname}` produced invalid asset ID `{expanded}` for actor `{id}` pose `{pid}`"
                            ),
                        ));
                    } else {
                        poses.push(RawPose {
                            id: pid.clone(),
                            asset: expanded,
                            asset_loc: tloc.clone(),
                        });
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_INVALID_VALUE,
                    file,
                    tloc.pos.line,
                    tloc.pos.column,
                    &tloc.path,
                    format!("unknown pose_template `{tname}`"),
                ));
            }
        }

        if let Some(pe) = aobj.get("poses") {
            if let Some(parr) = pe.value.as_array() {
                for (pi, pitem) in parr.iter().enumerate() {
                    let pp = format!("{ap}.poses[{pi}]");
                    if let Some(pobj) = require_obj(pitem, file, &pp, diags) {
                        check_known_fields(pobj, &["id", "asset"], file, &pp, diags);
                        if let (Some((pid, _)), Some((asset, asset_loc))) = (
                            require_nonempty_str(pobj, "id", pitem.pos, file, &pp, diags),
                            require_nonempty_str(pobj, "asset", pitem.pos, file, &pp, diags),
                        ) {
                            if let Some(existing) = poses.iter_mut().find(|p| p.id == pid) {
                                existing.asset = asset;
                                existing.asset_loc = asset_loc;
                            } else {
                                poses.push(RawPose {
                                    id: pid,
                                    asset,
                                    asset_loc,
                                });
                            }
                        }
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_TYPE_MISMATCH,
                    file,
                    pe.value.pos.line,
                    pe.value.pos.column,
                    format!("{ap}.poses"),
                    "expected array for `poses`",
                ));
            }
        } else if template_name.is_none() {
            diags.push(Diagnostic::error(
                code::SCHEMA_MISSING_FIELD,
                file,
                item.pos.line,
                item.pos.column,
                format!("{ap}.poses"),
                "missing required field `poses` (or `pose_template`)",
            ));
        }

        let mut stats = Vec::new();
        if let Some(se) = aobj.get("stats") {
            if let Some(sarr) = se.value.as_array() {
                for (si, sitem) in sarr.iter().enumerate() {
                    let sp = format!("{ap}.stats[{si}]");
                    if let Some(sobj) = require_obj(sitem, file, &sp, diags) {
                        check_known_fields(
                            sobj,
                            &["id", "var", "min", "max", "default"],
                            file,
                            &sp,
                            diags,
                        );
                        if let (
                            Some((sid, _)),
                            Some((var, _)),
                            Some(min),
                            Some(max),
                            Some(default),
                        ) = (
                            require_nonempty_str(sobj, "id", sitem.pos, file, &sp, diags),
                            require_nonempty_str(sobj, "var", sitem.pos, file, &sp, diags),
                            require_i64(sobj, "min", sitem.pos, file, &sp, diags),
                            require_i64(sobj, "max", sitem.pos, file, &sp, diags),
                            require_i64(sobj, "default", sitem.pos, file, &sp, diags),
                        ) {
                            stats.push(RawStat {
                                id: sid,
                                var,
                                min,
                                max,
                                default,
                            });
                        }
                    }
                }
            }
        }

        out.push(RawActor {
            id,
            name_key,
            name_key_loc,
            outfit_var,
            pose_var,
            location_var,
            default_outfit,
            default_pose,
            default_location,
            outfits,
            poses,
            stats,
            loc,
        });
    }
    out
}

fn parse_pose_templates(
    obj: &BTreeMap<String, SpannedEntry>,
    file: &str,
    diags: &mut Diagnostics,
) -> BTreeMap<String, Vec<(String, String)>> {
    let mut templates = BTreeMap::new();
    let Some(entry) = obj.get("pose_templates") else {
        return templates;
    };
    let tp = "actors.pose_templates";
    let Some(map) = require_obj(&entry.value, file, tp, diags) else {
        return templates;
    };
    for (tname, te) in map {
        let p = format!("{tp}.{tname}");
        let Some(tobj) = require_obj(&te.value, file, &p, diags) else {
            continue;
        };
        check_known_fields(tobj, &["asset_pattern", "poses"], file, &p, diags);
        let default_pattern =
            opt_nonempty_str(tobj, "asset_pattern", file, &p, diags).map(|(s, _)| s);
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(pv) = require_field(tobj, "poses", te.value.pos, file, &p, diags) {
            if let Some(arr) = pv.as_array() {
                for (pi, pitem) in arr.iter().enumerate() {
                    let pp = format!("{p}.poses[{pi}]");
                    if let Some(pid) = pitem.as_str() {
                        if pid.is_empty() {
                            diags.push(Diagnostic::error(
                                code::SCHEMA_INVALID_VALUE,
                                file,
                                pitem.pos.line,
                                pitem.pos.column,
                                pp,
                                "pose ID in template must not be empty",
                            ));
                            continue;
                        }
                        let Some(ref pat) = default_pattern else {
                            diags.push(Diagnostic::error(
                                code::SCHEMA_MISSING_FIELD,
                                file,
                                pitem.pos.line,
                                pitem.pos.column,
                                format!("{p}.asset_pattern"),
                                "string pose entries in pose_template require `asset_pattern`",
                            ));
                            continue;
                        };
                        if !seen.insert(pid.to_string()) {
                            diags.push(Diagnostic::error(
                                code::SCHEMA_INVALID_VALUE,
                                file,
                                pitem.pos.line,
                                pitem.pos.column,
                                pp,
                                format!("duplicate pose `{pid}` in pose_template `{tname}`"),
                            ));
                        } else {
                            entries.push((pid.to_string(), pat.clone()));
                        }
                    } else if let Some(pobj) = pitem.as_object() {
                        check_known_fields(pobj, &["id", "asset"], file, &pp, diags);
                        if let (Some((pid, _)), Some((asset, _))) = (
                            require_nonempty_str(pobj, "id", pitem.pos, file, &pp, diags),
                            require_nonempty_str(pobj, "asset", pitem.pos, file, &pp, diags),
                        ) {
                            if !seen.insert(pid.clone()) {
                                diags.push(Diagnostic::error(
                                    code::SCHEMA_INVALID_VALUE,
                                    file,
                                    pitem.pos.line,
                                    pitem.pos.column,
                                    pp,
                                    format!("duplicate pose `{pid}` in pose_template `{tname}`"),
                                ));
                            } else {
                                entries.push((pid, asset));
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            pitem.pos.line,
                            pitem.pos.column,
                            pp,
                            "pose template entry must be a string or `{id, asset}` object",
                        ));
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_TYPE_MISMATCH,
                    file,
                    pv.pos.line,
                    pv.pos.column,
                    format!("{p}.poses"),
                    "expected array for pose_template `poses`",
                ));
            }
        }
        templates.insert(tname.clone(), entries);
    }
    templates
}

fn parse_world(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> RawWorld {
    let mut world = RawWorld::default();
    let Some(obj) = require_obj(root, file, "world", diags) else {
        return world;
    };
    check_known_fields(
        obj,
        &[
            "location_var",
            "default_location",
            "locations",
            "schedules",
            "quests",
            "triggers",
            "clues",
        ],
        file,
        "world",
        diags,
    );
    world.location_var =
        opt_nonempty_str(obj, "location_var", file, "world", diags).map(|(s, _)| s);
    world.default_location =
        opt_nonempty_str(obj, "default_location", file, "world", diags).map(|(s, _)| s);

    if let Some(le) = obj.get("locations") {
        if let Some(arr) = le.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let lp = format!("world.locations[{i}]");
                let Some(lobj) = require_obj(item, file, &lp, diags) else {
                    continue;
                };
                check_known_fields(
                    lobj,
                    &["id", "name_key", "background_asset", "exits"],
                    file,
                    &lp,
                    diags,
                );
                let (Some((id, loc)), Some((name_key, name_key_loc))) = (
                    require_nonempty_str(lobj, "id", item.pos, file, &lp, diags),
                    require_nonempty_str(lobj, "name_key", item.pos, file, &lp, diags),
                ) else {
                    continue;
                };
                let background_asset = opt_nonempty_str(lobj, "background_asset", file, &lp, diags);
                let mut exits = Vec::new();
                if let Some(ee) = lobj.get("exits") {
                    if let Some(earr) = ee.value.as_array() {
                        for (ei, eitem) in earr.iter().enumerate() {
                            let ep = format!("{lp}.exits[{ei}]");
                            if let Some(eobj) = require_obj(eitem, file, &ep, diags) {
                                check_known_fields(
                                    eobj,
                                    &["to", "minutes", "condition"],
                                    file,
                                    &ep,
                                    diags,
                                );
                                if let (Some((to, _)), Some(minutes)) = (
                                    require_nonempty_str(eobj, "to", eitem.pos, file, &ep, diags),
                                    require_u32(eobj, "minutes", eitem.pos, file, &ep, diags),
                                ) {
                                    let condition =
                                        opt_nonempty_str(eobj, "condition", file, &ep, diags);
                                    exits.push(RawExit {
                                        to,
                                        minutes,
                                        condition,
                                    });
                                }
                            }
                        }
                    }
                }
                world.locations.push(RawLocation {
                    id,
                    name_key,
                    name_key_loc,
                    background_asset,
                    exits,
                    loc,
                });
            }
        }
    }

    if let Some(se) = obj.get("schedules") {
        if let Some(arr) = se.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let sp = format!("world.schedules[{i}]");
                let Some(sobj) = require_obj(item, file, &sp, diags) else {
                    continue;
                };
                check_known_fields(
                    sobj,
                    &["actor", "location", "start_minute", "end_minute", "days"],
                    file,
                    &sp,
                    diags,
                );
                let (Some((actor, loc)), Some((location, _)), Some(start_minute), Some(end_minute)) = (
                    require_nonempty_str(sobj, "actor", item.pos, file, &sp, diags),
                    require_nonempty_str(sobj, "location", item.pos, file, &sp, diags),
                    require_u16(sobj, "start_minute", item.pos, file, &sp, diags),
                    require_u16(sobj, "end_minute", item.pos, file, &sp, diags),
                ) else {
                    continue;
                };
                let mut days = Vec::new();
                if let Some(dv) = require_field(sobj, "days", item.pos, file, &sp, diags) {
                    if let Some(darr) = dv.as_array() {
                        for (di, ditem) in darr.iter().enumerate() {
                            match ditem.decode_u16() {
                                Ok(d) if d < 7 => days.push(d as u8),
                                _ => diags.push(Diagnostic::error(
                                    code::SCHEMA_INVALID_VALUE,
                                    file,
                                    ditem.pos.line,
                                    ditem.pos.column,
                                    format!("{sp}.days[{di}]"),
                                    "schedule weekday must be an integer in 0..=6",
                                )),
                            }
                        }
                    }
                }
                world.schedules.push(RawSchedule {
                    actor,
                    location,
                    start_minute,
                    end_minute,
                    days,
                    loc,
                });
            }
        }
    }

    if let Some(qe) = obj.get("quests") {
        if let Some(arr) = qe.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let qp = format!("world.quests[{i}]");
                let Some(qobj) = require_obj(item, file, &qp, diags) else {
                    continue;
                };
                check_known_fields(
                    qobj,
                    &["id", "title_key", "stage_var", "entry_stage", "stages"],
                    file,
                    &qp,
                    diags,
                );
                let (
                    Some((id, loc)),
                    Some((title_key, title_key_loc)),
                    Some((stage_var, _)),
                    Some((entry_stage, _)),
                ) = (
                    require_nonempty_str(qobj, "id", item.pos, file, &qp, diags),
                    require_nonempty_str(qobj, "title_key", item.pos, file, &qp, diags),
                    require_nonempty_str(qobj, "stage_var", item.pos, file, &qp, diags),
                    require_nonempty_str(qobj, "entry_stage", item.pos, file, &qp, diags),
                )
                else {
                    continue;
                };
                let mut stages = Vec::new();
                if let Some(sv) = require_field(qobj, "stages", item.pos, file, &qp, diags) {
                    if let Some(sarr) = sv.as_array() {
                        for (si, sitem) in sarr.iter().enumerate() {
                            let stp = format!("{qp}.stages[{si}]");
                            if let Some(stobj) = require_obj(sitem, file, &stp, diags) {
                                check_known_fields(
                                    stobj,
                                    &["id", "title_key", "objective_key", "next"],
                                    file,
                                    &stp,
                                    diags,
                                );
                                if let (Some((sid, _)), Some((stk, stk_loc))) = (
                                    require_nonempty_str(stobj, "id", sitem.pos, file, &stp, diags),
                                    require_nonempty_str(
                                        stobj,
                                        "title_key",
                                        sitem.pos,
                                        file,
                                        &stp,
                                        diags,
                                    ),
                                ) {
                                    let objective_key =
                                        opt_nonempty_str(stobj, "objective_key", file, &stp, diags);
                                    let mut next = Vec::new();
                                    if let Some(ne) = stobj.get("next") {
                                        if let Some(narr) = ne.value.as_array() {
                                            for (ni, nitem) in narr.iter().enumerate() {
                                                if let Some(ns) = nitem.as_str() {
                                                    next.push(ns.to_string());
                                                } else {
                                                    diags.push(Diagnostic::error(
                                                        code::SCHEMA_TYPE_MISMATCH,
                                                        file,
                                                        nitem.pos.line,
                                                        nitem.pos.column,
                                                        format!("{stp}.next[{ni}]"),
                                                        "expected stage ID string",
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                    stages.push(RawQuestStage {
                                        id: sid,
                                        title_key: stk,
                                        title_key_loc: stk_loc,
                                        objective_key,
                                        next,
                                    });
                                }
                            }
                        }
                    }
                }
                world.quests.push(RawQuest {
                    id,
                    title_key,
                    title_key_loc,
                    stage_var,
                    entry_stage,
                    stages,
                    loc,
                });
            }
        }
    }

    if let Some(te) = obj.get("triggers") {
        if let Some(arr) = te.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let tp = format!("world.triggers[{i}]");
                let Some(tobj) = require_obj(item, file, &tp, diags) else {
                    continue;
                };
                check_known_fields(
                    tobj,
                    &[
                        "id",
                        "condition",
                        "once",
                        "fired_var",
                        "cooldown_minutes",
                        "last_fired_var",
                        "command",
                    ],
                    file,
                    &tp,
                    diags,
                );
                let (Some((id, loc)), Some((condition, cond_loc)), Some((command, command_loc))) = (
                    require_nonempty_str(tobj, "id", item.pos, file, &tp, diags),
                    require_nonempty_str(tobj, "condition", item.pos, file, &tp, diags),
                    require_nonempty_str(tobj, "command", item.pos, file, &tp, diags),
                ) else {
                    continue;
                };
                let once = tobj
                    .get("once")
                    .and_then(|e| e.value.as_bool())
                    .unwrap_or(false);
                let fired_var =
                    opt_nonempty_str(tobj, "fired_var", file, &tp, diags).map(|(s, _)| s);
                let cooldown_minutes = tobj
                    .get("cooldown_minutes")
                    .map(|e| e.value.decode_u32())
                    .transpose()
                    .unwrap_or_else(|msg| {
                        diags.push(Diagnostic::error(
                            code::JSON_NUMBER_INVALID,
                            file,
                            item.pos.line,
                            item.pos.column,
                            format!("{tp}.cooldown_minutes"),
                            msg,
                        ));
                        None
                    })
                    .unwrap_or(0);
                let last_fired_var =
                    opt_nonempty_str(tobj, "last_fired_var", file, &tp, diags).map(|(s, _)| s);
                world.triggers.push(RawTrigger {
                    id,
                    condition,
                    cond_loc,
                    once,
                    fired_var,
                    cooldown_minutes,
                    last_fired_var,
                    command,
                    command_loc,
                    loc,
                });
            }
        }
    }

    if let Some(ce) = obj.get("clues") {
        if let Some(arr) = ce.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let cp = format!("world.clues[{i}]");
                let Some(cobj) = require_obj(item, file, &cp, diags) else {
                    continue;
                };
                check_known_fields(
                    cobj,
                    &["id", "title_key", "body_key", "tags"],
                    file,
                    &cp,
                    diags,
                );
                let (
                    Some((id, loc)),
                    Some((title_key, title_key_loc)),
                    Some((body_key, body_key_loc)),
                ) = (
                    require_nonempty_str(cobj, "id", item.pos, file, &cp, diags),
                    require_nonempty_str(cobj, "title_key", item.pos, file, &cp, diags),
                    require_nonempty_str(cobj, "body_key", item.pos, file, &cp, diags),
                )
                else {
                    continue;
                };
                let mut tags = Vec::new();
                if let Some(te) = cobj.get("tags") {
                    if let Some(tarr) = te.value.as_array() {
                        for (ti, titem) in tarr.iter().enumerate() {
                            let tp = format!("{cp}.tags[{ti}]");
                            match titem.as_str() {
                                Some(s) if !s.is_empty() => tags.push(s.to_string()),
                                _ => diags.push(Diagnostic::error(
                                    code::SCHEMA_INVALID_VALUE,
                                    file,
                                    titem.pos.line,
                                    titem.pos.column,
                                    tp,
                                    "clue tag must be a non-empty string",
                                )),
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            te.value.pos.line,
                            te.value.pos.column,
                            format!("{cp}.tags"),
                            "expected array for clue `tags`",
                        ));
                    }
                }
                world.clues.push(RawClue {
                    id,
                    title_key,
                    title_key_loc,
                    body_key,
                    body_key_loc,
                    tags,
                    loc,
                });
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                ce.value.pos.line,
                ce.value.pos.column,
                "world.clues",
                "expected array for `clues`",
            ));
        }
    }

    world
}

fn parse_sim(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> RawSim {
    let mut sim = RawSim::default();
    let Some(obj) = require_obj(root, file, "sim", diags) else {
        return sim;
    };
    check_known_fields(
        obj,
        &["currencies", "items", "shops", "loot_tables", "recipes"],
        file,
        "sim",
        diags,
    );

    if let Some(ce) = obj.get("currencies") {
        if let Some(arr) = ce.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let cp = format!("sim.currencies[{i}]");
                let Some(cobj) = require_obj(item, file, &cp, diags) else {
                    continue;
                };
                check_known_fields(
                    cobj,
                    &[
                        "id",
                        "name_key",
                        "balance_var",
                        "default_balance",
                        "max_balance",
                    ],
                    file,
                    &cp,
                    diags,
                );
                if let (
                    Some((id, loc)),
                    Some((name_key, name_key_loc)),
                    Some((balance_var, _)),
                    Some(default_balance),
                    Some(max_balance),
                ) = (
                    require_nonempty_str(cobj, "id", item.pos, file, &cp, diags),
                    require_nonempty_str(cobj, "name_key", item.pos, file, &cp, diags),
                    require_nonempty_str(cobj, "balance_var", item.pos, file, &cp, diags),
                    require_i64(cobj, "default_balance", item.pos, file, &cp, diags),
                    require_i64(cobj, "max_balance", item.pos, file, &cp, diags),
                ) {
                    sim.currencies.push(RawCurrency {
                        id,
                        name_key,
                        name_key_loc,
                        balance_var,
                        default_balance,
                        max_balance,
                        loc,
                    });
                }
            }
        }
    }

    if let Some(ie) = obj.get("items") {
        if let Some(arr) = ie.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let ip = format!("sim.items[{i}]");
                let Some(iobj) = require_obj(item, file, &ip, diags) else {
                    continue;
                };
                check_known_fields(
                    iobj,
                    &[
                        "id",
                        "name_key",
                        "description_key",
                        "icon_asset",
                        "count_var",
                        "default_count",
                        "max_stack",
                        "base_price",
                        "sell_permille",
                    ],
                    file,
                    &ip,
                    diags,
                );
                if let (
                    Some((id, loc)),
                    Some((name_key, name_key_loc)),
                    Some((count_var, _)),
                    Some(default_count),
                    Some(max_stack),
                    Some(sell_permille),
                ) = (
                    require_nonempty_str(iobj, "id", item.pos, file, &ip, diags),
                    require_nonempty_str(iobj, "name_key", item.pos, file, &ip, diags),
                    require_nonempty_str(iobj, "count_var", item.pos, file, &ip, diags),
                    require_u32(iobj, "default_count", item.pos, file, &ip, diags),
                    require_u32(iobj, "max_stack", item.pos, file, &ip, diags),
                    require_u32(iobj, "sell_permille", item.pos, file, &ip, diags),
                ) {
                    let description_key =
                        opt_nonempty_str(iobj, "description_key", file, &ip, diags);
                    let icon_asset = opt_nonempty_str(iobj, "icon_asset", file, &ip, diags);
                    let base_price = if let Some(bp) = iobj.get("base_price") {
                        if matches!(bp.value.value, JsonValue::Null) {
                            None
                        } else {
                            match bp.value.decode_i64() {
                                Ok(v) => Some(v),
                                Err(msg) => {
                                    diags.push(Diagnostic::error(
                                        code::JSON_NUMBER_INVALID,
                                        file,
                                        bp.value.pos.line,
                                        bp.value.pos.column,
                                        format!("{ip}.base_price"),
                                        msg,
                                    ));
                                    None
                                }
                            }
                        }
                    } else {
                        None
                    };
                    sim.items.push(RawItem {
                        id,
                        name_key,
                        name_key_loc,
                        description_key,
                        icon_asset,
                        count_var,
                        default_count,
                        max_stack,
                        base_price,
                        sell_permille,
                        loc,
                    });
                }
            }
        }
    }

    if let Some(se) = obj.get("shops") {
        if let Some(arr) = se.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let sp = format!("sim.shops[{i}]");
                let Some(sobj) = require_obj(item, file, &sp, diags) else {
                    continue;
                };
                check_known_fields(
                    sobj,
                    &["id", "name_key", "currency", "entries"],
                    file,
                    &sp,
                    diags,
                );
                let (Some((id, loc)), Some((name_key, name_key_loc)), Some((currency, _))) = (
                    require_nonempty_str(sobj, "id", item.pos, file, &sp, diags),
                    require_nonempty_str(sobj, "name_key", item.pos, file, &sp, diags),
                    require_nonempty_str(sobj, "currency", item.pos, file, &sp, diags),
                ) else {
                    continue;
                };
                let mut entries = Vec::new();
                if let Some(ev) = require_field(sobj, "entries", item.pos, file, &sp, diags) {
                    if let Some(earr) = ev.as_array() {
                        for (ei, eitem) in earr.iter().enumerate() {
                            let ep = format!("{sp}.entries[{ei}]");
                            let Some(eobj) = require_obj(eitem, file, &ep, diags) else {
                                continue;
                            };
                            check_known_fields(
                                eobj,
                                &["item", "price_override", "stock", "condition"],
                                file,
                                &ep,
                                diags,
                            );
                            let Some((item_id, _)) =
                                require_nonempty_str(eobj, "item", eitem.pos, file, &ep, diags)
                            else {
                                continue;
                            };
                            let price_override = if let Some(po) = eobj.get("price_override") {
                                if matches!(po.value.value, JsonValue::Null) {
                                    None
                                } else {
                                    match po.value.decode_i64() {
                                        Ok(v) => Some(v),
                                        Err(msg) => {
                                            diags.push(Diagnostic::error(
                                                code::JSON_NUMBER_INVALID,
                                                file,
                                                po.value.pos.line,
                                                po.value.pos.column,
                                                format!("{ep}.price_override"),
                                                msg,
                                            ));
                                            None
                                        }
                                    }
                                }
                            } else {
                                None
                            };
                            let stock = if let Some(sv) =
                                require_field(eobj, "stock", eitem.pos, file, &ep, diags)
                            {
                                parse_stock(sv, file, &format!("{ep}.stock"), diags)
                            } else {
                                None
                            };
                            let Some(stock) = stock else {
                                continue;
                            };
                            let condition = opt_nonempty_str(eobj, "condition", file, &ep, diags);
                            entries.push(RawShopEntry {
                                item: item_id,
                                price_override,
                                stock,
                                condition,
                            });
                        }
                    }
                }
                sim.shops.push(RawShop {
                    id,
                    name_key,
                    name_key_loc,
                    currency,
                    entries,
                    loc,
                });
            }
        }
    }

    if let Some(le) = obj.get("loot_tables") {
        if let Some(arr) = le.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let lp = format!("sim.loot_tables[{i}]");
                let Some(lobj) = require_obj(item, file, &lp, diags) else {
                    continue;
                };
                check_known_fields(lobj, &["id", "entries"], file, &lp, diags);
                let Some((id, loc)) = require_nonempty_str(lobj, "id", item.pos, file, &lp, diags)
                else {
                    continue;
                };
                let mut entries = Vec::new();
                if let Some(ev) = require_field(lobj, "entries", item.pos, file, &lp, diags) {
                    if let Some(earr) = ev.as_array() {
                        for (ei, eitem) in earr.iter().enumerate() {
                            let ep = format!("{lp}.entries[{ei}]");
                            let Some(eobj) = require_obj(eitem, file, &ep, diags) else {
                                continue;
                            };
                            let Some((kind, kloc)) =
                                require_nonempty_str(eobj, "kind", eitem.pos, file, &ep, diags)
                            else {
                                continue;
                            };
                            match kind.as_str() {
                                "item" => {
                                    check_known_fields(
                                        eobj,
                                        &["kind", "item", "min_qty", "max_qty", "weight"],
                                        file,
                                        &ep,
                                        diags,
                                    );
                                    if let (
                                        Some((it, _)),
                                        Some(min_qty),
                                        Some(max_qty),
                                        Some(weight),
                                    ) = (
                                        require_nonempty_str(
                                            eobj, "item", eitem.pos, file, &ep, diags,
                                        ),
                                        require_u32(eobj, "min_qty", eitem.pos, file, &ep, diags),
                                        require_u32(eobj, "max_qty", eitem.pos, file, &ep, diags),
                                        require_u32(eobj, "weight", eitem.pos, file, &ep, diags),
                                    ) {
                                        entries.push(RawLootEntry {
                                            reward: RawLootReward::Item {
                                                item: it,
                                                min_qty,
                                                max_qty,
                                            },
                                            weight,
                                        });
                                    }
                                }
                                "currency" => {
                                    check_known_fields(
                                        eobj,
                                        &["kind", "currency", "min_qty", "max_qty", "weight"],
                                        file,
                                        &ep,
                                        diags,
                                    );
                                    if let (
                                        Some((cur, _)),
                                        Some(min_qty),
                                        Some(max_qty),
                                        Some(weight),
                                    ) = (
                                        require_nonempty_str(
                                            eobj, "currency", eitem.pos, file, &ep, diags,
                                        ),
                                        require_i64(eobj, "min_qty", eitem.pos, file, &ep, diags),
                                        require_i64(eobj, "max_qty", eitem.pos, file, &ep, diags),
                                        require_u32(eobj, "weight", eitem.pos, file, &ep, diags),
                                    ) {
                                        entries.push(RawLootEntry {
                                            reward: RawLootReward::Currency {
                                                currency: cur,
                                                min_qty,
                                                max_qty,
                                            },
                                            weight,
                                        });
                                    }
                                }
                                _ => diags.push(Diagnostic::error(
                                    code::SCHEMA_INVALID_VALUE,
                                    file,
                                    kloc.pos.line,
                                    kloc.pos.column,
                                    kloc.path,
                                    format!("invalid loot entry kind `{kind}`"),
                                )),
                            }
                        }
                    }
                }
                sim.loot_tables.push(RawLootTable { id, entries, loc });
            }
        }
    }

    if let Some(re) = obj.get("recipes") {
        if let Some(arr) = re.value.as_array() {
            for (i, item) in arr.iter().enumerate() {
                let rp = format!("sim.recipes[{i}]");
                let Some(robj) = require_obj(item, file, &rp, diags) else {
                    continue;
                };
                check_known_fields(
                    robj,
                    &[
                        "id",
                        "inputs",
                        "currency_costs",
                        "outputs",
                        "time_cost",
                        "condition",
                    ],
                    file,
                    &rp,
                    diags,
                );
                let Some((id, loc)) = require_nonempty_str(robj, "id", item.pos, file, &rp, diags)
                else {
                    continue;
                };
                let mut inputs = Vec::new();
                if let Some(ie) = robj.get("inputs") {
                    if let Some(iarr) = ie.value.as_array() {
                        for (ii, iitem) in iarr.iter().enumerate() {
                            let ip = format!("{rp}.inputs[{ii}]");
                            if let Some(iobj) = require_obj(iitem, file, &ip, diags) {
                                check_known_fields(iobj, &["item", "qty"], file, &ip, diags);
                                if let (Some((it, _)), Some(qty)) = (
                                    require_nonempty_str(iobj, "item", iitem.pos, file, &ip, diags),
                                    require_u32(iobj, "qty", iitem.pos, file, &ip, diags),
                                ) {
                                    inputs.push(RawRecipeItem { item: it, qty });
                                }
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            ie.value.pos.line,
                            ie.value.pos.column,
                            format!("{rp}.inputs"),
                            "expected array for recipe `inputs`",
                        ));
                    }
                }
                let mut currency_costs = Vec::new();
                if let Some(ce) = robj.get("currency_costs") {
                    if let Some(carr) = ce.value.as_array() {
                        for (ci, citem) in carr.iter().enumerate() {
                            let cp = format!("{rp}.currency_costs[{ci}]");
                            if let Some(cobj) = require_obj(citem, file, &cp, diags) {
                                check_known_fields(cobj, &["currency", "amount"], file, &cp, diags);
                                if let (Some((cur, _)), Some(amount)) = (
                                    require_nonempty_str(
                                        cobj, "currency", citem.pos, file, &cp, diags,
                                    ),
                                    require_i64(cobj, "amount", citem.pos, file, &cp, diags),
                                ) {
                                    currency_costs.push(RawRecipeCurrencyCost {
                                        currency: cur,
                                        amount,
                                    });
                                }
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            ce.value.pos.line,
                            ce.value.pos.column,
                            format!("{rp}.currency_costs"),
                            "expected array for recipe `currency_costs`",
                        ));
                    }
                }
                let mut outputs = Vec::new();
                if let Some(ov) = require_field(robj, "outputs", item.pos, file, &rp, diags) {
                    if let Some(oarr) = ov.as_array() {
                        for (oi, oitem) in oarr.iter().enumerate() {
                            let op = format!("{rp}.outputs[{oi}]");
                            if let Some(oobj) = require_obj(oitem, file, &op, diags) {
                                check_known_fields(oobj, &["item", "qty"], file, &op, diags);
                                if let (Some((it, _)), Some(qty)) = (
                                    require_nonempty_str(oobj, "item", oitem.pos, file, &op, diags),
                                    require_u32(oobj, "qty", oitem.pos, file, &op, diags),
                                ) {
                                    outputs.push(RawRecipeItem { item: it, qty });
                                }
                            }
                        }
                    } else {
                        diags.push(Diagnostic::error(
                            code::SCHEMA_TYPE_MISMATCH,
                            file,
                            ov.pos.line,
                            ov.pos.column,
                            format!("{rp}.outputs"),
                            "expected array for recipe `outputs`",
                        ));
                    }
                }
                let time_cost = if let Some(te) = robj.get("time_cost") {
                    match te.value.decode_u32() {
                        Ok(v) => v,
                        Err(msg) => {
                            diags.push(Diagnostic::error(
                                code::JSON_NUMBER_INVALID,
                                file,
                                te.value.pos.line,
                                te.value.pos.column,
                                format!("{rp}.time_cost"),
                                msg,
                            ));
                            0
                        }
                    }
                } else {
                    0
                };
                let condition = opt_nonempty_str(robj, "condition", file, &rp, diags);
                sim.recipes.push(RawRecipe {
                    id,
                    inputs,
                    currency_costs,
                    outputs,
                    time_cost,
                    condition,
                    loc,
                });
            }
        } else {
            diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                re.value.pos.line,
                re.value.pos.column,
                "sim.recipes",
                "expected array for `recipes`",
            ));
        }
    }

    sim
}

fn parse_stock(
    val: &SpannedJson,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<RawStock> {
    let obj = require_obj(val, file, path, diags)?;
    let (kind, kloc) = require_nonempty_str(obj, "kind", val.pos, file, path, diags)?;
    match kind.as_str() {
        "unlimited" => {
            check_known_fields(obj, &["kind"], file, path, diags);
            Some(RawStock::Unlimited)
        }
        "limited" => {
            check_known_fields(
                obj,
                &["kind", "stock_var", "default_stock", "max_stock"],
                file,
                path,
                diags,
            );
            let (stock_var, _) =
                require_nonempty_str(obj, "stock_var", val.pos, file, path, diags)?;
            let default_stock = require_u32(obj, "default_stock", val.pos, file, path, diags)?;
            let max_stock = require_u32(obj, "max_stock", val.pos, file, path, diags)?;
            Some(RawStock::Limited {
                stock_var,
                default_stock,
                max_stock,
            })
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("invalid stock kind `{kind}`; expected `unlimited` or `limited`"),
            ));
            None
        }
    }
}

fn parse_achievements(
    file: &str,
    root: &SpannedJson,
    diags: &mut Diagnostics,
) -> Vec<RawAchievement> {
    let mut out = Vec::new();
    let Some(obj) = require_obj(root, file, "achievements", diags) else {
        return out;
    };
    check_known_fields(obj, &["achievements"], file, "achievements", diags);
    let Some(av) = require_field(obj, "achievements", root.pos, file, "achievements", diags) else {
        return out;
    };
    let Some(arr) = av.as_array() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            av.pos.line,
            av.pos.column,
            "achievements.achievements",
            "expected array for `achievements`",
        ));
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let ap = format!("achievements.achievements[{i}]");
        let Some(aobj) = require_obj(item, file, &ap, diags) else {
            continue;
        };
        check_known_fields(
            aobj,
            &["id", "title_key", "condition", "reward"],
            file,
            &ap,
            diags,
        );
        if let (Some((id, loc)), Some((title_key, title_key_loc)), Some((condition, cond_loc))) = (
            require_nonempty_str(aobj, "id", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "title_key", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "condition", item.pos, file, &ap, diags),
        ) {
            let reward = if aobj.contains_key("reward") {
                parse_grants_field(aobj, "reward", item.pos, file, &ap, diags)
            } else {
                Vec::new()
            };
            out.push(RawAchievement {
                id,
                title_key,
                title_key_loc,
                condition,
                cond_loc,
                reward,
                loc,
            });
        }
    }
    out
}

fn parse_assets(file: &str, root: &SpannedJson, diags: &mut Diagnostics) -> Vec<RawAssetEntry> {
    let mut out = Vec::new();
    let Some(obj) = require_obj(root, file, "assets", diags) else {
        return out;
    };
    check_known_fields(obj, &["assets"], file, "assets", diags);
    let Some(av) = require_field(obj, "assets", root.pos, file, "assets", diags) else {
        return out;
    };
    let Some(arr) = av.as_array() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            av.pos.line,
            av.pos.column,
            "assets.assets",
            "expected array for `assets`",
        ));
        return out;
    };
    for (i, item) in arr.iter().enumerate() {
        let ap = format!("assets.assets[{i}]");
        let Some(aobj) = require_obj(item, file, &ap, diags) else {
            continue;
        };
        check_known_fields(aobj, &["id", "path", "kind"], file, &ap, diags);
        let (Some((id, loc)), Some((path, _)), Some((kind_str, kloc))) = (
            require_nonempty_str(aobj, "id", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "path", item.pos, file, &ap, diags),
            require_nonempty_str(aobj, "kind", item.pos, file, &ap, diags),
        ) else {
            continue;
        };
        let Some(kind) = AssetKind::parse(&kind_str) else {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                kloc.pos.line,
                kloc.pos.column,
                kloc.path,
                format!("invalid asset kind `{kind_str}`"),
            ));
            continue;
        };
        out.push(RawAssetEntry {
            id,
            path,
            kind,
            pos: loc.pos,
            field_path: ap,
        });
    }
    out
}

fn parse_locale(
    file: &str,
    locale: &str,
    root: &SpannedJson,
    diags: &mut Diagnostics,
) -> Option<RawLocaleTable> {
    let obj = require_obj(root, file, &format!("i18n.{locale}"), diags)?;
    let mut entries = BTreeMap::new();
    for (k, e) in obj {
        let kp = format!("i18n.{locale}.{k}");
        if k.is_empty() {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                e.key_pos.line,
                e.key_pos.column,
                kp,
                "i18n key must not be empty",
            ));
            continue;
        }
        match e.value.as_str() {
            Some(s) => {
                entries.insert(k.clone(), (e.key_pos, s.to_string()));
            }
            None => diags.push(Diagnostic::error(
                code::SCHEMA_TYPE_MISMATCH,
                file,
                e.value.pos.line,
                e.value.pos.column,
                kp,
                format!(
                    "i18n value must be a string, found {}",
                    e.value.value.type_name()
                ),
            )),
        }
    }
    Some(RawLocaleTable {
        file: file.to_string(),
        entries,
    })
}
