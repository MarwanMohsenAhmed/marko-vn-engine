//! Immutable, validated actor content definitions and [`ActorCatalog`].

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Id, StateHasher};

use crate::error::{CatalogError, CatalogLimitKind, VarOwner};

/// Domain separation tag for [`ActorCatalog::content_hash`].
const ACTOR_CATALOG_HASH_DOMAIN: &[u8] = b"vn-actor:ActorCatalog:v1";

/// Maximum number of actors permitted in a single [`ActorCatalog`].
pub const MAX_ACTORS: usize = 256;

/// Maximum number of outfits permitted on a single actor.
pub const MAX_OUTFITS_PER_ACTOR: usize = 128;

/// Maximum number of paper-doll layers permitted on a single outfit.
///
/// Matches the 6-merged-layer render budget for 3 GB Android target devices.
pub const MAX_LAYERS_PER_OUTFIT: usize = 6;

/// Maximum number of poses permitted on a single actor.
pub const MAX_POSES_PER_ACTOR: usize = 128;

/// Maximum number of numeric stats permitted on a single actor.
pub const MAX_STATS_PER_ACTOR: usize = 64;

/// A single paper-doll visual layer belonging to an [`OutfitDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LayerDef {
    /// Slot identifier (unique within an outfit).
    pub slot: Id,
    /// Media asset identifier.
    pub asset: Id,
    /// Draw-order z-index (unique within an outfit; lower values draw behind higher values).
    pub z: i32,
}

/// An outfit definition consisting of an ID and its paper-doll layer stack.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutfitDef {
    /// Outfit identifier (unique within an actor).
    pub id: Id,
    /// Paper-doll layers (canonicalized in ascending `z` order inside [`ActorCatalog`]).
    pub layers: Vec<LayerDef>,
}

/// A pose definition pairing a pose ID with its base sprite/pose asset ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PoseDef {
    /// Pose identifier (unique within an actor).
    pub id: Id,
    /// Base sprite/pose media asset identifier.
    pub asset: Id,
}

/// A bounded integer stat definition backed by a `GameState` variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatDef {
    /// Stat identifier (unique within an actor).
    pub id: Id,
    /// Backing `GameState` variable identifier (unique across the entire catalog).
    pub var: Id,
    /// Inclusive lower bound.
    pub min: i64,
    /// Inclusive upper bound (`min <= max`).
    pub max: i64,
    /// Initial value written during actor initialization (`min <= default <= max`).
    pub default: i64,
}

impl StatDef {
    /// Returns the exact unsigned width `max - min` without overflow across the full `i64` range.
    #[must_use]
    pub const fn span(&self) -> u64 {
        self.max.abs_diff(self.min)
    }

    /// Returns `true` if `value` lies within `[self.min, self.max]`.
    #[must_use]
    pub const fn contains(&self, value: i64) -> bool {
        value >= self.min && value <= self.max
    }
}

/// Immutable definition of a character/actor and its live-state variable bindings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActorDef {
    /// Unique actor identifier.
    pub id: Id,
    /// Localization text key for the actor's display name.
    pub name_key: Id,
    /// Backing `GameState` variable ID for the actor's current outfit.
    pub outfit_var: Id,
    /// Backing `GameState` variable ID for the actor's current pose.
    pub pose_var: Id,
    /// Optional backing `GameState` variable ID for the actor's current location.
    pub location_var: Option<Id>,
    /// Default outfit ID (must exist in `outfits`).
    pub default_outfit: Id,
    /// Default pose ID (must exist in `poses`).
    pub default_pose: Id,
    /// Optional default location ID (must be `None` when `location_var` is `None`;
    /// `None` with `Some(location_var)` initializes the actor to `Value::Null` / "nowhere").
    pub default_location: Option<Id>,
    /// Available outfits (canonicalized in ascending `id` order inside [`ActorCatalog`]).
    pub outfits: Vec<OutfitDef>,
    /// Available poses (canonicalized in ascending `id` order inside [`ActorCatalog`]).
    pub poses: Vec<PoseDef>,
    /// Tracked numeric stats (canonicalized in ascending `id` order inside [`ActorCatalog`]).
    pub stats: Vec<StatDef>,
}

impl ActorDef {
    /// Looks up an outfit by ID (binary search on canonicalized actors, linear fallback otherwise).
    pub(crate) fn find_outfit(&self, outfit: Id) -> Option<&OutfitDef> {
        self.outfits
            .binary_search_by_key(&outfit, |o| o.id)
            .ok()
            .map(|idx| &self.outfits[idx])
    }

    /// Looks up a pose by ID.
    pub(crate) fn find_pose(&self, pose: Id) -> Option<&PoseDef> {
        self.poses
            .binary_search_by_key(&pose, |p| p.id)
            .ok()
            .map(|idx| &self.poses[idx])
    }

    /// Looks up a stat by ID.
    pub(crate) fn find_stat(&self, stat: Id) -> Option<&StatDef> {
        self.stats
            .binary_search_by_key(&stat, |s| s.id)
            .ok()
            .map(|idx| &self.stats[idx])
    }
}

/// Builder for constructing a validated [`ActorCatalog`].
#[derive(Debug, Clone, Default)]
pub struct ActorCatalogBuilder {
    actors: Vec<ActorDef>,
}

impl ActorCatalogBuilder {
    /// Creates an empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends an actor definition by mutable reference.
    pub fn push(&mut self, actor: ActorDef) -> &mut Self {
        self.actors.push(actor);
        self
    }

    /// Appends an actor definition in a fluent builder chain.
    #[must_use]
    pub fn with_actor(mut self, actor: ActorDef) -> Self {
        self.actors.push(actor);
        self
    }

    /// Validates all definitions and constructs an immutable [`ActorCatalog`].
    pub fn build(self) -> Result<ActorCatalog, CatalogError> {
        ActorCatalog::new(self.actors)
    }
}

/// Validated, immutable catalog of actor definitions.
///
/// # Canonicalization & Determinism
/// Internally, actors, outfits, poses, and stats are stored in ascending [`Id`]
/// order and outfit layers are stored in strictly ascending `z` order. As a
/// result, [`ActorCatalog::content_hash`] and iteration order are completely
/// independent of definition insertion order.
///
/// An empty catalog (zero actors) is valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorCatalog {
    actors: BTreeMap<Id, ActorDef>,
    referenced_vars: Vec<Id>,
    content_hash: u64,
}

impl ActorCatalog {
    /// Creates an empty, valid [`ActorCatalog`].
    #[must_use]
    pub fn empty() -> Self {
        let actors = BTreeMap::new();
        let content_hash = compute_content_hash(&actors);
        Self {
            actors,
            referenced_vars: Vec::new(),
            content_hash,
        }
    }

    /// Returns a new [`ActorCatalogBuilder`].
    #[must_use]
    pub fn builder() -> ActorCatalogBuilder {
        ActorCatalogBuilder::new()
    }

    /// Validates and canonicalizes a collection of [`ActorDef`]s into an immutable catalog.
    pub fn new(input: impl IntoIterator<Item = ActorDef>) -> Result<Self, CatalogError> {
        let raw_actors: Vec<ActorDef> = input.into_iter().collect();
        if raw_actors.len() > MAX_ACTORS {
            return Err(CatalogError::LimitExceeded {
                kind: CatalogLimitKind::Actors,
                actor: None,
                outfit: None,
                limit: MAX_ACTORS,
                actual: raw_actors.len(),
            });
        }

        let mut actors: BTreeMap<Id, ActorDef> = BTreeMap::new();
        let mut var_owners: BTreeMap<Id, VarOwner> = BTreeMap::new();

        for mut actor in raw_actors {
            require_valid_id(actor.id, "actor.id", None)?;
            if actors.contains_key(&actor.id) {
                return Err(CatalogError::DuplicateActorId { actor: actor.id });
            }
            let actor_id = actor.id;

            require_valid_id(actor.name_key, "actor.name_key", Some(actor_id))?;
            require_valid_id(actor.outfit_var, "actor.outfit_var", Some(actor_id))?;
            require_valid_id(actor.pose_var, "actor.pose_var", Some(actor_id))?;
            require_valid_id(actor.default_outfit, "actor.default_outfit", Some(actor_id))?;
            require_valid_id(actor.default_pose, "actor.default_pose", Some(actor_id))?;

            match (actor.location_var, actor.default_location) {
                (Some(loc_var), Some(def_loc)) => {
                    require_valid_id(loc_var, "actor.location_var", Some(actor_id))?;
                    require_valid_id(def_loc, "actor.default_location", Some(actor_id))?;
                }
                (Some(loc_var), None) => {
                    require_valid_id(loc_var, "actor.location_var", Some(actor_id))?;
                }
                (None, Some(def_loc)) => {
                    require_valid_id(def_loc, "actor.default_location", Some(actor_id))?;
                    return Err(CatalogError::DefaultLocationWithoutVar {
                        actor: actor_id,
                        default_location: def_loc,
                    });
                }
                (None, None) => {}
            }

            // Register actor-level variable IDs in catalog-wide uniqueness map.
            register_var(
                &mut var_owners,
                actor.outfit_var,
                VarOwner::Outfit { actor: actor_id },
            )?;
            register_var(
                &mut var_owners,
                actor.pose_var,
                VarOwner::Pose { actor: actor_id },
            )?;
            if let Some(loc_var) = actor.location_var {
                register_var(
                    &mut var_owners,
                    loc_var,
                    VarOwner::Location { actor: actor_id },
                )?;
            }

            // Validate outfits.
            if actor.outfits.len() > MAX_OUTFITS_PER_ACTOR {
                return Err(CatalogError::LimitExceeded {
                    kind: CatalogLimitKind::OutfitsPerActor,
                    actor: Some(actor_id),
                    outfit: None,
                    limit: MAX_OUTFITS_PER_ACTOR,
                    actual: actor.outfits.len(),
                });
            }
            let mut seen_outfits = BTreeSet::new();
            for outfit in &mut actor.outfits {
                require_valid_id(outfit.id, "outfit.id", Some(actor_id))?;
                if !seen_outfits.insert(outfit.id) {
                    return Err(CatalogError::DuplicateOutfitId {
                        actor: actor_id,
                        outfit: outfit.id,
                    });
                }
                if outfit.layers.len() > MAX_LAYERS_PER_OUTFIT {
                    return Err(CatalogError::LimitExceeded {
                        kind: CatalogLimitKind::LayersPerOutfit,
                        actor: Some(actor_id),
                        outfit: Some(outfit.id),
                        limit: MAX_LAYERS_PER_OUTFIT,
                        actual: outfit.layers.len(),
                    });
                }
                let mut seen_slots = BTreeSet::new();
                let mut seen_z: BTreeMap<i32, Id> = BTreeMap::new();
                for layer in &outfit.layers {
                    require_valid_id(layer.slot, "layer.slot", Some(actor_id))?;
                    require_valid_id(layer.asset, "layer.asset", Some(actor_id))?;
                    if !seen_slots.insert(layer.slot) {
                        return Err(CatalogError::DuplicateLayerSlot {
                            actor: actor_id,
                            outfit: outfit.id,
                            slot: layer.slot,
                        });
                    }
                    if let Some(&first_slot) = seen_z.get(&layer.z) {
                        return Err(CatalogError::DuplicateLayerZ {
                            actor: actor_id,
                            outfit: outfit.id,
                            z: layer.z,
                            first_slot,
                            second_slot: layer.slot,
                        });
                    }
                    seen_z.insert(layer.z, layer.slot);
                }
                // Canonicalize layer draw order once at build time.
                outfit.layers.sort_by_key(|l| l.z);
            }
            if !seen_outfits.contains(&actor.default_outfit) {
                return Err(CatalogError::UnknownDefaultOutfit {
                    actor: actor_id,
                    default_outfit: actor.default_outfit,
                });
            }
            actor.outfits.sort_by_key(|o| o.id);

            // Validate poses.
            if actor.poses.len() > MAX_POSES_PER_ACTOR {
                return Err(CatalogError::LimitExceeded {
                    kind: CatalogLimitKind::PosesPerActor,
                    actor: Some(actor_id),
                    outfit: None,
                    limit: MAX_POSES_PER_ACTOR,
                    actual: actor.poses.len(),
                });
            }
            let mut seen_poses = BTreeSet::new();
            for pose in &actor.poses {
                require_valid_id(pose.id, "pose.id", Some(actor_id))?;
                require_valid_id(pose.asset, "pose.asset", Some(actor_id))?;
                if !seen_poses.insert(pose.id) {
                    return Err(CatalogError::DuplicatePoseId {
                        actor: actor_id,
                        pose: pose.id,
                    });
                }
            }
            if !seen_poses.contains(&actor.default_pose) {
                return Err(CatalogError::UnknownDefaultPose {
                    actor: actor_id,
                    default_pose: actor.default_pose,
                });
            }
            actor.poses.sort_by_key(|p| p.id);

            // Validate stats.
            if actor.stats.len() > MAX_STATS_PER_ACTOR {
                return Err(CatalogError::LimitExceeded {
                    kind: CatalogLimitKind::StatsPerActor,
                    actor: Some(actor_id),
                    outfit: None,
                    limit: MAX_STATS_PER_ACTOR,
                    actual: actor.stats.len(),
                });
            }
            let mut seen_stats = BTreeSet::new();
            for stat in &actor.stats {
                require_valid_id(stat.id, "stat.id", Some(actor_id))?;
                require_valid_id(stat.var, "stat.var", Some(actor_id))?;
                if !seen_stats.insert(stat.id) {
                    return Err(CatalogError::DuplicateStatId {
                        actor: actor_id,
                        stat: stat.id,
                    });
                }
                if stat.min > stat.max {
                    return Err(CatalogError::InvalidStatRange {
                        actor: actor_id,
                        stat: stat.id,
                        min: stat.min,
                        max: stat.max,
                    });
                }
                if stat.default < stat.min || stat.default > stat.max {
                    return Err(CatalogError::DefaultStatOutOfRange {
                        actor: actor_id,
                        stat: stat.id,
                        default: stat.default,
                        min: stat.min,
                        max: stat.max,
                    });
                }
                register_var(
                    &mut var_owners,
                    stat.var,
                    VarOwner::Stat {
                        actor: actor_id,
                        stat: stat.id,
                    },
                )?;
            }
            actor.stats.sort_by_key(|s| s.id);

            actors.insert(actor_id, actor);
        }

        let referenced_vars: Vec<Id> = var_owners.keys().copied().collect();
        let content_hash = compute_content_hash(&actors);

        Ok(Self {
            actors,
            referenced_vars,
            content_hash,
        })
    }

    /// Returns the deterministic, domain-separated 64-bit content hash of this catalog.
    ///
    /// Invariant to definition insertion order.
    #[must_use]
    pub const fn content_hash(&self) -> u64 {
        self.content_hash
    }

    /// Returns the number of actors in the catalog.
    #[must_use]
    pub fn len(&self) -> usize {
        self.actors.len()
    }

    /// Returns `true` if the catalog contains no actors.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }

    /// Looks up a validated [`ActorDef`] by its [`Id`].
    #[must_use]
    pub fn actor(&self, id: Id) -> Option<&ActorDef> {
        self.actors.get(&id)
    }

    /// Iterates over all validated [`ActorDef`]s in deterministic ascending [`Id`] order.
    pub fn actors(&self) -> impl ExactSizeIterator<Item = &ActorDef> {
        self.actors.values()
    }

    /// Returns every `GameState` variable [`Id`] read or written by this catalog,
    /// sorted in ascending [`Id`] order without duplicates.
    #[must_use]
    pub fn referenced_vars(&self) -> &[Id] {
        &self.referenced_vars
    }
}

fn require_valid_id(id: Id, field: &'static str, actor: Option<Id>) -> Result<(), CatalogError> {
    if !id.is_valid() {
        return Err(CatalogError::InvalidId { field, actor });
    }
    Ok(())
}

fn register_var(
    owners: &mut BTreeMap<Id, VarOwner>,
    var: Id,
    owner: VarOwner,
) -> Result<(), CatalogError> {
    if let Some(&first_owner) = owners.get(&var) {
        return Err(CatalogError::DuplicateVariableId {
            var,
            first_owner,
            second_owner: owner,
        });
    }
    owners.insert(var, owner);
    Ok(())
}

fn compute_content_hash(actors: &BTreeMap<Id, ActorDef>) -> u64 {
    let mut h = StateHasher::new();
    h.write_bytes(ACTOR_CATALOG_HASH_DOMAIN);
    h.write_u64(actors.len() as u64);

    for actor in actors.values() {
        h.write_u32(actor.id.raw());
        h.write_u32(actor.name_key.raw());
        h.write_u32(actor.outfit_var.raw());
        h.write_u32(actor.pose_var.raw());
        write_opt_id(&mut h, actor.location_var);
        h.write_u32(actor.default_outfit.raw());
        h.write_u32(actor.default_pose.raw());
        write_opt_id(&mut h, actor.default_location);

        h.write_u64(actor.outfits.len() as u64);
        for outfit in &actor.outfits {
            h.write_u32(outfit.id.raw());
            h.write_u64(outfit.layers.len() as u64);
            for layer in &outfit.layers {
                h.write_u32(layer.slot.raw());
                h.write_u32(layer.asset.raw());
                h.write_bytes(&layer.z.to_le_bytes());
            }
        }

        h.write_u64(actor.poses.len() as u64);
        for pose in &actor.poses {
            h.write_u32(pose.id.raw());
            h.write_u32(pose.asset.raw());
        }

        h.write_u64(actor.stats.len() as u64);
        for stat in &actor.stats {
            h.write_u32(stat.id.raw());
            h.write_u32(stat.var.raw());
            h.write_i64(stat.min);
            h.write_i64(stat.max);
            h.write_i64(stat.default);
        }
    }

    h.finish()
}

fn write_opt_id(h: &mut StateHasher, id: Option<Id>) {
    match id {
        None => h.write_u8(0),
        Some(inner) => {
            h.write_u8(1);
            h.write_u32(inner.raw());
        }
    }
}
