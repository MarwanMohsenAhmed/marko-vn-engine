# vn-story Report

## 1. Argument with the Guide

### Concrete defects caught in the brief

1. **`Frame` omitted `screen: Option<Id>` for `Instruction::Screen { screen: Id }`.**
   The brief specifies `Screen { screen: Id }` as a blocking instruction, yet its `Frame` struct only had `node`, `kind`, `speaker`, `face`, `text`, and `options`. Without a `screen` field, callers resting on `FrameKind::Screen` have no way to know which screen was requested unless `text` is overloaded (a type-confusion hack). `Frame` now includes `pub screen: Option<Id>`, populated only on `FrameKind::Screen`.

2. **`Frame.node: Id` cannot represent implicit fall-off-the-end termination.**
   If a script does not terminate with an explicit `End` or top-level `Return` (for example, the final node is `Say` and the player sends `Input::Continue`), there is no valid node `Id` for the resulting `FrameKind::End` frame. Fabricating `Id::INVALID` or reusing the previous `Say` node ID would lie about position. `Frame.node` is therefore `Option<Id>`: `Some(id)` for every real node (`Say`, `Menu`, `Screen`, explicit `End`, and empty-stack `Return`), and `None` solely for implicit fall-off-the-end (which clears `GameState::anchor` to `None`).

3. **`Id::INVALID` (`0`) and dangling label targets were missing from `Program` validation.**
   `vn-state` strictly rejects `Id::INVALID` in `set_scene`, `set_anchor`, `set`, and `mark_seen`. Allowing `Id::INVALID` into `Program` would turn static content errors into runtime failures. `Program::new` / `Program::with_entry` reject `Id::INVALID` in `program_id`, every node ID, label ID, label target, variable name, speaker/face/text/screen/effect ID, and cue ID (`ProgramError::InvalidId`). They also reject any label mapping `(label, node)` whose target `node` does not exist in `nodes` (`ProgramError::UnresolvedLabelTarget`).

4. **Rollback vs. `StoryMachine::call_stack` boundary caveat (does not require modifying `vn-state`).**
   `vn-state::Rollback` snapshots `GameState` (`variables`, `clock`, `rng`, `scene`, `anchor`), while `StoryMachine` owns `call_stack: Vec<Id>`. For flat control flow (such as choices within a scene), `Rollback::checkpoint` / `undo` is completely atomic. However, if a player rolls back across a `Call` or `Return` boundary using only `vn_state::Rollback`, `GameState::anchor` is restored while `StoryMachine::call_stack` is not. To keep `vn-state` untouched while making cross-call rollback trivial for the runtime layer, `StoryMachine::restore_snapshot(&mut self, &StorySnapshot)` is provided so callers can pair `Rollback::checkpoint(&state)` with `StoryMachine::to_snapshot()` and restore both atomically (covered by `paired_rollback_with_story_snapshot_across_call_return_boundary`).

### Design arguments & refinements

- **`Say.speaker: Option<Id>` and `Menu.text: Option<Id>`:** Narration lines in visual novels have no speaker, and menus often appear without a prompt line. Making `Say.speaker` and `Menu.text` optional matches `Frame.speaker: Option<Id>` and `Frame.text: Option<Id>` directly and eliminates magic `"narrator"` / `"empty"` sentinel IDs.
- **`Cue::StopAudio { channel: Id }`:** Added to make audio cues symmetric with `Show`/`Hide` so scripts can silence a channel without inventing a magic `"silence"` cue ID.
- **Entry point (`Program::new` vs `Program::with_entry` / `ProgramBuilder`):** Defaulting `Program::new` to the first authored node (`nodes[0].id`) keeps linear scripts zero-boilerplate, while `Program::with_entry` and `ProgramBuilder::entry_label` allow starting at an explicit validated label when helper subroutines appear at the top of a script.
- **Unreachable nodes (agree with warning list):** Exposed via `Program::validation_report() -> ValidationReport` (authored-order list of unreachable node IDs) rather than failing `Program::new`, so iterative authoring and commented-out branches remain usable while CI/compilers can enforce strictness.
- **`Return` on empty call stack (agree with end-of-program):** Ends the program cleanly with `FrameKind::End` and `node: Some(return_node_id)` (and subsequent `advance` returns `StoryError::ProgramEnded`), allowing any label to serve as either a standalone scene or a callable subroutine.
- **Tail-call at final node:** If `Instruction::Call` is the very last node in `Program` (no next node exists to push as a return address), it executes as a tail call without pushing onto `call_stack`.
- **`PersistentProfile` in `advance` & seen-marking timing:** Kept `&mut PersistentProfile` directly on `StoryMachine::advance` so seen-tracking is guaranteed by the VM and never forgotten by callers. `profile.mark_seen(node)` is called **only** when resting on a valid `Say` or `Menu` frame **after** all option conditions and the non-empty visibility check succeed; failing steps never pollute the monotonic seen set. `Screen` and `End` are not marked seen.
- **No `String` errors:** Both `ProgramError` and `StoryError` are pure structured enums with `Id` node context, implementing `Display` and `std::error::Error` (with `source()` delegating to `vn_core::Error` on `Eval`/`State`).

## 2. Canonical Content Hash (`Program::content_hash`)

Computed once at `Program` construction using `vn_core::StateHasher` (FNV-1a 64-bit + SplitMix64 finalizer, little-endian) in this exact order:

1. Domain separation tag: `b"vn-story:Program:v1"`
2. `program_id.raw()` (`u32` LE) and `entry.raw()` (`u32` LE)
3. Labels in `BTreeMap<Id, Id>` ascending label-ID order: `labels.len() as u64`, then for each `(label, target_node)`: `label.raw()`, `target_node.raw()`
4. Nodes in authored order: `nodes.len() as u64`, then for each node:
   - `node.id.raw()` (`u32` LE)
   - Instruction discriminant (`u8`) and fixed-order payload fields (`Option<Id>` tagged `0`/`1 + u32`; `i32` coordinates in 4-byte LE; jump/call/menu targets hashed via resolved `target_node.raw()`)
5. **Canonical structural `Expr` hashing:** Expressions are hashed via an **iterative pre-order AST walk** from `expr.root()` (zero call-stack recursion), emitting tagged node kinds (`Literal` via `StateHasher::write_value`, `Var(id)`, `Unary(op)`, `Binary(op)`, `Call(func, arity)`). Source `Span` byte offsets are intentionally excluded so formatting-only changes (`coins >= 5` vs `(coins>=5)`) produce identical hashes, while any semantic change (operator, literal, variable, or structure) produces a distinct hash. Pre-order traversal with fixed operator arities and explicit `Call` arg counts forms a bijection over expression ASTs.

`StorySnapshot` carries `{ program: u32, program_hash: u64, call_stack: Vec<u32> }`. Import (`StoryMachine::from_snapshot`, `from_snapshot_with_limits`, `restore_snapshot`) validates program ID match, `program_hash == program.content_hash()`, call-stack depth cap, non-zero raw IDs, and node existence in `program`.

## 3. Deviations from the Brief

| Area | Brief | Implemented | Reason |
| --- | --- | --- | --- |
| `Frame` | No `screen` field; `node: Id` | Added `screen: Option<Id>`; `node: Option<Id>` | Required to identify `Screen` target and represent implicit fall-off end honestly |
| `Instruction::Say` | `speaker: Id` | `speaker: Option<Id>` | Supports speakerless narration and aligns with `Frame.speaker: Option<Id>` |
| `Instruction::Menu` | `text: Id` | `text: Option<Id>` | Supports promptless menus and aligns with `Frame.text: Option<Id>` |
| `Cue` | 5 variants | Added `StopAudio { channel: Id }` | Presentation-agnostic way to stop a channel without magic cue IDs |
| `Program` constructors | `Program::new` | Added `Program::with_entry` + `ProgramBuilder` | Supports explicit entry labels and ergonomic Rust construction |
| `Program` validation | 5 error kinds | Added `InvalidId` and `UnresolvedLabelTarget` | Prevents `Id::INVALID` and dangling labels from failing later at runtime |
| `StoryMachine` snapshot | `from_snapshot` / `to_snapshot` | Also added `restore_snapshot` + `with_limits` | Enables atomic in-place paired rollback across `Call`/`Return` boundaries |

## 4. Verification & Exact Test Counts

Commands run inside `vn-story/`:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Exact results:
- **Unit tests (`src/lib.rs`):** 7 passed, 0 failed, 0 ignored
- **Integration tests (`tests/acceptance_and_hostile.rs`):** 13 passed, 0 failed, 0 ignored
- **Doc-tests:** 0 passed, 0 failed
- **Total:** **20 tests passed, 0 failed**
- **`cargo clippy --all-targets -- -D warnings`:** passed with 0 warnings
- **`cargo fmt --check`:** passed with 0 diffs

## 5. Not Covered / Out of Scope

Per the brief, the following remain outside `vn-story`: text rendering and i18n interpolation (`vn-i18n`), stage/sprite/audio execution (`vn-media`/UI), save file serialization format (`vn-save`), Ren'Py or script parsing, screen UI rendering, history retention policy beyond `StepOutcome::visited`, achievement unlock rules, async/threading, event bus, and inline dialogue strings.
