# `vn-story` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic, pure visual-novel story virtual machine for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-story/src/lib.rs` | `vn-story` — Deterministic, pure visual-novel story virtual machine for the Marko VN Engine. |
| `error` | `crates/vn-story/src/error.rs` | Strongly typed validation and execution errors for `vn-story`. |
| `machine` | `crates/vn-story/src/machine.rs` | Pure blocking-instruction [`StoryMachine`] operating over [`vn_state::GameState`] and [`vn_state::PersistentProfile`]. |
| `program` | `crates/vn-story/src/program.rs` | Immutable, validated story [`Program`] content, instructions, cues, and canonical hashing. |
| `snapshot` | `crates/vn-story/src/snapshot.rs` | Plain-data [`StorySnapshot`] and [`CallFrame`] DTOs for downstream persistence (`vn-save`). |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const DEFAULT_STEP_LIMIT: usize = 10_000` | `machine` | Default maximum number of instructions executed in a single [`StoryMachine::advance`] call. |
| `pub const DEFAULT_MAX_CALL_DEPTH: usize = 256` | `machine` | Default maximum call-stack nesting depth. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `enum` | `ProgramError` | `error` | Validation error returned when constructing a [`crate::Program`]. |
| `enum` | `StoryError` | `error` | Runtime execution and snapshot-import error for [`crate::StoryMachine`]. |
| `enum` | `Input` | `machine` | Player or runtime input passed to [`StoryMachine::advance`]. |
| `enum` | `FrameKind` | `machine` | Kind of blocking [`Frame`] returned by [`StoryMachine::advance`]. |
| `struct` | `FrameOption` | `machine` | A visible option exposed on a [`FrameKind::Menu`] frame. |
| `struct` | `Frame` | `machine` | Presentation-agnostic, plain-data resting frame produced by [`StoryMachine::advance`]. |
| `struct` | `HostCommand` | `machine` | Host command emitted by [`crate::Instruction::Host`] or [`Effect::Host`]. |
| `struct` | `StepOutcome` | `machine` | Complete output of a single [`StoryMachine::advance`] step. |
| `struct` | `StoryMachine` | `machine` | Pure, deterministic blocking-instruction virtual machine over a [`Program`]. |
| `struct` | `LabelDef` | `program` | Authored label definition mapping a label [`Id`] to a target node [`Id`] with optional formal parameter [`Id`]s for parameterized subroutine calls. |
| `enum` | `Cue` | `program` | Presentation-agnostic output cue emitted by a [`Program`]. |
| `enum` | `Effect` | `program` | Side effect executed in authored order when a [`MenuOption`] is chosen. |
| `struct` | `MenuOption` | `program` | An authored choice inside [`Instruction::Menu`]. |
| `struct` | `SwitchCase` | `program` | A single match arm inside [`Instruction::Switch`]. |
| `enum` | `Instruction` | `program` | Authored instruction payload for a [`Node`]. |
| `struct` | `Node` | `program` | A single instruction node carrying a stable authoring-time [`Id`]. |
| `struct` | `ValidationReport` | `program` | Static validation warnings for a constructed [`Program`]. |
| `struct` | `Program` | `program` | Immutable, validated story program compiled from authored [`Node`]s and [`LabelDef`]s. |
| `struct` | `ProgramBuilder` | `program` | Ergonomic builder for constructing a validated [`Program`]. |
| `struct` | `CallFrame` | `snapshot` | Plain-data export/import DTO for a single active subroutine call frame. |
| `struct` | `StorySnapshot` | `snapshot` | Plain-data export/import DTO for [`StoryMachine`]. |

## Type Methods

### `CallFrame`

- `pub const fn return_only(return_node: u32) -> Self` — Creates a plain-data [`CallFrame`] with only a return node ID, empty locals, and no saved stage.
- `pub const fn new( return_node: Option<u32>, locals: Vec<(u32, Value)>, saved_stage: Option<StageStateSnapshot>, ) -> Self` — Creates a plain-data [`CallFrame`] with explicit return node, locals, and saved stage.

### `LabelDef`

- `pub const fn new(label: Id, target: Id) -> Self` — Creates a parameterless [`LabelDef`] mapping `label -> target`.
- `pub const fn with_params(label: Id, target: Id, params: Vec<Id>) -> Self` — Creates a parameterized [`LabelDef`] mapping `label -> target` with formal `params`.

### `Node`

- `pub const fn new(id: Id, instruction: Instruction) -> Self` — Creates a new [`Node`] with the given stable `id` and `instruction`.

### `Program`

- `pub fn new( program_id: Id, nodes: Vec<Node>, labels: Vec<(Id, Id)>, ) -> Result<Self, ProgramError>` — Validates and constructs a [`Program`] with parameterless `(label, node)` pairs whose entry point is the first authored node.
- `pub fn with_entry( program_id: Id, nodes: Vec<Node>, labels: Vec<(Id, Id)>, entry_label: Id, ) -> Result<Self, ProgramError>` — Validates and constructs a [`Program`] with parameterless `(label, node)` pairs starting at an explicit `entry_label`.
- `pub fn new_with_labels( program_id: Id, nodes: Vec<Node>, labels: Vec<LabelDef>, ) -> Result<Self, ProgramError>` — Validates and constructs a [`Program`] with full [`LabelDef`] definitions (including formal parameters) whose entry point is the first authored node.
- `pub fn with_entry_labels( program_id: Id, nodes: Vec<Node>, labels: Vec<LabelDef>, entry_label: Id, ) -> Result<Self, ProgramError>` — Validates and constructs a [`Program`] with full [`LabelDef`] definitions starting at an explicit `entry_label` (which must have zero formal parameters).
- `pub const fn id(&self) -> Id` — Returns this program's stable identifier.
- `pub const fn entry(&self) -> Id` — Returns the resolved entry node [`Id`] where execution begins.
- `pub fn node_count(&self) -> usize` — Returns the total number of instruction nodes in this program.
- `pub fn contains(&self, node: Id) -> bool` — Returns `true` if `node` exists in this program.
- `pub fn label_target(&self, label: Id) -> Option<Id>` — Looks up the target node [`Id`] for an authored label [`Id`].
- `pub fn label_params(&self, label: Id) -> Option<&[Id]>` — Looks up the formal parameter slice for an authored label [`Id`].
- `pub fn label_def(&self, label: Id) -> Option<&LabelDef>` — Looks up the full [`LabelDef`] for an authored label [`Id`].
- `pub const fn content_hash(&self) -> u64` — Returns the deterministic 64-bit content hash computed at construction.
- `pub fn written_vars(&self) -> Vec<Id>` — Returns every distinct global variable [`Id`] written by this program (`Set` and `AddVar` instructions and menu effects), sorted in ascending [`Id`] order.
- `pub fn read_vars(&self) -> Vec<Id>` — Returns every distinct variable [`Id`] read by expressions or `AddVar` instructions/effects anywhere in this program, sorted in ascending [`Id`] order.
- `pub fn local_vars(&self) -> Vec<Id>` — Returns every distinct frame-local variable [`Id`] bound anywhere in this program ([`Instruction::Let`] targets and [`LabelDef::params`] formal parameters), sorted in ascending [`Id`] order.
- `pub fn referenced_vars(&self) -> Vec<Id>` — Returns every distinct variable [`Id`] read or written anywhere in this program (the sorted union of [`Program::written_vars`] and [`Program::read_vars`]).
- `pub fn validation_report(&self) -> ValidationReport` — Computes a static reachability [`ValidationReport`] listing nodes not reachable from [`Program::entry`] (warning list, not a construction error).

### `ProgramBuilder`

- `pub fn new(program_id: Id) -> Self` — Starts building a new program with the given `program_id`.
- `pub fn entry_label(mut self, label: Id) -> Self` — Sets an explicit entry label instead of defaulting to the first node.
- `pub fn label(mut self, label: Id, node: Id) -> Self` — Registers a parameterless label mapping `label -> node`.
- `pub fn label_with_params(mut self, label: Id, node: Id, params: Vec<Id>) -> Self` — Registers a parameterized label mapping `label -> node` with formal `params`.
- `pub fn label_def(mut self, def: LabelDef) -> Self` — Registers an authored [`LabelDef`].
- `pub fn node(mut self, id: Id, instruction: Instruction) -> Self` — Appends an authored node with stable `id` and `instruction`.
- `pub fn build(self) -> Result<Program, ProgramError>` — Validates and builds the immutable [`Program`].

### `StoryMachine`

- `pub fn new(program: Program) -> Self` — Creates a new [`StoryMachine`] with [`DEFAULT_STEP_LIMIT`] (`10_000`) and [`DEFAULT_MAX_CALL_DEPTH`] (`256`).
- `pub fn with_step_limit(program: Program, step_limit: usize) -> Result<Self, StoryError>` — Creates a new [`StoryMachine`] with a custom non-zero `step_limit` and [`DEFAULT_MAX_CALL_DEPTH`].
- `pub fn with_limits( program: Program, step_limit: usize, max_call_depth: usize, ) -> Result<Self, StoryError>` — Creates a new [`StoryMachine`] with explicit non-zero `step_limit` and `max_call_depth`.
- `pub fn from_snapshot(program: Program, snapshot: &StorySnapshot) -> Result<Self, StoryError>` — Reconstructs a [`StoryMachine`] from a [`Program`] and [`StorySnapshot`] using strict validation (including exact [`Program::content_hash`] match) and default execution limits.
- `pub fn from_snapshot_with_limits( program: Program, snapshot: &StorySnapshot, step_limit: usize, max_call_depth: usize, ) -> Result<Self, StoryError>` — Reconstructs a [`StoryMachine`] from a [`Program`] and [`StorySnapshot`] using strict validation and explicit non-zero execution limits.
- `pub fn from_snapshot_compatible( program: Program, snapshot: &StorySnapshot, ) -> Result<Self, StoryError>` — Reconstructs a [`StoryMachine`] from a patched [`Program`] and [`StorySnapshot`] using patch-tolerant validation ([`StorySnapshot::validate_compatible`]) and default execution limits.
- `pub fn from_snapshot_compatible_with_limits( program: Program, snapshot: &StorySnapshot, step_limit: usize, max_call_depth: usize, ) -> Result<Self, StoryError>` — Reconstructs a [`StoryMachine`] from a patched [`Program`] and [`StorySnapshot`] using patch-tolerant validation and explicit non-zero execution limits.
- `pub fn to_snapshot(&self) -> StorySnapshot` — Exports the machine's program identity, content hash, call stack (including frame-scoped locals and saved stages), and ended flag into a [`StorySnapshot`].
- `pub fn restore_snapshot(&mut self, snapshot: &StorySnapshot) -> Result<(), StoryError>` — Strictly validates `snapshot` against the loaded [`Program`] and replaces this machine's call stack and ended flag in place.
- `pub fn restore_snapshot_compatible( &mut self, snapshot: &StorySnapshot, ) -> Result<(), StoryError>` — Patch-tolerantly validates `snapshot` against the loaded [`Program`] and replaces this machine's call stack and ended flag in place.
- `pub const fn program(&self) -> &Program` — Returns a shared reference to the loaded [`Program`].
- `pub const fn step_limit(&self) -> usize` — Returns the configured per-step instruction limit.
- `pub fn set_step_limit(&mut self, step_limit: usize) -> Result<(), StoryError>` — Updates the per-step instruction limit (must be non-zero).
- `pub const fn max_call_depth(&self) -> usize` — Returns the configured maximum call-stack depth.
- `pub fn set_max_call_depth(&mut self, max_call_depth: usize) -> Result<(), StoryError>` — Updates the maximum call-stack depth (must be non-zero).
- `pub fn call_depth(&self) -> usize` — Returns the current call-stack nesting depth.
- `pub fn call_stack(&self) -> Vec<CallFrame>` — Returns the current call stack as plain-data [`CallFrame`] DTOs (bottom to top).
- `pub fn current_locals(&self) -> Option<&BTreeMap<Id, Value>>` — Returns the active (top) call frame's local variable map, or `None` at top-level.
- `pub const fn is_ended(&self) -> bool` — Returns `true` if the program has terminated (explicitly or via implicit fall-off).
- `pub fn rendered_menu_snapshot(&self) -> Option<(Id, Vec<usize>)>` — Returns a clone of the cached rendered-menu visible-option snapshot, if resting on a menu.
- `pub fn restore_rendered_menu(&mut self, snapshot: Option<(Id, Vec<usize>)>)` — Restores a previously captured rendered-menu snapshot (used by runtime rollback/error recovery).
- `pub fn reconstruct_frame(&mut self, state: &GameState) -> Result<Option<Frame>, StoryError>` — Reconstructs the resting blocking [`Frame`] purely from `state` and this machine's active call frame and ended state, without executing any instructions, effects, cues, host commands, or marking any node as seen.
- `pub fn advance( &mut self, state: &mut GameState, profile: &mut PersistentProfile, input: Input, ) -> Result<StepOutcome, StoryError>` — Advances the story machine by one blocking step using `input`.

### `StorySnapshot`

- `pub fn from_machine(machine: &StoryMachine) -> Self` — Exports a [`StoryMachine`] into a plain-data [`StorySnapshot`].
- `pub fn validate( &self, program: &Program, max_call_depth: usize, ) -> Result<Vec<CallFrame>, StoryError>` — Strictly validates this snapshot against `program` and `max_call_depth`, returning the canonically normalized [`CallFrame`] list.
- `pub fn validate_compatible( &self, program: &Program, max_call_depth: usize, ) -> Result<Vec<CallFrame>, StoryError>` — Patch-tolerant validation against a potentially updated `program`.

### `ValidationReport`

- `pub fn is_clean(&self) -> bool` — Returns `true` if no warnings were found.
