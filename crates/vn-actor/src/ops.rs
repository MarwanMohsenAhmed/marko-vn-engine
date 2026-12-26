//! Live-state actor operations over [`vn_state::GameState`].

use vn_core::{Error as CoreError, Id, Value};
use vn_state::GameState;

use crate::appearance::{Appearance, ResolvedLayer};
use crate::catalog::{ActorCatalog, ActorDef, StatDef};
use crate::error::{ActorError, ActorField};

/// Result of initializing one or more actors into [`GameState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InitOutcome {
    /// Number of previously missing variables written with default values.
    ///
    /// Equals `0` when called on an already-initialized, healthy state.
    pub variables_written: usize,
}

/// Outcome of a field mutation (`set_outfit`, `set_pose`, `set_location`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChangeOutcome<T> {
    /// Value before the mutation.
    pub previous: T,
    /// Value after the mutation.
    pub current: T,
}

/// Outcome of a bounded stat mutation (`set_stat`, `add_stat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatChange {
    /// Stat value before the mutation.
    pub before: i64,
    /// Stat value after clamping and storing.
    pub after: i64,
    /// `true` if the target or arithmetic result was clamped to `[min, max]`.
    pub clamped: bool,
}

/// Collect-all diagnostic report produced by [`ActorCatalog::validate_state`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateValidationReport {
    issues: Vec<ActorError>,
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

    /// Returns all collected validation issues in deterministic actor/field order.
    #[must_use]
    pub fn issues(&self) -> &[ActorError] {
        &self.issues
    }

    /// Consumes the report and returns the collected issues.
    #[must_use]
    pub fn into_issues(self) -> Vec<ActorError> {
        self.issues
    }

    /// Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.
    pub fn into_result(self) -> Result<(), Vec<ActorError>> {
        if self.issues.is_empty() {
            Ok(())
        } else {
            Err(self.issues)
        }
    }
}

struct PendingWrite {
    actor: Id,
    field: ActorField,
    var: Id,
    value: Value,
}

impl ActorCatalog {
    /// Initializes a single actor's variables in `state`, writing defaults **only**
    /// for missing variables.
    ///
    /// Existing variables are validated before any writes occur. If any existing
    /// variable has an invalid type, unknown outfit/pose ID, invalid raw ID, or
    /// out-of-range stat value, returns a typed [`ActorError`] leaving `state`
    /// completely unchanged.
    ///
    /// Idempotent on a healthy state (returns `InitOutcome { variables_written: 0 }`).
    pub fn initialize_actor(
        &self,
        state: &mut GameState,
        actor: Id,
    ) -> Result<InitOutcome, ActorError> {
        let def = self.require_actor(actor)?;
        let pending = plan_actor_init(state, def)?;
        apply_pending_writes(state, pending)
    }

    /// Initializes every actor in the catalog into `state` atomically.
    ///
    /// All existing actor variables across the entire catalog are validated before
    /// any missing defaults are written. If any actor has a corrupt existing value,
    /// returns the first [`ActorError`] (in ascending actor ID order) leaving
    /// `state` completely unchanged.
    ///
    /// Idempotent on a healthy state (returns `InitOutcome { variables_written: 0 }`).
    pub fn initialize_all(&self, state: &mut GameState) -> Result<InitOutcome, ActorError> {
        let mut all_pending = Vec::new();
        for def in self.actors() {
            let pending = plan_actor_init(state, def)?;
            all_pending.extend(pending);
        }
        apply_pending_writes(state, all_pending)
    }

    /// Reads the actor's current outfit [`Id`] from `state` without mutating it.
    pub fn get_outfit(&self, state: &GameState, actor: Id) -> Result<Id, ActorError> {
        let def = self.require_actor(actor)?;
        read_outfit(state, def)
    }

    /// Updates the actor's current outfit in `state`, returning the previous and new outfit IDs.
    ///
    /// Requires the actor's outfit variable to already be initialized and valid;
    /// on any error, `state` is left unchanged.
    pub fn set_outfit(
        &self,
        state: &mut GameState,
        actor: Id,
        outfit: Id,
    ) -> Result<ChangeOutcome<Id>, ActorError> {
        let def = self.require_actor(actor)?;
        if !outfit.is_valid() {
            return Err(ActorError::InvalidId { field: "outfit" });
        }
        if def.find_outfit(outfit).is_none() {
            return Err(ActorError::UnknownOutfit { actor, outfit });
        }
        let previous = read_outfit(state, def)?;
        write_var(
            state,
            actor,
            ActorField::Outfit,
            def.outfit_var,
            Value::Id(outfit),
        )?;
        Ok(ChangeOutcome {
            previous,
            current: outfit,
        })
    }

    /// Reads the actor's current pose [`Id`] from `state` without mutating it.
    pub fn get_pose(&self, state: &GameState, actor: Id) -> Result<Id, ActorError> {
        let def = self.require_actor(actor)?;
        read_pose(state, def)
    }

    /// Updates the actor's current pose in `state`, returning the previous and new pose IDs.
    ///
    /// Requires the actor's pose variable to already be initialized and valid;
    /// on any error, `state` is left unchanged.
    pub fn set_pose(
        &self,
        state: &mut GameState,
        actor: Id,
        pose: Id,
    ) -> Result<ChangeOutcome<Id>, ActorError> {
        let def = self.require_actor(actor)?;
        if !pose.is_valid() {
            return Err(ActorError::InvalidId { field: "pose" });
        }
        if def.find_pose(pose).is_none() {
            return Err(ActorError::UnknownPose { actor, pose });
        }
        let previous = read_pose(state, def)?;
        write_var(
            state,
            actor,
            ActorField::Pose,
            def.pose_var,
            Value::Id(pose),
        )?;
        Ok(ChangeOutcome {
            previous,
            current: pose,
        })
    }

    /// Reads the actor's current location (`Some(Id)` or `None` for "nowhere") from `state`.
    ///
    /// Returns [`ActorError::LocationNotTracked`] if the actor has no `location_var`.
    pub fn get_location(&self, state: &GameState, actor: Id) -> Result<Option<Id>, ActorError> {
        let def = self.require_actor(actor)?;
        let loc_var = def
            .location_var
            .ok_or(ActorError::LocationNotTracked { actor })?;
        read_location(state, actor, loc_var)
    }

    /// Updates the actor's current location in `state` (`None` represents "nowhere" via `Value::Null`).
    ///
    /// Location IDs are opaque to `vn-actor` (`vn-world` owns location definitions);
    /// this method validates only that `Some(id)` is non-zero (`Id::is_valid`).
    /// Requires the actor's location variable to already be initialized and valid;
    /// on any error, `state` is left unchanged.
    pub fn set_location(
        &self,
        state: &mut GameState,
        actor: Id,
        location: Option<Id>,
    ) -> Result<ChangeOutcome<Option<Id>>, ActorError> {
        let def = self.require_actor(actor)?;
        let loc_var = def
            .location_var
            .ok_or(ActorError::LocationNotTracked { actor })?;
        if let Some(loc_id) = location {
            if !loc_id.is_valid() {
                return Err(ActorError::InvalidId { field: "location" });
            }
        }
        let previous = read_location(state, actor, loc_var)?;
        let encoded = encode_location(location);
        write_var(state, actor, ActorField::Location, loc_var, encoded)?;
        Ok(ChangeOutcome {
            previous,
            current: location,
        })
    }

    /// Reads a bounded integer stat from `state`, rejecting missing, wrong-type,
    /// or out-of-range stored values without mutating or clamping them.
    pub fn get_stat(&self, state: &GameState, actor: Id, stat: Id) -> Result<i64, ActorError> {
        let def = self.require_actor(actor)?;
        let stat_def = require_stat(def, stat)?;
        read_stat(state, actor, stat_def)
    }

    /// Sets a bounded integer stat in `state`, clamping `value` to `[min, max]`
    /// and reporting whether clamping occurred.
    ///
    /// Requires the stat variable to already be initialized and valid; on any
    /// error, `state` is left unchanged.
    pub fn set_stat(
        &self,
        state: &mut GameState,
        actor: Id,
        stat: Id,
        value: i64,
    ) -> Result<StatChange, ActorError> {
        let def = self.require_actor(actor)?;
        let stat_def = require_stat(def, stat)?;
        let before = read_stat(state, actor, stat_def)?;
        let after = value.clamp(stat_def.min, stat_def.max);
        let clamped = after != value;
        write_var(
            state,
            actor,
            ActorField::Stat(stat),
            stat_def.var,
            Value::Int(after),
        )?;
        Ok(StatChange {
            before,
            after,
            clamped,
        })
    }

    /// Adds `delta` to a bounded integer stat using exact overflow-free `i128`
    /// arithmetic, clamping the result to `[min, max]` and reporting whether
    /// clamping occurred.
    ///
    /// Extreme deltas (such as `i64::MAX` or `i64::MIN`) never panic or wrap;
    /// they saturate to the appropriate bound and set `clamped = true`.
    /// Requires the stat variable to already be initialized and valid; on any
    /// error, `state` is left unchanged.
    pub fn add_stat(
        &self,
        state: &mut GameState,
        actor: Id,
        stat: Id,
        delta: i64,
    ) -> Result<StatChange, ActorError> {
        let def = self.require_actor(actor)?;
        let stat_def = require_stat(def, stat)?;
        let before = read_stat(state, actor, stat_def)?;

        let sum = i128::from(before) + i128::from(delta);
        let clamped_i128 = sum.clamp(i128::from(stat_def.min), i128::from(stat_def.max));
        let after = clamped_i128 as i64;
        let clamped = sum != clamped_i128;

        write_var(
            state,
            actor,
            ActorField::Stat(stat),
            stat_def.var,
            Value::Int(after),
        )?;
        Ok(StatChange {
            before,
            after,
            clamped,
        })
    }

    /// Purely resolves an actor's current [`Appearance`] from `state`.
    ///
    /// Returns the actor ID, current outfit ID, current pose ID, base pose asset ID,
    /// and outfit paper-doll layers in strictly ascending `z` draw order.
    pub fn resolve_appearance(
        &self,
        state: &GameState,
        actor: Id,
    ) -> Result<Appearance, ActorError> {
        let def = self.require_actor(actor)?;
        let outfit_id = read_outfit(state, def)?;
        let pose_id = read_pose(state, def)?;

        let outfit_def = def
            .find_outfit(outfit_id)
            .ok_or(ActorError::UnknownStoredOutfit {
                actor,
                var: def.outfit_var,
                outfit: outfit_id,
            })?;
        let pose_def = def
            .find_pose(pose_id)
            .ok_or(ActorError::UnknownStoredPose {
                actor,
                var: def.pose_var,
                pose: pose_id,
            })?;

        // Layers are already canonicalized in strictly ascending `z` order at catalog build time.
        let layers = outfit_def
            .layers
            .iter()
            .map(|l| ResolvedLayer {
                slot: l.slot,
                asset: l.asset,
                z: l.z,
            })
            .collect();

        Ok(Appearance {
            actor,
            outfit: outfit_id,
            pose: pose_id,
            pose_asset: pose_def.asset,
            layers,
        })
    }

    /// Validates every actor's variables in `state`, collecting all issues in
    /// deterministic ascending actor/field order.
    ///
    /// For each actor:
    /// - All variables absent is valid (cleanly uninitialized).
    /// - All variables present is valid if every variable has the expected type,
    ///   known outfit/pose ID, valid location ID (or `Value::Null`), and stat value
    ///   within `[min, max]`.
    /// - Some variables present and some absent records [`ActorError::PartiallyInitialized`]
    ///   and also validates every present variable so corrupt values are not masked.
    #[must_use]
    pub fn validate_state(&self, state: &GameState) -> StateValidationReport {
        let mut issues = Vec::new();

        for def in self.actors() {
            let actor = def.id;
            let expected_count = 2 + usize::from(def.location_var.is_some()) + def.stats.len();
            let mut missing: Vec<(ActorField, Id)> = Vec::new();
            let mut present_issues: Vec<ActorError> = Vec::new();

            if state.contains(def.outfit_var) {
                if let Err(err) = read_outfit(state, def) {
                    present_issues.push(err);
                }
            } else {
                missing.push((ActorField::Outfit, def.outfit_var));
            }

            if state.contains(def.pose_var) {
                if let Err(err) = read_pose(state, def) {
                    present_issues.push(err);
                }
            } else {
                missing.push((ActorField::Pose, def.pose_var));
            }

            if let Some(loc_var) = def.location_var {
                if state.contains(loc_var) {
                    if let Err(err) = read_location(state, actor, loc_var) {
                        present_issues.push(err);
                    }
                } else {
                    missing.push((ActorField::Location, loc_var));
                }
            }

            for stat_def in &def.stats {
                if state.contains(stat_def.var) {
                    if let Err(err) = read_stat(state, actor, stat_def) {
                        present_issues.push(err);
                    }
                } else {
                    missing.push((ActorField::Stat(stat_def.id), stat_def.var));
                }
            }

            let present_count = expected_count - missing.len();
            if present_count > 0 && !missing.is_empty() {
                issues.push(ActorError::PartiallyInitialized {
                    actor,
                    missing,
                    present_count,
                    expected_count,
                });
            }
            issues.extend(present_issues);
        }

        StateValidationReport { issues }
    }

    fn require_actor(&self, actor: Id) -> Result<&ActorDef, ActorError> {
        if !actor.is_valid() {
            return Err(ActorError::InvalidId { field: "actor" });
        }
        self.actor(actor).ok_or(ActorError::UnknownActor { actor })
    }
}

fn require_stat(def: &ActorDef, stat: Id) -> Result<&StatDef, ActorError> {
    if !stat.is_valid() {
        return Err(ActorError::InvalidId { field: "stat" });
    }
    def.find_stat(stat).ok_or(ActorError::UnknownStat {
        actor: def.id,
        stat,
    })
}

fn plan_actor_init(state: &GameState, def: &ActorDef) -> Result<Vec<PendingWrite>, ActorError> {
    let actor = def.id;
    let mut pending = Vec::new();

    if state.contains(def.outfit_var) {
        let _ = read_outfit(state, def)?;
    } else {
        pending.push(PendingWrite {
            actor,
            field: ActorField::Outfit,
            var: def.outfit_var,
            value: Value::Id(def.default_outfit),
        });
    }

    if state.contains(def.pose_var) {
        let _ = read_pose(state, def)?;
    } else {
        pending.push(PendingWrite {
            actor,
            field: ActorField::Pose,
            var: def.pose_var,
            value: Value::Id(def.default_pose),
        });
    }

    if let Some(loc_var) = def.location_var {
        if state.contains(loc_var) {
            let _ = read_location(state, actor, loc_var)?;
        } else {
            pending.push(PendingWrite {
                actor,
                field: ActorField::Location,
                var: loc_var,
                value: encode_location(def.default_location),
            });
        }
    }

    for stat_def in &def.stats {
        if state.contains(stat_def.var) {
            let _ = read_stat(state, actor, stat_def)?;
        } else {
            pending.push(PendingWrite {
                actor,
                field: ActorField::Stat(stat_def.id),
                var: stat_def.var,
                value: Value::Int(stat_def.default),
            });
        }
    }

    Ok(pending)
}

fn apply_pending_writes(
    state: &mut GameState,
    pending: Vec<PendingWrite>,
) -> Result<InitOutcome, ActorError> {
    let count = pending.len();
    for write in pending {
        write_var(state, write.actor, write.field, write.var, write.value)?;
    }
    Ok(InitOutcome {
        variables_written: count,
    })
}

fn write_var(
    state: &mut GameState,
    actor: Id,
    field: ActorField,
    var: Id,
    value: Value,
) -> Result<(), ActorError> {
    state
        .set(var, value)
        .map(|_| ())
        .map_err(|source| ActorError::StateError {
            actor,
            field,
            var,
            source,
        })
}

fn encode_location(location: Option<Id>) -> Value {
    match location {
        None => Value::Null,
        Some(id) => Value::Id(id),
    }
}

fn read_id_var(state: &GameState, actor: Id, field: ActorField, var: Id) -> Result<Id, ActorError> {
    match state.get_id(var) {
        Ok(id) => {
            if !id.is_valid() {
                return Err(ActorError::StateError {
                    actor,
                    field,
                    var,
                    source: CoreError::InvalidArgument {
                        message: "Value::Id cannot wrap Id::INVALID (0)".to_string(),
                    },
                });
            }
            Ok(id)
        }
        Err(CoreError::UnknownVariable { .. }) => {
            Err(ActorError::NotInitialized { actor, field, var })
        }
        Err(source) => Err(ActorError::StateError {
            actor,
            field,
            var,
            source,
        }),
    }
}

fn read_int_var(
    state: &GameState,
    actor: Id,
    field: ActorField,
    var: Id,
) -> Result<i64, ActorError> {
    match state.get_int(var) {
        Ok(v) => Ok(v),
        Err(CoreError::UnknownVariable { .. }) => {
            Err(ActorError::NotInitialized { actor, field, var })
        }
        Err(source) => Err(ActorError::StateError {
            actor,
            field,
            var,
            source,
        }),
    }
}

fn read_outfit(state: &GameState, def: &ActorDef) -> Result<Id, ActorError> {
    let id = read_id_var(state, def.id, ActorField::Outfit, def.outfit_var)?;
    if def.find_outfit(id).is_none() {
        return Err(ActorError::UnknownStoredOutfit {
            actor: def.id,
            var: def.outfit_var,
            outfit: id,
        });
    }
    Ok(id)
}

fn read_pose(state: &GameState, def: &ActorDef) -> Result<Id, ActorError> {
    let id = read_id_var(state, def.id, ActorField::Pose, def.pose_var)?;
    if def.find_pose(id).is_none() {
        return Err(ActorError::UnknownStoredPose {
            actor: def.id,
            var: def.pose_var,
            pose: id,
        });
    }
    Ok(id)
}

fn read_location(state: &GameState, actor: Id, loc_var: Id) -> Result<Option<Id>, ActorError> {
    let val = state.get(loc_var).ok_or(ActorError::NotInitialized {
        actor,
        field: ActorField::Location,
        var: loc_var,
    })?;
    match val {
        Value::Null => Ok(None),
        Value::Id(id) => {
            if !id.is_valid() {
                return Err(ActorError::StateError {
                    actor,
                    field: ActorField::Location,
                    var: loc_var,
                    source: CoreError::InvalidArgument {
                        message: "Value::Id cannot wrap Id::INVALID (0)".to_string(),
                    },
                });
            }
            Ok(Some(*id))
        }
        other => Err(ActorError::StateError {
            actor,
            field: ActorField::Location,
            var: loc_var,
            source: CoreError::TypeMismatch {
                expected: "Id or Null",
                found: other.type_name(),
                context: "vn_actor::get_location",
            },
        }),
    }
}

fn read_stat(state: &GameState, actor: Id, stat_def: &StatDef) -> Result<i64, ActorError> {
    let val = read_int_var(state, actor, ActorField::Stat(stat_def.id), stat_def.var)?;
    if !stat_def.contains(val) {
        return Err(ActorError::StatOutOfRange {
            actor,
            stat: stat_def.id,
            var: stat_def.var,
            value: val,
            min: stat_def.min,
            max: stat_def.max,
        });
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{LayerDef, OutfitDef, PoseDef};

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    fn sample_actor() -> ActorDef {
        ActorDef {
            id: id(1),
            name_key: id(10),
            outfit_var: id(100),
            pose_var: id(101),
            location_var: Some(id(102)),
            default_outfit: id(200),
            default_pose: id(300),
            default_location: Some(id(400)),
            outfits: vec![OutfitDef {
                id: id(200),
                layers: vec![
                    LayerDef {
                        slot: id(502),
                        asset: id(602),
                        z: 20,
                    },
                    LayerDef {
                        slot: id(501),
                        asset: id(601),
                        z: 10,
                    },
                ],
            }],
            poses: vec![PoseDef {
                id: id(300),
                asset: id(700),
            }],
            stats: vec![StatDef {
                id: id(800),
                var: id(103),
                min: -10,
                max: 10,
                default: 0,
            }],
        }
    }

    #[test]
    fn unit_id_vars_store_value_id_and_reject_int() {
        let catalog = ActorCatalog::new([sample_actor()]).unwrap();
        let mut state = GameState::new(7);
        catalog.initialize_actor(&mut state, id(1)).unwrap();

        assert_eq!(state.get(id(100)), Some(&Value::Id(id(200))));
        assert_eq!(state.get(id(101)), Some(&Value::Id(id(300))));
        assert_eq!(state.get(id(102)), Some(&Value::Id(id(400))));

        state.set(id(100), Value::Int(200)).unwrap();
        state.set(id(101), Value::Int(300)).unwrap();
        state.set(id(102), Value::Int(400)).unwrap();

        assert!(matches!(
            catalog.get_outfit(&state, id(1)),
            Err(ActorError::StateError {
                source: CoreError::TypeMismatch {
                    expected: "Id",
                    found: "Int",
                    ..
                },
                ..
            })
        ));
        assert!(matches!(
            catalog.get_pose(&state, id(1)),
            Err(ActorError::StateError {
                source: CoreError::TypeMismatch {
                    expected: "Id",
                    found: "Int",
                    ..
                },
                ..
            })
        ));
        assert!(matches!(
            catalog.get_location(&state, id(1)),
            Err(ActorError::StateError {
                source: CoreError::TypeMismatch {
                    expected: "Id or Null",
                    found: "Int",
                    ..
                },
                ..
            })
        ));
        let report = catalog.validate_state(&state);
        assert_eq!(report.len(), 3);
    }

    #[test]
    fn unit_stat_def_span_and_contains_full_i64() {
        let stat = StatDef {
            id: id(1),
            var: id(2),
            min: i64::MIN,
            max: i64::MAX,
            default: 0,
        };
        assert_eq!(stat.span(), u64::MAX);
        assert!(stat.contains(i64::MIN));
        assert!(stat.contains(0));
        assert!(stat.contains(i64::MAX));
    }

    #[test]
    fn unit_initialize_and_resolve_appearance_smoke() {
        let catalog = ActorCatalog::new([sample_actor()]).unwrap();
        let mut state = GameState::new(7);
        let init = catalog.initialize_actor(&mut state, id(1)).unwrap();
        assert_eq!(init.variables_written, 4);

        let appearance = catalog.resolve_appearance(&state, id(1)).unwrap();
        assert_eq!(appearance.actor, id(1));
        assert_eq!(appearance.outfit, id(200));
        assert_eq!(appearance.pose, id(300));
        assert_eq!(appearance.pose_asset, id(700));
        assert_eq!(
            appearance.layers,
            vec![
                ResolvedLayer {
                    slot: id(501),
                    asset: id(601),
                    z: 10
                },
                ResolvedLayer {
                    slot: id(502),
                    asset: id(602),
                    z: 20
                },
            ]
        );
    }

    #[test]
    fn unit_send_sync_static_assertions() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ActorCatalog>();
        assert_send_sync::<ActorDef>();
        assert_send_sync::<Appearance>();
        assert_send_sync::<ResolvedLayer>();
        assert_send_sync::<crate::CatalogError>();
        assert_send_sync::<ActorError>();
        assert_send_sync::<StateValidationReport>();
    }
}
