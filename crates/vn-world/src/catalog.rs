//! Immutable, validated world content definitions and [`WorldCatalog`].

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use vn_core::{
    BinOp, BuiltinFn, Expr, Id, NodeId, NodeKind, StateHasher, UnaryOp, MINUTES_PER_DAY,
};

use crate::error::{CatalogError, VarOwner, WorldLimitKind};
use crate::time::{DayMask, DAYS_PER_WEEK};

/// Domain separation tag for [`WorldCatalog::content_hash`].
const WORLD_CATALOG_HASH_DOMAIN: &[u8] = b"vn-world:WorldCatalog:v1";

/// Maximum number of locations permitted in a single [`WorldCatalog`].
pub const MAX_LOCATIONS: usize = 512;

/// Maximum number of directed exits permitted on a single location.
pub const MAX_EXITS_PER_LOCATION: usize = 32;

/// Maximum number of schedule entries permitted in a single [`WorldCatalog`].
pub const MAX_SCHEDULE_ENTRIES: usize = 4_096;

/// Maximum number of quests permitted in a single [`WorldCatalog`].
pub const MAX_QUESTS: usize = 512;

/// Maximum number of stages permitted on a single quest.
pub const MAX_STAGES_PER_QUEST: usize = 64;

/// Maximum number of condition triggers permitted in a single [`WorldCatalog`].
pub const MAX_TRIGGERS: usize = 1_024;

/// Maximum number of clues permitted in a single [`WorldCatalog`].
pub const MAX_CLUES: usize = 512;

/// Maximum number of tags permitted on a single [`ClueDef`].
pub const MAX_TAGS_PER_CLUE: usize = 32;

/// A directed travel edge from one location to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitDef {
    /// Destination location ID (must exist in the catalog and differ from the source location).
    pub to: Id,
    /// Travel time cost in logical minutes.
    pub minutes: u32,
    /// Optional boolean unlock condition evaluated against [`vn_state::GameState`].
    pub condition: Option<Expr>,
}

/// An immutable world location definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationDef {
    /// Unique location identifier.
    pub id: Id,
    /// Opaque localization key for the location's display name.
    pub name_key: Id,
    /// Optional opaque media asset ID for the location's background.
    pub background_asset: Option<Id>,
    /// Directed outgoing exits (canonicalized in ascending `to` ID order inside [`WorldCatalog`]).
    pub exits: Vec<ExitDef>,
}

impl LocationDef {
    /// Looks up a direct outgoing exit to `to` by binary search on canonicalized exits.
    #[must_use]
    pub fn find_exit(&self, to: Id) -> Option<&ExitDef> {
        self.exits
            .binary_search_by_key(&to, |e| e.to)
            .ok()
            .map(|idx| &self.exits[idx])
    }
}

/// A recurring time-of-day schedule window placing an opaque actor at a location.
///
/// Interval semantics:
/// - Both `start_minute` and `end_minute` must be `< 1440` (`0..=1439`).
/// - When `start_minute < end_minute`: active on each weekday `d` in `days` during
///   the half-open window `[start_minute, end_minute)`.
/// - When `start_minute >= end_minute`: active on each weekday `d` in `days` during
///   `[start_minute, 1440)`, plus (when `end_minute > 0`) on the following weekday
///   `(d + 1) % 7` during `[0, end_minute)`. In particular, `start_minute == 0` and
///   `end_minute == 0` represents a full 24-hour day `[0, 1440)` on every weekday in `days`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScheduleEntry {
    /// Opaque actor identifier (validated as non-zero; cross-checked against `vn-actor` by `vn-tools`/`vn-runtime`).
    pub actor: Id,
    /// Location identifier (must exist in the catalog).
    pub location: Id,
    /// Inclusive window start minute-of-day (`0..=1439`).
    pub start_minute: u16,
    /// Exclusive window end minute-of-day (`0..=1439`).
    pub end_minute: u16,
    /// Non-empty 7-day weekday bitmask (`day 0 = weekday 0`).
    pub days: DayMask,
}

impl ScheduleEntry {
    /// Returns `true` if this schedule entry is active at `(weekday, minute_of_day)`.
    #[must_use]
    pub const fn is_active(&self, weekday: u8, minute_of_day: u16) -> bool {
        if weekday >= DAYS_PER_WEEK || minute_of_day >= MINUTES_PER_DAY as u16 {
            return false;
        }
        if self.start_minute < self.end_minute {
            self.days.contains(weekday)
                && minute_of_day >= self.start_minute
                && minute_of_day < self.end_minute
        } else {
            let same_day = self.days.contains(weekday) && minute_of_day >= self.start_minute;
            let prev_weekday = (weekday + DAYS_PER_WEEK - 1) % DAYS_PER_WEEK;
            let wrapped_tail = self.end_minute > 0
                && self.days.contains(prev_weekday)
                && minute_of_day < self.end_minute;
            same_day || wrapped_tail
        }
    }
}

/// A single stage node in a quest's directed stage graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QuestStage {
    /// Stage identifier (unique within its owning quest).
    pub id: Id,
    /// Opaque localization key for the stage title.
    pub title_key: Id,
    /// Optional opaque localization key for the current objective text.
    pub objective_key: Option<Id>,
    /// Allowed successor stage IDs (empty = terminal stage; canonicalized in ascending [`Id`] order).
    pub next: Vec<Id>,
}

impl QuestStage {
    /// Returns `true` if this stage has no outgoing transitions.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        self.next.is_empty()
    }

    /// Returns `true` if `target` is a declared outgoing transition from this stage.
    #[must_use]
    pub fn can_transition_to(&self, target: Id) -> bool {
        self.next.binary_search(&target).is_ok()
    }
}

/// An immutable quest definition backed by a `GameState` [`vn_core::Value::Id`] stage variable.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QuestDef {
    /// Unique quest identifier.
    pub id: Id,
    /// Opaque localization key for the quest title.
    pub title_key: Id,
    /// Backing `GameState` variable ID storing the current stage [`Id`] (unique across catalog).
    pub stage_var: Id,
    /// Initial stage ID written during initialization (must exist in `stages`).
    pub entry_stage: Id,
    /// Stage graph nodes (canonicalized in ascending `id` order inside [`WorldCatalog`]).
    pub stages: Vec<QuestStage>,
}

impl QuestDef {
    /// Looks up a stage definition by ID using binary search on canonicalized stages.
    #[must_use]
    pub fn find_stage(&self, stage: Id) -> Option<&QuestStage> {
        self.stages
            .binary_search_by_key(&stage, |s| s.id)
            .ok()
            .map(|idx| &self.stages[idx])
    }
}

/// A condition trigger that emits an opaque host command when its condition holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerDef {
    /// Unique trigger identifier (triggers evaluate in ascending `id` order).
    pub id: Id,
    /// Boolean condition evaluated against [`vn_state::GameState`].
    pub condition: Expr,
    /// If `true`, the trigger fires at most once (requires `fired_var: Some(_)` and `cooldown_minutes == 0`).
    pub once: bool,
    /// Backing `GameState` boolean variable tracking whether a `once` trigger has fired.
    pub fired_var: Option<Id>,
    /// Minimum elapsed logical minutes between consecutive fires (`> 0` requires `last_fired_var: Some(_)` and `once == false`).
    pub cooldown_minutes: u32,
    /// Backing `GameState` variable (`Value::Null` = never fired, `Value::Int(minute)` = last fired minute).
    pub last_fired_var: Option<Id>,
    /// Opaque host command ID emitted when the trigger fires (`vn-runtime` executes it).
    pub command: Id,
}

/// An immutable clue/evidence definition registered in [`WorldCatalog`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClueDef {
    /// Unique clue identifier.
    pub id: Id,
    /// Opaque localization key for the clue's title.
    pub title_key: Id,
    /// Opaque localization key for the clue's body/description.
    pub body_key: Id,
    /// Categorization tag identifiers (canonicalized in ascending [`Id`] order inside [`WorldCatalog`]).
    pub tags: Vec<Id>,
}

impl ClueDef {
    /// Returns `true` if `tag` is attached to this clue (binary search on canonicalized tags).
    #[must_use]
    pub fn has_tag(&self, tag: Id) -> bool {
        self.tags.binary_search(&tag).is_ok()
    }
}

/// Fluent builder for constructing a validated [`WorldCatalog`].
#[derive(Debug, Clone, Default)]
pub struct WorldCatalogBuilder {
    location_var: Option<Id>,
    default_location: Option<Id>,
    locations: Vec<LocationDef>,
    schedules: Vec<ScheduleEntry>,
    quests: Vec<QuestDef>,
    triggers: Vec<TriggerDef>,
    clues: Vec<ClueDef>,
}

impl WorldCatalogBuilder {
    /// Creates an empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the `GameState` variable ID that stores the player's current location.
    #[must_use]
    pub fn location_var(mut self, var: Id) -> Self {
        self.location_var = Some(var);
        self
    }

    /// Sets the player's initial default location ID.
    #[must_use]
    pub fn default_location(mut self, location: Id) -> Self {
        self.default_location = Some(location);
        self
    }

    /// Appends a location definition in a fluent builder chain.
    #[must_use]
    pub fn with_location(mut self, location: LocationDef) -> Self {
        self.locations.push(location);
        self
    }

    /// Appends a location definition by mutable reference.
    pub fn push_location(&mut self, location: LocationDef) -> &mut Self {
        self.locations.push(location);
        self
    }

    /// Appends a schedule entry in a fluent builder chain.
    #[must_use]
    pub fn with_schedule(mut self, entry: ScheduleEntry) -> Self {
        self.schedules.push(entry);
        self
    }

    /// Appends a schedule entry by mutable reference.
    pub fn push_schedule(&mut self, entry: ScheduleEntry) -> &mut Self {
        self.schedules.push(entry);
        self
    }

    /// Appends a quest definition in a fluent builder chain.
    #[must_use]
    pub fn with_quest(mut self, quest: QuestDef) -> Self {
        self.quests.push(quest);
        self
    }

    /// Appends a quest definition by mutable reference.
    pub fn push_quest(&mut self, quest: QuestDef) -> &mut Self {
        self.quests.push(quest);
        self
    }

    /// Appends a trigger definition in a fluent builder chain.
    #[must_use]
    pub fn with_trigger(mut self, trigger: TriggerDef) -> Self {
        self.triggers.push(trigger);
        self
    }

    /// Appends a trigger definition by mutable reference.
    pub fn push_trigger(&mut self, trigger: TriggerDef) -> &mut Self {
        self.triggers.push(trigger);
        self
    }

    /// Appends a clue definition in a fluent builder chain.
    #[must_use]
    pub fn with_clue(mut self, clue: ClueDef) -> Self {
        self.clues.push(clue);
        self
    }

    /// Appends a clue definition by mutable reference.
    pub fn push_clue(&mut self, clue: ClueDef) -> &mut Self {
        self.clues.push(clue);
        self
    }

    /// Validates all definitions and builds an immutable [`WorldCatalog`].
    pub fn build(self) -> Result<WorldCatalog, CatalogError> {
        WorldCatalog::from_parts_with_clues(
            self.location_var,
            self.default_location,
            self.locations,
            self.schedules,
            self.quests,
            self.triggers,
            self.clues,
        )
    }
}

/// Validated, immutable catalog of world locations, schedules, quests, and triggers.
///
/// # Canonicalization & Determinism
/// Internally, locations, exits (by `to`), quests, stages (by `id`), stage `next`
/// lists, triggers, and schedule entries are stored in canonical ascending order.
/// [`WorldCatalog::content_hash`] hashes all semantic fields (excluding `Expr`
/// byte spans) in canonical order, making it completely independent of definition
/// insertion order.
///
/// An empty catalog ([`WorldCatalog::empty`]) is valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCatalog {
    location_var: Option<Id>,
    default_location: Option<Id>,
    locations: BTreeMap<Id, LocationDef>,
    schedules: Vec<ScheduleEntry>,
    schedules_by_actor: BTreeMap<Id, Vec<ScheduleEntry>>,
    quests: BTreeMap<Id, QuestDef>,
    triggers: BTreeMap<Id, TriggerDef>,
    clues: BTreeMap<Id, ClueDef>,
    owned_vars: Vec<Id>,
    condition_vars: Vec<Id>,
    referenced_vars: Vec<Id>,
    content_hash: u64,
}

impl WorldCatalog {
    /// Creates an empty, valid [`WorldCatalog`] with no locations, schedules, quests, or triggers.
    #[must_use]
    pub fn empty() -> Self {
        let locations = BTreeMap::new();
        let schedules = Vec::new();
        let quests = BTreeMap::new();
        let triggers = BTreeMap::new();
        let clues = BTreeMap::new();
        let content_hash = compute_content_hash(
            None, None, &locations, &schedules, &quests, &triggers, &clues,
        );
        Self {
            location_var: None,
            default_location: None,
            locations,
            schedules,
            schedules_by_actor: BTreeMap::new(),
            quests,
            triggers,
            clues,
            owned_vars: Vec::new(),
            condition_vars: Vec::new(),
            referenced_vars: Vec::new(),
            content_hash,
        }
    }

    /// Returns a new [`WorldCatalogBuilder`].
    #[must_use]
    pub fn builder() -> WorldCatalogBuilder {
        WorldCatalogBuilder::new()
    }

    /// Validates and canonicalizes raw world definitions (without clues) into an immutable [`WorldCatalog`].
    pub fn from_parts(
        location_var: Option<Id>,
        default_location: Option<Id>,
        raw_locations: Vec<LocationDef>,
        raw_schedules: Vec<ScheduleEntry>,
        raw_quests: Vec<QuestDef>,
        raw_triggers: Vec<TriggerDef>,
    ) -> Result<Self, CatalogError> {
        Self::from_parts_with_clues(
            location_var,
            default_location,
            raw_locations,
            raw_schedules,
            raw_quests,
            raw_triggers,
            Vec::new(),
        )
    }

    /// Validates and canonicalizes raw world definitions (including clues) into an immutable [`WorldCatalog`].
    pub fn from_parts_with_clues(
        location_var: Option<Id>,
        default_location: Option<Id>,
        raw_locations: Vec<LocationDef>,
        raw_schedules: Vec<ScheduleEntry>,
        raw_quests: Vec<QuestDef>,
        raw_triggers: Vec<TriggerDef>,
        raw_clues: Vec<ClueDef>,
    ) -> Result<Self, CatalogError> {
        // 1. Check top-level collection caps before allocation/indexing.
        if raw_locations.len() > MAX_LOCATIONS {
            return Err(CatalogError::LimitExceeded {
                kind: WorldLimitKind::Locations,
                owner: None,
                limit: MAX_LOCATIONS,
                actual: raw_locations.len(),
            });
        }
        if raw_schedules.len() > MAX_SCHEDULE_ENTRIES {
            return Err(CatalogError::LimitExceeded {
                kind: WorldLimitKind::ScheduleEntries,
                owner: None,
                limit: MAX_SCHEDULE_ENTRIES,
                actual: raw_schedules.len(),
            });
        }
        if raw_quests.len() > MAX_QUESTS {
            return Err(CatalogError::LimitExceeded {
                kind: WorldLimitKind::Quests,
                owner: None,
                limit: MAX_QUESTS,
                actual: raw_quests.len(),
            });
        }
        if raw_triggers.len() > MAX_TRIGGERS {
            return Err(CatalogError::LimitExceeded {
                kind: WorldLimitKind::Triggers,
                owner: None,
                limit: MAX_TRIGGERS,
                actual: raw_triggers.len(),
            });
        }
        if raw_clues.len() > MAX_CLUES {
            return Err(CatalogError::LimitExceeded {
                kind: WorldLimitKind::Clues,
                owner: None,
                limit: MAX_CLUES,
                actual: raw_clues.len(),
            });
        }

        let mut var_owners: BTreeMap<Id, VarOwner> = BTreeMap::new();
        let mut cond_var_set: BTreeSet<Id> = BTreeSet::new();

        // 2. Validate location_var / default_location pairing.
        match (location_var, default_location) {
            (Some(loc_var), Some(def_loc)) => {
                require_valid_id(loc_var, "world.location_var", None)?;
                require_valid_id(def_loc, "world.default_location", None)?;
                register_var(&mut var_owners, loc_var, VarOwner::PlayerLocation)?;
            }
            (Some(loc_var), None) => {
                require_valid_id(loc_var, "world.location_var", None)?;
                return Err(CatalogError::MissingDefaultLocation);
            }
            (None, Some(def_loc)) => {
                require_valid_id(def_loc, "world.default_location", None)?;
                return Err(CatalogError::DefaultLocationWithoutVar {
                    default_location: def_loc,
                });
            }
            (None, None) => {
                if !raw_locations.is_empty() {
                    return Err(CatalogError::MissingLocationVar);
                }
            }
        }

        // 3. Validate locations (first pass: IDs, per-location exit caps, self-exits, duplicate exits).
        let mut locations: BTreeMap<Id, LocationDef> = BTreeMap::new();
        for mut loc in raw_locations {
            require_valid_id(loc.id, "location.id", None)?;
            if locations.contains_key(&loc.id) {
                return Err(CatalogError::DuplicateLocationId { location: loc.id });
            }
            let loc_id = loc.id;
            require_valid_id(loc.name_key, "location.name_key", Some(loc_id))?;
            if let Some(bg) = loc.background_asset {
                require_valid_id(bg, "location.background_asset", Some(loc_id))?;
            }
            if loc.exits.len() > MAX_EXITS_PER_LOCATION {
                return Err(CatalogError::LimitExceeded {
                    kind: WorldLimitKind::ExitsPerLocation,
                    owner: Some(loc_id),
                    limit: MAX_EXITS_PER_LOCATION,
                    actual: loc.exits.len(),
                });
            }
            let mut seen_targets = BTreeSet::new();
            for exit in &loc.exits {
                require_valid_id(exit.to, "exit.to", Some(loc_id))?;
                if exit.to == loc_id {
                    return Err(CatalogError::SelfExit { location: loc_id });
                }
                if !seen_targets.insert(exit.to) {
                    return Err(CatalogError::DuplicateExit {
                        from: loc_id,
                        to: exit.to,
                    });
                }
                if let Some(expr) = &exit.condition {
                    for var_id in expr.referenced_vars() {
                        require_valid_id(var_id, "exit.condition.var", Some(loc_id))?;
                        cond_var_set.insert(var_id);
                    }
                }
            }
            loc.exits.sort_by_key(|e| e.to);
            locations.insert(loc_id, loc);
        }

        // 4. Validate default_location and all exit targets exist in `locations`.
        if let Some(def_loc) = default_location {
            if !locations.contains_key(&def_loc) {
                return Err(CatalogError::UnknownDefaultLocation {
                    default_location: def_loc,
                });
            }
        }
        for loc in locations.values() {
            for exit in &loc.exits {
                if !locations.contains_key(&exit.to) {
                    return Err(CatalogError::UnknownExitTarget {
                        from: loc.id,
                        to: exit.to,
                    });
                }
            }
        }

        // 5. Validate schedules (IDs, locations, minute bounds, non-empty days, no per-actor overlaps).
        let mut schedules_by_actor: BTreeMap<Id, Vec<ScheduleEntry>> = BTreeMap::new();
        for entry in raw_schedules {
            require_valid_id(entry.actor, "schedule.actor", None)?;
            require_valid_id(entry.location, "schedule.location", Some(entry.actor))?;
            if !locations.contains_key(&entry.location) {
                return Err(CatalogError::UnknownScheduleLocation {
                    actor: entry.actor,
                    location: entry.location,
                });
            }
            if entry.start_minute >= MINUTES_PER_DAY as u16 {
                return Err(CatalogError::InvalidScheduleMinute {
                    actor: entry.actor,
                    field: "start_minute",
                    minute: entry.start_minute,
                });
            }
            if entry.end_minute >= MINUTES_PER_DAY as u16 {
                return Err(CatalogError::InvalidScheduleMinute {
                    actor: entry.actor,
                    field: "end_minute",
                    minute: entry.end_minute,
                });
            }
            if entry.days.is_empty() {
                return Err(CatalogError::EmptyScheduleDays { actor: entry.actor });
            }
            schedules_by_actor
                .entry(entry.actor)
                .or_default()
                .push(entry);
        }

        let mut schedules = Vec::new();
        for (&actor, entries) in &mut schedules_by_actor {
            validate_actor_schedule_non_overlapping(actor, entries)?;
            entries.sort_by_key(|e| (e.start_minute, e.end_minute, e.days.bits(), e.location));
            schedules.extend_from_slice(entries);
        }

        // 6. Validate quests (IDs, stage vars, stages, entry_stage, successors, no duplicates/self-edges).
        let mut quests: BTreeMap<Id, QuestDef> = BTreeMap::new();
        for mut quest in raw_quests {
            require_valid_id(quest.id, "quest.id", None)?;
            if quests.contains_key(&quest.id) {
                return Err(CatalogError::DuplicateQuestId { quest: quest.id });
            }
            let quest_id = quest.id;
            require_valid_id(quest.title_key, "quest.title_key", Some(quest_id))?;
            require_valid_id(quest.stage_var, "quest.stage_var", Some(quest_id))?;
            require_valid_id(quest.entry_stage, "quest.entry_stage", Some(quest_id))?;
            register_var(
                &mut var_owners,
                quest.stage_var,
                VarOwner::QuestStage { quest: quest_id },
            )?;

            if quest.stages.len() > MAX_STAGES_PER_QUEST {
                return Err(CatalogError::LimitExceeded {
                    kind: WorldLimitKind::StagesPerQuest,
                    owner: Some(quest_id),
                    limit: MAX_STAGES_PER_QUEST,
                    actual: quest.stages.len(),
                });
            }

            let mut stage_ids = BTreeSet::new();
            for stage in &mut quest.stages {
                require_valid_id(stage.id, "stage.id", Some(quest_id))?;
                require_valid_id(stage.title_key, "stage.title_key", Some(quest_id))?;
                if let Some(obj) = stage.objective_key {
                    require_valid_id(obj, "stage.objective_key", Some(quest_id))?;
                }
                if !stage_ids.insert(stage.id) {
                    return Err(CatalogError::DuplicateQuestStageId {
                        quest: quest_id,
                        stage: stage.id,
                    });
                }
                let mut seen_next = BTreeSet::new();
                for &succ in &stage.next {
                    require_valid_id(succ, "stage.next", Some(quest_id))?;
                    if succ == stage.id {
                        return Err(CatalogError::QuestSelfTransition {
                            quest: quest_id,
                            stage: stage.id,
                        });
                    }
                    if !seen_next.insert(succ) {
                        return Err(CatalogError::DuplicateQuestEdge {
                            quest: quest_id,
                            from_stage: stage.id,
                            to_stage: succ,
                        });
                    }
                }
                stage.next.sort();
            }

            if !stage_ids.contains(&quest.entry_stage) {
                return Err(CatalogError::UnknownQuestEntryStage {
                    quest: quest_id,
                    entry_stage: quest.entry_stage,
                });
            }
            for stage in &quest.stages {
                for &succ in &stage.next {
                    if !stage_ids.contains(&succ) {
                        return Err(CatalogError::UnknownQuestSuccessor {
                            quest: quest_id,
                            from_stage: stage.id,
                            to_stage: succ,
                        });
                    }
                }
            }
            quest.stages.sort_by_key(|s| s.id);
            quests.insert(quest_id, quest);
        }

        // 7. Validate triggers (IDs, once/cooldown consistency, variable uniqueness, condition vars).
        let mut triggers: BTreeMap<Id, TriggerDef> = BTreeMap::new();
        for trigger in raw_triggers {
            require_valid_id(trigger.id, "trigger.id", None)?;
            if triggers.contains_key(&trigger.id) {
                return Err(CatalogError::DuplicateTriggerId {
                    trigger: trigger.id,
                });
            }
            let trig_id = trigger.id;
            require_valid_id(trigger.command, "trigger.command", Some(trig_id))?;

            if trigger.once && trigger.cooldown_minutes > 0 {
                return Err(CatalogError::ConflictingTriggerMode {
                    trigger: trig_id,
                    cooldown_minutes: trigger.cooldown_minutes,
                });
            }

            match (trigger.once, trigger.fired_var) {
                (true, Some(var)) => {
                    require_valid_id(var, "trigger.fired_var", Some(trig_id))?;
                    register_var(
                        &mut var_owners,
                        var,
                        VarOwner::TriggerFired { trigger: trig_id },
                    )?;
                }
                (true, None) => {
                    return Err(CatalogError::OnceTriggerMissingFiredVar { trigger: trig_id });
                }
                (false, Some(var)) => {
                    require_valid_id(var, "trigger.fired_var", Some(trig_id))?;
                    return Err(CatalogError::NonOnceTriggerWithFiredVar {
                        trigger: trig_id,
                        fired_var: var,
                    });
                }
                (false, None) => {}
            }

            match (trigger.cooldown_minutes > 0, trigger.last_fired_var) {
                (true, Some(var)) => {
                    require_valid_id(var, "trigger.last_fired_var", Some(trig_id))?;
                    register_var(
                        &mut var_owners,
                        var,
                        VarOwner::TriggerLastFired { trigger: trig_id },
                    )?;
                }
                (true, None) => {
                    return Err(CatalogError::CooldownTriggerMissingLastFiredVar {
                        trigger: trig_id,
                        cooldown_minutes: trigger.cooldown_minutes,
                    });
                }
                (false, Some(var)) => {
                    require_valid_id(var, "trigger.last_fired_var", Some(trig_id))?;
                    return Err(CatalogError::ZeroCooldownTriggerWithLastFiredVar {
                        trigger: trig_id,
                        last_fired_var: var,
                    });
                }
                (false, None) => {}
            }

            for var_id in trigger.condition.referenced_vars() {
                require_valid_id(var_id, "trigger.condition.var", Some(trig_id))?;
                cond_var_set.insert(var_id);
            }

            triggers.insert(trig_id, trigger);
        }

        // 8. Validate clues (IDs, tag caps, duplicate IDs/tags, canonical tag ordering).
        let mut clues: BTreeMap<Id, ClueDef> = BTreeMap::new();
        for mut clue in raw_clues {
            require_valid_id(clue.id, "clue.id", None)?;
            if clues.contains_key(&clue.id) {
                return Err(CatalogError::DuplicateClueId { clue: clue.id });
            }
            let clue_id = clue.id;
            require_valid_id(clue.title_key, "clue.title_key", Some(clue_id))?;
            require_valid_id(clue.body_key, "clue.body_key", Some(clue_id))?;
            if clue.tags.len() > MAX_TAGS_PER_CLUE {
                return Err(CatalogError::LimitExceeded {
                    kind: WorldLimitKind::TagsPerClue,
                    owner: Some(clue_id),
                    limit: MAX_TAGS_PER_CLUE,
                    actual: clue.tags.len(),
                });
            }
            let mut seen_tags = BTreeSet::new();
            for &tag in &clue.tags {
                require_valid_id(tag, "clue.tags", Some(clue_id))?;
                if !seen_tags.insert(tag) {
                    return Err(CatalogError::DuplicateClueTag { clue: clue_id, tag });
                }
            }
            clue.tags.sort();
            clues.insert(clue_id, clue);
        }

        let owned_vars: Vec<Id> = var_owners.keys().copied().collect();
        let condition_vars: Vec<Id> = cond_var_set.iter().copied().collect();
        let mut all_vars: BTreeSet<Id> = var_owners.keys().copied().collect();
        all_vars.extend(cond_var_set);
        let referenced_vars: Vec<Id> = all_vars.into_iter().collect();

        let content_hash = compute_content_hash(
            location_var,
            default_location,
            &locations,
            &schedules,
            &quests,
            &triggers,
            &clues,
        );

        Ok(Self {
            location_var,
            default_location,
            locations,
            schedules,
            schedules_by_actor,
            quests,
            triggers,
            clues,
            owned_vars,
            condition_vars,
            referenced_vars,
            content_hash,
        })
    }

    /// Returns the deterministic, domain-separated 64-bit content hash of this catalog.
    ///
    /// Invariant to definition insertion order and expression source whitespace/spans.
    #[must_use]
    pub const fn content_hash(&self) -> u64 {
        self.content_hash
    }

    /// Returns the `GameState` variable ID storing the player's current location, if configured.
    #[must_use]
    pub const fn location_var(&self) -> Option<Id> {
        self.location_var
    }

    /// Returns the player's default starting location ID, if configured.
    #[must_use]
    pub const fn default_location(&self) -> Option<Id> {
        self.default_location
    }

    /// Returns the number of locations in the catalog.
    #[must_use]
    pub fn location_count(&self) -> usize {
        self.locations.len()
    }

    /// Looks up a validated [`LocationDef`] by its [`Id`].
    #[must_use]
    pub fn location(&self, id: Id) -> Option<&LocationDef> {
        self.locations.get(&id)
    }

    /// Iterates over all validated [`LocationDef`]s in ascending [`Id`] order.
    pub fn locations(&self) -> impl ExactSizeIterator<Item = &LocationDef> {
        self.locations.values()
    }

    /// Returns all validated [`ScheduleEntry`] items in canonical order.
    #[must_use]
    pub fn schedules(&self) -> &[ScheduleEntry] {
        &self.schedules
    }

    /// Returns all validated [`ScheduleEntry`] items for a specific `actor` in canonical order.
    #[must_use]
    pub fn schedule_for(&self, actor: Id) -> &[ScheduleEntry] {
        self.schedules_by_actor
            .get(&actor)
            .map_or(&[], Vec::as_slice)
    }

    /// Returns the number of quests in the catalog.
    #[must_use]
    pub fn quest_count(&self) -> usize {
        self.quests.len()
    }

    /// Looks up a validated [`QuestDef`] by its [`Id`].
    #[must_use]
    pub fn quest(&self, id: Id) -> Option<&QuestDef> {
        self.quests.get(&id)
    }

    /// Looks up a specific [`QuestStage`] definition by `(quest, stage)` IDs.
    #[must_use]
    pub fn quest_stage_def(&self, quest: Id, stage: Id) -> Option<&QuestStage> {
        self.quests.get(&quest)?.find_stage(stage)
    }

    /// Iterates over all validated [`QuestDef`]s in ascending [`Id`] order.
    pub fn quests(&self) -> impl ExactSizeIterator<Item = &QuestDef> {
        self.quests.values()
    }

    /// Returns the number of triggers in the catalog.
    #[must_use]
    pub fn trigger_count(&self) -> usize {
        self.triggers.len()
    }

    /// Looks up a validated [`TriggerDef`] by its [`Id`].
    #[must_use]
    pub fn trigger(&self, id: Id) -> Option<&TriggerDef> {
        self.triggers.get(&id)
    }

    /// Iterates over all validated [`TriggerDef`]s in deterministic ascending [`Id`] order.
    pub fn triggers(&self) -> impl ExactSizeIterator<Item = &TriggerDef> {
        self.triggers.values()
    }

    /// Returns the number of clues in the catalog.
    #[must_use]
    pub fn clue_count(&self) -> usize {
        self.clues.len()
    }

    /// Looks up a validated [`ClueDef`] by its [`Id`].
    #[must_use]
    pub fn clue(&self, id: Id) -> Option<&ClueDef> {
        self.clues.get(&id)
    }

    /// Iterates over all validated [`ClueDef`]s in deterministic ascending [`Id`] order.
    pub fn clues(&self) -> impl ExactSizeIterator<Item = &ClueDef> {
        self.clues.values()
    }

    /// Returns every `GameState` variable [`Id`] owned/written by this catalog
    /// (`location_var`, quest `stage_var`s, trigger `fired_var`s and `last_fired_var`s),
    /// sorted in ascending [`Id`] order without duplicates.
    ///
    /// Downstream validators (`vn-tools`, `vn-runtime`) should ensure this set is
    /// disjoint from other catalogs' owned variables (such as `ActorCatalog::referenced_vars`).
    #[must_use]
    pub fn owned_vars(&self) -> &[Id] {
        &self.owned_vars
    }

    /// Returns every `GameState` variable [`Id`] read by exit or trigger condition expressions,
    /// sorted in ascending [`Id`] order without duplicates.
    #[must_use]
    pub fn condition_vars(&self) -> &[Id] {
        &self.condition_vars
    }

    /// Returns the union of [`Self::owned_vars`] and [`Self::condition_vars`], sorted in
    /// ascending [`Id`] order without duplicates.
    #[must_use]
    pub fn referenced_vars(&self) -> &[Id] {
        &self.referenced_vars
    }

    /// Returns all `(quest_id, stage_id)` pairs that are not reachable from their
    /// quest's `entry_stage` along declared `next` edges, in ascending `(quest, stage)` order.
    ///
    /// Unreachable stages are permitted at catalog build time (e.g., authored reserve
    /// or debug stages); `vn-tools` can surface this list as authoring warnings.
    #[must_use]
    pub fn unreachable_quest_stages(&self) -> Vec<(Id, Id)> {
        let mut unreachable = Vec::new();
        for quest in self.quests.values() {
            let mut visited = BTreeSet::new();
            let mut queue = VecDeque::new();
            visited.insert(quest.entry_stage);
            queue.push_back(quest.entry_stage);

            while let Some(stage_id) = queue.pop_front() {
                if let Some(stage) = quest.find_stage(stage_id) {
                    for &next_id in &stage.next {
                        if visited.insert(next_id) {
                            queue.push_back(next_id);
                        }
                    }
                }
            }

            for stage in &quest.stages {
                if !visited.contains(&stage.id) {
                    unreachable.push((quest.id, stage.id));
                }
            }
        }
        unreachable
    }

    pub(crate) fn schedules_by_actor(&self) -> &BTreeMap<Id, Vec<ScheduleEntry>> {
        &self.schedules_by_actor
    }
}

fn require_valid_id(id: Id, field: &'static str, owner: Option<Id>) -> Result<(), CatalogError> {
    if !id.is_valid() {
        return Err(CatalogError::InvalidId { field, owner });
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

fn validate_actor_schedule_non_overlapping(
    actor: Id,
    entries: &[ScheduleEntry],
) -> Result<(), CatalogError> {
    // Expand each entry into normalized same-day half-open segments `(weekday, start, end)`.
    let mut segments: Vec<(u8, u16, u16)> = Vec::with_capacity(entries.len() * 2);
    for entry in entries {
        for day in 0..DAYS_PER_WEEK {
            if !entry.days.contains(day) {
                continue;
            }
            if entry.start_minute < entry.end_minute {
                segments.push((day, entry.start_minute, entry.end_minute));
            } else {
                segments.push((day, entry.start_minute, MINUTES_PER_DAY as u16));
                if entry.end_minute > 0 {
                    let next_day = (day + 1) % DAYS_PER_WEEK;
                    segments.push((next_day, 0, entry.end_minute));
                }
            }
        }
    }

    segments.sort_unstable();
    for pair in segments.windows(2) {
        let (d1, _s1, e1) = pair[0];
        let (d2, s2, _e2) = pair[1];
        if d1 == d2 && e1 > s2 {
            return Err(CatalogError::ScheduleOverlap {
                actor,
                weekday: d2,
                minute: s2,
            });
        }
    }
    Ok(())
}

fn compute_content_hash(
    location_var: Option<Id>,
    default_location: Option<Id>,
    locations: &BTreeMap<Id, LocationDef>,
    schedules: &[ScheduleEntry],
    quests: &BTreeMap<Id, QuestDef>,
    triggers: &BTreeMap<Id, TriggerDef>,
    clues: &BTreeMap<Id, ClueDef>,
) -> u64 {
    let mut h = StateHasher::new();
    h.write_bytes(WORLD_CATALOG_HASH_DOMAIN);

    write_opt_id(&mut h, location_var);
    write_opt_id(&mut h, default_location);

    h.write_u64(locations.len() as u64);
    for loc in locations.values() {
        h.write_u32(loc.id.raw());
        h.write_u32(loc.name_key.raw());
        write_opt_id(&mut h, loc.background_asset);
        h.write_u64(loc.exits.len() as u64);
        for exit in &loc.exits {
            h.write_u32(exit.to.raw());
            h.write_u32(exit.minutes);
            write_opt_expr(&mut h, exit.condition.as_ref());
        }
    }

    h.write_u64(schedules.len() as u64);
    for entry in schedules {
        h.write_u32(entry.actor.raw());
        h.write_u32(entry.location.raw());
        h.write_bytes(&entry.start_minute.to_le_bytes());
        h.write_bytes(&entry.end_minute.to_le_bytes());
        h.write_u8(entry.days.bits());
    }

    h.write_u64(quests.len() as u64);
    for quest in quests.values() {
        h.write_u32(quest.id.raw());
        h.write_u32(quest.title_key.raw());
        h.write_u32(quest.stage_var.raw());
        h.write_u32(quest.entry_stage.raw());
        h.write_u64(quest.stages.len() as u64);
        for stage in &quest.stages {
            h.write_u32(stage.id.raw());
            h.write_u32(stage.title_key.raw());
            write_opt_id(&mut h, stage.objective_key);
            h.write_u64(stage.next.len() as u64);
            for &succ in &stage.next {
                h.write_u32(succ.raw());
            }
        }
    }

    h.write_u64(triggers.len() as u64);
    for trig in triggers.values() {
        h.write_u32(trig.id.raw());
        write_expr(&mut h, &trig.condition);
        h.write_u8(u8::from(trig.once));
        write_opt_id(&mut h, trig.fired_var);
        h.write_u32(trig.cooldown_minutes);
        write_opt_id(&mut h, trig.last_fired_var);
        h.write_u32(trig.command.raw());
    }

    h.write_u64(clues.len() as u64);
    for clue in clues.values() {
        h.write_u32(clue.id.raw());
        h.write_u32(clue.title_key.raw());
        h.write_u32(clue.body_key.raw());
        h.write_u64(clue.tags.len() as u64);
        for &tag in &clue.tags {
            h.write_u32(tag.raw());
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

fn write_opt_expr(h: &mut StateHasher, expr: Option<&Expr>) {
    match expr {
        None => h.write_u8(0),
        Some(e) => {
            h.write_u8(1);
            write_expr(h, e);
        }
    }
}

/// Iteratively hashes an [`Expr`] AST in pre-order, ignoring byte spans and arena indices.
fn write_expr(h: &mut StateHasher, expr: &Expr) {
    let nodes = expr.nodes();
    let mut stack: Vec<NodeId> = Vec::with_capacity(16);
    stack.push(expr.root());

    while let Some(node_id) = stack.pop() {
        let Some(node) = nodes.get(node_id.0) else {
            continue;
        };
        match &node.kind {
            NodeKind::Literal(val) => {
                h.write_u8(0);
                h.write_value(val);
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
                stack.push(*operand);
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
                // Push right before left so left is visited first.
                stack.push(*right);
                stack.push(*left);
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
                for &arg in args.iter().rev() {
                    stack.push(arg);
                }
            }
        }
    }
}
