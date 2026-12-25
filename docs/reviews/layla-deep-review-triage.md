# Triage — Layla deep repo review (commit 70f622a)

Reviewed against the code on 2026-12-25. Workspace re-verified locally the
same day: **182/182 tests pass** (the review itself was static-only and
correctly declined to run repo code). Verdict: the review is substantially
right. The headless core is a clean foundation, not a shippable pipeline and
not yet a drop-in replacement for Marko's working game. Items below are
split into confirmed bugs, confirmed integration blockers, and claims that
are mitigated or overstated, so the fix order is honest.

## A. Confirmed bugs — fix before building on top (P0)

1. **Implicit end restarts the program.** Falling off the node list sets
   `anchor = None`, which also means "not started", so `Continue` restarts
   from entry. Explicit `End` is fine. Fix: explicit ended state in
   snapshot/state; validator warning/error for programs that can fall off.
2. **No resume frame after load.** `exec_load` sets `current_frame = None`
   and there is no API to re-render the resting Say/Menu/Screen/End frame
   without advancing. Android process death cannot return to the same line.
   Fix: pure frame reconstruction from anchor + loaded state (no effects,
   no seen-marking).
3. **Menu choice re-evaluates visibility at click time.** `Choose(index)`
   recomputes visible options; a management command or trigger between
   render and click silently remaps the index. Fix: stable option IDs in
   the frame and choice by ID against a stored snapshot (or invalidate the
   frame on any intervening mutation).
4. **Profile overwrite data loss.** `Engine` constructs an empty profile;
   `Save`/`save_profile` write it without requiring `load_profile` first.
   A shell that forgets the load wipes achievements/seen on first autosave.
   Fix: profile-loaded flag; refuse profile persistence over an existing
   on-disk profile that was never loaded (or auto-load on construct/attach).
5. **Backup rotation can destroy the newest/future save.** Rotation does not
   compare primary vs backup generations, and an unparseable future-version
   primary is overwritten by the next save from older code. Fix: rotate only
   when primary generation > backup generation; never overwrite an
   unparseable or future-version file in place — quarantine/refuse.
6. **StoryOnly redo wipes management changes.** Under
   `CheckpointPolicy::StoryOnly`, a management command after undo does not
   clear redo, so `Redo` restores the old future state and silently erases
   the management change. Fix: any successful mutation clears redo even when
   it records no checkpoint.
7. **No save-store lock.** Concurrent autosave + manual save can interleave
   generation check/rotation. Fix: in-process mutex around check+rotate+write
   (cross-process file lock if shells ever save from two processes).
8. **Panic boundary missing inside the runtime.** Docs assign `catch_unwind`
   to shells, but a panicking host handler/minigame leaves mode/session
   inconsistent for any embedder. Fix: catch at host/minigame dispatch,
   restore pre-step state, return a typed panic error. The FFI/JNI shim
   itself remains shell-phase work.

## B. Confirmed integration blockers for Marko's real game (design, not patches)

9. **Host queries do not exist.** Conditions cannot express
   `is_worn(actor, outfit)` (~439 sites in Marko's game). Fix is a design
   addition: pure registered query functions in expressions (typed args and
   return, deterministic, startup- and tools-validated), with built-ins such
   as `is_worn` / `is_owned` / `has_item`. Also: runtime startup validates
   only the manually declared `required_effects`; `Program` should expose
   used host effects and the runtime should union them automatically.
   (Tools already cross-check used effects against declarations.)
10. **Wardrobe model does not fit the real game.** Caps (128 outfits/actor,
    6 layers, 1024 items, 128 shop entries) are below Marko's numbers
    (197 outfits, 811 clothing items, 93 items, 9 models), and raising caps
    is not the fix: the model needs slots, mix-and-match equipped items,
    conflict/hide rules, and pose/model asset-variant resolution instead of
    ~1,773 duplicated outfit definitions. Ownership vs worn must become a
    policy the engine can enforce atomically (buy+equip+quest+reward as one
    transaction), not two disconnected catalogs.
11. **No shippable bundle.** `compile` emits a report, `pack` a manifest;
    there is no runtime bundle loader, no asset transcoding/tiers, and asset
    validation is type-blind (a background cue can point at audio; fake
    bytes pass). Project format is single-file JSON with a 16 MiB cap —
    Marko's 59k story lines / 63,794 i18n lines need chapter sharding and a
    measured span/parse cost at real scale, not assumptions either way.
12. **Content-compatibility policy missing.** Program content hash rejects
    all old saves after any structural edit; text edits under the same key
    are invisible to the hash (correct for i18n, but then save compatibility
    needs its own contract: anchor mapping, variable/catalog diff defaults,
    raw-pc legacy save migration). No Ren'Py importer exists yet; the narrow
    importer with stable IDs, source maps, and loud refusal remains the plan.
13. **Skip/auto semantics missing.** Shell-side Continue looping executes
    effects/triggers per line, clones state+profile per step, and pollutes
    rollback history. Skip must be an engine mode (seen/unseen policy, stop
    conditions, batched checkpoints). Autosave cost (full parses + fsyncs)
    needs header-peek generation checks and shell debounce, measured on the
    weak device (C51 class), with cold-start/PSS numbers.
14. **vn-ui / vn-media / vn-i18n / platform shells do not exist yet.**
    Known roadmap, not a surprise: Arabic i18n needs CLDR plurals, gender,
    BiDi isolation, bound placeholders; licensing text/owner/CLA still open
    before any external distribution.

## C. Mitigated or overstated — recorded so we do not chase ghosts

- **`advance()` atomicity:** true for direct `vn-story` users (choice
  effects apply before the target step can fail; retry double-applies).
  Through `Engine::step` it is already atomic — pre-state/story/profile/
  frame are restored bit-identically on any error, so no double charge.
  Fix the library contract anyway (transactional advance or an explicit
  runtime-only contract), but it is not a live money bug in the runtime path.
- **Step limit retry:** same mitigation; a failed step restores state, so
  retry does not re-apply Sets through the runtime. Menu effects not counting
  toward the limit is a minor accounting gap (host dispatch is capped).
- **Owned-variable collisions:** runtime startup does check disjointness
  across actor/world/sim catalogs. The real remaining hole is story `Set` /
  host handlers writing catalog-owned variables and bypassing invariants;
  startup/tools should reject story writes to owned vars.
- **Economy arbitrage / free restock / repeating triggers:** content-design
  responsibilities the engine currently permits. Worth validator warnings
  (cross-shop price inversion, ungated restock, trigger without
  edge/cooldown), not core correctness bugs.
- **Expression language ≠ Python** (truncating division, no and/or/not/in,
  uninitialized read is an error): intentional design. The importer must
  translate or loudly refuse these semantics; it must not silently reinterpret.
- **Performance at scale** (clone per step, full rollback copies, seen set,
  validate scans): unmeasured, neither proven fine nor proven broken. The
  acceptance gate below settles it with numbers.

## Acceptance gate before any wholesale conversion

One real chapter of Marko's game, with real assets, running headless and on
the weak Android device: legacy save loads, resume-after-process-death lands
on the same line, skip/rollback/redo behave, `is_worn` conditions evaluate,
cold start and PSS measured. Until that passes, Marko's working version
stays the shipping version and this repo is the clean core under repair.

## Proposed order

1. P0 bug round (A1–A8) with regression tests, via Neon, verified locally.
2. Host-query + wardrobe design discussion with Layla/Marko against real
   game data (439 `is_worn` sites; 9 models / 197 outfits / 811 items).
3. Bundle format + chapter sharding + asset typing/tiers; i18n arena design.
4. Scale fixture + weak-device measurements; skip/auto; autosave cost.
5. Ren'Py inventory, then narrow importer + legacy save migration.
6. Licensing text/owner/CLA before external distribution.
