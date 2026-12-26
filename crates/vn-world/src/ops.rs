//! Live-state world operations over [`vn_state::GameState`] and pure schedule queries.

use vn_core::{Clock, Error as CoreError, Id, Value};
use vn_state::GameState;

use crate::catalog::{LocationDef, QuestDef, QuestStage, TriggerDef, WorldCatalog};
use crate::error::{WorldError, WorldField};
use crate::time::{minute_of_day, weekday};

/// Result of initializing world variables into [`GameState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InitOutcome {
    /// Number of previously missing variables written with default values.
    ///
    /// Equals `0` when called on an already-initialized, healthy state.
    pub variables_written: usize,
}

/// Outcome of a discrete field mutation (`set_location`, `advance_quest`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChangeOutcome<T> {
    /// Value before the mutation.
    pub previous: T,
    /// Value after the mutation.
    pub current: T,
}

/// An outgoing exit from a location with its unlock condition evaluated against live state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EvaluatedExit {
    /// Destination location ID.
    pub to: Id,
    /// Travel time cost in logical minutes.
    pub minutes: u32,
    /// `true` if the exit has no condition or its condition evaluated to `true`.
    pub unlocked: bool,
}

/// Outcome of a successful [`WorldCatalog::travel`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TravelOutcome {
    /// Location departed from.
    pub from: Id,
    /// Location arrived at.
    pub to: Id,
    /// Logical minutes spent traveling.
    pub minutes_spent: u32,
    /// Total elapsed [`Clock`] minutes upon arrival.
    pub arrived_at_minute: u64,
}

/// Output emitted when a condition trigger fires during [`WorldCatalog::evaluate_triggers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FiredTrigger {
    /// Trigger ID that fired.
    pub trigger: Id,
    /// Opaque host command ID to be dispatched by `vn-runtime`.
    pub command: Id,
}

/// Collect-all diagnostic report produced by [`WorldCatalog::validate_state`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateValidationReport {
    issues: Vec<WorldError>,
}

impl StateValidationReport {
    /// Returns `true` if no validation issues were found.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.issues.is_empty()
    }

    /// Returns the number of validation issues found.
    #[must_use]
    pub fn len(&self) -> usize {
        self.issues.len()
    }

    /// Returns `true` if no validation issues were found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }

    /// Returns all collected validation issues in deterministic order.
    #[must_use]
    pub fn issues(&self) -> &[WorldError] {
        &self.issues
    }

    /// Consumes the report and returns the collected issues.
    #[must_use]
    pub fn into_issues(self) -> Vec<WorldError> {
        self.issues
    }

    /// Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.
    pub fn into_result(self) -> Result<(), Vec<WorldError>> {
        if self.issues.is_empty() {
            Ok(())
        } else {
            Err(self.issues)
        }
    }
}

struct PendingWrite {
    field: WorldField,
    var: Id,
    value: Value,
}

impl WorldCatalog {
    /// Atomically initializes all world-owned variables in `state`, writing defaults
    /// **only** for missing variables.
    ///
    /// Defaults written for missing variables:
    /// - `location_var` (if configured): `Value::Id(default_location)`
    /// - Each quest's `stage_var`: `Value::Id(entry_stage)`
    /// - Each `once` trigger's `fired_var`: `Value::Bool(false)`
    /// - Each cooldown trigger's `last_fired_var`: `Value::Null` ("never fired", allowing
    ///   the trigger to fire immediately at minute `0`)
    ///
    /// All existing world variables are validated before any writes occur. If any
    /// existing variable is corrupt, returns a typed [`WorldError`] leaving `state`
    /// completely unchanged. Idempotent on a healthy state (`variables_written == 0`).
    pub fn initialize(&self, state: &mut GameState) -> Result<InitOutcome, WorldError> {
        let mut pending = Vec::new();
        let now = state.clock().total_minutes();

        if let (Some(loc_var), Some(def_loc)) = (self.location_var(), self.default_location()) {
            if state.contains(loc_var) {
                let _ = self.read_player_location(state, loc_var)?;
            } else {
                pending.push(PendingWrite {
                    field: WorldField::PlayerLocation,
                    var: loc_var,
                    value: Value::Id(def_loc),
                });
            }
        }

        for quest in self.quests() {
            if state.contains(quest.stage_var) {
                let _ = read_quest_stage(state, quest)?;
            } else {
                pending.push(PendingWrite {
                    field: WorldField::QuestStage(quest.id),
                    var: quest.stage_var,
                    value: Value::Id(quest.entry_stage),
                });
            }
        }

        for trig in self.triggers() {
            if let Some(fired_var) = trig.fired_var {
                if state.contains(fired_var) {
                    let _ = read_trigger_fired(state, trig.id, fired_var)?;
                } else {
                    pending.push(PendingWrite {
                        field: WorldField::TriggerFired(trig.id),
                        var: fired_var,
                        value: Value::Bool(false),
                    });
                }
            }
            if let Some(last_fired_var) = trig.last_fired_var {
                if state.contains(last_fired_var) {
                    let _ = read_trigger_last_fired(state, trig.id, last_fired_var, now)?;
                } else {
                    pending.push(PendingWrite {
                        field: WorldField::TriggerLastFired(trig.id),
                        var: last_fired_var,
                        value: Value::Null,
                    });
                }
            }
        }

        let count = pending.len();
        for w in pending {
            write_var(state, w.field, w.var, w.value)?;
        }
        Ok(InitOutcome {
            variables_written: count,
        })
    }

    /// Reads the player's current location [`Id`] from `state` without mutating it.
    ///
    /// `Value::Null` is rejected as corruption (`StateError(TypeMismatch)`), and a
    /// missing variable returns [`WorldError::NotInitialized`].
    pub fn current_location(&self, state: &GameState) -> Result<Id, WorldError> {
        let loc_var = self
            .location_var()
            .ok_or(WorldError::LocationsNotConfigured)?;
        self.read_player_location(state, loc_var)
    }

    /// Teleports the player directly to `to` (story/runtime use), returning the previous
    /// and new location IDs without advancing [`Clock`].
    ///
    /// Requires `location_var` to already be initialized and valid, and `to` to exist
    /// in the catalog; on any error, `state` is left unchanged.
    pub fn set_location(
        &self,
        state: &mut GameState,
        to: Id,
    ) -> Result<ChangeOutcome<Id>, WorldError> {
        let loc_var = self
            .location_var()
            .ok_or(WorldError::LocationsNotConfigured)?;
        let _ = self.require_location(to, "to")?;
        let previous = self.read_player_location(state, loc_var)?;
        write_var(state, WorldField::PlayerLocation, loc_var, Value::Id(to))?;
        Ok(ChangeOutcome {
            previous,
            current: to,
        })
    }

    /// Evaluates every outgoing exit from `location` against `state`, returning them
    /// in deterministic ascending destination [`Id`] order.
    ///
    /// Condition evaluation errors propagate as [`WorldError::ExitConditionError`]
    /// rather than silently marking the exit as locked.
    pub fn exits_from(
        &self,
        state: &GameState,
        location: Id,
    ) -> Result<Vec<EvaluatedExit>, WorldError> {
        let loc_def = self.require_location(location, "location")?;
        let mut results = Vec::with_capacity(loc_def.exits.len());
        for exit in &loc_def.exits {
            let unlocked = match &exit.condition {
                None => true,
                Some(expr) => {
                    expr.eval_bool(state)
                        .map_err(|source| WorldError::ExitConditionError {
                            from: location,
                            to: exit.to,
                            source,
                        })?
                }
            };
            results.push(EvaluatedExit {
                to: exit.to,
                minutes: exit.minutes,
                unlocked,
            });
        }
        Ok(results)
    }

    /// Travels from the player's current location along a direct unlocked exit to `to`,
    /// advancing [`Clock`] by the exit's travel minutes and updating `location_var`.
    ///
    /// Validates everything (current location, destination existence, direct exit,
    /// unlock condition, and checked clock arithmetic) before mutating `state`.
    /// On any failure, `state` (including [`Clock`]) is left completely unchanged.
    ///
    /// Does not fire triggers or move actors; `vn-runtime` orchestrates post-travel hooks.
    pub fn travel(&self, state: &mut GameState, to: Id) -> Result<TravelOutcome, WorldError> {
        let loc_var = self
            .location_var()
            .ok_or(WorldError::LocationsNotConfigured)?;
        let _ = self.require_location(to, "to")?;
        let from = self.read_player_location(state, loc_var)?;
        let from_def = self
            .location(from)
            .ok_or(WorldError::UnknownStoredLocation {
                var: loc_var,
                location: from,
            })?;
        let exit = from_def
            .find_exit(to)
            .ok_or(WorldError::NoExit { from, to })?;

        if let Some(expr) = &exit.condition {
            let unlocked = expr
                .eval_bool(state)
                .map_err(|source| WorldError::ExitConditionError { from, to, source })?;
            if !unlocked {
                return Err(WorldError::ExitLocked { from, to });
            }
        }

        let current_minute = state.clock().total_minutes();
        let add_minutes = u64::from(exit.minutes);
        let arrived_at_minute =
            current_minute
                .checked_add(add_minutes)
                .ok_or(WorldError::ClockOverflow {
                    current_minute,
                    add_minutes,
                })?;

        // All pre-flight checks succeeded; commit clock and location atomically.
        state
            .clock_mut()
            .advance(add_minutes)
            .map_err(|_| WorldError::ClockOverflow {
                current_minute,
                add_minutes,
            })?;
        write_var(state, WorldField::PlayerLocation, loc_var, Value::Id(to))?;

        Ok(TravelOutcome {
            from,
            to,
            minutes_spent: exit.minutes,
            arrived_at_minute,
        })
    }

    /// Returns the location where `actor` is scheduled to be at `clock`, or `None` if unscheduled.
    ///
    /// Pure query; reads no `GameState` variables.
    #[must_use]
    pub fn scheduled_location(&self, actor: Id, clock: &Clock) -> Option<Id> {
        if !actor.is_valid() {
            return None;
        }
        let wd = weekday(clock);
        let min = minute_of_day(clock);
        self.schedule_for(actor)
            .iter()
            .find(|entry| entry.is_active(wd, min))
            .map(|entry| entry.location)
    }

    /// Returns all actors scheduled at `location` at `clock` in deterministic ascending [`Id`] order.
    ///
    /// Pure query; reads no `GameState` variables.
    #[must_use]
    pub fn actors_scheduled_at(&self, location: Id, clock: &Clock) -> Vec<Id> {
        if !location.is_valid() {
            return Vec::new();
        }
        let wd = weekday(clock);
        let min = minute_of_day(clock);
        let mut actors = Vec::new();
        // `schedules_by_actor` is a `BTreeMap<Id, Vec<ScheduleEntry>>`, so keys iterate
        // in strictly ascending actor ID order with no duplicates.
        for (&actor, entries) in self.schedules_by_actor() {
            if entries
                .iter()
                .any(|entry| entry.location == location && entry.is_active(wd, min))
            {
                actors.push(actor);
            }
        }
        actors
    }

    /// Reads the current stage [`Id`] of `quest` from `state` without mutating it.
    pub fn quest_stage(&self, state: &GameState, quest: Id) -> Result<Id, WorldError> {
        let def = self.require_quest(quest)?;
        read_quest_stage(state, def)
    }

    /// Reads the current [`QuestStage`] definition (for UI title/objective keys) of `quest`.
    pub fn quest_stage_info(
        &self,
        state: &GameState,
        quest: Id,
    ) -> Result<&QuestStage, WorldError> {
        let def = self.require_quest(quest)?;
        let stage_id = read_quest_stage(state, def)?;
        def.find_stage(stage_id)
            .ok_or(WorldError::UnknownStoredQuestStage {
                quest,
                var: def.stage_var,
                stage: stage_id,
            })
    }

    /// Returns `true` if `quest` is currently at a terminal stage (empty `next`).
    pub fn quest_is_terminal(&self, state: &GameState, quest: Id) -> Result<bool, WorldError> {
        Ok(self.quest_stage_info(state, quest)?.is_terminal())
    }

    /// Advances `quest` from its current stage to `to_stage` along a declared `next` edge,
    /// returning the previous and new stage IDs.
    ///
    /// Rejects unknown quests/stages, uninitialized/corrupt stage variables, and transitions
    /// not listed in the current stage's `next` edges (including advancing from a terminal
    /// stage). On any error, `state` is left unchanged.
    pub fn advance_quest(
        &self,
        state: &mut GameState,
        quest: Id,
        to_stage: Id,
    ) -> Result<ChangeOutcome<Id>, WorldError> {
        let def = self.require_quest(quest)?;
        if !to_stage.is_valid() {
            return Err(WorldError::InvalidId { field: "to_stage" });
        }
        if def.find_stage(to_stage).is_none() {
            return Err(WorldError::UnknownQuestStage {
                quest,
                stage: to_stage,
            });
        }
        let current_stage = read_quest_stage(state, def)?;
        let current_def =
            def.find_stage(current_stage)
                .ok_or(WorldError::UnknownStoredQuestStage {
                    quest,
                    var: def.stage_var,
                    stage: current_stage,
                })?;
        if !current_def.can_transition_to(to_stage) {
            return Err(WorldError::IllegalQuestTransition {
                quest,
                current_stage,
                target_stage: to_stage,
            });
        }
        write_var(
            state,
            WorldField::QuestStage(quest),
            def.stage_var,
            Value::Id(to_stage),
        )?;
        Ok(ChangeOutcome {
            previous: current_stage,
            current: to_stage,
        })
    }

    /// Evaluates all condition triggers in deterministic ascending trigger [`Id`] order
    /// as an atomic pass.
    ///
    /// # Semantics
    /// - **Atomic pre-flight**: Every trigger's bookkeeping (`fired_var` / `last_fired_var`)
    ///   and eligible condition is evaluated against the unchanged pre-pass `state` first.
    ///   If any trigger has corrupt/uninitialized bookkeeping or a condition evaluation error,
    ///   the pass aborts immediately with that [`WorldError`] and writes **zero** bookkeeping
    ///   updates to `state`.
    /// - **No intra-pass cascading**: Because commands are returned as outputs (never executed
    ///   by `vn-world`) and bookkeeping commits only after all evaluations complete, triggers
    ///   cannot cascade within a single pass.
    /// - **Ineligible short-circuit**: Once bookkeeping is validated, a `once` trigger that
    ///   has already fired or a cooldown trigger still within its cooldown window skips
    ///   evaluating its condition expression.
    pub fn evaluate_triggers(
        &self,
        state: &mut GameState,
    ) -> Result<Vec<FiredTrigger>, WorldError> {
        let now = state.clock().total_minutes();
        let mut fired = Vec::new();
        let mut pending_writes: Vec<PendingWrite> = Vec::new();

        for trig in self.triggers() {
            if !check_trigger_eligible(state, trig, now)? {
                continue;
            }
            let holds = trig.condition.eval_bool(state).map_err(|source| {
                WorldError::TriggerConditionError {
                    trigger: trig.id,
                    source,
                }
            })?;
            if !holds {
                continue;
            }

            if let Some(fired_var) = trig.fired_var {
                pending_writes.push(PendingWrite {
                    field: WorldField::TriggerFired(trig.id),
                    var: fired_var,
                    value: Value::Bool(true),
                });
            }
            if let Some(last_fired_var) = trig.last_fired_var {
                let now_i64 =
                    i64::try_from(now).map_err(|_| WorldError::ClockTimestampOutOfRange {
                        trigger: trig.id,
                        current_minute: now,
                    })?;
                pending_writes.push(PendingWrite {
                    field: WorldField::TriggerLastFired(trig.id),
                    var: last_fired_var,
                    value: Value::Int(now_i64),
                });
            }

            fired.push(FiredTrigger {
                trigger: trig.id,
                command: trig.command,
            });
        }

        // All evaluations and timestamp conversions succeeded; commit bookkeeping.
        for w in pending_writes {
            write_var(state, w.field, w.var, w.value)?;
        }

        Ok(fired)
    }

    /// Marks `clue` as discovered in `state` (idempotent).
    ///
    /// Returns `Ok(true)` if the clue was newly discovered, `Ok(false)` if it was already
    /// discovered (leaving `state` unchanged), [`WorldError::InvalidId`] for [`Id::INVALID`],
    /// or [`WorldError::UnknownClue`] if `clue` is not defined in this catalog.
    pub fn discover_clue(&self, state: &mut GameState, clue: Id) -> Result<bool, WorldError> {
        if !clue.is_valid() {
            return Err(WorldError::InvalidId { field: "clue" });
        }
        if self.clue(clue).is_none() {
            return Err(WorldError::UnknownClue { clue });
        }
        state
            .add_clue(clue)
            .map_err(|source| WorldError::StateError {
                field: WorldField::PlayerLocation,
                var: clue,
                source,
            })
    }

    /// Returns `true` if `clue` has been discovered in `state`.
    ///
    /// Rejects [`Id::INVALID`] and unknown clue IDs not defined in this catalog.
    pub fn has_clue(&self, state: &GameState, clue: Id) -> Result<bool, WorldError> {
        if !clue.is_valid() {
            return Err(WorldError::InvalidId { field: "clue" });
        }
        if self.clue(clue).is_none() {
            return Err(WorldError::UnknownClue { clue });
        }
        Ok(state.has_clue(clue))
    }

    /// Counts how many discovered clues in `state` carry `tag`.
    ///
    /// Rejects [`Id::INVALID`] for `tag`, and returns [`WorldError::UnknownStoredClue`]
    /// if `state` contains a clue ID not defined in this catalog.
    pub fn clue_count_by_tag(&self, state: &GameState, tag: Id) -> Result<usize, WorldError> {
        if !tag.is_valid() {
            return Err(WorldError::InvalidId { field: "tag" });
        }
        let mut count = 0usize;
        for clue_id in state.clues() {
            let def = self
                .clue(clue_id)
                .ok_or(WorldError::UnknownStoredClue { clue: clue_id })?;
            if def.has_tag(tag) {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Validates all world-owned variables in `state`, collecting every issue in deterministic
    /// order (player location, then quests in ascending ID order, then triggers in ascending ID order).
    ///
    /// - All world variables absent is valid (cleanly uninitialized).
    /// - All world variables present and well-typed/in-domain is valid.
    /// - Some present and some absent records [`WorldError::PartiallyInitialized`] and also
    ///   validates every present variable so corruption is never masked.
    #[must_use]
    pub fn validate_state(&self, state: &GameState) -> StateValidationReport {
        let now = state.clock().total_minutes();
        let expected_count = self.owned_vars().len();
        let mut missing: Vec<(WorldField, Id)> = Vec::new();
        let mut present_issues: Vec<WorldError> = Vec::new();

        if let Some(loc_var) = self.location_var() {
            if state.contains(loc_var) {
                if let Err(err) = self.read_player_location(state, loc_var) {
                    present_issues.push(err);
                }
            } else {
                missing.push((WorldField::PlayerLocation, loc_var));
            }
        }

        for quest in self.quests() {
            if state.contains(quest.stage_var) {
                if let Err(err) = read_quest_stage(state, quest) {
                    present_issues.push(err);
                }
            } else {
                missing.push((WorldField::QuestStage(quest.id), quest.stage_var));
            }
        }

        for trig in self.triggers() {
            if let Some(fired_var) = trig.fired_var {
                if state.contains(fired_var) {
                    if let Err(err) = read_trigger_fired(state, trig.id, fired_var) {
                        present_issues.push(err);
                    }
                } else {
                    missing.push((WorldField::TriggerFired(trig.id), fired_var));
                }
            }
            if let Some(last_fired_var) = trig.last_fired_var {
                if state.contains(last_fired_var) {
                    if let Err(err) = read_trigger_last_fired(state, trig.id, last_fired_var, now) {
                        present_issues.push(err);
                    }
                } else {
                    missing.push((WorldField::TriggerLastFired(trig.id), last_fired_var));
                }
            }
        }

        for clue_id in state.clues() {
            if self.clue(clue_id).is_none() {
                present_issues.push(WorldError::UnknownStoredClue { clue: clue_id });
            }
        }

        let mut issues = Vec::new();
        let present_count = expected_count.saturating_sub(missing.len());
        if present_count > 0 && !missing.is_empty() {
            issues.push(WorldError::PartiallyInitialized {
                missing,
                present_count,
                expected_count,
            });
        }
        issues.extend(present_issues);

        StateValidationReport { issues }
    }

    fn require_location(
        &self,
        location: Id,
        field: &'static str,
    ) -> Result<&LocationDef, WorldError> {
        if !location.is_valid() {
            return Err(WorldError::InvalidId { field });
        }
        self.location(location)
            .ok_or(WorldError::UnknownLocation { location })
    }

    fn require_quest(&self, quest: Id) -> Result<&QuestDef, WorldError> {
        if !quest.is_valid() {
            return Err(WorldError::InvalidId { field: "quest" });
        }
        self.quest(quest).ok_or(WorldError::UnknownQuest { quest })
    }

    fn read_player_location(&self, state: &GameState, loc_var: Id) -> Result<Id, WorldError> {
        let id = read_id_var(state, WorldField::PlayerLocation, loc_var)?;
        if self.location(id).is_none() {
            return Err(WorldError::UnknownStoredLocation {
                var: loc_var,
                location: id,
            });
        }
        Ok(id)
    }
}

fn check_trigger_eligible(
    state: &GameState,
    trig: &TriggerDef,
    now: u64,
) -> Result<bool, WorldError> {
    if let Some(fired_var) = trig.fired_var {
        let already_fired = read_trigger_fired(state, trig.id, fired_var)?;
        if already_fired {
            return Ok(false);
        }
    }
    if let Some(last_fired_var) = trig.last_fired_var {
        let last_fired = read_trigger_last_fired(state, trig.id, last_fired_var, now)?;
        if let Some(prev_minute) = last_fired {
            let elapsed = now.saturating_sub(prev_minute);
            if elapsed < u64::from(trig.cooldown_minutes) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn write_var(
    state: &mut GameState,
    field: WorldField,
    var: Id,
    value: Value,
) -> Result<(), WorldError> {
    state
        .set(var, value)
        .map(|_| ())
        .map_err(|source| WorldError::StateError { field, var, source })
}

fn read_id_var(state: &GameState, field: WorldField, var: Id) -> Result<Id, WorldError> {
    match state.get_id(var) {
        Ok(id) => {
            if !id.is_valid() {
                return Err(WorldError::StateError {
                    field,
                    var,
                    source: CoreError::InvalidArgument {
                        message: "Value::Id cannot wrap Id::INVALID (0)".to_string(),
                    },
                });
            }
            Ok(id)
        }
        Err(CoreError::UnknownVariable { .. }) => Err(WorldError::NotInitialized { field, var }),
        Err(source) => Err(WorldError::StateError { field, var, source }),
    }
}

fn read_quest_stage(state: &GameState, quest: &QuestDef) -> Result<Id, WorldError> {
    let field = WorldField::QuestStage(quest.id);
    let stage = read_id_var(state, field, quest.stage_var)?;
    if quest.find_stage(stage).is_none() {
        return Err(WorldError::UnknownStoredQuestStage {
            quest: quest.id,
            var: quest.stage_var,
            stage,
        });
    }
    Ok(stage)
}

fn read_trigger_fired(state: &GameState, trigger: Id, var: Id) -> Result<bool, WorldError> {
    let field = WorldField::TriggerFired(trigger);
    match state.get_bool(var) {
        Ok(b) => Ok(b),
        Err(CoreError::UnknownVariable { .. }) => Err(WorldError::NotInitialized { field, var }),
        Err(source) => Err(WorldError::StateError { field, var, source }),
    }
}

fn read_trigger_last_fired(
    state: &GameState,
    trigger: Id,
    var: Id,
    current_minute: u64,
) -> Result<Option<u64>, WorldError> {
    let field = WorldField::TriggerLastFired(trigger);
    let val = state
        .get(var)
        .ok_or(WorldError::NotInitialized { field, var })?;
    match val {
        Value::Null => Ok(None),
        Value::Int(raw) => {
            if *raw < 0 {
                return Err(WorldError::InvalidLastFiredTimestamp {
                    trigger,
                    var,
                    stored_value: *raw,
                    current_minute,
                });
            }
            let minute = *raw as u64;
            if minute > current_minute {
                return Err(WorldError::InvalidLastFiredTimestamp {
                    trigger,
                    var,
                    stored_value: *raw,
                    current_minute,
                });
            }
            Ok(Some(minute))
        }
        other => Err(WorldError::StateError {
            field,
            var,
            source: CoreError::TypeMismatch {
                expected: "Int or Null",
                found: other.type_name(),
                context: "vn_world::trigger_last_fired",
            },
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_send_sync_static_assertions() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<WorldCatalog>();
        assert_send_sync::<crate::LocationDef>();
        assert_send_sync::<crate::ExitDef>();
        assert_send_sync::<crate::ScheduleEntry>();
        assert_send_sync::<crate::QuestDef>();
        assert_send_sync::<crate::QuestStage>();
        assert_send_sync::<crate::TriggerDef>();
        assert_send_sync::<crate::ClueDef>();
        assert_send_sync::<crate::CatalogError>();
        assert_send_sync::<WorldError>();
        assert_send_sync::<InitOutcome>();
        assert_send_sync::<TravelOutcome>();
        assert_send_sync::<EvaluatedExit>();
        assert_send_sync::<FiredTrigger>();
        assert_send_sync::<StateValidationReport>();
    }
}
