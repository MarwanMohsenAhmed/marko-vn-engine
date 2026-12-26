//! Deterministic presentation stage state ([`StageState`] and [`StageActor`]).

use std::collections::BTreeMap;

use vn_core::{Id, Result, StateHasher};

use crate::state::{validate_id, validate_optional_id};

/// Domain separation tag for standalone [`StageState::state_hash`].
const STAGE_STATE_HASH_DOMAIN: &[u8] = b"vn-state:StageState:v1";

/// Presentation state of a single actor currently visible on the stage.
///
/// Mirrors the presentation-agnostic actor cue parameters (`asset`, `layer`, `x`, `y`)
/// while remaining purely deterministic data inside [`crate::GameState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StageActor {
    /// Interned sprite/pose asset identifier (must be valid / non-zero).
    pub asset: Id,
    /// Logical z-ordering layer.
    pub layer: i32,
    /// Logical horizontal coordinate.
    pub x: i32,
    /// Logical vertical coordinate.
    pub y: i32,
}

impl StageActor {
    /// Constructs a validated [`StageActor`], rejecting [`Id::INVALID`] for `asset`.
    pub fn new(asset: Id, layer: i32, x: i32, y: i32) -> Result<Self> {
        validate_id(asset, "stage actor asset")?;
        Ok(Self { asset, layer, x, y })
    }
}

/// Deterministic presentation stage state owned by [`crate::GameState`].
///
/// Storing stage state inside [`crate::GameState`] guarantees that rollback and
/// save/load snapshots restore background, visible actors, and active audio
/// channels atomically alongside narrative variables.
///
/// # Invariants
/// - `background`, when `Some(id)`, satisfies [`Id::is_valid`].
/// - Every actor key and [`StageActor::asset`] in `actors` satisfies [`Id::is_valid`].
/// - Every channel key and cue value in `audio` satisfies [`Id::is_valid`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StageState {
    background: Option<Id>,
    actors: BTreeMap<Id, StageActor>,
    audio: BTreeMap<Id, Id>,
}

impl StageState {
    /// Creates an empty stage with no background, no actors, and no active audio.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructs a [`StageState`] from explicit components after validating all [`Id`]s.
    ///
    /// Returns [`vn_core::Error::InvalidArgument`] if any identifier is [`Id::INVALID`].
    pub fn from_parts(
        background: Option<Id>,
        actors: BTreeMap<Id, StageActor>,
        audio: BTreeMap<Id, Id>,
    ) -> Result<Self> {
        let stage = Self {
            background,
            actors,
            audio,
        };
        stage.validate()?;
        Ok(stage)
    }

    /// Validates all [`Id`] invariants on this stage state.
    pub(crate) fn validate(&self) -> Result<()> {
        validate_optional_id(self.background, "stage background")?;
        for (&actor, entry) in &self.actors {
            validate_id(actor, "stage actor")?;
            validate_id(entry.asset, "stage actor asset")?;
        }
        for (&channel, &cue) in &self.audio {
            validate_id(channel, "stage audio channel")?;
            validate_id(cue, "stage audio cue")?;
        }
        Ok(())
    }

    /// Returns the current background asset [`Id`], or `None` if unset.
    #[must_use]
    pub const fn background(&self) -> Option<Id> {
        self.background
    }

    /// Sets or clears the current background asset [`Id`].
    ///
    /// Returns [`vn_core::Error::InvalidArgument`] if `background` is `Some(Id::INVALID)`.
    pub fn set_background(&mut self, background: Option<Id>) -> Result<()> {
        validate_optional_id(background, "stage background")?;
        self.background = background;
        Ok(())
    }

    /// Returns the visible [`StageActor`] entry for `actor`, if currently shown.
    #[must_use]
    pub fn actor(&self, actor: Id) -> Option<&StageActor> {
        self.actors.get(&actor)
    }

    /// Returns all currently visible actors in deterministic ascending [`Id`] order.
    #[must_use]
    pub const fn actors(&self) -> &BTreeMap<Id, StageActor> {
        &self.actors
    }

    /// Shows or updates `actor` on stage, returning any previous [`StageActor`] entry.
    ///
    /// Returns [`vn_core::Error::InvalidArgument`] if `actor` or `entry.asset` is
    /// [`Id::INVALID`].
    pub fn show_actor(&mut self, actor: Id, entry: StageActor) -> Result<Option<StageActor>> {
        validate_id(actor, "stage actor")?;
        validate_id(entry.asset, "stage actor asset")?;
        Ok(self.actors.insert(actor, entry))
    }

    /// Hides `actor`, returning its previous [`StageActor`] entry if present.
    pub fn hide_actor(&mut self, actor: Id) -> Option<StageActor> {
        self.actors.remove(&actor)
    }

    /// Hides all currently visible actors.
    pub fn hide_all_actors(&mut self) {
        self.actors.clear();
    }

    /// Returns the active audio cue [`Id`] on `channel`, if any.
    #[must_use]
    pub fn audio_cue(&self, channel: Id) -> Option<Id> {
        self.audio.get(&channel).copied()
    }

    /// Returns all active audio `channel -> cue` bindings in deterministic ascending [`Id`] order.
    #[must_use]
    pub const fn audio(&self) -> &BTreeMap<Id, Id> {
        &self.audio
    }

    /// Binds `channel` to `cue`, returning the previous cue on that channel if any.
    ///
    /// Returns [`vn_core::Error::InvalidArgument`] if `channel` or `cue` is [`Id::INVALID`].
    pub fn set_audio(&mut self, channel: Id, cue: Id) -> Result<Option<Id>> {
        validate_id(channel, "stage audio channel")?;
        validate_id(cue, "stage audio cue")?;
        Ok(self.audio.insert(channel, cue))
    }

    /// Stops playback on `channel`, returning the stopped cue [`Id`] if any.
    pub fn stop_audio(&mut self, channel: Id) -> Option<Id> {
        self.audio.remove(&channel)
    }

    /// Stops playback on all audio channels.
    pub fn stop_all_audio(&mut self) {
        self.audio.clear();
    }

    /// Clears background, visible actors, and active audio channels.
    pub fn clear(&mut self) {
        self.background = None;
        self.actors.clear();
        self.audio.clear();
    }

    /// Returns `true` if background is unset and both `actors` and `audio` are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.background.is_none() && self.actors.is_empty() && self.audio.is_empty()
    }

    /// Feeds canonical stage state bytes into `hasher`.
    pub(crate) fn write_hash(&self, hasher: &mut StateHasher) {
        hasher.write_u32(self.background.map_or(0, Id::raw));
        hasher.write_u64(self.actors.len() as u64);
        for (&actor, entry) in &self.actors {
            hasher.write_u32(actor.raw());
            hasher.write_u32(entry.asset.raw());
            hasher.write_bytes(&entry.layer.to_le_bytes());
            hasher.write_bytes(&entry.x.to_le_bytes());
            hasher.write_bytes(&entry.y.to_le_bytes());
        }
        hasher.write_u64(self.audio.len() as u64);
        for (&channel, &cue) in &self.audio {
            hasher.write_u32(channel.raw());
            hasher.write_u32(cue.raw());
        }
    }

    /// Computes a deterministic, platform-independent 64-bit hash of this stage state.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_bytes(STAGE_STATE_HASH_DOMAIN);
        self.write_hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vn_core::Error;

    fn id(raw: u32) -> Id {
        Id::from_raw(raw).unwrap()
    }

    #[test]
    fn stage_state_crud_validation_and_hash_sensitivity() {
        let mut stage = StageState::new();
        assert!(stage.is_empty());

        assert!(matches!(
            StageActor::new(Id::INVALID, 0, 0, 0),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            stage.set_background(Some(Id::INVALID)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            stage.show_actor(Id::INVALID, StageActor::new(id(1), 0, 0, 0).unwrap()),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            stage.show_actor(
                id(1),
                StageActor {
                    asset: Id::INVALID,
                    layer: 0,
                    x: 0,
                    y: 0,
                },
            ),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            stage.set_audio(Id::INVALID, id(2)),
            Err(Error::InvalidArgument { .. })
        ));
        assert!(matches!(
            stage.set_audio(id(2), Id::INVALID),
            Err(Error::InvalidArgument { .. })
        ));

        stage.set_background(Some(id(10))).unwrap();
        stage
            .show_actor(id(20), StageActor::new(id(21), 1, 100, -50).unwrap())
            .unwrap();
        stage.set_audio(id(30), id(31)).unwrap();
        assert!(!stage.is_empty());

        let base_hash = stage.state_hash();

        let mut diff_bg = stage.clone();
        diff_bg.set_background(Some(id(11))).unwrap();
        assert_ne!(diff_bg.state_hash(), base_hash);

        let mut diff_layer = stage.clone();
        diff_layer
            .show_actor(id(20), StageActor::new(id(21), 2, 100, -50).unwrap())
            .unwrap();
        assert_ne!(diff_layer.state_hash(), base_hash);

        let mut diff_audio = stage.clone();
        diff_audio.set_audio(id(30), id(32)).unwrap();
        assert_ne!(diff_audio.state_hash(), base_hash);

        assert_eq!(stage.hide_actor(id(20)).map(|a| a.asset), Some(id(21)));
        assert_eq!(stage.stop_audio(id(30)), Some(id(31)));
        stage.clear();
        assert!(stage.is_empty());
    }
}
