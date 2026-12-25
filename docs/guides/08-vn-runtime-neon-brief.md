# Library 8 — `vn-runtime` Neon Brief

You are building the orchestrator library of a deterministic, headless
visual-novel / management game engine in Rust — the equivalent of
Unity's player loop core or Godot's SceneTree, specialized to this
genre. Argue with this brief before implementing: where a decision is
wrong, say so in REPORT.md and implement the better design. Silence
means agreement. This is the largest library so far; completeness of
the orchestration contract matters more than API surface breadth.

## Context you must respect

Verified crates attached as zips — read public APIs, do not modify:
`vn-core` (Value/Id/Interner/Rng/Clock/Expr/StateHasher), `vn-state`
(GameState/PersistentProfile/Rollback/snapshots), `vn-story`
(Program/StoryMachine/Frame/Cue/HostCommand{effect,arg}/Input
Continue|Choose/StepOutcome/StorySnapshot with program content hash),
`vn-save` (SaveStore slots+profile, generations, atomic store,
newest-valid load with reported fallback; load returns validated
GameState + StorySnapshot, does not construct the machine),
`vn-actor` (catalog, outfit/pose/location/stats in GameState vars,
resolve_appearance, validate_state, referenced_vars), `vn-world`
(locations/exits/travel, schedules, quest graphs, atomic triggers
emitting opaque command IDs, owned/condition/referenced vars),
`vn-sim` (currencies/items/shops, atomic carts/grants, deterministic
loot, owned/condition/referenced vars).

Locked architecture: **no general Event Bus** — explicit orchestration
in this crate, fixed order, events only as outputs after a step;
commands are validated/rejectable, events are facts. Live state lives
in `GameState` variables; catalogs are immutable and content-hashed.
UI is outside the current plan: this crate freezes the presentation
contract (Frame, cues, i18n text-key IDs never ready strings,
Continue/Choose/host commands) and never depends on any UI/media/
platform crate. Native shells (Java Android, Rust Win32 Windows) will
consume this crate through a JNI/FFI bridge later: outputs are plain
data, errors are structured, thread ownership is explicit.

Engine laws: deterministic (same inputs, same state hash, Android and
Windows), headless, logical clock only, plain `Send` data outputs,
`BTreeMap`/`Vec` only, no `Rc`/`RefCell`, edition 2021,
`#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, typed errors with
`source()` chaining, no panics on hostile content/state/commands, no
silent correction. Dependencies: all seven engine crates above, nothing
else, std only.

## What `vn-runtime` owns

`Engine`: one running game instance. Owns the content bundle
(Program + ActorCatalog + WorldCatalog + SimCatalog + achievement
definitions + host-command registry + minigame registry), the
`Interner` the content was built against, `GameState`,
`PersistentProfile`, `StoryMachine`, paired rollback history, current
mode, and save generation counters. Construction validates everything
cross-catalog before any step can run; a misconfigured game fails at
startup, never mid-scene.

### Startup validation (fail fast, collect-all where sensible)

- Owned-variable disjointness across actor/world/sim catalogs
  (actor `referenced_vars` are its owned set; world/sim `owned_vars`).
  A collision is a startup error naming the variable and both owners.
- Every condition variable referenced by world/sim/achievement
  expressions is either owned by some catalog, referenced by the story
  program, or declared in an explicit `external_vars` list in the
  content bundle (story-set flags). Undeclared = startup error
  (typo catcher). Argue if this is too strict for dynamic flags.
- Every host effect the content declares it needs (bundle carries
  `required_effects: Vec<Id>`, since Program does not enumerate its
  host effects) is registered. Missing registration = startup error,
  never a silent no-op at dispatch (the Layla-extraction lesson).
- Scheduled actor IDs exist in ActorCatalog; trigger command IDs are
  registered host effects; achievement IDs unique; minigame IDs unique.
- Interner discipline: catalogs/program were built against the bundle
  Interner. Document and enforce what load may do to it (see Save).

### Step orchestration (fixed order, atomic)

`step(input)` for story inputs (Continue/Choose) and management
commands (below) runs one atomic unit:

1. Checkpoint: pair `Rollback::checkpoint(state)` with
   `StoryMachine::to_snapshot()` (the pairing vn-story explicitly
   deferred to this crate). Decide checkpoint policy: every step, or
   only story-advancing steps — management actions (buy/travel) as
   rollback units is a game-design choice; make it configurable with a
   documented default, argue the default.
2. Story advance (for story inputs) collecting frame, cues, host
   commands, visited.
3. Dispatch host commands in emitted order through the registry.
4. Evaluate world triggers once (atomic pass inside vn-world);
   dispatch fired trigger commands in order. No second trigger pass,
   no cascade: commands dispatched in step 3/4 do not re-trigger
   evaluation within the same step. Total dispatched commands per step
   capped (documented constant); exceeding = typed error.
5. Evaluate achievements (below); unlock into profile, apply rewards.
6. Return `EngineOutput { frame, cues, events, mode, state_hash }`
   where events are facts that happened (host command executed,
   trigger fired, achievement unlocked, quest advanced, travel
   arrived, transaction receipt, minigame finished...). Design the
   event enum as plain data; shells/UI render from output alone.

Atomicity: any error in steps 2–5 restores GameState and story machine
to the pre-step checkpoint pair and returns the typed error; the
player never observes a half-applied step. Decide and document profile
treatment on failed steps (seen-node marking is monotonic and arguably
survives; achievement unlock + reward must be all-or-nothing together).
Redo history cleared on new checkpoint (vn-state semantics); undo/redo
restore the pair together — undo across Call/Return and across
management actions must be tested.

### Host-command registry

`HostRegistry`: effect `Id` → handler with a declared argument schema
(`ArgKind`: None/Int/Float/Bool/Str/Id-as-Int — design precisely;
`HostCommand.arg` is a single `Option<Value>`, so multi-argument
built-ins need an encoding decision: packed conventions documented per
command, or handler receives context and reads named variables).
Handlers receive a `HostContext` exposing catalogs + `&mut GameState`
+ `&mut PersistentProfile` (decide profile access) and return
`Result<Vec<EngineEvent>, RuntimeError>` or equivalent. Duplicate
registration rejected. Handler trait objects must be `Send`; document
that handlers are engine-side Rust code (team/trusted), never Game Pack
data, and must be deterministic (no wall clock, randomness only via
state RNG) — the registry cannot enforce this; state it as contract.

Ship built-in handler constructors routing to the sub-engines, at
minimum: give/remove item, add/remove currency, set/add actor stat,
set outfit/pose/location, advance quest, travel, restock shop, roll
loot, grant bundle reference if encodable. Each validates argument
kind/range and maps sub-engine errors into `RuntimeError` with effect
context. Unknown effect at dispatch (content lied about
required_effects) = typed error + step rollback.

### Management commands (outside story flow)

`EngineCommand` enum (plain data, bridge-friendly): story Continue/
Choose, Travel{to}, Buy/Sell/Transact lines, Grant, RollLoot,
Restock, AdvanceQuest, SetOutfit/SetPose, OpenScreen{screen}/
CloseScreen, StartMinigame{id, params}, MinigameInput(event),
Save{slot}, Load{slot}, Undo, Redo, NewGame. Decide which are legal in
which mode (below); illegal-in-mode = typed error, state unchanged.
Management commands run the same atomic step pipeline (triggers and
achievements evaluated after travel/buy/etc. — a purchase can complete
a quest trigger; that is the point of fixed order).

### Modes and the minigame extension contract

Mode stack: `Story`, `Screen(Id)` (management screen open over story;
story input suspended, management commands legal), `Minigame(session)`.
Implement the extension contract from `docs/extension-model.md`
(attached in repo; summary here): a minigame is a deterministic
headless module behind a trait — entry with plain-data parameters
(`Value` map or Vec<(Id, Value)>; design), generic input events
(pointer/key/logical tick with logical elapsed ms — never wall clock),
step returns plain-data frame/cue output plus Running or
Finished{outcome}, randomness only from a forked GameState RNG stream
(specify fork algorithm: derive child seed from state RNG draw so
replay/rollback stay exact), runtime-enforced per-step budget (decide
unit: input events processed or internal steps reported by module;
a module exceeding budget = typed error, session aborted to pre-entry
checkpoint — specify), outcome applied by the runtime through
validated paths (grants/host commands), never by the module directly.
Session state: versioned plain-data snapshot paired with save/rollback,
or explicit checkpoint-at-entry with save-during-minigame rejected —
decide, document, test; never silently lossy. Registry maps minigame
Id → factory. Include one small reference minigame in tests only
(timing or memory) proving entry/step/outcome/rollback; shipping
minigames are later crates.

### Presence join (world schedules × actor placement)

`actors_present(location)` and `effective_location(actor)` joining
`WorldCatalog::scheduled_location` with `ActorCatalog::get_location`
under a configured precedence policy: decide the policy set (e.g.
PlacementWins / ScheduleWins / PlacementWinsWhenSet where Null
placement falls through to schedule) and the default, with reasoning:
story-pinned NPCs must not be evicted by routine, but unpinned NPCs
should follow schedule without story code moving them every hour.
Return both scheduled and placed values plus effective, so UI/tools
can explain. Pure query, no mutation; time advance never rewrites
actor location variables (world decision, preserved).

### Achievements

`AchievementDef { id, title_key, condition: Expr, reward: Vec<Grant> }`
(sim Grant type). Evaluated in fixed ascending-ID order after each
step; condition true + not yet unlocked → apply reward grants
atomically via vn-sim, then unlock in profile, emit event. Reward
failure (inventory full) policy: defer unlock (retry next step) vs
unlock without reward vs fail step — decide, document, test; earned
achievements must never silently eat rewards. Already-unlocked
achievements skip condition evaluation. Profile persists across runs;
new game does not clear achievements/seen.

### Save/load coordination

Wrap `SaveStore`: `save(slot)` writes run (state + story snapshot)
and profile with internally managed generations (monotonic, seeded
from loaded/existing files via vn-save helpers; generation regression
impossible by construction). `load(slot)`: load into temporaries,
validate against current content (program hash via story snapshot
restore, actor/world/sim `validate_state` all clean, mode reset to
Story, rollback history cleared or seeded with loaded state — decide),
only then swap into the Engine; any failure leaves the running game
bit-identical. Interner: loaded names intern into the engine Interner;
because catalog IDs are fixed against that Interner, a save whose
names resolve to IDs outside the known owned/referenced/external set
is rejected as foreign/corrupt content — specify the exact check.
Profile load/save separate; autosave slot convention (slot 0?) decide
and document. Save during Screen/Minigame per mode rules above.

### New game / reset

`new_game(seed)`: fresh GameState with RNG from seed, initialize
actor/world/sim catalogs atomically (trial state, swap on success),
story machine at entry, rollback cleared, profile preserved.
Deterministic: same seed + same inputs = same state hash sequence;
pin a scripted-session replay test with exact hashes.

### Errors and bridge contract

One `RuntimeError` enum wrapping sub-engine errors (core/state/story/
save/actor/world/sim) with `source()` chaining and step context
(which phase, which effect/trigger/achievement). Document in lib docs:
Engine is single-threaded (`&mut self` steps), `Send` if handlers are,
not `Sync`; shells own the thread and must catch panics at the FFI
boundary (catch_unwind) — this crate itself must not panic on hostile
input, which tests must probe. Output/event/command types are plain
data with no references into Engine internals.

## Out of scope

UI/rendering/text shaping, media/asset loading, i18n resolution,
platform shells and actual JNI/FFI code, definition file parsing
(vn-tools), node-graph compilation (vn-tools), editor, sandboxed
scripting, networking/cloud saves, settings persistence (profile/
platform later), shipping minigames beyond the test reference.

## Deliverable

Single crate zip `vn-runtime.zip` without `target/` or `Cargo.lock`,
`REPORT.md` at crate root: deviations argued, checkpoint policy,
atomicity/profile-on-failure semantics, host arg encoding, presence
precedence default, achievement reward-failure policy, minigame
budget/snapshot decisions, save/load validation and interner check,
caps, exact verification commands and counts, what is not covered.
Delete `target/` before zipping.

Acceptance tests required: startup validation battery (owned-var
collision, undeclared condition var, missing required effect, dangling
schedule actor/trigger command, duplicate achievement/minigame);
scripted end-to-end session (story say/menu/choice → host give-item →
trigger fires → quest advance → buy with trade-in → travel → schedule
presence changes → achievement unlock+reward) asserting outputs,
events order, and exact state hashes; step atomicity (host handler
error, trigger condition error, insufficient funds mid-cart) leaving
state+machine bit-identical; undo/redo across Call/Return, across
management action, redo cleared by new step; presence precedence
policy cases incl. Null placement; achievement defer/retry per policy,
no double unlock/reward; save/load roundtrip mid-story (hash equal,
continue playing), load foreign/corrupt save rejected with running
game untouched, generation monotonicity; minigame reference module
entry/step/finish/outcome-applied, budget exceeded abort, rollback to
pre-entry, save-during-minigame per documented rule; mode legality
matrix; command cap; hostile commands/state battery, no panics;
deterministic replay: same seed+script twice, identical hash sequence.

Bar: `cargo test` pass, `cargo clippy --all-targets -- -D warnings`
clean, `cargo fmt --check` clean.
