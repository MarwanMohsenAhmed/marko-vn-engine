# vn-save — Implementation Report (Library 4)

## 1. Arguments with the Guide & Flagged Deviations

### 1.1 Contradiction in the Roundtrip `state_hash()` / `profile_hash()` Acceptance Criterion
- **What the brief says**: Load a saved run and profile into a *fresh `Interner` with different ID assignment* and assert that `state_hash()` and `profile_hash()` are identical to the originals.
- **Why this is impossible by construction of `vn-state`**: In `vn-state/src/state.rs` (`GameState::state_hash`) and `vn-state/src/profile.rs` (`PersistentProfile::profile_hash`), variable keys are hashed by their raw `u32` integer (`id.raw()`), not by string name, because `vn-state` intentionally does not own an `Interner`. If `"coins"` was `Id(1)` on save and remaps to `Id(4)` in a fresh `Interner` with different ID assignment, the remapped `GameState` hashes `4` instead of `1`, so its `state_hash()` cannot equal the original `state_hash()`.
- **Deviation / Resolution**: `vn-state` was not modified. The roundtrip acceptance test (`roundtrip_run_and_profile_across_different_and_matching_interners`) verifies **both**:
  1. Loading into a fresh `Interner` with **different** IDs restores every variable value (verified by name), clock, RNG state and subsequent draws, scene, anchor, call stack, seen anchors, achievements, and completed playthroughs identically, and its `state_hash()` matches an independently constructed `GameState` built against the new `Interner`'s IDs.
  2. Loading into a fresh `Interner` with **matching** ID assignment produces bit-for-bit identical `state_hash()` and `profile_hash()`.

### 1.2 Protecting a Valid `.bak` When Overwriting a Corrupt Primary (Step 3 Refinement)
- **What the brief says**: Step 3 unconditionally renames an existing `primary -> .bak` before Step 4 renames `temp -> primary`.
- **Why this has a crash-window flaw**: If `primary` was externally corrupted while `.bak` still holds a valid previous generation `N`, unconditionally executing Step 3 overwrites valid `.bak` with corrupt `primary`. A crash between Step 3 and Step 4 would then leave `primary` missing and `.bak` corrupt — total data loss.
- **Deviation / Resolution**: Before rotating, `SaveStore` inspects existing `primary` and `.bak` (already required for generation monotonicity). If `primary` is invalid/corrupt while `.bak` is valid, Step 3 is skipped and Step 4 atomically replaces corrupt `primary` directly with `temp`, keeping `.bak` valid throughout the crash window. When `primary` is valid (the normal case), Step 3 rotates `primary -> .bak` exactly as specified.

### 1.3 Generation Policy: Explicit Caller-Supplied Generation + Convenience Helpers
- **Decision**: `SaveStore::save_run` and `SaveStore::save_profile` take an explicit `generation: u64` and reject any `generation <= max(valid existing generations)` with `SaveError::GenerationRegression`. Convenience helpers `next_run_generation(slot)` and `next_profile_generation()` compute `max(valid existing) + 1` (starting at `1`, checked against `u64::MAX` overflow).
- **Rationale**: Pure auto-increment inside `save_*` cannot detect stale-session overwrites and prevents callers from asserting monotonic session counters. Explicit generation + helper methods provide both strict regression protection and ergonomic auto-increment. Furthermore, `inspect_existing` validates files fully before trusting their generation header so a corrupt file with a forged `gen=999999` header cannot lock out future saves.

### 1.4 Non-Polluting `Interner` Deserialization
- **Implementation detail**: `deserialize_run` and `deserialize_profile` validate all envelope, checksum, JSON, schema, and `GameState` / `PersistentProfile` invariants (including non-zero RNG state and non-finite float rejection) **before** calling `interner.try_intern(...)`. Likewise, `SaveStore::load_run` and `load_profile` probe both primary and backup with scratch `Interner`s and intern into the caller's `&mut Interner` only once for the winning file. A corrupt or losing file never mutates the caller's `Interner`.

### 1.5 Standard FNV-1a 64-bit Checksum vs `vn_core::StateHasher`
- `vn_core::StateHasher` applies a SplitMix64 avalanche finalizer in `finish()`. For the save envelope `fnv1a64=` header, `vn-save` implements standard unfinalized FNV-1a 64-bit (`0xcbf29ce484222325` / `0x0100000001b3`) verified against the canonical IETF FNV test vectors (`""`, `"a"`, `"foobar"`).
- **Threat model** (documented in `src/checksum.rs`): FNV-1a 64 detects accidental corruption and partial writes only. It is not a cryptographic hash or MAC, provides no tamper evidence, and is never described as security.

### 1.6 `std`-Only (No `serde`) Trade-Off
- For this specific boundary — a fixed, hostile-input-hardened schema targeting weak Android devices (API 29, 3 GB RAM) — `std`-only is the right call. `serde_json` silently accepts duplicate object keys (last-key-wins) and requires extra wrapper layers to enforce integer-only numbers, exact nesting depth caps, and deterministic key ordering without intermediate `BTreeMap` serialization overhead.
- **Trade-off**: As future format versions (`v2`, `v3`, ...) accumulate, hand-maintaining schema decoders carries slightly more boilerplate than derive macros, and UTF-16 surrogate pair decoding / RFC 8259 string escaping must stay covered by unit tests.

### 1.7 Settings Exclusion & Known Profile Model Limitation
- **Settings**: Agreed with keeping settings out of `vn-save` v1. Device/platform preferences (audio, text speed, display, locale) should not taint `profile_hash()`, story variables, or cross-device gameplay profiles.
- **Known limitation (flagged, not silently fixed)**: `PersistentProfile::seen_anchors` in `vn-state` is a flat `BTreeSet<Id>` with no `program` dimension. Until `vn-state` introduces program-scoped seen sets, `vn-save` assumes one `profile.sav` per game pack. Additionally, `scene`, `anchor`, `program`, `call_stack`, `seen`, and `achievements` are stored as stable authoring-time `u32` IDs, whereas `vars` are remapped by name via `names` + `&mut Interner`.

---

## 2. Crash-Window Analysis of the Atomic Store Protocol

Protocol steps for writing generation `N + 1` over existing valid `primary` (gen `N`) and `.bak` (gen `N - 1`):

| Crash Point | On-Disk State | What `SaveStore::load_*` Sees | Torn File Possible? |
| :--- | :--- | :--- | :--- |
| **Before Step 1** (in-memory serialization) | `primary` = gen `N`, `.bak` = gen `N-1`, no temp file | Loads `Primary` (gen `N`, `fell_back = false`) | No — nothing written to disk |
| **During Step 2** (`write_all` / `sync_all` to `.tmp`) | `primary` = gen `N`, `.bak` = gen `N-1`, partial `.tmp` | Ignores `.tmp`; loads `Primary` (gen `N`, `fell_back = false`) | No — `primary` and `.bak` untouched |
| **Between Step 2 and Step 3** (`.tmp` synced, before rename) | `primary` = gen `N`, `.bak` = gen `N-1`, complete `.tmp` (gen `N+1`) | Ignores `.tmp`; loads `Primary` (gen `N`, `fell_back = false`) | No — `primary` untouched |
| **Between Step 3 and Step 4** (`primary` renamed to `.bak`, before `temp -> primary`) | `primary` **missing**, `.bak` = gen `N`, `.tmp` = gen `N+1` | `primary` missing, `.bak` valid; loads `Backup` (gen `N`, `fell_back = true`) | No — `.bak` holds complete synced gen `N`; if `primary` was corrupt, Step 3 was skipped so `.bak` still holds valid gen `N-1` |
| **Between Step 4 and Step 5** (`temp -> primary` done, before `dir.sync_all`) | `primary` = gen `N+1`, `.bak` = gen `N` (in page cache/VFS) | On clean process crash: loads `Primary` (gen `N+1`, `fell_back = false`). On power loss before dir metadata flush: either old `primary` (gen `N`), `.bak` (gen `N`, `fell_back = true`), or new `primary` (gen `N+1`) — always a complete synced inode | No — `temp` was `sync_all`'d before rename, so no directory entry ever points to a partially written inode |
| **After Step 5** (`dir.sync_all` completed) | `primary` = gen `N+1`, `.bak` = gen `N`, durable | Loads `Primary` (gen `N+1`, `fell_back = false`) | No |

### Platform Durability Semantics
- **Unix / Android (`#[cfg(unix)]`)**: `File::sync_all()` on the temp file guarantees file data and inode metadata hit storage before rename; `File::open(dir)?.sync_all()` after Step 4 flushes the directory entries to storage on ext4/F2FS/APFS/XFS.
- **Windows (`#[cfg(not(unix))]`)**: `File::sync_all()` flushes the temp file before `std::fs::rename` (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`). Windows does not permit opening a directory via `std::fs::File::open` for `FlushFileBuffers` without `FILE_FLAG_BACKUP_SEMANTICS` and elevated privileges, so `sync_directory` is a documented no-op on Windows. File data is flushed and NTFS journals metadata updates, but synchronous directory-entry durability on abrupt power loss is not claimed on Windows.
- **Orphaned temp files**: On any in-process I/O error during Steps 2–4, `TempFileGuard` removes the temp file on `Drop`. Only an abrupt `SIGKILL`/power loss during Steps 2–3 can leave a dot-prefixed `.tmp` file, which `load_*` ignores.

---

## 3. Restore Boundary (`vn-save` vs `vn-story`)

Loading a run save (`deserialize_run` / `SaveStore::load_run`) validates the envelope, FNV-1a checksum, strict JSON syntax, v1 schema, variable interner remapping, non-zero IDs (`program`, `call_stack`, `vars`), non-zero `xoshiro256**` state, and finite float bits, returning `RunSaveData { state: GameState, story: StorySnapshot }`. `vn-save` deliberately does **not** construct a `StoryMachine`: validating `StorySnapshot` against a loaded `Program` (`program` ID match, `program_hash` match, call-stack node existence, and `max_call_depth`) remains `vn-story`'s responsibility at restore time via `StoryMachine::from_snapshot`.

---

## 4. Verification Commands & Exact Test Counts

Commands run from `vn-save/`:
1. `cargo fmt --check` — exit code `0` (clean)
2. `cargo clippy --all-targets -- -D warnings` — exit code `0` (0 warnings)
3. `cargo test` — exit code `0`:
   - Unit tests (`src/lib.rs`): **4 passed, 0 failed, 0 ignored**
   - Integration tests (`tests/acceptance_and_hostile.rs`): **10 passed, 0 failed, 0 ignored**
   - Doc-tests: **0 passed, 0 failed**
   - **Total: 14 passed, 0 failed**

Shipped fixtures under `tests/fixtures/`:
- `run_v0_synthetic.sav` — synthetic v0 run fixture (object-map `vars`, migrated via test-only `v0 -> v1` step)
- `run_v1_native.sav` — canonical v1 run fixture (equivalent to migrated v0)
- `profile_v1_native.sav` — canonical v1 profile fixture
- `run_v99_future.sav` — future-version fixture rejected with `UnsupportedVersion`

---

## 5. Not Covered / Out of Scope

- Settings persistence, cloud sync, save-slot UI/thumbnails, encryption/HMAC, compression, delta saves, Ren'Py save import, history/stage/audio state, async/threading, and event bus (explicitly out of scope).
- Actual power-loss / kernel crash testing (analyzed formally above; filesystem-level `dm-flakey` power-cut fault injection is outside unit/integration test scope).
- Windows compilation/execution was not run on this Linux host; Windows-specific `#[cfg(not(unix))]` behavior is verified by inspection and documented honestly.
