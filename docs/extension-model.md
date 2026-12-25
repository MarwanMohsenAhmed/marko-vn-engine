# Extension Model — Freedom Beyond Nodes (Minigames and Custom Logic)

Status: design direction recorded 2026-12-25 after Marwan raised the
freedom concern: a game on this engine may not be purely narrative — it
may contain a minigame or custom mechanic that nodes and expressions
cannot express. This document reserves the extension points now, while
`vn-runtime` is still unbuilt, so freedom is added by design rather
than by breaking the headless/deterministic core later.

## The problem

Unity gives every game arbitrary C# scripts. We deliberately do not:
games are data (story nodes, screens, definitions) plus registered
host functions. That buys determinism, save/rollback safety, weak-device
performance, and node-editor authoring — but a fishing timing game, a
card battle, a match-3 board, or a lockpicking mechanic does not fit
Say/Menu/Choice nodes. The answer is layered extensibility, not a
general scripting free-for-all.

## Layer 1 — Nodes, expressions, host functions (v1, already designed)

Story nodes, `vn-core` expressions, and the `vn-runtime` host-command
registry cover narrative, choices, stats, economy, quests, screens.
Most management/VN content lives here. New basic functions are added
to the engine in Rust and registered with a schema; the node editor
exposes them automatically.

## Layer 2 — Minigame modules (reserve the contract in vn-runtime v1)

A minigame is a deterministic, headless module behind a small trait
contract owned by `vn-runtime` (exact Rust shapes decided in the
runtime guide; the contract points are fixed here):

- **Entry**: story opens it through a screen/host command with an
  extension ID and plain-data parameters (`vn_core::Value` map).
  Entry is a rollback/save checkpoint boundary.
- **Step**: the runtime forwards generic input events (pointer, key,
  logical tick with elapsed logical time — never wall clock) and the
  module advances deterministically. It receives randomness only from
  a forked stream of the `GameState` RNG, so replays and rollback stay
  exact.
- **Output**: each step returns plain-data frame/cue descriptions for
  the shell to render (IDs and values, no drawing calls), plus a
  status: running, or finished with an outcome value map.
- **Exit**: the runtime — never the module — applies the outcome to
  `GameState` (variables, rewards via `vn-sim`, quest stages via
  `vn-world`) through the same validated paths as host commands.
- **State**: session state is either encoded in `GameState` variables
  or a versioned plain-data snapshot the runtime pairs with save and
  rollback, like the story call stack. Saving mid-minigame is either
  fully supported by that snapshot or explicitly checkpointed at
  entry; never silently lossy.
- **Budget**: every step runs under a step/time budget enforced by the
  runtime; a module that exceeds it is a typed error, not a hang.
- **Rendering**: custom minigame screens are shell/UI work consuming
  the module's frame data. The module never touches the platform.

First-party minigames ship as engine crates (for example a future
`vn-minigame-*`) written in Rust by the team. A game-specific minigame
is a module registered the same way; it is engine-side code, reviewed
and versioned with the engine, not code inside the Game Pack.

## Layer 3 — Sandboxed scripting (deferred, optional)

If third-party games later need custom logic without engine releases,
the candidate is a sandboxed embed (WASM component, or a Rust-native
scripting runtime such as Rhai) with a capability API identical to the
host-command registry: no IO, no wall clock, fuel/step limits,
deterministic RNG only, versioned API. Costs are real — binary size,
weak-Android performance, float determinism, debugging tooling — so
this is a post-launch decision with its own spike, not v1 scope.
Native dynamic-library plugins are rejected for mobile: ABI fragility,
store policy, and security.

## What this preserves

- Determinism: same inputs, same state hash, Android and Windows.
- Save/rollback integrity across story, management, and minigame modes.
- The node editor stays the authoring surface; minigames appear there
  as one node with parameters and outcome ports.
- Licensing: minigame modules are engine code under the team's custom
  terms; Game Packs remain data.

## Action items

1. `vn-runtime` guide must include the extension contract points above
   (mode stack Story/Screen/Minigame, generic input events, outcome
   application, RNG forking, step budget, checkpoint boundaries).
2. First proof after runtime: one small reference minigame module
   (timing or memory) driven headlessly in tests, rendered by a shell
   only after the contract is proven.
3. Sandboxed scripting spike only if a real third-party need appears.
