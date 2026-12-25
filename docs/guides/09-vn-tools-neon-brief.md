# Library 9 — `vn-tools` Neon Brief

You are building the headless content toolchain of a deterministic
visual-novel / management game engine in Rust: the validator, compiler,
asset-manifest packer, node-graph compiler, and playthrough runner that
the future editor and CI both call. Argue with this brief before
implementing: where a decision is wrong, say so in REPORT.md and
implement the better design. Silence means agreement.

## Context you must respect

Verified crates attached as zips — read public APIs, do not modify:
`vn-core` (Value/Id/Interner/Rng/Clock/Expr/StateHasher), `vn-state`
(GameState/PersistentProfile/Rollback/snapshots), `vn-story`
(Program/ProgramBuilder/Instruction/Effect/Cue/validation_report/
content_hash), `vn-save` (strict JSON precedent, atomic store),
`vn-actor` / `vn-world` / `vn-sim` (validated catalogs, owned/condition/
referenced vars, content hashes), `vn-runtime` (ContentBundle/Engine/
EngineCommand/EngineOutput, startup validation, host registry with
ArgKind schemas, achievements, minigame registry).

Locked architecture: a game is a data pack; the engine knows no specific
game. Content authoring friction is a bug: diagnostics carry file + line
+ column from the first scene. UI/editor are outside the current plan —
this crate is the headless layer the editor will wrap, so every result
must be structured data (diagnostics, reports, traces), never only
human prose. The CLI is a thin face over the library API; the editor
must be able to call everything the CLI can.

Engine laws: deterministic (same project bytes, same bundle hashes and
playthrough trace on Android/Windows/Linux), logical clock only, plain
`Send` data, `BTreeMap`/`Vec` only, no `Rc`/`RefCell`, edition 2021,
`#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, typed errors with
`source()` chaining, no panics on hostile project files, no silent
correction or skipped content. Dependencies: the eight engine crates,
nothing else, std only — including the JSON parser (span-tracking,
strict; `vn-save` set the precedent). If you argue a third-party parser
is worth breaking std-only for a desktop tool, argue it in REPORT.md
with license, size, span quality, and offline-build cost; default is
std-only.

## Project format v1 (design precisely, document in REPORT.md)

A project is a directory. Decide exact file layout and justify it;
minimum surface:

- `project.json` — manifest: format version, game id/title keys,
  entry label, declared external variables, required host effects with
  ArgKind schemas, asset roots and budgets, locale list + default.
- Story content: stable string node IDs (never line numbers), labels,
  instructions (say/menu/screen/effect/host/cue/jump/call/return/end)
  mapping onto `vn-story` types; speaker/text are i18n keys, never
  ready strings in the compiled bundle.
- Catalogs: actors (outfits/layers/poses/stats/defaults), world
  (locations/exits/schedules/quests/triggers), sim (currencies/items/
  shops/loot), achievements (title key, condition expression, rewards).
  Expressions are strings parsed by `vn-core::Expr`; variable names
  interned deterministically (sorted or declaration order — decide and
  pin with a test; compiled hashes must not depend on filesystem order).
- i18n tables per locale: key → string, with interpolation placeholder
  syntax documented; validation checks key parity across locales
  (missing = error or warning per locale role — decide), placeholder
  parity per key, and every referenced key exists in the default locale.
- Assets: logical asset IDs → relative paths + kind
  (background/doll-layer/audio/other), referenced from cues/catalogs.
- Node graph file(s): editor model — graph nodes with stable IDs,
  typed ports/edges, positions/comments editor-only — compiling to the
  same `vn-story` Program shape as story content. Basic node kinds
  mirror instructions (say/menu/effect/host/screen/jump/call/return/
  end); menu option edges carry label key + optional condition.
  Positions never affect compiled output or hashes.

JSON rules: strict parser with byte span → line/column for every value;
duplicate keys rejected; unknown fields rejected (typo catcher) with
the field path; depth and input-size caps documented; numbers must be
exact for i64/u64 fields (decimal strings where JSON numbers lose
precision — follow `vn-save` precedent); strings validated UTF-8 with
proper escape/surrogate handling. Every schema error is a diagnostic,
not a panic and not a silent default.

## Diagnostics (the heart of this crate)

`Diagnostic { severity, code, file, line, column, path, message }` —
stable machine-readable codes (documented list), JSON-path-style
content path (e.g. `story.nodes[3].options[1].label_key`), collect-all
where sensible: one validate run reports every broken i18n key,
variable, host effect, label, asset, and catalog issue it can find,
sorted deterministically (file, line, column, code). Errors fail
compilation; warnings (unreachable nodes/stages, unused keys/assets/
variables, missing non-default locale strings if you choose warning)
do not. Cross-checks must include at least:

- Every referenced i18n key exists; placeholder parity; unused keys.
- Every expression variable is owned (actor/world/sim), story-set,
  or declared external — reuse runtime startup validation, do not
  duplicate its logic where calling it is possible; map its issues
  back to source spans where the format allows.
- Every host effect used by story/triggers/graph is declared with a
  compatible ArgKind; declared-but-unused warned.
- Labels/nodes: duplicate IDs, dangling jump/call/menu targets,
  unreachable nodes, zero-visible-option risk where statically known.
- Catalogs build through their real builders; builder issues become
  diagnostics with spans, never stringified-and-lost.
- Assets: referenced IDs exist, files exist, paths stay inside the
  project root (traversal and symlink escape rejected), duplicate
  content detected by hash, per-kind and total byte budgets enforced
  as errors or warnings per manifest policy.
- Graph: duplicate node IDs, dangling edges, wrong port kinds,
  missing required next/option edges, cycles only through explicit
  jump/call semantics (decide precisely), unreachable graph nodes.

## Compiler output

`compile_project(dir) -> Result<CompiledProject, Diagnostics>` where
CompiledProject carries the `Interner`, `ContentBundle` parts needed to
construct `vn-runtime::Engine` (program + catalogs + achievements +
external vars + required effects; host/minigame handler registration
stays engine-side code, tools only validate declarations), i18n tables,
asset manifest, and a deterministic `BundleReport`: per-part content
hashes (reuse catalog/program hashes), counts (nodes, actors, locations,
quests, items, keys per locale, assets, bytes), and one overall bundle
hash invariant to file enumeration order and JSON whitespace/key order
where semantics are unchanged. Compiling twice yields identical report
bytes. No binary bundle format in v1 unless you argue one is required
for the integration proof; the report + manifest are the artifacts.

## Asset packer (manifest v1)

`pack_assets` produces a deterministic manifest: logical ID, relative
path, kind, byte size, content hash (document algorithm; FNV-1a64 via
existing hasher is acceptable for accidental-corruption detection,
never presented as security), sorted by logical ID. Duplicate-content
groups reported. No compression, no delta/OTA, no texture transcoding
in v1 — those are media/platform phases. Writing the manifest is
atomic (temp + rename) like `vn-save`.

## Headless playthrough runner

A playthrough script (JSON) lists seed + ordered steps: engine commands
(continue/choose/travel/buy/sell/transact/grant/roll_loot/restock/
advance_quest/set_outfit/set_pose/open_screen/close_screen/undo/redo/
new_game; save/load against a temp store if you support it — decide)
with optional per-step expectations (mode, frame kind/node, event kinds
present, exact state hash). Runner constructs a real `Engine` from the
compiled project with built-in host handlers registered from the
manifest declarations where they map to `vn-runtime` built-ins
(custom effects = diagnostic unless a test-registration API supplies
handlers), executes deterministically, and returns a structured trace:
step index, command, output mode/frame summary, event kinds, state
hash. First expectation mismatch stops with a diagnostic naming step,
expected, actual. Same project + script + seed = identical trace bytes.

## CLI

Binary `vn-tools` with subcommands `validate`, `compile`, `pack`,
`play`, each taking a project directory (and script/output paths where
relevant), `--json` for machine-readable diagnostics/reports/traces,
human output otherwise. Exit codes documented: 0 success (warnings
allowed), 1 validation/expectation failure, 2 usage/IO error. No
interactive prompts, no network, no writing outside explicit output
paths. Argument parsing hand-rolled std-only with tests.

## Acceptance tests (minimum)

- Fixture project built in temp dirs by tests (no binary fixtures):
  two scenes, menu branch changing a variable, actor with outfit/pose,
  location + exit + schedule, quest, shop transaction, loot, trigger,
  achievement, Arabic + English i18n with placeholders, assets on disk.
- Broken i18n key, broken variable name, unknown host effect, dangling
  label, duplicate node ID, missing asset, path traversal: each yields
  a diagnostic with correct file/line/column and stable code; one run
  collects several at once.
- Compile determinism: shuffled JSON key order / whitespace / file
  creation order → identical bundle hash and report bytes; graph and
  equivalent story content compile to equal program hash (positions
  ignored).
- Playthrough: scripted session across story/host/trigger/quest/trade/
  travel/achievement with pinned state-hash trace; mismatch diagnostic;
  replay identical.
- Hostile inputs: duplicate JSON keys, unknown fields, depth/size caps,
  invalid escapes/lone surrogates, i64/u64 precision edges, symlink
  escape, asset budget breach — typed diagnostics, no panics.
- CLI: exit codes and `--json` shape for success, validation failure,
  usage error.
- Bar: `cargo test`, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check` clean inside the crate; workspace stays green.

## Out of scope

Editor/UI of any kind, Ren'Py importer (later, narrow), binary bundle
format/compression/delta/OTA, texture/audio transcoding, i18n runtime
resolution/shaping (vn-i18n/media phases), platform packaging/export,
hot reload daemon (library API must not preclude it), custom host
handler code loading, network anything.

## Deliverable

Zip of `vn-tools/` crate (library + binary + tests + REPORT.md at crate
root), no `target/`, no `Cargo.lock`. REPORT.md documents: format
layout and versioning, interning order, diagnostic code list, severity
policy, bundle-hash construction, packer hash algorithm, playthrough
script format, CLI exit codes, every deviation argued, caps, and what
is not covered.
