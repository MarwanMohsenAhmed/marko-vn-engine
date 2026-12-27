//! Versioned, checksummed, deterministic `.vnbundle` binary content bundle codec.
//!
//! # Binary Layout (Little-Endian)
//! - Header (28 bytes):
//!   - `0..8`: Magic `b"VNBNDL\0\0"`
//!   - `8..12`: Format version `u32` (`2`; decoder remains backward-compatible with v1 bundles)
//!   - `12..16`: Flags `u32` (`0`)
//!   - `16..20`: Payload length `u32`
//!   - `20..28`: FNV-1a 64-bit checksum over `header[0..20]` + `payload`
//! - Payload:
//!   - Metadata (`game_id`, `default_locale`)
//!   - Interner table (canonical ID order `1..=N`)
//!   - Story program (`ProgramSource`: `program_id`, `entry_label`, sorted labels, authored nodes)
//!   - `ActorCatalog`, `WorldCatalog`, `SimCatalog`
//!   - Sorted `AchievementDef` list, sorted/deduplicated `external_vars` and `required_effects`
//!   - `vn_i18n::Localizer` catalogs (sorted locale and key order)
//!   - Built-in host effect bindings (format v2+; omitted in v1 bundles)

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vn_actor::{ActorCatalog, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef};
use vn_core::{Id, Interner};
use vn_i18n::{Catalog, Locale, Localizer};
use vn_runtime::host::builtin;
use vn_runtime::{AchievementDef, ContentBundle, HostRegistry};
use vn_sim::{
    CurrencyDef, Grant, ItemDef, LootEntry, LootReward, LootTableDef, RecipeCurrencyCost,
    RecipeDef, RecipeItem, ShopDef, ShopEntry, SimCatalog, SimCatalogBuilder, Stock,
};
use vn_story::{
    Cue, Effect, Instruction, LabelDef, MenuOption, Node, Program, ProgramBuilder, SwitchCase,
};
use vn_world::{
    ClueDef, DayMask, ExitDef, LocationDef, QuestDef, QuestStage, ScheduleEntry, TriggerDef,
    WorldCatalog,
};

use crate::checksum::Fnv1a64;
use crate::error::BundleError;
use crate::expr_codec::{read_expr, read_opt_expr, write_expr, write_opt_expr};
use crate::wire::{write_atomic, Reader, Writer};

/// 8-byte magic header identifying `.vnbundle` files.
pub const BUNDLE_MAGIC: [u8; 8] = *b"VNBNDL\0\0";

/// Current `.vnbundle` binary format version.
pub const BUNDLE_FORMAT_VERSION: u32 = 2;

/// Fixed byte length of the `.vnbundle` header.
pub const BUNDLE_HEADER_LEN: usize = 28;

const MAX_STR_LEN: usize = 64 * 1024;
const MAX_INTERNER_ENTRIES: usize = 1_000_000;
const MAX_NODES: usize = 500_000;
const MAX_LABELS: usize = 100_000;
const MAX_SMALL_VEC: usize = 16_384;
const MAX_LOCALES: usize = 256;
const MAX_I18N_ENTRIES: usize = 500_000;

/// Serializable authored story program source used to encode and reconstruct a [`Program`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramSource {
    /// Stable program identifier.
    pub program_id: Id,
    /// Optional explicit entry label identifier (falls back to first node when `None`).
    pub entry_label: Option<Id>,
    /// Authored label definitions (including formal parameters).
    pub labels: Vec<LabelDef>,
    /// Authored instruction nodes in exact execution fallthrough order.
    pub nodes: Vec<Node>,
}

impl ProgramSource {
    /// Builds a validated [`Program`] from this source representation.
    pub fn build_program(&self) -> Result<Program, BundleError> {
        let mut builder = ProgramBuilder::new(self.program_id);
        if let Some(entry) = self.entry_label {
            builder = builder.entry_label(entry);
        }
        for label in &self.labels {
            builder = builder.label_def(label.clone());
        }
        for node in &self.nodes {
            builder = builder.node(node.id, node.instruction.clone());
        }
        Ok(builder.build()?)
    }
}

/// Serializable `vn-runtime::host::builtin` handler specification stored in `.vnbundle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinEffectKind {
    /// `builtin::give_item(item)` (`ArgKind::Int`).
    GiveItem {
        /// Item ID.
        item: Id,
    },
    /// `builtin::give_item_fixed(item, qty)` (`ArgKind::None`).
    GiveItemFixed {
        /// Item ID.
        item: Id,
        /// Fixed quantity (`>= 1`).
        qty: u32,
    },
    /// `builtin::remove_item(item)` (`ArgKind::Int`).
    RemoveItem {
        /// Item ID.
        item: Id,
    },
    /// `builtin::remove_item_fixed(item, qty)` (`ArgKind::None`).
    RemoveItemFixed {
        /// Item ID.
        item: Id,
        /// Fixed quantity (`>= 1`).
        qty: u32,
    },
    /// `builtin::add_currency(currency)` (`ArgKind::Int`).
    AddCurrency {
        /// Currency ID.
        currency: Id,
    },
    /// `builtin::add_currency_fixed(currency, amount)` (`ArgKind::None`).
    AddCurrencyFixed {
        /// Currency ID.
        currency: Id,
        /// Fixed amount (`>= 1`).
        amount: i64,
    },
    /// `builtin::remove_currency(currency)` (`ArgKind::Int`).
    RemoveCurrency {
        /// Currency ID.
        currency: Id,
    },
    /// `builtin::remove_currency_fixed(currency, amount)` (`ArgKind::None`).
    RemoveCurrencyFixed {
        /// Currency ID.
        currency: Id,
        /// Fixed amount (`>= 1`).
        amount: i64,
    },
    /// `builtin::set_actor_stat(actor, stat)` (`ArgKind::Int`).
    SetActorStat {
        /// Actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
    },
    /// `builtin::set_actor_stat_fixed(actor, stat, value)` (`ArgKind::None`).
    SetActorStatFixed {
        /// Actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
        /// Fixed stat value.
        value: i64,
    },
    /// `builtin::add_actor_stat(actor, stat)` (`ArgKind::Int`).
    AddActorStat {
        /// Actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
    },
    /// `builtin::add_actor_stat_fixed(actor, stat, delta)` (`ArgKind::None`).
    AddActorStatFixed {
        /// Actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
        /// Fixed stat delta.
        delta: i64,
    },
    /// `builtin::set_outfit(actor)` (`ArgKind::Id`).
    SetOutfit {
        /// Actor ID.
        actor: Id,
    },
    /// `builtin::set_outfit_fixed(actor, outfit)` (`ArgKind::None`).
    SetOutfitFixed {
        /// Actor ID.
        actor: Id,
        /// Outfit ID.
        outfit: Id,
    },
    /// `builtin::set_pose(actor)` (`ArgKind::Id`).
    SetPose {
        /// Actor ID.
        actor: Id,
    },
    /// `builtin::set_pose_fixed(actor, pose)` (`ArgKind::None`).
    SetPoseFixed {
        /// Actor ID.
        actor: Id,
        /// Pose ID.
        pose: Id,
    },
    /// `builtin::set_actor_location(actor)` (`ArgKind::OptionalId`).
    SetActorLocation {
        /// Actor ID.
        actor: Id,
    },
    /// `builtin::set_actor_location_fixed(actor, location)` (`ArgKind::None`).
    SetActorLocationFixed {
        /// Actor ID.
        actor: Id,
        /// Optional location ID (`None` clears placement).
        location: Option<Id>,
    },
    /// `builtin::advance_quest(quest)` (`ArgKind::Id`).
    AdvanceQuest {
        /// Quest ID.
        quest: Id,
    },
    /// `builtin::advance_quest_to(quest, to_stage)` (`ArgKind::None`).
    AdvanceQuestTo {
        /// Quest ID.
        quest: Id,
        /// Target stage ID.
        to_stage: Id,
    },
    /// `builtin::travel()` (`ArgKind::Id`).
    Travel,
    /// `builtin::travel_to(to)` (`ArgKind::None`).
    TravelTo {
        /// Destination location ID.
        to: Id,
    },
    /// `builtin::restock_shop()` (`ArgKind::Id`).
    RestockShop,
    /// `builtin::restock_shop_fixed(shop)` (`ArgKind::None`).
    RestockShopFixed {
        /// Shop ID.
        shop: Id,
    },
    /// `builtin::roll_loot()` (`ArgKind::Id`).
    RollLoot,
    /// `builtin::roll_loot_fixed(table)` (`ArgKind::None`).
    RollLootFixed {
        /// Loot table ID.
        table: Id,
    },
    /// `builtin::grant_bundle(grants)` (`ArgKind::None`).
    GrantBundle {
        /// Atomic grant bundle.
        grants: Vec<Grant>,
    },
    /// `builtin::advance_clock()` (`ArgKind::Int`).
    AdvanceClock,
    /// `builtin::advance_clock_fixed(minutes)` (`ArgKind::None`).
    AdvanceClockFixed {
        /// Fixed logical minutes to advance.
        minutes: u64,
    },
}

/// Binding of an interned `required_effects` host effect ID to a built-in handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinEffectBinding {
    /// Interned host effect identifier.
    pub effect_id: Id,
    /// Built-in handler constructor specification.
    pub kind: BuiltinEffectKind,
}

/// Registers every [`BuiltinEffectBinding`] onto `reg` using canonical `vn-runtime` built-ins.
pub fn register_builtin_effects(bindings: &[BuiltinEffectBinding], reg: &mut HostRegistry) {
    for b in bindings {
        let effect_id = b.effect_id;
        match &b.kind {
            BuiltinEffectKind::GiveItem { item } => {
                let _ = reg.register(effect_id, builtin::give_item(*item));
            }
            BuiltinEffectKind::GiveItemFixed { item, qty } => {
                let _ = reg.register(effect_id, builtin::give_item_fixed(*item, *qty));
            }
            BuiltinEffectKind::RemoveItem { item } => {
                let _ = reg.register(effect_id, builtin::remove_item(*item));
            }
            BuiltinEffectKind::RemoveItemFixed { item, qty } => {
                let _ = reg.register(effect_id, builtin::remove_item_fixed(*item, *qty));
            }
            BuiltinEffectKind::AddCurrency { currency } => {
                let _ = reg.register(effect_id, builtin::add_currency(*currency));
            }
            BuiltinEffectKind::AddCurrencyFixed { currency, amount } => {
                let _ = reg.register(effect_id, builtin::add_currency_fixed(*currency, *amount));
            }
            BuiltinEffectKind::RemoveCurrency { currency } => {
                let _ = reg.register(effect_id, builtin::remove_currency(*currency));
            }
            BuiltinEffectKind::RemoveCurrencyFixed { currency, amount } => {
                let _ = reg.register(
                    effect_id,
                    builtin::remove_currency_fixed(*currency, *amount),
                );
            }
            BuiltinEffectKind::SetActorStat { actor, stat } => {
                let _ = reg.register(effect_id, builtin::set_actor_stat(*actor, *stat));
            }
            BuiltinEffectKind::SetActorStatFixed { actor, stat, value } => {
                let _ = reg.register(
                    effect_id,
                    builtin::set_actor_stat_fixed(*actor, *stat, *value),
                );
            }
            BuiltinEffectKind::AddActorStat { actor, stat } => {
                let _ = reg.register(effect_id, builtin::add_actor_stat(*actor, *stat));
            }
            BuiltinEffectKind::AddActorStatFixed { actor, stat, delta } => {
                let _ = reg.register(
                    effect_id,
                    builtin::add_actor_stat_fixed(*actor, *stat, *delta),
                );
            }
            BuiltinEffectKind::SetOutfit { actor } => {
                let _ = reg.register(effect_id, builtin::set_outfit(*actor));
            }
            BuiltinEffectKind::SetOutfitFixed { actor, outfit } => {
                let _ = reg.register(effect_id, builtin::set_outfit_fixed(*actor, *outfit));
            }
            BuiltinEffectKind::SetPose { actor } => {
                let _ = reg.register(effect_id, builtin::set_pose(*actor));
            }
            BuiltinEffectKind::SetPoseFixed { actor, pose } => {
                let _ = reg.register(effect_id, builtin::set_pose_fixed(*actor, *pose));
            }
            BuiltinEffectKind::SetActorLocation { actor } => {
                let _ = reg.register(effect_id, builtin::set_actor_location(*actor));
            }
            BuiltinEffectKind::SetActorLocationFixed { actor, location } => {
                let _ = reg.register(
                    effect_id,
                    builtin::set_actor_location_fixed(*actor, *location),
                );
            }
            BuiltinEffectKind::AdvanceQuest { quest } => {
                let _ = reg.register(effect_id, builtin::advance_quest(*quest));
            }
            BuiltinEffectKind::AdvanceQuestTo { quest, to_stage } => {
                let _ = reg.register(effect_id, builtin::advance_quest_to(*quest, *to_stage));
            }
            BuiltinEffectKind::Travel => {
                let _ = reg.register(effect_id, builtin::travel());
            }
            BuiltinEffectKind::TravelTo { to } => {
                let _ = reg.register(effect_id, builtin::travel_to(*to));
            }
            BuiltinEffectKind::RestockShop => {
                let _ = reg.register(effect_id, builtin::restock_shop());
            }
            BuiltinEffectKind::RestockShopFixed { shop } => {
                let _ = reg.register(effect_id, builtin::restock_shop_fixed(*shop));
            }
            BuiltinEffectKind::RollLoot => {
                let _ = reg.register(effect_id, builtin::roll_loot());
            }
            BuiltinEffectKind::RollLootFixed { table } => {
                let _ = reg.register(effect_id, builtin::roll_loot_fixed(*table));
            }
            BuiltinEffectKind::GrantBundle { grants } => {
                let _ = reg.register(effect_id, builtin::grant_bundle(grants.clone()));
            }
            BuiltinEffectKind::AdvanceClock => {
                let _ = reg.register(effect_id, builtin::advance_clock());
            }
            BuiltinEffectKind::AdvanceClockFixed { minutes } => {
                let _ = reg.register(effect_id, builtin::advance_clock_fixed(*minutes));
            }
        }
    }
}

/// Borrowed inputs required to encode a deterministic `.vnbundle`.
#[derive(Debug)]
pub struct BundleSpec<'a> {
    /// Stable game identifier.
    pub game_id: &'a str,
    /// Default locale tag (e.g. `"en"`, `"ar-EG"`).
    pub default_locale: &'a str,
    /// Canonical interner against which all IDs in the bundle were created.
    pub interner: &'a Interner,
    /// Authored story program source.
    pub program: &'a ProgramSource,
    /// Validated actor catalog.
    pub actors: &'a ActorCatalog,
    /// Validated world catalog.
    pub world: &'a WorldCatalog,
    /// Validated economy/sim catalog.
    pub sim: &'a SimCatalog,
    /// Achievement definitions.
    pub achievements: &'a [AchievementDef],
    /// Declared external variable IDs.
    pub external_vars: &'a [Id],
    /// Declared required host effect IDs.
    pub required_effects: &'a [Id],
    /// Built-in host effect bindings for `required_effects`.
    pub builtin_effects: &'a [BuiltinEffectBinding],
    /// Optional localization tables.
    pub i18n: Option<&'a Localizer>,
}

/// Decoded and validated `.vnbundle` ready to construct a [`vn_runtime::Engine`].
#[derive(Debug)]
pub struct LoadedBundle {
    /// Observed `.vnbundle` format version.
    pub format_version: u32,
    /// Verified FNV-1a 64-bit bundle checksum from the header.
    pub checksum: u64,
    /// Stable game identifier.
    pub game_id: String,
    /// Default locale tag.
    pub default_locale: String,
    /// Reconstructed [`Localizer`].
    pub i18n: Localizer,
    /// Reconstructed [`ProgramSource`] (enables lossless re-encoding).
    pub program_source: ProgramSource,
    /// Built-in host effect bindings decoded from the bundle.
    pub builtin_effects: Vec<BuiltinEffectBinding>,
    /// Ready-to-run [`ContentBundle`] for [`vn_runtime::Engine::new`].
    pub content: ContentBundle,
}

impl LoadedBundle {
    /// Consumes this loaded bundle and returns its [`ContentBundle`] with
    /// declared built-in host effects registered.
    #[must_use]
    pub fn into_content_bundle(mut self) -> ContentBundle {
        register_builtin_effects(&self.builtin_effects, &mut self.content.host_registry);
        self.content
    }

    /// Borrows a [`BundleSpec`] view suitable for deterministic re-encoding.
    #[must_use]
    pub fn as_spec(&self) -> BundleSpec<'_> {
        BundleSpec {
            game_id: &self.game_id,
            default_locale: &self.default_locale,
            interner: &self.content.interner,
            program: &self.program_source,
            actors: &self.content.actors,
            world: &self.content.world,
            sim: &self.content.sim,
            achievements: &self.content.achievements,
            external_vars: &self.content.external_vars,
            required_effects: &self.content.required_effects,
            builtin_effects: &self.builtin_effects,
            i18n: Some(&self.i18n),
        }
    }
}

/// Summary returned when writing a `.vnbundle` file to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleWriteSummary {
    /// Total byte length written.
    pub total_bytes: u64,
    /// Verified FNV-1a 64-bit checksum stored in the bundle header.
    pub checksum: u64,
}

/// Encodes `spec` into deterministic, versioned, checksummed `.vnbundle` bytes.
pub fn encode_bundle(spec: &BundleSpec<'_>) -> Result<Vec<u8>, BundleError> {
    let mut w = Writer::new();

    // 1. Metadata
    w.write_str(spec.game_id, "vnbundle.game_id")?;
    w.write_str(spec.default_locale, "vnbundle.default_locale")?;

    // 2. Interner
    w.write_len(spec.interner.len(), "vnbundle.interner")?;
    for entry in spec.interner.entries() {
        w.write_str(entry, "vnbundle.interner.entry")?;
    }

    // 3. Story program
    write_program(&mut w, spec.program, spec.interner)?;

    // 4. ActorCatalog
    write_actors(&mut w, spec.actors)?;

    // 5. WorldCatalog
    write_world(&mut w, spec.world, spec.interner)?;

    // 6. SimCatalog
    write_sim(&mut w, spec.sim, spec.interner)?;

    // 7. Achievements (canonicalized in ascending ID order)
    let mut sorted_ach: Vec<&AchievementDef> = spec.achievements.iter().collect();
    sorted_ach.sort_by_key(|a| a.id);
    w.write_len(sorted_ach.len(), "vnbundle.achievements")?;
    for ach in sorted_ach {
        w.write_id(ach.id, "vnbundle.achievement.id")?;
        w.write_id(ach.title_key, "vnbundle.achievement.title_key")?;
        write_expr(
            &mut w,
            &ach.condition,
            spec.interner,
            "vnbundle.achievement.cond",
        )?;
        w.write_len(ach.reward.len(), "vnbundle.achievement.reward")?;
        for grant in &ach.reward {
            write_grant(&mut w, grant)?;
        }
    }

    // 8. External vars (sorted & deduplicated)
    let ext_set: BTreeSet<Id> = spec.external_vars.iter().copied().collect();
    w.write_len(ext_set.len(), "vnbundle.external_vars")?;
    for id in ext_set {
        w.write_id(id, "vnbundle.external_vars.id")?;
    }

    // 9. Required effects (sorted & deduplicated)
    let req_set: BTreeSet<Id> = spec.required_effects.iter().copied().collect();
    w.write_len(req_set.len(), "vnbundle.required_effects")?;
    for id in req_set {
        w.write_id(id, "vnbundle.required_effects.id")?;
    }

    // 10. i18n Localizer catalogs
    write_i18n(&mut w, spec.i18n)?;

    // 11. Built-in host effect bindings (sorted & deduplicated by effect_id)
    write_builtin_effects(&mut w, spec.builtin_effects)?;

    let payload = w.into_bytes();
    let payload_len = u32::try_from(payload.len()).map_err(|_| BundleError::InvalidData {
        context: "vnbundle.payload_len",
        message: "payload exceeds u32::MAX bytes".to_string(),
    })?;

    let mut header_prefix = [0u8; 20];
    header_prefix[0..8].copy_from_slice(&BUNDLE_MAGIC);
    header_prefix[8..12].copy_from_slice(&BUNDLE_FORMAT_VERSION.to_le_bytes());
    header_prefix[12..16].copy_from_slice(&0u32.to_le_bytes());
    header_prefix[16..20].copy_from_slice(&payload_len.to_le_bytes());

    let mut hasher = Fnv1a64::new();
    hasher.update(&header_prefix);
    hasher.update(&payload);
    let checksum = hasher.finish();

    let mut out = Vec::with_capacity(BUNDLE_HEADER_LEN + payload.len());
    out.extend_from_slice(&header_prefix);
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Encodes `spec` and atomically writes the resulting `.vnbundle` file to `path`.
pub fn write_bundle_file(
    path: &Path,
    spec: &BundleSpec<'_>,
) -> Result<BundleWriteSummary, BundleError> {
    let bytes = encode_bundle(spec)?;
    write_atomic(path, &bytes)?;
    let c = &bytes[20..28];
    let checksum = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
    Ok(BundleWriteSummary {
        total_bytes: bytes.len() as u64,
        checksum,
    })
}

/// Decodes and validates `.vnbundle` bytes into a [`LoadedBundle`].
pub fn decode_bundle(bytes: &[u8]) -> Result<LoadedBundle, BundleError> {
    if bytes.len() < BUNDLE_HEADER_LEN {
        return Err(BundleError::Truncated {
            context: "vnbundle.header",
            expected: BUNDLE_HEADER_LEN,
            actual: bytes.len(),
        });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&bytes[0..8]);
    if magic != BUNDLE_MAGIC {
        return Err(BundleError::InvalidMagic {
            format: "vnbundle",
            expected: BUNDLE_MAGIC,
            found: magic,
        });
    }
    let version = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if version == 0 || version > BUNDLE_FORMAT_VERSION {
        return Err(BundleError::UnsupportedVersion {
            format: "vnbundle",
            found: version,
            max_supported: BUNDLE_FORMAT_VERSION,
        });
    }
    let flags = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    if flags != 0 {
        return Err(BundleError::InvalidData {
            context: "vnbundle.flags",
            message: format!("unsupported non-zero flags 0x{flags:08x}"),
        });
    }
    let payload_len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    let stored_checksum = u64::from_le_bytes([
        bytes[20], bytes[21], bytes[22], bytes[23], bytes[24], bytes[25], bytes[26], bytes[27],
    ]);

    let expected_total =
        BUNDLE_HEADER_LEN
            .checked_add(payload_len)
            .ok_or_else(|| BundleError::InvalidData {
                context: "vnbundle.payload_len",
                message: "payload length overflow".to_string(),
            })?;
    if bytes.len() < expected_total {
        return Err(BundleError::Truncated {
            context: "vnbundle.payload",
            expected: expected_total,
            actual: bytes.len(),
        });
    }
    if bytes.len() > expected_total {
        return Err(BundleError::TrailingBytes {
            format: "vnbundle",
            count: bytes.len() - expected_total,
        });
    }

    let payload = &bytes[BUNDLE_HEADER_LEN..expected_total];
    let mut hasher = Fnv1a64::new();
    hasher.update(&bytes[0..20]);
    hasher.update(payload);
    let computed_checksum = hasher.finish();
    if computed_checksum != stored_checksum {
        return Err(BundleError::ChecksumMismatch {
            context: "vnbundle".to_string(),
            expected: stored_checksum,
            actual: computed_checksum,
        });
    }

    let mut r = Reader::new(payload);

    // 1. Metadata
    let game_id = r.read_str(MAX_STR_LEN, "vnbundle.game_id")?;
    let default_locale = r.read_str(MAX_STR_LEN, "vnbundle.default_locale")?;

    // 2. Interner
    let interner_count = r.read_count(MAX_INTERNER_ENTRIES, 4, "vnbundle.interner")?;
    let mut entries = Vec::with_capacity(interner_count);
    for _ in 0..interner_count {
        entries.push(r.read_str(MAX_STR_LEN, "vnbundle.interner.entry")?);
    }
    let mut interner = Interner::from_entries(entries)?;

    // 3. Story program
    let program_source = read_program(&mut r, &mut interner)?;
    let program = program_source.build_program()?;

    // 4. ActorCatalog
    let actors = read_actors(&mut r)?;

    // 5. WorldCatalog
    let world = read_world(&mut r, &mut interner)?;

    // 6. SimCatalog
    let sim = read_sim(&mut r, &mut interner)?;

    // 7. Achievements
    let ach_count = r.read_count(MAX_SMALL_VEC, 12, "vnbundle.achievements")?;
    let mut achievements = Vec::with_capacity(ach_count);
    for _ in 0..ach_count {
        let id = r.read_id("vnbundle.achievement.id")?;
        let title_key = r.read_id("vnbundle.achievement.title_key")?;
        let condition = read_expr(&mut r, &mut interner, "vnbundle.achievement.cond")?;
        let reward_count = r.read_count(MAX_SMALL_VEC, 9, "vnbundle.achievement.reward")?;
        let mut reward = Vec::with_capacity(reward_count);
        for _ in 0..reward_count {
            reward.push(read_grant(&mut r)?);
        }
        achievements.push(AchievementDef {
            id,
            title_key,
            condition,
            reward,
        });
    }

    // 8. External vars
    let ext_count = r.read_count(MAX_SMALL_VEC, 4, "vnbundle.external_vars")?;
    let mut external_vars = Vec::with_capacity(ext_count);
    for _ in 0..ext_count {
        external_vars.push(r.read_id("vnbundle.external_vars.id")?);
    }

    // 9. Required effects
    let req_count = r.read_count(MAX_SMALL_VEC, 4, "vnbundle.required_effects")?;
    let mut required_effects = Vec::with_capacity(req_count);
    for _ in 0..req_count {
        required_effects.push(r.read_id("vnbundle.required_effects.id")?);
    }

    // 10. i18n
    let i18n = read_i18n(&mut r, &default_locale)?;

    // 11. Built-in host effect bindings (format v2+; empty for v1 bundles)
    let builtin_effects = if version >= 2 {
        read_builtin_effects(&mut r)?
    } else {
        Vec::new()
    };

    r.ensure_eof("vnbundle")?;

    let content = ContentBundle::builder(program, interner)
        .actors(actors)
        .world(world)
        .sim(sim)
        .achievements(achievements)
        .external_vars(external_vars)
        .required_effects(required_effects)
        .build();

    Ok(LoadedBundle {
        format_version: version,
        checksum: stored_checksum,
        game_id,
        default_locale,
        i18n,
        program_source,
        builtin_effects,
        content,
    })
}

/// Reads and decodes a `.vnbundle` file from disk into a [`LoadedBundle`].
pub fn read_bundle_file(path: &Path) -> Result<LoadedBundle, BundleError> {
    let bytes = std::fs::read(path).map_err(|source| BundleError::Io {
        path: Some(path.to_path_buf()),
        operation: "read_bundle",
        source,
    })?;
    decode_bundle(&bytes)
}

/// Decodes `.vnbundle` bytes directly into a [`ContentBundle`].
pub fn load_content_bundle(bytes: &[u8]) -> Result<ContentBundle, BundleError> {
    decode_bundle(bytes).map(LoadedBundle::into_content_bundle)
}

/// Reads and decodes a `.vnbundle` file directly into a [`ContentBundle`].
pub fn load_content_bundle_file(path: &Path) -> Result<ContentBundle, BundleError> {
    read_bundle_file(path).map(LoadedBundle::into_content_bundle)
}

// ---------------------------------------------------------------------------
// Section encoders / decoders
// ---------------------------------------------------------------------------

fn write_program(
    w: &mut Writer,
    program: &ProgramSource,
    interner: &Interner,
) -> Result<(), BundleError> {
    w.write_id(program.program_id, "vnbundle.program.id")?;
    w.write_opt_id(program.entry_label, "vnbundle.program.entry_label")?;

    let mut labels: Vec<&LabelDef> = program.labels.iter().collect();
    labels.sort_by_key(|l| l.label);
    w.write_len(labels.len(), "vnbundle.program.labels")?;
    for lbl in labels {
        w.write_id(lbl.label, "vnbundle.label.id")?;
        w.write_id(lbl.target, "vnbundle.label.target")?;
        w.write_len(lbl.params.len(), "vnbundle.label.params")?;
        for &p in &lbl.params {
            w.write_id(p, "vnbundle.label.param")?;
        }
    }

    w.write_len(program.nodes.len(), "vnbundle.program.nodes")?;
    for node in &program.nodes {
        w.write_id(node.id, "vnbundle.node.id")?;
        write_instruction(w, &node.instruction, interner)?;
    }
    Ok(())
}

fn read_program(r: &mut Reader<'_>, interner: &mut Interner) -> Result<ProgramSource, BundleError> {
    let program_id = r.read_id("vnbundle.program.id")?;
    let entry_label = r.read_opt_id("vnbundle.program.entry_label")?;

    let label_count = r.read_count(MAX_LABELS, 12, "vnbundle.program.labels")?;
    let mut labels = Vec::with_capacity(label_count);
    for _ in 0..label_count {
        let label = r.read_id("vnbundle.label.id")?;
        let target = r.read_id("vnbundle.label.target")?;
        let param_count = r.read_count(MAX_SMALL_VEC, 4, "vnbundle.label.params")?;
        let mut params = Vec::with_capacity(param_count);
        for _ in 0..param_count {
            params.push(r.read_id("vnbundle.label.param")?);
        }
        labels.push(LabelDef::with_params(label, target, params));
    }

    let node_count = r.read_count(MAX_NODES, 5, "vnbundle.program.nodes")?;
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        let id = r.read_id("vnbundle.node.id")?;
        let instruction = read_instruction(r, interner)?;
        nodes.push(Node::new(id, instruction));
    }

    Ok(ProgramSource {
        program_id,
        entry_label,
        labels,
        nodes,
    })
}

fn write_named_expr_map(
    w: &mut Writer,
    map: &BTreeMap<Id, vn_core::Expr>,
    interner: &Interner,
    context: &'static str,
) -> Result<(), BundleError> {
    w.write_len(map.len(), context)?;
    for (&k, expr) in map {
        w.write_id(k, context)?;
        write_expr(w, expr, interner, context)?;
    }
    Ok(())
}

fn read_named_expr_map(
    r: &mut Reader<'_>,
    interner: &mut Interner,
    context: &'static str,
) -> Result<BTreeMap<Id, vn_core::Expr>, BundleError> {
    let count = r.read_count(MAX_SMALL_VEC, 8, context)?;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let k = r.read_id(context)?;
        let expr = read_expr(r, interner, context)?;
        map.insert(k, expr);
    }
    Ok(map)
}

fn write_cue(w: &mut Writer, cue: &Cue) -> Result<(), BundleError> {
    match *cue {
        Cue::Background { asset } => {
            w.write_u8(0);
            w.write_id(asset, "vnbundle.cue.background")?;
        }
        Cue::Scene { asset } => {
            w.write_u8(1);
            w.write_id(asset, "vnbundle.cue.scene")?;
        }
        Cue::Show {
            actor,
            asset,
            layer,
            x,
            y,
        } => {
            w.write_u8(2);
            w.write_id(actor, "vnbundle.cue.show.actor")?;
            w.write_id(asset, "vnbundle.cue.show.asset")?;
            w.write_i32(layer);
            w.write_i32(x);
            w.write_i32(y);
        }
        Cue::Hide { actor } => {
            w.write_u8(3);
            w.write_id(actor, "vnbundle.cue.hide.actor")?;
        }
        Cue::HideAll => {
            w.write_u8(4);
        }
        Cue::Audio { channel, cue } => {
            w.write_u8(5);
            w.write_id(channel, "vnbundle.cue.audio.channel")?;
            w.write_id(cue, "vnbundle.cue.audio.cue")?;
        }
        Cue::StopAudio { channel } => {
            w.write_u8(6);
            w.write_id(channel, "vnbundle.cue.stop_audio.channel")?;
        }
        Cue::PushStage => w.write_u8(7),
        Cue::PopStage => w.write_u8(8),
    }
    Ok(())
}

fn read_cue(r: &mut Reader<'_>) -> Result<Cue, BundleError> {
    match r.read_u8("vnbundle.cue.tag")? {
        0 => Ok(Cue::Background {
            asset: r.read_id("vnbundle.cue.background")?,
        }),
        1 => Ok(Cue::Scene {
            asset: r.read_id("vnbundle.cue.scene")?,
        }),
        2 => Ok(Cue::Show {
            actor: r.read_id("vnbundle.cue.show.actor")?,
            asset: r.read_id("vnbundle.cue.show.asset")?,
            layer: r.read_i32("vnbundle.cue.show.layer")?,
            x: r.read_i32("vnbundle.cue.show.x")?,
            y: r.read_i32("vnbundle.cue.show.y")?,
        }),
        3 => Ok(Cue::Hide {
            actor: r.read_id("vnbundle.cue.hide.actor")?,
        }),
        4 => Ok(Cue::HideAll),
        5 => Ok(Cue::Audio {
            channel: r.read_id("vnbundle.cue.audio.channel")?,
            cue: r.read_id("vnbundle.cue.audio.cue")?,
        }),
        6 => Ok(Cue::StopAudio {
            channel: r.read_id("vnbundle.cue.stop_audio.channel")?,
        }),
        7 => Ok(Cue::PushStage),
        8 => Ok(Cue::PopStage),
        other => Err(BundleError::InvalidData {
            context: "vnbundle.cue.tag",
            message: format!("unknown cue tag {other}"),
        }),
    }
}

fn write_effect(w: &mut Writer, effect: &Effect, interner: &Interner) -> Result<(), BundleError> {
    match effect {
        Effect::Set { name, expr } => {
            w.write_u8(0);
            w.write_id(*name, "vnbundle.effect.set.name")?;
            write_expr(w, expr, interner, "vnbundle.effect.set.expr")?;
        }
        Effect::AddVar { name, delta } => {
            w.write_u8(1);
            w.write_id(*name, "vnbundle.effect.add_var.name")?;
            write_expr(w, delta, interner, "vnbundle.effect.add_var.delta")?;
        }
        Effect::Host { effect, args } => {
            w.write_u8(2);
            w.write_id(*effect, "vnbundle.effect.host.id")?;
            write_named_expr_map(w, args, interner, "vnbundle.effect.host.args")?;
        }
    }
    Ok(())
}

fn read_effect(r: &mut Reader<'_>, interner: &mut Interner) -> Result<Effect, BundleError> {
    match r.read_u8("vnbundle.effect.tag")? {
        0 => Ok(Effect::Set {
            name: r.read_id("vnbundle.effect.set.name")?,
            expr: read_expr(r, interner, "vnbundle.effect.set.expr")?,
        }),
        1 => Ok(Effect::AddVar {
            name: r.read_id("vnbundle.effect.add_var.name")?,
            delta: read_expr(r, interner, "vnbundle.effect.add_var.delta")?,
        }),
        2 => Ok(Effect::Host {
            effect: r.read_id("vnbundle.effect.host.id")?,
            args: read_named_expr_map(r, interner, "vnbundle.effect.host.args")?,
        }),
        other => Err(BundleError::InvalidData {
            context: "vnbundle.effect.tag",
            message: format!("unknown effect tag {other}"),
        }),
    }
}

fn write_instruction(
    w: &mut Writer,
    instr: &Instruction,
    interner: &Interner,
) -> Result<(), BundleError> {
    match instr {
        Instruction::Say {
            speaker,
            face,
            text,
            args,
            voice,
        } => {
            w.write_u8(0);
            w.write_opt_id(*speaker, "vnbundle.say.speaker")?;
            w.write_opt_id(*face, "vnbundle.say.face")?;
            w.write_id(*text, "vnbundle.say.text")?;
            write_named_expr_map(w, args, interner, "vnbundle.say.args")?;
            w.write_opt_id(*voice, "vnbundle.say.voice")?;
        }
        Instruction::Menu { text, options } => {
            w.write_u8(1);
            w.write_opt_id(*text, "vnbundle.menu.text")?;
            w.write_len(options.len(), "vnbundle.menu.options")?;
            for opt in options {
                w.write_id(opt.label, "vnbundle.menu.opt.label")?;
                write_opt_expr(
                    w,
                    opt.condition.as_ref(),
                    interner,
                    "vnbundle.menu.opt.cond",
                )?;
                w.write_len(opt.effects.len(), "vnbundle.menu.opt.effects")?;
                for eff in &opt.effects {
                    write_effect(w, eff, interner)?;
                }
                w.write_opt_id(opt.target, "vnbundle.menu.opt.target")?;
            }
        }
        Instruction::Screen { screen } => {
            w.write_u8(2);
            w.write_id(*screen, "vnbundle.screen.id")?;
        }
        Instruction::StartMinigame { minigame, params } => {
            w.write_u8(3);
            w.write_id(*minigame, "vnbundle.minigame.id")?;
            write_named_expr_map(w, params, interner, "vnbundle.minigame.params")?;
        }
        Instruction::End => w.write_u8(4),
        Instruction::Jump { target } => {
            w.write_u8(5);
            w.write_id(*target, "vnbundle.jump.target")?;
        }
        Instruction::JumpIf { condition, target } => {
            w.write_u8(6);
            write_expr(w, condition, interner, "vnbundle.jump_if.cond")?;
            w.write_id(*target, "vnbundle.jump_if.target")?;
        }
        Instruction::Switch {
            expr,
            cases,
            default,
        } => {
            w.write_u8(7);
            write_expr(w, expr, interner, "vnbundle.switch.expr")?;
            w.write_len(cases.len(), "vnbundle.switch.cases")?;
            for c in cases {
                write_expr(w, &c.value, interner, "vnbundle.switch.case.value")?;
                w.write_id(c.target, "vnbundle.switch.case.target")?;
            }
            w.write_opt_id(*default, "vnbundle.switch.default")?;
        }
        Instruction::Call {
            target,
            args,
            preserve_stage,
        } => {
            w.write_u8(8);
            w.write_id(*target, "vnbundle.call.target")?;
            w.write_len(args.len(), "vnbundle.call.args")?;
            for a in args {
                write_expr(w, a, interner, "vnbundle.call.arg")?;
            }
            w.write_bool(*preserve_stage);
        }
        Instruction::Return => w.write_u8(9),
        Instruction::Set { name, expr } => {
            w.write_u8(10);
            w.write_id(*name, "vnbundle.set.name")?;
            write_expr(w, expr, interner, "vnbundle.set.expr")?;
        }
        Instruction::Let { name, expr } => {
            w.write_u8(11);
            w.write_id(*name, "vnbundle.let.name")?;
            write_expr(w, expr, interner, "vnbundle.let.expr")?;
        }
        Instruction::AddVar { name, delta } => {
            w.write_u8(12);
            w.write_id(*name, "vnbundle.add_var.name")?;
            write_expr(w, delta, interner, "vnbundle.add_var.delta")?;
        }
        Instruction::Cue(cue) => {
            w.write_u8(13);
            write_cue(w, cue)?;
        }
        Instruction::Host { effect, args } => {
            w.write_u8(14);
            w.write_id(*effect, "vnbundle.host.effect")?;
            write_named_expr_map(w, args, interner, "vnbundle.host.args")?;
        }
    }
    Ok(())
}

fn read_instruction(
    r: &mut Reader<'_>,
    interner: &mut Interner,
) -> Result<Instruction, BundleError> {
    match r.read_u8("vnbundle.instr.tag")? {
        0 => Ok(Instruction::Say {
            speaker: r.read_opt_id("vnbundle.say.speaker")?,
            face: r.read_opt_id("vnbundle.say.face")?,
            text: r.read_id("vnbundle.say.text")?,
            args: read_named_expr_map(r, interner, "vnbundle.say.args")?,
            voice: r.read_opt_id("vnbundle.say.voice")?,
        }),
        1 => {
            let text = r.read_opt_id("vnbundle.menu.text")?;
            let opt_count = r.read_count(MAX_SMALL_VEC, 13, "vnbundle.menu.options")?;
            let mut options = Vec::with_capacity(opt_count);
            for _ in 0..opt_count {
                let label = r.read_id("vnbundle.menu.opt.label")?;
                let condition = read_opt_expr(r, interner, "vnbundle.menu.opt.cond")?;
                let eff_count = r.read_count(MAX_SMALL_VEC, 5, "vnbundle.menu.opt.effects")?;
                let mut effects = Vec::with_capacity(eff_count);
                for _ in 0..eff_count {
                    effects.push(read_effect(r, interner)?);
                }
                let target = r.read_opt_id("vnbundle.menu.opt.target")?;
                options.push(MenuOption {
                    label,
                    condition,
                    effects,
                    target,
                });
            }
            Ok(Instruction::Menu { text, options })
        }
        2 => Ok(Instruction::Screen {
            screen: r.read_id("vnbundle.screen.id")?,
        }),
        3 => Ok(Instruction::StartMinigame {
            minigame: r.read_id("vnbundle.minigame.id")?,
            params: read_named_expr_map(r, interner, "vnbundle.minigame.params")?,
        }),
        4 => Ok(Instruction::End),
        5 => Ok(Instruction::Jump {
            target: r.read_id("vnbundle.jump.target")?,
        }),
        6 => Ok(Instruction::JumpIf {
            condition: read_expr(r, interner, "vnbundle.jump_if.cond")?,
            target: r.read_id("vnbundle.jump_if.target")?,
        }),
        7 => {
            let expr = read_expr(r, interner, "vnbundle.switch.expr")?;
            let case_count = r.read_count(MAX_SMALL_VEC, 8, "vnbundle.switch.cases")?;
            let mut cases = Vec::with_capacity(case_count);
            for _ in 0..case_count {
                let value = read_expr(r, interner, "vnbundle.switch.case.value")?;
                let target = r.read_id("vnbundle.switch.case.target")?;
                cases.push(SwitchCase { value, target });
            }
            let default = r.read_opt_id("vnbundle.switch.default")?;
            Ok(Instruction::Switch {
                expr,
                cases,
                default,
            })
        }
        8 => {
            let target = r.read_id("vnbundle.call.target")?;
            let arg_count = r.read_count(MAX_SMALL_VEC, 4, "vnbundle.call.args")?;
            let mut args = Vec::with_capacity(arg_count);
            for _ in 0..arg_count {
                args.push(read_expr(r, interner, "vnbundle.call.arg")?);
            }
            let preserve_stage = r.read_bool("vnbundle.call.preserve_stage")?;
            Ok(Instruction::Call {
                target,
                args,
                preserve_stage,
            })
        }
        9 => Ok(Instruction::Return),
        10 => Ok(Instruction::Set {
            name: r.read_id("vnbundle.set.name")?,
            expr: read_expr(r, interner, "vnbundle.set.expr")?,
        }),
        11 => Ok(Instruction::Let {
            name: r.read_id("vnbundle.let.name")?,
            expr: read_expr(r, interner, "vnbundle.let.expr")?,
        }),
        12 => Ok(Instruction::AddVar {
            name: r.read_id("vnbundle.add_var.name")?,
            delta: read_expr(r, interner, "vnbundle.add_var.delta")?,
        }),
        13 => Ok(Instruction::Cue(read_cue(r)?)),
        14 => Ok(Instruction::Host {
            effect: r.read_id("vnbundle.host.effect")?,
            args: read_named_expr_map(r, interner, "vnbundle.host.args")?,
        }),
        other => Err(BundleError::InvalidData {
            context: "vnbundle.instr.tag",
            message: format!("unknown instruction tag {other}"),
        }),
    }
}

fn write_actors(w: &mut Writer, actors: &ActorCatalog) -> Result<(), BundleError> {
    w.write_len(actors.len(), "vnbundle.actors")?;
    for a in actors.actors() {
        w.write_id(a.id, "vnbundle.actor.id")?;
        w.write_id(a.name_key, "vnbundle.actor.name_key")?;
        w.write_id(a.outfit_var, "vnbundle.actor.outfit_var")?;
        w.write_id(a.pose_var, "vnbundle.actor.pose_var")?;
        w.write_opt_id(a.location_var, "vnbundle.actor.location_var")?;
        w.write_id(a.default_outfit, "vnbundle.actor.default_outfit")?;
        w.write_id(a.default_pose, "vnbundle.actor.default_pose")?;
        w.write_opt_id(a.default_location, "vnbundle.actor.default_location")?;

        w.write_len(a.outfits.len(), "vnbundle.actor.outfits")?;
        for o in &a.outfits {
            w.write_id(o.id, "vnbundle.outfit.id")?;
            w.write_len(o.layers.len(), "vnbundle.outfit.layers")?;
            for l in &o.layers {
                w.write_id(l.slot, "vnbundle.layer.slot")?;
                w.write_id(l.asset, "vnbundle.layer.asset")?;
                w.write_i32(l.z);
            }
        }

        w.write_len(a.poses.len(), "vnbundle.actor.poses")?;
        for p in &a.poses {
            w.write_id(p.id, "vnbundle.pose.id")?;
            w.write_id(p.asset, "vnbundle.pose.asset")?;
        }

        w.write_len(a.stats.len(), "vnbundle.actor.stats")?;
        for s in &a.stats {
            w.write_id(s.id, "vnbundle.stat.id")?;
            w.write_id(s.var, "vnbundle.stat.var")?;
            w.write_i64(s.min);
            w.write_i64(s.max);
            w.write_i64(s.default);
        }
    }
    Ok(())
}

fn read_actors(r: &mut Reader<'_>) -> Result<ActorCatalog, BundleError> {
    let count = r.read_count(vn_actor::MAX_ACTORS, 44, "vnbundle.actors")?;
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        let id = r.read_id("vnbundle.actor.id")?;
        let name_key = r.read_id("vnbundle.actor.name_key")?;
        let outfit_var = r.read_id("vnbundle.actor.outfit_var")?;
        let pose_var = r.read_id("vnbundle.actor.pose_var")?;
        let location_var = r.read_opt_id("vnbundle.actor.location_var")?;
        let default_outfit = r.read_id("vnbundle.actor.default_outfit")?;
        let default_pose = r.read_id("vnbundle.actor.default_pose")?;
        let default_location = r.read_opt_id("vnbundle.actor.default_location")?;

        let outfit_count = r.read_count(vn_actor::MAX_OUTFITS_PER_ACTOR, 8, "vnbundle.outfits")?;
        let mut outfits = Vec::with_capacity(outfit_count);
        for _ in 0..outfit_count {
            let oid = r.read_id("vnbundle.outfit.id")?;
            let layer_count =
                r.read_count(vn_actor::MAX_LAYERS_PER_OUTFIT, 12, "vnbundle.layers")?;
            let mut layers = Vec::with_capacity(layer_count);
            for _ in 0..layer_count {
                layers.push(LayerDef {
                    slot: r.read_id("vnbundle.layer.slot")?,
                    asset: r.read_id("vnbundle.layer.asset")?,
                    z: r.read_i32("vnbundle.layer.z")?,
                });
            }
            outfits.push(OutfitDef { id: oid, layers });
        }

        let pose_count = r.read_count(vn_actor::MAX_POSES_PER_ACTOR, 8, "vnbundle.poses")?;
        let mut poses = Vec::with_capacity(pose_count);
        for _ in 0..pose_count {
            poses.push(PoseDef {
                id: r.read_id("vnbundle.pose.id")?,
                asset: r.read_id("vnbundle.pose.asset")?,
            });
        }

        let stat_count = r.read_count(vn_actor::MAX_STATS_PER_ACTOR, 32, "vnbundle.stats")?;
        let mut stats = Vec::with_capacity(stat_count);
        for _ in 0..stat_count {
            stats.push(StatDef {
                id: r.read_id("vnbundle.stat.id")?,
                var: r.read_id("vnbundle.stat.var")?,
                min: r.read_i64("vnbundle.stat.min")?,
                max: r.read_i64("vnbundle.stat.max")?,
                default: r.read_i64("vnbundle.stat.default")?,
            });
        }

        list.push(ActorDef {
            id,
            name_key,
            outfit_var,
            pose_var,
            location_var,
            default_outfit,
            default_pose,
            default_location,
            outfits,
            poses,
            stats,
        });
    }
    Ok(ActorCatalog::new(list)?)
}

fn write_world(
    w: &mut Writer,
    world: &WorldCatalog,
    interner: &Interner,
) -> Result<(), BundleError> {
    w.write_opt_id(world.location_var(), "vnbundle.world.location_var")?;
    w.write_opt_id(world.default_location(), "vnbundle.world.default_location")?;

    w.write_len(world.location_count(), "vnbundle.world.locations")?;
    for loc in world.locations() {
        w.write_id(loc.id, "vnbundle.loc.id")?;
        w.write_id(loc.name_key, "vnbundle.loc.name_key")?;
        w.write_opt_id(loc.background_asset, "vnbundle.loc.bg")?;
        w.write_len(loc.exits.len(), "vnbundle.loc.exits")?;
        for ex in &loc.exits {
            w.write_id(ex.to, "vnbundle.exit.to")?;
            w.write_u32(ex.minutes);
            write_opt_expr(w, ex.condition.as_ref(), interner, "vnbundle.exit.cond")?;
        }
    }

    w.write_len(world.schedules().len(), "vnbundle.world.schedules")?;
    for s in world.schedules() {
        w.write_id(s.actor, "vnbundle.sched.actor")?;
        w.write_id(s.location, "vnbundle.sched.location")?;
        w.write_u16(s.start_minute);
        w.write_u16(s.end_minute);
        w.write_u8(s.days.bits());
    }

    w.write_len(world.quest_count(), "vnbundle.world.quests")?;
    for q in world.quests() {
        w.write_id(q.id, "vnbundle.quest.id")?;
        w.write_id(q.title_key, "vnbundle.quest.title_key")?;
        w.write_id(q.stage_var, "vnbundle.quest.stage_var")?;
        w.write_id(q.entry_stage, "vnbundle.quest.entry_stage")?;
        w.write_len(q.stages.len(), "vnbundle.quest.stages")?;
        for st in &q.stages {
            w.write_id(st.id, "vnbundle.stage.id")?;
            w.write_id(st.title_key, "vnbundle.stage.title_key")?;
            w.write_opt_id(st.objective_key, "vnbundle.stage.objective_key")?;
            w.write_len(st.next.len(), "vnbundle.stage.next")?;
            for &nx in &st.next {
                w.write_id(nx, "vnbundle.stage.next.id")?;
            }
        }
    }

    w.write_len(world.trigger_count(), "vnbundle.world.triggers")?;
    for t in world.triggers() {
        w.write_id(t.id, "vnbundle.trigger.id")?;
        write_expr(w, &t.condition, interner, "vnbundle.trigger.cond")?;
        w.write_bool(t.once);
        w.write_opt_id(t.fired_var, "vnbundle.trigger.fired_var")?;
        w.write_u32(t.cooldown_minutes);
        w.write_opt_id(t.last_fired_var, "vnbundle.trigger.last_fired_var")?;
        w.write_id(t.command, "vnbundle.trigger.command")?;
    }

    let clues: Vec<&ClueDef> = world.clues().collect();
    w.write_len(clues.len(), "vnbundle.world.clues")?;
    for c in clues {
        w.write_id(c.id, "vnbundle.clue.id")?;
        w.write_id(c.title_key, "vnbundle.clue.title_key")?;
        w.write_id(c.body_key, "vnbundle.clue.body_key")?;
        w.write_len(c.tags.len(), "vnbundle.clue.tags")?;
        for &tag in &c.tags {
            w.write_id(tag, "vnbundle.clue.tag")?;
        }
    }

    Ok(())
}

fn read_world(r: &mut Reader<'_>, interner: &mut Interner) -> Result<WorldCatalog, BundleError> {
    let location_var = r.read_opt_id("vnbundle.world.location_var")?;
    let default_location = r.read_opt_id("vnbundle.world.default_location")?;

    let loc_count = r.read_count(vn_world::MAX_LOCATIONS, 16, "vnbundle.world.locations")?;
    let mut locations = Vec::with_capacity(loc_count);
    for _ in 0..loc_count {
        let id = r.read_id("vnbundle.loc.id")?;
        let name_key = r.read_id("vnbundle.loc.name_key")?;
        let background_asset = r.read_opt_id("vnbundle.loc.bg")?;
        let exit_count = r.read_count(vn_world::MAX_EXITS_PER_LOCATION, 9, "vnbundle.loc.exits")?;
        let mut exits = Vec::with_capacity(exit_count);
        for _ in 0..exit_count {
            exits.push(ExitDef {
                to: r.read_id("vnbundle.exit.to")?,
                minutes: r.read_u32("vnbundle.exit.minutes")?,
                condition: read_opt_expr(r, interner, "vnbundle.exit.cond")?,
            });
        }
        locations.push(LocationDef {
            id,
            name_key,
            background_asset,
            exits,
        });
    }

    let sched_count = r.read_count(
        vn_world::MAX_SCHEDULE_ENTRIES,
        13,
        "vnbundle.world.schedules",
    )?;
    let mut schedules = Vec::with_capacity(sched_count);
    for _ in 0..sched_count {
        let actor = r.read_id("vnbundle.sched.actor")?;
        let location = r.read_id("vnbundle.sched.location")?;
        let start_minute = r.read_u16("vnbundle.sched.start_minute")?;
        let end_minute = r.read_u16("vnbundle.sched.end_minute")?;
        let bits = r.read_u8("vnbundle.sched.days")?;
        let days = DayMask::from_bits(bits).ok_or_else(|| BundleError::InvalidData {
            context: "vnbundle.sched.days",
            message: format!("invalid DayMask bits 0x{bits:02x}"),
        })?;
        schedules.push(ScheduleEntry {
            actor,
            location,
            start_minute,
            end_minute,
            days,
        });
    }

    let quest_count = r.read_count(vn_world::MAX_QUESTS, 20, "vnbundle.world.quests")?;
    let mut quests = Vec::with_capacity(quest_count);
    for _ in 0..quest_count {
        let id = r.read_id("vnbundle.quest.id")?;
        let title_key = r.read_id("vnbundle.quest.title_key")?;
        let stage_var = r.read_id("vnbundle.quest.stage_var")?;
        let entry_stage = r.read_id("vnbundle.quest.entry_stage")?;
        let stage_count =
            r.read_count(vn_world::MAX_STAGES_PER_QUEST, 16, "vnbundle.quest.stages")?;
        let mut stages = Vec::with_capacity(stage_count);
        for _ in 0..stage_count {
            let sid = r.read_id("vnbundle.stage.id")?;
            let stitle = r.read_id("vnbundle.stage.title_key")?;
            let objective_key = r.read_opt_id("vnbundle.stage.objective_key")?;
            let next_count =
                r.read_count(vn_world::MAX_STAGES_PER_QUEST, 4, "vnbundle.stage.next")?;
            let mut next = Vec::with_capacity(next_count);
            for _ in 0..next_count {
                next.push(r.read_id("vnbundle.stage.next.id")?);
            }
            stages.push(QuestStage {
                id: sid,
                title_key: stitle,
                objective_key,
                next,
            });
        }
        quests.push(QuestDef {
            id,
            title_key,
            stage_var,
            entry_stage,
            stages,
        });
    }

    let trig_count = r.read_count(vn_world::MAX_TRIGGERS, 21, "vnbundle.world.triggers")?;
    let mut triggers = Vec::with_capacity(trig_count);
    for _ in 0..trig_count {
        triggers.push(TriggerDef {
            id: r.read_id("vnbundle.trigger.id")?,
            condition: read_expr(r, interner, "vnbundle.trigger.cond")?,
            once: r.read_bool("vnbundle.trigger.once")?,
            fired_var: r.read_opt_id("vnbundle.trigger.fired_var")?,
            cooldown_minutes: r.read_u32("vnbundle.trigger.cooldown")?,
            last_fired_var: r.read_opt_id("vnbundle.trigger.last_fired_var")?,
            command: r.read_id("vnbundle.trigger.command")?,
        });
    }

    let clue_count = r.read_count(vn_world::MAX_CLUES, 16, "vnbundle.world.clues")?;
    let mut clues = Vec::with_capacity(clue_count);
    for _ in 0..clue_count {
        let id = r.read_id("vnbundle.clue.id")?;
        let title_key = r.read_id("vnbundle.clue.title_key")?;
        let body_key = r.read_id("vnbundle.clue.body_key")?;
        let tag_count = r.read_count(vn_world::MAX_TAGS_PER_CLUE, 4, "vnbundle.clue.tags")?;
        let mut tags = Vec::with_capacity(tag_count);
        for _ in 0..tag_count {
            tags.push(r.read_id("vnbundle.clue.tag")?);
        }
        clues.push(ClueDef {
            id,
            title_key,
            body_key,
            tags,
        });
    }

    Ok(WorldCatalog::from_parts_with_clues(
        location_var,
        default_location,
        locations,
        schedules,
        quests,
        triggers,
        clues,
    )?)
}

fn write_sim(w: &mut Writer, sim: &SimCatalog, interner: &Interner) -> Result<(), BundleError> {
    w.write_len(sim.currency_count(), "vnbundle.sim.currencies")?;
    for c in sim.currencies() {
        w.write_id(c.id, "vnbundle.currency.id")?;
        w.write_id(c.name_key, "vnbundle.currency.name_key")?;
        w.write_id(c.balance_var, "vnbundle.currency.balance_var")?;
        w.write_i64(c.default_balance);
        w.write_i64(c.max_balance);
    }

    w.write_len(sim.item_count(), "vnbundle.sim.items")?;
    for it in sim.items() {
        w.write_id(it.id, "vnbundle.item.id")?;
        w.write_id(it.name_key, "vnbundle.item.name_key")?;
        w.write_opt_id(it.description_key, "vnbundle.item.desc")?;
        w.write_opt_id(it.icon_asset, "vnbundle.item.icon")?;
        w.write_id(it.count_var, "vnbundle.item.count_var")?;
        w.write_u32(it.default_count);
        w.write_u32(it.max_stack);
        match it.base_price {
            None => w.write_bool(false),
            Some(p) => {
                w.write_bool(true);
                w.write_i64(p);
            }
        }
        w.write_u32(it.sell_permille);
    }

    w.write_len(sim.shop_count(), "vnbundle.sim.shops")?;
    for sh in sim.shops() {
        w.write_id(sh.id, "vnbundle.shop.id")?;
        w.write_id(sh.name_key, "vnbundle.shop.name_key")?;
        w.write_id(sh.currency, "vnbundle.shop.currency")?;
        w.write_len(sh.entries.len(), "vnbundle.shop.entries")?;
        for e in &sh.entries {
            w.write_id(e.item, "vnbundle.shop.entry.item")?;
            match e.price_override {
                None => w.write_bool(false),
                Some(p) => {
                    w.write_bool(true);
                    w.write_i64(p);
                }
            }
            match e.stock {
                Stock::Unlimited => w.write_u8(0),
                Stock::Limited {
                    stock_var,
                    default_stock,
                    max_stock,
                } => {
                    w.write_u8(1);
                    w.write_id(stock_var, "vnbundle.shop.stock_var")?;
                    w.write_u32(default_stock);
                    w.write_u32(max_stock);
                }
            }
            write_opt_expr(w, e.condition.as_ref(), interner, "vnbundle.shop.cond")?;
        }
    }

    w.write_len(sim.loot_table_count(), "vnbundle.sim.loot_tables")?;
    for lt in sim.loot_tables() {
        w.write_id(lt.id, "vnbundle.loot.id")?;
        w.write_len(lt.entries.len(), "vnbundle.loot.entries")?;
        for e in &lt.entries {
            match e.reward {
                LootReward::Item {
                    item,
                    min_qty,
                    max_qty,
                } => {
                    w.write_u8(0);
                    w.write_id(item, "vnbundle.loot.item")?;
                    w.write_u32(min_qty);
                    w.write_u32(max_qty);
                }
                LootReward::Currency {
                    currency,
                    min_qty,
                    max_qty,
                } => {
                    w.write_u8(1);
                    w.write_id(currency, "vnbundle.loot.currency")?;
                    w.write_i64(min_qty);
                    w.write_i64(max_qty);
                }
            }
            w.write_u32(e.weight);
        }
    }

    w.write_len(sim.recipe_count(), "vnbundle.sim.recipes")?;
    for rec in sim.recipes() {
        w.write_id(rec.id, "vnbundle.recipe.id")?;
        w.write_len(rec.inputs.len(), "vnbundle.recipe.inputs")?;
        for ri in &rec.inputs {
            w.write_id(ri.item, "vnbundle.recipe.in.item")?;
            w.write_u32(ri.qty);
        }
        w.write_len(rec.currency_costs.len(), "vnbundle.recipe.costs")?;
        for cc in &rec.currency_costs {
            w.write_id(cc.currency, "vnbundle.recipe.cost.currency")?;
            w.write_i64(cc.amount);
        }
        w.write_len(rec.outputs.len(), "vnbundle.recipe.outputs")?;
        for ro in &rec.outputs {
            w.write_id(ro.item, "vnbundle.recipe.out.item")?;
            w.write_u32(ro.qty);
        }
        w.write_u32(rec.time_cost);
        write_opt_expr(w, rec.condition.as_ref(), interner, "vnbundle.recipe.cond")?;
    }

    Ok(())
}

fn read_sim(r: &mut Reader<'_>, interner: &mut Interner) -> Result<SimCatalog, BundleError> {
    let mut builder = SimCatalogBuilder::new();

    let cur_count = r.read_count(vn_sim::MAX_CURRENCIES, 28, "vnbundle.sim.currencies")?;
    for _ in 0..cur_count {
        builder.push_currency(CurrencyDef {
            id: r.read_id("vnbundle.currency.id")?,
            name_key: r.read_id("vnbundle.currency.name_key")?,
            balance_var: r.read_id("vnbundle.currency.balance_var")?,
            default_balance: r.read_i64("vnbundle.currency.default_balance")?,
            max_balance: r.read_i64("vnbundle.currency.max_balance")?,
        });
    }

    let item_count = r.read_count(vn_sim::MAX_ITEMS, 33, "vnbundle.sim.items")?;
    for _ in 0..item_count {
        let id = r.read_id("vnbundle.item.id")?;
        let name_key = r.read_id("vnbundle.item.name_key")?;
        let description_key = r.read_opt_id("vnbundle.item.desc")?;
        let icon_asset = r.read_opt_id("vnbundle.item.icon")?;
        let count_var = r.read_id("vnbundle.item.count_var")?;
        let default_count = r.read_u32("vnbundle.item.default_count")?;
        let max_stack = r.read_u32("vnbundle.item.max_stack")?;
        let base_price = if r.read_bool("vnbundle.item.has_base_price")? {
            Some(r.read_i64("vnbundle.item.base_price")?)
        } else {
            None
        };
        let sell_permille = r.read_u32("vnbundle.item.sell_permille")?;
        builder.push_item(ItemDef {
            id,
            name_key,
            description_key,
            icon_asset,
            count_var,
            default_count,
            max_stack,
            base_price,
            sell_permille,
        });
    }

    let shop_count = r.read_count(vn_sim::MAX_SHOPS, 16, "vnbundle.sim.shops")?;
    for _ in 0..shop_count {
        let id = r.read_id("vnbundle.shop.id")?;
        let name_key = r.read_id("vnbundle.shop.name_key")?;
        let currency = r.read_id("vnbundle.shop.currency")?;
        let entry_count = r.read_count(vn_sim::MAX_ENTRIES_PER_SHOP, 7, "vnbundle.shop.entries")?;
        let mut entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let item = r.read_id("vnbundle.shop.entry.item")?;
            let price_override = if r.read_bool("vnbundle.shop.has_price_override")? {
                Some(r.read_i64("vnbundle.shop.price_override")?)
            } else {
                None
            };
            let stock = match r.read_u8("vnbundle.shop.stock.tag")? {
                0 => Stock::Unlimited,
                1 => Stock::Limited {
                    stock_var: r.read_id("vnbundle.shop.stock_var")?,
                    default_stock: r.read_u32("vnbundle.shop.default_stock")?,
                    max_stock: r.read_u32("vnbundle.shop.max_stock")?,
                },
                other => {
                    return Err(BundleError::InvalidData {
                        context: "vnbundle.shop.stock.tag",
                        message: format!("unknown stock tag {other}"),
                    });
                }
            };
            let condition = read_opt_expr(r, interner, "vnbundle.shop.cond")?;
            entries.push(ShopEntry {
                item,
                price_override,
                stock,
                condition,
            });
        }
        builder.push_shop(ShopDef {
            id,
            name_key,
            currency,
            entries,
        });
    }

    let loot_count = r.read_count(vn_sim::MAX_LOOT_TABLES, 8, "vnbundle.sim.loot_tables")?;
    for _ in 0..loot_count {
        let id = r.read_id("vnbundle.loot.id")?;
        let entry_count = r.read_count(
            vn_sim::MAX_ENTRIES_PER_LOOT_TABLE,
            17,
            "vnbundle.loot.entries",
        )?;
        let mut entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let reward = match r.read_u8("vnbundle.loot.reward.tag")? {
                0 => LootReward::Item {
                    item: r.read_id("vnbundle.loot.item")?,
                    min_qty: r.read_u32("vnbundle.loot.min_qty")?,
                    max_qty: r.read_u32("vnbundle.loot.max_qty")?,
                },
                1 => LootReward::Currency {
                    currency: r.read_id("vnbundle.loot.currency")?,
                    min_qty: r.read_i64("vnbundle.loot.min_qty")?,
                    max_qty: r.read_i64("vnbundle.loot.max_qty")?,
                },
                other => {
                    return Err(BundleError::InvalidData {
                        context: "vnbundle.loot.reward.tag",
                        message: format!("unknown loot reward tag {other}"),
                    });
                }
            };
            let weight = r.read_u32("vnbundle.loot.weight")?;
            entries.push(LootEntry { reward, weight });
        }
        builder.push_loot_table(LootTableDef { id, entries });
    }

    let recipe_count = r.read_count(vn_sim::MAX_RECIPES, 21, "vnbundle.sim.recipes")?;
    for _ in 0..recipe_count {
        let id = r.read_id("vnbundle.recipe.id")?;
        let in_count = r.read_count(vn_sim::MAX_RECIPE_INPUTS, 8, "vnbundle.recipe.inputs")?;
        let mut inputs = Vec::with_capacity(in_count);
        for _ in 0..in_count {
            inputs.push(RecipeItem {
                item: r.read_id("vnbundle.recipe.in.item")?,
                qty: r.read_u32("vnbundle.recipe.in.qty")?,
            });
        }
        let cost_count = r.read_count(
            vn_sim::MAX_RECIPE_CURRENCY_COSTS,
            12,
            "vnbundle.recipe.costs",
        )?;
        let mut currency_costs = Vec::with_capacity(cost_count);
        for _ in 0..cost_count {
            currency_costs.push(RecipeCurrencyCost {
                currency: r.read_id("vnbundle.recipe.cost.currency")?,
                amount: r.read_i64("vnbundle.recipe.cost.amount")?,
            });
        }
        let out_count = r.read_count(vn_sim::MAX_RECIPE_OUTPUTS, 8, "vnbundle.recipe.outputs")?;
        let mut outputs = Vec::with_capacity(out_count);
        for _ in 0..out_count {
            outputs.push(RecipeItem {
                item: r.read_id("vnbundle.recipe.out.item")?,
                qty: r.read_u32("vnbundle.recipe.out.qty")?,
            });
        }
        let time_cost = r.read_u32("vnbundle.recipe.time_cost")?;
        let condition = read_opt_expr(r, interner, "vnbundle.recipe.cond")?;
        builder.push_recipe(RecipeDef {
            id,
            inputs,
            currency_costs,
            outputs,
            time_cost,
            condition,
        });
    }

    Ok(builder.build()?)
}

fn write_grant(w: &mut Writer, grant: &Grant) -> Result<(), BundleError> {
    match *grant {
        Grant::Currency { currency, amount } => {
            w.write_u8(0);
            w.write_id(currency, "vnbundle.grant.currency")?;
            w.write_i64(amount);
        }
        Grant::Item { item, qty } => {
            w.write_u8(1);
            w.write_id(item, "vnbundle.grant.item")?;
            w.write_u32(qty);
        }
    }
    Ok(())
}

fn read_grant(r: &mut Reader<'_>) -> Result<Grant, BundleError> {
    match r.read_u8("vnbundle.grant.tag")? {
        0 => Ok(Grant::Currency {
            currency: r.read_id("vnbundle.grant.currency")?,
            amount: r.read_i64("vnbundle.grant.amount")?,
        }),
        1 => Ok(Grant::Item {
            item: r.read_id("vnbundle.grant.item")?,
            qty: r.read_u32("vnbundle.grant.qty")?,
        }),
        other => Err(BundleError::InvalidData {
            context: "vnbundle.grant.tag",
            message: format!("unknown grant tag {other}"),
        }),
    }
}

fn write_i18n(w: &mut Writer, i18n: Option<&Localizer>) -> Result<(), BundleError> {
    let Some(loc) = i18n else {
        w.write_u32(0);
        return Ok(());
    };
    let catalogs = loc.catalogs();
    w.write_len(catalogs.len(), "vnbundle.i18n.locales")?;
    for (locale, catalog) in catalogs {
        w.write_str(locale.code(), "vnbundle.i18n.locale")?;
        w.write_len(catalog.len(), "vnbundle.i18n.entries")?;
        for (k, v) in catalog.iter() {
            w.write_str(k, "vnbundle.i18n.key")?;
            w.write_str(v, "vnbundle.i18n.value")?;
        }
    }
    Ok(())
}

fn read_i18n(r: &mut Reader<'_>, default_locale: &str) -> Result<Localizer, BundleError> {
    let default_loc = if default_locale.is_empty() {
        Locale::new("en")
    } else {
        Locale::new(default_locale)
    };
    let mut localizer = Localizer::with_default_locale(default_loc);
    let locale_count = r.read_count(MAX_LOCALES, 8, "vnbundle.i18n.locales")?;
    for _ in 0..locale_count {
        let code = r.read_str(MAX_STR_LEN, "vnbundle.i18n.locale")?;
        let entry_count = r.read_count(MAX_I18N_ENTRIES, 8, "vnbundle.i18n.entries")?;
        let mut catalog = Catalog::new(Locale::new(&code));
        for _ in 0..entry_count {
            let k = r.read_str(MAX_STR_LEN, "vnbundle.i18n.key")?;
            let v = r.read_str(MAX_STR_LEN, "vnbundle.i18n.value")?;
            catalog.insert(k, v);
        }
        localizer.add_catalog(catalog);
    }
    Ok(localizer)
}

fn write_builtin_effects(
    w: &mut Writer,
    bindings: &[BuiltinEffectBinding],
) -> Result<(), BundleError> {
    let mut sorted: Vec<&BuiltinEffectBinding> = bindings.iter().collect();
    sorted.sort_by_key(|b| b.effect_id);
    sorted.dedup_by_key(|b| b.effect_id);
    w.write_len(sorted.len(), "vnbundle.builtin_effects")?;
    for b in sorted {
        w.write_id(b.effect_id, "vnbundle.builtin_effect.id")?;
        match &b.kind {
            BuiltinEffectKind::GiveItem { item } => {
                w.write_u8(0);
                w.write_id(*item, "vnbundle.builtin.item")?;
            }
            BuiltinEffectKind::GiveItemFixed { item, qty } => {
                w.write_u8(1);
                w.write_id(*item, "vnbundle.builtin.item")?;
                w.write_u32(*qty);
            }
            BuiltinEffectKind::RemoveItem { item } => {
                w.write_u8(2);
                w.write_id(*item, "vnbundle.builtin.item")?;
            }
            BuiltinEffectKind::RemoveItemFixed { item, qty } => {
                w.write_u8(3);
                w.write_id(*item, "vnbundle.builtin.item")?;
                w.write_u32(*qty);
            }
            BuiltinEffectKind::AddCurrency { currency } => {
                w.write_u8(4);
                w.write_id(*currency, "vnbundle.builtin.currency")?;
            }
            BuiltinEffectKind::AddCurrencyFixed { currency, amount } => {
                w.write_u8(5);
                w.write_id(*currency, "vnbundle.builtin.currency")?;
                w.write_i64(*amount);
            }
            BuiltinEffectKind::RemoveCurrency { currency } => {
                w.write_u8(6);
                w.write_id(*currency, "vnbundle.builtin.currency")?;
            }
            BuiltinEffectKind::RemoveCurrencyFixed { currency, amount } => {
                w.write_u8(7);
                w.write_id(*currency, "vnbundle.builtin.currency")?;
                w.write_i64(*amount);
            }
            BuiltinEffectKind::SetActorStat { actor, stat } => {
                w.write_u8(8);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*stat, "vnbundle.builtin.stat")?;
            }
            BuiltinEffectKind::SetActorStatFixed { actor, stat, value } => {
                w.write_u8(9);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*stat, "vnbundle.builtin.stat")?;
                w.write_i64(*value);
            }
            BuiltinEffectKind::AddActorStat { actor, stat } => {
                w.write_u8(10);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*stat, "vnbundle.builtin.stat")?;
            }
            BuiltinEffectKind::AddActorStatFixed { actor, stat, delta } => {
                w.write_u8(11);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*stat, "vnbundle.builtin.stat")?;
                w.write_i64(*delta);
            }
            BuiltinEffectKind::SetOutfit { actor } => {
                w.write_u8(12);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
            }
            BuiltinEffectKind::SetOutfitFixed { actor, outfit } => {
                w.write_u8(13);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*outfit, "vnbundle.builtin.outfit")?;
            }
            BuiltinEffectKind::SetPose { actor } => {
                w.write_u8(14);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
            }
            BuiltinEffectKind::SetPoseFixed { actor, pose } => {
                w.write_u8(15);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_id(*pose, "vnbundle.builtin.pose")?;
            }
            BuiltinEffectKind::SetActorLocation { actor } => {
                w.write_u8(16);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
            }
            BuiltinEffectKind::SetActorLocationFixed { actor, location } => {
                w.write_u8(17);
                w.write_id(*actor, "vnbundle.builtin.actor")?;
                w.write_opt_id(*location, "vnbundle.builtin.location")?;
            }
            BuiltinEffectKind::AdvanceQuest { quest } => {
                w.write_u8(18);
                w.write_id(*quest, "vnbundle.builtin.quest")?;
            }
            BuiltinEffectKind::AdvanceQuestTo { quest, to_stage } => {
                w.write_u8(19);
                w.write_id(*quest, "vnbundle.builtin.quest")?;
                w.write_id(*to_stage, "vnbundle.builtin.stage")?;
            }
            BuiltinEffectKind::Travel => {
                w.write_u8(20);
            }
            BuiltinEffectKind::TravelTo { to } => {
                w.write_u8(21);
                w.write_id(*to, "vnbundle.builtin.to")?;
            }
            BuiltinEffectKind::RestockShop => {
                w.write_u8(22);
            }
            BuiltinEffectKind::RestockShopFixed { shop } => {
                w.write_u8(23);
                w.write_id(*shop, "vnbundle.builtin.shop")?;
            }
            BuiltinEffectKind::RollLoot => {
                w.write_u8(24);
            }
            BuiltinEffectKind::RollLootFixed { table } => {
                w.write_u8(25);
                w.write_id(*table, "vnbundle.builtin.table")?;
            }
            BuiltinEffectKind::GrantBundle { grants } => {
                w.write_u8(26);
                w.write_len(grants.len(), "vnbundle.builtin.grants")?;
                for g in grants {
                    write_grant(w, g)?;
                }
            }
            BuiltinEffectKind::AdvanceClock => {
                w.write_u8(27);
            }
            BuiltinEffectKind::AdvanceClockFixed { minutes } => {
                w.write_u8(28);
                w.write_u64(*minutes);
            }
        }
    }
    Ok(())
}

fn read_builtin_effects(r: &mut Reader<'_>) -> Result<Vec<BuiltinEffectBinding>, BundleError> {
    let count = r.read_count(MAX_SMALL_VEC, 5, "vnbundle.builtin_effects")?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let effect_id = r.read_id("vnbundle.builtin_effect.id")?;
        let kind = match r.read_u8("vnbundle.builtin_effect.tag")? {
            0 => BuiltinEffectKind::GiveItem {
                item: r.read_id("vnbundle.builtin.item")?,
            },
            1 => BuiltinEffectKind::GiveItemFixed {
                item: r.read_id("vnbundle.builtin.item")?,
                qty: r.read_u32("vnbundle.builtin.qty")?,
            },
            2 => BuiltinEffectKind::RemoveItem {
                item: r.read_id("vnbundle.builtin.item")?,
            },
            3 => BuiltinEffectKind::RemoveItemFixed {
                item: r.read_id("vnbundle.builtin.item")?,
                qty: r.read_u32("vnbundle.builtin.qty")?,
            },
            4 => BuiltinEffectKind::AddCurrency {
                currency: r.read_id("vnbundle.builtin.currency")?,
            },
            5 => BuiltinEffectKind::AddCurrencyFixed {
                currency: r.read_id("vnbundle.builtin.currency")?,
                amount: r.read_i64("vnbundle.builtin.amount")?,
            },
            6 => BuiltinEffectKind::RemoveCurrency {
                currency: r.read_id("vnbundle.builtin.currency")?,
            },
            7 => BuiltinEffectKind::RemoveCurrencyFixed {
                currency: r.read_id("vnbundle.builtin.currency")?,
                amount: r.read_i64("vnbundle.builtin.amount")?,
            },
            8 => BuiltinEffectKind::SetActorStat {
                actor: r.read_id("vnbundle.builtin.actor")?,
                stat: r.read_id("vnbundle.builtin.stat")?,
            },
            9 => BuiltinEffectKind::SetActorStatFixed {
                actor: r.read_id("vnbundle.builtin.actor")?,
                stat: r.read_id("vnbundle.builtin.stat")?,
                value: r.read_i64("vnbundle.builtin.value")?,
            },
            10 => BuiltinEffectKind::AddActorStat {
                actor: r.read_id("vnbundle.builtin.actor")?,
                stat: r.read_id("vnbundle.builtin.stat")?,
            },
            11 => BuiltinEffectKind::AddActorStatFixed {
                actor: r.read_id("vnbundle.builtin.actor")?,
                stat: r.read_id("vnbundle.builtin.stat")?,
                delta: r.read_i64("vnbundle.builtin.delta")?,
            },
            12 => BuiltinEffectKind::SetOutfit {
                actor: r.read_id("vnbundle.builtin.actor")?,
            },
            13 => BuiltinEffectKind::SetOutfitFixed {
                actor: r.read_id("vnbundle.builtin.actor")?,
                outfit: r.read_id("vnbundle.builtin.outfit")?,
            },
            14 => BuiltinEffectKind::SetPose {
                actor: r.read_id("vnbundle.builtin.actor")?,
            },
            15 => BuiltinEffectKind::SetPoseFixed {
                actor: r.read_id("vnbundle.builtin.actor")?,
                pose: r.read_id("vnbundle.builtin.pose")?,
            },
            16 => BuiltinEffectKind::SetActorLocation {
                actor: r.read_id("vnbundle.builtin.actor")?,
            },
            17 => BuiltinEffectKind::SetActorLocationFixed {
                actor: r.read_id("vnbundle.builtin.actor")?,
                location: r.read_opt_id("vnbundle.builtin.location")?,
            },
            18 => BuiltinEffectKind::AdvanceQuest {
                quest: r.read_id("vnbundle.builtin.quest")?,
            },
            19 => BuiltinEffectKind::AdvanceQuestTo {
                quest: r.read_id("vnbundle.builtin.quest")?,
                to_stage: r.read_id("vnbundle.builtin.stage")?,
            },
            20 => BuiltinEffectKind::Travel,
            21 => BuiltinEffectKind::TravelTo {
                to: r.read_id("vnbundle.builtin.to")?,
            },
            22 => BuiltinEffectKind::RestockShop,
            23 => BuiltinEffectKind::RestockShopFixed {
                shop: r.read_id("vnbundle.builtin.shop")?,
            },
            24 => BuiltinEffectKind::RollLoot,
            25 => BuiltinEffectKind::RollLootFixed {
                table: r.read_id("vnbundle.builtin.table")?,
            },
            26 => {
                let gcount = r.read_count(MAX_SMALL_VEC, 9, "vnbundle.builtin.grants")?;
                let mut grants = Vec::with_capacity(gcount);
                for _ in 0..gcount {
                    grants.push(read_grant(r)?);
                }
                BuiltinEffectKind::GrantBundle { grants }
            }
            27 => BuiltinEffectKind::AdvanceClock,
            28 => BuiltinEffectKind::AdvanceClockFixed {
                minutes: r.read_u64("vnbundle.builtin.minutes")?,
            },
            other => {
                return Err(BundleError::InvalidData {
                    context: "vnbundle.builtin_effect.tag",
                    message: format!("unknown builtin effect tag {other}"),
                });
            }
        };
        out.push(BuiltinEffectBinding { effect_id, kind });
    }
    Ok(out)
}
