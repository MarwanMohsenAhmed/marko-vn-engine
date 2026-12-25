# Neon brief — Library 3: vn-story (Marko VN Engine)

You are Neon, building one library of a visual-novel / management-simulation
engine, library by library. This brief is self-contained. First argue with
the guide: if part of it is wrong, say so in your report and implement the
corrected version, flagging every deviation. If you find a fundamental
blocker, stop and report instead of building the wrong thing.

## Context

- Done and verified: `vn-core` (32 tests) and `vn-state` (20 tests). Both
  sources are attached (`vn-core.zip`, `vn-state.zip`); unzip as siblings
  and depend by path: `vn-core = { path = "../vn-core" }`,
  `vn-state = { path = "../vn-state" }`. Do not modify them; report instead
  if you believe they must change.
- Deterministic simulation, weak Android target (API 29, 3 GB RAM), no
  event bus, dependencies downward only.
- A parallel extraction of Marko's working Rust game (by Layla) was reviewed
  before this guide was written. Adopted from her proven design:
  blocking-instruction VM, 10,000 step limit, visible-only choice indexing,
  choice effects in order before jump, labels/call/return. Deliberately
  rejected from her API, do not reintroduce: raw instruction indices in
  snapshots, VM owning variables, story depending on UI types, silent
  failure modes (condition error hiding options, all-hidden-shows-all,
  logged-not-fatal effect failures), host handlers mutating variables or
  overriding jump targets, presentation state in saves, stringly-typed
  frames.

## APIs you build on (exact)

vn-core: `Value` (Null/Bool/Int/Float(FiniteF64)/Str, strict Eq,
`Value::float()` fallible), `Id(u32)` (`from_raw` rejects 0, `raw()`,
`is_valid()`, Ord), `Interner` (intern/get/resolve/from_entries),
`Expr::parse(source,&mut Interner)`, `eval(&vars)`, `eval_bool(&vars)`,
`referenced_vars()`, `VarLookup` trait, `Error`/`Result`, `Clock`, `Rng`,
`StateHasher`.

vn-state: `GameState` (BTreeMap variables, `get/set/remove` with
`Id::INVALID` rejected, typed `get_int/get_bool/get_float/get_str`,
checked `add_int`, `clock()/clock_mut()`, `rng()/rng_mut()`,
`scene()/anchor()` as `Option<Id>` with `set_scene/set_anchor/set_position`,
`state_hash()`, implements `VarLookup`), `PersistentProfile` (seen anchors,
achievements, persistent variables, `mark_seen`, `has_seen`-style queries —
check the real signatures in the attached source), `Rollback`
(checkpoint-before-step, undo/redo, capacity 1..=64 default 10), snapshot
DTO export/import with hostile validation. Read the attached sources for
exact signatures; do not guess.

## Deliverable

Rust crate `vn-story` (edition 2021), depending only on vn-core + vn-state
by path, otherwise std-only. `#![forbid(unsafe_code)]`,
`#![warn(missing_docs)]`, documented public API, extensive tests,
`REPORT.md` (argument, deviations, exact test counts/commands, not-covered).
Return `vn-story.zip` only, no `target/`. No Arabic in code. Must pass
`cargo test`, `cargo clippy --all-targets -- -D warnings`,
`cargo fmt --check`.

## Spec

### Program (immutable content)
- Every instruction node carries a **stable authoring-time node ID**
  (`vn_core::Id`, assigned by the content compiler and stored in the pack).
  Inserting new lines with new IDs must never shift existing IDs. Internal
  vector indices are private and never appear in public API or snapshots.
- `Program::new(program_id: Id, nodes: Vec<Node>, labels: Vec<(Id, Id)>)`
  or argue a builder shape. Labels map label Id -> node Id. Jump/call/menu
  targets are authored as label Ids and resolved+validated at construction
  to node Ids. Validation errors (typed, not String): duplicate node ID,
  unresolved label, empty program, menu with zero options, duplicate label.
- `Program` exposes: `id()`, `node_count()`, `contains(node)`,
  `entry()` (first node or an explicit entry label — argue),
  `referenced_vars() -> Vec<Id>` (union over conditions/effects/sets, for
  the content validator), and a validation report for unreachable nodes
  (warning list, not an error — argue if you disagree).
- Instruction kinds (argue additions/removals):
  `Say { speaker: Id, face: Option<Id>, text: Id }` (blocking; text is an
  i18n key Id, never inline string), `Menu { text: Id, options }`
  (blocking), `Screen { screen: Id }` (blocking request cue, no UI types),
  `End` (blocking), `Jump { target }`, `JumpIf { condition: Expr, target }`,
  `Call { target }`, `Return`, `Set { name: Id, expr: Expr }`,
  `Cue(Cue)`, `Host { effect: Id, arg: Option<Expr> }`.
- `Cue` is output data only, never executed here: `Background { asset: Id }`,
  `Show { actor: Id, asset: Id, layer: i32, x: i32, y: i32 }`,
  `Hide { actor: Id }`, `HideAll`, `Audio { channel: Id, cue: Id }`.
  Argue the exact cue set; keep it presentation-agnostic and Id-based.
- `MenuOption { label: Id, condition: Option<Expr>, effects: Vec<Effect>,
  target: Option<Id> }` where target is a label Id resolved at build;
  `None` means fall through to the next node.
- `Effect`: `Set { name: Id, expr: Expr }` and
  `Host { effect: Id, arg: Option<Expr> }`. No other effects in v1.

### StoryMachine (pure over vn-state)
- Owns the `Program`, a call stack `Vec<Id>` (return node IDs), and the
  step limit (default 10,000, configurable, zero is an error).
  It does **not** own variables, clock, RNG, stage, or audio state.
- Position lives in `GameState`: `scene` = program Id, `anchor` = current
  node Id. Starting a program sets both. `None` anchor means not started.
- `advance(&mut self, state: &mut GameState, profile: &mut
  PersistentProfile, input: Input) -> Result<StepOutcome, StoryError>`
  (argue exact signature; profile may be optional if you argue seen-marking
  belongs to runtime — but decide and document).
- `Input`: `Continue` (past Say/Screen, or start), `Choose(usize)`
  (visible-option index). Wrong input for the resting frame is a typed
  error, never a panic or silent ignore.
- Semantics: run non-blocking instructions until resting on Say/Menu/
  Screen/End. Step limit exceeded is a distinct typed error. `Return` with
  empty call stack ends the program (argue vs error). Call-stack depth cap
  (guide: 256) with typed error.
- Menu visibility: evaluate each option condition against `state`;
  **evaluation error propagates** with node context. Zero visible options
  is a typed content error. `Choose(i)` out of visible range is a typed
  error. Choice effects run in order: `Set` applied to state with checked
  semantics (error propagates; document that callers checkpoint via
  `Rollback` before `advance` for step atomicity), `Host` collected as
  commands. Then jump to target or fall through. Host commands never
  override the target and never mutate state.
- `StepOutcome { frame: Frame, cues: Vec<Cue>, host_commands:
  Vec<HostCommand>, visited: Vec<Id> }` where `HostCommand { effect: Id,
  arg: Option<Value> }` with arg already evaluated, and `visited` lists
  blocking nodes rested on during this step (for history).
- `Frame { node: Id, kind: FrameKind, speaker: Option<Id>, face:
  Option<Id>, text: Option<Id>, options: Vec<FrameOption> }`,
  `FrameOption { visible_index: usize, label: Id }`. No strings, no UI
  types, plain data, `Send`.
- Seen-marking: resting on a Say/Menu node marks it in
  `PersistentProfile` (profile is monotonic, never rolled back). Document
  exactly when marking happens relative to errors.
- `StoryError`: own enum wrapping `vn_core::Error` with node context where
  relevant; implements Display + std::error::Error. No String errors.

### Snapshot DTO (vn-save serializes later; no format here)
- `StorySnapshot { program: u32, program_hash: u64, call_stack: Vec<u32> }`
  plain data; position itself is already in `GameState` anchor/scene.
- `Program` computes a deterministic content hash over its nodes and
  labels at construction (use vn-core `StateHasher`; document exactly what
  is hashed and in what order — BTreeMap order for labels, node order as
  authored, expressions via their referenced structure or source-equivalent
  canonical form, argue the choice). Expose `content_hash()`.
- Export from machine; import validates against a `Program`: program ID
  match, **content hash match** (a modified script under the same ID must
  be rejected or routed to migration explicitly, never silently loaded),
  every call-stack node exists, depth within cap. Hostile import errors,
  never panics. Roundtrip preserves behaviour: snapshot mid-call, restore
  into a fresh machine + cloned state, continue identically. Add a test:
  same program ID, one node changed, import rejected by hash mismatch.

## Out of scope — do not build

Text rendering, i18n interpolation (vn-i18n), stage/audio execution
(vn-media/ui), save file format (vn-save), Ren'Py parsing, screen UI,
history storage policy beyond returning `visited`, achievements rules,
async/threads, event bus, inline dialogue strings.

## Acceptance tests (at least)

- Demo scene equivalent: label, background cue, set coins=12, say, menu
  with conditioned buy option (coins>=5, effects coins-5 + has_ticket,
  goto ferry), work and leave options; drive Continue/Choose and assert
  frames, cues, variables, anchor IDs at each rest.
- Visible-index semantics: hidden middle option, Choose indexes visible
  only. Condition evaluation error propagates. Zero visible options error.
  Choose out of range error. Continue on Menu / Choose on Say errors.
- Effect order and host command collection; host command does not change
  the jump target. Set effect failure propagates.
- Call/return nesting, return-at-empty ends, call depth cap, step limit on
  a jump loop, JumpIf both ways.
- Snapshot roundtrip mid-call with identical continuation; hostile import
  (wrong program, unknown node, over-deep stack) errors without panic.
- Rollback integration: checkpoint via vn-state `Rollback` before a choice,
  advance, undo, assert variables + anchor restored exactly and profile
  seen-set NOT rolled back.
- Program validation: duplicate node ID, unresolved label, empty program,
  zero-option menu. `referenced_vars` completeness.
- Determinism: same program + same inputs twice → identical frames,
  outcomes, and final `state_hash()`.
