# `vn-bundle` API Summary

- **Version:** `0.1.0`
- **Purpose:** Versioned, checksummed, deterministic binary content bundles (.vnbundle) and indexed asset archives (.vnpak) for the Marko VN Engine.
- **Workspace dependencies:** `vn-actor`, `vn-core`, `vn-i18n`, `vn-runtime`, `vn-sim`, `vn-story`, `vn-world`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-bundle/src/lib.rs` | `vn-bundle` — `std`-only, deterministic binary packaging for the Marko VN Engine. |
| `bundle` | `crates/vn-bundle/src/bundle.rs` | Versioned, checksummed, deterministic `.vnbundle` binary content bundle codec. |
| `checksum` | `crates/vn-bundle/src/checksum.rs` | Standard FNV-1a 64-bit checksum for `.vnbundle` and `.vnpak` integrity. |
| `error` | `crates/vn-bundle/src/error.rs` | Typed errors for `.vnbundle` and `.vnpak` encoding, decoding, and archive I/O. |
| `expr_codec` | `crates/vn-bundle/src/expr_codec.rs` | Canonical deterministic encoding and decoding of [`vn_core::Expr`]. |
| `pak` | `crates/vn-bundle/src/pak.rs` | Indexed, versioned, checksummed, deterministic `.vnpak` asset archive format. |
| `wire` | `crates/vn-bundle/src/wire.rs` | Deterministic little-endian binary reader and writer with bounds and cap enforcement. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const BUNDLE_MAGIC: [u8` | `bundle` | 8-byte magic header identifying `.vnbundle` files. |
| `pub const BUNDLE_FORMAT_VERSION: u32 = 2` | `bundle` | Current `.vnbundle` binary format version (decoder supports v1 and v2). |
| `pub const BUNDLE_HEADER_LEN: usize = 28` | `bundle` | Fixed byte length of the `.vnbundle` header. |
| `pub const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325` | `checksum` | Standard FNV-1a 64-bit offset basis (`14695981039346656037`). |
| `pub const FNV1A64_PRIME: u64 = 0x0100_0000_01b3` | `checksum` | Standard FNV-1a 64-bit prime (`1099511628211`). |
| `pub const PAK_MAGIC: [u8` | `pak` | 8-byte magic header identifying `.vnpak` archives. |
| `pub const PAK_FORMAT_VERSION: u32 = 1` | `pak` | Current `.vnpak` binary format version. |
| `pub const PAK_HEADER_LEN: usize = 40` | `pak` | Fixed byte length of the `.vnpak` header. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `ProgramSource` | `bundle` | Serializable authored story program source used to encode and reconstruct a [`Program`]. |
| `struct` | `BundleSpec` | `bundle` | Borrowed inputs required to encode a deterministic `.vnbundle`. |
| `struct` | `LoadedBundle` | `bundle` | Decoded and validated `.vnbundle` ready to construct a [`vn_runtime::Engine`]. |
| `struct` | `BundleWriteSummary` | `bundle` | Summary returned when writing a `.vnbundle` file to disk. |
| `struct` | `Fnv1a64` | `checksum` | Streaming FNV-1a 64-bit hasher for multi-slice or chunked file checksums. |
| `enum` | `BundleError` | `error` | Unified typed error returned by `vn-bundle` operations. |
| `struct` | `PakEntry` | `pak` | Metadata for a single indexed entry inside a [`PakArchive`]. |
| `struct` | `PakSummary` | `pak` | Summary returned when writing a `.vnpak` archive to disk. |
| `struct` | `PakBuilder` | `pak` | Deterministic builder for `.vnpak` indexed asset archives. |
| `struct` | `PakArchive` | `pak` | Verified, indexed `.vnpak` asset archive supporting both in-memory bytes and file-backed reads. |

## Public Free Functions

- `pub fn encode_bundle(spec: &BundleSpec<'_>) -> Result<Vec<u8>, BundleError>` (`bundle`) — Encodes `spec` into deterministic, versioned, checksummed `.vnbundle` bytes.
- `pub fn write_bundle_file( path: &Path, spec: &BundleSpec<'_>, ) -> Result<BundleWriteSummary, BundleError>` (`bundle`) — Encodes `spec` and atomically writes the resulting `.vnbundle` file to `path`.
- `pub fn decode_bundle(bytes: &[u8]) -> Result<LoadedBundle, BundleError>` (`bundle`) — Decodes and validates `.vnbundle` bytes into a [`LoadedBundle`].
- `pub fn read_bundle_file(path: &Path) -> Result<LoadedBundle, BundleError>` (`bundle`) — Reads and decodes a `.vnbundle` file from disk into a [`LoadedBundle`].
- `pub fn load_content_bundle(bytes: &[u8]) -> Result<ContentBundle, BundleError>` (`bundle`) — Decodes `.vnbundle` bytes directly into a [`ContentBundle`].
- `pub fn load_content_bundle_file(path: &Path) -> Result<ContentBundle, BundleError>` (`bundle`) — Reads and decodes a `.vnbundle` file directly into a [`ContentBundle`].
- `pub fn fnv1a64(bytes: &[u8]) -> u64` (`checksum`) — Computes the standard FNV-1a 64-bit checksum over `bytes`.
- `pub fn validate_archive_path(path: &str) -> Result<String, BundleError>` (`pak`) — Validates a relative path for `.vnpak` storage, rejecting traversal, absolute, Windows drive/UNC, NUL, and backslash forms on all platforms.

## Type Methods

### `Fnv1a64`

- `pub const fn new() -> Self` — Creates a new FNV-1a 64-bit hasher initialized to the standard offset basis.
- `pub fn update(&mut self, bytes: &[u8])` — Feeds `bytes` into the running FNV-1a 64-bit state.
- `pub const fn finish(self) -> u64` — Finalizes and returns the 64-bit checksum.

### `LoadedBundle`

- `pub fn into_content_bundle(self) -> ContentBundle` — Consumes this loaded bundle and returns its [`ContentBundle`].
- `pub fn as_spec(&self) -> BundleSpec<'_>` — Borrows a [`BundleSpec`] view suitable for deterministic re-encoding.

### `PakArchive`

- `pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Result<Self, BundleError>` — Opens and verifies a `.vnpak` archive from an in-memory byte buffer.
- `pub fn open(path: impl AsRef<Path>) -> Result<Self, BundleError>` — Opens and verifies a `.vnpak` archive from a file on disk without loading the entire data section into RAM.
- `pub const fn format_version(&self) -> u32` — Returns the `.vnpak` format version.
- `pub const fn archive_checksum(&self) -> u64` — Returns the verified whole-archive FNV-1a 64-bit checksum.
- `pub fn len(&self) -> usize` — Returns the number of indexed entries in this archive.
- `pub fn is_empty(&self) -> bool` — Returns `true` if the archive contains no entries.
- `pub fn contains(&self, id: &str) -> bool` — Returns `true` if `id` is indexed in this archive.
- `pub fn entry(&self, id: &str) -> Option<&PakEntry>` — Looks up indexed metadata for `id`.
- `pub fn entries(&self) -> impl ExactSizeIterator<Item = &PakEntry>` — Iterates over all entries in deterministic ascending `id` order.
- `pub fn ids(&self) -> impl ExactSizeIterator<Item = &str>` — Iterates over all entry IDs in deterministic ascending order.
- `pub fn read_entry(&self, id: &str) -> Result<Vec<u8>, BundleError>` — Reads and verifies the payload bytes for `id` using its per-entry checksum.

### `PakBuilder`

- `pub fn new() -> Self` — Creates an empty `.vnpak` builder.
- `pub fn add_bytes( &mut self, id: impl Into<String>, rel_path: impl Into<String>, bytes: Vec<u8>, ) -> Result<&mut Self, BundleError>` — Adds an in-memory asset entry to the archive.
- `pub fn add_file( &mut self, id: impl Into<String>, rel_path: impl Into<String>, disk_path: &Path, ) -> Result<&mut Self, BundleError>` — Reads `disk_path` from disk and adds it as an archive entry.
- `pub fn len(&self) -> usize` — Returns the number of entries staged in this builder.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no entries have been staged.
- `pub fn build_bytes(&self) -> Result<Vec<u8>, BundleError>` — Encodes all staged entries into a deterministic `.vnpak` byte vector.
- `pub fn write_file(&self, path: &Path) -> Result<PakSummary, BundleError>` — Builds and atomically writes the `.vnpak` archive to `path`.

### `ProgramSource`

- `pub fn build_program(&self) -> Result<Program, BundleError>` — Builds a validated [`Program`] from this source representation.
