# `vn-tools` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic headless content toolchain for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-tools/src/lib.rs` | `vn-tools` — Deterministic headless content toolchain for the Marko VN Engine. |
| `assets` | `crates/vn-tools/src/assets.rs` | Asset validation, auto-discovery, image header dimension decoding, decoded RGBA RAM budget enforcement, path-containment enforcement, duplicate-content detection, and atomic deterministic manifest packing (`pack_assets`). |
| `cli` | `crates/vn-tools/src/cli.rs` | Hand-rolled `std`-only CLI argument parser and thin dispatcher over the `vn-tools` library API. |
| `compile` | `crates/vn-tools/src/compile.rs` | Project validation, two-pass canonical interning, catalog & program compilation, `vn-i18n` localization validation, CFG staging analysis, `vn-runtime` startup validation reuse, and deterministic [`BundleReport`] generation. |
| `diagnostic` | `crates/vn-tools/src/diagnostic.rs` | Structured, deterministically sorted diagnostics for content validation and compilation. |
| `error` | `crates/vn-tools/src/error.rs` | Typed top-level errors for `vn-tools` with `std::error::Error::source()` chaining. |
| `graph` | `crates/vn-tools/src/graph.rs` | Node graph validator and compiler lowering `RawGraph` into `RawStory`. |
| `i18n` | `crates/vn-tools/src/i18n.rs` | Localization (`i18n`) table representation, placeholder parsing, and cross-locale validation. |
| `json` | `crates/vn-tools/src/json.rs` | Strict, span-tracking, hostile-input-safe JSON parser and deterministic JSON writer. |
| `play` | `crates/vn-tools/src/play.rs` | Headless deterministic playthrough runner executing JSON scripts against a real [`vn_runtime::Engine`]. |
| `schema` | `crates/vn-tools/src/schema.rs` | Project v1 raw AST types with source spans and strict JSON loaders. |
| `staging` | `crates/vn-tools/src/staging.rs` | Control-flow graph (CFG) staging scanner for visual novel stories. |
| `voice` | `crates/vn-tools/src/voice.rs` | Voice-script CSV export (`voice-export`) for recording studios and localization teams. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const ASSET_HASH_ALGORITHM: &str = "fnv1a-64-statehasher-v1"` | `assets` | Name of the non-cryptographic content hash algorithm recorded in manifests. |
| `pub const EXIT_SUCCESS: i32 = 0` | `cli` | Exit code for success (warnings permitted). |
| `pub const EXIT_VALIDATION_FAILURE: i32 = 1` | `cli` | Exit code for validation, compilation, runtime, or playthrough expectation failure. |
| `pub const EXIT_USAGE_OR_IO: i32 = 2` | `cli` | Exit code for invalid CLI usage or I/O errors. |
| `pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024` | `json` | Maximum permitted JSON input size in bytes (16 MiB). |
| `pub const MAX_JSON_DEPTH: usize = 64` | `json` | Maximum permitted JSON container nesting depth (`{` and `[`). |
| `pub const PROJECT_FORMAT_VERSION: u32 = 1` | `schema` | Current supported project format version. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `enum` | `AssetKind` | `assets` | Logical media category for an asset entry. |
| `enum` | `BudgetPolicy` | `assets` | Severity policy for asset byte-budget and decoded-RAM-budget breaches declared in `project.json`. |
| `struct` | `AssetBudgets` | `assets` | Optional per-kind, total disk-byte, and decoded RGBA RAM budgets declared in `project.json`. |
| `struct` | `PackedAsset` | `assets` | Single verified asset record in [`AssetManifest`]. |
| `struct` | `DuplicateContentGroup` | `assets` | Group of two or more asset IDs whose files have identical content hash and byte size. |
| `struct` | `AssetManifest` | `assets` | Deterministic packed asset manifest (v1). |
| `enum` | `CliCommand` | `cli` | Parsed CLI subcommand and flags. |
| `struct` | `CliOutcome` | `cli` | Structured output returned by [`execute_cli`] (testable without spawning a subprocess). |
| `struct` | `BundleReport` | `compile` | Deterministic summary report of a compiled project bundle. |
| `struct` | `CompiledProject` | `compile` | Fully validated and compiled project ready to construct a [`vn_runtime::Engine`]. |
| `struct` | `PackOutput` | `compile` | Output of [`pack_assets`] and [`pack_assets_archive`]. |
| `enum` | `Severity` | `diagnostic` | Diagnostic severity level. |
| `struct` | `Diagnostic` | `diagnostic` | A single structured diagnostic with source location and JSON-style content path. |
| `struct` | `Diagnostics` | `diagnostic` | Deterministically ordered collection of [`Diagnostic`]s. |
| `enum` | `ToolError` | `error` | Unified typed error returned by `vn-tools` operations. |
| `struct` | `I18nTables` | `i18n` | Validated localization tables for all locales declared in a project. |
| `struct` | `SourcePos` | `json` | 1-based source location inside a project file. |
| `struct` | `SourceLoc` | `json` | Source file location pairing a project-relative file path with a 1-based [`SourcePos`]. |
| `struct` | `LineMap` | `json` | Precomputed byte-offset-to-line/column table for a UTF-8 source file. |
| `enum` | `JsonNumber` | `json` | Parsed JSON number preserving exact `i64`, `u64`, or finite `f64` representation. |
| `enum` | `JsonValue` | `json` | A JSON value without its span wrapper. |
| `struct` | `SpannedEntry` | `json` | A JSON object entry carrying both the key's source position and its spanned value. |
| `struct` | `SpannedJson` | `json` | A JSON value annotated with its 1-based start [`SourcePos`]. |
| `struct` | `PlayOptions` | `play` | Optional test/editor configuration for [`run_playthrough_with_options`]. |
| `struct` | `TraceStep` | `play` | Summary of a single executed playthrough step. |
| `struct` | `PlayTrace` | `play` | Complete structured trace produced by a deterministic playthrough run. |
| `enum` | `BuiltinEffectSpec` | `schema` | Built-in `vn-runtime::host::builtin` binding declared on a `required_effects` entry. |
| `struct` | `HostEffectDecl` | `schema` | Host effect declaration from `project.json`. |
| `enum` | `RawGrant` | `schema` | Raw grant (used in achievements and `grant_bundle` built-ins). |
| `struct` | `VoiceLineSpec` | `voice` | Metadata for a single `Say` node captured during compilation for voice export. |
| `struct` | `VoiceLineRow` | `voice` | A single resolved row in a voice-script CSV export. |
| `struct` | `VoiceExportReport` | `voice` | Complete deterministic result of a `voice-export` operation. |

## Public Free Functions

- `pub fn hash_asset_bytes(bytes: &[u8]) -> u64` (`assets`) — Computes the deterministic 64-bit FNV-1a content hash for raw asset bytes.
- `pub const fn decoded_rgba_ram_bytes(width: u32, height: u32) -> u64` (`assets`) — Computes estimated decoded RGBA8888 RAM bytes (`width * height * 4`) using saturating math.
- `pub fn parse_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)>` (`assets`) — Parses `(width, height)` pixel dimensions from raw image file headers without third-party dependencies.
- `pub fn write_atomic_bytes(target: &Path, bytes: &[u8]) -> Result<(), ToolError>` (`assets`) — Atomically writes `bytes` to `target` via a same-directory temporary file, `sync_all`, and `rename` (plus parent directory `sync_all` on Unix), following `vn-save`'s durability pattern.
- `pub fn parse_args<I, S>(args: I) -> Result<CliCommand, ToolError> where I: IntoIterator<Item = S>, S: AsRef<str>,` (`cli`) — Parses CLI arguments (excluding `argv[0]`) into a [`CliCommand`].
- `pub fn run_from_args<I, S>(args: I) -> CliOutcome where I: IntoIterator<Item = S>, S: AsRef<str>,` (`cli`) — Parses arguments and executes the corresponding command, returning a [`CliOutcome`].
- `pub fn execute_cli(cmd: &CliCommand) -> CliOutcome` (`cli`) — Executes a parsed [`CliCommand`].
- `pub fn validate_project(project_dir: &Path) -> Diagnostics` (`compile`) — Validates a project directory without writing any files, returning all collected errors and warnings sorted deterministically.
- `pub fn compile_project(project_dir: &Path) -> Result<CompiledProject, Diagnostics>` (`compile`) — Validates and compiles a project directory into a [`CompiledProject`].
- `pub fn pack_assets( project_dir: &Path, output_manifest: Option<&Path>, ) -> Result<PackOutput, ToolError>` (`compile`) — Validates assets in `project_dir`, produces a deterministic [`AssetManifest`], and optionally writes the manifest atomically to `output_manifest`.
- `pub fn pack_assets_archive( project_dir: &Path, output_manifest: Option<&Path>, output_archive: Option<&Path>, ) -> Result<PackOutput, ToolError>` (`compile`) — Validates assets in `project_dir`, optionally writes the JSON manifest to `output_manifest`, and optionally writes a deterministic indexed `.vnpak` archive to `output_archive`.
- `pub fn extract_placeholders(text: &str) -> Result<BTreeSet<String>, String>` (`i18n`) — Extracts all `{identifier}` placeholder names from a localization string.
- `pub fn check_known_fields( obj: &BTreeMap<String, SpannedEntry>, allowed: &[&str], file: &str, path: &str, diags: &mut Diagnostics, )` (`json`) — Checks that every key in `obj` is in `allowed`; emits [`code::SCHEMA_UNKNOWN_FIELD`] for each unrecognized key at its exact source position.
- `pub fn parse_json_bytes(file: &str, raw: &[u8]) -> Result<SpannedJson, Diagnostic>` (`json`) — Parses raw bytes as strict UTF-8 JSON with size limit, depth limit, duplicate-key rejection, and exact 1-based line/column spans.
- `pub fn parse_json_str(file: &str, input: &str) -> Result<SpannedJson, Diagnostic>` (`json`) — Parses a UTF-8 string as strict JSON with span tracking.
- `pub fn write_json_str(out: &mut String, s: &str)` (`json`) — Appends a strictly escaped RFC 8259 JSON string literal (including quotes) to `out`.
- `pub fn write_json_hash(out: &mut String, hash: u64)` (`json`) — Formats a 64-bit hash as a fixed-width lowercase `"0x0123456789abcdef"` JSON string.
- `pub fn run_playthrough(project_dir: &Path, script_path: &Path) -> Result<PlayTrace, ToolError>` (`play`) — Compiles `project_dir` and executes the playthrough script at `script_path`.
- `pub fn run_playthrough_update_hashes( project_dir: &Path, script_path: &Path, ) -> Result<PlayTrace, ToolError>` (`play`) — Compiles `project_dir`, executes `script_path` verifying all non-hash expectations, and atomically updates stale `expect.state_hash` values in `script_path` on success.
- `pub fn run_playthrough_with_options( project_dir: &Path, script_path: &Path, options: PlayOptions, ) -> Result<PlayTrace, ToolError>` (`play`) — Compiles `project_dir` and executes `script_path` with caller-supplied [`PlayOptions`].
- `pub fn run_playthrough_compiled( compiled: &CompiledProject, script_path: &Path, options: PlayOptions, ) -> Result<PlayTrace, ToolError>` (`play`) — Executes a playthrough script JSON file against an already-compiled [`CompiledProject`].
- `pub fn export_voice_csv( project_dir: &Path, locale: Option<&str>, ) -> Result<VoiceExportReport, ToolError>` (`voice`) — Compiles `project_dir` and exports all `Say` lines as RFC 4180 CSV for `locale` (defaulting to the project's `default_locale`).
- `pub fn export_voice_csv_compiled( compiled: &CompiledProject, locale: Option<&str>, ) -> Result<VoiceExportReport, ToolError>` (`voice`) — Exports all `Say` lines from an already-compiled [`CompiledProject`] as RFC 4180 CSV.

## Type Methods

### `AssetKind`

- `pub fn parse(s: &str) -> Option<Self>` — Parses an [`AssetKind`] from its schema string.
- `pub const fn as_str(self) -> &'static str` — Canonical lowercase string label for JSON serialization.

### `AssetManifest`

- `pub fn empty() -> Self` — Creates an empty asset manifest.
- `pub fn to_json(&self) -> String` — Serializes this manifest to deterministic compact UTF-8 JSON.

### `BudgetPolicy`

- `pub const fn severity(self) -> Severity` — Converts the policy into a diagnostic [`Severity`].

### `BuiltinEffectSpec`

- `pub const fn expected_arg_kind(&self) -> ArgKind` — Returns the exact [`ArgKind`] required by the corresponding `vn-runtime` built-in handler.

### `BundleReport`

- `pub fn to_json(&self) -> String` — Serializes this report to deterministic compact UTF-8 JSON.

### `CompiledProject`

- `pub fn to_content_bundle( &self, host_registry: HostRegistry, minigame_registry: MinigameRegistry, ) -> ContentBundle` — Constructs a [`ContentBundle`] from this compiled project and caller-supplied registries.
- `pub fn as_bundle_spec(&self) -> BundleSpec<'_>` — Borrows a [`BundleSpec`] view over this compiled project for `.vnbundle` encoding.
- `pub fn to_bundle_bytes(&self) -> Result<Vec<u8>, ToolError>` — Encodes this compiled project into deterministic `.vnbundle` bytes.
- `pub fn write_bundle(&self, path: &Path) -> Result<BundleWriteSummary, ToolError>` — Encodes and atomically writes this compiled project to a `.vnbundle` file.

### `Diagnostic`

- `pub fn error( code: impl Into<String>, file: impl Into<String>, line: usize, column: usize, path: impl Into<String>, message: impl Into<String>, ) -> Self` — Creates an [`Severity::Error`] diagnostic.
- `pub fn warning( code: impl Into<String>, file: impl Into<String>, line: usize, column: usize, path: impl Into<String>, message: impl Into<String>, ) -> Self` — Creates a [`Severity::Warning`] diagnostic.
- `pub fn write_json(&self, out: &mut String)` — Formats this diagnostic as a deterministic JSON object.

### `Diagnostics`

- `pub fn new() -> Self` — Creates an empty diagnostic collection.
- `pub fn push(&mut self, diag: Diagnostic)` — Appends a diagnostic.
- `pub fn extend_from(&mut self, other: Diagnostics)` — Appends all diagnostics from another collection.
- `pub fn sort_deterministic(&mut self)` — Sorts diagnostics deterministically by `(file, line, column, code, path, severity, message)`.
- `pub fn items(&self) -> &[Diagnostic]` — Returns all diagnostics as a slice.
- `pub fn into_vec(self) -> Vec<Diagnostic>` — Consumes the collection and returns the underlying vector.
- `pub fn is_empty(&self) -> bool` — Returns `true` if there are no diagnostics (neither errors nor warnings).
- `pub fn len(&self) -> usize` — Returns total number of diagnostics.
- `pub fn has_errors(&self) -> bool` — Returns `true` if at least one [`Severity::Error`] diagnostic is present.
- `pub fn error_count(&self) -> usize` — Returns the number of [`Severity::Error`] diagnostics.
- `pub fn warning_count(&self) -> usize` — Returns the number of [`Severity::Warning`] diagnostics.
- `pub fn to_json_array(&self) -> String` — Serializes the diagnostic list as a deterministic JSON array.
- `pub fn to_human_string(&self) -> String` — Formats all diagnostics as human-readable lines.

### `I18nTables`

- `pub fn content_hash(&self) -> u64` — Computes a deterministic 64-bit content hash over all locales and key/value pairs.
- `pub fn key_counts(&self) -> BTreeMap<String, usize>` — Returns key counts per locale in deterministic locale order.

### `JsonValue`

- `pub const fn type_name(&self) -> &'static str` — Returns a static JSON type name for schema diagnostics.

### `LineMap`

- `pub fn new(source: &str) -> Self` — Builds a line-start index for `source`.
- `pub fn position(&self, source: &str, byte_offset: usize) -> SourcePos` — Resolves a byte offset inside `source` into a 1-based `(line, column)` [`SourcePos`].

### `PlayOptions`

- `pub fn new() -> Self` — Creates empty [`PlayOptions`].
- `pub fn register_handler<H: HostHandler + 'static>( &mut self, effect_name: impl Into<String>, handler: H, ) -> &mut Self` — Registers a custom [`HostHandler`] for a non-built-in effect declared in `project.json`.
- `pub fn with_update_hashes(&mut self, update: bool) -> &mut Self` — Enables or disables `--update-hashes` mode.

### `PlayTrace`

- `pub fn to_json(&self) -> String` — Serializes this trace to deterministic compact UTF-8 JSON.

### `Severity`

- `pub const fn as_str(self) -> &'static str` — Returns the canonical lowercase string label (`"error"` or `"warning"`).

### `SourceLoc`

- `pub fn new(file: impl Into<String>, pos: SourcePos, path: impl Into<String>) -> Self` — Creates a new [`SourceLoc`].

### `SpannedJson`

- `pub fn as_object(&self) -> Option<&BTreeMap<String, SpannedEntry>>` — Returns the object map if this value is a [`JsonValue::Object`].
- `pub fn as_array(&self) -> Option<&[SpannedJson]>` — Returns the array slice if this value is a [`JsonValue::Array`].
- `pub fn as_str(&self) -> Option<&str>` — Returns the string slice if this value is a [`JsonValue::Str`].
- `pub const fn as_bool(&self) -> Option<bool>` — Returns the boolean if this value is a [`JsonValue::Bool`].
- `pub fn decode_i64(&self) -> Result<i64, String>` — Decodes an exact `i64` from either a JSON integer or an exact base-10 decimal string.
- `pub fn decode_u64(&self) -> Result<u64, String>` — Decodes an exact `u64` from a non-negative JSON integer or exact base-10 decimal string.
- `pub fn decode_u64_or_hex(&self) -> Result<u64, String>` — Decodes an exact `u64` accepting decimal integers, decimal strings, or `"0x..."` hex strings (used for pinned 64-bit hashes in playthrough scripts).
- `pub fn decode_u32(&self) -> Result<u32, String>` — Decodes an exact `u32`.
- `pub fn decode_u16(&self) -> Result<u16, String>` — Decodes an exact `u16`.
- `pub fn decode_i32(&self) -> Result<i32, String>` — Decodes an exact `i32`.

### `VoiceExportReport`

- `pub fn to_json(&self) -> String` — Serializes report metadata (without duplicating the full CSV unless embedded) as JSON.
