//! Host-command registry, argument schemas, execution context, and sub-engine built-ins.
//!
//! # Trust & Determinism Contract
//! Host handlers are engine-side Rust code authored and reviewed with the engine
//! (never untrusted Game Pack data). Handlers MUST be deterministic: no wall-clock
//! reads, no filesystem/network I/O, no non-deterministic hash iteration, and any
//! randomness MUST come exclusively from `ctx.state_mut().rng_mut()`. The registry
//! enforces `Send` and argument schemas statically/dynamically, but cannot enforce
//! purity on arbitrary Rust closures — determinism is part of the handler contract.

use std::collections::BTreeMap;

use vn_actor::ActorCatalog;
use vn_core::{Id, Interner, Value};
use vn_sim::{Grant, SimCatalog};
use vn_state::{GameState, PersistentProfile};
use vn_world::WorldCatalog;

use crate::config::MAX_HOST_HANDLERS;
use crate::error::{RegistryError, RuntimeError, StepPhase};
use crate::types::EngineEvent;

/// Argument schema declared by a [`HostHandler`] and enforced by [`crate::Engine`]
/// prior to handler execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgKind {
    /// No argument permitted (`arg` must be `None`).
    None,
    /// Requires `Some(Value::Int(_))`.
    Int,
    /// Requires `Some(Value::Float(_))`.
    Float,
    /// Requires `Some(Value::Bool(_))`.
    Bool,
    /// Requires `Some(Value::Str(_))`.
    Str,
    /// Requires `Some(Value::Int(v))` with `1 <= v <= u32::MAX` (interned [`Id`]).
    Id,
    /// Accepts `None`, `Some(Value::Null)`, or `Some(Value::Int(v))` with `1 <= v <= u32::MAX`.
    OptionalId,
    /// Accepts any `Option<Value>` (handler performs its own validation).
    Any,
}

impl ArgKind {
    /// Returns `true` if `None` satisfies this schema (required for world trigger commands).
    #[must_use]
    pub const fn accepts_none(self) -> bool {
        matches!(self, Self::None | Self::OptionalId | Self::Any)
    }

    /// Validates `arg` against this schema.
    ///
    /// On mismatch, returns `Err(actual_type_name)` where `None` indicates no argument was given.
    pub fn validate(self, arg: Option<&Value>) -> Result<(), Option<&'static str>> {
        match (self, arg) {
            (Self::None, None) => Ok(()),
            (Self::None, Some(v)) => Err(Some(v.type_name())),
            (Self::Int, Some(Value::Int(_))) => Ok(()),
            (Self::Float, Some(Value::Float(_))) => Ok(()),
            (Self::Bool, Some(Value::Bool(_))) => Ok(()),
            (Self::Str, Some(Value::Str(_))) => Ok(()),
            (Self::Id, Some(Value::Int(v))) if decode_id(*v).is_some() => Ok(()),
            (Self::OptionalId, None | Some(Value::Null)) => Ok(()),
            (Self::OptionalId, Some(Value::Int(v))) if decode_id(*v).is_some() => Ok(()),
            (Self::Any, _) => Ok(()),
            (_, None) => Err(None),
            (_, Some(v)) => Err(Some(v.type_name())),
        }
    }
}

/// Decodes an [`Id`] from a `Value::Int` payload (`1..=u32::MAX`).
#[must_use]
pub fn decode_id(raw: i64) -> Option<Id> {
    let raw_u32 = u32::try_from(raw).ok()?;
    Id::from_raw(raw_u32)
}

/// Execution context passed to [`HostHandler::execute`].
pub struct HostContext<'a> {
    interner: &'a Interner,
    actors: &'a ActorCatalog,
    world: &'a WorldCatalog,
    sim: &'a SimCatalog,
    state: &'a mut GameState,
    profile: &'a mut PersistentProfile,
    phase: StepPhase,
}

impl<'a> HostContext<'a> {
    /// Creates a new host execution context.
    pub(crate) fn new(
        interner: &'a Interner,
        actors: &'a ActorCatalog,
        world: &'a WorldCatalog,
        sim: &'a SimCatalog,
        state: &'a mut GameState,
        profile: &'a mut PersistentProfile,
        phase: StepPhase,
    ) -> Self {
        Self {
            interner,
            actors,
            world,
            sim,
            state,
            profile,
            phase,
        }
    }

    /// Read-only access to the bundle [`Interner`].
    #[must_use]
    pub fn interner(&self) -> &Interner {
        self.interner
    }

    /// Read-only access to [`ActorCatalog`].
    #[must_use]
    pub fn actors(&self) -> &ActorCatalog {
        self.actors
    }

    /// Read-only access to [`WorldCatalog`].
    #[must_use]
    pub fn world(&self) -> &WorldCatalog {
        self.world
    }

    /// Read-only access to [`SimCatalog`].
    #[must_use]
    pub fn sim(&self) -> &SimCatalog {
        self.sim
    }

    /// Read-only access to live [`GameState`].
    #[must_use]
    pub fn state(&self) -> &GameState {
        self.state
    }

    /// Mutable access to live [`GameState`] (rolled back atomically if the step fails).
    pub fn state_mut(&mut self) -> &mut GameState {
        self.state
    }

    /// Read-only access to [`PersistentProfile`].
    #[must_use]
    pub fn profile(&self) -> &PersistentProfile {
        self.profile
    }

    /// Mutable access to [`PersistentProfile`] (rolled back atomically if the step fails).
    pub fn profile_mut(&mut self) -> &mut PersistentProfile {
        self.profile
    }

    /// Current execution phase (`HostDispatch`, `TriggerDispatch`, or `MinigameOutcome`).
    #[must_use]
    pub const fn phase(&self) -> StepPhase {
        self.phase
    }
}

/// Trait implemented by all engine-side host-command handlers.
pub trait HostHandler: Send {
    /// Argument schema validated by the runtime before [`Self::execute`] is called.
    fn arg_kind(&self) -> ArgKind;

    /// Executes the host effect and returns any resulting [`EngineEvent`]s.
    fn execute(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError>;
}

/// Closure adapter implementing [`HostHandler`].
struct FnHostHandler<F> {
    arg_kind: ArgKind,
    func: F,
}

impl<F> HostHandler for FnHostHandler<F>
where
    F: Fn(&mut HostContext<'_>, Id, Option<Value>) -> Result<Vec<EngineEvent>, RuntimeError> + Send,
{
    fn arg_kind(&self) -> ArgKind {
        self.arg_kind
    }

    fn execute(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        (self.func)(ctx, effect, arg)
    }
}

/// Registry mapping host effect [`Id`]s to validated, `Send` [`HostHandler`]s.
#[derive(Default)]
pub struct HostRegistry {
    handlers: BTreeMap<Id, Box<dyn HostHandler>>,
}

impl std::fmt::Debug for HostRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostRegistry")
            .field("count", &self.handlers.len())
            .finish()
    }
}

impl HostRegistry {
    /// Creates an empty host-command registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a [`HostHandler`] under `effect`.
    ///
    /// Rejects [`Id::INVALID`], duplicate registrations, and exceeding [`MAX_HOST_HANDLERS`].
    pub fn register<H>(&mut self, effect: Id, handler: H) -> Result<&mut Self, RegistryError>
    where
        H: HostHandler + 'static,
    {
        if !effect.is_valid() {
            return Err(RegistryError::InvalidId { field: "effect" });
        }
        if self.handlers.contains_key(&effect) {
            return Err(RegistryError::DuplicateEffect { effect });
        }
        if self.handlers.len() >= MAX_HOST_HANDLERS {
            return Err(RegistryError::LimitExceeded {
                kind: "host_handlers",
                limit: MAX_HOST_HANDLERS,
            });
        }
        self.handlers.insert(effect, Box::new(handler));
        Ok(self)
    }

    /// Convenience helper to register a closure handler with an explicit [`ArgKind`].
    pub fn register_fn<F>(
        &mut self,
        effect: Id,
        arg_kind: ArgKind,
        func: F,
    ) -> Result<&mut Self, RegistryError>
    where
        F: Fn(&mut HostContext<'_>, Id, Option<Value>) -> Result<Vec<EngineEvent>, RuntimeError>
            + Send
            + 'static,
    {
        self.register(effect, FnHostHandler { arg_kind, func })
    }

    /// Returns `true` if `effect` is registered.
    #[must_use]
    pub fn contains(&self, effect: Id) -> bool {
        self.handlers.contains_key(&effect)
    }

    /// Returns the declared [`ArgKind`] for `effect`, if registered.
    #[must_use]
    pub fn arg_kind(&self, effect: Id) -> Option<ArgKind> {
        self.handlers.get(&effect).map(|h| h.arg_kind())
    }

    /// Returns the number of registered handlers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    /// Returns `true` if no handlers are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    /// Returns registered effect IDs in ascending order.
    pub fn effect_ids(&self) -> impl ExactSizeIterator<Item = Id> + '_ {
        self.handlers.keys().copied()
    }

    /// Validates argument schema and executes the handler for `effect`.
    pub(crate) fn dispatch(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        let phase = ctx.phase();
        let Some(handler) = self.handlers.get(&effect) else {
            return Err(RuntimeError::UnknownHostEffect { phase, effect });
        };
        let expected = handler.arg_kind();
        if let Err(found) = expected.validate(arg.as_ref()) {
            return Err(RuntimeError::HostArgTypeMismatch {
                phase,
                effect,
                expected,
                found,
            });
        }
        handler.execute(ctx, effect, arg)
    }
}

/// Built-in [`HostHandler`] constructors routing cleanly to `vn-sim`, `vn-actor`,
/// `vn-world`, and `vn-core::Clock`.
///
/// Because `vn_story::HostCommand` carries a single `Option<Value>` argument (and
/// `vn_world::TriggerDef` carries no argument at all), multi-argument operations use
/// bound-target constructors: e.g., `give_item(item_id)` accepts `ArgKind::Int` (qty),
/// while `give_item_fixed(item_id, qty)` accepts `ArgKind::None` (ideal for triggers).
pub mod builtin {
    use super::*;

    fn require_int(arg: Option<Value>, phase: StepPhase, effect: Id) -> Result<i64, RuntimeError> {
        match arg {
            Some(Value::Int(v)) => Ok(v),
            other => Err(RuntimeError::HostArgTypeMismatch {
                phase,
                effect,
                expected: ArgKind::Int,
                found: other.as_ref().map(Value::type_name),
            }),
        }
    }

    fn require_positive_u32(
        arg: Option<Value>,
        phase: StepPhase,
        effect: Id,
        label: &'static str,
    ) -> Result<u32, RuntimeError> {
        let v = require_int(arg, phase, effect)?;
        if v <= 0 {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("{label} must be >= 1, got {v}"),
            });
        }
        u32::try_from(v).map_err(|_| RuntimeError::InvalidArgument {
            phase,
            effect: Some(effect),
            reason: format!("{label} {v} exceeds u32::MAX"),
        })
    }

    fn require_id(arg: Option<Value>, phase: StepPhase, effect: Id) -> Result<Id, RuntimeError> {
        match arg {
            Some(Value::Int(v)) => decode_id(v).ok_or_else(|| RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("integer {v} is not a valid non-zero Id"),
            }),
            other => Err(RuntimeError::HostArgTypeMismatch {
                phase,
                effect,
                expected: ArgKind::Id,
                found: other.as_ref().map(Value::type_name),
            }),
        }
    }

    fn require_optional_id(
        arg: Option<Value>,
        phase: StepPhase,
        effect: Id,
    ) -> Result<Option<Id>, RuntimeError> {
        match arg {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Int(v)) => {
                decode_id(v)
                    .map(Some)
                    .ok_or_else(|| RuntimeError::InvalidArgument {
                        phase,
                        effect: Some(effect),
                        reason: format!("integer {v} is not a valid non-zero Id"),
                    })
            }
            Some(v) => Err(RuntimeError::HostArgTypeMismatch {
                phase,
                effect,
                expected: ArgKind::OptionalId,
                found: Some(v.type_name()),
            }),
        }
    }

    /// Gives `qty` (passed as `ArgKind::Int`, `>= 1`) of `item` via `vn-sim`.
    #[must_use]
    pub fn give_item(item: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let qty = require_positive_u32(arg, phase, effect, "qty")?;
                let outcome =
                    ctx.sim
                        .add_item(ctx.state, item, qty)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::ItemCountChanged(outcome)])
            },
        }
    }

    /// Gives a fixed `qty` of `item` via `vn-sim` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn give_item_fixed(item: Id, qty: u32) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .add_item(ctx.state, item, qty)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::ItemCountChanged(outcome)])
            },
        }
    }

    /// Removes `qty` (passed as `ArgKind::Int`, `>= 1`) of `item` via `vn-sim`.
    #[must_use]
    pub fn remove_item(item: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let qty = require_positive_u32(arg, phase, effect, "qty")?;
                let outcome = ctx
                    .sim
                    .remove_item(ctx.state, item, qty)
                    .map_err(|source| RuntimeError::Sim {
                        phase,
                        effect: Some(effect),
                        achievement: None,
                        source,
                    })?;
                Ok(vec![EngineEvent::ItemCountChanged(outcome)])
            },
        }
    }

    /// Removes a fixed `qty` of `item` via `vn-sim` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn remove_item_fixed(item: Id, qty: u32) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome = ctx
                    .sim
                    .remove_item(ctx.state, item, qty)
                    .map_err(|source| RuntimeError::Sim {
                        phase,
                        effect: Some(effect),
                        achievement: None,
                        source,
                    })?;
                Ok(vec![EngineEvent::ItemCountChanged(outcome)])
            },
        }
    }

    /// Adds `amount` (passed as `ArgKind::Int`, `>= 1`) of `currency` via `vn-sim`.
    #[must_use]
    pub fn add_currency(currency: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let amount = require_int(arg, phase, effect)?;
                let outcome =
                    ctx.sim
                        .add_currency(ctx.state, currency, amount)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::CurrencyChanged(outcome)])
            },
        }
    }

    /// Adds a fixed `amount` of `currency` via `vn-sim` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn add_currency_fixed(currency: Id, amount: i64) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .add_currency(ctx.state, currency, amount)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::CurrencyChanged(outcome)])
            },
        }
    }

    /// Removes `amount` (passed as `ArgKind::Int`, `>= 1`) of `currency` via `vn-sim`.
    #[must_use]
    pub fn remove_currency(currency: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let amount = require_int(arg, phase, effect)?;
                let outcome = ctx
                    .sim
                    .remove_currency(ctx.state, currency, amount)
                    .map_err(|source| RuntimeError::Sim {
                        phase,
                        effect: Some(effect),
                        achievement: None,
                        source,
                    })?;
                Ok(vec![EngineEvent::CurrencyChanged(outcome)])
            },
        }
    }

    /// Removes a fixed `amount` of `currency` via `vn-sim` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn remove_currency_fixed(currency: Id, amount: i64) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome = ctx
                    .sim
                    .remove_currency(ctx.state, currency, amount)
                    .map_err(|source| RuntimeError::Sim {
                        phase,
                        effect: Some(effect),
                        achievement: None,
                        source,
                    })?;
                Ok(vec![EngineEvent::CurrencyChanged(outcome)])
            },
        }
    }

    /// Sets `actor`'s `stat` to the value passed as `ArgKind::Int` (clamped by `vn-actor`).
    #[must_use]
    pub fn set_actor_stat(actor: Id, stat: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let value = require_int(arg, phase, effect)?;
                let change =
                    ctx.actors
                        .set_stat(ctx.state, actor, stat, value)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorStatChanged {
                    actor,
                    stat,
                    change,
                }])
            },
        }
    }

    /// Sets `actor`'s `stat` to a fixed `value` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn set_actor_stat_fixed(actor: Id, stat: Id, value: i64) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let change =
                    ctx.actors
                        .set_stat(ctx.state, actor, stat, value)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorStatChanged {
                    actor,
                    stat,
                    change,
                }])
            },
        }
    }

    /// Adds a delta (passed as `ArgKind::Int`) to `actor`'s `stat` (clamped by `vn-actor`).
    #[must_use]
    pub fn add_actor_stat(actor: Id, stat: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let delta = require_int(arg, phase, effect)?;
                let change =
                    ctx.actors
                        .add_stat(ctx.state, actor, stat, delta)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorStatChanged {
                    actor,
                    stat,
                    change,
                }])
            },
        }
    }

    /// Adds a fixed `delta` to `actor`'s `stat` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn add_actor_stat_fixed(actor: Id, stat: Id, delta: i64) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let change =
                    ctx.actors
                        .add_stat(ctx.state, actor, stat, delta)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorStatChanged {
                    actor,
                    stat,
                    change,
                }])
            },
        }
    }

    /// Changes `actor`'s outfit to the outfit [`Id`] passed as `ArgKind::Id`.
    #[must_use]
    pub fn set_outfit(actor: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let outfit = require_id(arg, phase, effect)?;
                let outcome =
                    ctx.actors
                        .set_outfit(ctx.state, actor, outfit)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorOutfitChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Changes `actor`'s outfit to a fixed `outfit` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn set_outfit_fixed(actor: Id, outfit: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.actors
                        .set_outfit(ctx.state, actor, outfit)
                        .map_err(|source| RuntimeError::Actor {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::ActorOutfitChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Changes `actor`'s pose to the pose [`Id`] passed as `ArgKind::Id`.
    #[must_use]
    pub fn set_pose(actor: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let pose = require_id(arg, phase, effect)?;
                let outcome = ctx
                    .actors
                    .set_pose(ctx.state, actor, pose)
                    .map_err(|source| RuntimeError::Actor {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::ActorPoseChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Changes `actor`'s pose to a fixed `pose` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn set_pose_fixed(actor: Id, pose: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome = ctx
                    .actors
                    .set_pose(ctx.state, actor, pose)
                    .map_err(|source| RuntimeError::Actor {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::ActorPoseChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Sets `actor`'s explicit location placement (`ArgKind::OptionalId`: `None`/`Null` clears).
    ///
    /// If `WorldCatalog` has locations configured, non-null locations are validated against it.
    #[must_use]
    pub fn set_actor_location(actor: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::OptionalId,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let location = require_optional_id(arg, phase, effect)?;
                if let Some(loc) = location {
                    if ctx.world.location_count() > 0 && ctx.world.location(loc).is_none() {
                        return Err(RuntimeError::World {
                            phase,
                            effect: Some(effect),
                            source: vn_world::WorldError::UnknownLocation { location: loc },
                        });
                    }
                }
                let outcome = ctx
                    .actors
                    .set_location(ctx.state, actor, location)
                    .map_err(|source| RuntimeError::Actor {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::ActorLocationChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Sets `actor`'s explicit location placement to a fixed `Option<Id>` (`ArgKind::None`).
    #[must_use]
    pub fn set_actor_location_fixed(actor: Id, location: Option<Id>) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                if let Some(loc) = location {
                    if ctx.world.location_count() > 0 && ctx.world.location(loc).is_none() {
                        return Err(RuntimeError::World {
                            phase,
                            effect: Some(effect),
                            source: vn_world::WorldError::UnknownLocation { location: loc },
                        });
                    }
                }
                let outcome = ctx
                    .actors
                    .set_location(ctx.state, actor, location)
                    .map_err(|source| RuntimeError::Actor {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::ActorLocationChanged {
                    actor,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Advances `quest` to the successor stage [`Id`] passed as `ArgKind::Id`.
    #[must_use]
    pub fn advance_quest(quest: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: move |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let to_stage = require_id(arg, phase, effect)?;
                let outcome = ctx
                    .world
                    .advance_quest(ctx.state, quest, to_stage)
                    .map_err(|source| RuntimeError::World {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::QuestAdvanced {
                    quest,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Advances `quest` to a fixed successor `to_stage` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn advance_quest_to(quest: Id, to_stage: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome = ctx
                    .world
                    .advance_quest(ctx.state, quest, to_stage)
                    .map_err(|source| RuntimeError::World {
                        phase,
                        effect: Some(effect),
                        source,
                    })?;
                Ok(vec![EngineEvent::QuestAdvanced {
                    quest,
                    previous: outcome.previous,
                    current: outcome.current,
                }])
            },
        }
    }

    /// Travels the player to the destination location [`Id`] passed as `ArgKind::Id`.
    #[must_use]
    pub fn travel() -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let to = require_id(arg, phase, effect)?;
                let outcome =
                    ctx.world
                        .travel(ctx.state, to)
                        .map_err(|source| RuntimeError::World {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::TravelArrived(outcome)])
            },
        }
    }

    /// Travels the player to a fixed destination `to` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn travel_to(to: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.world
                        .travel(ctx.state, to)
                        .map_err(|source| RuntimeError::World {
                            phase,
                            effect: Some(effect),
                            source,
                        })?;
                Ok(vec![EngineEvent::TravelArrived(outcome)])
            },
        }
    }

    /// Restocks the shop [`Id`] passed as `ArgKind::Id` via `vn-sim`.
    #[must_use]
    pub fn restock_shop() -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let shop = require_id(arg, phase, effect)?;
                let outcome =
                    ctx.sim
                        .restock(ctx.state, shop)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::ShopRestocked(outcome)])
            },
        }
    }

    /// Restocks a fixed `shop` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn restock_shop_fixed(shop: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .restock(ctx.state, shop)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::ShopRestocked(outcome)])
            },
        }
    }

    /// Rolls the loot table [`Id`] passed as `ArgKind::Id` via `vn-sim`.
    #[must_use]
    pub fn roll_loot() -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Id,
            func: |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let table = require_id(arg, phase, effect)?;
                let outcome =
                    ctx.sim
                        .roll_loot(ctx.state, table)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::LootRolled(outcome)])
            },
        }
    }

    /// Rolls a fixed loot `table` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn roll_loot_fixed(table: Id) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .roll_loot(ctx.state, table)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::LootRolled(outcome)])
            },
        }
    }

    /// Applies a fixed atomic `grants` bundle via `vn-sim` (`ArgKind::None`, trigger-compatible).
    #[must_use]
    pub fn grant_bundle(grants: Vec<Grant>) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .grant(ctx.state, &grants)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::GrantApplied(outcome)])
            },
        }
    }

    /// Advances the logical clock by `minutes` (`ArgKind::Int`, `>= 0`).
    #[must_use]
    pub fn advance_clock() -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::Int,
            func: |ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>| {
                let phase = ctx.phase();
                let raw = require_int(arg, phase, effect)?;
                let minutes = u64::try_from(raw).map_err(|_| RuntimeError::InvalidArgument {
                    phase,
                    effect: Some(effect),
                    reason: format!("clock advance minutes must be >= 0, got {raw}"),
                })?;
                let previous_minute = ctx.state.clock().total_minutes();
                ctx.state
                    .clock_mut()
                    .advance(minutes)
                    .map_err(|source| RuntimeError::Core {
                        phase,
                        context: "advance_clock",
                        source,
                    })?;
                let current_minute = ctx.state.clock().total_minutes();
                Ok(vec![EngineEvent::ClockAdvanced {
                    previous_minute,
                    current_minute,
                }])
            },
        }
    }

    /// Advances the logical clock by a fixed number of `minutes` (`ArgKind::None`).
    #[must_use]
    pub fn advance_clock_fixed(minutes: u64) -> impl HostHandler {
        FnHostHandler {
            arg_kind: ArgKind::None,
            func: move |ctx: &mut HostContext<'_>, _effect: Id, _arg: Option<Value>| {
                let phase = ctx.phase();
                let previous_minute = ctx.state.clock().total_minutes();
                ctx.state
                    .clock_mut()
                    .advance(minutes)
                    .map_err(|source| RuntimeError::Core {
                        phase,
                        context: "advance_clock_fixed",
                        source,
                    })?;
                let current_minute = ctx.state.clock().total_minutes();
                Ok(vec![EngineEvent::ClockAdvanced {
                    previous_minute,
                    current_minute,
                }])
            },
        }
    }
}
