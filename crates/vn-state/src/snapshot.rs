//! Plain-data snapshot DTOs for [`GameState`], [`StageState`], and [`PersistentProfile`].
//!
//! These structs use only primitive Rust types and [`vn_core::Value`] so a
//! downstream persistence crate (`vn-save`) can serialize them in any format
//! without `vn-state` depending on `serde`, JSON, CBOR, or file I/O.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{Clock, Error, Id, Result, Rng, Value};

use crate::profile::PersistentProfile;
use crate::stage::{StageActor, StageState};
use crate::state::{validate_value, GameState};

/// Plain-data snapshot DTO for a single visible actor on stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageActorSnapshot {
    /// Interned actor raw ID (must be non-zero).
    pub actor: u32,
    /// Interned sprite/pose asset raw ID (must be non-zero).
    pub asset: u32,
    /// Logical z-ordering layer.
    pub layer: i32,
    /// Logical horizontal coordinate.
    pub x: i32,
    /// Logical vertical coordinate.
    pub y: i32,
}

/// Plain-data export/import DTO for [`StageState`].
///
/// - `background`: raw `u32` ID where `0` represents `None` (unset).
/// - `actors`: visible actors sorted ascending by `actor` ID on export.
/// - `audio`: `(channel_raw_id, cue_raw_id)` pairs sorted ascending by `channel` ID on export.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StageStateSnapshot {
    /// Current background asset raw ID (`0` = unset).
    pub background: u32,
    /// Visible actors (sorted ascending by `actor` ID on export).
    pub actors: Vec<StageActorSnapshot>,
    /// Active audio channels as `(channel, cue)` raw ID pairs (sorted ascending on export).
    pub audio: Vec<(u32, u32)>,
}

impl StageStateSnapshot {
    /// Exports a [`StageState`] into a canonically ordered `StageStateSnapshot`.
    #[must_use]
    pub fn from_stage(stage: &StageState) -> Self {
        let actors = stage
            .actors()
            .iter()
            .map(|(&actor, entry)| StageActorSnapshot {
                actor: actor.raw(),
                asset: entry.asset.raw(),
                layer: entry.layer,
                x: entry.x,
                y: entry.y,
            })
            .collect();
        let audio = stage
            .audio()
            .iter()
            .map(|(&channel, &cue)| (channel.raw(), cue.raw()))
            .collect();
        Self {
            background: stage.background().map_or(0, Id::raw),
            actors,
            audio,
        }
    }

    /// Validates and imports this snapshot into a [`StageState`].
    ///
    /// Accepts `actors` and `audio` in any order (normalizing into deterministic
    /// [`BTreeMap`] order), while strictly rejecting:
    /// - Raw ID `0` ([`Id::INVALID`]) for any actor, actor asset, audio channel, or audio cue
    /// - Duplicate actor IDs or duplicate audio channel IDs
    pub fn to_stage(&self) -> Result<StageState> {
        let background = Id::from_raw(self.background);

        let mut actors = BTreeMap::new();
        for entry in &self.actors {
            let actor_id = Id::from_raw(entry.actor).ok_or_else(|| Error::InvalidArgument {
                message: "stage snapshot contains invalid actor id 0".to_string(),
            })?;
            let asset_id = Id::from_raw(entry.asset).ok_or_else(|| Error::InvalidArgument {
                message: "stage snapshot contains invalid actor asset id 0".to_string(),
            })?;
            let stage_actor = StageActor {
                asset: asset_id,
                layer: entry.layer,
                x: entry.x,
                y: entry.y,
            };
            if actors.insert(actor_id, stage_actor).is_some() {
                return Err(Error::InvalidArgument {
                    message: format!("stage snapshot contains duplicate actor id {}", entry.actor),
                });
            }
        }

        let mut audio = BTreeMap::new();
        for &(raw_channel, raw_cue) in &self.audio {
            let channel = Id::from_raw(raw_channel).ok_or_else(|| Error::InvalidArgument {
                message: "stage snapshot contains invalid audio channel id 0".to_string(),
            })?;
            let cue = Id::from_raw(raw_cue).ok_or_else(|| Error::InvalidArgument {
                message: "stage snapshot contains invalid audio cue id 0".to_string(),
            })?;
            if audio.insert(channel, cue).is_some() {
                return Err(Error::InvalidArgument {
                    message: format!(
                        "stage snapshot contains duplicate audio channel id {raw_channel}"
                    ),
                });
            }
        }

        StageState::from_parts(background, actors, audio)
    }
}

/// Plain-data export/import DTO for [`GameState`].
///
/// - `variables`: `(raw_id, value)` pairs; exported in ascending `raw_id` order.
/// - `clock_minutes`: total elapsed logical minutes (`Clock::total_minutes`).
/// - `rng_state`: internal `xoshiro256**` state (`Rng::state`).
/// - `scene` / `anchor`: raw `u32` IDs where `0` represents `None` (unset).
/// - `stage`: presentation stage state snapshot.
/// - `clues`: discovered clue raw IDs (sorted ascending on export).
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
    /// Presentation stage state snapshot.
    pub stage: StageStateSnapshot,
    /// Discovered clue raw IDs (sorted ascending on export).
    pub clues: Vec<u32>,
}

impl GameStateSnapshot {
    /// Exports a [`GameState`] into a canonically ordered `GameStateSnapshot`.
    #[must_use]
    pub fn from_state(state: &GameState) -> Self {
        let variables = state
            .iter()
            .map(|(id, value)| (id.raw(), value.clone()))
            .collect();
        let stage = StageStateSnapshot::from_stage(state.stage());
        let clues = state.clues().map(Id::raw).collect();
        Self {
            variables,
            clock_minutes: state.clock().total_minutes(),
            rng_state: state.rng().state(),
            scene: state.scene().map_or(0, Id::raw),
            anchor: state.anchor().map_or(0, Id::raw),
            stage,
            clues,
        }
    }

    /// Validates and imports this snapshot into a [`GameState`].
    ///
    /// Accepts variables, stage maps, and clues in any order (normalizing into
    /// deterministic B-tree order), while strictly rejecting:
    /// - Variable ID `0` ([`Id::INVALID`]) or `Value::Id(Id::INVALID)`
    /// - Duplicate variable IDs
    /// - All-zero RNG state `[0, 0, 0, 0]`
    /// - Invalid (`0`) or duplicate IDs in `stage` or `clues`
    pub fn to_state(&self) -> Result<GameState> {
        let rng = Rng::from_state(self.rng_state)?;
        let clock = Clock::from_total_minutes(self.clock_minutes);
        let scene = Id::from_raw(self.scene);
        let anchor = Id::from_raw(self.anchor);
        let variables = import_variables(&self.variables, "game state")?;
        let stage = self.stage.to_stage()?;
        let clues = import_id_set(&self.clues, "game state", "clues")?;

        GameState::from_parts(variables, clock, rng, scene, anchor, stage, clues)
    }
}

/// Plain-data export/import DTO for [`PersistentProfile`].
///
/// - `seen_anchors`: `(program_raw_id, anchor_raw_id)` pairs (sorted ascending on export).
/// - `achievements`: raw `u32` IDs (sorted ascending on export).
/// - `variables`: `(raw_id, value)` pairs (sorted ascending on export).
/// - `completed_playthroughs`: completed run counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistentProfileSnapshot {
    /// Seen `(program, anchor)` raw ID pairs (sorted ascending on export).
    pub seen_anchors: Vec<(u32, u32)>,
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
        let seen_anchors = profile
            .seen_anchors()
            .map(|(p, a)| (p.raw(), a.raw()))
            .collect();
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
    /// ascending order), while strictly rejecting:
    /// - Raw ID `0` ([`Id::INVALID`]) in `seen_anchors` (program or anchor), `achievements`,
    ///   `variables` keys, or `Value::Id(Id::INVALID)` values
    /// - Duplicate entries in `seen_anchors`, `achievements`, or `variables`
    pub fn to_profile(&self) -> Result<PersistentProfile> {
        let seen_anchors = import_scoped_seen_anchors(&self.seen_anchors)?;
        let achievements = import_id_set(&self.achievements, "profile", "achievements")?;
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
        validate_value(value, "snapshot variable value")?;
        if map.insert(id, value.clone()).is_some() {
            return Err(Error::InvalidArgument {
                message: format!("{context} snapshot contains duplicate variable id {raw_id}"),
            });
        }
    }
    Ok(map)
}

fn import_id_set(
    entries: &[u32],
    context: &'static str,
    field: &'static str,
) -> Result<BTreeSet<Id>> {
    let mut set = BTreeSet::new();
    for &raw_id in entries {
        let id = Id::from_raw(raw_id).ok_or_else(|| Error::InvalidArgument {
            message: format!("{context} snapshot {field} contains invalid id 0"),
        })?;
        if !set.insert(id) {
            return Err(Error::InvalidArgument {
                message: format!("{context} snapshot {field} contains duplicate id {raw_id}"),
            });
        }
    }
    Ok(set)
}

fn import_scoped_seen_anchors(entries: &[(u32, u32)]) -> Result<BTreeSet<(Id, Id)>> {
    let mut set = BTreeSet::new();
    for &(raw_program, raw_anchor) in entries {
        let program = Id::from_raw(raw_program).ok_or_else(|| Error::InvalidArgument {
            message: "profile snapshot seen_anchors contains invalid program id 0".to_string(),
        })?;
        let anchor = Id::from_raw(raw_anchor).ok_or_else(|| Error::InvalidArgument {
            message: "profile snapshot seen_anchors contains invalid anchor id 0".to_string(),
        })?;
        if !set.insert((program, anchor)) {
            return Err(Error::InvalidArgument {
                message: format!(
                    "profile snapshot seen_anchors contains duplicate pair ({raw_program}, {raw_anchor})"
                ),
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
        state.set_id(id(4), id(44)).unwrap();
        state.clock_mut().advance(135).unwrap();
        let _ = state.rng_mut().next_u64();
        state.set_position(Some(id(7)), Some(id(8))).unwrap();
        state.stage_mut().set_background(Some(id(100))).unwrap();
        state
            .stage_mut()
            .show_actor(id(200), StageActor::new(id(201), 2, -120, 40).unwrap())
            .unwrap();
        state
            .stage_mut()
            .show_actor(id(150), StageActor::new(id(151), 1, 80, 0).unwrap())
            .unwrap();
        state.stage_mut().set_audio(id(301), id(401)).unwrap();
        state.stage_mut().set_audio(id(300), id(400)).unwrap();
        state.add_clue(id(90)).unwrap();
        state.add_clue(id(50)).unwrap();

        let snap = state.to_snapshot();
        assert_eq!(
            snap.variables.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(
            snap.stage
                .actors
                .iter()
                .map(|a| a.actor)
                .collect::<Vec<_>>(),
            vec![150, 200]
        );
        assert_eq!(snap.stage.audio, vec![(300, 400), (301, 401)]);
        assert_eq!(snap.clues, vec![50, 90]);

        let restored = GameState::from_snapshot(&snap).unwrap();
        assert_eq!(restored, state);
        assert_eq!(restored.state_hash(), state.state_hash());

        // Unsorted input without duplicates is accepted and normalizes to the same hash.
        let mut unsorted = snap;
        unsorted.variables.reverse();
        unsorted.stage.actors.reverse();
        unsorted.stage.audio.reverse();
        unsorted.clues.reverse();
        let restored_unsorted = GameState::from_snapshot(&unsorted).unwrap();
        assert_eq!(restored_unsorted.state_hash(), state.state_hash());
    }

    #[test]
    fn profile_snapshot_roundtrip_and_unsorted_acceptance() {
        let mut profile = PersistentProfile::new();
        profile.mark_seen(id(2), id(20)).unwrap();
        profile.mark_seen(id(1), id(5)).unwrap();
        profile.mark_seen(id(1), id(20)).unwrap();
        profile.unlock_achievement(id(12)).unwrap();
        profile.unlock_achievement(id(3)).unwrap();
        profile.set(id(9), Value::float(0.5).unwrap()).unwrap();
        profile.set_id(id(10), id(77)).unwrap();
        profile.record_completed_playthrough().unwrap();

        let snap = profile.to_snapshot();
        assert_eq!(snap.seen_anchors, vec![(1, 5), (1, 20), (2, 20)]);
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
