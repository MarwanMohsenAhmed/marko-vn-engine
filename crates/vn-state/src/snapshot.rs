//! Plain-data snapshot DTOs for [`GameState`] and [`PersistentProfile`].
//!
//! These structs use only primitive Rust types and [`vn_core::Value`] so a
//! downstream persistence crate (`vn-save`) can serialize them in any format
//! without `vn-state` depending on `serde`, JSON, CBOR, or file I/O.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Clock, Error, Id, Result, Rng, Value};

use crate::profile::PersistentProfile;
use crate::state::GameState;

/// Plain-data export/import DTO for [`GameState`].
///
/// - `variables`: `(raw_id, value)` pairs; exported in ascending `raw_id` order.
/// - `clock_minutes`: total elapsed logical minutes (`Clock::total_minutes`).
/// - `rng_state`: internal `xoshiro256**` state (`Rng::state`).
/// - `scene` / `anchor`: raw `u32` IDs where `0` represents `None` (unset).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStateSnapshot {
    /// Stored variables as `(id.raw(), value)` pairs (sorted ascending on export).
    pub variables: Vec<(u32, Value)>,
    /// Total elapsed logical minutes.
    pub clock_minutes: u64,
    /// Internal `xoshiro256**` state words.
    pub rng_state: [u64; 4],
    /// Current scene ID (`0` = unset).
    pub scene: u32,
    /// Current anchor ID (`0` = unset).
    pub anchor: u32,
}

impl GameStateSnapshot {
    /// Exports a [`GameState`] into a canonically ordered `GameStateSnapshot`.
    #[must_use]
    pub fn from_state(state: &GameState) -> Self {
        let variables = state
            .iter()
            .map(|(id, value)| (id.raw(), value.clone()))
            .collect();
        Self {
            variables,
            clock_minutes: state.clock().total_minutes(),
            rng_state: state.rng().state(),
            scene: state.scene().map_or(0, Id::raw),
            anchor: state.anchor().map_or(0, Id::raw),
        }
    }

    /// Validates and imports this snapshot into a [`GameState`].
    ///
    /// Accepts variables in any order (normalizing into deterministic [`BTreeMap`]
    /// order), while strictly rejecting:
    /// - Variable ID `0` ([`Id::INVALID`])
    /// - Duplicate variable IDs
    /// - All-zero RNG state `[0, 0, 0, 0]`
    pub fn to_state(&self) -> Result<GameState> {
        let rng = Rng::from_state(self.rng_state)?;
        let clock = Clock::from_total_minutes(self.clock_minutes);
        let scene = Id::from_raw(self.scene);
        let anchor = Id::from_raw(self.anchor);
        let variables = import_variables(&self.variables, "game state")?;

        GameState::from_parts(variables, clock, rng, scene, anchor)
    }
}

/// Plain-data export/import DTO for [`PersistentProfile`].
///
/// - `seen_anchors` / `achievements`: raw `u32` IDs (sorted ascending on export).
/// - `variables`: `(raw_id, value)` pairs (sorted ascending on export).
/// - `completed_playthroughs`: completed run counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistentProfileSnapshot {
    /// Seen anchor raw IDs (sorted ascending on export).
    pub seen_anchors: Vec<u32>,
    /// Unlocked achievement raw IDs (sorted ascending on export).
    pub achievements: Vec<u32>,
    /// Persistent variables as `(id.raw(), value)` pairs (sorted ascending on export).
    pub variables: Vec<(u32, Value)>,
    /// Total completed playthroughs.
    pub completed_playthroughs: u32,
}

impl PersistentProfileSnapshot {
    /// Exports a [`PersistentProfile`] into a canonically ordered `PersistentProfileSnapshot`.
    #[must_use]
    pub fn from_profile(profile: &PersistentProfile) -> Self {
        let seen_anchors = profile.seen_anchors().map(Id::raw).collect();
        let achievements = profile.achievements().map(Id::raw).collect();
        let variables = profile
            .iter_vars()
            .map(|(id, value)| (id.raw(), value.clone()))
            .collect();
        Self {
            seen_anchors,
            achievements,
            variables,
            completed_playthroughs: profile.completed_playthroughs(),
        }
    }

    /// Validates and imports this snapshot into a [`PersistentProfile`].
    ///
    /// Accepts set and variable entries in any order (normalizing into deterministic
    /// ascending [`Id`] order), while strictly rejecting:
    /// - Raw ID `0` ([`Id::INVALID`]) in `seen_anchors`, `achievements`, or `variables`
    /// - Duplicate IDs in `seen_anchors`, `achievements`, or `variables`
    pub fn to_profile(&self) -> Result<PersistentProfile> {
        let seen_anchors = import_id_set(&self.seen_anchors, "seen_anchors")?;
        let achievements = import_id_set(&self.achievements, "achievements")?;
        let variables = import_variables(&self.variables, "persistent profile")?;

        PersistentProfile::from_parts(
            seen_anchors,
            achievements,
            variables,
            self.completed_playthroughs,
        )
    }
}

fn import_variables(
    entries: &[(u32, Value)],
    context: &'static str,
) -> Result<BTreeMap<Id, Value>> {
    let mut map = BTreeMap::new();
    for (raw_id, value) in entries {
        let id = Id::from_raw(*raw_id).ok_or_else(|| Error::InvalidArgument {
            message: format!("{context} snapshot contains invalid variable id 0"),
        })?;
        if map.insert(id, value.clone()).is_some() {
            return Err(Error::InvalidArgument {
                message: format!("{context} snapshot contains duplicate variable id {raw_id}"),
            });
        }
    }
    Ok(map)
}

fn import_id_set(entries: &[u32], field: &'static str) -> Result<BTreeSet<Id>> {
    let mut set = BTreeSet::new();
    for &raw_id in entries {
        let id = Id::from_raw(raw_id).ok_or_else(|| Error::InvalidArgument {
            message: format!("profile snapshot {field} contains invalid id 0"),
        })?;
        if !set.insert(id) {
            return Err(Error::InvalidArgument {
                message: format!("profile snapshot {field} contains duplicate id {raw_id}"),
            });
        }
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn game_state_snapshot_roundtrip_and_unsorted_acceptance() {
        let mut state = GameState::new(999);
        state.set(id(3), Value::Str("cafe".to_string())).unwrap();
        state.set(id(1), Value::Int(50)).unwrap();
        state.set(id(2), Value::Bool(true)).unwrap();
        state.clock_mut().advance(135).unwrap();
        let _ = state.rng_mut().next_u64();
        state.set_position(Some(id(7)), Some(id(8))).unwrap();

        let snap = state.to_snapshot();
        assert_eq!(
            snap.variables.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        let restored = GameState::from_snapshot(&snap).unwrap();
        assert_eq!(restored, state);
        assert_eq!(restored.state_hash(), state.state_hash());

        // Unsorted input without duplicates is accepted and normalizes to the same hash.
        let mut unsorted = snap;
        unsorted.variables.reverse();
        let restored_unsorted = GameState::from_snapshot(&unsorted).unwrap();
        assert_eq!(restored_unsorted.state_hash(), state.state_hash());
    }

    #[test]
    fn profile_snapshot_roundtrip_and_unsorted_acceptance() {
        let mut profile = PersistentProfile::new();
        profile.mark_seen(id(20)).unwrap();
        profile.mark_seen(id(5)).unwrap();
        profile.unlock_achievement(id(12)).unwrap();
        profile.unlock_achievement(id(3)).unwrap();
        profile.set(id(9), Value::float(0.5).unwrap()).unwrap();
        profile.record_completed_playthrough().unwrap();

        let snap = profile.to_snapshot();
        assert_eq!(snap.seen_anchors, vec![5, 20]);
        assert_eq!(snap.achievements, vec![3, 12]);

        let restored = PersistentProfile::from_snapshot(&snap).unwrap();
        assert_eq!(restored, profile);
        assert_eq!(restored.profile_hash(), profile.profile_hash());

        let mut unsorted = snap;
        unsorted.seen_anchors.reverse();
        unsorted.achievements.reverse();
        let restored_unsorted = PersistentProfile::from_snapshot(&unsorted).unwrap();
        assert_eq!(restored_unsorted.profile_hash(), profile.profile_hash());
    }
}
