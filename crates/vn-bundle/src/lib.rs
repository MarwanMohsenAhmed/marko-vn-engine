//! `vn-bundle` — `std`-only, deterministic binary packaging for the Marko VN Engine.
//!
//! Provides two versioned, checksummed, little-endian formats with zero third-party
//! dependencies and `#![forbid(unsafe_code)]`:
//! - **`.vnbundle`** ([`bundle`]): Deterministic compiled content bundle that loads
//!   directly into [`vn_runtime::ContentBundle`] (plus [`vn_i18n::Localizer`]).
//! - **`.vnpak`** ([`pak`]): Indexed asset archive supporting both file-backed random
//!   access ([`PakArchive::open`]) and in-memory bytes ([`PakArchive::from_bytes`]).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bundle;
pub mod checksum;
pub mod error;
mod expr_codec;
pub mod pak;
mod wire;

pub use crate::bundle::{
    decode_bundle, encode_bundle, load_content_bundle, load_content_bundle_file, read_bundle_file,
    register_builtin_effects, write_bundle_file, BuiltinEffectBinding, BuiltinEffectKind,
    BundleSpec, BundleWriteSummary, LoadedBundle, ProgramSource, BUNDLE_FORMAT_VERSION,
    BUNDLE_HEADER_LEN, BUNDLE_MAGIC,
};
pub use crate::checksum::{fnv1a64, Fnv1a64, FNV1A64_OFFSET_BASIS, FNV1A64_PRIME};
pub use crate::error::BundleError;
pub use crate::pak::{
    validate_archive_path, PakArchive, PakBuilder, PakEntry, PakSummary, PAK_FORMAT_VERSION,
    PAK_HEADER_LEN, PAK_MAGIC,
};
