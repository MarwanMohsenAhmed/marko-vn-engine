//! Typed build-time ([`CatalogError`]) and runtime ([`WorldError`]) errors.

use std::fmt;

use vn_core::Id;

/// Identifies which catalog capacity cap was exceeded during [`crate::WorldCatalog`] construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldLimitKind {
    /// Total locations exceeded [`crate::MAX_LOCATIONS`].
    Locations,
    /// Exits on a single location exceeded [`crate::MAX_EXITS_PER_LOCATION`].
    ExitsPerLocation,
    /// Total schedule entries exceeded [`crate::MAX_SCHEDULE_ENTRIES`].
    ScheduleEntries,
    /// Total quests exceeded [`crate::MAX_QUESTS`].
    Quests,
    /// Stages on a single quest exceeded [`crate::MAX_STAGES_PER_QUEST`].
    StagesPerQuest,
    /// Total triggers exceeded [`crate::MAX_TRIGGERS`].
    Triggers,
    /// Total clues exceeded [`crate::MAX_CLUES`].
    Clues,
    /// Tags on a single clue exceeded [`crate::MAX_TAGS_PER_CLUE`].
    TagsPerClue,
}

impl fmt::Display for WorldLimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locations => f.write_str("locations per catalog"),
            Self::ExitsPerLocation => f.write_str("exits per location"),
            Self::ScheduleEntries => f.write_str("schedule entries per catalog"),
            Self::Quests => f.write_str("quests per catalog"),
            Self::StagesPerQuest => f.write_str("stages per quest"),
            Self::Triggers => f.write_str("triggers per catalog"),
            Self::Clues => f.write_str("clues per catalog"),
            Self::TagsPerClue => f.write_str("tags per clue"),
        }
    }
}

/// Identifies which world entity owns a declared `GameState` variable [`Id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VarOwner {
    /// The world catalog's player `location_var`.
    PlayerLocation,
    /// A quest's `stage_var`.
    QuestStage {
        /// Owning quest ID.
        quest: Id,
    },
    /// A trigger's `fired_var`.
    TriggerFired {
        /// Owning trigger ID.
        trigger: Id,
    },
    /// A trigger's `last_fired_var`.
    TriggerLastFired {
        /// Owning trigger ID.
        trigger: Id,
    },
}

impl fmt::Display for VarOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlayerLocation => f.write_str("world location_var"),
            Self::QuestStage { quest } => write!(f, "quest {quest} stage_var"),
            Self::TriggerFired { trigger } => write!(f, "trigger {trigger} fired_var"),
            Self::TriggerLastFired { trigger } => write!(f, "trigger {trigger} last_fired_var"),
        }
    }
}

/// Build-time validation error returned when constructing a [`crate::WorldCatalog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// A catalog or per-entity capacity cap was exceeded.
    LimitExceeded {
        /// Which capacity cap was exceeded.
        kind: WorldLimitKind,
        /// Owning entity ID (location or quest), if applicable.
        owner: Option<Id>,
        /// Maximum allowed count.
        limit: usize,
        /// Actual count supplied.
        actual: usize,
    },
    /// An [`Id::INVALID`] (`0`) was encountered where a valid ID is required.
    InvalidId {
        /// Field name carrying the invalid ID.
        field: &'static str,
        /// Owning entity ID, if already validated.
        owner: Option<Id>,
    },
    /// Locations were declared without specifying `location_var`.
    MissingLocationVar,
    /// `location_var` was set without specifying `default_location`.
    MissingDefaultLocation,
    /// `default_location` was set without specifying `location_var`.
    DefaultLocationWithoutVar {
        /// Declared default location ID.
        default_location: Id,
    },
    /// `default_location` does not exist in the catalog's locations.
    UnknownDefaultLocation {
        /// Declared default location ID.
        default_location: Id,
    },
    /// Two locations shared the same ID.
    DuplicateLocationId {
        /// Duplicated location ID.
        location: Id,
    },
    /// A location declared an exit pointing to itself.
    SelfExit {
        /// Location ID with the self-exit.
        location: Id,
    },
    /// A location declared two exits pointing to the same destination.
    DuplicateExit {
        /// Source location ID.
        from: Id,
        /// Duplicated destination location ID.
        to: Id,
    },
    /// An exit pointed to a destination location that does not exist in the catalog.
    UnknownExitTarget {
        /// Source location ID.
        from: Id,
        /// Missing destination location ID.
        to: Id,
    },
    /// A schedule entry referenced a location that does not exist in the catalog.
    UnknownScheduleLocation {
        /// Actor ID in the schedule entry.
        actor: Id,
        /// Missing location ID.
        location: Id,
    },
    /// A schedule entry had a `start_minute` or `end_minute` >= `1440`.
    InvalidScheduleMinute {
        /// Actor ID in the schedule entry.
        actor: Id,
        /// Field name (`start_minute` or `end_minute`).
        field: &'static str,
        /// Out-of-range minute value.
        minute: u16,
    },
    /// A schedule entry had an empty [`crate::DayMask`].
    EmptyScheduleDays {
        /// Actor ID in the schedule entry.
        actor: Id,
    },
    /// Two schedule entries for the same actor overlap on at least one `(weekday, minute)`.
    ScheduleOverlap {
        /// Actor ID with overlapping schedule entries.
        actor: Id,
        /// 0-based weekday (`0..=6`) where the overlap occurs.
        weekday: u8,
        /// Minute-of-day (`0..=1439`) where the overlap begins.
        minute: u16,
    },
    /// Two quests shared the same ID.
    DuplicateQuestId {
        /// Duplicated quest ID.
        quest: Id,
    },
    /// Two stages within the same quest shared the same ID.
    DuplicateQuestStageId {
        /// Owning quest ID.
        quest: Id,
        /// Duplicated stage ID.
        stage: Id,
    },
    /// A quest's `entry_stage` does not exist in its `stages` list.
    UnknownQuestEntryStage {
        /// Owning quest ID.
        quest: Id,
        /// Missing entry stage ID.
        entry_stage: Id,
    },
    /// A quest stage declared a self-transition (`next` contains its own ID).
    QuestSelfTransition {
        /// Owning quest ID.
        quest: Id,
        /// Stage ID referencing itself.
        stage: Id,
    },
    /// A quest stage listed the same successor stage ID more than once.
    DuplicateQuestEdge {
        /// Owning quest ID.
        quest: Id,
        /// Source stage ID.
        from_stage: Id,
        /// Duplicated successor stage ID.
        to_stage: Id,
    },
    /// A quest stage's `next` list referenced a stage ID that does not exist in the quest.
    UnknownQuestSuccessor {
        /// Owning quest ID.
        quest: Id,
        /// Source stage ID.
        from_stage: Id,
        /// Missing successor stage ID.
        to_stage: Id,
    },
    /// Two triggers shared the same ID.
    DuplicateTriggerId {
        /// Duplicated trigger ID.
        trigger: Id,
    },
    /// A `once: true` trigger did not declare a `fired_var`.
    OnceTriggerMissingFiredVar {
        /// Trigger ID.
        trigger: Id,
    },
    /// A `once: false` trigger declared an unused `fired_var`.
    NonOnceTriggerWithFiredVar {
        /// Trigger ID.
        trigger: Id,
        /// Unused variable ID.
        fired_var: Id,
    },
    /// A trigger with `cooldown_minutes > 0` did not declare a `last_fired_var`.
    CooldownTriggerMissingLastFiredVar {
        /// Trigger ID.
        trigger: Id,
        /// Declared cooldown in minutes.
        cooldown_minutes: u32,
    },
    /// A trigger with `cooldown_minutes == 0` declared an unused `last_fired_var`.
    ZeroCooldownTriggerWithLastFiredVar {
        /// Trigger ID.
        trigger: Id,
        /// Unused variable ID.
        last_fired_var: Id,
    },
    /// A trigger declared both `once: true` and `cooldown_minutes > 0`.
    ConflictingTriggerMode {
        /// Trigger ID.
        trigger: Id,
        /// Declared cooldown in minutes.
        cooldown_minutes: u32,
    },
    /// Two clues shared the same ID.
    DuplicateClueId {
        /// Duplicated clue ID.
        clue: Id,
    },
    /// A clue listed the same tag ID more than once.
    DuplicateClueTag {
        /// Owning clue ID.
        clue: Id,
        /// Duplicated tag ID.
        tag: Id,
    },
    /// Two declared `GameState` variable slots across the catalog shared the same variable ID.
    DuplicateVariableId {
        /// Colliding variable ID.
        var: Id,
        /// First owner declaring `var`.
        first_owner: VarOwner,
        /// Second owner declaring `var`.
        second_owner: VarOwner,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimitExceeded {
                kind,
                owner,
                limit,
                actual,
            } => match owner {
                Some(id) => write!(
                    f,
                    "{kind} limit of {limit} exceeded for {id} (got {actual})"
                ),
                None => write!(f, "{kind} limit of {limit} exceeded (got {actual})"),
            },
            Self::InvalidId { field, owner } => match owner {
                Some(id) => write!(f, "invalid Id(0) in {field} for {id}"),
                None => write!(f, "invalid Id(0) in {field}"),
            },
            Self::MissingLocationVar => {
                f.write_str("locations defined without a world location_var")
            }
            Self::MissingDefaultLocation => {
                f.write_str("world location_var declared without a default_location")
            }
            Self::DefaultLocationWithoutVar { default_location } => write!(
                f,
                "default_location {default_location} declared without a world location_var"
            ),
            Self::UnknownDefaultLocation { default_location } => write!(
                f,
                "default_location {default_location} is not defined in catalog locations"
            ),
            Self::DuplicateLocationId { location } => {
                write!(f, "duplicate location id {location}")
            }
            Self::SelfExit { location } => {
                write!(f, "location {location} declares a self-exit")
            }
            Self::DuplicateExit { from, to } => {
                write!(f, "duplicate exit from location {from} to {to}")
            }
            Self::UnknownExitTarget { from, to } => {
                write!(f, "exit from location {from} targets unknown location {to}")
            }
            Self::UnknownScheduleLocation { actor, location } => write!(
                f,
                "schedule entry for actor {actor} references unknown location {location}"
            ),
            Self::InvalidScheduleMinute {
                actor,
                field,
                minute,
            } => write!(
                f,
                "schedule entry for actor {actor} has invalid {field} {minute} (must be < 1440)"
            ),
            Self::EmptyScheduleDays { actor } => {
                write!(f, "schedule entry for actor {actor} has empty DayMask")
            }
            Self::ScheduleOverlap {
                actor,
                weekday,
                minute,
            } => write!(
                f,
                "overlapping schedule entries for actor {actor} on weekday {weekday} at minute {minute}"
            ),
            Self::DuplicateQuestId { quest } => write!(f, "duplicate quest id {quest}"),
            Self::DuplicateQuestStageId { quest, stage } => {
                write!(f, "duplicate stage id {stage} in quest {quest}")
            }
            Self::UnknownQuestEntryStage { quest, entry_stage } => write!(
                f,
                "entry_stage {entry_stage} is not defined in quest {quest}"
            ),
            Self::QuestSelfTransition { quest, stage } => {
                write!(f, "stage {stage} in quest {quest} transitions to itself")
            }
            Self::DuplicateQuestEdge {
                quest,
                from_stage,
                to_stage,
            } => write!(
                f,
                "duplicate transition from stage {from_stage} to {to_stage} in quest {quest}"
            ),
            Self::UnknownQuestSuccessor {
                quest,
                from_stage,
                to_stage,
            } => write!(
                f,
                "stage {from_stage} in quest {quest} references unknown successor stage {to_stage}"
            ),
            Self::DuplicateTriggerId { trigger } => write!(f, "duplicate trigger id {trigger}"),
            Self::OnceTriggerMissingFiredVar { trigger } => {
                write!(f, "once trigger {trigger} requires a fired_var")
            }
            Self::NonOnceTriggerWithFiredVar { trigger, fired_var } => write!(
                f,
                "non-once trigger {trigger} must not declare fired_var {fired_var}"
            ),
            Self::CooldownTriggerMissingLastFiredVar {
                trigger,
                cooldown_minutes,
            } => write!(
                f,
                "trigger {trigger} with cooldown {cooldown_minutes}m requires a last_fired_var"
            ),
            Self::ZeroCooldownTriggerWithLastFiredVar {
                trigger,
                last_fired_var,
            } => write!(
                f,
                "trigger {trigger} with zero cooldown must not declare last_fired_var {last_fired_var}"
            ),
            Self::ConflictingTriggerMode {
                trigger,
                cooldown_minutes,
            } => write!(
                f,
                "trigger {trigger} cannot combine once=true with cooldown_minutes={cooldown_minutes}"
            ),
            Self::DuplicateClueId { clue } => write!(f, "duplicate clue id {clue}"),
            Self::DuplicateClueTag { clue, tag } => {
                write!(f, "duplicate tag {tag} on clue {clue}")
            }
            Self::DuplicateVariableId {
                var,
                first_owner,
                second_owner,
            } => write!(
                f,
                "duplicate variable id {var}: shared by {first_owner} and {second_owner}"
            ),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Identifies which live-state world field caused a runtime error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorldField {
    /// The player's current location variable.
    PlayerLocation,
    /// A quest's current stage variable.
    QuestStage(Id),
    /// A trigger's `fired_var`.
    TriggerFired(Id),
    /// A trigger's `last_fired_var`.
    TriggerLastFired(Id),
}

impl fmt::Display for WorldField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlayerLocation => f.write_str("player location"),
            Self::QuestStage(quest) => write!(f, "quest {quest} stage"),
            Self::TriggerFired(trigger) => write!(f, "trigger {trigger} fired"),
            Self::TriggerLastFired(trigger) => write!(f, "trigger {trigger} last_fired"),
        }
    }
}

/// Runtime error returned by live-state operations over [`vn_state::GameState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    /// Caller supplied [`Id::INVALID`] (`0`) as an argument.
    InvalidId {
        /// Parameter name carrying the invalid ID.
        field: &'static str,
    },
    /// A location or travel operation was called on a catalog with no locations configured.
    LocationsNotConfigured,
    /// The requested location ID does not exist in the catalog.
    UnknownLocation {
        /// Requested location ID.
        location: Id,
    },
    /// The requested clue ID does not exist in the catalog.
    UnknownClue {
        /// Requested clue ID.
        clue: Id,
    },
    /// A clue ID stored in `GameState` does not exist in the catalog.
    UnknownStoredClue {
        /// Stored clue ID.
        clue: Id,
    },
    /// The requested quest ID does not exist in the catalog.
    UnknownQuest {
        /// Requested quest ID.
        quest: Id,
    },
    /// The requested stage ID does not exist in the quest.
    UnknownQuestStage {
        /// Owning quest ID.
        quest: Id,
        /// Requested stage ID.
        stage: Id,
    },
    /// No direct exit exists from `from` to `to`.
    NoExit {
        /// Current location ID.
        from: Id,
        /// Target location ID.
        to: Id,
    },
    /// The direct exit from `from` to `to` exists but its unlock condition evaluated to `false`.
    ExitLocked {
        /// Current location ID.
        from: Id,
        /// Target location ID.
        to: Id,
    },
    /// Evaluating an exit's unlock condition failed with a [`vn_core::Error`].
    ExitConditionError {
        /// Source location ID.
        from: Id,
        /// Destination location ID.
        to: Id,
        /// Underlying `vn-core` evaluation error.
        source: vn_core::Error,
    },
    /// Advancing the simulation clock during travel would overflow `u64`.
    ClockOverflow {
        /// Current total elapsed minutes.
        current_minute: u64,
        /// Travel minutes requested.
        add_minutes: u64,
    },
    /// Advancing a quest from `current_stage` to `target_stage` is not a declared edge
    /// (including attempts to advance from a terminal stage).
    IllegalQuestTransition {
        /// Owning quest ID.
        quest: Id,
        /// Current quest stage ID.
        current_stage: Id,
        /// Requested target stage ID.
        target_stage: Id,
    },
    /// Evaluating a trigger's condition failed with a [`vn_core::Error`].
    TriggerConditionError {
        /// Trigger ID whose condition failed.
        trigger: Id,
        /// Underlying `vn-core` evaluation error.
        source: vn_core::Error,
    },
    /// Recording a trigger's `last_fired_var` failed because `clock.total_minutes()` exceeds `i64::MAX`.
    ClockTimestampOutOfRange {
        /// Trigger ID.
        trigger: Id,
        /// Current total elapsed minutes.
        current_minute: u64,
    },
    /// The variable backing a world field is absent from [`vn_state::GameState`].
    NotInitialized {
        /// Missing field.
        field: WorldField,
        /// Backing variable ID.
        var: Id,
    },
    /// During state validation, some world variables were present and others were missing.
    PartiallyInitialized {
        /// Missing `(field, var)` pairs in deterministic order.
        missing: Vec<(WorldField, Id)>,
        /// Number of world variables present.
        present_count: usize,
        /// Total number of world variables declared by the catalog.
        expected_count: usize,
    },
    /// Underlying [`vn_core::Error`] from [`vn_state::GameState`] access (e.g. type mismatch).
    StateError {
        /// Field being accessed.
        field: WorldField,
        /// Backing variable ID.
        var: Id,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// Stored integer cannot be converted to a valid non-zero `u32` [`Id`].
    InvalidStoredId {
        /// Field being read.
        field: WorldField,
        /// Backing variable ID.
        var: Id,
        /// Raw `i64` stored in `GameState`.
        raw_value: i64,
    },
    /// Stored player location ID is valid as an [`Id`] but not defined in the catalog.
    UnknownStoredLocation {
        /// Backing variable ID.
        var: Id,
        /// Stored location ID.
        location: Id,
    },
    /// Stored quest stage ID is valid as an [`Id`] but not defined on the quest.
    UnknownStoredQuestStage {
        /// Owning quest ID.
        quest: Id,
        /// Backing variable ID.
        var: Id,
        /// Stored stage ID.
        stage: Id,
    },
    /// Stored `last_fired_var` integer is negative or lies in the future relative to the clock.
    InvalidLastFiredTimestamp {
        /// Owning trigger ID.
        trigger: Id,
        /// Backing variable ID.
        var: Id,
        /// Corrupt stored timestamp.
        stored_value: i64,
        /// Current clock total minutes.
        current_minute: u64,
    },
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId { field } => write!(f, "invalid Id(0) supplied for {field}"),
            Self::LocationsNotConfigured => {
                f.write_str("world catalog has no locations configured")
            }
            Self::UnknownLocation { location } => write!(f, "unknown location {location}"),
            Self::UnknownClue { clue } => write!(f, "unknown clue {clue}"),
            Self::UnknownStoredClue { clue } => {
                write!(f, "corrupt state: stored clue {clue} is not defined in catalog")
            }
            Self::UnknownQuest { quest } => write!(f, "unknown quest {quest}"),
            Self::UnknownQuestStage { quest, stage } => {
                write!(f, "unknown stage {stage} for quest {quest}")
            }
            Self::NoExit { from, to } => {
                write!(f, "no direct exit from location {from} to {to}")
            }
            Self::ExitLocked { from, to } => {
                write!(f, "exit from location {from} to {to} is locked")
            }
            Self::ExitConditionError { from, to, source } => write!(
                f,
                "error evaluating condition on exit {from} -> {to}: {source}"
            ),
            Self::ClockOverflow {
                current_minute,
                add_minutes,
            } => write!(
                f,
                "clock overflow advancing {current_minute} by {add_minutes} minutes"
            ),
            Self::IllegalQuestTransition {
                quest,
                current_stage,
                target_stage,
            } => write!(
                f,
                "illegal quest {quest} transition from stage {current_stage} to {target_stage}"
            ),
            Self::TriggerConditionError { trigger, source } => write!(
                f,
                "error evaluating condition on trigger {trigger}: {source}"
            ),
            Self::ClockTimestampOutOfRange {
                trigger,
                current_minute,
            } => write!(
                f,
                "clock minute {current_minute} exceeds i64::MAX for trigger {trigger} last_fired_var"
            ),
            Self::NotInitialized { field, var } => {
                write!(f, "{field} (var {var}) is not initialized in game state")
            }
            Self::PartiallyInitialized {
                missing,
                present_count,
                expected_count,
            } => write!(
                f,
                "world state is partially initialized ({present_count}/{expected_count} vars present; {} missing)",
                missing.len()
            ),
            Self::StateError { field, var, source } => {
                write!(f, "state error accessing {field} (var {var}): {source}")
            }
            Self::InvalidStoredId {
                field,
                var,
                raw_value,
            } => write!(f, "invalid stored id {raw_value} for {field} (var {var})"),
            Self::UnknownStoredLocation { var, location } => write!(
                f,
                "corrupt state: stored location {location} (var {var}) is not defined in catalog"
            ),
            Self::UnknownStoredQuestStage { quest, var, stage } => write!(
                f,
                "corrupt state: stored stage {stage} (var {var}) is not defined on quest {quest}"
            ),
            Self::InvalidLastFiredTimestamp {
                trigger,
                var,
                stored_value,
                current_minute,
            } => write!(
                f,
                "corrupt state: trigger {trigger} last_fired_var (var {var}) has timestamp {stored_value} invalid for clock minute {current_minute}"
            ),
        }
    }
}

impl std::error::Error for WorldError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ExitConditionError { source, .. }
            | Self::TriggerConditionError { source, .. }
            | Self::StateError { source, .. } => Some(source),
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
                kind: WorldLimitKind::Locations,
                owner: None,
                limit: 512,
                actual: 513,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::ExitsPerLocation,
                owner: Some(id(1)),
                limit: 32,
                actual: 33,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::ScheduleEntries,
                owner: None,
                limit: 4096,
                actual: 4097,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::Quests,
                owner: None,
                limit: 512,
                actual: 513,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::StagesPerQuest,
                owner: Some(id(2)),
                limit: 64,
                actual: 65,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::Triggers,
                owner: None,
                limit: 1024,
                actual: 1025,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::Clues,
                owner: None,
                limit: 512,
                actual: 513,
            },
            CatalogError::LimitExceeded {
                kind: WorldLimitKind::TagsPerClue,
                owner: Some(id(3)),
                limit: 32,
                actual: 33,
            },
            CatalogError::DuplicateClueId { clue: id(3) },
            CatalogError::DuplicateClueTag {
                clue: id(3),
                tag: id(4),
            },
            CatalogError::InvalidId {
                field: "location.id",
                owner: None,
            },
            CatalogError::InvalidId {
                field: "exit.to",
                owner: Some(id(1)),
            },
            CatalogError::MissingLocationVar,
            CatalogError::MissingDefaultLocation,
            CatalogError::DefaultLocationWithoutVar {
                default_location: id(1),
            },
            CatalogError::UnknownDefaultLocation {
                default_location: id(1),
            },
            CatalogError::DuplicateLocationId { location: id(1) },
            CatalogError::SelfExit { location: id(1) },
            CatalogError::DuplicateExit {
                from: id(1),
                to: id(2),
            },
            CatalogError::UnknownExitTarget {
                from: id(1),
                to: id(9),
            },
            CatalogError::UnknownScheduleLocation {
                actor: id(1),
                location: id(9),
            },
            CatalogError::InvalidScheduleMinute {
                actor: id(1),
                field: "start_minute",
                minute: 1440,
            },
            CatalogError::EmptyScheduleDays { actor: id(1) },
            CatalogError::ScheduleOverlap {
                actor: id(1),
                weekday: 0,
                minute: 600,
            },
            CatalogError::DuplicateQuestId { quest: id(1) },
            CatalogError::DuplicateQuestStageId {
                quest: id(1),
                stage: id(2),
            },
            CatalogError::UnknownQuestEntryStage {
                quest: id(1),
                entry_stage: id(9),
            },
            CatalogError::QuestSelfTransition {
                quest: id(1),
                stage: id(2),
            },
            CatalogError::DuplicateQuestEdge {
                quest: id(1),
                from_stage: id(2),
                to_stage: id(3),
            },
            CatalogError::UnknownQuestSuccessor {
                quest: id(1),
                from_stage: id(2),
                to_stage: id(9),
            },
            CatalogError::DuplicateTriggerId { trigger: id(1) },
            CatalogError::OnceTriggerMissingFiredVar { trigger: id(1) },
            CatalogError::NonOnceTriggerWithFiredVar {
                trigger: id(1),
                fired_var: id(2),
            },
            CatalogError::CooldownTriggerMissingLastFiredVar {
                trigger: id(1),
                cooldown_minutes: 30,
            },
            CatalogError::ZeroCooldownTriggerWithLastFiredVar {
                trigger: id(1),
                last_fired_var: id(2),
            },
            CatalogError::ConflictingTriggerMode {
                trigger: id(1),
                cooldown_minutes: 30,
            },
            CatalogError::DuplicateVariableId {
                var: id(10),
                first_owner: VarOwner::PlayerLocation,
                second_owner: VarOwner::QuestStage { quest: id(1) },
            },
            CatalogError::DuplicateVariableId {
                var: id(11),
                first_owner: VarOwner::TriggerFired { trigger: id(1) },
                second_owner: VarOwner::TriggerLastFired { trigger: id(2) },
            },
        ];

        for err in cases {
            assert!(!err.to_string().is_empty());
            assert!(err.source().is_none());
        }
    }

    #[test]
    fn world_error_display_and_source_cover_all_variants() {
        let with_source = [
            WorldError::ExitConditionError {
                from: id(1),
                to: id(2),
                source: vn_core::Error::DivisionByZero,
            },
            WorldError::TriggerConditionError {
                trigger: id(1),
                source: vn_core::Error::UnknownVariable { id: id(5) },
            },
            WorldError::StateError {
                field: WorldField::PlayerLocation,
                var: id(10),
                source: vn_core::Error::IntegerOverflow,
            },
        ];
        for err in with_source {
            assert!(err.source().is_some());
            assert!(!err.to_string().is_empty());
        }

        let without_source = [
            WorldError::InvalidId { field: "to" },
            WorldError::LocationsNotConfigured,
            WorldError::UnknownLocation { location: id(1) },
            WorldError::UnknownClue { clue: id(1) },
            WorldError::UnknownStoredClue { clue: id(9) },
            WorldError::UnknownQuest { quest: id(1) },
            WorldError::UnknownQuestStage {
                quest: id(1),
                stage: id(2),
            },
            WorldError::NoExit {
                from: id(1),
                to: id(2),
            },
            WorldError::ExitLocked {
                from: id(1),
                to: id(2),
            },
            WorldError::ClockOverflow {
                current_minute: u64::MAX,
                add_minutes: 5,
            },
            WorldError::IllegalQuestTransition {
                quest: id(1),
                current_stage: id(2),
                target_stage: id(3),
            },
            WorldError::ClockTimestampOutOfRange {
                trigger: id(1),
                current_minute: u64::MAX,
            },
            WorldError::NotInitialized {
                field: WorldField::QuestStage(id(1)),
                var: id(10),
            },
            WorldError::PartiallyInitialized {
                missing: vec![
                    (WorldField::TriggerFired(id(1)), id(11)),
                    (WorldField::TriggerLastFired(id(2)), id(12)),
                ],
                present_count: 1,
                expected_count: 3,
            },
            WorldError::InvalidStoredId {
                field: WorldField::PlayerLocation,
                var: id(10),
                raw_value: 0,
            },
            WorldError::UnknownStoredLocation {
                var: id(10),
                location: id(99),
            },
            WorldError::UnknownStoredQuestStage {
                quest: id(1),
                var: id(11),
                stage: id(99),
            },
            WorldError::InvalidLastFiredTimestamp {
                trigger: id(1),
                var: id(12),
                stored_value: -1,
                current_minute: 100,
            },
        ];
        for err in without_source {
            assert!(err.source().is_none());
            assert!(!err.to_string().is_empty());
        }
    }
}
