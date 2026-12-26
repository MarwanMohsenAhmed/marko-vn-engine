//! Unified per-run deterministic simulation state ([`GameState`]).

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Clock, Error, Id, Result, Rng, StateHasher, Value, VarLookup};

use crate::snapshot::GameStateSnapshot;
use crate::stage::StageState;

/// Domain separation tag for [`GameState::state_hash`].
const GAME_STATE_HASH_DOMAIN: &[u8] = b"vn-state:GameState:v1";

/// Unified, serializable simulation state for a single playthrough.
///
/// Sub-engines (story, economy, calendar, wardrobe) operate over `GameState`
/// without owning hidden mutable state, making rollback atomic by construction.
///
/// `GameState` intentionally does **not** own a [`vn_core::Interner`]; content
/// owns string names and state stores compact [`Id`] handles only.
///
/// # Invariants
/// - Every variable key in `variables` satisfies [`Id::is_valid`].
/// - `scene` and `anchor`, when `Some(id)`, satisfy [`Id::is_valid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    variables: BTreeMap<Id, Value>,
    clock: Clock,
    rng: Rng,
    scene: Option<Id>,
    anchor: Option<Id>,
    stage: StageState,
    clues: BTreeSet<Id>,
}

impl GameState {
    /// Creates a fresh simulation state from a 64-bit RNG `seed`.
    ///
    /// Starts with no variables, [`Clock::new()`] (Day 1, 00:00), [`Rng::from_seed`],
    /// and unset `scene` and `anchor` (`None`).
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            variables: BTreeMap::new(),
            clock: Clock::new(),
            rng: Rng::from_seed(seed),
            scene: None,
            anchor: None,
            stage: StageState::new(),
            clues: BTreeSet::new(),
        }
    }

    /// Constructs a `GameState` from explicit components, validating all [`Id`] invariants.
    ///
    /// Returns [`Error::InvalidArgument`] if `scene`, `anchor`, any key or [`Value::Id`] in
    /// `variables`, any ID in `stage`, or any ID in `clues` is [`Id::INVALID`].
    pub fn from_parts(
        variables: BTreeMap<Id, Value>,
        clock: Clock,
        rng: Rng,
        scene: Option<Id>,
        anchor: Option<Id>,
        stage: StageState,
        clues: BTreeSet<Id>,
    ) -> Result<Self> {
        validate_optional_id(scene, "scene")?;
        validate_optional_id(anchor, "anchor")?;
        if variables.contains_key(&Id::INVALID) {
            return Err(Error::InvalidArgument {
                message: "variable id cannot be Id::INVALID (0)".to_string(),
            });
        }
        for value in variables.values() {
            validate_value(value, "variable value")?;
        }
        stage.validate()?;
        if clues.contains(&Id::INVALID) {
            return Err(Error::InvalidArgument {
                message: "clue id cannot be Id::INVALID (0)".to_string(),
            });
        }
        Ok(Self {
            variables,
            clock,
            rng,
            scene,
            anchor,
            stage,
            clues,
        })
    }

    /// Reconstructs a `GameState` from a primitive [`GameStateSnapshot`], rejecting
    /// corrupt or hostile data.
    pub fn from_snapshot(snapshot: &GameStateSnapshot) -> Result<Self> {
        snapshot.to_state()
    }

    /// Exports this state into a plain-data [`GameStateSnapshot`] with variables
    /// sorted in ascending [`Id`] order.
    #[must_use]
    pub fn to_snapshot(&self) -> GameStateSnapshot {
        GameStateSnapshot::from_state(self)
    }

    /// Returns a shared reference to the logical simulation [`Clock`].
    #[must_use]
    pub const fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Returns a mutable reference to the logical simulation [`Clock`].
    pub fn clock_mut(&mut self) -> &mut Clock {
        &mut self.clock
    }

    /// Returns a shared reference to the deterministic [`Rng`].
    #[must_use]
    pub const fn rng(&self) -> &Rng {
        &self.rng
    }

    /// Returns a mutable reference to the deterministic [`Rng`].
    pub fn rng_mut(&mut self) -> &mut Rng {
        &mut self.rng
    }

    /// Returns the current scene [`Id`], or `None` if unset.
    #[must_use]
    pub const fn scene(&self) -> Option<Id> {
        self.scene
    }

    /// Sets or clears the current scene [`Id`].
    ///
    /// Returns [`Error::InvalidArgument`] if `scene` is `Some(Id::INVALID)`.
    pub fn set_scene(&mut self, scene: Option<Id>) -> Result<()> {
        validate_optional_id(scene, "scene")?;
        self.scene = scene;
        Ok(())
    }

    /// Returns the current anchor [`Id`], or `None` if unset.
    #[must_use]
    pub const fn anchor(&self) -> Option<Id> {
        self.anchor
    }

    /// Sets or clears the current anchor [`Id`].
    ///
    /// Returns [`Error::InvalidArgument`] if `anchor` is `Some(Id::INVALID)`.
    pub fn set_anchor(&mut self, anchor: Option<Id>) -> Result<()> {
        validate_optional_id(anchor, "anchor")?;
        self.anchor = anchor;
        Ok(())
    }

    /// Atomically updates both `scene` and `anchor` after validating both IDs.
    ///
    /// If either ID is `Some(Id::INVALID)`, returns [`Error::InvalidArgument`]
    /// without mutating `self`.
    pub fn set_position(&mut self, scene: Option<Id>, anchor: Option<Id>) -> Result<()> {
        validate_optional_id(scene, "scene")?;
        validate_optional_id(anchor, "anchor")?;
        self.scene = scene;
        self.anchor = anchor;
        Ok(())
    }

    /// Returns a shared reference to the deterministic presentation [`StageState`].
    #[must_use]
    pub const fn stage(&self) -> &StageState {
        &self.stage
    }

    /// Returns a mutable reference to the deterministic presentation [`StageState`].
    pub fn stage_mut(&mut self) -> &mut StageState {
        &mut self.stage
    }

    /// Adds `clue` to the run's discovered clue set.
    ///
    /// Returns `Ok(true)` if newly added, `Ok(false)` if already present, or
    /// [`Error::InvalidArgument`] if `clue` is [`Id::INVALID`].
    pub fn add_clue(&mut self, clue: Id) -> Result<bool> {
        validate_id(clue, "clue")?;
        Ok(self.clues.insert(clue))
    }

    /// Removes `clue` from the discovered clue set, returning `true` if it was present.
    pub fn remove_clue(&mut self, clue: Id) -> bool {
        self.clues.remove(&clue)
    }

    /// Returns `true` if `clue` is in the discovered clue set.
    #[must_use]
    pub fn has_clue(&self, clue: Id) -> bool {
        self.clues.contains(&clue)
    }

    /// Returns the number of discovered clues in this run.
    #[must_use]
    pub fn clue_count(&self) -> usize {
        self.clues.len()
    }

    /// Iterates over all discovered clue [`Id`]s in deterministic ascending order.
    pub fn clues(&self) -> impl ExactSizeIterator<Item = Id> + '_ {
        self.clues.iter().copied()
    }

    /// Looks up the value bound to `id`, returning `None` if absent.
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Value> {
        self.variables.get(&id)
    }

    /// Inserts or replaces the value bound to `id`, returning the previous value if any.
    ///
    /// Returns [`Error::InvalidArgument`] if `id` is [`Id::INVALID`] or `value` is
    /// `Value::Id(Id::INVALID)`.
    pub fn set(&mut self, id: Id, value: Value) -> Result<Option<Value>> {
        validate_id(id, "variable")?;
        validate_value(&value, "variable value")?;
        Ok(self.variables.insert(id, value))
    }

    /// Removes the variable bound to `id`, returning its previous value if present.
    pub fn remove(&mut self, id: Id) -> Option<Value> {
        self.variables.remove(&id)
    }

    /// Returns `true` if a variable with `id` is currently stored.
    #[must_use]
    pub fn contains(&self, id: Id) -> bool {
        self.variables.contains_key(&id)
    }

    /// Returns the number of stored variables.
    #[must_use]
    pub fn len(&self) -> usize {
        self.variables.len()
    }

    /// Returns `true` if no variables are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }

    /// Iterates over all stored variables in deterministic ascending [`Id`] order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Id, &Value)> {
        self.variables.iter().map(|(&id, value)| (id, value))
    }

    /// Returns the `i64` stored at `id`.
    ///
    /// Returns [`Error::UnknownVariable`] if `id` is missing, or
    /// [`Error::TypeMismatch`] if the stored value is not [`Value::Int`].
    pub fn get_int(&self, id: Id) -> Result<i64> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_int().ok_or(Error::TypeMismatch {
            expected: "Int",
            found: val.type_name(),
            context: "GameState::get_int",
        })
    }

    /// Returns the `bool` stored at `id`.
    ///
    /// Returns [`Error::UnknownVariable`] if `id` is missing, or
    /// [`Error::TypeMismatch`] if the stored value is not [`Value::Bool`].
    pub fn get_bool(&self, id: Id) -> Result<bool> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_bool().ok_or(Error::TypeMismatch {
            expected: "Bool",
            found: val.type_name(),
            context: "GameState::get_bool",
        })
    }

    /// Returns the finite `f64` stored at `id`.
    ///
    /// Returns [`Error::UnknownVariable`] if `id` is missing, or
    /// [`Error::TypeMismatch`] if the stored value is not [`Value::Float`].
    pub fn get_float(&self, id: Id) -> Result<f64> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_float().ok_or(Error::TypeMismatch {
            expected: "Float",
            found: val.type_name(),
            context: "GameState::get_float",
        })
    }

    /// Returns the string slice stored at `id`.
    ///
    /// Returns [`Error::UnknownVariable`] if `id` is missing, or
    /// [`Error::TypeMismatch`] if the stored value is not [`Value::Str`].
    pub fn get_str(&self, id: Id) -> Result<&str> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_str().ok_or(Error::TypeMismatch {
            expected: "Str",
            found: val.type_name(),
            context: "GameState::get_str",
        })
    }

    /// Returns the [`Id`] stored at `id`.
    ///
    /// Returns [`Error::UnknownVariable`] if `id` is missing, or
    /// [`Error::TypeMismatch`] if the stored value is not [`Value::Id`].
    pub fn get_id(&self, id: Id) -> Result<Id> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_id().ok_or(Error::TypeMismatch {
            expected: "Id",
            found: val.type_name(),
            context: "GameState::get_id",
        })
    }

    /// Stores a validated [`Id`] value at variable `id`, returning the previous value if any.
    ///
    /// Returns [`Error::InvalidArgument`] if either `id` or `value` is [`Id::INVALID`].
    pub fn set_id(&mut self, id: Id, value: Id) -> Result<Option<Value>> {
        validate_id(id, "variable")?;
        let wrapped = Value::id(value)?;
        Ok(self.variables.insert(id, wrapped))
    }

    /// Adds `delta` to the integer variable at `id` using checked arithmetic,
    /// storing and returning the updated value.
    ///
    /// Returns:
    /// - [`Error::UnknownVariable`] if `id` is not present (missing variables are
    ///   never silently treated as zero).
    /// - [`Error::TypeMismatch`] if the variable is not [`Value::Int`].
    /// - [`Error::IntegerOverflow`] if `current + delta` overflows `i64` (the
    ///   stored value is left unchanged on error).
    pub fn add_int(&mut self, id: Id, delta: i64) -> Result<i64> {
        let slot = self
            .variables
            .get_mut(&id)
            .ok_or(Error::UnknownVariable { id })?;
        match slot {
            Value::Int(current) => {
                let updated = current.checked_add(delta).ok_or(Error::IntegerOverflow)?;
                *current = updated;
                Ok(updated)
            }
            other => Err(Error::TypeMismatch {
                expected: "Int",
                found: other.type_name(),
                context: "GameState::add_int",
            }),
        }
    }

    /// Computes a deterministic, platform-independent 64-bit hash covering all
    /// simulation state: clock minutes, RNG state, scene, anchor, and all
    /// variables in ascending [`Id`] order.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_bytes(GAME_STATE_HASH_DOMAIN);
        hasher.write_u64(self.clock.total_minutes());
        for word in self.rng.state() {
            hasher.write_u64(word);
        }
        hasher.write_u32(self.scene.map_or(0, Id::raw));
        hasher.write_u32(self.anchor.map_or(0, Id::raw));
        hasher.write_u64(self.variables.len() as u64);
        for (&id, value) in &self.variables {
            hasher.write_u32(id.raw());
            hasher.write_value(value);
        }
        self.stage.write_hash(&mut hasher);
        hasher.write_u64(self.clues.len() as u64);
        for &clue in &self.clues {
            hasher.write_u32(clue.raw());
        }
        hasher.finish()
    }
}

impl VarLookup for GameState {
    fn get(&self, id: Id) -> Option<&Value> {
        Self::get(self, id)
    }
}

pub(crate) fn validate_id(id: Id, field: &'static str) -> Result<()> {
    if !id.is_valid() {
        return Err(Error::InvalidArgument {
            message: format!("{field} id cannot be Id::INVALID (0)"),
        });
    }
    Ok(())
}

pub(crate) fn validate_optional_id(id: Option<Id>, field: &'static str) -> Result<()> {
    if let Some(inner) = id {
        validate_id(inner, field)?;
    }
    Ok(())
}

pub(crate) fn validate_value(value: &Value, field: &'static str) -> Result<()> {
    if let Value::Id(id) = value {
        validate_id(*id, field)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn new_state_defaults_and_position_validation() {
        let mut state = GameState::new(42);
        assert!(state.is_empty());
        assert_eq!(state.len(), 0);
        assert_eq!(state.clock().total_minutes(), 0);
        assert_eq!(state.rng(), &Rng::from_seed(42));
        assert_eq!(state.scene(), None);
        assert_eq!(state.anchor(), None);

        assert!(matches!(
            state.set_scene(Some(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            state.set_anchor(Some(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));

        // set_position is atomic: invalid anchor must not mutate scene.
        assert!(matches!(
            state.set_position(Some(id(1)), Some(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));
        assert_eq!(state.scene(), None);
        assert_eq!(state.anchor(), None);

        state.set_position(Some(id(10)), Some(id(20))).unwrap();
        assert_eq!(state.scene(), Some(id(10)));
        assert_eq!(state.anchor(), Some(id(20)));
    }

    #[test]
    fn variable_crud_typed_helpers_and_checked_add_int() {
        let mut state = GameState::new(1);
        let gold = id(1);
        let flag = id(2);
        let ratio = id(3);
        let name = id(4);
        let missing = id(99);

        assert!(matches!(
            state.set(Id::INVALID, Value::Int(1)),
            Err(Error::InvalidArgument { .. })
        ));

        state.set(gold, Value::Int(100)).unwrap();
        state.set(flag, Value::Bool(true)).unwrap();
        state.set(ratio, Value::float(1.25).unwrap()).unwrap();
        state.set(name, Value::Str("Marko".to_string())).unwrap();

        assert_eq!(state.len(), 4);
        assert!(state.contains(gold));
        assert!(!state.contains(missing));

        assert_eq!(state.get_int(gold), Ok(100));
        assert_eq!(state.get_bool(flag), Ok(true));
        assert_eq!(state.get_float(ratio), Ok(1.25));
        assert_eq!(state.get_str(name), Ok("Marko"));

        // Missing vs wrong type produce distinct errors.
        assert_eq!(
            state.get_int(missing),
            Err(Error::UnknownVariable { id: missing })
        );
        assert_eq!(
            state.get_bool(missing),
            Err(Error::UnknownVariable { id: missing })
        );
        assert_eq!(
            state.get_float(missing),
            Err(Error::UnknownVariable { id: missing })
        );
        assert_eq!(
            state.get_str(missing),
            Err(Error::UnknownVariable { id: missing })
        );
        assert!(matches!(
            state.get_int(flag),
            Err(Error::TypeMismatch {
                expected: "Int",
                found: "Bool",
                ..
            })
        ));
        assert!(matches!(
            state.get_bool(gold),
            Err(Error::TypeMismatch {
                expected: "Bool",
                found: "Int",
                ..
            })
        ));
        assert!(matches!(
            state.get_float(gold),
            Err(Error::TypeMismatch {
                expected: "Float",
                found: "Int",
                ..
            })
        ));
        assert!(matches!(
            state.get_str(gold),
            Err(Error::TypeMismatch {
                expected: "Str",
                found: "Int",
                ..
            })
        ));

        // Checked add_int.
        assert_eq!(state.add_int(gold, 50), Ok(150));
        assert_eq!(state.add_int(gold, -30), Ok(120));
        assert_eq!(
            state.add_int(missing, 1),
            Err(Error::UnknownVariable { id: missing })
        );
        assert!(matches!(
            state.add_int(flag, 1),
            Err(Error::TypeMismatch {
                expected: "Int",
                found: "Bool",
                ..
            })
        ));

        state.set(gold, Value::Int(i64::MAX)).unwrap();
        assert_eq!(state.add_int(gold, 1), Err(Error::IntegerOverflow));
        assert_eq!(state.get_int(gold), Ok(i64::MAX));

        assert_eq!(state.remove(gold), Some(Value::Int(i64::MAX)));
        assert!(!state.contains(gold));
    }

    #[test]
    fn from_parts_rejects_invalid_ids() {
        let mut bad_vars = BTreeMap::new();
        bad_vars.insert(Id::INVALID, Value::Int(1));
        assert!(matches!(
            GameState::from_parts(
                bad_vars,
                Clock::new(),
                Rng::from_seed(1),
                None,
                None,
                StageState::new(),
                BTreeSet::new(),
            ),
            Err(Error::InvalidArgument { .. })
        ));

        let mut bad_val_vars = BTreeMap::new();
        bad_val_vars.insert(id(1), Value::Id(Id::INVALID));
        assert!(matches!(
            GameState::from_parts(
                bad_val_vars,
                Clock::new(),
                Rng::from_seed(1),
                None,
                None,
                StageState::new(),
                BTreeSet::new(),
            ),
            Err(Error::InvalidArgument { .. })
        ));

        assert!(matches!(
            GameState::from_parts(
                BTreeMap::new(),
                Clock::new(),
                Rng::from_seed(1),
                Some(Id::INVALID),
                None,
                StageState::new(),
                BTreeSet::new(),
            ),
            Err(Error::InvalidArgument { .. })
        ));

        let mut bad_clues = BTreeSet::new();
        bad_clues.insert(Id::INVALID);
        assert!(matches!(
            GameState::from_parts(
                BTreeMap::new(),
                Clock::new(),
                Rng::from_seed(1),
                None,
                None,
                StageState::new(),
                bad_clues,
            ),
            Err(Error::InvalidArgument { .. })
        ));
    }

    #[test]
    fn get_id_set_id_and_clues_validation() {
        let mut state = GameState::new(9);
        let loc = id(10);
        let market = id(20);
        let clue_a = id(30);

        assert!(matches!(
            state.set_id(Id::INVALID, market),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            state.set_id(loc, Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            state.set(loc, Value::Id(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            state.add_clue(Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));

        state.set_id(loc, market).unwrap();
        assert_eq!(state.get_id(loc), Ok(market));
        assert!(matches!(
            state.get_int(loc),
            Err(Error::TypeMismatch {
                expected: "Int",
                found: "Id",
                ..
            })
        ));
        state.set(id(11), Value::Int(20)).unwrap();
        assert!(matches!(
            state.get_id(id(11)),
            Err(Error::TypeMismatch {
                expected: "Id",
                found: "Int",
                ..
            })
        ));

        assert_eq!(state.add_clue(clue_a), Ok(true));
        assert_eq!(state.add_clue(clue_a), Ok(false));
        assert!(state.has_clue(clue_a));
        assert_eq!(state.clue_count(), 1);
        assert!(state.remove_clue(clue_a));
        assert!(!state.has_clue(clue_a));
    }

    #[test]
    fn iteration_order_is_deterministic_by_id() {
        let mut state = GameState::new(7);
        state.set(id(30), Value::Int(3)).unwrap();
        state.set(id(10), Value::Int(1)).unwrap();
        state.set(id(20), Value::Int(2)).unwrap();

        let keys: Vec<u32> = state.iter().map(|(k, _)| k.raw()).collect();
        assert_eq!(keys, vec![10, 20, 30]);
    }
}
