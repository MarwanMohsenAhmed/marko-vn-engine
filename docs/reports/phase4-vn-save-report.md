# Phase 4 — `vn-save` v2 Implementation Report

## 1. Scope & Files Changed

Phase 4 only (`crates/vn-save` exclusively — zero changes to any other crate, zero third-party dependencies, no `serde`, `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`):

- `crates/vn-save/src/envelope.rs` — Bumped `CURRENT_FORMAT_VERSION` from `1` to `2` and updated envelope unit tests.
- `crates/vn-save/src/error.rs` — Added `SchemaErrorKind::InvalidNameIndex { field, index, table_len }` with `Display` formatting and updated docs.
- `crates/vn-save/src/migrate.rs` — Implemented real `v1 -> v2` migrations (`migrate_run_v1_to_v2`, `migrate_profile_v1_to_v2`) and registered both in `MigrationChain::standard()`.
- `crates/vn-save/src/codec.rs` — Rewrote canonical v2 serialization and trial-`Interner` deserialization remapping `Value::Id`, `vars`, `StageState` (top-level and `CallFrame::saved_stage`), `clues`, `CallFrame` locals, and `seen_anchors` with zero interner pollution on corrupt input.
- `crates/vn-save/src/store.rs` — Added process-wide weak cross-instance directory lock registry, `SaveMeta`, header-only `list_slots` / `slot_meta` (without full payload deserialization, with backup fallback), and idempotent `delete_slot` / `delete_profile`.
- `crates/vn-save/src/lib.rs` — Re-exported `SaveMeta`, `migrate_run_v1_to_v2`, and `migrate_profile_v1_to_v2`; updated crate documentation.
- `crates/vn-save/tests/fixtures/run_v1_golden.sav` — Committed golden v1 run save fixture (valid FNV-1a 64-bit checksum `760fc5c2611638e4`, covering `Value::Id`, `stage`, `call_stack`, `ended`, `vars`, and `names`).
- `crates/vn-save/tests/acceptance_and_hostile.rs` — Updated format-version and v2 interning expectations; added `SaveMeta` to `Send + Sync` check.
- `crates/vn-save/tests/phase4_v2_and_hostile.rs` — Added Phase 4 acceptance and hostile test suite (interner-shift roundtrip asserting `old != new` IDs with semantic equality, corrupt index / `Id(0)` rejection with zero interner pollution, golden v1 migration, `list_slots` on corrupt primary + valid backup, `delete_slot`, and cross-instance lock registry).
- `docs/reports/phase4-vn-save-report.md` — This report.

## 2. Implemented Changes

1. **Format Version 2 & Canonical `names`-Indexed Serialization (`crates/vn-save/src/envelope.rs`, `codec.rs`, `error.rs`)**
   - Bumped `CURRENT_FORMAT_VERSION` to `2`.
   - Serialized all interned symbols into a single lexicographically sorted, deduplicated flat `names: ["..."]` string table and referenced them via 0-based indices across:
     - `vars` keys and `Value::Id(id)` values (`{"t":"id","v":<name_idx>}`).
     - `StageState` (`background`, `actors` keys and `expression`/`pose`/`slot`, `audio` keys and `track`) both at top level and inside `CallFrame::saved_stage` (preserving `Some(empty_stage)` vs `None`).
     - `clues` (`Vec<name_idx>`).
     - `call_stack` structured frames (`{"return_node": <u32|null>, "locals": [...], "saved_stage": <optional>}`).
     - `seen` (`seen_anchors` pairs `[program_idx, anchor_idx]`).
   - Sorted all collections by canonical `names` index so serialized bytes are deterministic regardless of insertion order or numeric `Id` assignment.
   - Added `SchemaErrorKind::InvalidNameIndex { field, index, table_len }` for out-of-bounds or invalid name-table references.

2. **Trial-`Interner` Remapping with Zero Pollution on Corrupt Loads (`crates/vn-save/src/codec.rs`)**
   - Cloned `let mut trial = interner.clone()` before interning any strings from the payload.
   - Interned the `names` table into `trial`, remapped all name indices across `vars`, `Value::Id`, `StageState`, `clues`, `CallFrame` locals + `saved_stage`, and `seen_anchors`, and validated all invariants (`GameState::from_snapshot`, `StageSnapshot::to_stage`, `PersistentProfile::from_snapshot`, `Id(0)` rejection, duplicate checks).
   - Committed `*interner = trial` only after every validation check succeeded; on any error, the caller's `Interner` remains completely untouched.

3. **Real `v1 -> v2` Migration & Committed Golden v1 Fixture (`crates/vn-save/src/migrate.rs`, `tests/fixtures/run_v1_golden.sav`)**
   - Implemented pure `migrate_run_v1_to_v2` and `migrate_profile_v1_to_v2` and registered both in `MigrationChain::standard()`.
   - Converts v1 `names: [[raw_id, name]]` pairs into flat v2 `names: [name, ...]`, rewrites `vars` keys and `Value::Id` values to name indices, upgrades v1 `call_stack: [u32]` frames to v2 `[{"return_node": u32, "locals": []}]`, defaults missing `ended` to `false`, adds `clues: []`, and converts optional v1 `stage` (`background: 0 -> null`) and `seen` entries to name indices (synthesizing deterministic collision-free `"__v1_id_<raw>"` names when v1 raw IDs had no entry in v1's variable-only `names` table).
   - Rejects `Id(0)`, missing/duplicate v1 entries, and malformed payloads without mutating caller state.
   - Committed `crates/vn-save/tests/fixtures/run_v1_golden.sav` exercising full v1-to-v2 load migration through `SaveStore`.

4. **`SaveMeta`, Header-Only Slot Listing/Deletion & Cross-Instance Lock Registry (`crates/vn-save/src/store.rs`)**
   - Added process-wide weak cross-instance directory lock registry (`OnceLock<Mutex<BTreeMap<PathBuf, Weak<Mutex<()>>>>>`) keyed by canonical root path, pruning expired `Weak` entries on `SaveStore::open`.
   - Added `SaveMeta { slot, version, generation, source, fell_back, size_bytes }`.
   - Added `SaveStore::list_slots(&self) -> Result<Vec<SaveMeta>>` and `SaveStore::slot_meta(&self, slot: u32) -> Result<SaveMeta>` using envelope header, FNV-1a checksum, kind, and migratable-version probing (`probe_meta`) with **no full JSON deserialization**, falling back to the backup file when the primary is missing, corrupt, or older.
   - Added idempotent `SaveStore::delete_slot(&self, slot: u32) -> Result<bool>` and `SaveStore::delete_profile(&self) -> Result<bool>` without deserializing payloads.

## 3. Verification Commands & Exact Test Counts

- `cargo fmt --all -- --check` — **PASS** (0 diffs)
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo test --workspace` — **PASS** (**248 passed, 0 failed** across all 13 crates):
  - `vn-save`: **22 passed, 0 failed** (4 unit tests + 13 `acceptance_and_hostile` + 5 `phase4_v2_and_hostile`)
  - `vn-actor`: 19 passed (6 unit + 13 integration)
  - `vn-core`: 38 passed (28 unit + 10 integration)
  - `vn-gpu`: 1 passed
  - `vn-i18n`: 5 passed
  - `vn-media`: 3 passed
  - `vn-runtime`: 26 passed (9 `minigame_and_save` + 17 `runtime_suite`)
  - `vn-sim`: 22 passed (2 unit + 20 integration)
  - `vn-state`: 25 passed (13 unit + 12 integration)
  - `vn-story`: 30 passed (7 unit + 23 integration)
  - `vn-tools`: 17 passed
  - `vn-ui`: 14 passed (8 unit + 6 `phase8_hostile`)
  - `vn-world`: 26 passed (6 unit + 20 integration)
- Arabic `.rs` scan (`crates/vn-save/**/*.rs`) — **PASS** (**0** Arabic codepoints)
- Dependencies in `crates/vn-save/Cargo.toml` — **0** third-party crates (workspace crates `vn-core`, `vn-state`, `vn-story` only; no `serde`)
