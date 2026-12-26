//! `vn-world` — Deterministic world simulation sub-engine for the Marko VN Engine.
//!
//! This crate depends only on `vn-core`, `vn-state`, and `std` (intentionally not
//! `vn-actor`; see `REPORT.md` for the architectural rationale). It provides:
//! - [`time`]: Pure logical-clock helpers ([`minute_of_day`], [`day_index`],
//!   [`weekday`]) and the 7-day [`DayMask`] bitmask.
//! - [`catalog`]: Immutable, validated [`WorldCatalog`], [`WorldCatalogBuilder`],
//!   and data definitions ([`LocationDef`], [`ExitDef`], [`ScheduleEntry`],
//!   [`QuestDef`], [`QuestStage`], [`TriggerDef`]) with explicit capacity caps and
//!   insertion-order-independent [`WorldCatalog::content_hash`].
//! - [`ops`]: Live-state operations over [`vn_state::GameState`] variables
//!   (`initialize`, `current_location`, `set_location`, `exits_from`, `travel`,
//!   `scheduled_location`, `actors_scheduled_at`, `quest_stage`, `quest_stage_info`,
//!   `quest_is_terminal`, `advance_quest`, `evaluate_triggers`, `validate_state`)
//!   and their typed outcome records.
//! - [`error`]: Typed build-time ([`CatalogError`]) and runtime ([`WorldError`])
//!   errors preserving full ID and [`vn_core::Error`] context.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod catalog;
pub mod error;
pub mod ops;
pub mod time;

pub use crate::catalog::{
    ClueDef, ExitDef, LocationDef, QuestDef, QuestStage, ScheduleEntry, TriggerDef, WorldCatalog,
    WorldCatalogBuilder, MAX_CLUES, MAX_EXITS_PER_LOCATION, MAX_LOCATIONS, MAX_QUESTS,
    MAX_SCHEDULE_ENTRIES, MAX_STAGES_PER_QUEST, MAX_TAGS_PER_CLUE, MAX_TRIGGERS,
};
pub use crate::error::{CatalogError, VarOwner, WorldError, WorldField, WorldLimitKind};
pub use crate::ops::{
    ChangeOutcome, EvaluatedExit, FiredTrigger, InitOutcome, StateValidationReport, TravelOutcome,
};
pub use crate::time::{
    advance_day, advance_to_time, day_index, minute_of_day, weekday, DayMask, DAYS_PER_WEEK,
    MAX_MINUTE_OF_DAY,
};
