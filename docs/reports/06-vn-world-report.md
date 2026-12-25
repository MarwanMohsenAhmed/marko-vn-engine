# `vn-world` Implementation Report

Library 6 of the Marko VN Engine: deterministic, headless world simulation
(locations, directed travel exits, recurring time-of-day schedules, branching
quest graphs, and condition triggers) over `vn-core` and `vn-state`.

## 1. Central Dependency Decision: `vn-core` + `vn-state` Only (No `vn-actor`)

**Decision:** Keep `vn-world` dependent **only** on `vn-core`, `vn-state`, and
`std` — **do not** depend on `vn-actor`.

**Rationale & Cost Analysis:**
- **Precedence belongs in `vn-runtime`, not `vn-world`:** An NPC's schedule
  describes their *default routine*, whereas `vn-actor`'s `location_var` holds
  their *effective live placement* (which story scripts may pin for cutscenes,
  dates, illness, or captivity). If `vn-world::travel()` mutated
  `actor.location_var` on time advance, walking between rooms would silently
  evict story-pinned NPCs back to their scheduled spots unless `vn-world` also
  invented override/pin flags in `GameState` — leaking runtime story policy
  into the world layer.
- **Desync cost of non-travel time advances:** `vn-world::travel()` is not the
  only operation that advances `Clock`; story waits, sleep commands, and
  management shifts in `vn-sim`/`vn-runtime` also advance `Clock`. Coupling
  actor syncing to `travel()` would silently desync NPCs whenever time advanced
  outside `travel()`.
- **Single-owner variable discipline & mutation surprise:** `vn-actor` and
  `vn-world` are peer domain sub-engines over `GameState`. Each catalog owns a
  strictly disjoint set of `GameState` variables (`ActorCatalog::referenced_vars()`
  vs `WorldCatalog::owned_vars()`). Cross-crate referential checks (verifying
  scheduled actor IDs exist in `ActorCatalog` and checking variable-ID
  disjointness) belong in `vn-tools` and `vn-runtime`, which hold both catalogs.

## 2. Deviations & Argued Design Decisions

1. **Optional `location_var` / `default_location` (`Option<Id>` instead of bare `Id`):**
   - *Brief issue:* Declaring bare `location_var: Id` and `default_location: Id`
     while permitting an empty catalog contradicts "no `Id::INVALID` anywhere"
     and "every location reference exists."
   - *Implementation:* Both fields are `Option<Id>`. `(None, None)` is valid
     only when `locations` is empty (supporting `WorldCatalog::empty()` and
     quest/trigger-only catalogs cleanly). When `locations` is non-empty, both
     must be `Some(valid_id)` and `default_location` must exist in `locations`.
     Mismatched pairs (`Some`/`None` or `None`/`Some`) are rejected with typed
     `CatalogError` variants.
2. **Distinguishing `owned_vars()`, `condition_vars()`, and `referenced_vars()`:**
   - *Brief issue:* `WorldCatalog` has both catalog-owned mutable slots
     (`location_var`, `stage_var`, `fired_var`, `last_fired_var`) and read-only
     `Expr` condition references (which legitimately read actor stats, story
     flags, or world-owned variables).
   - *Implementation:* Uniqueness is enforced strictly across **owned**
     variables. Reading an owned variable inside a condition expression is
     allowed. `WorldCatalog` exposes `owned_vars()` (for cross-catalog write
     collision checks), `condition_vars()` (read dependencies), and
     `referenced_vars()` (sorted deduplicated union, matching `vn-actor`).
3. **Player `location_var`: `Value::Null` is corruption, not "nowhere":**
   - Unlike off-stage NPCs in `vn-actor`, the player in a configured world is
     always at a valid catalog location (cutscene voids are controlled by
     `GameState::scene`/`anchor`). Missing = `NotInitialized`; `Value::Null` =
     `StateError(TypeMismatch)`. `current_location()` returns `Result<Id, WorldError>`.
4. **`Clock` 1-based `day()` vs 0-based `day_index()` and no `is_daytime()`:**
   - `vn_core::Clock::day()` is 1-based (`1` at minute `0`), while `DayMask` is
     0-based (`day 0 = weekday 0`). `vn-world` exposes pure `minute_of_day(clock)`
     (`0..=1439`), `day_index(clock)` (`total_minutes / 1440`, 0-based), and
     `weekday(clock)` (`(day_index % 7) as u8`, `0..=6`). `DayMask` uses
     calendar-agnostic constants `DAY_0..DAY_6` and `ALL`. No `is_daytime`
     helper is baked in; content/expressions define dawn/dusk.
5. **Exits: reject self-exits and duplicate `(from, to)` exits:**
   - Self-exits (`to == location.id`) are structural nonsense (`CatalogError::SelfExit`).
   - Duplicate exits to the same `to` are rejected (`CatalogError::DuplicateExit`)
     because `travel(state, to)` addresses exits by destination `Id`; multiple
     edges to the same `to` would make `travel` ambiguous.
6. **Quests: explicit `entry_stage: Id`, reject self-edges/duplicates, allow cycles & unreachable reserve stages:**
   - Explicit `entry_stage` keeps `QuestDef` independent of `stages` Vec
     insertion order (matching `ActorDef::default_outfit`/`default_pose`).
   - Self-transitions (`stage.next` containing `stage.id`) and duplicate edges
     are rejected at build time; multi-stage cycles (`A -> B -> A`) are allowed.
   - Unreachable stages are permitted at build time (authored reserve/debug
     content) and surfaced deterministically via `WorldCatalog::unreachable_quest_stages()`.
   - No unrestricted `set_quest_stage` bypass is exposed: following `vn-actor`
     precedent, runtime mutators never bypass graph invariants (debug tools can
     write `GameState` directly).
7. **Triggers: reject unused bookkeeping vars and `once && cooldown_minutes > 0`:**
   - In addition to requiring `fired_var` when `once == true` and
     `last_fired_var` when `cooldown_minutes > 0`, `WorldCatalog` rejects
     unused `fired_var` when `once == false`, unused `last_fired_var` when
     `cooldown_minutes == 0`, and conflicting `once == true && cooldown_minutes > 0`
     (a one-shot trigger can never re-fire after a cooldown).
8. **Pathfinding deferred:**
   - `route(from, to)` is deferred to `vn-runtime`/`vn-tools`; multi-hop routing
     depends on game-specific policies (time-of-day shifts mid-route, stamina/cost
     budgets) outside `vn-world`.

## 3. Schedule & Overlap Semantics

- **Bounds:** `start_minute < 1440`, `end_minute < 1440`, and `!days.is_empty()`.
- **Half-open `[start_minute, end_minute)`:**
  - When `start_minute < end_minute`: active on weekday `d` in `days` for
    `start_minute <= minute_of_day < end_minute`. Adjacent windows such as
    `[540, 720)` and `[720, 1020)` do not overlap.
  - When `start_minute >= end_minute` (midnight wrap and full 24h windows):
    active on weekday `d` in `days` for `[start_minute, 1440)`, plus (when
    `end_minute > 0`) on `(d + 1) % 7` for `[0, end_minute)`.
  - **`start_minute == end_minute`:** represents a full 24-hour window! In
    particular, `0..0` is `[0, 1440)` on each weekday in `days` with zero
    spillover, solving the otherwise unrepresentable full-day window under
    `end_minute < 1440`. Similarly, `360..360` is an exact 24-hour shift
    `06:00` on `d` to `06:00` on `(d + 1) % 7`.
  - **Cyclic week at `day_index == 0`:** `scheduled_location` is a pure function
    of `(weekday, minute_of_day)`, so a weekday-6 overnight wrap naturally
    covers `day_index == 0` `[0, end_minute)`.
- **Overlap policy:** Rejected at catalog build time (`CatalogError::ScheduleOverlap`)
  by expanding each actor's entries into normalized same-day `[start, end)`
  segments across all 7 weekdays, sorting, and checking `prev.end > next.start`.

## 4. Trigger Evaluation Semantics

- **Sentinel for `last_fired_var`:** `Value::Null` means "never fired" (matches
  `vn-actor`'s `Value::Null` convention, works cleanly at minute `0`, is immune
  to content patches changing `cooldown_minutes`, and preserves strict
  distinction from missing/`NotInitialized`).
- **Deterministic order & no intra-pass cascade:** Triggers evaluate in
  strictly ascending `TriggerDef::id` order. Commands are returned as
  `Vec<FiredTrigger>` outputs (never executed by `vn-world`), and all
  bookkeeping writes commit only after every trigger is evaluated against the
  pre-pass snapshot — so triggers cannot cascade within a single pass.
- **Atomic pre-flight & fail-fast error policy:** Every trigger's bookkeeping
  is validated first (rejecting missing, wrong-type, negative, or future
  timestamps). If eligible, its `condition` is evaluated via `Expr::eval_bool`;
  any `vn_core::Error` aborts the entire pass with
  `WorldError::TriggerConditionError { trigger, source }` and writes **zero**
  bookkeeping updates to `GameState`.
- **Ineligible short-circuit:** Once bookkeeping is validated, an already-fired
  `once` trigger or a trigger still on cooldown skips evaluating `condition`
  (saving CPU on weak Android and avoiding spurious errors on retired variables).
- **Clock monotonicity & rollback:** `vn-state::Rollback` restores `Clock` and
  all `GameState` variables (`last_fired_var`, `fired_var`) atomically together,
  keeping cooldown timestamps consistent by construction. If tampered/hostile
  state has `last_fired > clock.total_minutes()` or `last_fired < 0`, it is
  rejected with `WorldError::InvalidLastFiredTimestamp`. If
  `clock.total_minutes() > i64::MAX`, recording `last_fired_var` fails
  atomically with `WorldError::ClockTimestampOutOfRange`.

## 5. Content Hash Stability

`WorldCatalog::content_hash()` uses domain tag `b"vn-world:WorldCatalog:v1"`
over `vn_core::StateHasher`. All collections (`locations`, `exits`, `schedules`,
`quests`, `stages`, `stage.next`, `triggers`) are canonicalized in ascending
order at build time, and `Expr` ASTs are hashed iteratively in pre-order
**excluding byte spans and arena indices**. Consequently, `content_hash()` is
invariant to definition insertion order and expression source formatting
(pinned for `WorldCatalog::empty()` at `0x3306_46e1_eceb_5466`).

## 6. Capacity Caps (3 GB Android Target)

| Constant | Value | Sizing Rationale |
| --- | ---: | --- |
| `MAX_LOCATIONS` | `512` | 2× headroom over large management VN towns/interiors; ≤9 `BTreeMap` comparisons per lookup. |
| `MAX_EXITS_PER_LOCATION` | `32` | Bounds `exits_from` to ≤32 `Expr` evaluations per screen and keeps mobile navigation menus sane. |
| `MAX_SCHEDULE_ENTRIES` | `4,096` | Supports ~16 schedule blocks per actor across `vn-actor`'s `MAX_ACTORS = 256`; ~128 KiB RAM and <50 µs scans. |
| `MAX_QUESTS` | `512` | Ample room for main + side + character arcs while bounding `initialize` and `validate_state`. |
| `MAX_STAGES_PER_QUEST` | `64` | Supports complex multi-ending branching graphs; naturally bounds `next` to ≤63 edges without an extra cap. |
| `MAX_TRIGGERS` | `1,024` | Keeps full `evaluate_triggers` passes well under a 16 ms frame budget on low-end ARM cores. |

## 7. Verification Commands & Test Counts

All commands executed cleanly inside `vn-world/` with zero warnings:

- `cargo fmt --check` — **clean** (exit 0)
- `cargo clippy --all-targets -- -D warnings` — **clean** (exit 0)
- `cargo test` — **21 passed, 0 failed, 0 ignored**
  - Unit tests (`src/lib.rs`): **5 passed**
  - Integration / acceptance & hostile tests (`tests/acceptance_and_hostile.rs`): **16 passed**
  - Doc-tests: **0**

## 8. What Is Not Covered

- Cross-catalog validation against `vn-actor` (verifying scheduled actor IDs
  exist in `ActorCatalog` and verifying `WorldCatalog::owned_vars()` is disjoint
  from `ActorCatalog::referenced_vars()`) — owned by `vn-tools` / `vn-runtime`.
- Joining `scheduled_location` with `ActorCatalog::get_location` and deciding
  story-override precedence — owned by `vn-runtime`.
- Host command registration and execution for `FiredTrigger::command` — owned
  by `vn-runtime`.
- Multi-hop pathfinding (`route(from, to)`), weather/seasons/calendar dates,
  localization/media resolution, and definition-file serialization (`vn-tools`).
