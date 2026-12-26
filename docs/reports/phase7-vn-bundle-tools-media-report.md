# Phase 7 Report: `vn-bundle`, `vn-tools`, & `vn-media`

- **Base**: `engine-phase6.zip` (`0a6985e`)
- **Scope**: `crates/vn-bundle` (new), `crates/vn-tools`, `crates/vn-media`, and this report (`docs/reports/phase7-vn-bundle-tools-media-report.md`). No other engine crates were modified.
- **Verification**:
  - `cargo fmt --all -- --check`: PASS (0 diffs)
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (**285 passed, 0 failed, 0 ignored**)
  - Static audits:
    - Third-party dependencies in `vn-bundle` and `vn-tools`: **0** (`std`-only + workspace crates)
    - `tokio` / `rayon` usage in `vn-bundle`, `vn-tools`, `vn-media`: **0**
    - Raw Arabic codepoints in `crates/**/*.rs`: **0**
    - `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`: enforced in `vn-bundle`, `vn-tools`, and `vn-media`
    - `unwrap()` / `expect(` / `panic!(` in library `src/**/*.rs` (outside `#[cfg(test)]`) of `vn-bundle`, `vn-tools`, and `vn-media`: **0**

## 1. `crates/vn-bundle` Deliverables (New Crate)

1. **`.vnbundle` Versioned, Checksummed, Deterministic Content Bundle (`src/bundle.rs`, `src/expr_codec.rs`, `src/wire.rs`)**:
   - Fixed 28-byte little-endian header: magic `VNBNDL\0\0`, `format_version: u32` (`1`), `flags: u32` (`0`), `payload_len: u32`, and standard FNV-1a 64-bit checksum covering `header[0..20]` + `payload`.
   - Encodes canonical metadata (`game_id`, `default_locale`), `Interner` table, `ProgramSource` (all 15 `Instruction` variants, 9 `Cue` variants, 3 `Effect` variants, sorted `LabelDef`s, authored-order `Node`s), `ActorCatalog`, `WorldCatalog` (including `clues`), `SimCatalog` (including `recipes`), sorted `AchievementDef`s, sorted/deduplicated `external_vars` and `required_effects`, and `vn_i18n::Localizer` catalogs.
   - Expressions are encoded via an iterative canonical AST unparser and validated on decode through `Expr::parse` (rejecting unknown identifiers and preserving exact AST/hash semantics).
   - Direct loaders into `vn_runtime::ContentBundle`: `decode_bundle`, `read_bundle_file`, `load_content_bundle`, and `load_content_bundle_file`.
   - Bounds-checked, cap-enforced wire reader prevents panics and OOM allocations on truncated or crafted length prefixes.
2. **`.vnpak` Indexed Asset Archive (`src/pak.rs`)**:
   - Fixed 40-byte little-endian header: magic `VNPAK\0\0\0`, `format_version: u32` (`1`), `flags: u32` (`0`), `entry_count: u32`, `index_offset: u64`, `index_len: u32`, and whole-archive FNV-1a 64-bit checksum.
   - Sorted `id`-indexed table storing `(id, rel_path, data_offset, data_len, entry_checksum)` with strict relative-path traversal validation (`validate_archive_path`).
   - Supports both in-memory bytes (`PakArchive::from_bytes`) and file-backed random-access seeking (`PakArchive::open`, verifying whole-archive checksum via 64 KiB streaming chunks and per-entry checksum on every `read_entry`).
   - Deterministic `PakBuilder` (`add_bytes`, `add_file`, `build_bytes`, atomic `write_file`) produces byte-for-byte identical archives regardless of insertion order.
3. **Typed Error Surface (`src/error.rs`)**:
   - `BundleError` with `Display` and `std::error::Error::source()` chaining covering `InvalidMagic`, `UnsupportedVersion`, `Truncated`, `TrailingBytes`, `ChecksumMismatch`, `InvalidData`, `InvalidPath`, `DuplicateEntry`, `EntryNotFound`, `Io`, and underlying engine crate errors.

## 2. `crates/vn-tools` Deliverables

1. **`compile --bundle <path.vnbundle>` (`src/compile.rs`, `src/cli.rs`, `src/error.rs`)**:
   - Captures `ProgramSource` on `CompiledProject` alongside `ProgramBuilder` construction.
   - Added `CompiledProject::as_bundle_spec`, `to_bundle_bytes`, and atomic `write_bundle`.
   - Extended `vn-tools compile <project_dir> [--out <report_path>] [--bundle <vnbundle_path>] [--json]` to emit deterministic `.vnbundle` files and report bundle byte size and checksum in both JSON and human output.
2. **`pack --archive <path.vnpak>` (`src/compile.rs`, `src/cli.rs`)**:
   - Added `pack_assets_archive(project_dir, output_manifest, output_archive)` and `PackOutput::archive: Option<PakSummary>`.
   - Extended `vn-tools pack <project_dir> [--out <manifest_path>] [--archive <vnpak_path>] [--json]` to build deterministic indexed `.vnpak` archives from validated project assets.
   - Added strict CLI flag validation rejecting `--bundle` on non-`compile` subcommands and `--archive` on non-`pack` subcommands.

## 3. `crates/vn-media` Deliverables

1. **Cross-Platform Path Traversal Rejection (`validate_relative_path`, `Manifest::try_insert`, `ImageCache::load`)**:
   - Rejects empty paths, NUL bytes, Unix (`../`, `a/../../b`, `/etc/passwd`) and Windows (`..\`, `a\..\..\b`, `\Windows\...`, `\\server\share\...`, `C:\...`, `c:foo`) traversal/absolute forms, plus canonical root containment verification.
2. **Checked Pixel Access (`DecodedImage::pixel`)**:
   - Uses checked integer arithmetic and safe slice indexing (`rgba.get(idx..end)`), returning `None` on out-of-bounds coordinates, arithmetic overflow, or truncated pixel buffers with zero panics.
3. **`.vnpak` Loading (`ImageCache::load_from_pak`)**:
   - Loads assets directly from file-backed or bytes-backed `vn_bundle::PakArchive` instances into the byte-budget LRU cache, mapping missing entries to `MediaError::UnknownAsset` and archive errors to `MediaError::Pak`.
   - Removed all `.expect(...)` calls from `ImageCache::load` and `load_bytes`.
4. **Single-Thread `mpsc` Background `DecodeQueue` with `poll_ready` Budget**:
   - Spawns exactly one `std::thread` worker (`"vn-media-decode"`) connected via `std::sync::mpsc` channels (no `tokio`, no `rayon`) with clean shutdown on `Drop`.
   - Supports `enqueue_bytes`, `enqueue_from_manifest` (traversal-checked), and `enqueue_from_pak`.
   - Non-blocking `poll_ready(max_items)`, `poll_ready_with_budget(PollBudget { max_items, max_bytes })`, and `poll_into_cache` enforce per-frame item and decoded RGBA byte budgets without losing or starving queued results.

## 4. Test Suite Breakdown

| Crate / Target | Passed | Failed | Ignored |
|---|---:|---:|---:|
| `vn-actor` (unit + acceptance/hostile) | 19 | 0 | 0 |
| **`vn-bundle` (`bundle_and_pak_hostile.rs`)** | **3** | **0** | **0** |
| `vn-core` (unit + determinism/hostile) | 38 | 0 | 0 |
| `vn-gpu` (unit) | 1 | 0 | 0 |
| `vn-i18n` (unit + Phase 6 hostile) | 10 | 0 | 0 |
| **`vn-media` (unit + Phase 7 hostile)** | **8** | **0** | **0** |
| `vn-runtime` (minigame/save + phase5 + suite) | 38 | 0 | 0 |
| `vn-save` (unit + acceptance + phase4 v2) | 22 | 0 | 0 |
| `vn-sim` (unit + acceptance/hostile) | 22 | 0 | 0 |
| `vn-state` (unit + acceptance/hostile) | 25 | 0 | 0 |
| `vn-story` (unit + acceptance/hostile) | 31 | 0 | 0 |
| **`vn-tools` (`integration.rs` + `phase6` + `phase7`)** | **28** | **0** | **0** |
| `vn-ui` (unit + phase8 hostile) | 14 | 0 | 0 |
| `vn-world` (unit + acceptance/hostile) | 26 | 0 | 0 |
| **Workspace Total** | **285** | **0** | **0** |

### Phase 7 Hostile Coverage Highlights
- `vn-bundle` (`tests/bundle_and_pak_hostile.rs`):
  - Full-catalog + full-instruction `.vnbundle` roundtrip preserving identical `Program`/`ActorCatalog`/`WorldCatalog`/`SimCatalog` content hashes, byte-for-byte determinism across shuffled label order and re-encoding, and live `Engine::new` + `EngineCommand::Continue` execution.
  - Exhaustive truncation (`0..len` prefixes), single-bit flips across header/checksum/payload, future & zero versions (`UnsupportedVersion`), trailing bytes (`TrailingBytes`), and crafted `u32::MAX` OOM length bombs with valid checksums — all returning typed `BundleError` with zero panics.
  - `.vnpak` insertion-order determinism, file-backed and bytes-backed reads, post-open disk tamper detection via per-entry checksum, exhaustive truncation, bitflips, future version, bad magic, duplicate entry rejection, and Unix/Windows traversal rejection.
- `vn-tools` (`tests/phase7_bundle_and_archive.rs`):
  - CLI parsing & misuse rejection for `compile --bundle` and `pack --archive`.
  - End-to-end deterministic `.vnbundle` and `.vnpak` generation, byte-for-byte reproducibility across repeated runs, and hash/content verification against `read_bundle_file` and `PakArchive::{open, from_bytes}`.
- `vn-media` (`src/lib.rs` tests):
  - Truncated pixel buffer and `u32::MAX` overflow returning `None` without panic.
  - Unix & Windows path traversal rejection in `Manifest::try_insert`, `ImageCache::load`, and `DecodeQueue::enqueue_from_manifest`.
  - `ImageCache::load_from_pak` across both bytes-backed and file-backed `.vnpak` archives.
  - Single-thread `DecodeQueue` item budget (`poll_ready(1)`), decoded RGBA byte budget (`PollBudget::items_and_bytes`), `enqueue_from_pak`, `poll_into_cache`, and decode error propagation.
