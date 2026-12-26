//! `vn-save` — Deterministic, hostile-input-safe save/load and atomic
//! persistence for the Marko VN Engine.
//!
//! This crate depends only on `vn-core`, `vn-state`, `vn-story`, and `std`
//! (zero third-party dependencies, no `serde`) and provides:
//! - [`checksum`]: Standard FNV-1a 64-bit checksum for accidental corruption
//!   and partial-write detection (not tamper evidence or security).
//! - [`envelope`]: UTF-8 envelope framing (`marko-vn-save v2 <kind> gen=... fnv1a64=...`).
//! - [`json`]: Hand-rolled strict JSON parser and deterministic compact JSON writer.
//! - [`migrate`]: Pure, step-by-step payload migration chain (`v(n) -> v(n+1)`),
//!   including real `v1 -> v2` run and profile migrations in [`MigrationChain::standard`].
//! - [`codec`]: Canonical v2 run and profile serialization/deserialization with
//!   `names`-table indexing and trial-[`vn_core::Interner`] remapping across
//!   `vars` (including `Value::Id`), `StageState`, `clues`, `CallFrame` locals and
//!   preserved stages, and `seen_anchors`.
//! - [`store`]: Crash-safe atomic [`SaveStore`] with backup rotation, monotonic
//!   generation enforcement, lightweight [`SaveMeta`] slot listing/deletion without
//!   full deserialization, cross-instance directory lock registry, and explicit
//!   fallback reporting ([`LoadOutcome`]).
//! - [`error`]: Strongly typed [`SaveError`], [`ParseErrorKind`],
//!   [`SchemaErrorKind`], and [`SlotTarget`].
//!
//! # Restore Boundary
//! Loading a run save validates the envelope, checksum, JSON syntax, schema,
//! interner remapping, `CallFrame` invariants, and `GameState` invariants,
//! returning a [`RunSaveData`] (`GameState` + [`vn_story::StorySnapshot`]).
//! Constructing a [`vn_story::StoryMachine`] and validating `program` ID,
//! `program_hash`, and `call_stack` nodes against a loaded [`vn_story::Program`]
//! remains `vn-story`'s responsibility at restore time.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod checksum;
pub mod codec;
pub mod envelope;
pub mod error;
pub mod json;
pub mod migrate;
pub mod store;

pub use crate::checksum::{fnv1a64, FNV1A64_OFFSET_BASIS, FNV1A64_PRIME};
pub use crate::codec::{
    deserialize_profile, deserialize_profile_with_migrations, deserialize_run,
    deserialize_run_with_migrations, serialize_profile, serialize_run, serialize_run_with_backlog,
    ParsedSave, RunSaveData, SavedBacklogEntry, RNG_ALGO_XOSHIRO256SS_V1,
};
pub use crate::envelope::{
    format_envelope, parse_envelope, parse_envelope_header, EnvelopeHeader, SaveKind,
    CURRENT_FORMAT_VERSION, ENVELOPE_MAGIC, MAX_SAVE_BYTES,
};
pub use crate::error::{ParseErrorKind, Result, SaveError, SchemaErrorKind, SlotTarget};
pub use crate::json::{parse_json, JsonValue, MAX_JSON_DEPTH};
pub use crate::migrate::{
    migrate_profile_v1_to_v2, migrate_run_v1_to_v2, MigrationChain, MigrationFn,
};
pub use crate::store::{LoadOutcome, LoadSource, SaveMeta, SaveStore};
