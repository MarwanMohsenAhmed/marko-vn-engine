//! Typed build-time ([`CatalogError`]) and runtime ([`ActorError`]) errors.

use std::fmt;

use vn_core::Id;

/// Identifies which catalog size cap was exceeded during [`crate::ActorCatalog`] construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogLimitKind {
    /// Total actors in the catalog exceeded [`crate::MAX_ACTORS`].
    Actors,
    /// Outfits on a single actor exceeded [`crate::MAX_OUTFITS_PER_ACTOR`].
    OutfitsPerActor,
    /// Layers on a single outfit exceeded [`crate::MAX_LAYERS_PER_OUTFIT`].
    LayersPerOutfit,
    /// Poses on a single actor exceeded [`crate::MAX_POSES_PER_ACTOR`].
    PosesPerActor,
    /// Stats on a single actor exceeded [`crate::MAX_STATS_PER_ACTOR`].
    StatsPerActor,
}

impl fmt::Display for CatalogLimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Actors => f.write_str("actors per catalog"),
            Self::OutfitsPerActor => f.write_str("outfits per actor"),
            Self::LayersPerOutfit => f.write_str("layers per outfit"),
            Self::PosesPerActor => f.write_str("poses per actor"),
            Self::StatsPerActor => f.write_str("stats per actor"),
        }
    }
}

/// Identifies which actor field or stat declared a variable [`Id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VarOwner {
    /// An actor's `outfit_var`.
    Outfit {
        /// Owning actor ID.
        actor: Id,
    },
    /// An actor's `pose_var`.
    Pose {
        /// Owning actor ID.
        actor: Id,
    },
    /// An actor's `location_var`.
    Location {
        /// Owning actor ID.
        actor: Id,
    },
    /// One of an actor's stat variables.
    Stat {
        /// Owning actor ID.
        actor: Id,
        /// Stat ID within the actor.
        stat: Id,
    },
}

impl fmt::Display for VarOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outfit { actor } => write!(f, "actor {actor} outfit_var"),
            Self::Pose { actor } => write!(f, "actor {actor} pose_var"),
            Self::Location { actor } => write!(f, "actor {actor} location_var"),
            Self::Stat { actor, stat } => write!(f, "actor {actor} stat {stat}"),
        }
    }
}

/// Build-time validation error returned when constructing an [`crate::ActorCatalog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// A catalog or per-actor capacity cap was exceeded.
    LimitExceeded {
        /// Which capacity cap was exceeded.
        kind: CatalogLimitKind,
        /// Owning actor ID, if applicable.
        actor: Option<Id>,
        /// Owning outfit ID, if applicable.
        outfit: Option<Id>,
        /// Maximum allowed count.
        limit: usize,
        /// Actual count supplied.
        actual: usize,
    },
    /// An [`Id::INVALID`] (`0`) was encountered where a valid ID is required.
    InvalidId {
        /// Field name carrying the invalid ID.
        field: &'static str,
        /// Owning actor ID, if already validated.
        actor: Option<Id>,
    },
    /// Two actor definitions shared the same actor ID.
    DuplicateActorId {
        /// The duplicated actor ID.
        actor: Id,
    },
    /// Two outfits within the same actor shared an outfit ID.
    DuplicateOutfitId {
        /// Owning actor ID.
        actor: Id,
        /// Duplicated outfit ID.
        outfit: Id,
    },
    /// Two poses within the same actor shared a pose ID.
    DuplicatePoseId {
        /// Owning actor ID.
        actor: Id,
        /// Duplicated pose ID.
        pose: Id,
    },
    /// Two stats within the same actor shared a stat ID.
    DuplicateStatId {
        /// Owning actor ID.
        actor: Id,
        /// Duplicated stat ID.
        stat: Id,
    },
    /// Two layers within the same outfit shared a slot ID.
    DuplicateLayerSlot {
        /// Owning actor ID.
        actor: Id,
        /// Owning outfit ID.
        outfit: Id,
        /// Duplicated slot ID.
        slot: Id,
    },
    /// Two layers within the same outfit shared the same draw order `z`.
    DuplicateLayerZ {
        /// Owning actor ID.
        actor: Id,
        /// Owning outfit ID.
        outfit: Id,
        /// Colliding `z` index.
        z: i32,
        /// First layer slot with this `z`.
        first_slot: Id,
        /// Second layer slot with this `z`.
        second_slot: Id,
    },
    /// Two fields or stats across the catalog declared the same `GameState` variable ID.
    DuplicateVariableId {
        /// Colliding variable ID.
        var: Id,
        /// First owner declaring `var`.
        first_owner: VarOwner,
        /// Second owner declaring `var`.
        second_owner: VarOwner,
    },
    /// `default_outfit` was not found in the actor's `outfits` list.
    UnknownDefaultOutfit {
        /// Owning actor ID.
        actor: Id,
        /// Declared default outfit ID.
        default_outfit: Id,
    },
    /// `default_pose` was not found in the actor's `poses` list.
    UnknownDefaultPose {
        /// Owning actor ID.
        actor: Id,
        /// Declared default pose ID.
        default_pose: Id,
    },
    /// `default_location` was `Some(_)` while `location_var` was `None`.
    DefaultLocationWithoutVar {
        /// Owning actor ID.
        actor: Id,
        /// Declared default location ID.
        default_location: Id,
    },
    /// A stat declared `min > max`.
    InvalidStatRange {
        /// Owning actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
        /// Declared minimum.
        min: i64,
        /// Declared maximum.
        max: i64,
    },
    /// A stat declared a `default` outside `[min, max]`.
    DefaultStatOutOfRange {
        /// Owning actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
        /// Declared default value.
        default: i64,
        /// Declared minimum.
        min: i64,
        /// Declared maximum.
        max: i64,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimitExceeded {
                kind,
                actor,
                outfit,
                limit,
                actual,
            } => match (actor, outfit) {
                (Some(a), Some(o)) => write!(
                    f,
                    "{kind} limit of {limit} exceeded for actor {a} outfit {o} (got {actual})"
                ),
                (Some(a), None) => {
                    write!(
                        f,
                        "{kind} limit of {limit} exceeded for actor {a} (got {actual})"
                    )
                }
                _ => write!(f, "{kind} limit of {limit} exceeded (got {actual})"),
            },
            Self::InvalidId { field, actor } => match actor {
                Some(a) => write!(f, "invalid Id(0) in {field} for actor {a}"),
                None => write!(f, "invalid Id(0) in {field}"),
            },
            Self::DuplicateActorId { actor } => write!(f, "duplicate actor id {actor}"),
            Self::DuplicateOutfitId { actor, outfit } => {
                write!(f, "duplicate outfit id {outfit} on actor {actor}")
            }
            Self::DuplicatePoseId { actor, pose } => {
                write!(f, "duplicate pose id {pose} on actor {actor}")
            }
            Self::DuplicateStatId { actor, stat } => {
                write!(f, "duplicate stat id {stat} on actor {actor}")
            }
            Self::DuplicateLayerSlot {
                actor,
                outfit,
                slot,
            } => write!(
                f,
                "duplicate layer slot {slot} in outfit {outfit} on actor {actor}"
            ),
            Self::DuplicateLayerZ {
                actor,
                outfit,
                z,
                first_slot,
                second_slot,
            } => write!(
                f,
                "duplicate layer z-index {z} in outfit {outfit} on actor {actor} (slots {first_slot} and {second_slot})"
            ),
            Self::DuplicateVariableId {
                var,
                first_owner,
                second_owner,
            } => write!(
                f,
                "duplicate variable id {var}: shared by {first_owner} and {second_owner}"
            ),
            Self::UnknownDefaultOutfit {
                actor,
                default_outfit,
            } => write!(
                f,
                "default outfit {default_outfit} not defined on actor {actor}"
            ),
            Self::UnknownDefaultPose {
                actor,
                default_pose,
            } => write!(f, "default pose {default_pose} not defined on actor {actor}"),
            Self::DefaultLocationWithoutVar {
                actor,
                default_location,
            } => write!(
                f,
                "actor {actor} declares default_location {default_location} without a location_var"
            ),
            Self::InvalidStatRange {
                actor,
                stat,
                min,
                max,
            } => write!(
                f,
                "invalid stat range on actor {actor} stat {stat}: min ({min}) > max ({max})"
            ),
            Self::DefaultStatOutOfRange {
                actor,
                stat,
                default,
                min,
                max,
            } => write!(
                f,
                "default stat value {default} out of range [{min}, {max}] on actor {actor} stat {stat}"
            ),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Identifies which live-state field of an actor caused a runtime error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActorField {
    /// The actor's current outfit variable.
    Outfit,
    /// The actor's current pose variable.
    Pose,
    /// The actor's current location variable.
    Location,
    /// One of the actor's numeric stat variables.
    Stat(Id),
}

impl fmt::Display for ActorField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outfit => f.write_str("outfit"),
            Self::Pose => f.write_str("pose"),
            Self::Location => f.write_str("location"),
            Self::Stat(stat) => write!(f, "stat {stat}"),
        }
    }
}

/// Runtime error returned by live-state operations over [`vn_state::GameState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActorError {
    /// Caller supplied [`Id::INVALID`] (`0`) as an argument.
    InvalidId {
        /// Parameter or field name carrying the invalid ID.
        field: &'static str,
    },
    /// The requested actor ID does not exist in the catalog.
    UnknownActor {
        /// Requested actor ID.
        actor: Id,
    },
    /// The requested outfit ID does not exist on the actor.
    UnknownOutfit {
        /// Owning actor ID.
        actor: Id,
        /// Requested outfit ID.
        outfit: Id,
    },
    /// The requested pose ID does not exist on the actor.
    UnknownPose {
        /// Owning actor ID.
        actor: Id,
        /// Requested pose ID.
        pose: Id,
    },
    /// The requested stat ID does not exist on the actor.
    UnknownStat {
        /// Owning actor ID.
        actor: Id,
        /// Requested stat ID.
        stat: Id,
    },
    /// Location operation attempted on an actor without a `location_var`.
    LocationNotTracked {
        /// Owning actor ID.
        actor: Id,
    },
    /// The variable backing an actor field is absent from [`vn_state::GameState`].
    NotInitialized {
        /// Owning actor ID.
        actor: Id,
        /// Missing field.
        field: ActorField,
        /// Backing variable ID.
        var: Id,
    },
    /// During state validation, an actor had some variables present and others missing.
    PartiallyInitialized {
        /// Owning actor ID.
        actor: Id,
        /// Missing `(field, var)` pairs in canonical order.
        missing: Vec<(ActorField, Id)>,
        /// Number of variables present for this actor.
        present_count: usize,
        /// Total number of variables declared for this actor.
        expected_count: usize,
    },
    /// Underlying [`vn_core::Error`] from [`vn_state::GameState`] access (e.g., type mismatch).
    StateError {
        /// Owning actor ID.
        actor: Id,
        /// Field being accessed.
        field: ActorField,
        /// Backing variable ID.
        var: Id,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// Stored integer cannot be converted to a valid non-zero `u32` [`Id`].
    InvalidStoredId {
        /// Owning actor ID.
        actor: Id,
        /// Field being read.
        field: ActorField,
        /// Backing variable ID.
        var: Id,
        /// Raw `i64` stored in `GameState`.
        raw_value: i64,
    },
    /// Stored outfit ID is valid as an [`Id`] but not defined on this actor.
    UnknownStoredOutfit {
        /// Owning actor ID.
        actor: Id,
        /// Backing variable ID.
        var: Id,
        /// Stored outfit ID.
        outfit: Id,
    },
    /// Stored pose ID is valid as an [`Id`] but not defined on this actor.
    UnknownStoredPose {
        /// Owning actor ID.
        actor: Id,
        /// Backing variable ID.
        var: Id,
        /// Stored pose ID.
        pose: Id,
    },
    /// Stored stat value lies outside its declared `[min, max]` bounds.
    StatOutOfRange {
        /// Owning actor ID.
        actor: Id,
        /// Stat ID.
        stat: Id,
        /// Backing variable ID.
        var: Id,
        /// Corrupt stored value.
        value: i64,
        /// Declared minimum.
        min: i64,
        /// Declared maximum.
        max: i64,
    },
}

impl fmt::Display for ActorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId { field } => write!(f, "invalid Id(0) supplied for {field}"),
            Self::UnknownActor { actor } => write!(f, "unknown actor {actor}"),
            Self::UnknownOutfit { actor, outfit } => {
                write!(f, "unknown outfit {outfit} for actor {actor}")
            }
            Self::UnknownPose { actor, pose } => {
                write!(f, "unknown pose {pose} for actor {actor}")
            }
            Self::UnknownStat { actor, stat } => {
                write!(f, "unknown stat {stat} for actor {actor}")
            }
            Self::LocationNotTracked { actor } => {
                write!(f, "actor {actor} does not track location")
            }
            Self::NotInitialized { actor, field, var } => write!(
                f,
                "actor {actor} {field} (var {var}) is not initialized in game state"
            ),
            Self::PartiallyInitialized {
                actor,
                missing,
                present_count,
                expected_count,
            } => write!(
                f,
                "actor {actor} is partially initialized ({present_count}/{expected_count} vars present; {} missing)",
                missing.len()
            ),
            Self::StateError {
                actor,
                field,
                var,
                source,
            } => write!(
                f,
                "state error accessing actor {actor} {field} (var {var}): {source}"
            ),
            Self::InvalidStoredId {
                actor,
                field,
                var,
                raw_value,
            } => write!(
                f,
                "invalid stored id {raw_value} for actor {actor} {field} (var {var})"
            ),
            Self::UnknownStoredOutfit { actor, var, outfit } => write!(
                f,
                "corrupt state: stored outfit {outfit} (var {var}) is not defined on actor {actor}"
            ),
            Self::UnknownStoredPose { actor, var, pose } => write!(
                f,
                "corrupt state: stored pose {pose} (var {var}) is not defined on actor {actor}"
            ),
            Self::StatOutOfRange {
                actor,
                stat,
                var,
                value,
                min,
                max,
            } => write!(
                f,
                "corrupt state: actor {actor} stat {stat} (var {var}) has value {value} outside [{min}, {max}]"
            ),
        }
    }
}

impl std::error::Error for ActorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::StateError { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn catalog_error_display_covers_all_variants() {
        let cases = [
            CatalogError::LimitExceeded {
                kind: CatalogLimitKind::Actors,
                actor: None,
                outfit: None,
                limit: 256,
                actual: 257,
            },
            CatalogError::LimitExceeded {
                kind: CatalogLimitKind::OutfitsPerActor,
                actor: Some(id(1)),
                outfit: None,
                limit: 128,
                actual: 129,
            },
            CatalogError::LimitExceeded {
                kind: CatalogLimitKind::LayersPerOutfit,
                actor: Some(id(1)),
                outfit: Some(id(2)),
                limit: 6,
                actual: 7,
            },
            CatalogError::LimitExceeded {
                kind: CatalogLimitKind::PosesPerActor,
                actor: Some(id(1)),
                outfit: None,
                limit: 128,
                actual: 129,
            },
            CatalogError::LimitExceeded {
                kind: CatalogLimitKind::StatsPerActor,
                actor: Some(id(1)),
                outfit: None,
                limit: 64,
                actual: 65,
            },
            CatalogError::InvalidId {
                field: "actor.id",
                actor: None,
            },
            CatalogError::InvalidId {
                field: "actor.name_key",
                actor: Some(id(1)),
            },
            CatalogError::DuplicateActorId { actor: id(1) },
            CatalogError::DuplicateOutfitId {
                actor: id(1),
                outfit: id(2),
            },
            CatalogError::DuplicatePoseId {
                actor: id(1),
                pose: id(3),
            },
            CatalogError::DuplicateStatId {
                actor: id(1),
                stat: id(4),
            },
            CatalogError::DuplicateLayerSlot {
                actor: id(1),
                outfit: id(2),
                slot: id(5),
            },
            CatalogError::DuplicateLayerZ {
                actor: id(1),
                outfit: id(2),
                z: 10,
                first_slot: id(5),
                second_slot: id(6),
            },
            CatalogError::DuplicateVariableId {
                var: id(10),
                first_owner: VarOwner::Location { actor: id(1) },
                second_owner: VarOwner::Stat {
                    actor: id(2),
                    stat: id(3),
                },
            },
            CatalogError::UnknownDefaultOutfit {
                actor: id(1),
                default_outfit: id(2),
            },
            CatalogError::UnknownDefaultPose {
                actor: id(1),
                default_pose: id(3),
            },
            CatalogError::DefaultLocationWithoutVar {
                actor: id(1),
                default_location: id(4),
            },
            CatalogError::InvalidStatRange {
                actor: id(1),
                stat: id(4),
                min: 10,
                max: 5,
            },
            CatalogError::DefaultStatOutOfRange {
                actor: id(1),
                stat: id(4),
                default: 20,
                min: 0,
                max: 10,
            },
        ];

        for err in cases {
            assert!(!err.to_string().is_empty());
            assert!(err.source().is_none());
        }
    }

    #[test]
    fn actor_error_display_and_source_cover_all_variants() {
        let state_err = ActorError::StateError {
            actor: id(1),
            field: ActorField::Stat(id(2)),
            var: id(3),
            source: vn_core::Error::IntegerOverflow,
        };
        assert!(state_err.source().is_some());
        assert!(!state_err.to_string().is_empty());

        let others = [
            ActorError::InvalidId { field: "actor" },
            ActorError::UnknownActor { actor: id(1) },
            ActorError::UnknownOutfit {
                actor: id(1),
                outfit: id(2),
            },
            ActorError::UnknownPose {
                actor: id(1),
                pose: id(3),
            },
            ActorError::UnknownStat {
                actor: id(1),
                stat: id(4),
            },
            ActorError::LocationNotTracked { actor: id(1) },
            ActorError::NotInitialized {
                actor: id(1),
                field: ActorField::Outfit,
                var: id(10),
            },
            ActorError::PartiallyInitialized {
                actor: id(1),
                missing: vec![(ActorField::Pose, id(11))],
                present_count: 1,
                expected_count: 2,
            },
            ActorError::InvalidStoredId {
                actor: id(1),
                field: ActorField::Location,
                var: id(12),
                raw_value: -1,
            },
            ActorError::UnknownStoredOutfit {
                actor: id(1),
                var: id(10),
                outfit: id(99),
            },
            ActorError::UnknownStoredPose {
                actor: id(1),
                var: id(11),
                pose: id(99),
            },
            ActorError::StatOutOfRange {
                actor: id(1),
                stat: id(4),
                var: id(13),
                value: 200,
                min: 0,
                max: 100,
            },
        ];

        for err in others {
            assert!(!err.to_string().is_empty());
            assert!(err.source().is_none());
        }
    }
}
