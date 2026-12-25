# Library 6 — `vn-world` Neon Brief

You are building one library of a deterministic, headless visual-novel /
management game engine in Rust. Argue with this brief before implementing:
where a decision below is wrong, say so in REPORT.md and implement the
better design. Silence means agreement.

## Context you must respect

Already built and verified (zips attached: `vn-core.zip`, `vn-state.zip`,
`vn-actor.zip` — read their public APIs, do not modify them):

- `vn-core`: `Value` (Null/Bool/Int/Float(FiniteF64)/Str), 1-based `Id`
  (`Id::INVALID` = raw 0), `Interner`, deterministic `Rng`, `Clock`
  (elapsed minutes, u64), pure expression language `Expr`
  (parse/eval/eval_bool/referenced_vars, `VarLookup` trait), `StateHasher`,
  structured `Error`.
- `vn-state`: `GameState` (BTreeMap<Id, Value> variables + Clock + Rng +
  scene/anchor, typed accessors, `VarLookup` impl, `state_hash()`),
  `PersistentProfile`, `Rollback` ring, snapshot DTOs.
- `vn-actor`: validated immutable `ActorCatalog` with content hash; live
  actor outfit/pose/location/stats in `GameState` variables addressed by
  catalog-unique variable IDs; location IDs are opaque to actor
  (`Value::Null` = nowhere); `referenced_vars()` for collision checks.

Engine laws: deterministic (same inputs, same state hash, Android and
Windows), headless (no rendering, no platform, no wall clock — logical
`Clock` minutes only), plain `Send` data, `BTreeMap`/`Vec` only (no
HashMap iteration order anywhere), no `Rc`/`RefCell`, edition 2021,
`#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, typed errors (no
String errors, no panics on hostile content/state, no silent correction;
clamping only where specified and reported). Dependencies downward only.

## What `vn-world` is

The world simulation layer: **locations and navigation, time-of-day
schedules, quest stages, and condition triggers**. Definitions are
immutable validated content; live state lives in `GameState` variables
(the `vn-actor` pattern), so save/rollback/expressions/hashing work with
no new persistence. This crate decides *where things are, when, and what
stage a quest is at* — never how anything is drawn or written.

Central decision to argue against: **`vn-world` depends only on
`vn-core` + `vn-state`, not on `vn-actor`.** Actor IDs in schedules are
opaque `Id`s; the actor's live location variable stays story/runtime
controlled, and `vn-runtime` joins schedule presence with actor placement
and decides precedence. If you believe world must depend on actor and
sync location variables on time advance, argue it with the desync and
mutation-surprise costs addressed.

## Definitions (catalog)

`WorldCatalog`: validated, immutable, deterministic domain-separated
`content_hash()` (same discipline as actor/story: BTreeMap order,
authored order where semantic, spans excluded). Decide and document
whether insertion order affects the hash; pin it with a test either way.

- `LocationDef { id, name_key, background_asset: Option<Id>, exits }`
  — name/background are opaque IDs (i18n/media resolve them later).
- `ExitDef { to: Id, minutes: u32, condition: Option<Expr> }` — directed
  edge; travel cost in logical minutes; optional unlock condition
  evaluated against `GameState`. Self-exits and duplicate exits to the
  same target: decide reject/allow, document, test.
- `ScheduleEntry { actor: Id, location: Id, start_minute: u16,
  end_minute: u16, days: DayMask }` — where an actor is scheduled to be.
  Windows may wrap midnight (22:00–02:00); start == end meaning
  (empty vs full day) must be decided, documented, tested. `DayMask`:
  weekday bitmask derived from elapsed days (day 0 = weekday 0; no
  calendar dates, no timezones). Overlapping entries for one actor at
  the same time: reject at build (preferred) or deterministic priority —
  argue. An actor with no entry at a time is simply unscheduled.
- `QuestDef { id, title_key, stage_var: Id, stages: Vec<QuestStage> }`,
  `QuestStage { id, title_key, objective_key: Option<Id>,
  next: Vec<Id> }` — stage graph, not just a line: `next` lists allowed
  successor stage IDs (branching/failure endings allowed). Terminal
  stage = empty `next`. Exactly one entry stage (decide how declared:
  first stage vs explicit field). Unreachable stages: reject or warn —
  decide (validator in vn-tools reports warnings; catalog build should
  probably reject structural nonsense but unreachable may be authored
  reserve content — argue).
- `TriggerDef { id, condition: Expr, once: bool, fired_var: Option<Id>,
  cooldown_minutes: u32, last_fired_var: Option<Id>, command: Id }` —
  when condition holds, emit host command `command` (opaque ID;
  `vn-runtime` registers what it does — world never executes effects).
  `once` requires `fired_var`; cooldown > 0 requires `last_fired_var`;
  consistency validated at build. Trigger evaluation order is
  deterministic (ascending trigger ID) and one evaluation pass fires
  each eligible trigger at most once; whether firing can cascade within
  the same pass (condition reads a variable another trigger's command
  would change) — commands are outputs, state does not change during
  evaluation except fired/cooldown bookkeeping, so no cascade by
  construction; state that explicitly.

Catalog validation: no `Id::INVALID` anywhere; duplicate
location/quest/stage/trigger IDs rejected; every exit target, schedule
location, quest successor exists; **every declared variable ID
(stage vars, fired vars, last-fired vars, current-location var below)
unique across the whole catalog**; schedule minutes < 1440; caps as
documented constants (locations, exits per location, schedule entries,
quests, stages per quest, triggers) sized for a management VN on weak
Android — argue numbers; hostile content rejected, never truncated.
Empty catalog: decide/document (actor precedent: valid degenerate).

The catalog also declares `location_var: Id` (where the player currently
is) and `default_location: Id` (must exist unless catalog empty —
decide). Player location is a `Value::Int(raw_id)` variable like actor
placement; `Value::Null` = nowhere only if you argue a use (cutscene
void?) — otherwise missing = uninitialized, Null = corruption. Decide,
document, test.

## Live operations (over `&mut GameState` / `&GameState`)

Follow actor invariants: initialize writes defaults only for missing
variables, validates existing, atomic pre-flight (zero writes on any
error), idempotent on healthy state; mutators require initialized
variables; unknown IDs are typed errors leaving state unchanged;
getters distinguish not-initialized / wrong-type / unknown-ID /
corruption; no auto-init on read.

- `initialize` / `initialize_all` equivalent for world variables:
  location var = default, quest stage vars = entry stage, fired vars =
  false, last-fired vars = decide sentinel (missing vs -cooldown vs
  Null) so a trigger can fire at minute 0 — document and test.
- `current_location`, `set_location` (teleport: story/runtime use;
  validates target exists; returns previous), `exits_from(location,
  state)` returning each exit with locked/unlocked evaluated now —
  condition evaluation errors propagate typed, never silently locked.
- `travel(state, to)`: validates current location initialized, exit
  exists from current to target, condition holds; advances `Clock` by
  exit minutes (checked arithmetic, overflow typed error, state
  unchanged on failure — validate everything before mutating, including
  clock), sets location var, returns outcome { from, to,
  minutes_spent, arrived_at_minute }. Travel does not fire triggers or
  move actors; runtime orchestrates after travel.
- Time helpers (pure): `minute_of_day(clock)`, `day_index(clock)`,
  `weekday(clock)`, `is_daytime` only if a definition is argued (avoid
  baking game-specific dawn/dusk into engine — prefer exposing
  minute-of-day and letting content/expressions decide; argue if you
  disagree).
- `scheduled_location(actor, clock) -> Option<Id>`,
  `actors_scheduled_at(location, clock) -> Vec<Id>` (deterministic
  order), `schedule_for(actor)` inspection. Pure reads, no state.
- Quest ops: `quest_stage(state, quest)`, `advance_quest(state, quest,
  to_stage)` — only along declared `next` edges, typed error otherwise
  (including advancing from terminal), returns previous stage;
  `set_quest_stage` unrestricted variant only if argued (debug/tools
  need vs invariant erosion — actor precedent says no silent bypass;
  if included, name it loudly). `quest_is_terminal`, stage definition
  lookup for UI objective keys (IDs only).
- `evaluate_triggers(state) -> Result<Vec<FiredTrigger>, _>`:
  deterministic ascending ID order; checks once/cooldown bookkeeping,
  evaluates condition via `VarLookup`; on fire, writes fired/last-fired
  bookkeeping and returns `{ trigger, command }` outputs. Condition
  error on one trigger: fail whole pass with trigger context or collect
  — decide, document, test; bookkeeping for already-fired triggers in
  the same pass on later error must be specified (atomic pass preferred:
  evaluate all first, then write bookkeeping — argue cost/benefit).
  Cooldown compares elapsed clock minutes; clock going backwards
  (rollback restores earlier clock + bookkeeping together, so consistent
  by construction — state this reasoning in report).
- `validate_state(state)` collect-all report like actor (deterministic
  order, corruption never masked), `referenced_vars()`.

One `WorldError` enum (+ catalog-build error type if cleaner, actor
precedent) carrying IDs, wrapping `vn_core::Error` via `source()`,
`Display` + `std::error::Error`. No String errors.

## Out of scope

Rendering/map UI, i18n resolution, actor definitions/placement sync
(runtime joins), inventory/currency/shop (`vn-sim`), host-command
registration/execution (`vn-runtime`), definition file
serialization (`vn-tools`), pathfinding beyond direct exits (argue if
a `route(from,to)` Dijkstra over minutes belongs now — content graphs
are small; if included, deterministic tie-breaking and locked-exit
handling must be specified and tested; default: defer to runtime/tools
need), weather/seasons/calendar dates, NPC simulation beyond schedules.

## Deliverable

Single crate zip `vn-world.zip` without `target/` or `Cargo.lock`,
`REPORT.md` at crate root: deviations argued, dependency decision
(actor or not) with costs, schedule overlap/wrap semantics, trigger
pass atomicity, caps with numbers argued, exact verification commands
and counts, what is not covered. Delete `target/` before zipping.

Acceptance tests required: catalog validation battery (duplicates,
dangling exit/successor/schedule location, variable-ID collisions,
invalid IDs, caps, schedule overlap, minute bounds); initialize
idempotence/non-overwrite/atomicity; travel success (clock + location
exact), locked exit, missing exit, condition error, clock overflow —
state unchanged on every failure; schedule wrap-midnight, day mask,
boundary minutes (start inclusive/end exclusive or documented
alternative), actors-at-location determinism; quest advance along
edges, branch, terminal rejection, illegal jump rejection; trigger
once, cooldown boundary, deterministic multi-fire order, condition
error policy, bookkeeping correctness; content-hash stability pinned;
hostile state battery (wrong types, unknown IDs in variables, Null
where invalid) typed errors, no panics; save/rollback proof: travel +
quest advance + trigger fire visible in `state_hash()` and reverted by
snapshot/rollback restore.

Bar: `cargo test` pass, `cargo clippy --all-targets -- -D warnings`
clean, `cargo fmt --check` clean.
