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
    /// Accepts `None`, `Some(Value::Null)`, `Some(Value::Id(id))`, or `Some(Value::Int(v))` with `1 <= v <= u32::MAX`.
    OptionalId,
    /// Accepts any `Option<Value>` (handler performs its own validation).
    Any,
    /// Accepts a named multi-argument map (`BTreeMap<Id, Value>`) validated by the handler.
    Named,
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
            (Self::Id, Some(Value::Id(id))) if id.is_valid() => Ok(()),
            (Self::Id, Some(Value::Int(v))) if decode_id(*v).is_some() => Ok(()),
            (Self::OptionalId, None | Some(Value::Null)) => Ok(()),
            (Self::OptionalId, Some(Value::Id(id))) if id.is_valid() => Ok(()),
            (Self::OptionalId, Some(Value::Int(v))) if decode_id(*v).is_some() => Ok(()),
            (Self::Any | Self::Named, _) => Ok(()),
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

    /// Simultaneous read access to [`SimCatalog`] and mutable access to [`GameState`].
    pub fn sim_and_state_mut(&mut self) -> (&SimCatalog, &mut GameState) {
        (self.sim, self.state)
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

    /// Executes the host effect with a single optional argument and returns any resulting
    /// [`EngineEvent`]s.
    fn execute(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError>;

    /// Executes the host effect with the full named argument map (`BTreeMap<Id, Value>`).
    ///
    /// The default implementation validates the single-argument [`Self::arg_kind`] schema
    /// and forwards the sole value (if any) to [`Self::execute`], preserving backwards
    /// compatibility for single-argument handlers.
    fn execute_named(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        let phase = ctx.phase();
        let expected = self.arg_kind();
        if args.len() > 1 && !matches!(expected, ArgKind::Any | ArgKind::Named) {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!(
                    "expected at most 1 argument for {expected:?}, got {}",
                    args.len()
                ),
            });
        }
        let single = args.values().next().cloned();
        if let Err(found) = expected.validate(single.as_ref()) {
            return Err(RuntimeError::HostArgTypeMismatch {
                phase,
                effect,
                expected,
                found,
            });
        }
        self.execute(ctx, effect, single)
    }
}

/// Closure adapter implementing multi-argument [`HostHandler`].
struct FnNamedHostHandler<F> {
    arg_kind: ArgKind,
    func: F,
}

impl<F> HostHandler for FnNamedHostHandler<F>
where
    F: Fn(&mut HostContext<'_>, Id, &BTreeMap<Id, Value>) -> Result<Vec<EngineEvent>, RuntimeError>
        + Send,
{
    fn arg_kind(&self) -> ArgKind {
        self.arg_kind
    }

    fn execute(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        _arg: Option<Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        let empty = BTreeMap::new();
        (self.func)(ctx, effect, &empty)
    }

    fn execute_named(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        (self.func)(ctx, effect, args)
    }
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

    /// Convenience helper to register a multi-argument closure handler (`ArgKind::Named`).
    pub fn register_named_fn<F>(&mut self, effect: Id, func: F) -> Result<&mut Self, RegistryError>
    where
        F: Fn(
                &mut HostContext<'_>,
                Id,
                &BTreeMap<Id, Value>,
            ) -> Result<Vec<EngineEvent>, RuntimeError>
            + Send
            + 'static,
    {
        self.register(
            effect,
            FnNamedHostHandler {
                arg_kind: ArgKind::Named,
                func,
            },
        )
    }

    /// Registers all canonical `std.*` multi-argument built-in handlers, interning their
    /// effect names into `interner`.
    pub fn register_std_builtins(
        &mut self,
        interner: &mut Interner,
    ) -> Result<&mut Self, RegistryError> {
        std_builtin::register_all(self, interner)?;
        Ok(self)
    }

    /// Creates a new [`HostRegistry`] pre-populated with all canonical `std.*` multi-argument
    /// built-in handlers.
    pub fn with_std_builtins(interner: &mut Interner) -> Result<Self, RegistryError> {
        let mut reg = Self::new();
        reg.register_std_builtins(interner)?;
        Ok(reg)
    }

    /// Validates argument schema and executes the handler for `effect` with named arguments.
    pub(crate) fn dispatch_named(
        &self,
        ctx: &mut HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        let phase = ctx.phase();
        let Some(handler) = self.handlers.get(&effect) else {
            return Err(RuntimeError::UnknownHostEffect { phase, effect });
        };
        handler.execute_named(ctx, effect, args)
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
            Some(Value::Id(id)) if id.is_valid() => Ok(id),
            Some(Value::Id(_)) => Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: "Id(0) is not a valid non-zero Id".to_string(),
            }),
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
            Some(Value::Id(id)) if id.is_valid() => Ok(Some(id)),
            Some(Value::Id(_)) => Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: "Id(0) is not a valid non-zero Id".to_string(),
            }),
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

/// Canonical `std.*` multi-argument built-in host handlers.
///
/// Every handler validates exact argument names (rejecting missing or unknown keys),
/// decodes `Value::Id` or non-zero `Value::Int` identifiers, enforces sub-engine caps
/// (`max_balance`, `max_stack`, stat bounds, quest transitions, clock bounds), and
/// returns typed [`RuntimeError`]s on any invalid input.
pub mod std_builtin {
    use super::*;

    /// Canonical effect name for adding currency (`currency`, `amount`).
    pub const STD_ADD_CURRENCY: &str = "std.add_currency";
    /// Canonical effect name for removing currency (`currency`, `amount`).
    pub const STD_REMOVE_CURRENCY: &str = "std.remove_currency";
    /// Canonical effect name for adding inventory items (`item`, `qty`).
    pub const STD_ADD_ITEM: &str = "std.add_item";
    /// Canonical effect name for removing inventory items (`item`, `qty`).
    pub const STD_REMOVE_ITEM: &str = "std.remove_item";
    /// Canonical effect name for crafting a recipe (`recipe`).
    pub const STD_CRAFT: &str = "std.craft";
    /// Canonical effect name for adding a delta to an actor stat (`actor`, `stat`, `delta`).
    pub const STD_ADD_STAT: &str = "std.add_stat";
    /// Canonical effect name for setting an actor stat (`actor`, `stat`, `value`).
    pub const STD_SET_STAT: &str = "std.set_stat";
    /// Canonical effect name for setting an actor outfit (`actor`, `outfit`).
    pub const STD_SET_OUTFIT: &str = "std.set_outfit";
    /// Canonical effect name for setting an actor pose (`actor`, `pose`).
    pub const STD_SET_POSE: &str = "std.set_pose";
    /// Canonical effect name for advancing a quest (`quest`, `to_stage`).
    pub const STD_ADVANCE_QUEST: &str = "std.advance_quest";
    /// Canonical effect name for discovering a clue (`clue`).
    pub const STD_DISCOVER_CLUE: &str = "std.discover_clue";
    /// Canonical effect name for advancing logical time (`minutes` or `to_minute`).
    pub const STD_ADVANCE_TIME: &str = "std.advance_time";
    /// Canonical effect name for advancing to the next day (optional `to_minute`, default `0`).
    pub const STD_ADVANCE_DAY: &str = "std.advance_day";

    fn check_allowed_keys(
        ctx: &HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
        allowed: &[&str],
    ) -> Result<(), RuntimeError> {
        let phase = ctx.phase();
        for &key_id in args.keys() {
            let Some(name) = ctx.interner.resolve(key_id) else {
                return Err(RuntimeError::InvalidArgument {
                    phase,
                    effect: Some(effect),
                    reason: format!("uninterned argument key id={}", key_id.raw()),
                });
            };
            if !allowed.contains(&name) {
                return Err(RuntimeError::InvalidArgument {
                    phase,
                    effect: Some(effect),
                    reason: format!("unexpected argument `{name}`"),
                });
            }
        }
        Ok(())
    }

    fn get_named<'a>(
        ctx: &HostContext<'_>,
        args: &'a BTreeMap<Id, Value>,
        name: &str,
    ) -> Option<&'a Value> {
        let key_id = ctx.interner.get(name)?;
        args.get(&key_id)
    }

    fn require_named_id(
        ctx: &HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
        name: &'static str,
    ) -> Result<Id, RuntimeError> {
        let phase = ctx.phase();
        let Some(val) = get_named(ctx, args, name) else {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("missing required argument `{name}`"),
            });
        };
        match val {
            Value::Id(id) if id.is_valid() => Ok(*id),
            Value::Id(_) => Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("argument `{name}` cannot be Id(0)"),
            }),
            Value::Int(v) => decode_id(*v).ok_or_else(|| RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("argument `{name}` integer {v} is not a valid non-zero Id"),
            }),
            other => Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!(
                    "argument `{name}` expected Id or Int, found {}",
                    other.type_name()
                ),
            }),
        }
    }

    fn require_named_int(
        ctx: &HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
        name: &'static str,
    ) -> Result<i64, RuntimeError> {
        let phase = ctx.phase();
        let Some(val) = get_named(ctx, args, name) else {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("missing required argument `{name}`"),
            });
        };
        match val {
            Value::Int(v) => Ok(*v),
            other => Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!(
                    "argument `{name}` expected Int, found {}",
                    other.type_name()
                ),
            }),
        }
    }

    fn require_named_positive_u32(
        ctx: &HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, Value>,
        name: &'static str,
    ) -> Result<u32, RuntimeError> {
        let phase = ctx.phase();
        let v = require_named_int(ctx, effect, args, name)?;
        if v <= 0 {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("argument `{name}` must be >= 1, got {v}"),
            });
        }
        u32::try_from(v).map_err(|_| RuntimeError::InvalidArgument {
            phase,
            effect: Some(effect),
            reason: format!("argument `{name}` value {v} exceeds u32::MAX"),
        })
    }

    fn require_minute_of_day(
        ctx: &HostContext<'_>,
        effect: Id,
        val: &Value,
        name: &'static str,
    ) -> Result<u16, RuntimeError> {
        let phase = ctx.phase();
        let Value::Int(raw) = val else {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("argument `{name}` expected Int, found {}", val.type_name()),
            });
        };
        if *raw < 0 || *raw >= i64::from(vn_core::MINUTES_PER_DAY as u16) {
            return Err(RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("argument `{name}` must be in 0..=1439, got {raw}"),
            });
        }
        Ok(*raw as u16)
    }

    /// `std.add_currency(currency, amount)` — adds `amount >= 1` to `currency` enforcing `max_balance`.
    #[must_use]
    pub fn add_currency() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["currency", "amount"])?;
                let currency = require_named_id(ctx, effect, args, "currency")?;
                let amount = require_named_int(ctx, effect, args, "amount")?;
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

    /// `std.remove_currency(currency, amount)` — deducts `amount >= 1` from `currency`.
    #[must_use]
    pub fn remove_currency() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["currency", "amount"])?;
                let currency = require_named_id(ctx, effect, args, "currency")?;
                let amount = require_named_int(ctx, effect, args, "amount")?;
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

    /// `std.add_item(item, qty)` — adds `qty >= 1` of `item` enforcing `max_stack`.
    #[must_use]
    pub fn add_item() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["item", "qty"])?;
                let item = require_named_id(ctx, effect, args, "item")?;
                let qty = require_named_positive_u32(ctx, effect, args, "qty")?;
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

    /// `std.remove_item(item, qty)` — removes `qty >= 1` of `item`.
    #[must_use]
    pub fn remove_item() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["item", "qty"])?;
                let item = require_named_id(ctx, effect, args, "item")?;
                let qty = require_named_positive_u32(ctx, effect, args, "qty")?;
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

    /// `std.craft(recipe)` — crafts `recipe` atomically via `vn-sim`.
    #[must_use]
    pub fn craft() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["recipe"])?;
                let recipe = require_named_id(ctx, effect, args, "recipe")?;
                let phase = ctx.phase();
                let outcome =
                    ctx.sim
                        .craft(ctx.state, recipe)
                        .map_err(|source| RuntimeError::Sim {
                            phase,
                            effect: Some(effect),
                            achievement: None,
                            source,
                        })?;
                Ok(vec![EngineEvent::CraftCompleted(outcome)])
            },
        }
    }

    /// `std.add_stat(actor, stat, delta)` — adds `delta` to `actor`'s `stat` (clamped by `vn-actor`).
    #[must_use]
    pub fn add_stat() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["actor", "stat", "delta"])?;
                let actor = require_named_id(ctx, effect, args, "actor")?;
                let stat = require_named_id(ctx, effect, args, "stat")?;
                let delta = require_named_int(ctx, effect, args, "delta")?;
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

    /// `std.set_stat(actor, stat, value)` — sets `actor`'s `stat` to `value` (clamped by `vn-actor`).
    #[must_use]
    pub fn set_stat() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["actor", "stat", "value"])?;
                let actor = require_named_id(ctx, effect, args, "actor")?;
                let stat = require_named_id(ctx, effect, args, "stat")?;
                let value = require_named_int(ctx, effect, args, "value")?;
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

    /// `std.set_outfit(actor, outfit)` — changes `actor`'s worn outfit via `vn-actor`.
    #[must_use]
    pub fn set_outfit() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["actor", "outfit"])?;
                let actor = require_named_id(ctx, effect, args, "actor")?;
                let outfit = require_named_id(ctx, effect, args, "outfit")?;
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

    /// `std.set_pose(actor, pose)` — changes `actor`'s pose via `vn-actor`.
    #[must_use]
    pub fn set_pose() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["actor", "pose"])?;
                let actor = require_named_id(ctx, effect, args, "actor")?;
                let pose = require_named_id(ctx, effect, args, "pose")?;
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

    /// `std.advance_quest(quest, to_stage)` — advances `quest` along a declared edge via `vn-world`.
    #[must_use]
    pub fn advance_quest() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["quest", "to_stage"])?;
                let quest = require_named_id(ctx, effect, args, "quest")?;
                let to_stage = require_named_id(ctx, effect, args, "to_stage")?;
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

    /// `std.discover_clue(clue)` — records `clue` as discovered via `vn-world`.
    #[must_use]
    pub fn discover_clue() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["clue"])?;
                let clue = require_named_id(ctx, effect, args, "clue")?;
                let phase = ctx.phase();
                let newly_discovered =
                    ctx.world.discover_clue(ctx.state, clue).map_err(|source| {
                        RuntimeError::World {
                            phase,
                            effect: Some(effect),
                            source,
                        }
                    })?;
                Ok(vec![EngineEvent::ClueDiscovered {
                    clue,
                    newly_discovered,
                }])
            },
        }
    }

    /// `std.advance_time(minutes | to_minute)` — advances logical clock by `minutes` (>= 0)
    /// or forward to `to_minute` (0..=1439, rolling over to next day if earlier).
    #[must_use]
    pub fn advance_time() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Named,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["minutes", "to_minute"])?;
                let phase = ctx.phase();
                let has_minutes = get_named(ctx, args, "minutes");
                let has_to_minute = get_named(ctx, args, "to_minute");
                let previous_minute = ctx.state.clock().total_minutes();

                match (has_minutes, has_to_minute) {
                    (Some(Value::Int(raw)), None) => {
                        let minutes =
                            u64::try_from(*raw).map_err(|_| RuntimeError::InvalidArgument {
                                phase,
                                effect: Some(effect),
                                reason: format!("argument `minutes` must be >= 0, got {raw}"),
                            })?;
                        ctx.state.clock_mut().advance(minutes).map_err(|source| {
                            RuntimeError::Core {
                                phase,
                                context: "std.advance_time",
                                source,
                            }
                        })?;
                    }
                    (Some(other), None) => {
                        return Err(RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!(
                                "argument `minutes` expected Int, found {}",
                                other.type_name()
                            ),
                        });
                    }
                    (None, Some(val)) => {
                        let target = require_minute_of_day(ctx, effect, val, "to_minute")?;
                        let next = vn_world::advance_to_time(ctx.state.clock(), target).map_err(
                            |source| RuntimeError::Core {
                                phase,
                                context: "std.advance_time",
                                source,
                            },
                        )?;
                        *ctx.state.clock_mut() = next;
                    }
                    (Some(_), Some(_)) => {
                        return Err(RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: "pass either `minutes` or `to_minute`, not both".to_string(),
                        });
                    }
                    (None, None) => {
                        return Err(RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: "missing required argument `minutes` or `to_minute`"
                                .to_string(),
                        });
                    }
                }

                let current_minute = ctx.state.clock().total_minutes();
                Ok(vec![EngineEvent::ClockAdvanced {
                    previous_minute,
                    current_minute,
                }])
            },
        }
    }

    /// `std.advance_day([to_minute])` — advances logical clock to the next day at
    /// `to_minute` (0..=1439, defaulting to `0` midnight when omitted).
    #[must_use]
    pub fn advance_day() -> impl HostHandler {
        FnNamedHostHandler {
            arg_kind: ArgKind::Any,
            func: |ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>| {
                check_allowed_keys(ctx, effect, args, &["to_minute"])?;
                let phase = ctx.phase();
                let target = match get_named(ctx, args, "to_minute") {
                    Some(val) => require_minute_of_day(ctx, effect, val, "to_minute")?,
                    None => 0,
                };
                let previous_minute = ctx.state.clock().total_minutes();
                let next = vn_world::advance_day(ctx.state.clock(), target).map_err(|source| {
                    RuntimeError::Core {
                        phase,
                        context: "std.advance_day",
                        source,
                    }
                })?;
                *ctx.state.clock_mut() = next;
                let current_minute = ctx.state.clock().total_minutes();
                Ok(vec![EngineEvent::ClockAdvanced {
                    previous_minute,
                    current_minute,
                }])
            },
        }
    }

    /// Registers all canonical `std.*` multi-argument built-ins into `registry`, interning
    /// their names into `interner`.
    pub(crate) fn register_all(
        registry: &mut HostRegistry,
        interner: &mut Interner,
    ) -> Result<(), RegistryError> {
        let entries: [(&str, Box<dyn HostHandler>); 13] = [
            (STD_ADD_CURRENCY, Box::new(add_currency())),
            (STD_REMOVE_CURRENCY, Box::new(remove_currency())),
            (STD_ADD_ITEM, Box::new(add_item())),
            (STD_REMOVE_ITEM, Box::new(remove_item())),
            (STD_CRAFT, Box::new(craft())),
            (STD_ADD_STAT, Box::new(add_stat())),
            (STD_SET_STAT, Box::new(set_stat())),
            (STD_SET_OUTFIT, Box::new(set_outfit())),
            (STD_SET_POSE, Box::new(set_pose())),
            (STD_ADVANCE_QUEST, Box::new(advance_quest())),
            (STD_DISCOVER_CLUE, Box::new(discover_clue())),
            (STD_ADVANCE_TIME, Box::new(advance_time())),
            (STD_ADVANCE_DAY, Box::new(advance_day())),
        ];
        for (name, handler) in entries {
            let id = interner.intern(name);
            registry.register(id, BoxedHostHandler(handler))?;
        }
        Ok(())
    }

    /// Auto-registers any canonical `std.*` effect names already interned in `interner`
    /// that are not yet registered in `registry`, without mutating `interner`.
    pub(crate) fn auto_register_interned(
        registry: &mut HostRegistry,
        interner: &Interner,
    ) -> Result<(), RegistryError> {
        type StdEntry = (&'static str, fn() -> Box<dyn HostHandler>);
        let entries: [StdEntry; 13] = [
            (STD_ADD_CURRENCY, || Box::new(add_currency())),
            (STD_REMOVE_CURRENCY, || Box::new(remove_currency())),
            (STD_ADD_ITEM, || Box::new(add_item())),
            (STD_REMOVE_ITEM, || Box::new(remove_item())),
            (STD_CRAFT, || Box::new(craft())),
            (STD_ADD_STAT, || Box::new(add_stat())),
            (STD_SET_STAT, || Box::new(set_stat())),
            (STD_SET_OUTFIT, || Box::new(set_outfit())),
            (STD_SET_POSE, || Box::new(set_pose())),
            (STD_ADVANCE_QUEST, || Box::new(advance_quest())),
            (STD_DISCOVER_CLUE, || Box::new(discover_clue())),
            (STD_ADVANCE_TIME, || Box::new(advance_time())),
            (STD_ADVANCE_DAY, || Box::new(advance_day())),
        ];
        for (name, make) in entries {
            if let Some(id) = interner.get(name) {
                if !registry.contains(id) {
                    registry.register(id, BoxedHostHandler(make()))?;
                }
            }
        }
        Ok(())
    }

    struct BoxedHostHandler(Box<dyn HostHandler>);

    impl HostHandler for BoxedHostHandler {
        fn arg_kind(&self) -> ArgKind {
            self.0.arg_kind()
        }

        fn execute(
            &self,
            ctx: &mut HostContext<'_>,
            effect: Id,
            arg: Option<Value>,
        ) -> Result<Vec<EngineEvent>, RuntimeError> {
            self.0.execute(ctx, effect, arg)
        }

        fn execute_named(
            &self,
            ctx: &mut HostContext<'_>,
            effect: Id,
            args: &BTreeMap<Id, Value>,
        ) -> Result<Vec<EngineEvent>, RuntimeError> {
            self.0.execute_named(ctx, effect, args)
        }
    }
}
