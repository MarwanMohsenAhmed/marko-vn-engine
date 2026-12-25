//! `vn-tools` — Deterministic headless content toolchain for the Marko VN Engine.
//!
//! This crate is `std`-only (depending exclusively on the eight verified engine crates)
//! and provides the structured library API that both the future editor and CI call:
//! - [`json`]: Strict span-tracking JSON parser (exact line/column, duplicate-key rejection,
//!   unknown-field checking, depth/size caps, exact `i64`/`u64` decoding).
//! - [`diagnostic`]: Machine-readable [`Diagnostic`]s and deterministically sorted [`Diagnostics`].
//! - [`compile`]: [`validate_project`], [`compile_project`], [`pack_assets`], [`CompiledProject`],
//!   and deterministic [`BundleReport`].
//! - [`i18n`]: Localization tables, placeholder parsing, and cross-locale parity checks.
//! - [`assets`]: Path-contained asset validation, FNV-1a64 hashing, budgets, duplicate detection,
//!   and atomic manifest writing.
//! - [`play`]: Deterministic headless playthrough runner ([`run_playthrough`],
//!   [`run_playthrough_with_options`], [`PlayTrace`]).
//! - [`cli`]: Thin `std`-only CLI parser and dispatcher over the library API.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod assets;
pub mod cli;
pub mod compile;
pub mod diagnostic;
pub mod error;
mod graph;
pub mod i18n;
pub mod json;
pub mod play;
pub mod schema;

pub use crate::assets::{
    hash_asset_bytes, write_atomic_bytes, AssetBudgets, AssetKind, AssetManifest, BudgetPolicy,
    DuplicateContentGroup, PackedAsset, ASSET_HASH_ALGORITHM,
};
pub use crate::compile::{
    compile_project, pack_assets, validate_project, BundleReport, CompiledProject, PackOutput,
};
pub use crate::diagnostic::{code, Diagnostic, Diagnostics, Severity};
pub use crate::error::ToolError;
pub use crate::i18n::{extract_placeholders, I18nTables};
pub use crate::play::{
    run_playthrough, run_playthrough_compiled, run_playthrough_with_options, PlayOptions,
    PlayTrace, TraceStep,
};
pub use crate::schema::{BuiltinEffectSpec, HostEffectDecl, RawGrant, PROJECT_FORMAT_VERSION};
