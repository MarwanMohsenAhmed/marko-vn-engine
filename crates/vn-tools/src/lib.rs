//! `vn-tools` — Deterministic headless content toolchain for the Marko VN Engine.
//!
//! This crate is `std`-only (depending exclusively on the workspace engine crates)
//! and provides the structured library API that both the future editor and CI call:
//! - [`json`]: Strict span-tracking JSON parser (exact line/column, duplicate-key rejection,
//!   unknown-field checking, depth/size caps, exact `i64`/`u64` decoding).
//! - [`diagnostic`]: Machine-readable [`Diagnostic`]s and deterministically sorted [`Diagnostics`].
//! - [`compile`]: [`validate_project`], [`compile_project`], [`pack_assets`],
//!   [`pack_assets_archive`], [`CompiledProject`], and deterministic [`BundleReport`].
//! - [`vn_bundle`]: Versioned, checksummed, deterministic `.vnbundle` and `.vnpak` binary packaging.
//! - [`vn_i18n`]: Localization catalogs, placeholder extraction, and cross-locale parity checks.
//! - [`assets`]: Path-contained asset validation, auto-discovery, image dimension & decoded RGBA
//!   RAM budget inspection, FNV-1a64 hashing, duplicate detection, and atomic manifest writing.
//! - [`voice`]: Deterministic RFC 4180 CSV voice-script exporter ([`export_voice_csv`]).
//! - [`play`]: Deterministic headless playthrough runner ([`run_playthrough`],
//!   [`run_playthrough_with_options`], [`run_playthrough_update_hashes`], [`PlayTrace`]).
//! - [`cli`]: Thin `std`-only CLI parser and dispatcher over the library API.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod assets;
pub mod cli;
pub mod compile;
pub mod diagnostic;
pub mod error;
mod graph;
pub mod json;
pub mod mvn;
pub mod play;
pub mod schema;
mod staging;
pub mod ui_schema;
pub mod vfs;
pub mod voice;
pub mod writer;

pub use crate::assets::{
    decoded_rgba_ram_bytes, hash_asset_bytes, parse_image_dimensions, write_atomic_bytes,
    AssetBudgets, AssetKind, AssetManifest, BudgetPolicy, DuplicateContentGroup, PackedAsset,
    ASSET_HASH_ALGORITHM,
};
pub use crate::compile::{
    compile_project, compile_project_overlay, compile_project_with_fs, pack_assets,
    pack_assets_archive, validate_project, validate_project_overlay, validate_project_with_fs,
    BundleReport, CompiledProject, PackOutput,
};
pub use crate::diagnostic::{code, Diagnostic, Diagnostics, Severity};
pub use crate::error::ToolError;
pub use crate::mvn::{compile_mvn_to_story_json, MvnCompileOutput, MvnParseError};
pub use crate::play::{
    build_builtin_host_registry, run_playthrough, run_playthrough_compiled,
    run_playthrough_update_hashes, run_playthrough_with_options, PlayOptions, PlayTrace, TraceStep,
};
pub use crate::schema::{BuiltinEffectSpec, HostEffectDecl, RawGrant, PROJECT_FORMAT_VERSION};
pub use crate::ui_schema::validate_ui_dir;
pub use crate::vfs::{resolve_safe_relative_path, DiskFs, OverlayFs, VirtualFs};
pub use crate::voice::{
    export_voice_csv, export_voice_csv_compiled, VoiceExportReport, VoiceLineRow, VoiceLineSpec,
};
pub use crate::writer::{write_graph_layout_json, write_json_atomic, write_locale_json};
pub use vn_bundle::{BundleWriteSummary, PakSummary, ProgramSource};
pub use vn_i18n::{extract_placeholders, Catalog, Direction, Gender, Locale, Localizer, Plural};
