//! `vn-actor` — Deterministic character sub-engine for the Marko VN Engine.
//!
//! This crate depends only on `vn-core`, `vn-state`, and `std` and provides:
//! - [`catalog`]: Immutable, validated [`ActorCatalog`], [`ActorCatalogBuilder`],
//!   and data definitions ([`ActorDef`], [`OutfitDef`], [`LayerDef`], [`PoseDef`],
//!   [`StatDef`]) with explicit capacity caps and canonical [`ActorCatalog::content_hash`].
//! - [`appearance`]: Bridge-facing, plain-data [`Appearance`] and [`ResolvedLayer`]
//!   outputs in deterministic draw order.
//! - [`ops`]: Live-state operations over [`vn_state::GameState`] variables
//!   (`initialize_actor`, `initialize_all`, `get_*`/`set_*`, `add_stat`,
//!   `resolve_appearance`, and collect-all `validate_state`), plus outcome types
//!   ([`InitOutcome`], [`ChangeOutcome`], [`StatChange`], [`StateValidationReport`]).
//! - [`error`]: Typed build-time ([`CatalogError`]) and runtime ([`ActorError`])
//!   errors preserving full ID and [`vn_core::Error`] context.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod appearance;
pub mod catalog;
pub mod error;
pub mod ops;

pub use crate::appearance::{Appearance, ResolvedLayer};
pub use crate::catalog::{
    ActorCatalog, ActorCatalogBuilder, ActorDef, LayerDef, OutfitDef, PoseDef, StatDef, MAX_ACTORS,
    MAX_LAYERS_PER_OUTFIT, MAX_OUTFITS_PER_ACTOR, MAX_POSES_PER_ACTOR, MAX_STATS_PER_ACTOR,
};
pub use crate::error::{ActorError, ActorField, CatalogError, CatalogLimitKind, VarOwner};
pub use crate::ops::{ChangeOutcome, InitOutcome, StatChange, StateValidationReport};
