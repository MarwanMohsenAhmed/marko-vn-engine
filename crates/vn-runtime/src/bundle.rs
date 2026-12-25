//! Immutable content bundle passed to [`crate::Engine::new`].

use vn_actor::ActorCatalog;
use vn_core::{Id, Interner};
use vn_sim::SimCatalog;
use vn_story::Program;
use vn_world::WorldCatalog;

use crate::host::HostRegistry;
use crate::minigame::MinigameRegistry;
use crate::types::AchievementDef;

/// Complete content bundle required to construct an [`crate::Engine`].
///
/// All catalogs and the story [`Program`] must have been built against `interner`.
/// Cross-catalog invariants are verified once at [`crate::Engine::new`].
#[derive(Debug)]
pub struct ContentBundle {
    /// Compiled story program.
    pub program: Program,
    /// Character catalog.
    pub actors: ActorCatalog,
    /// World catalog (locations, exits, schedules, quests, triggers).
    pub world: WorldCatalog,
    /// Economy catalog (currencies, items, shops, loot tables).
    pub sim: SimCatalog,
    /// Achievement definitions (canonicalized in ascending ID order inside `Engine`).
    pub achievements: Vec<AchievementDef>,
    /// Explicitly declared non-catalog variables (story/host/minigame flags) permitted
    /// in condition expressions and minigame outcomes.
    pub external_vars: Vec<Id>,
    /// Host effect IDs declared as required by the content bundle (verified registered at startup).
    pub required_effects: Vec<Id>,
    /// Registered host-command handlers.
    pub host_registry: HostRegistry,
    /// Registered headless minigame factories.
    pub minigame_registry: MinigameRegistry,
    /// Interner against which all IDs in this bundle were created.
    pub interner: Interner,
}

impl ContentBundle {
    /// Starts building a [`ContentBundle`] from a compiled [`Program`] and its [`Interner`].
    #[must_use]
    pub fn builder(program: Program, interner: Interner) -> ContentBundleBuilder {
        ContentBundleBuilder {
            program,
            actors: ActorCatalog::empty(),
            world: WorldCatalog::empty(),
            sim: SimCatalog::empty(),
            achievements: Vec::new(),
            external_vars: Vec::new(),
            required_effects: Vec::new(),
            host_registry: HostRegistry::new(),
            minigame_registry: MinigameRegistry::new(),
            interner,
        }
    }
}

/// Ergonomic builder for [`ContentBundle`].
#[derive(Debug)]
pub struct ContentBundleBuilder {
    program: Program,
    actors: ActorCatalog,
    world: WorldCatalog,
    sim: SimCatalog,
    achievements: Vec<AchievementDef>,
    external_vars: Vec<Id>,
    required_effects: Vec<Id>,
    host_registry: HostRegistry,
    minigame_registry: MinigameRegistry,
    interner: Interner,
}

impl ContentBundleBuilder {
    /// Sets the [`ActorCatalog`].
    #[must_use]
    pub fn actors(mut self, actors: ActorCatalog) -> Self {
        self.actors = actors;
        self
    }

    /// Sets the [`WorldCatalog`].
    #[must_use]
    pub fn world(mut self, world: WorldCatalog) -> Self {
        self.world = world;
        self
    }

    /// Sets the [`SimCatalog`].
    #[must_use]
    pub fn sim(mut self, sim: SimCatalog) -> Self {
        self.sim = sim;
        self
    }

    /// Appends an [`AchievementDef`].
    #[must_use]
    pub fn with_achievement(mut self, achievement: AchievementDef) -> Self {
        self.achievements.push(achievement);
        self
    }

    /// Sets all achievement definitions.
    #[must_use]
    pub fn achievements(mut self, achievements: Vec<AchievementDef>) -> Self {
        self.achievements = achievements;
        self
    }

    /// Appends an explicitly declared external variable ID.
    #[must_use]
    pub fn with_external_var(mut self, var: Id) -> Self {
        self.external_vars.push(var);
        self
    }

    /// Sets all explicitly declared external variable IDs.
    #[must_use]
    pub fn external_vars(mut self, vars: Vec<Id>) -> Self {
        self.external_vars = vars;
        self
    }

    /// Appends a required host effect ID.
    #[must_use]
    pub fn with_required_effect(mut self, effect: Id) -> Self {
        self.required_effects.push(effect);
        self
    }

    /// Sets all required host effect IDs.
    #[must_use]
    pub fn required_effects(mut self, effects: Vec<Id>) -> Self {
        self.required_effects = effects;
        self
    }

    /// Sets the [`HostRegistry`].
    #[must_use]
    pub fn host_registry(mut self, registry: HostRegistry) -> Self {
        self.host_registry = registry;
        self
    }

    /// Sets the [`MinigameRegistry`].
    #[must_use]
    pub fn minigame_registry(mut self, registry: MinigameRegistry) -> Self {
        self.minigame_registry = registry;
        self
    }

    /// Finalizes the [`ContentBundle`].
    #[must_use]
    pub fn build(self) -> ContentBundle {
        ContentBundle {
            program: self.program,
            actors: self.actors,
            world: self.world,
            sim: self.sim,
            achievements: self.achievements,
            external_vars: self.external_vars,
            required_effects: self.required_effects,
            host_registry: self.host_registry,
            minigame_registry: self.minigame_registry,
            interner: self.interner,
        }
    }
}
