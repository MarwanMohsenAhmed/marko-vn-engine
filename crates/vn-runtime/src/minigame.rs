//! Deterministic headless minigame extension contract (`extension-model.md` Layer 2).

use std::collections::BTreeMap;

use vn_core::{Id, Rng, Value};
use vn_sim::Grant;
use vn_story::{Cue, HostCommand};

use crate::config::MAX_MINIGAMES;
use crate::error::{MinigameError, RegistryError};

/// Golden-ratio 64-bit mixing constant used when deriving child minigame seeds.
const SEED_MIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// Declarative execution limits for a registered minigame.
///
/// When both a [`MinigameSpec`] limit and a [`crate::EngineConfig`] limit are present,
/// [`crate::Engine`] enforces the stricter (smaller) bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MinigameSpec {
    /// Optional maximum cumulative logical tick duration (in milliseconds) permitted
    /// for a single session before the runtime aborts it to pre-entry state.
    pub max_duration_ms: Option<u64>,
    /// Optional per-minigame ceiling on self-reported work units per step.
    pub max_work_units_per_step: Option<u32>,
    /// Optional per-minigame ceiling on total input steps in a session.
    pub max_steps: Option<u64>,
}

/// Pointer input action for generic minigame input events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerAction {
    /// Pointer button pressed or touch began.
    Down,
    /// Pointer moved.
    Move,
    /// Pointer button released or touch ended.
    Up,
}

/// Plain-data generic input event forwarded to an active [`MinigameSession`].
///
/// Contains only logical inputs — never wall-clock timestamps or platform handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MinigameInput {
    /// Logical pointer/touch event in virtual coordinates.
    Pointer {
        /// Virtual horizontal coordinate.
        x: i32,
        /// Virtual vertical coordinate.
        y: i32,
        /// Pointer action kind.
        action: PointerAction,
    },
    /// Logical key press or release.
    Key {
        /// Logical key code defined by the host/shell contract.
        code: u32,
        /// `true` when pressed, `false` when released.
        pressed: bool,
    },
    /// Deterministic logical time tick.
    Tick {
        /// Logical elapsed milliseconds (never wall clock).
        elapsed_ms: u32,
    },
    /// Semantic action identifier (e.g. confirm, cancel, hit, pass).
    Action(Id),
}

/// Plain-data frame emitted by a [`MinigameSession`] for the shell/UI to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinigameFrame {
    /// Minigame view/layout identifier.
    pub view: Id,
    /// Plain-data key/value state for rendering.
    pub values: BTreeMap<Id, Value>,
    /// Optional presentation-agnostic audio/visual cues.
    pub cues: Vec<Cue>,
}

/// Plain-data outcome returned when a [`MinigameSession`] finishes.
///
/// The minigame module never mutates [`vn_state::GameState`] directly. Instead,
/// `vn-runtime` validates and applies this outcome atomically through engine paths.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MinigameOutcome {
    /// Variables to write into `GameState` (must be declared known non-catalog variables).
    pub values: BTreeMap<Id, Value>,
    /// Economy grants applied atomically through `vn-sim`.
    pub grants: Vec<Grant>,
    /// Host commands dispatched in order through [`crate::HostRegistry`].
    pub host_commands: Vec<HostCommand>,
}

/// Lifecycle status returned by [`MinigameSession::step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MinigameStatus {
    /// Minigame remains active and awaits further [`MinigameInput`] events.
    Running,
    /// Minigame completed with an outcome to be applied by the runtime.
    Finished(MinigameOutcome),
}

/// Result of a single [`MinigameSession::step`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinigameStep {
    /// Plain-data frame for the shell to render.
    pub frame: MinigameFrame,
    /// Running or finished status.
    pub status: MinigameStatus,
    /// Cooperative work units consumed by this step (enforced against
    /// [`crate::EngineConfig::minigame_step_budget`] and [`MinigameSpec::max_work_units_per_step`]).
    pub work_units: u32,
}

/// A live, deterministic, headless minigame session owned by [`crate::Engine`].
///
/// Implementations must be deterministic, must not read wall-clock time or perform
/// I/O, and must draw randomness exclusively from the forked [`Rng`] supplied at
/// [`MinigameFactory::create`].
pub trait MinigameSession: Send {
    /// Advances the minigame by one input event.
    fn step(&mut self, input: MinigameInput) -> Result<MinigameStep, MinigameError>;
}

/// Factory registered in [`MinigameRegistry`] that constructs a [`MinigameSession`]
/// from plain-data entry parameters and a deterministically forked [`Rng`].
pub trait MinigameFactory: Send {
    /// Optional declarative execution limits enforced by [`crate::Engine`] for sessions
    /// created by this factory.
    fn spec(&self) -> MinigameSpec {
        MinigameSpec::default()
    }

    /// Creates a new minigame session.
    fn create(
        &self,
        params: &BTreeMap<Id, Value>,
        rng: Rng,
    ) -> Result<Box<dyn MinigameSession>, MinigameError>;
}

/// Registry mapping minigame [`Id`]s to their [`MinigameFactory`] implementations.
#[derive(Default)]
pub struct MinigameRegistry {
    factories: BTreeMap<Id, Box<dyn MinigameFactory>>,
}

impl std::fmt::Debug for MinigameRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MinigameRegistry")
            .field("count", &self.factories.len())
            .finish()
    }
}

impl MinigameRegistry {
    /// Creates an empty minigame registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a minigame factory under `id`.
    ///
    /// Rejects [`Id::INVALID`], duplicate IDs, and registrations exceeding [`MAX_MINIGAMES`].
    pub fn register<F>(&mut self, id: Id, factory: F) -> Result<&mut Self, RegistryError>
    where
        F: MinigameFactory + 'static,
    {
        if !id.is_valid() {
            return Err(RegistryError::InvalidId { field: "minigame" });
        }
        if self.factories.contains_key(&id) {
            return Err(RegistryError::DuplicateMinigame { id });
        }
        if self.factories.len() >= MAX_MINIGAMES {
            return Err(RegistryError::LimitExceeded {
                kind: "minigames",
                limit: MAX_MINIGAMES,
            });
        }
        self.factories.insert(id, Box::new(factory));
        Ok(self)
    }

    /// Returns `true` if a minigame with `id` is registered.
    #[must_use]
    pub fn contains(&self, id: Id) -> bool {
        self.factories.contains_key(&id)
    }

    /// Returns the declarative [`MinigameSpec`] for `id`, if registered.
    #[must_use]
    pub fn spec(&self, id: Id) -> Option<MinigameSpec> {
        self.factories.get(&id).map(|f| f.spec())
    }

    /// Returns the number of registered minigames.
    #[must_use]
    pub fn len(&self) -> usize {
        self.factories.len()
    }

    /// Returns `true` if no minigames are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.factories.is_empty()
    }

    /// Returns registered minigame IDs in ascending order.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = Id> + '_ {
        self.factories.keys().copied()
    }

    /// Instantiates a registered minigame session along with its declarative [`MinigameSpec`].
    pub(crate) fn create(
        &self,
        id: Id,
        params: &BTreeMap<Id, Value>,
        rng: Rng,
    ) -> Result<(Box<dyn MinigameSession>, MinigameSpec), Option<MinigameError>> {
        let Some(factory) = self.factories.get(&id) else {
            return Err(None);
        };
        let spec = factory.spec();
        factory
            .create(params, rng)
            .map(|session| (session, spec))
            .map_err(Some)
    }
}

/// Deterministically forks a child [`Rng`] stream from `parent` for `minigame_id`.
///
/// Advances `parent` by one `u64` draw, mixes it with `minigame_id` via
/// golden-ratio multiplication, and seeds the child via [`Rng::from_seed`]
/// (which expands the seed through SplitMix64 into a valid non-zero xoshiro256** state).
#[must_use]
pub fn fork_rng(parent: &mut Rng, minigame_id: Id) -> Rng {
    let draw = parent.next_u64();
    let mixed = draw ^ u64::from(minigame_id.raw()).wrapping_mul(SEED_MIX_GAMMA);
    Rng::from_seed(mixed)
}
