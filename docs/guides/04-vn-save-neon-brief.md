# Neon brief — Library 4: vn-save (Marko VN Engine)

You are Neon, building one library of a visual-novel / management-simulation
engine, library by library. This brief is self-contained. First argue with
the guide: if part of it is wrong, say so in your report and implement the
corrected version, flagging every deviation. If you find a fundamental
blocker, stop and report instead of building the wrong thing.

## Context

- Done and verified: `vn-core` (32 tests), `vn-state` (20), `vn-story` (20);
  workspace 72/72. All three sources attached as zips; unzip as siblings,
  depend by path (`../vn-core`, `../vn-state`, `../vn-story`). Do not modify
  them; report instead if you believe they must change. Read their real
  signatures from source, especially `GameStateSnapshot`,
  `PersistentProfileSnapshot` (vn-state `snapshot.rs`) and `StorySnapshot
  { program: u32, program_hash: u64, call_stack: Vec<u32> }` (vn-story).
- Deterministic simulation, weak Android target (API 29, 3 GB RAM),
  dependencies downward only, no event bus.
- A parallel extraction of Marko's working game was reviewed before this
  guide. Adopted from her save design: atomic write + backup + checksum
  envelope, typed variable tags, profile/run separation. Deliberately
  rejected: tolerant JSON parsing, no migration framework, rename without
  directory fsync, silent backup fallback, presentation state in saves,
  settings polluting story variables, save coupled to VM internals,
  String errors. Do not reintroduce any of these.

## Deliverable

Rust crate `vn-save` (edition 2021), depending only on vn-core + vn-state +
vn-story by path, otherwise **std-only — no serde**. The JSON reader/writer
is hand-rolled for exactly this schema: deterministic output, hostile-input
safe, zero dependencies on a weak device. If you believe std-only is wrong
here, argue it in the report but still deliver std-only.
`#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, documented public API,
extensive tests, `REPORT.md` (argument, deviations, exact test counts and
commands, not-covered, crash-window analysis). Return `vn-save.zip` only,
no `target/`. No Arabic in code. Must pass `cargo test`,
`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.

## Format spec

### Envelope
A save file is UTF-8 text: one header line, then the JSON payload.
Header: `marko-vn-save v1 run gen=<u64> fnv1a64=<16 hex digits>` where kind
is `run` or `profile`, and the checksum is FNV-1a 64 over the exact payload
bytes after the header newline. Generation is duplicated inside the payload
and header/payload generations must match. Threat model, documented in
code: FNV covers accidental corruption and partial writes only; it is not
tamper evidence and must never be described as security.

### Payload (run)
Fixed field order, deterministic bytes, no insignificant whitespace variance:
- `version: 1`, `kind: "run"`, `generation` (decimal string),
  `program: <u32>`, `program_hash` (decimal string),
  `call_stack: [<u32>...]`,
  `scene: <u32, 0=none>`, `anchor: <u32, 0=none>`,
  `clock_minutes` (decimal string),
  `rng: "xoshiro256ss-v1"`, `rng_state: [<4 decimal strings>]`,
  `names: [[<raw_id>, "<name>"], ...]` sorted by raw_id,
  `vars: [[<raw_id>, <typed value>], ...]` sorted by raw_id.
- `names` carries the Interner entries for every variable ID in `vars`
  (IDs are meaningless across content versions without names). On load,
  names are interned into a caller-supplied `&mut Interner` and variable
  IDs remapped through it; a name that interns to a different raw ID than
  stored is fine and expected. Duplicate names, duplicate raw IDs, ID 0,
  or a var ID missing from `names` are typed errors.
- Typed value encoding: `{"t":"null"}`, `{"t":"bool","v":true}`,
  `{"t":"int","v":"<i64 decimal string>"}`,
  `{"t":"float","v":"<u64 bit pattern decimal string>"}` (exact bits, so
  no decimal-repr drift; non-finite bit patterns are rejected on load
  because vn-core `FiniteF64` cannot represent them),
  `{"t":"str","v":"..."}`.
- All u64/i64 quantities are decimal strings, never JSON numbers (generic
  parsers lose integer precision above 2^53). u32 IDs may be JSON numbers.

### Payload (profile)
Same envelope with kind `profile`: `version`, `kind`, `generation`,
`seen: [<u32>...]` sorted, `achievements: [<u32>...]` sorted,
`names` + `vars` as above, `completed_playthroughs: <u32>`.
Known model limitation to flag in your report, not silently fix: profile
seen-anchors are a flat ID set with no program dimension, so one profile
per game pack is assumed until `vn-state` grows program-scoped seen sets.
Settings are **not** in vn-save v1 (typed settings belong to
profile/platform, decided in review); argue if you disagree.

### Strict JSON reader
Hand-rolled, schema-driven. Reject with typed errors (byte offset where
sensible): duplicate object keys, unknown fields, missing fields, wrong
types, trailing data, unescaped control characters, invalid escapes,
lone surrogates, nesting deeper than 64, input larger than 16 MiB,
non-integer numbers anywhere in the schema, integer overflow. Unknown
fields are rejected, full stop — forward compatibility goes through the
version/migration path, not tolerance.

### Versioning and migrations
- Header version dispatch: current = 1. A future version is a typed
  `UnsupportedVersion` error, never a tolerant guess.
- Migration framework: pure functions transforming a parsed payload value
  version by version, chained v(n) -> v(n+1) -> current, each step total
  and separately testable. Prove the chain with a synthetic v0 fixture
  defined **in tests only** (e.g. v0 vars as an object map instead of
  pairs) migrating to v1 and loading identically to a native v1 save.
  Ship the fixture file(s) under `tests/fixtures/` so future versions add
  theirs beside it; every historical version must keep a fixture that
  still loads.
- RNG algorithm is tagged (`xoshiro256ss-v1`); an unknown tag is a typed
  error. This is where a legacy LCG state would enter later as an explicit
  migration, never as silent reinterpretation.

### Atomic store
`SaveStore` over a directory (argue exact API): slots addressed by `u32`,
files `slot-<n>.sav` and `slot-<n>.sav.bak`, profile as `profile.sav`
(+`.bak`). Save protocol:
1. Serialize fully in memory first; never stream partial JSON to disk.
2. Write to a temp file **in the same directory** (unique name), write all
   bytes, `sync_all` the file.
3. If a primary exists, rename primary -> `.bak` (replacing old backup).
4. Rename temp -> primary.
5. Sync the directory where the platform supports it: on Unix/Android
   open the directory and `sync_all`; on Windows document the exact
   semantics you can and cannot guarantee (no fake claims). Use `cfg`
   cleanly; the crate must still compile and test on Linux here.
Analyse every crash window between steps in REPORT.md: after each step,
what does load see, and why is it never a torn file?
Generation: caller supplies a monotonic generation, or the store derives
`max(existing generations)+1` — argue and pick one; either way a save with
generation <= the newest valid existing generation for that slot is a
typed error, never a silent overwrite of newer progress.

### Load protocol
Read primary and backup if present; validate each fully (envelope,
checksum, strict parse, migration, DTO validation through vn-state/
vn-story import paths). Choose the **newest valid** by generation and
report which source won and whether fallback happened (`LoadOutcome {
data, source: Primary|Backup, generation, fell_back: bool }` or argue
shape). Both corrupt/missing are distinct typed errors; a corrupt primary
with valid backup loads the backup **and says so** — silent resurrection
of older state is forbidden. Loading a run does not itself construct a
`StoryMachine`; it returns validated `GameState` + `StorySnapshot` (plus
remapped IDs) for the runtime to pair, and story import validation
(program ID + content hash) remains vn-story's job at restore time —
state this boundary in docs.

### Errors
Own `SaveError` enum, structured variants (io with path context, checksum
mismatch, unsupported version/kind, parse error with offset, schema error,
generation regression, both-slots-corrupt, not found), `Display` +
`std::error::Error` with `source()` where wrapping. No String errors.

## Out of scope — do not build

Settings persistence, cloud sync, save-slot UI/metadata thumbnails,
encryption/HMAC, compression, delta saves, Ren'Py save import, history/
stage/audio state in saves, async/threading, event bus.

## Acceptance tests (at least)

- Roundtrip run + profile: build state via vn-state/vn-story demo flow
  (coins/ticket style), save, load into a **fresh Interner with different
  ID assignment**, assert variables/clock/RNG/scene/anchor/call stack and
  final `state_hash()` identical; profile seen/achievements/vars/playthroughs
  identical and `profile_hash()` identical.
- Determinism: same input serialized twice is byte-identical; field order
  and sorting stable regardless of insertion order.
- Float exactness: values incl. 0.1, -0.0-normalized, very large/small
  finite roundtrip bit-exact; NaN/Inf bit patterns in a hand-crafted
  payload rejected.
- Hostile inputs, each a typed error, never panic: bad magic, wrong kind,
  header/payload generation mismatch, checksum mismatch, truncated payload,
  trailing garbage, duplicate keys, unknown field, missing field, depth
  bomb, oversized input, duplicate var IDs/names, var without name, ID 0,
  all-zero RNG state, unknown RNG tag, future version, lone surrogate,
  integer overflow strings.
- Migration: synthetic v0 fixture loads through the chain and equals the
  equivalent native v1 save; future-version fixture rejected.
- Store: save/load slot, generation increments and regression rejected,
  corrupt primary falls back to backup with `fell_back` reported, both
  corrupt is its own error, missing slot is not-found (distinct from
  corrupt), backup holds the previous generation after two saves, temp
  files never left behind on success or simulated failure paths you can
  test portably.
- Unicode: Arabic + emoji + escapes in string values and names roundtrip
  exactly.
