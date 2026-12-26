//! Project validation, two-pass canonical interning, catalog & program compilation,
//! `vn-i18n` localization validation, CFG staging analysis, `vn-runtime` startup validation reuse,
//! and deterministic [`BundleReport`] generation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vn_actor::{
    ActorCatalog, ActorCatalogBuilder, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef,
};
use vn_bundle::{
    encode_bundle, write_bundle_file, BuiltinEffectBinding, BuiltinEffectKind, BundleSpec,
    BundleWriteSummary, PakBuilder, PakSummary, ProgramSource,
};
use vn_core::{
    BinOp, BuiltinFn, Expr, Id, Interner, NodeKind, StateHasher, UnaryOp, Value, VarLookup,
};
use vn_i18n::{extract_placeholders, Catalog, Locale, Localizer};
use vn_runtime::{
    AchievementDef, ArgKind, ContentBundle, Engine, EngineConfig, HostRegistry, MinigameRegistry,
    RuntimeError, StartupIssue,
};
use vn_sim::{
    CurrencyDef, Grant, ItemDef, LootEntry, LootReward, LootTableDef, RecipeCurrencyCost,
    RecipeDef, RecipeItem, ShopDef, ShopEntry, SimCatalog, SimCatalogBuilder, Stock,
};
use vn_story::{
    Cue, Effect, Instruction, LabelDef, MenuOption, Node, Program, ProgramBuilder, SwitchCase,
};
use vn_world::{
    ClueDef, DayMask, ExitDef, LocationDef, QuestDef, QuestStage, ScheduleEntry, TriggerDef,
    WorldCatalog, WorldCatalogBuilder,
};

use crate::assets::{validate_and_pack_assets, write_atomic_bytes, AssetManifest};
use crate::diagnostic::{code, Diagnostic, Diagnostics};
use crate::error::ToolError;
use crate::graph::lower_graph_to_story;
use crate::json::{write_json_hash, write_json_str, SourceLoc, SourcePos};
use crate::schema::{
    load_raw_project, BuiltinEffectSpec, HostEffectDecl, RawCue, RawEffect, RawGrant,
    RawInstruction, RawLocaleTable, RawLootReward, RawProject, RawStock, RawStory,
};
use crate::staging::scan_story_staging;
use crate::voice::VoiceLineSpec;

const ACHIEVEMENTS_HASH_DOMAIN: &[u8] = b"vn-tools:Achievements:v1";
const I18N_HASH_DOMAIN: &[u8] = b"vn-tools:I18nTables:v1";
const BUNDLE_REPORT_HASH_DOMAIN: &[u8] = b"vn-tools:BundleReport:v1";
const VAR_DEFAULTS_ENTRY_LABEL: &str = "__vn_var_defaults_init";

struct EmptyLookup;
impl VarLookup for EmptyLookup {
    fn get(&self, _id: Id) -> Option<&Value> {
        None
    }
}

/// Deterministic summary report of a compiled project bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleReport {
    /// Project format version (`1`).
    pub format_version: u32,
    /// Stable game identifier from `project.json`.
    pub game_id: String,
    /// `vn-story::Program::content_hash()`.
    pub program_hash: u64,
    /// `vn-actor::ActorCatalog::content_hash()`.
    pub actors_hash: u64,
    /// `vn-world::WorldCatalog::content_hash()`.
    pub world_hash: u64,
    /// `vn-sim::SimCatalog::content_hash()`.
    pub sim_hash: u64,
    /// Deterministic hash over canonicalized achievements.
    pub achievements_hash: u64,
    /// Deterministic hash over all i18n tables.
    pub i18n_hash: u64,
    /// Deterministic hash over the packed asset manifest.
    pub assets_hash: u64,
    /// Overall bundle hash combining all parts, external vars, and required effects.
    pub bundle_hash: u64,
    /// Number of story instruction nodes.
    pub node_count: usize,
    /// Number of actors.
    pub actor_count: usize,
    /// Number of world locations.
    pub location_count: usize,
    /// Number of world quests.
    pub quest_count: usize,
    /// Number of economy items.
    pub item_count: usize,
    /// Number of economy shops.
    pub shop_count: usize,
    /// Number of economy loot tables.
    pub loot_table_count: usize,
    /// Number of achievements.
    pub achievement_count: usize,
    /// i18n key counts per locale in deterministic locale order.
    pub i18n_keys_per_locale: BTreeMap<String, usize>,
    /// Number of packed assets.
    pub asset_count: usize,
    /// Total byte size of packed assets.
    pub asset_total_bytes: u64,
}

impl BundleReport {
    /// Serializes this report to deterministic compact UTF-8 JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"format_version\":");
        out.push_str(&self.format_version.to_string());
        out.push_str(",\"game_id\":");
        write_json_str(&mut out, &self.game_id);
        out.push_str(",\"hashes\":{");
        out.push_str("\"bundle\":");
        write_json_hash(&mut out, self.bundle_hash);
        out.push_str(",\"program\":");
        write_json_hash(&mut out, self.program_hash);
        out.push_str(",\"actors\":");
        write_json_hash(&mut out, self.actors_hash);
        out.push_str(",\"world\":");
        write_json_hash(&mut out, self.world_hash);
        out.push_str(",\"sim\":");
        write_json_hash(&mut out, self.sim_hash);
        out.push_str(",\"achievements\":");
        write_json_hash(&mut out, self.achievements_hash);
        out.push_str(",\"i18n\":");
        write_json_hash(&mut out, self.i18n_hash);
        out.push_str(",\"assets\":");
        write_json_hash(&mut out, self.assets_hash);
        out.push_str("},\"counts\":{");
        out.push_str("\"nodes\":");
        out.push_str(&self.node_count.to_string());
        out.push_str(",\"actors\":");
        out.push_str(&self.actor_count.to_string());
        out.push_str(",\"locations\":");
        out.push_str(&self.location_count.to_string());
        out.push_str(",\"quests\":");
        out.push_str(&self.quest_count.to_string());
        out.push_str(",\"items\":");
        out.push_str(&self.item_count.to_string());
        out.push_str(",\"shops\":");
        out.push_str(&self.shop_count.to_string());
        out.push_str(",\"loot_tables\":");
        out.push_str(&self.loot_table_count.to_string());
        out.push_str(",\"achievements\":");
        out.push_str(&self.achievement_count.to_string());
        out.push_str(",\"assets\":");
        out.push_str(&self.asset_count.to_string());
        out.push_str(",\"asset_bytes\":");
        out.push_str(&self.asset_total_bytes.to_string());
        out.push_str(",\"i18n_keys\":{");
        for (i, (loc, cnt)) in self.i18n_keys_per_locale.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_str(&mut out, loc);
            out.push(':');
            out.push_str(&cnt.to_string());
        }
        out.push_str("}}}");
        out
    }
}

/// Fully validated and compiled project ready to construct a [`vn_runtime::Engine`].
#[derive(Debug, Clone)]
pub struct CompiledProject {
    /// Stable game identifier from `project.json`.
    pub game_id: String,
    /// Canonical sorted [`Interner`] against which all IDs in this project were built.
    pub interner: Interner,
    /// Compiled story [`Program`].
    pub program: Program,
    /// Serializable authored story program source for `.vnbundle` packaging.
    pub program_source: ProgramSource,
    /// Validated [`ActorCatalog`].
    pub actors: ActorCatalog,
    /// Validated [`WorldCatalog`].
    pub world: WorldCatalog,
    /// Validated [`SimCatalog`].
    pub sim: SimCatalog,
    /// Canonicalized achievement definitions (sorted by ascending [`Id`]).
    pub achievements: Vec<AchievementDef>,
    /// Explicitly declared external variable IDs (sorted).
    pub external_vars: Vec<Id>,
    /// Declared default variable values from `project.json#vars` / `vars.json`.
    pub var_defaults: BTreeMap<Id, Value>,
    /// Declared required host effect IDs (sorted).
    pub required_effects: Vec<Id>,
    /// Full manifest host effect declarations (including optional built-in bindings).
    pub effect_declarations: Vec<HostEffectDecl>,
    /// Resolved interned built-in host effect bindings for `.vnbundle` packaging and boot.
    pub builtin_effects: Vec<BuiltinEffectBinding>,
    /// Validated `vn-i18n` [`Localizer`].
    pub i18n: Localizer,
    /// Default locale tag from `project.json`.
    pub default_locale: String,
    /// Authored-order `Say` dialogue line metadata for `voice-export`.
    pub voice_lines: Vec<VoiceLineSpec>,
    /// Packed deterministic asset manifest.
    pub assets: AssetManifest,
    /// Deterministic bundle report with per-part and overall hashes and counts.
    pub report: BundleReport,
    /// Non-fatal warnings collected during compilation.
    pub warnings: Diagnostics,
}

impl CompiledProject {
    /// Constructs a [`ContentBundle`] from this compiled project and caller-supplied registries.
    #[must_use]
    pub fn to_content_bundle(
        &self,
        host_registry: HostRegistry,
        minigame_registry: MinigameRegistry,
    ) -> ContentBundle {
        ContentBundle::builder(self.program.clone(), self.interner.clone())
            .actors(self.actors.clone())
            .world(self.world.clone())
            .sim(self.sim.clone())
            .achievements(self.achievements.clone())
            .external_vars(self.external_vars.clone())
            .required_effects(self.required_effects.clone())
            .host_registry(host_registry)
            .minigame_registry(minigame_registry)
            .build()
    }

    /// Borrows a [`BundleSpec`] view over this compiled project for `.vnbundle` encoding.
    #[must_use]
    pub fn as_bundle_spec(&self) -> BundleSpec<'_> {
        BundleSpec {
            game_id: &self.game_id,
            default_locale: &self.default_locale,
            interner: &self.interner,
            program: &self.program_source,
            actors: &self.actors,
            world: &self.world,
            sim: &self.sim,
            achievements: &self.achievements,
            external_vars: &self.external_vars,
            required_effects: &self.required_effects,
            builtin_effects: &self.builtin_effects,
            i18n: Some(&self.i18n),
        }
    }

    /// Encodes this compiled project into deterministic `.vnbundle` bytes.
    pub fn to_bundle_bytes(&self) -> Result<Vec<u8>, ToolError> {
        Ok(encode_bundle(&self.as_bundle_spec())?)
    }

    /// Encodes and atomically writes this compiled project to a `.vnbundle` file.
    pub fn write_bundle(&self, path: &Path) -> Result<BundleWriteSummary, ToolError> {
        Ok(write_bundle_file(path, &self.as_bundle_spec())?)
    }
}

/// Output of [`pack_assets`] and [`pack_assets_archive`].
#[derive(Debug, Clone)]
pub struct PackOutput {
    /// Packed deterministic asset manifest.
    pub manifest: AssetManifest,
    /// Summary of the written `.vnpak` archive when `--archive` was requested.
    pub archive: Option<PakSummary>,
    /// Non-fatal warnings (e.g. duplicate content, unused assets, warning-level budgets).
    pub warnings: Diagnostics,
}

/// Validates a project directory without writing any files, returning all collected errors and
/// warnings sorted deterministically.
#[must_use]
pub fn validate_project(project_dir: &Path) -> Diagnostics {
    validate_project_with_fs(project_dir, &crate::vfs::DiskFs)
}

/// Validates a project directory with in-memory `overrides` layered on top of disk files
/// (enabling live editor diagnostics without thrashing disk writes).
#[must_use]
pub fn validate_project_overlay(
    project_dir: &Path,
    overrides: &BTreeMap<String, Vec<u8>>,
) -> Diagnostics {
    validate_project_with_fs(project_dir, &crate::vfs::OverlayFs::new(overrides))
}

/// Validates a project directory through a caller-supplied [`crate::vfs::VirtualFs`].
#[must_use]
pub fn validate_project_with_fs(
    project_dir: &Path,
    vfs: &dyn crate::vfs::VirtualFs,
) -> Diagnostics {
    match compile_project_with_fs(project_dir, vfs) {
        Ok(compiled) => compiled.warnings,
        Err(diags) => diags,
    }
}

/// Validates and compiles a project directory into a [`CompiledProject`].
///
/// Errors fail compilation and return `Err(Diagnostics)` with all collected diagnostics sorted
/// deterministically. Warnings do not fail compilation and are attached to `CompiledProject::warnings`.
pub fn compile_project(project_dir: &Path) -> Result<CompiledProject, Diagnostics> {
    compile_project_with_fs(project_dir, &crate::vfs::DiskFs)
}

/// Validates and compiles a project directory with in-memory `overrides` layered on top of disk.
pub fn compile_project_overlay(
    project_dir: &Path,
    overrides: &BTreeMap<String, Vec<u8>>,
) -> Result<CompiledProject, Diagnostics> {
    compile_project_with_fs(project_dir, &crate::vfs::OverlayFs::new(overrides))
}

/// Validates and compiles a project directory through a caller-supplied [`crate::vfs::VirtualFs`].
pub fn compile_project_with_fs(
    project_dir: &Path,
    vfs: &dyn crate::vfs::VirtualFs,
) -> Result<CompiledProject, Diagnostics> {
    let mut diags = Diagnostics::new();
    let Some(raw) = load_raw_project(project_dir, vfs, &mut diags) else {
        diags.sort_deterministic();
        return Err(diags);
    };

    let compiled_opt = compile_loaded_project(project_dir, &raw, &mut diags);
    crate::ui_schema::validate_ui_dir(project_dir, vfs, &mut diags);
    diags.sort_deterministic();

    if diags.has_errors() {
        return Err(diags);
    }
    match compiled_opt {
        Some(mut compiled) => {
            compiled.warnings = diags;
            Ok(compiled)
        }
        None => Err(diags),
    }
}

/// Validates assets in `project_dir`, produces a deterministic [`AssetManifest`], and optionally
/// writes the manifest atomically to `output_manifest`.
pub fn pack_assets(
    project_dir: &Path,
    output_manifest: Option<&Path>,
) -> Result<PackOutput, ToolError> {
    pack_assets_archive(project_dir, output_manifest, None)
}

/// Validates assets in `project_dir`, optionally writes the JSON manifest to `output_manifest`,
/// and optionally writes a deterministic indexed `.vnpak` archive to `output_archive`.
pub fn pack_assets_archive(
    project_dir: &Path,
    output_manifest: Option<&Path>,
    output_archive: Option<&Path>,
) -> Result<PackOutput, ToolError> {
    let compiled = compile_project(project_dir).map_err(ToolError::Diagnostics)?;
    if let Some(out_path) = output_manifest {
        let json = compiled.assets.to_json();
        write_atomic_bytes(out_path, json.as_bytes())?;
    }
    let archive = if let Some(archive_path) = output_archive {
        let mut pak = PakBuilder::new();
        for asset in &compiled.assets.assets {
            let disk_path = crate::vfs::resolve_safe_relative_path(project_dir, &asset.path)
                .map_err(|source| ToolError::Io {
                    operation: "resolve asset path",
                    path: project_dir.join(&asset.path),
                    source,
                })?;
            pak.add_file(&asset.id, &asset.path, &disk_path)?;
        }
        Some(pak.write_file(archive_path)?)
    } else {
        None
    };
    Ok(PackOutput {
        manifest: compiled.assets,
        archive,
        warnings: compiled.warnings,
    })
}

// ---------------------------------------------------------------------------
// Internal compilation pipeline
// ---------------------------------------------------------------------------

fn compile_loaded_project(
    project_root: &Path,
    raw: &RawProject,
    diags: &mut Diagnostics,
) -> Option<CompiledProject> {
    let is_graph = raw.graph.is_some();
    let story = if let Some(ref g) = raw.graph {
        lower_graph_to_story(g, &raw.manifest.entry_label, diags)
    } else {
        raw.story.as_ref()?.clone()
    };

    // 1. Pre-collect all referenced i18n keys, asset IDs, expressions, and symbols for sorted interning.
    let mut symbols: BTreeSet<String> = BTreeSet::new();
    let mut referenced_i18n: Vec<(String, SourceLoc)> = Vec::new();
    let mut referenced_assets: Vec<(String, SourceLoc)> = Vec::new();
    let mut expr_checks: Vec<(String, SourceLoc)> = Vec::new();

    collect_symbols_and_refs(
        raw,
        &story,
        &mut symbols,
        &mut referenced_i18n,
        &mut referenced_assets,
        &mut expr_checks,
    );

    // Pre-parse every expression with a scratch interner to catch syntax errors with exact spans
    // AND collect all variable/symbol identifiers for canonical sorted interning.
    let mut scratch = Interner::new();
    for (expr_src, loc) in &expr_checks {
        match Expr::parse(expr_src, &mut scratch) {
            Ok(_) => {}
            Err(e) => {
                diags.push(Diagnostic::error(
                    code::EXPR_PARSE_ERROR,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!("failed to parse expression `{expr_src}`: {e}"),
                ));
            }
        }
    }
    for name in scratch.entries() {
        symbols.insert(name.to_string());
    }

    // 2. Build canonical sorted Interner (lexicographical UTF-8 byte order).
    let mut interner = Interner::new();
    for sym in &symbols {
        let _ = interner.try_intern(sym);
    }

    // 3. Validate i18n (via `vn-i18n`) & assets (collect-all, independent of catalog/program build).
    let (i18n, i18n_hash, i18n_keys_per_locale) = validate_i18n_and_say_args(
        &raw.manifest.default_locale,
        &raw.locales,
        &referenced_i18n,
        &story,
        diags,
    );

    let assets_file = if raw.auto_assets_used {
        "auto_assets"
    } else {
        "assets/assets.json"
    };
    let assets = validate_and_pack_assets(
        project_root,
        &raw.manifest.asset_root,
        assets_file,
        &raw.assets,
        &referenced_assets,
        &raw.manifest.asset_budgets,
        diags,
    );

    // 4. Build catalogs through their real builders, mapping errors back to spans.
    let actors = build_actor_catalog(raw, &mut interner, diags);
    let world = build_world_catalog(raw, &mut interner, diags);
    let sim = build_sim_catalog(raw, &mut interner, diags);
    let achievements = build_achievements(raw, &mut interner);

    // Validate `var_defaults` against `external_vars` and catalog-owned variables.
    validate_var_defaults(raw, &actors, &world, &sim, &interner, diags);

    // 5. Validate story structure + build real `vn-story::Program`.
    let (program_opt, story_written_vars, story_local_vars, used_effects, voice_lines) =
        build_story_program(raw, &story, is_graph, &mut interner, diags);

    // 6. Cross-check host effects (declarations, arity, std.* named params, built-in targets, unused).
    validate_host_effects(raw, &story, &actors, &world, &sim, &used_effects, diags);

    // 7. Strict variable declaration check (`owned ∪ story_set ∪ var_defaults ∪ locals ∪ external`).
    validate_variables(
        raw,
        &story,
        &actors,
        &world,
        &sim,
        &story_written_vars,
        &story_local_vars,
        &interner,
        diags,
    );

    // 8. CFG presentation staging scanner (warnings only).
    scan_story_staging(&story, &raw.manifest.entry_label, diags);

    let (program, program_source) = program_opt?;

    // 9. Reuse `vn-runtime::Engine::new` startup validation!
    let mut external_vars: Vec<Id> = raw
        .manifest
        .external_vars
        .iter()
        .filter_map(|(v, _)| interner.get(v))
        .collect();
    external_vars.sort();
    external_vars.dedup();

    let mut required_effects: Vec<Id> = raw
        .manifest
        .required_effects
        .iter()
        .filter_map(|d| interner.get(&d.id))
        .collect();
    required_effects.sort();
    required_effects.dedup();

    run_runtime_startup_check(
        raw,
        &program,
        &actors,
        &world,
        &sim,
        &achievements,
        &external_vars,
        &required_effects,
        &interner,
        diags,
    );

    // Build `var_defaults` map keyed by interned `Id`.
    let mut var_defaults: BTreeMap<Id, Value> = BTreeMap::new();
    for (k, (v, _)) in &raw.manifest.var_defaults {
        if let Some(id) = interner.get(k) {
            var_defaults.insert(id, v.clone());
        }
    }

    // 10. Compute canonical BundleReport.
    let mut canonical_achievements = achievements;
    canonical_achievements.sort_by_key(|a| a.id);

    let achievements_hash = hash_achievements(&canonical_achievements);
    let program_hash = program.content_hash();
    let actors_hash = actors.content_hash();
    let world_hash = world.content_hash();
    let sim_hash = sim.content_hash();
    let assets_hash = assets.manifest_hash;

    let mut bh = StateHasher::new();
    bh.write_bytes(BUNDLE_REPORT_HASH_DOMAIN);
    bh.write_u32(raw.manifest.format_version);
    bh.write_u64(raw.manifest.game_id.len() as u64);
    bh.write_bytes(raw.manifest.game_id.as_bytes());
    bh.write_u64(program_hash);
    bh.write_u64(actors_hash);
    bh.write_u64(world_hash);
    bh.write_u64(sim_hash);
    bh.write_u64(achievements_hash);
    bh.write_u64(i18n_hash);
    bh.write_u64(assets_hash);
    bh.write_u64(external_vars.len() as u64);
    for id in &external_vars {
        bh.write_u32(id.raw());
    }
    bh.write_u64(required_effects.len() as u64);
    for id in &required_effects {
        bh.write_u32(id.raw());
    }
    let bundle_hash = bh.finish();

    let report = BundleReport {
        format_version: raw.manifest.format_version,
        game_id: raw.manifest.game_id.clone(),
        program_hash,
        actors_hash,
        world_hash,
        sim_hash,
        achievements_hash,
        i18n_hash,
        assets_hash,
        bundle_hash,
        node_count: program.node_count(),
        actor_count: actors.len(),
        location_count: world.location_count(),
        quest_count: world.quest_count(),
        item_count: sim.item_count(),
        shop_count: sim.shop_count(),
        loot_table_count: sim.loot_table_count(),
        achievement_count: canonical_achievements.len(),
        i18n_keys_per_locale,
        asset_count: assets.assets.len(),
        asset_total_bytes: assets.total_bytes,
    };

    let builtin_effects =
        resolve_builtin_effect_bindings(&raw.manifest.required_effects, &interner);

    Some(CompiledProject {
        game_id: raw.manifest.game_id.clone(),
        interner,
        program,
        program_source,
        actors,
        world,
        sim,
        achievements: canonical_achievements,
        external_vars,
        var_defaults,
        required_effects,
        effect_declarations: raw.manifest.required_effects.clone(),
        builtin_effects,
        i18n,
        default_locale: raw.manifest.default_locale.clone(),
        voice_lines,
        assets,
        report,
        warnings: Diagnostics::new(),
    })
}

// ---------------------------------------------------------------------------
// vn-i18n validation & Say.args placeholder parity
// ---------------------------------------------------------------------------

fn validate_i18n_and_say_args(
    default_locale: &str,
    raw_locales: &BTreeMap<String, RawLocaleTable>,
    referenced_keys: &[(String, SourceLoc)],
    story: &RawStory,
    diags: &mut Diagnostics,
) -> (Localizer, u64, BTreeMap<String, usize>) {
    let default_loc = Locale::new(default_locale);
    let mut localizer = Localizer::with_default_locale(default_loc);

    let mut key_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (loc_code, table) in raw_locales {
        let mut catalog = Catalog::new(Locale::new(loc_code));
        for (k, (pos, v)) in &table.entries {
            if v.is_empty() {
                diags.push(Diagnostic::warning(
                    code::I18N_EMPTY_VALUE,
                    &table.file,
                    pos.line,
                    pos.column,
                    format!("i18n.{k}"),
                    format!("empty translation string for key `{k}` in locale `{loc_code}`"),
                ));
            }
            if let Err(msg) = extract_placeholders(v) {
                diags.push(Diagnostic::error(
                    code::I18N_INVALID_PLACEHOLDER,
                    &table.file,
                    pos.line,
                    pos.column,
                    format!("i18n.{k}"),
                    format!("invalid placeholder in key `{k}` ({loc_code}): {msg}"),
                ));
            }
            catalog.insert(k.clone(), v.clone());
        }
        key_counts.insert(loc_code.clone(), table.entries.len());
        localizer.add_catalog(catalog);
    }

    // 1. Default locale must exist.
    if !raw_locales.contains_key(default_locale) {
        diags.push(Diagnostic::error(
            code::I18N_MISSING_KEY,
            "project.json",
            1,
            1,
            "project.default_locale",
            format!("default locale `{default_locale}` has no loaded i18n file"),
        ));
    }

    // 2. Every referenced key must exist in default_locale (exact reference span).
    let base_table = raw_locales.get(default_locale);
    let mut used_keys: BTreeSet<&str> = BTreeSet::new();
    for (key, loc) in referenced_keys {
        used_keys.insert(key.as_str());
        if let Some(base) = base_table {
            if !base.entries.contains_key(key) {
                diags.push(Diagnostic::error(
                    code::I18N_MISSING_KEY,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!("missing i18n key `{key}` in default locale `{default_locale}`"),
                ));
            }
        }
    }

    // 3. Cross-locale key parity + placeholder parity (anchored on default_locale if present).
    for (locale_code, table) in raw_locales {
        if let Some(base) = base_table {
            if locale_code != default_locale {
                for key in base.entries.keys() {
                    if !table.entries.contains_key(key) {
                        diags.push(Diagnostic::warning(
                            code::I18N_MISSING_TRANSLATION,
                            &table.file,
                            1,
                            1,
                            format!("i18n.{key}"),
                            format!("key `{key}` is missing in locale `{locale_code}`"),
                        ));
                    }
                }
                for (key, (pos, _)) in &table.entries {
                    if !base.entries.contains_key(key) {
                        diags.push(Diagnostic::warning(
                            code::I18N_EXTRA_TRANSLATION,
                            &table.file,
                            pos.line,
                            pos.column,
                            format!("i18n.{key}"),
                            format!(
                                "key `{key}` exists in `{locale_code}` but not in default locale `{default_locale}`"
                            ),
                        ));
                    }
                }
            }
        }

        if let Some(base) = base_table {
            if locale_code != default_locale {
                for (key, (pos, value)) in &table.entries {
                    if let Some((_, base_val)) = base.entries.get(key) {
                        if let (Ok(expected_ph), Ok(actual_ph)) =
                            (extract_placeholders(base_val), extract_placeholders(value))
                        {
                            if expected_ph != actual_ph {
                                diags.push(Diagnostic::error(
                                code::I18N_PLACEHOLDER_MISMATCH,
                                &table.file,
                                pos.line,
                                pos.column,
                                format!("i18n.{key}"),
                                format!(
                                    "placeholder mismatch for key `{key}` in locale `{locale_code}`: expected {expected_ph:?} (from `{default_locale}`), found {actual_ph:?}"
                                ),
                            ));
                            }
                        }
                    }
                }
            }
        }

        // 4. Warn on unused keys in this locale.
        for (key, (pos, _)) in &table.entries {
            if !used_keys.contains(key.as_str()) {
                diags.push(Diagnostic::warning(
                    code::I18N_UNUSED_KEY,
                    &table.file,
                    pos.line,
                    pos.column,
                    format!("i18n.{key}"),
                    format!("i18n key `{key}` in locale `{locale_code}` is never referenced"),
                ));
            }
        }
    }

    // 5. `Say.args` <-> default-locale i18n placeholder parity.
    if let Some(base) = base_table {
        for node in &story.nodes {
            if let RawInstruction::Say {
                text,
                text_loc,
                args,
                ..
            } = &node.instruction
            {
                if let Some((_, base_val)) = base.entries.get(text) {
                    if let Ok(expected_ph) = extract_placeholders(base_val) {
                        let actual_args: BTreeSet<String> = args.keys().cloned().collect();
                        if expected_ph != actual_args {
                            diags.push(Diagnostic::error(
                            code::I18N_PLACEHOLDER_MISMATCH,
                            &text_loc.file,
                            text_loc.pos.line,
                            text_loc.pos.column,
                            &text_loc.path,
                            format!(
                                "Say node `{}` args {actual_args:?} do not match placeholders {expected_ph:?} in i18n key `{text}`",
                                node.id
                            ),
                        ));
                        }
                    }
                }
            }
        }
    }

    // Deterministic content hash over all raw locales.
    let mut h = StateHasher::new();
    h.write_bytes(I18N_HASH_DOMAIN);
    h.write_u64(default_locale.len() as u64);
    h.write_bytes(default_locale.as_bytes());
    h.write_u64(raw_locales.len() as u64);
    for (loc, table) in raw_locales {
        h.write_u64(loc.len() as u64);
        h.write_bytes(loc.as_bytes());
        h.write_u64(table.entries.len() as u64);
        for (k, (_, v)) in &table.entries {
            h.write_u64(k.len() as u64);
            h.write_bytes(k.as_bytes());
            h.write_u64(v.len() as u64);
            h.write_bytes(v.as_bytes());
        }
    }

    (localizer, h.finish(), key_counts)
}

// ---------------------------------------------------------------------------
// Symbol & reference collection
// ---------------------------------------------------------------------------

fn collect_symbols_and_refs(
    raw: &RawProject,
    story: &RawStory,
    symbols: &mut BTreeSet<String>,
    i18n_refs: &mut Vec<(String, SourceLoc)>,
    asset_refs: &mut Vec<(String, SourceLoc)>,
    exprs: &mut Vec<(String, SourceLoc)>,
) {
    symbols.insert(raw.manifest.game_id.clone());
    symbols.insert(raw.manifest.title_key.clone());
    symbols.insert(raw.manifest.entry_label.clone());
    i18n_refs.push((
        raw.manifest.title_key.clone(),
        raw.manifest.title_key_loc.clone(),
    ));
    for (v, _) in &raw.manifest.external_vars {
        symbols.insert(v.clone());
    }
    if !raw.manifest.var_defaults.is_empty() {
        symbols.insert(VAR_DEFAULTS_ENTRY_LABEL.to_string());
        for (idx, (v, _)) in raw.manifest.var_defaults.iter().enumerate() {
            symbols.insert(v.clone());
            symbols.insert(format!("__vn_var_default_{idx}"));
        }
        symbols.insert("__vn_var_default_jump".to_string());
    }
    for eff in &raw.manifest.required_effects {
        symbols.insert(eff.id.clone());
    }

    // Story labels & nodes
    for lbl in &story.labels {
        symbols.insert(lbl.name.clone());
        symbols.insert(lbl.target.clone());
        for p in &lbl.params {
            symbols.insert(p.clone());
        }
    }
    for node in &story.nodes {
        symbols.insert(node.id.clone());
        match &node.instruction {
            RawInstruction::Say {
                speaker,
                face,
                text,
                text_loc,
                args,
                voice,
            } => {
                if let Some((sp, sloc)) = speaker {
                    symbols.insert(sp.clone());
                    i18n_refs.push((sp.clone(), sloc.clone()));
                }
                if let Some(f) = face {
                    symbols.insert(f.clone());
                }
                symbols.insert(text.clone());
                i18n_refs.push((text.clone(), text_loc.clone()));
                for (k, (e, eloc)) in args {
                    symbols.insert(k.clone());
                    exprs.push((e.clone(), eloc.clone()));
                }
                if let Some((v, vloc)) = voice {
                    symbols.insert(v.clone());
                    asset_refs.push((v.clone(), vloc.clone()));
                }
            }
            RawInstruction::Menu { text, options } => {
                if let Some((t, tloc)) = text {
                    symbols.insert(t.clone());
                    i18n_refs.push((t.clone(), tloc.clone()));
                }
                for opt in options {
                    symbols.insert(opt.label_key.clone());
                    i18n_refs.push((opt.label_key.clone(), opt.label_loc.clone()));
                    if let Some((c, cloc)) = &opt.condition {
                        exprs.push((c.clone(), cloc.clone()));
                    }
                    for eff in &opt.effects {
                        match eff {
                            RawEffect::Set { name, expr, loc } => {
                                symbols.insert(name.clone());
                                exprs.push((expr.clone(), loc.clone()));
                            }
                            RawEffect::AddVar { name, delta, loc } => {
                                symbols.insert(name.clone());
                                exprs.push((delta.clone(), loc.clone()));
                            }
                            RawEffect::Host { effect, args, .. } => {
                                symbols.insert(effect.clone());
                                for (k, (e, eloc)) in args {
                                    symbols.insert(k.clone());
                                    exprs.push((e.clone(), eloc.clone()));
                                }
                            }
                        }
                    }
                    if let Some((tgt, _)) = &opt.target {
                        symbols.insert(tgt.clone());
                    }
                }
            }
            RawInstruction::Screen { screen } => {
                symbols.insert(screen.clone());
            }
            RawInstruction::StartMinigame { minigame, params } => {
                symbols.insert(minigame.clone());
                for (k, (e, eloc)) in params {
                    symbols.insert(k.clone());
                    exprs.push((e.clone(), eloc.clone()));
                }
            }
            RawInstruction::Set {
                name,
                expr,
                expr_loc,
            }
            | RawInstruction::Let {
                name,
                expr,
                expr_loc,
            } => {
                symbols.insert(name.clone());
                exprs.push((expr.clone(), expr_loc.clone()));
            }
            RawInstruction::AddVar {
                name,
                delta,
                delta_loc,
            } => {
                symbols.insert(name.clone());
                exprs.push((delta.clone(), delta_loc.clone()));
            }
            RawInstruction::Host { effect, args, .. } => {
                symbols.insert(effect.clone());
                for (k, (e, eloc)) in args {
                    symbols.insert(k.clone());
                    exprs.push((e.clone(), eloc.clone()));
                }
            }
            RawInstruction::Cue(cue) => match cue {
                RawCue::Background { asset, asset_loc } | RawCue::Scene { asset, asset_loc } => {
                    symbols.insert(asset.clone());
                    asset_refs.push((asset.clone(), asset_loc.clone()));
                }
                RawCue::Show {
                    actor,
                    asset,
                    asset_loc,
                    ..
                } => {
                    symbols.insert(actor.clone());
                    symbols.insert(asset.clone());
                    asset_refs.push((asset.clone(), asset_loc.clone()));
                }
                RawCue::Hide { actor } => {
                    symbols.insert(actor.clone());
                }
                RawCue::HideAll => {}
                RawCue::Audio {
                    channel,
                    cue,
                    cue_loc,
                } => {
                    symbols.insert(channel.clone());
                    symbols.insert(cue.clone());
                    asset_refs.push((cue.clone(), cue_loc.clone()));
                }
                RawCue::StopAudio { channel } => {
                    symbols.insert(channel.clone());
                }
            },
            RawInstruction::Jump { target, .. } => {
                symbols.insert(target.clone());
            }
            RawInstruction::JumpIf {
                condition,
                cond_loc,
                target,
                ..
            } => {
                exprs.push((condition.clone(), cond_loc.clone()));
                symbols.insert(target.clone());
            }
            RawInstruction::Switch {
                expr,
                expr_loc,
                cases,
                default,
            } => {
                exprs.push((expr.clone(), expr_loc.clone()));
                for c in cases {
                    exprs.push((c.value.clone(), c.value_loc.clone()));
                    symbols.insert(c.target.clone());
                }
                if let Some((def_lbl, _)) = default {
                    symbols.insert(def_lbl.clone());
                }
            }
            RawInstruction::Call { target, args, .. } => {
                symbols.insert(target.clone());
                for (a, aloc) in args {
                    exprs.push((a.clone(), aloc.clone()));
                }
            }
            RawInstruction::Return | RawInstruction::End => {}
        }
    }

    // Actors
    for a in &raw.actors {
        symbols.insert(a.id.clone());
        symbols.insert(a.name_key.clone());
        i18n_refs.push((a.name_key.clone(), a.name_key_loc.clone()));
        symbols.insert(a.outfit_var.clone());
        symbols.insert(a.pose_var.clone());
        if let Some(ref lv) = a.location_var {
            symbols.insert(lv.clone());
        }
        symbols.insert(a.default_outfit.clone());
        symbols.insert(a.default_pose.clone());
        if let Some(ref dl) = a.default_location {
            symbols.insert(dl.clone());
        }
        for o in &a.outfits {
            symbols.insert(o.id.clone());
            for l in &o.layers {
                symbols.insert(l.slot.clone());
                symbols.insert(l.asset.clone());
                asset_refs.push((l.asset.clone(), l.asset_loc.clone()));
            }
        }
        for p in &a.poses {
            symbols.insert(p.id.clone());
            symbols.insert(p.asset.clone());
            asset_refs.push((p.asset.clone(), p.asset_loc.clone()));
        }
        for s in &a.stats {
            symbols.insert(s.id.clone());
            symbols.insert(s.var.clone());
        }
    }

    // World
    if let Some(ref lv) = raw.world.location_var {
        symbols.insert(lv.clone());
    }
    if let Some(ref dl) = raw.world.default_location {
        symbols.insert(dl.clone());
    }
    for loc in &raw.world.locations {
        symbols.insert(loc.id.clone());
        symbols.insert(loc.name_key.clone());
        i18n_refs.push((loc.name_key.clone(), loc.name_key_loc.clone()));
        if let Some((bg, bgloc)) = &loc.background_asset {
            symbols.insert(bg.clone());
            asset_refs.push((bg.clone(), bgloc.clone()));
        }
        for ex in &loc.exits {
            symbols.insert(ex.to.clone());
            if let Some((c, cloc)) = &ex.condition {
                exprs.push((c.clone(), cloc.clone()));
            }
        }
    }
    for sc in &raw.world.schedules {
        symbols.insert(sc.actor.clone());
        symbols.insert(sc.location.clone());
    }
    for q in &raw.world.quests {
        symbols.insert(q.id.clone());
        symbols.insert(q.title_key.clone());
        i18n_refs.push((q.title_key.clone(), q.title_key_loc.clone()));
        symbols.insert(q.stage_var.clone());
        symbols.insert(q.entry_stage.clone());
        for st in &q.stages {
            symbols.insert(st.id.clone());
            symbols.insert(st.title_key.clone());
            i18n_refs.push((st.title_key.clone(), st.title_key_loc.clone()));
            if let Some((ok, oloc)) = &st.objective_key {
                symbols.insert(ok.clone());
                i18n_refs.push((ok.clone(), oloc.clone()));
            }
            for nxt in &st.next {
                symbols.insert(nxt.clone());
            }
        }
    }
    for t in &raw.world.triggers {
        symbols.insert(t.id.clone());
        exprs.push((t.condition.clone(), t.cond_loc.clone()));
        if let Some(ref fv) = t.fired_var {
            symbols.insert(fv.clone());
        }
        if let Some(ref lfv) = t.last_fired_var {
            symbols.insert(lfv.clone());
        }
        symbols.insert(t.command.clone());
    }
    for clue in &raw.world.clues {
        symbols.insert(clue.id.clone());
        symbols.insert(clue.title_key.clone());
        i18n_refs.push((clue.title_key.clone(), clue.title_key_loc.clone()));
        symbols.insert(clue.body_key.clone());
        i18n_refs.push((clue.body_key.clone(), clue.body_key_loc.clone()));
        for tag in &clue.tags {
            symbols.insert(tag.clone());
        }
    }

    // Sim
    for c in &raw.sim.currencies {
        symbols.insert(c.id.clone());
        symbols.insert(c.name_key.clone());
        i18n_refs.push((c.name_key.clone(), c.name_key_loc.clone()));
        symbols.insert(c.balance_var.clone());
    }
    for it in &raw.sim.items {
        symbols.insert(it.id.clone());
        symbols.insert(it.name_key.clone());
        i18n_refs.push((it.name_key.clone(), it.name_key_loc.clone()));
        if let Some((dk, dloc)) = &it.description_key {
            symbols.insert(dk.clone());
            i18n_refs.push((dk.clone(), dloc.clone()));
        }
        if let Some((ia, ialoc)) = &it.icon_asset {
            symbols.insert(ia.clone());
            asset_refs.push((ia.clone(), ialoc.clone()));
        }
        symbols.insert(it.count_var.clone());
    }
    for sh in &raw.sim.shops {
        symbols.insert(sh.id.clone());
        symbols.insert(sh.name_key.clone());
        i18n_refs.push((sh.name_key.clone(), sh.name_key_loc.clone()));
        symbols.insert(sh.currency.clone());
        for e in &sh.entries {
            symbols.insert(e.item.clone());
            if let RawStock::Limited { stock_var, .. } = &e.stock {
                symbols.insert(stock_var.clone());
            }
            if let Some((c, cloc)) = &e.condition {
                exprs.push((c.clone(), cloc.clone()));
            }
        }
    }
    for lt in &raw.sim.loot_tables {
        symbols.insert(lt.id.clone());
        for e in &lt.entries {
            match &e.reward {
                RawLootReward::Item { item, .. } => {
                    symbols.insert(item.clone());
                }
                RawLootReward::Currency { currency, .. } => {
                    symbols.insert(currency.clone());
                }
            }
        }
    }
    for rec in &raw.sim.recipes {
        symbols.insert(rec.id.clone());
        for inp in &rec.inputs {
            symbols.insert(inp.item.clone());
        }
        for cc in &rec.currency_costs {
            symbols.insert(cc.currency.clone());
        }
        for outp in &rec.outputs {
            symbols.insert(outp.item.clone());
        }
        if let Some((c, cloc)) = &rec.condition {
            exprs.push((c.clone(), cloc.clone()));
        }
    }

    // Achievements
    for ach in &raw.achievements {
        symbols.insert(ach.id.clone());
        symbols.insert(ach.title_key.clone());
        i18n_refs.push((ach.title_key.clone(), ach.title_key_loc.clone()));
        exprs.push((ach.condition.clone(), ach.cond_loc.clone()));
        for g in &ach.reward {
            match g {
                RawGrant::Currency { currency, .. } => {
                    symbols.insert(currency.clone());
                }
                RawGrant::Item { item, .. } => {
                    symbols.insert(item.clone());
                }
            }
        }
    }
}

fn id_of(interner: &mut Interner, s: &str) -> Id {
    interner.intern(s)
}

fn validate_var_defaults(
    raw: &RawProject,
    actors: &ActorCatalog,
    world: &WorldCatalog,
    sim: &SimCatalog,
    interner: &Interner,
    diags: &mut Diagnostics,
) {
    if raw.manifest.var_defaults.is_empty() {
        return;
    }
    let ext_set: BTreeSet<&str> = raw
        .manifest
        .external_vars
        .iter()
        .map(|(v, _)| v.as_str())
        .collect();
    let mut owned: BTreeSet<String> = BTreeSet::new();
    for &id in actors.referenced_vars() {
        if let Some(s) = interner.resolve(id) {
            owned.insert(s.to_string());
        }
    }
    for &id in world.owned_vars() {
        if let Some(s) = interner.resolve(id) {
            owned.insert(s.to_string());
        }
    }
    for &id in sim.owned_vars() {
        if let Some(s) = interner.resolve(id) {
            owned.insert(s.to_string());
        }
    }

    for (name, (_, loc)) in &raw.manifest.var_defaults {
        if ext_set.contains(name.as_str()) {
            diags.push(Diagnostic::error(
                code::MANIFEST_DUPLICATE_ENTRY,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("variable `{name}` cannot be declared in both `vars` defaults and `external_vars`"),
            ));
        }
        if owned.contains(name) {
            diags.push(Diagnostic::error(
                code::VAR_OWNED_COLLISION,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("variable default `{name}` collides with a catalog-owned variable"),
            ));
        }
    }
}

fn value_to_expr_source(val: &Value, interner: &Interner) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(true) => "true".to_string(),
        Value::Bool(false) => "false".to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(f) => format!("{:?}", f.get()),
        Value::Str(s) => {
            let mut out = String::new();
            write_json_str(&mut out, s);
            out
        }
        Value::Id(id) => format!("@{}", interner.resolve(*id).unwrap_or("")),
    }
}

fn build_actor_catalog(
    raw: &RawProject,
    interner: &mut Interner,
    diags: &mut Diagnostics,
) -> ActorCatalog {
    let mut builder = ActorCatalogBuilder::new();
    let mut actor_locs: BTreeMap<Id, SourceLoc> = BTreeMap::new();
    for a in &raw.actors {
        let id = id_of(interner, &a.id);
        actor_locs.entry(id).or_insert_with(|| a.loc.clone());
        let def = ActorDef {
            id,
            name_key: id_of(interner, &a.name_key),
            outfit_var: id_of(interner, &a.outfit_var),
            pose_var: id_of(interner, &a.pose_var),
            location_var: a.location_var.as_deref().map(|s| id_of(interner, s)),
            default_outfit: id_of(interner, &a.default_outfit),
            default_pose: id_of(interner, &a.default_pose),
            default_location: a.default_location.as_deref().map(|s| id_of(interner, s)),
            outfits: a
                .outfits
                .iter()
                .map(|o| OutfitDef {
                    id: id_of(interner, &o.id),
                    layers: o
                        .layers
                        .iter()
                        .map(|l| LayerDef {
                            slot: id_of(interner, &l.slot),
                            asset: id_of(interner, &l.asset),
                            z: l.z,
                        })
                        .collect(),
                })
                .collect(),
            poses: a
                .poses
                .iter()
                .map(|p| PoseDef {
                    id: id_of(interner, &p.id),
                    asset: id_of(interner, &p.asset),
                })
                .collect(),
            stats: a
                .stats
                .iter()
                .map(|s| StatDef {
                    id: id_of(interner, &s.id),
                    var: id_of(interner, &s.var),
                    min: s.min,
                    max: s.max,
                    default: s.default,
                })
                .collect(),
        };
        builder.push(def);
    }

    match builder.build() {
        Ok(cat) => cat,
        Err(err) => {
            let loc = raw
                .actors
                .first()
                .map(|a| a.loc.clone())
                .unwrap_or_else(|| {
                    SourceLoc::new("catalogs/actors.json", SourcePos::ZERO, "actors")
                });
            diags.push(Diagnostic::error(
                code::CATALOG_ACTOR_ERROR,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("actor catalog validation failed: {err}"),
            ));
            ActorCatalog::empty()
        }
    }
}

fn build_world_catalog(
    raw: &RawProject,
    interner: &mut Interner,
    diags: &mut Diagnostics,
) -> WorldCatalog {
    let mut builder = WorldCatalogBuilder::new();
    if let Some(ref lv) = raw.world.location_var {
        builder = builder.location_var(id_of(interner, lv));
    }
    if let Some(ref dl) = raw.world.default_location {
        builder = builder.default_location(id_of(interner, dl));
    }
    for loc in &raw.world.locations {
        let mut exits = Vec::new();
        for ex in &loc.exits {
            let cond = ex
                .condition
                .as_ref()
                .and_then(|(s, _)| Expr::parse(s, interner).ok());
            exits.push(ExitDef {
                to: id_of(interner, &ex.to),
                minutes: ex.minutes,
                condition: cond,
            });
        }
        builder.push_location(LocationDef {
            id: id_of(interner, &loc.id),
            name_key: id_of(interner, &loc.name_key),
            background_asset: loc
                .background_asset
                .as_ref()
                .map(|(s, _)| id_of(interner, s)),
            exits,
        });
    }
    for sc in &raw.world.schedules {
        let mut mask = DayMask::EMPTY;
        for &d in &sc.days {
            if let Some(dm) = DayMask::from_weekday(d) {
                mask = mask.union(dm);
            }
        }
        builder.push_schedule(ScheduleEntry {
            actor: id_of(interner, &sc.actor),
            location: id_of(interner, &sc.location),
            start_minute: sc.start_minute,
            end_minute: sc.end_minute,
            days: mask,
        });
    }
    let mut quest_locs: BTreeMap<Id, SourceLoc> = BTreeMap::new();
    for q in &raw.world.quests {
        let qid = id_of(interner, &q.id);
        quest_locs.entry(qid).or_insert_with(|| q.loc.clone());
        builder.push_quest(QuestDef {
            id: qid,
            title_key: id_of(interner, &q.title_key),
            stage_var: id_of(interner, &q.stage_var),
            entry_stage: id_of(interner, &q.entry_stage),
            stages: q
                .stages
                .iter()
                .map(|st| QuestStage {
                    id: id_of(interner, &st.id),
                    title_key: id_of(interner, &st.title_key),
                    objective_key: st.objective_key.as_ref().map(|(s, _)| id_of(interner, s)),
                    next: st.next.iter().map(|n| id_of(interner, n)).collect(),
                })
                .collect(),
        });
    }
    for t in &raw.world.triggers {
        if let Ok(cond) = Expr::parse(&t.condition, interner) {
            builder.push_trigger(TriggerDef {
                id: id_of(interner, &t.id),
                condition: cond,
                once: t.once,
                fired_var: t.fired_var.as_deref().map(|s| id_of(interner, s)),
                cooldown_minutes: t.cooldown_minutes,
                last_fired_var: t.last_fired_var.as_deref().map(|s| id_of(interner, s)),
                command: id_of(interner, &t.command),
            });
        }
    }
    for clue in &raw.world.clues {
        builder.push_clue(ClueDef {
            id: id_of(interner, &clue.id),
            title_key: id_of(interner, &clue.title_key),
            body_key: id_of(interner, &clue.body_key),
            tags: clue.tags.iter().map(|t| id_of(interner, t)).collect(),
        });
    }

    match builder.build() {
        Ok(cat) => {
            for (qid, sid) in cat.unreachable_quest_stages() {
                let loc = quest_locs.get(&qid).cloned().unwrap_or_else(|| {
                    SourceLoc::new("catalogs/world.json", SourcePos::ZERO, "world.quests")
                });
                let qname = interner.resolve(qid).unwrap_or("?");
                let sname = interner.resolve(sid).unwrap_or("?");
                diags.push(Diagnostic::warning(
                    code::WORLD_UNREACHABLE_QUEST_STAGE,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!("quest `{qname}` stage `{sname}` is unreachable from entry_stage"),
                ));
            }
            cat
        }
        Err(err) => {
            let loc = find_world_error_loc(&err, raw, interner);
            diags.push(Diagnostic::error(
                code::CATALOG_WORLD_ERROR,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("world catalog validation failed: {err}"),
            ));
            WorldCatalog::empty()
        }
    }
}

fn build_sim_catalog(
    raw: &RawProject,
    interner: &mut Interner,
    diags: &mut Diagnostics,
) -> SimCatalog {
    let mut builder = SimCatalogBuilder::new();
    for c in &raw.sim.currencies {
        builder.push_currency(CurrencyDef {
            id: id_of(interner, &c.id),
            name_key: id_of(interner, &c.name_key),
            balance_var: id_of(interner, &c.balance_var),
            default_balance: c.default_balance,
            max_balance: c.max_balance,
        });
    }
    for it in &raw.sim.items {
        builder.push_item(ItemDef {
            id: id_of(interner, &it.id),
            name_key: id_of(interner, &it.name_key),
            description_key: it.description_key.as_ref().map(|(s, _)| id_of(interner, s)),
            icon_asset: it.icon_asset.as_ref().map(|(s, _)| id_of(interner, s)),
            count_var: id_of(interner, &it.count_var),
            default_count: it.default_count,
            max_stack: it.max_stack,
            base_price: it.base_price,
            sell_permille: it.sell_permille,
        });
    }
    for sh in &raw.sim.shops {
        let mut entries = Vec::new();
        for e in &sh.entries {
            let stock = match &e.stock {
                RawStock::Unlimited => Stock::Unlimited,
                RawStock::Limited {
                    stock_var,
                    default_stock,
                    max_stock,
                } => Stock::Limited {
                    stock_var: id_of(interner, stock_var),
                    default_stock: *default_stock,
                    max_stock: *max_stock,
                },
            };
            let cond = e
                .condition
                .as_ref()
                .and_then(|(s, _)| Expr::parse(s, interner).ok());
            entries.push(ShopEntry {
                item: id_of(interner, &e.item),
                price_override: e.price_override,
                stock,
                condition: cond,
            });
        }
        builder.push_shop(ShopDef {
            id: id_of(interner, &sh.id),
            name_key: id_of(interner, &sh.name_key),
            currency: id_of(interner, &sh.currency),
            entries,
        });
    }
    for lt in &raw.sim.loot_tables {
        let entries = lt
            .entries
            .iter()
            .map(|e| LootEntry {
                reward: match &e.reward {
                    RawLootReward::Item {
                        item,
                        min_qty,
                        max_qty,
                    } => LootReward::Item {
                        item: id_of(interner, item),
                        min_qty: *min_qty,
                        max_qty: *max_qty,
                    },
                    RawLootReward::Currency {
                        currency,
                        min_qty,
                        max_qty,
                    } => LootReward::Currency {
                        currency: id_of(interner, currency),
                        min_qty: *min_qty,
                        max_qty: *max_qty,
                    },
                },
                weight: e.weight,
            })
            .collect();
        builder.push_loot_table(LootTableDef {
            id: id_of(interner, &lt.id),
            entries,
        });
    }
    for rec in &raw.sim.recipes {
        let cond = rec
            .condition
            .as_ref()
            .and_then(|(s, _)| Expr::parse(s, interner).ok());
        builder.push_recipe(RecipeDef {
            id: id_of(interner, &rec.id),
            inputs: rec
                .inputs
                .iter()
                .map(|i| RecipeItem {
                    item: id_of(interner, &i.item),
                    qty: i.qty,
                })
                .collect(),
            currency_costs: rec
                .currency_costs
                .iter()
                .map(|c| RecipeCurrencyCost {
                    currency: id_of(interner, &c.currency),
                    amount: c.amount,
                })
                .collect(),
            outputs: rec
                .outputs
                .iter()
                .map(|o| RecipeItem {
                    item: id_of(interner, &o.item),
                    qty: o.qty,
                })
                .collect(),
            time_cost: rec.time_cost,
            condition: cond,
        });
    }

    match builder.build() {
        Ok(cat) => cat,
        Err(err) => {
            let loc = find_sim_error_loc(&err, raw, interner);
            diags.push(Diagnostic::error(
                code::CATALOG_SIM_ERROR,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("sim catalog validation failed: {err}"),
            ));
            SimCatalog::empty()
        }
    }
}

fn build_achievements(raw: &RawProject, interner: &mut Interner) -> Vec<AchievementDef> {
    let mut out = Vec::new();
    for ach in &raw.achievements {
        let Ok(cond) = Expr::parse(&ach.condition, interner) else {
            continue;
        };
        let reward = ach
            .reward
            .iter()
            .map(|g| match g {
                RawGrant::Currency { currency, amount } => Grant::Currency {
                    currency: id_of(interner, currency),
                    amount: *amount,
                },
                RawGrant::Item { item, qty } => Grant::Item {
                    item: id_of(interner, item),
                    qty: *qty,
                },
            })
            .collect();
        out.push(AchievementDef {
            id: id_of(interner, &ach.id),
            title_key: id_of(interner, &ach.title_key),
            condition: cond,
            reward,
        });
    }
    out
}

#[allow(clippy::type_complexity)]
fn build_story_program(
    raw: &RawProject,
    story: &RawStory,
    is_graph: bool,
    interner: &mut Interner,
    diags: &mut Diagnostics,
) -> (
    Option<(Program, ProgramSource)>,
    BTreeSet<String>,
    BTreeSet<String>,
    BTreeSet<String>,
    Vec<VoiceLineSpec>,
) {
    let mut written_vars = BTreeSet::new();
    let mut local_vars = BTreeSet::new();
    let mut used_effects = BTreeSet::new();
    let mut voice_lines = Vec::new();

    if story.nodes.is_empty() {
        diags.push(Diagnostic::error(
            code::STORY_EMPTY,
            &story.file,
            1,
            1,
            if is_graph {
                "graph.nodes"
            } else {
                "story.nodes"
            },
            "story must contain at least one node",
        ));
        return (None, written_vars, local_vars, used_effects, voice_lines);
    }

    // Index node IDs and check duplicates.
    let mut node_locs: BTreeMap<String, SourceLoc> = BTreeMap::new();
    let mut dup_nodes = false;
    for node in &story.nodes {
        if node_locs.contains_key(&node.id) {
            dup_nodes = true;
            if !is_graph {
                diags.push(Diagnostic::error(
                    code::STORY_DUPLICATE_NODE,
                    &node.loc.file,
                    node.loc.pos.line,
                    node.loc.pos.column,
                    &node.loc.path,
                    format!("duplicate story node ID `{}`", node.id),
                ));
            }
        } else {
            node_locs.insert(node.id.clone(), node.loc.clone());
        }
    }

    // Index labels and check duplicates / dangling label targets.
    let mut valid_labels: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for lbl in &story.labels {
        if valid_labels.contains_key(&lbl.name) {
            diags.push(Diagnostic::error(
                code::STORY_DUPLICATE_LABEL,
                &lbl.loc.file,
                lbl.loc.pos.line,
                lbl.loc.pos.column,
                &lbl.loc.path,
                format!("duplicate label `{}`", lbl.name),
            ));
            continue;
        }
        if !node_locs.contains_key(&lbl.target) {
            diags.push(Diagnostic::error(
                code::STORY_DANGLING_LABEL_TARGET,
                &lbl.loc.file,
                lbl.loc.pos.line,
                lbl.loc.pos.column,
                &lbl.loc.path,
                format!(
                    "label `{}` points to unknown node `{}`",
                    lbl.name, lbl.target
                ),
            ));
            continue;
        }
        for p in &lbl.params {
            local_vars.insert(p.clone());
        }
        valid_labels.insert(lbl.name.clone(), (lbl.target.clone(), lbl.params.clone()));
    }

    // Check entry_label.
    if !valid_labels.contains_key(&raw.manifest.entry_label) {
        diags.push(Diagnostic::error(
            code::STORY_DANGLING_LABEL,
            &raw.manifest.entry_label_loc.file,
            raw.manifest.entry_label_loc.pos.line,
            raw.manifest.entry_label_loc.pos.column,
            &raw.manifest.entry_label_loc.path,
            format!(
                "entry_label `{}` is not defined in `{}`",
                raw.manifest.entry_label, story.file
            ),
        ));
    }

    let has_var_defaults = !raw.manifest.var_defaults.is_empty();
    let entry_label_name = if has_var_defaults {
        VAR_DEFAULTS_ENTRY_LABEL
    } else {
        raw.manifest.entry_label.as_str()
    };

    let program_id = id_of(interner, &raw.manifest.game_id);
    let entry_label_id = id_of(interner, entry_label_name);
    let mut builder = ProgramBuilder::new(program_id).entry_label(entry_label_id);
    let mut source_labels: Vec<LabelDef> = Vec::new();
    let mut source_nodes: Vec<Node> = Vec::new();

    if has_var_defaults {
        let lbl = id_of(interner, VAR_DEFAULTS_ENTRY_LABEL);
        let tgt = id_of(interner, "__vn_var_default_0");
        builder = builder.label(lbl, tgt);
        source_labels.push(LabelDef::new(lbl, tgt));
    }

    for (lbl, (target, params)) in &valid_labels {
        let lid = id_of(interner, lbl);
        let tid = id_of(interner, target);
        if params.is_empty() {
            builder = builder.label(lid, tid);
            source_labels.push(LabelDef::new(lid, tid));
        } else {
            let pids: Vec<Id> = params.iter().map(|p| id_of(interner, p)).collect();
            builder = builder.label_with_params(lid, tid, pids.clone());
            source_labels.push(LabelDef::with_params(lid, tid, pids));
        }
    }

    let mut structural_error = dup_nodes || !valid_labels.contains_key(&raw.manifest.entry_label);

    // Synthesize deterministic entry `Set` nodes for `var_defaults` before user nodes.
    if has_var_defaults && valid_labels.contains_key(&raw.manifest.entry_label) {
        for (idx, (vname, (val, _))) in raw.manifest.var_defaults.iter().enumerate() {
            written_vars.insert(vname.clone());
            let expr_src = value_to_expr_source(val, interner);
            match Expr::parse(&expr_src, interner) {
                Ok(e) => {
                    let synth_id = id_of(interner, &format!("__vn_var_default_{idx}"));
                    let synth_instr = Instruction::Set {
                        name: id_of(interner, vname),
                        expr: e,
                    };
                    source_nodes.push(Node::new(synth_id, synth_instr.clone()));
                    builder = builder.node(synth_id, synth_instr);
                }
                Err(_) => {
                    structural_error = true;
                }
            }
        }
        let jump_id = id_of(interner, "__vn_var_default_jump");
        let jump_instr = Instruction::Jump {
            target: id_of(interner, &raw.manifest.entry_label),
        };
        source_nodes.push(Node::new(jump_id, jump_instr.clone()));
        builder = builder.node(jump_id, jump_instr);
    }

    for node in &story.nodes {
        let nid = id_of(interner, &node.id);
        let instr = match &node.instruction {
            RawInstruction::Say {
                speaker,
                face,
                text,
                args,
                voice,
                ..
            } => {
                voice_lines.push(VoiceLineSpec {
                    node_id: node.id.clone(),
                    speaker: speaker.as_ref().map(|(s, _)| s.clone()),
                    face: face.clone(),
                    voice: voice.as_ref().map(|(v, _)| v.clone()),
                    text_key: text.clone(),
                });
                let mut compiled_args = BTreeMap::new();
                for (k, (e_src, _)) in args {
                    match Expr::parse(e_src, interner) {
                        Ok(e) => {
                            compiled_args.insert(id_of(interner, k), e);
                        }
                        Err(_) => {
                            structural_error = true;
                        }
                    }
                }
                Instruction::Say {
                    speaker: speaker.as_ref().map(|(s, _)| id_of(interner, s)),
                    face: face.as_deref().map(|s| id_of(interner, s)),
                    text: id_of(interner, text),
                    args: compiled_args,
                    voice: voice.as_ref().map(|(v, _)| id_of(interner, v)),
                }
            }
            RawInstruction::Menu { text, options } => {
                if options.is_empty() {
                    structural_error = true;
                    if !is_graph {
                        diags.push(Diagnostic::error(
                            code::STORY_EMPTY_MENU,
                            &node.loc.file,
                            node.loc.pos.line,
                            node.loc.pos.column,
                            &node.loc.path,
                            format!("menu node `{}` must have at least one option", node.id),
                        ));
                    }
                    continue;
                }
                let mut compiled_opts = Vec::with_capacity(options.len());
                let mut has_unconditional = false;
                let mut all_const_false = true;

                for opt in options {
                    let cond = match &opt.condition {
                        Some((c, _)) => match Expr::parse(c, interner) {
                            Ok(expr) => {
                                if expr.referenced_vars().is_empty() {
                                    if matches!(expr.eval(&EmptyLookup), Ok(Value::Bool(true))) {
                                        all_const_false = false;
                                    }
                                } else {
                                    all_const_false = false;
                                }
                                Some(expr)
                            }
                            Err(_) => {
                                structural_error = true;
                                all_const_false = false;
                                None
                            }
                        },
                        None => {
                            has_unconditional = true;
                            all_const_false = false;
                            None
                        }
                    };

                    let mut effects = Vec::new();
                    for eff in &opt.effects {
                        match eff {
                            RawEffect::Set { name, expr, .. } => {
                                written_vars.insert(name.clone());
                                if let Ok(e) = Expr::parse(expr, interner) {
                                    effects.push(Effect::Set {
                                        name: id_of(interner, name),
                                        expr: e,
                                    });
                                } else {
                                    structural_error = true;
                                }
                            }
                            RawEffect::AddVar { name, delta, .. } => {
                                written_vars.insert(name.clone());
                                if let Ok(e) = Expr::parse(delta, interner) {
                                    effects.push(Effect::AddVar {
                                        name: id_of(interner, name),
                                        delta: e,
                                    });
                                } else {
                                    structural_error = true;
                                }
                            }
                            RawEffect::Host { effect, args, .. } => {
                                used_effects.insert(effect.clone());
                                let mut compiled_args = BTreeMap::new();
                                for (k, (e_src, _)) in args {
                                    match Expr::parse(e_src, interner) {
                                        Ok(e) => {
                                            compiled_args.insert(id_of(interner, k), e);
                                        }
                                        Err(_) => {
                                            structural_error = true;
                                        }
                                    }
                                }
                                effects.push(Effect::Host {
                                    effect: id_of(interner, effect),
                                    args: compiled_args,
                                });
                            }
                        }
                    }

                    let target = match &opt.target {
                        Some((lbl, tloc)) => {
                            if !valid_labels.contains_key(lbl) {
                                structural_error = true;
                                diags.push(Diagnostic::error(
                                    code::STORY_DANGLING_LABEL,
                                    &tloc.file,
                                    tloc.pos.line,
                                    tloc.pos.column,
                                    &tloc.path,
                                    format!("menu option references undefined label `{lbl}`"),
                                ));
                                None
                            } else {
                                Some(id_of(interner, lbl))
                            }
                        }
                        None => None,
                    };

                    compiled_opts.push(MenuOption {
                        label: id_of(interner, &opt.label_key),
                        condition: cond,
                        effects,
                        target,
                    });
                }

                if all_const_false {
                    diags.push(Diagnostic::error(
                        code::STORY_MENU_ALWAYS_EMPTY,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "menu node `{}` has zero visible options (all option conditions statically evaluate to false)",
                            node.id
                        ),
                    ));
                } else if !has_unconditional {
                    diags.push(Diagnostic::warning(
                        code::STORY_MENU_ALL_CONDITIONAL,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "menu node `{}` has no unconditional fallback option; if all conditions are false at runtime, execution will fail",
                            node.id
                        ),
                    ));
                }

                Instruction::Menu {
                    text: text.as_ref().map(|(t, _)| id_of(interner, t)),
                    options: compiled_opts,
                }
            }
            RawInstruction::Screen { screen } => Instruction::Screen {
                screen: id_of(interner, screen),
            },
            RawInstruction::StartMinigame { minigame, params } => {
                let mut compiled_params = BTreeMap::new();
                for (k, (e_src, _)) in params {
                    match Expr::parse(e_src, interner) {
                        Ok(e) => {
                            compiled_params.insert(id_of(interner, k), e);
                        }
                        Err(_) => {
                            structural_error = true;
                        }
                    }
                }
                Instruction::StartMinigame {
                    minigame: id_of(interner, minigame),
                    params: compiled_params,
                }
            }
            RawInstruction::Set { name, expr, .. } => {
                written_vars.insert(name.clone());
                let Ok(e) = Expr::parse(expr, interner) else {
                    structural_error = true;
                    continue;
                };
                Instruction::Set {
                    name: id_of(interner, name),
                    expr: e,
                }
            }
            RawInstruction::Let { name, expr, .. } => {
                local_vars.insert(name.clone());
                let Ok(e) = Expr::parse(expr, interner) else {
                    structural_error = true;
                    continue;
                };
                Instruction::Let {
                    name: id_of(interner, name),
                    expr: e,
                }
            }
            RawInstruction::AddVar { name, delta, .. } => {
                written_vars.insert(name.clone());
                let Ok(e) = Expr::parse(delta, interner) else {
                    structural_error = true;
                    continue;
                };
                Instruction::AddVar {
                    name: id_of(interner, name),
                    delta: e,
                }
            }
            RawInstruction::Host { effect, args, .. } => {
                used_effects.insert(effect.clone());
                let mut compiled_args = BTreeMap::new();
                for (k, (e_src, _)) in args {
                    match Expr::parse(e_src, interner) {
                        Ok(e) => {
                            compiled_args.insert(id_of(interner, k), e);
                        }
                        Err(_) => {
                            structural_error = true;
                        }
                    }
                }
                Instruction::Host {
                    effect: id_of(interner, effect),
                    args: compiled_args,
                }
            }
            RawInstruction::Cue(cue) => Instruction::Cue(match cue {
                RawCue::Background { asset, .. } => Cue::Background {
                    asset: id_of(interner, asset),
                },
                RawCue::Scene { asset, .. } => Cue::Scene {
                    asset: id_of(interner, asset),
                },
                RawCue::Show {
                    actor,
                    asset,
                    layer,
                    x,
                    y,
                    ..
                } => Cue::Show {
                    actor: id_of(interner, actor),
                    asset: id_of(interner, asset),
                    layer: *layer,
                    x: *x,
                    y: *y,
                },
                RawCue::Hide { actor } => Cue::Hide {
                    actor: id_of(interner, actor),
                },
                RawCue::HideAll => Cue::HideAll,
                RawCue::Audio { channel, cue, .. } => Cue::Audio {
                    channel: id_of(interner, channel),
                    cue: id_of(interner, cue),
                },
                RawCue::StopAudio { channel } => Cue::StopAudio {
                    channel: id_of(interner, channel),
                },
            }),
            RawInstruction::Jump { target, target_loc } => {
                if !valid_labels.contains_key(target) {
                    structural_error = true;
                    diags.push(Diagnostic::error(
                        code::STORY_DANGLING_LABEL,
                        &target_loc.file,
                        target_loc.pos.line,
                        target_loc.pos.column,
                        &target_loc.path,
                        format!("jump references undefined label `{target}`"),
                    ));
                    continue;
                }
                Instruction::Jump {
                    target: id_of(interner, target),
                }
            }
            RawInstruction::JumpIf {
                condition,
                target,
                target_loc,
                ..
            } => {
                if !valid_labels.contains_key(target) {
                    structural_error = true;
                    diags.push(Diagnostic::error(
                        code::STORY_DANGLING_LABEL,
                        &target_loc.file,
                        target_loc.pos.line,
                        target_loc.pos.column,
                        &target_loc.path,
                        format!("jump_if references undefined label `{target}`"),
                    ));
                    continue;
                }
                let Ok(cond) = Expr::parse(condition, interner) else {
                    structural_error = true;
                    continue;
                };
                Instruction::JumpIf {
                    condition: cond,
                    target: id_of(interner, target),
                }
            }
            RawInstruction::Switch {
                expr,
                cases,
                default,
                ..
            } => {
                if cases.is_empty() && default.is_none() {
                    structural_error = true;
                    diags.push(Diagnostic::error(
                        code::STORY_EMPTY_SWITCH,
                        &node.loc.file,
                        node.loc.pos.line,
                        node.loc.pos.column,
                        &node.loc.path,
                        format!(
                            "switch node `{}` must have at least one case or a default target",
                            node.id
                        ),
                    ));
                    continue;
                }
                let Ok(discriminant) = Expr::parse(expr, interner) else {
                    structural_error = true;
                    continue;
                };
                let mut compiled_cases = Vec::with_capacity(cases.len());
                for c in cases {
                    if !valid_labels.contains_key(&c.target) {
                        structural_error = true;
                        diags.push(Diagnostic::error(
                            code::STORY_DANGLING_LABEL,
                            &c.target_loc.file,
                            c.target_loc.pos.line,
                            c.target_loc.pos.column,
                            &c.target_loc.path,
                            format!("switch case references undefined label `{}`", c.target),
                        ));
                        continue;
                    }
                    let Ok(val_expr) = Expr::parse(&c.value, interner) else {
                        structural_error = true;
                        continue;
                    };
                    compiled_cases.push(SwitchCase {
                        value: val_expr,
                        target: id_of(interner, &c.target),
                    });
                }
                let compiled_default = match default {
                    Some((def_lbl, def_loc)) => {
                        if !valid_labels.contains_key(def_lbl) {
                            structural_error = true;
                            diags.push(Diagnostic::error(
                                code::STORY_DANGLING_LABEL,
                                &def_loc.file,
                                def_loc.pos.line,
                                def_loc.pos.column,
                                &def_loc.path,
                                format!("switch default references undefined label `{def_lbl}`"),
                            ));
                            None
                        } else {
                            Some(id_of(interner, def_lbl))
                        }
                    }
                    None => None,
                };
                Instruction::Switch {
                    expr: discriminant,
                    cases: compiled_cases,
                    default: compiled_default,
                }
            }
            RawInstruction::Call {
                target,
                target_loc,
                args,
                preserve_stage,
            } => {
                let Some((_, expected_params)) = valid_labels.get(target) else {
                    structural_error = true;
                    diags.push(Diagnostic::error(
                        code::STORY_DANGLING_LABEL,
                        &target_loc.file,
                        target_loc.pos.line,
                        target_loc.pos.column,
                        &target_loc.path,
                        format!("call references undefined label `{target}`"),
                    ));
                    continue;
                };
                if args.len() != expected_params.len() {
                    structural_error = true;
                    diags.push(Diagnostic::error(
                        code::STORY_CALL_ARITY_MISMATCH,
                        &target_loc.file,
                        target_loc.pos.line,
                        target_loc.pos.column,
                        &target_loc.path,
                        format!(
                            "call to `{target}` passes {} argument(s), but label declares {} parameter(s)",
                            args.len(),
                            expected_params.len()
                        ),
                    ));
                }
                let mut compiled_args = Vec::with_capacity(args.len());
                for (a, _) in args {
                    match Expr::parse(a, interner) {
                        Ok(e) => compiled_args.push(e),
                        Err(_) => {
                            structural_error = true;
                        }
                    }
                }
                Instruction::Call {
                    target: id_of(interner, target),
                    args: compiled_args,
                    preserve_stage: *preserve_stage,
                }
            }
            RawInstruction::Return => Instruction::Return,
            RawInstruction::End => Instruction::End,
        };
        source_nodes.push(Node::new(nid, instr.clone()));
        builder = builder.node(nid, instr);
    }

    if structural_error {
        return (None, written_vars, local_vars, used_effects, voice_lines);
    }

    match builder.build() {
        Ok(program) => {
            let report = program.validation_report();
            let unreachable_code = if is_graph {
                code::GRAPH_UNREACHABLE_NODE
            } else {
                code::STORY_UNREACHABLE_NODE
            };
            for nid in report.unreachable_nodes {
                let name = interner.resolve(nid).unwrap_or("?");
                let loc = node_locs
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| SourceLoc::new(&story.file, SourcePos::ZERO, "story.nodes"));
                diags.push(Diagnostic::warning(
                    unreachable_code,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!(
                        "node `{name}` is unreachable from entry_label `{}`",
                        raw.manifest.entry_label
                    ),
                ));
            }
            let program_source = ProgramSource {
                program_id,
                entry_label: Some(entry_label_id),
                labels: source_labels,
                nodes: source_nodes,
            };
            (
                Some((program, program_source)),
                written_vars,
                local_vars,
                used_effects,
                voice_lines,
            )
        }
        Err(err) => {
            diags.push(Diagnostic::error(
                code::STORY_BUILD_ERROR,
                &story.file,
                1,
                1,
                "story",
                format!("story program build failed: {err}"),
            ));
            (None, written_vars, local_vars, used_effects, voice_lines)
        }
    }
}

// ---------------------------------------------------------------------------
// Host effect & canonical `std.*` validation
// ---------------------------------------------------------------------------

enum StdBuiltinSpec {
    Exact(&'static [&'static str]),
    AdvanceTime,
    AdvanceDay,
}

fn std_builtin_spec(effect: &str) -> Option<StdBuiltinSpec> {
    match effect {
        "std.add_currency" | "std.remove_currency" => {
            Some(StdBuiltinSpec::Exact(&["currency", "amount"]))
        }
        "std.add_item" | "std.remove_item" => Some(StdBuiltinSpec::Exact(&["item", "qty"])),
        "std.craft" => Some(StdBuiltinSpec::Exact(&["recipe"])),
        "std.add_stat" => Some(StdBuiltinSpec::Exact(&["actor", "stat", "delta"])),
        "std.set_stat" => Some(StdBuiltinSpec::Exact(&["actor", "stat", "value"])),
        "std.set_outfit" => Some(StdBuiltinSpec::Exact(&["actor", "outfit"])),
        "std.set_pose" => Some(StdBuiltinSpec::Exact(&["actor", "pose"])),
        "std.advance_quest" => Some(StdBuiltinSpec::Exact(&["quest", "to_stage"])),
        "std.discover_clue" => Some(StdBuiltinSpec::Exact(&["clue"])),
        "std.advance_time" => Some(StdBuiltinSpec::AdvanceTime),
        "std.advance_day" => Some(StdBuiltinSpec::AdvanceDay),
        _ => None,
    }
}

fn validate_std_builtin_call(
    effect: &str,
    spec: StdBuiltinSpec,
    args: &BTreeMap<String, (String, SourceLoc)>,
    is_named_args: bool,
    loc: &SourceLoc,
    diags: &mut Diagnostics,
) {
    if !is_named_args && !args.is_empty() {
        diags.push(Diagnostic::error(
            code::HOST_ARG_MISMATCH,
            &loc.file,
            loc.pos.line,
            loc.pos.column,
            &loc.path,
            format!("built-in effect `{effect}` requires named `args` object, not single `arg`"),
        ));
        return;
    }

    match spec {
        StdBuiltinSpec::Exact(required) => {
            for req in required {
                if !args.contains_key(*req) {
                    diags.push(Diagnostic::error(
                        code::HOST_ARG_MISMATCH,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!("built-in effect `{effect}` is missing required argument `{req}`"),
                    ));
                }
            }
            for k in args.keys() {
                if !required.contains(&k.as_str()) {
                    diags.push(Diagnostic::error(
                        code::HOST_ARG_MISMATCH,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!("built-in effect `{effect}` received unexpected argument `{k}`"),
                    ));
                }
            }
        }
        StdBuiltinSpec::AdvanceTime => {
            let has_minutes = args.contains_key("minutes");
            let has_to_minute = args.contains_key("to_minute");
            if has_minutes == has_to_minute {
                diags.push(Diagnostic::error(
                    code::HOST_ARG_MISMATCH,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    "built-in effect `std.advance_time` requires exactly one of `minutes` or `to_minute`",
                ));
            }
            for k in args.keys() {
                if k != "minutes" && k != "to_minute" {
                    diags.push(Diagnostic::error(
                        code::HOST_ARG_MISMATCH,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!(
                            "built-in effect `std.advance_time` received unexpected argument `{k}`"
                        ),
                    ));
                }
            }
        }
        StdBuiltinSpec::AdvanceDay => {
            for k in args.keys() {
                if k != "to_minute" {
                    diags.push(Diagnostic::error(
                        code::HOST_ARG_MISMATCH,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!(
                            "built-in effect `std.advance_day` received unexpected argument `{k}`"
                        ),
                    ));
                }
            }
        }
    }
}

fn validate_host_effects(
    raw: &RawProject,
    story: &RawStory,
    actors: &ActorCatalog,
    world: &WorldCatalog,
    sim: &SimCatalog,
    story_used_effects: &BTreeSet<String>,
    diags: &mut Diagnostics,
) {
    let decl_map: BTreeMap<&str, &HostEffectDecl> = raw
        .manifest
        .required_effects
        .iter()
        .map(|d| (d.id.as_str(), d))
        .collect();

    let mut all_used: BTreeSet<String> = story_used_effects.clone();

    // Check story host invocations (both Instruction::Host and Effect::Host).
    let check_call = |effect: &str,
                      args: &BTreeMap<String, (String, SourceLoc)>,
                      is_named_args: bool,
                      loc: &SourceLoc,
                      diags: &mut Diagnostics| {
        if let Some(spec) = std_builtin_spec(effect) {
            validate_std_builtin_call(effect, spec, args, is_named_args, loc, diags);
            return;
        }
        let Some(decl) = decl_map.get(effect) else {
            diags.push(Diagnostic::error(
                code::HOST_UNDECLARED_EFFECT,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("host effect `{effect}` is not declared in project.json required_effects"),
            ));
            return;
        };
        let has_arg = !args.is_empty();
        if decl.arg_kind == ArgKind::Named {
            if !is_named_args && has_arg {
                diags.push(Diagnostic::error(
                    code::HOST_ARG_MISMATCH,
                    &loc.file,
                    loc.pos.line,
                    loc.pos.column,
                    &loc.path,
                    format!(
                        "host effect `{effect}` declares arg_kind `named`, but a single `arg` was supplied instead of `args`"
                    ),
                ));
            }
        } else if is_named_args {
            diags.push(Diagnostic::error(
                code::HOST_ARG_MISMATCH,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!(
                    "host effect `{effect}` declares arg_kind `{:?}`, not `named`, but named `args` were supplied",
                    decl.arg_kind
                ),
            ));
        } else if decl.arg_kind == ArgKind::None && has_arg {
            diags.push(Diagnostic::error(
                code::HOST_ARG_MISMATCH,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!(
                    "host effect `{effect}` declares arg_kind `none`, but an argument was supplied"
                ),
            ));
        } else if !decl.arg_kind.accepts_none() && !has_arg {
            diags.push(Diagnostic::error(
                code::HOST_ARG_MISMATCH,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!(
                    "host effect `{effect}` declares arg_kind `{:?}`, but no argument was supplied",
                    decl.arg_kind
                ),
            ));
        }
    };

    for node in &story.nodes {
        match &node.instruction {
            RawInstruction::Host {
                effect,
                args,
                is_named_args,
            } => {
                check_call(effect, args, *is_named_args, &node.loc, diags);
            }
            RawInstruction::Menu { options, .. } => {
                for opt in options {
                    for eff in &opt.effects {
                        if let RawEffect::Host {
                            effect,
                            args,
                            is_named_args,
                            loc,
                        } = eff
                        {
                            check_call(effect, args, *is_named_args, loc, diags);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Check world triggers (always pass no arg).
    let empty_args = BTreeMap::new();
    for trig in &raw.world.triggers {
        all_used.insert(trig.command.clone());
        check_call(&trig.command, &empty_args, false, &trig.command_loc, diags);
    }

    // Warn on declared-but-unused effects.
    for decl in &raw.manifest.required_effects {
        if !all_used.contains(&decl.id) {
            diags.push(Diagnostic::warning(
                code::HOST_UNUSED_EFFECT,
                &decl.loc.file,
                decl.loc.pos.line,
                decl.loc.pos.column,
                &decl.loc.path,
                format!("declared host effect `{}` is never used", decl.id),
            ));
        }

        // Validate built-in target entity names against built catalogs.
        if let Some(ref spec) = decl.builtin {
            validate_builtin_targets(decl, spec, raw, actors, world, sim, diags);
        }
    }
}

fn validate_builtin_targets(
    decl: &HostEffectDecl,
    spec: &BuiltinEffectSpec,
    raw: &RawProject,
    _actors: &ActorCatalog,
    _world: &WorldCatalog,
    _sim: &SimCatalog,
    diags: &mut Diagnostics,
) {
    let has_item = |id: &str| raw.sim.items.iter().any(|i| i.id == id);
    let has_currency = |id: &str| raw.sim.currencies.iter().any(|c| c.id == id);
    let has_shop = |id: &str| raw.sim.shops.iter().any(|s| s.id == id);
    let has_loot = |id: &str| raw.sim.loot_tables.iter().any(|l| l.id == id);
    let has_actor = |id: &str| raw.actors.iter().any(|a| a.id == id);
    let has_loc = |id: &str| raw.world.locations.iter().any(|l| l.id == id);
    let has_quest = |id: &str| raw.world.quests.iter().any(|q| q.id == id);

    let mut err = |msg: String| {
        diags.push(Diagnostic::error(
            code::MANIFEST_INVALID_BUILTIN_EFFECT,
            &decl.loc.file,
            decl.loc.pos.line,
            decl.loc.pos.column,
            &decl.loc.path,
            msg,
        ));
    };

    match spec {
        BuiltinEffectSpec::GiveItem { item }
        | BuiltinEffectSpec::GiveItemFixed { item, .. }
        | BuiltinEffectSpec::RemoveItem { item }
        | BuiltinEffectSpec::RemoveItemFixed { item, .. } => {
            if !has_item(item) {
                err(format!(
                    "built-in effect `{}` references unknown item `{item}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::AddCurrency { currency }
        | BuiltinEffectSpec::AddCurrencyFixed { currency, .. }
        | BuiltinEffectSpec::RemoveCurrency { currency }
        | BuiltinEffectSpec::RemoveCurrencyFixed { currency, .. } => {
            if !has_currency(currency) {
                err(format!(
                    "built-in effect `{}` references unknown currency `{currency}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::SetActorStat { actor, stat }
        | BuiltinEffectSpec::SetActorStatFixed { actor, stat, .. }
        | BuiltinEffectSpec::AddActorStat { actor, stat }
        | BuiltinEffectSpec::AddActorStatFixed { actor, stat, .. } => {
            match raw.actors.iter().find(|a| a.id == *actor) {
                None => err(format!(
                    "built-in effect `{}` references unknown actor `{actor}`",
                    decl.id
                )),
                Some(a) if !a.stats.iter().any(|s| s.id == *stat) => err(format!(
                    "built-in effect `{}` references unknown stat `{stat}` on actor `{actor}`",
                    decl.id
                )),
                Some(_) => {}
            }
        }
        BuiltinEffectSpec::SetOutfit { actor }
        | BuiltinEffectSpec::SetPose { actor }
        | BuiltinEffectSpec::SetActorLocation { actor } => {
            if !has_actor(actor) {
                err(format!(
                    "built-in effect `{}` references unknown actor `{actor}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::SetOutfitFixed { actor, outfit } => {
            match raw.actors.iter().find(|a| a.id == *actor) {
                None => err(format!(
                    "built-in effect `{}` references unknown actor `{actor}`",
                    decl.id
                )),
                Some(a) if !a.outfits.iter().any(|o| o.id == *outfit) => err(format!(
                    "built-in effect `{}` references unknown outfit `{outfit}` on actor `{actor}`",
                    decl.id
                )),
                Some(_) => {}
            }
        }
        BuiltinEffectSpec::SetPoseFixed { actor, pose } => {
            match raw.actors.iter().find(|a| a.id == *actor) {
                None => err(format!(
                    "built-in effect `{}` references unknown actor `{actor}`",
                    decl.id
                )),
                Some(a) if !a.poses.iter().any(|p| p.id == *pose) => err(format!(
                    "built-in effect `{}` references unknown pose `{pose}` on actor `{actor}`",
                    decl.id
                )),
                Some(_) => {}
            }
        }
        BuiltinEffectSpec::SetActorLocationFixed { actor, location } => {
            if !has_actor(actor) {
                err(format!(
                    "built-in effect `{}` references unknown actor `{actor}`",
                    decl.id
                ));
            }
            if let Some(loc) = location {
                if !raw.world.locations.is_empty() && !has_loc(loc) {
                    err(format!(
                        "built-in effect `{}` references unknown location `{loc}`",
                        decl.id
                    ));
                }
            }
        }
        BuiltinEffectSpec::AdvanceQuest { quest } => {
            if !has_quest(quest) {
                err(format!(
                    "built-in effect `{}` references unknown quest `{quest}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::AdvanceQuestTo { quest, to_stage } => {
            match raw.world.quests.iter().find(|q| q.id == *quest) {
                None => err(format!(
                    "built-in effect `{}` references unknown quest `{quest}`",
                    decl.id
                )),
                Some(q) if !q.stages.iter().any(|s| s.id == *to_stage) => err(format!(
                    "built-in effect `{}` references unknown stage `{to_stage}` on quest `{quest}`",
                    decl.id
                )),
                Some(_) => {}
            }
        }
        BuiltinEffectSpec::TravelTo { to } => {
            if !has_loc(to) {
                err(format!(
                    "built-in effect `{}` references unknown location `{to}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::RestockShopFixed { shop } => {
            if !has_shop(shop) {
                err(format!(
                    "built-in effect `{}` references unknown shop `{shop}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::RollLootFixed { table } => {
            if !has_loot(table) {
                err(format!(
                    "built-in effect `{}` references unknown loot table `{table}`",
                    decl.id
                ));
            }
        }
        BuiltinEffectSpec::GrantBundle { grants } => {
            for g in grants {
                match g {
                    RawGrant::Currency { currency, .. } if !has_currency(currency) => err(format!(
                        "built-in effect `{}` grant references unknown currency `{currency}`",
                        decl.id
                    )),
                    RawGrant::Item { item, .. } if !has_item(item) => err(format!(
                        "built-in effect `{}` grant references unknown item `{item}`",
                        decl.id
                    )),
                    _ => {}
                }
            }
        }
        BuiltinEffectSpec::Travel
        | BuiltinEffectSpec::RestockShop
        | BuiltinEffectSpec::RollLoot
        | BuiltinEffectSpec::AdvanceClock
        | BuiltinEffectSpec::AdvanceClockFixed { .. } => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_variables(
    raw: &RawProject,
    story: &RawStory,
    actors: &ActorCatalog,
    world: &WorldCatalog,
    sim: &SimCatalog,
    story_written_vars: &BTreeSet<String>,
    story_local_vars: &BTreeSet<String>,
    interner: &Interner,
    diags: &mut Diagnostics,
) {
    // Known variables = catalog owned vars ∪ story-set vars ∪ var_defaults ∪ locals/params ∪ external_vars.
    let mut known: BTreeSet<String> = BTreeSet::new();
    for &id in actors.referenced_vars() {
        if let Some(s) = interner.resolve(id) {
            known.insert(s.to_string());
        }
    }
    for &id in world.owned_vars() {
        if let Some(s) = interner.resolve(id) {
            known.insert(s.to_string());
        }
    }
    for &id in sim.owned_vars() {
        if let Some(s) = interner.resolve(id) {
            known.insert(s.to_string());
        }
    }
    for v in story_written_vars {
        known.insert(v.clone());
    }
    for v in story_local_vars {
        known.insert(v.clone());
    }
    for v in raw.manifest.var_defaults.keys() {
        known.insert(v.clone());
    }
    for (v, _) in &raw.manifest.external_vars {
        known.insert(v.clone());
    }

    // Collect every expression along with its source span to verify all read variables.
    let mut read_exprs: Vec<(&str, &SourceLoc)> = Vec::new();
    for node in &story.nodes {
        match &node.instruction {
            RawInstruction::Say { args, .. } => {
                for (e, eloc) in args.values() {
                    read_exprs.push((e, eloc));
                }
            }
            RawInstruction::Set { expr, expr_loc, .. }
            | RawInstruction::Let { expr, expr_loc, .. } => {
                read_exprs.push((expr, expr_loc));
            }
            RawInstruction::AddVar {
                delta, delta_loc, ..
            } => {
                read_exprs.push((delta, delta_loc));
            }
            RawInstruction::Host { args, .. } => {
                for (e, eloc) in args.values() {
                    read_exprs.push((e, eloc));
                }
            }
            RawInstruction::StartMinigame { params, .. } => {
                for (e, eloc) in params.values() {
                    read_exprs.push((e, eloc));
                }
            }
            RawInstruction::JumpIf {
                condition,
                cond_loc,
                ..
            } => read_exprs.push((condition, cond_loc)),
            RawInstruction::Switch {
                expr,
                expr_loc,
                cases,
                ..
            } => {
                read_exprs.push((expr, expr_loc));
                for c in cases {
                    read_exprs.push((&c.value, &c.value_loc));
                }
            }
            RawInstruction::Call { args, .. } => {
                for (a, aloc) in args {
                    read_exprs.push((a, aloc));
                }
            }
            RawInstruction::Menu { options, .. } => {
                for opt in options {
                    if let Some((c, cloc)) = &opt.condition {
                        read_exprs.push((c, cloc));
                    }
                    for eff in &opt.effects {
                        match eff {
                            RawEffect::Set { expr, loc, .. } => read_exprs.push((expr, loc)),
                            RawEffect::AddVar { delta, loc, .. } => read_exprs.push((delta, loc)),
                            RawEffect::Host { args, .. } => {
                                for (e, eloc) in args.values() {
                                    read_exprs.push((e, eloc));
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for loc in &raw.world.locations {
        for ex in &loc.exits {
            if let Some((c, cloc)) = &ex.condition {
                read_exprs.push((c, cloc));
            }
        }
    }
    for trig in &raw.world.triggers {
        read_exprs.push((&trig.condition, &trig.cond_loc));
    }
    for sh in &raw.sim.shops {
        for e in &sh.entries {
            if let Some((c, cloc)) = &e.condition {
                read_exprs.push((c, cloc));
            }
        }
    }
    for rec in &raw.sim.recipes {
        if let Some((c, cloc)) = &rec.condition {
            read_exprs.push((c, cloc));
        }
    }
    for ach in &raw.achievements {
        read_exprs.push((&ach.condition, &ach.cond_loc));
    }

    let mut used_vars: BTreeSet<String> = story_written_vars.clone();
    for (src, loc) in read_exprs {
        let mut scratch = Interner::new();
        if let Ok(expr) = Expr::parse(src, &mut scratch) {
            for vid in expr.referenced_vars() {
                if let Some(name) = scratch.resolve(vid) {
                    used_vars.insert(name.to_string());
                    if !known.contains(name) {
                        diags.push(Diagnostic::error(
                            code::VAR_UNDECLARED,
                            &loc.file,
                            loc.pos.line,
                            loc.pos.column,
                            &loc.path,
                            format!(
                                "variable `{name}` is not owned by any catalog, set by the story, declared in `vars`, or declared in `external_vars`"
                            ),
                        ));
                    }
                }
            }
        }
    }

    // Warn on unused external_vars.
    for (v, loc) in &raw.manifest.external_vars {
        if !used_vars.contains(v) {
            diags.push(Diagnostic::warning(
                code::VAR_UNUSED_EXTERNAL,
                &loc.file,
                loc.pos.line,
                loc.pos.column,
                &loc.path,
                format!("declared external variable `{v}` is never referenced"),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_runtime_startup_check(
    raw: &RawProject,
    program: &Program,
    actors: &ActorCatalog,
    world: &WorldCatalog,
    sim: &SimCatalog,
    achievements: &[AchievementDef],
    external_vars: &[Id],
    required_effects: &[Id],
    interner: &Interner,
    diags: &mut Diagnostics,
) {
    // Build a stub HostRegistry matching manifest declarations so `Engine::new` performs its full
    // cross-catalog startup validation without duplicating its logic.
    let mut host_registry = HostRegistry::new();
    for decl in &raw.manifest.required_effects {
        if decl.id.starts_with("std.") && decl.id != "std.run_rhai" {
            continue;
        }
        if let Some(eid) = interner.get(&decl.id) {
            if decl.arg_kind == vn_runtime::ArgKind::Named {
                let _ = host_registry.register_named_fn(eid, |_ctx, _eff, _args| Ok(Vec::new()));
            } else {
                let _ = host_registry
                    .register_fn(eid, decl.arg_kind, |_ctx, _eff, _arg| Ok(Vec::new()));
            }
        }
    }

    let bundle = ContentBundle::builder(program.clone(), interner.clone())
        .actors(actors.clone())
        .world(world.clone())
        .sim(sim.clone())
        .achievements(achievements.to_vec())
        .external_vars(external_vars.to_vec())
        .required_effects(required_effects.to_vec())
        .host_registry(host_registry)
        .minigame_registry(MinigameRegistry::new())
        .build();

    if let Err(RuntimeError::StartupValidation { issues }) =
        Engine::new(bundle, EngineConfig::default(), 0)
    {
        for issue in issues {
            match issue {
                // Already diagnosed with exact source spans by `validate_variables` / `validate_host_effects`:
                StartupIssue::UndeclaredConditionVar { .. }
                | StartupIssue::UnknownTriggerCommand { .. }
                | StartupIssue::TriggerCommandRequiresArg { .. } => {}
                StartupIssue::OwnedVarCollision { var, first, second } => {
                    let vname = interner.resolve(var).unwrap_or("?");
                    diags.push(Diagnostic::error(
                        code::VAR_OWNED_COLLISION,
                        "project.json",
                        1,
                        1,
                        "catalogs",
                        format!("owned variable collision on `{vname}`: claimed by {first} and {second}"),
                    ));
                }
                StartupIssue::UnknownScheduleActor { actor } => {
                    let aname = interner.resolve(actor).unwrap_or("?");
                    let loc = raw
                        .world
                        .schedules
                        .iter()
                        .find(|s| s.actor == aname)
                        .map(|s| s.loc.clone())
                        .unwrap_or_else(|| {
                            SourceLoc::new(
                                "catalogs/world.json",
                                SourcePos::ZERO,
                                "world.schedules",
                            )
                        });
                    diags.push(Diagnostic::error(
                        code::RUNTIME_STARTUP_ISSUE,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!("world schedule references unknown actor `{aname}`"),
                    ));
                }
                StartupIssue::UnknownActorDefaultLocation { actor, location } => {
                    let aname = interner.resolve(actor).unwrap_or("?");
                    let lname = interner.resolve(location).unwrap_or("?");
                    let loc = raw
                        .actors
                        .iter()
                        .find(|a| a.id == aname)
                        .map(|a| a.loc.clone())
                        .unwrap_or_else(|| {
                            SourceLoc::new("catalogs/actors.json", SourcePos::ZERO, "actors")
                        });
                    diags.push(Diagnostic::error(
                        code::RUNTIME_STARTUP_ISSUE,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!(
                            "actor `{aname}` default_location `{lname}` does not exist in world catalog"
                        ),
                    ));
                }
                StartupIssue::DuplicateAchievementId { achievement } => {
                    let aname = interner.resolve(achievement).unwrap_or("?");
                    let loc = raw
                        .achievements
                        .iter()
                        .rfind(|a| a.id == aname)
                        .map(|a| a.loc.clone())
                        .unwrap_or_else(|| {
                            SourceLoc::new(
                                "catalogs/achievements.json",
                                SourcePos::ZERO,
                                "achievements",
                            )
                        });
                    diags.push(Diagnostic::error(
                        code::RUNTIME_STARTUP_ISSUE,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!("duplicate achievement ID `{aname}`"),
                    ));
                }
                StartupIssue::InvalidAchievementReward {
                    achievement,
                    reason,
                } => {
                    let aname = interner.resolve(achievement).unwrap_or("?");
                    let loc = raw
                        .achievements
                        .iter()
                        .find(|a| a.id == aname)
                        .map(|a| a.loc.clone())
                        .unwrap_or_else(|| {
                            SourceLoc::new(
                                "catalogs/achievements.json",
                                SourcePos::ZERO,
                                "achievements",
                            )
                        });
                    diags.push(Diagnostic::error(
                        code::RUNTIME_STARTUP_ISSUE,
                        &loc.file,
                        loc.pos.line,
                        loc.pos.column,
                        &loc.path,
                        format!("achievement `{aname}` has invalid reward: {reason}"),
                    ));
                }
                other => {
                    diags.push(Diagnostic::error(
                        code::RUNTIME_STARTUP_ISSUE,
                        "project.json",
                        1,
                        1,
                        "project",
                        other.to_string(),
                    ));
                }
            }
        }
    }
}

fn find_world_error_loc(
    err: &vn_world::CatalogError,
    raw: &RawProject,
    interner: &Interner,
) -> SourceLoc {
    let by_name = |id: Id| interner.resolve(id);
    let loc_of = |id: Id| {
        let name = by_name(id)?;
        raw.world
            .locations
            .iter()
            .find(|l| l.id == name)
            .map(|l| l.loc.clone())
    };
    let quest_of = |id: Id| {
        let name = by_name(id)?;
        raw.world
            .quests
            .iter()
            .find(|q| q.id == name)
            .map(|q| q.loc.clone())
    };
    let trig_of = |id: Id| {
        let name = by_name(id)?;
        raw.world
            .triggers
            .iter()
            .find(|t| t.id == name)
            .map(|t| t.loc.clone())
    };
    let clue_of = |id: Id| {
        let name = by_name(id)?;
        raw.world
            .clues
            .iter()
            .find(|c| c.id == name)
            .map(|c| c.loc.clone())
    };
    match err {
        vn_world::CatalogError::DuplicateLocationId { location }
        | vn_world::CatalogError::SelfExit { location } => loc_of(*location),
        vn_world::CatalogError::DuplicateExit { from, .. }
        | vn_world::CatalogError::UnknownExitTarget { from, .. } => loc_of(*from),
        vn_world::CatalogError::DuplicateQuestId { quest }
        | vn_world::CatalogError::DuplicateQuestStageId { quest, .. }
        | vn_world::CatalogError::UnknownQuestEntryStage { quest, .. }
        | vn_world::CatalogError::QuestSelfTransition { quest, .. }
        | vn_world::CatalogError::DuplicateQuestEdge { quest, .. }
        | vn_world::CatalogError::UnknownQuestSuccessor { quest, .. } => quest_of(*quest),
        vn_world::CatalogError::DuplicateTriggerId { trigger }
        | vn_world::CatalogError::OnceTriggerMissingFiredVar { trigger }
        | vn_world::CatalogError::NonOnceTriggerWithFiredVar { trigger, .. }
        | vn_world::CatalogError::CooldownTriggerMissingLastFiredVar { trigger, .. }
        | vn_world::CatalogError::ZeroCooldownTriggerWithLastFiredVar { trigger, .. }
        | vn_world::CatalogError::ConflictingTriggerMode { trigger, .. } => trig_of(*trigger),
        vn_world::CatalogError::DuplicateClueId { clue } => clue_of(*clue),
        _ => None,
    }
    .unwrap_or_else(|| {
        SourceLoc::new(
            "catalogs/world.json",
            SourcePos { line: 1, column: 1 },
            "world",
        )
    })
}

fn find_sim_error_loc(
    err: &vn_sim::CatalogError,
    raw: &RawProject,
    interner: &Interner,
) -> SourceLoc {
    let by_name = |id: Id| interner.resolve(id);
    let cur_of = |id: Id| {
        let name = by_name(id)?;
        raw.sim
            .currencies
            .iter()
            .find(|c| c.id == name)
            .map(|c| c.loc.clone())
    };
    let item_of = |id: Id| {
        let name = by_name(id)?;
        raw.sim
            .items
            .iter()
            .find(|i| i.id == name)
            .map(|i| i.loc.clone())
    };
    let shop_of = |id: Id| {
        let name = by_name(id)?;
        raw.sim
            .shops
            .iter()
            .find(|s| s.id == name)
            .map(|s| s.loc.clone())
    };
    let loot_of = |id: Id| {
        let name = by_name(id)?;
        raw.sim
            .loot_tables
            .iter()
            .find(|l| l.id == name)
            .map(|l| l.loc.clone())
    };
    let recipe_of = |id: Id| {
        let name = by_name(id)?;
        raw.sim
            .recipes
            .iter()
            .find(|r| r.id == name)
            .map(|r| r.loc.clone())
    };
    match err {
        vn_sim::CatalogError::DuplicateCurrencyId { currency }
        | vn_sim::CatalogError::InvalidCurrencyBounds { currency, .. } => cur_of(*currency),
        vn_sim::CatalogError::DuplicateItemId { item }
        | vn_sim::CatalogError::InvalidItemStackBounds { item, .. }
        | vn_sim::CatalogError::NegativeBasePrice { item, .. }
        | vn_sim::CatalogError::InvalidSellPermille { item, .. } => item_of(*item),
        vn_sim::CatalogError::DuplicateShopId { shop }
        | vn_sim::CatalogError::UnknownShopCurrency { shop, .. }
        | vn_sim::CatalogError::UnknownShopItem { shop, .. }
        | vn_sim::CatalogError::DuplicateShopItem { shop, .. }
        | vn_sim::CatalogError::NegativePriceOverride { shop, .. }
        | vn_sim::CatalogError::MissingEffectivePrice { shop, .. }
        | vn_sim::CatalogError::InvalidStockBounds { shop, .. } => shop_of(*shop),
        vn_sim::CatalogError::DuplicateLootTableId { table }
        | vn_sim::CatalogError::EmptyLootTable { table }
        | vn_sim::CatalogError::UnknownLootItem { table, .. }
        | vn_sim::CatalogError::UnknownLootCurrency { table, .. }
        | vn_sim::CatalogError::ZeroLootWeight { table, .. }
        | vn_sim::CatalogError::InvalidLootQuantity { table, .. }
        | vn_sim::CatalogError::LootMaxExceedsTargetCap { table, .. }
        | vn_sim::CatalogError::LootWeightOverflow { table } => loot_of(*table),
        vn_sim::CatalogError::DuplicateRecipeId { recipe }
        | vn_sim::CatalogError::EmptyRecipeOutputs { recipe }
        | vn_sim::CatalogError::UnknownRecipeItem { recipe, .. }
        | vn_sim::CatalogError::UnknownRecipeCurrency { recipe, .. }
        | vn_sim::CatalogError::ZeroRecipeQuantity { recipe, .. }
        | vn_sim::CatalogError::InvalidRecipeCurrencyCost { recipe, .. }
        | vn_sim::CatalogError::DuplicateRecipeInput { recipe, .. }
        | vn_sim::CatalogError::DuplicateRecipeOutput { recipe, .. }
        | vn_sim::CatalogError::DuplicateRecipeCurrencyCost { recipe, .. }
        | vn_sim::CatalogError::RecipeOutputExceedsMaxStack { recipe, .. } => recipe_of(*recipe),
        _ => None,
    }
    .unwrap_or_else(|| SourceLoc::new("catalogs/sim.json", SourcePos { line: 1, column: 1 }, "sim"))
}

fn hash_expr_ast(h: &mut StateHasher, expr: &Expr) {
    let nodes = expr.nodes();
    h.write_u64(nodes.len() as u64);
    for node in nodes {
        match &node.kind {
            NodeKind::Literal(v) => {
                h.write_u8(0);
                h.write_u64(v.state_hash());
            }
            NodeKind::SymbolLit(id) => {
                h.write_u8(5);
                h.write_u32(id.raw());
            }
            NodeKind::Var(id) => {
                h.write_u8(1);
                h.write_u32(id.raw());
            }
            NodeKind::Unary { op, operand } => {
                h.write_u8(2);
                h.write_u8(match op {
                    UnaryOp::Not => 0,
                    UnaryOp::Neg => 1,
                });
                h.write_u64(operand.0 as u64);
            }
            NodeKind::Binary { op, left, right } => {
                h.write_u8(3);
                h.write_u8(match op {
                    BinOp::Or => 0,
                    BinOp::And => 1,
                    BinOp::Eq => 2,
                    BinOp::Ne => 3,
                    BinOp::Lt => 4,
                    BinOp::Le => 5,
                    BinOp::Gt => 6,
                    BinOp::Ge => 7,
                    BinOp::Add => 8,
                    BinOp::Sub => 9,
                    BinOp::Mul => 10,
                    BinOp::Div => 11,
                    BinOp::Rem => 12,
                });
                h.write_u64(left.0 as u64);
                h.write_u64(right.0 as u64);
            }
            NodeKind::Call { func, args } => {
                h.write_u8(4);
                h.write_u8(match func {
                    BuiltinFn::Min => 0,
                    BuiltinFn::Max => 1,
                    BuiltinFn::Clamp => 2,
                    BuiltinFn::Abs => 3,
                    BuiltinFn::CountTrue => 4,
                });
                h.write_u64(args.len() as u64);
                for a in args {
                    h.write_u64(a.0 as u64);
                }
            }
        }
    }
}

fn hash_achievements(achievements: &[AchievementDef]) -> u64 {
    let mut h = StateHasher::new();
    h.write_bytes(ACHIEVEMENTS_HASH_DOMAIN);
    h.write_u64(achievements.len() as u64);
    for a in achievements {
        h.write_u32(a.id.raw());
        h.write_u32(a.title_key.raw());
        hash_expr_ast(&mut h, &a.condition);
        h.write_u64(a.reward.len() as u64);
        for g in &a.reward {
            match *g {
                Grant::Currency { currency, amount } => {
                    h.write_u8(0);
                    h.write_u32(currency.raw());
                    h.write_bytes(&amount.to_le_bytes());
                }
                Grant::Item { item, qty } => {
                    h.write_u8(1);
                    h.write_u32(item.raw());
                    h.write_u32(qty);
                }
            }
        }
    }
    h.finish()
}

fn resolve_builtin_effect_bindings(
    decls: &[HostEffectDecl],
    interner: &Interner,
) -> Vec<BuiltinEffectBinding> {
    let id = |s: &str| interner.get(s).unwrap_or(Id::INVALID);
    let mut out = Vec::new();
    for decl in decls {
        let (Some(effect_id), Some(spec)) = (interner.get(&decl.id), &decl.builtin) else {
            continue;
        };
        let kind = match spec {
            BuiltinEffectSpec::GiveItem { item } => BuiltinEffectKind::GiveItem { item: id(item) },
            BuiltinEffectSpec::GiveItemFixed { item, qty } => BuiltinEffectKind::GiveItemFixed {
                item: id(item),
                qty: *qty,
            },
            BuiltinEffectSpec::RemoveItem { item } => {
                BuiltinEffectKind::RemoveItem { item: id(item) }
            }
            BuiltinEffectSpec::RemoveItemFixed { item, qty } => {
                BuiltinEffectKind::RemoveItemFixed {
                    item: id(item),
                    qty: *qty,
                }
            }
            BuiltinEffectSpec::AddCurrency { currency } => BuiltinEffectKind::AddCurrency {
                currency: id(currency),
            },
            BuiltinEffectSpec::AddCurrencyFixed { currency, amount } => {
                BuiltinEffectKind::AddCurrencyFixed {
                    currency: id(currency),
                    amount: *amount,
                }
            }
            BuiltinEffectSpec::RemoveCurrency { currency } => BuiltinEffectKind::RemoveCurrency {
                currency: id(currency),
            },
            BuiltinEffectSpec::RemoveCurrencyFixed { currency, amount } => {
                BuiltinEffectKind::RemoveCurrencyFixed {
                    currency: id(currency),
                    amount: *amount,
                }
            }
            BuiltinEffectSpec::SetActorStat { actor, stat } => BuiltinEffectKind::SetActorStat {
                actor: id(actor),
                stat: id(stat),
            },
            BuiltinEffectSpec::SetActorStatFixed { actor, stat, value } => {
                BuiltinEffectKind::SetActorStatFixed {
                    actor: id(actor),
                    stat: id(stat),
                    value: *value,
                }
            }
            BuiltinEffectSpec::AddActorStat { actor, stat } => BuiltinEffectKind::AddActorStat {
                actor: id(actor),
                stat: id(stat),
            },
            BuiltinEffectSpec::AddActorStatFixed { actor, stat, delta } => {
                BuiltinEffectKind::AddActorStatFixed {
                    actor: id(actor),
                    stat: id(stat),
                    delta: *delta,
                }
            }
            BuiltinEffectSpec::SetOutfit { actor } => {
                BuiltinEffectKind::SetOutfit { actor: id(actor) }
            }
            BuiltinEffectSpec::SetOutfitFixed { actor, outfit } => {
                BuiltinEffectKind::SetOutfitFixed {
                    actor: id(actor),
                    outfit: id(outfit),
                }
            }
            BuiltinEffectSpec::SetPose { actor } => BuiltinEffectKind::SetPose { actor: id(actor) },
            BuiltinEffectSpec::SetPoseFixed { actor, pose } => BuiltinEffectKind::SetPoseFixed {
                actor: id(actor),
                pose: id(pose),
            },
            BuiltinEffectSpec::SetActorLocation { actor } => {
                BuiltinEffectKind::SetActorLocation { actor: id(actor) }
            }
            BuiltinEffectSpec::SetActorLocationFixed { actor, location } => {
                BuiltinEffectKind::SetActorLocationFixed {
                    actor: id(actor),
                    location: location.as_deref().map(id),
                }
            }
            BuiltinEffectSpec::AdvanceQuest { quest } => {
                BuiltinEffectKind::AdvanceQuest { quest: id(quest) }
            }
            BuiltinEffectSpec::AdvanceQuestTo { quest, to_stage } => {
                BuiltinEffectKind::AdvanceQuestTo {
                    quest: id(quest),
                    to_stage: id(to_stage),
                }
            }
            BuiltinEffectSpec::Travel => BuiltinEffectKind::Travel,
            BuiltinEffectSpec::TravelTo { to } => BuiltinEffectKind::TravelTo { to: id(to) },
            BuiltinEffectSpec::RestockShop => BuiltinEffectKind::RestockShop,
            BuiltinEffectSpec::RestockShopFixed { shop } => {
                BuiltinEffectKind::RestockShopFixed { shop: id(shop) }
            }
            BuiltinEffectSpec::RollLoot => BuiltinEffectKind::RollLoot,
            BuiltinEffectSpec::RollLootFixed { table } => {
                BuiltinEffectKind::RollLootFixed { table: id(table) }
            }
            BuiltinEffectSpec::GrantBundle { grants } => BuiltinEffectKind::GrantBundle {
                grants: grants
                    .iter()
                    .map(|g| match g {
                        RawGrant::Currency { currency, amount } => Grant::Currency {
                            currency: id(currency),
                            amount: *amount,
                        },
                        RawGrant::Item { item, qty } => Grant::Item {
                            item: id(item),
                            qty: *qty,
                        },
                    })
                    .collect(),
            },
            BuiltinEffectSpec::AdvanceClock => BuiltinEffectKind::AdvanceClock,
            BuiltinEffectSpec::AdvanceClockFixed { minutes } => {
                BuiltinEffectKind::AdvanceClockFixed { minutes: *minutes }
            }
        };
        out.push(BuiltinEffectBinding { effect_id, kind });
    }
    out.sort_by_key(|b| b.effect_id);
    out.dedup_by_key(|b| b.effect_id);
    out
}
