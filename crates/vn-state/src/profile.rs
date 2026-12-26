//! Cross-run persistent player profile ([`PersistentProfile`]).

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Error, Id, Result, StateHasher, Value, VarLookup};

use crate::snapshot::PersistentProfileSnapshot;
use crate::state::{validate_id, validate_value};

/// Domain separation tag for [`PersistentProfile::profile_hash`].
const PROFILE_HASH_DOMAIN: &[u8] = b"vn-state:PersistentProfile:v1";

/// Persistent player data shared across playthroughs.
///
/// # Rollback Invariant
/// **Rollback never touches `PersistentProfile`.**
/// Seen anchors and unlocked achievements are monotonic player-level facts.
/// Keeping `PersistentProfile` strictly outside [`crate::Rollback`] snapshots
/// prevents inconsistencies such as spending currency, unlocking an achievement,
/// and rolling back while keeping or losing cross-run state unpredictably.
///
/// Wall-clock play duration is deliberately excluded because it is non-deterministic
/// platform telemetry; deterministic in-game time belongs in [`vn_core::Clock`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PersistentProfile {
    seen_anchors: BTreeSet<(Id, Id)>,
    achievements: BTreeSet<Id>,
    variables: BTreeMap<Id, Value>,
    completed_playthroughs: u32,
}

impl PersistentProfile {
    /// Creates an empty persistent profile.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructs a `PersistentProfile` from explicit components, validating all [`Id`]s.
    ///
    /// Returns [`Error::InvalidArgument`] if `seen_anchors`, `achievements`, or
    /// `variables` contains [`Id::INVALID`].
    pub fn from_parts(
        seen_anchors: BTreeSet<(Id, Id)>,
        achievements: BTreeSet<Id>,
        variables: BTreeMap<Id, Value>,
        completed_playthroughs: u32,
    ) -> Result<Self> {
        for &(program, anchor) in &seen_anchors {
            validate_id(program, "seen anchor program")?;
            validate_id(anchor, "seen anchor")?;
        }
        if achievements.contains(&Id::INVALID) {
            return Err(Error::InvalidArgument {
                message: "achievement id cannot be Id::INVALID (0)".to_string(),
            });
        }
        if variables.contains_key(&Id::INVALID) {
            return Err(Error::InvalidArgument {
                message: "persistent variable id cannot be Id::INVALID (0)".to_string(),
            });
        }
        for value in variables.values() {
            validate_value(value, "persistent variable value")?;
        }
        Ok(Self {
            seen_anchors,
            achievements,
            variables,
            completed_playthroughs,
        })
    }

    /// Reconstructs a `PersistentProfile` from a primitive [`PersistentProfileSnapshot`],
    /// rejecting corrupt or hostile data.
    pub fn from_snapshot(snapshot: &PersistentProfileSnapshot) -> Result<Self> {
        snapshot.to_profile()
    }

    /// Exports this profile into a plain-data [`PersistentProfileSnapshot`] with
    /// canonically sorted sets and variables.
    #[must_use]
    pub fn to_snapshot(&self) -> PersistentProfileSnapshot {
        PersistentProfileSnapshot::from_profile(self)
    }

    /// Marks `(program, anchor)` as seen (monotonic; never undone by rollback).
    ///
    /// Returns `Ok(true)` if newly added, `Ok(false)` if already seen,
    /// or [`Error::InvalidArgument`] if `program` or `anchor` is [`Id::INVALID`].
    pub fn mark_seen(&mut self, program: Id, anchor: Id) -> Result<bool> {
        validate_id(program, "seen anchor program")?;
        validate_id(anchor, "seen anchor")?;
        Ok(self.seen_anchors.insert((program, anchor)))
    }

    /// Returns `true` if `(program, anchor)` has been seen in any playthrough.
    #[must_use]
    pub fn has_seen(&self, program: Id, anchor: Id) -> bool {
        self.seen_anchors.contains(&(program, anchor))
    }

    /// Returns the number of distinct seen `(program, anchor)` pairs.
    #[must_use]
    pub fn seen_count(&self) -> usize {
        self.seen_anchors.len()
    }

    /// Iterates over all seen `(program, anchor)` [`Id`] pairs in deterministic ascending order.
    pub fn seen_anchors(&self) -> impl ExactSizeIterator<Item = (Id, Id)> + '_ {
        self.seen_anchors.iter().copied()
    }

    /// Iterates over all seen anchor [`Id`]s for `program` in deterministic ascending order.
    pub fn seen_anchors_for_program(&self, program: Id) -> impl Iterator<Item = Id> + '_ {
        self.seen_anchors
            .iter()
            .filter(move |&&(p, _)| p == program)
            .map(|&(_, anchor)| anchor)
    }

    /// Unlocks `achievement` (monotonic; never undone by rollback).
    ///
    /// Returns `Ok(true)` if newly unlocked, `Ok(false)` if already unlocked,
    /// or [`Error::InvalidArgument`] if `achievement` is [`Id::INVALID`].
    pub fn unlock_achievement(&mut self, achievement: Id) -> Result<bool> {
        validate_id(achievement, "achievement")?;
        Ok(self.achievements.insert(achievement))
    }

    /// Returns `true` if `achievement` has been unlocked.
    #[must_use]
    pub fn has_achievement(&self, achievement: Id) -> bool {
        self.achievements.contains(&achievement)
    }

    /// Returns the number of unlocked achievements.
    #[must_use]
    pub fn achievement_count(&self) -> usize {
        self.achievements.len()
    }

    /// Iterates over all unlocked achievement [`Id`]s in deterministic ascending order.
    pub fn achievements(&self) -> impl ExactSizeIterator<Item = Id> + '_ {
        self.achievements.iter().copied()
    }

    /// Looks up a persistent variable by `id`.
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Value> {
        self.variables.get(&id)
    }

    /// Sets or replaces a persistent variable, returning its previous value if any.
    ///
    /// Returns [`Error::InvalidArgument`] if `id` is [`Id::INVALID`].
    pub fn set(&mut self, id: Id, value: Value) -> Result<Option<Value>> {
        validate_id(id, "persistent variable")?;
        validate_value(&value, "persistent variable value")?;
        Ok(self.variables.insert(id, value))
    }

    /// Removes a persistent variable, returning its previous value if present.
    pub fn remove(&mut self, id: Id) -> Option<Value> {
        self.variables.remove(&id)
    }

    /// Returns `true` if a persistent variable with `id` is stored.
    #[must_use]
    pub fn contains(&self, id: Id) -> bool {
        self.variables.contains_key(&id)
    }

    /// Returns the number of stored persistent variables.
    #[must_use]
    pub fn var_len(&self) -> usize {
        self.variables.len()
    }

    /// Iterates over all persistent variables in deterministic ascending [`Id`] order.
    pub fn iter_vars(&self) -> impl ExactSizeIterator<Item = (Id, &Value)> {
        self.variables.iter().map(|(&id, value)| (id, value))
    }

    /// Returns the `i64` stored at persistent variable `id`.
    pub fn get_int(&self, id: Id) -> Result<i64> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_int().ok_or(Error::TypeMismatch {
            expected: "Int",
            found: val.type_name(),
            context: "PersistentProfile::get_int",
        })
    }

    /// Returns the `bool` stored at persistent variable `id`.
    pub fn get_bool(&self, id: Id) -> Result<bool> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_bool().ok_or(Error::TypeMismatch {
            expected: "Bool",
            found: val.type_name(),
            context: "PersistentProfile::get_bool",
        })
    }

    /// Returns the finite `f64` stored at persistent variable `id`.
    pub fn get_float(&self, id: Id) -> Result<f64> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_float().ok_or(Error::TypeMismatch {
            expected: "Float",
            found: val.type_name(),
            context: "PersistentProfile::get_float",
        })
    }

    /// Returns the string slice stored at persistent variable `id`.
    pub fn get_str(&self, id: Id) -> Result<&str> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_str().ok_or(Error::TypeMismatch {
            expected: "Str",
            found: val.type_name(),
            context: "PersistentProfile::get_str",
        })
    }

    /// Returns the [`Id`] stored at persistent variable `id`.
    pub fn get_id(&self, id: Id) -> Result<Id> {
        let val = self.get(id).ok_or(Error::UnknownVariable { id })?;
        val.as_id().ok_or(Error::TypeMismatch {
            expected: "Id",
            found: val.type_name(),
            context: "PersistentProfile::get_id",
        })
    }

    /// Stores a validated [`Id`] value at persistent variable `id`.
    pub fn set_id(&mut self, id: Id, value: Id) -> Result<Option<Value>> {
        validate_id(id, "persistent variable")?;
        let wrapped = Value::id(value)?;
        Ok(self.variables.insert(id, wrapped))
    }

    /// Adds `delta` to the integer persistent variable at `id` using checked arithmetic.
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
                context: "PersistentProfile::add_int",
            }),
        }
    }

    /// Returns the number of completed playthroughs.
    #[must_use]
    pub const fn completed_playthroughs(&self) -> u32 {
        self.completed_playthroughs
    }

    /// Increments the completed playthrough counter by 1, returning the new count
    /// or [`Error::IntegerOverflow`] if already at `u32::MAX`.
    pub fn record_completed_playthrough(&mut self) -> Result<u32> {
        self.completed_playthroughs = self
            .completed_playthroughs
            .checked_add(1)
            .ok_or(Error::IntegerOverflow)?;
        Ok(self.completed_playthroughs)
    }

    /// Computes a deterministic, platform-independent 64-bit hash of the profile.
    #[must_use]
    pub fn profile_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_bytes(PROFILE_HASH_DOMAIN);
        hasher.write_u32(self.completed_playthroughs);

        hasher.write_u64(self.seen_anchors.len() as u64);
        for &(program, anchor) in &self.seen_anchors {
            hasher.write_u32(program.raw());
            hasher.write_u32(anchor.raw());
        }

        hasher.write_u64(self.achievements.len() as u64);
        for &achievement in &self.achievements {
            hasher.write_u32(achievement.raw());
        }

        hasher.write_u64(self.variables.len() as u64);
        for (&id, value) in &self.variables {
            hasher.write_u32(id.raw());
            hasher.write_value(value);
        }

        hasher.finish()
    }
}

impl VarLookup for PersistentProfile {
    fn get(&self, id: Id) -> Option<&Value> {
        Self::get(self, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn seen_achievements_vars_and_counters() {
        let mut profile = PersistentProfile::new();
        assert_eq!(profile.seen_count(), 0);
        assert_eq!(profile.achievement_count(), 0);
        assert_eq!(profile.var_len(), 0);
        assert_eq!(profile.completed_playthroughs(), 0);

        assert!(matches!(
            profile.mark_seen(Id::INVALID, id(5)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            profile.mark_seen(id(1), Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            profile.unlock_achievement(Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            profile.set(Id::INVALID, Value::Bool(true)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            profile.set(id(1), Value::Id(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));

        assert_eq!(profile.mark_seen(id(1), id(5)), Ok(true));
        assert_eq!(profile.mark_seen(id(1), id(5)), Ok(false));
        assert_eq!(profile.mark_seen(id(1), id(2)), Ok(true));
        assert_eq!(profile.mark_seen(id(2), id(5)), Ok(true));
        assert!(profile.has_seen(id(1), id(2)));
        assert!(profile.has_seen(id(2), id(5)));
        assert!(!profile.has_seen(id(2), id(2)));
        assert!(!profile.has_seen(id(1), id(9)));
        let seen: Vec<(u32, u32)> = profile
            .seen_anchors()
            .map(|(p, a)| (p.raw(), a.raw()))
            .collect();
        assert_eq!(seen, vec![(1, 2), (1, 5), (2, 5)]);
        let p1_seen: Vec<u32> = profile
            .seen_anchors_for_program(id(1))
            .map(Id::raw)
            .collect();
        assert_eq!(p1_seen, vec![2, 5]);

        assert_eq!(profile.unlock_achievement(id(10)), Ok(true));
        assert_eq!(profile.unlock_achievement(id(10)), Ok(false));
        assert!(profile.has_achievement(id(10)));

        profile.set(id(1), Value::Int(3)).unwrap();
        assert_eq!(profile.add_int(id(1), 2), Ok(5));
        assert_eq!(profile.get_int(id(1)), Ok(5));

        assert_eq!(profile.record_completed_playthrough(), Ok(1));
        assert_eq!(profile.completed_playthroughs(), 1);
    }

    #[test]
    fn completed_playthroughs_overflow_errors() {
        let mut profile = PersistentProfile::from_parts(
            BTreeSet::new(),
            BTreeSet::new(),
            BTreeMap::new(),
            u32::MAX,
        )
        .unwrap();
        assert_eq!(
            profile.record_completed_playthrough(),
            Err(Error::IntegerOverflow)
        );
        assert_eq!(profile.completed_playthroughs(), u32::MAX);
    }

    #[test]
    fn profile_hash_distinguishes_sets_with_identical_ids() {
        let mut p1 = PersistentProfile::new();
        p1.mark_seen(id(1), id(2)).unwrap();

        let mut p2 = PersistentProfile::new();
        p2.mark_seen(id(2), id(1)).unwrap();

        let mut p3 = PersistentProfile::new();
        p3.unlock_achievement(id(1)).unwrap();

        assert_ne!(p1.profile_hash(), p2.profile_hash());
        assert_ne!(p1.profile_hash(), p3.profile_hash());
    }
}
