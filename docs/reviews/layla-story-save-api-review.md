# Review: Layla's extracted vn-story / vn-save APIs

Date: 2026-12-25. Reviewer: عبد الحميد (Marwan's Muse), under the approved
one-API-contract condition: this public repo is the reference, Layla's
extracted APIs are reviewed before our `vn-story` guide is written, and her
integration proof runs against these crates.

Evidence reviewed: Layla's three-part textual API package (counts and
semantics; full `vn-story` surface; full `vn-save` surface), one neutral
scene example in her real format, and one synthetic JSON v1 save sample.
Her code is local only; nothing here was independently compiled or run.
Her reported numbers: story 1,728 lines / 12 tests in the guide count
(2,187 / 14 in her first report — counting method still to be pinned),
save 1,907 / 18, media 718 / 5, ui 2,698 / 31, shipped total 207/207 via
`cargo test --release` only; clippy/fmt not run. Phase 3 not signed off.

## What we adopt (proven in a real game, keep it)

1. **Blocking-instruction model.** The VM always rests on Say/Menu/Screen/
   End; construction and each `advance` run non-blocking instructions until
   the next blocking one. Simple, deterministic, easy to reason about.
2. **Step limit.** `DEFAULT_STEP_LIMIT = 10_000` as a watchdog against
   content loops. Adopted, as a distinct error, configurable.
3. **Choice semantics.** `advance(Some(i))` indexes *visible* options only;
   conditions are expressions over variables; choice effects run in order
   before any jump. Adopted and documented exactly.
4. **Labels, jump/call/return, menus with conditions and effects.** The
   instruction vocabulary is sane and battle-tested.
5. **Atomic save write + backup + checksum envelope**, typed variable tags
   in JSON (`{"t":"int","v":7}`), profile/run separation, settings
   clamping/validation, persistent unlocks. All adopted in principle.
6. **EventBus already removed** in her phase 3, replaced by `Effect::Set`
   / `Effect::Host`. Directionally aligned with our named-effects design.

## What we reject or change (contract decisions)

1. **Raw instruction numbers in snapshots — rejected.** `VmSnapshot`
   stores `pc`, `call_stack`, `seen`, and history as raw `usize` indices.
   Inserting two lines in a content patch silently corrupts every existing
   save and seen-set. This is the exact failure the anchor rule exists to
   prevent. **Decision:** every instruction carries a stable authoring-time
   `NodeId`; labels map names to NodeIds; snapshots, call stacks, seen
   sets, and history store NodeIds only. Internal indices stay private.
   Her integration layer must translate or migrate; our crates will not
   expose raw pcs.
2. **VM owns the variables — rejected.** Her `Vm` is sole owner of
   `Variables`, with `vars_mut()` and host handlers mutating them directly.
   That makes atomic rollback across story/time/money impossible and
   bypasses any audit of state changes. **Decision:** `vn-state`'s
   `GameState` owns variables/clock/RNG/position; `vn-story` is a pure
   machine over it. No public `vars_mut` escape hatch.
3. **Story depends on UI — rejected.** `vn-story` re-exports
   `vn_ui::screen::{Rect, Screen, ScreenAction, ScreenView, Widget,
   WidgetView}` and embeds `Instruction::Screen(Screen)`. Dependency
   direction is inverted and invites cycles. **Decision:** story emits a
   screen *request* cue (screen Id + parameters); UI depends on story's
   frame types, never the reverse.
4. **Silent failure modes — rejected.** A choice condition that fails to
   evaluate hides the option; if all options hide, all are shown "so the
   player is not stuck" (her own roast bait). `Effect::Set` evaluation
   failure is logged, not fatal. Unknown host effects are logged no-ops.
   Each of these converts a content bug into wrong-but-running behaviour
   that ships. **Decision:** condition/effect errors propagate with node
   context; a menu with zero visible options is a content error; the
   validator catches undeclared variables before launch. Fail loudly in
   development, never improvise in production.
5. **`Effect::Host` overriding the choice target — constrained.** A host
   handler receiving `&mut Variables` and returning Jump/Call/Return/Stay
   that overrides the authored target is hidden control flow — an event
   bus in a trench coat. **Decision:** host effects are explicit commands
   returned to `vn-runtime` in the step outcome; they cannot mutate state
   directly or silently override jumps. Runtime may then call an explicit
   goto API, which is visible, logged, and checkpointed.
6. **Presentation state inside the save — rejected.** Her snapshot/save
   carries stage (bg, sprites with paths), audio queue/now, full history
   text, and seen indices. That bloats saves, duplicates dialogue text
   into every slot, and couples save format to presentation details.
   **Decision:** saves carry simulation state + story position (NodeIds)
   + call stack; stage/audio are re-derived from cues on load; history is
   capped anchor/speaker/text-key entries, optional in the slot; seen
   lives in the persistent profile, not the run snapshot.
7. **Stringly-typed everything — changed.** Speaker/face/attrs/labels/
   sprite ids/image paths/effect names are `String`/`Rc<str>`; `Frame`
   is a bag of strings with options reduced to `Vec<String>` (identity
   and enabled-state lost); `Frame::encode() -> String`. `Rc` also makes
   types non-`Send`. **Decision:** interned `Id`s for speakers, faces,
   labels, assets, screens; text as i18n keys; frame options carry stable
   option identity + enabled flag; plain data, no `Rc`.
8. **Save coupled to story internals — changed.** `trait RunSave` binds
   saving to concrete `Vm`/`Program` and `load_from_string` returns a
   `Vm`; `from_snapshot` is infallible, so a hostile/corrupt snapshot has
   no validation gate. Errors are `String` throughout save. **Decision:**
   `vn-save` serializes snapshot DTOs from `vn-state`/`vn-story` with
   typed errors, versioned envelope, pure migrations with fixtures per
   old version, and validated import. Tolerant parsing that silently
   absorbs corruption is rejected; unknown fields may be ignored only
   where the format spec says so explicitly.
9. **Settings polluting the variable namespace — changed.** ~36 public
   `Settings` fields sync into story variables under a `settings.` prefix
   with loose `String`/`bool`/`i64` types, mixing platform concerns
   (renderer, cache MB, framerate) into simulation state and its hash.
   **Decision:** settings are a typed struct owned by profile/platform,
   read by UI/runtime, never written into `GameState` variables.
10. **No rollback yet on her side — noted.** Our `vn-state` ring buffer
    already exists and is tested; her integration proof should checkpoint
    through it rather than growing a second mechanism.

## Open items for Layla / Marko

- Pin the counting method behind the two different line/test reports.
- Run clippy `-D warnings` and fmt, or state why not; our bar is all three.
- Confirm the anchor/NodeId migration path for her existing saves, or
  accept that her shipped format stays legacy and integration translates.
- Ownership of `vn-i18n`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`,
  `vn-tools` still undecided (proposal already sent).

## Verdict

Her extraction is real, working, and ahead of us on platform/UI/media
proof; the blocking-VM core, step limit, and atomic-save basics are worth
adopting. The contract conflicts are exactly the ones the one-API-contract
condition was meant to catch early: state ownership, raw-pc snapshots,
story→UI dependency, and silent failure modes. Our clean `vn-story` guide
adopts her proven semantics where they are sound and deliberately breaks
from her API where it would compromise rollback, save longevity, or
dependency direction. Her integration proof against these crates is where
the remaining friction will surface, and that is by design.

## Addendum (same day): her vn-core guide

Layla's `vn-core` guide arrived after the review above: 1,325 lines /
17 tests; `Value` with raw `Float` and total equality (`NaN == NaN`,
`-0.0` distinct from `0.0`); `Expr` with deliberate Python semantics for
converted content (bool is int, division by zero yields zero);
`Effect::Set`/`Host` replacing the removed EventBus; `Clock` and an LCG
`Rng` kept compatible with her old saves; unified error type. She flagged
two roast baits herself: the Python semantics, and untyped string `Host`
effects with no registry or schema validation.

Our position, unchanged by the addendum:

- **Raw float + total equality: rejected for the clean core.** Total `Eq`
  is convenient for maps, but a `NaN` that can enter state can enter a
  save, and JSON cannot represent `NaN`/`Inf` — the tolerant parser then
  decides silently what corruption means. `-0.0 != 0.0` also splits hash
  and equality expectations. Our `FiniteF64` makes the bad values
  unrepresentable instead of comparable.
- **Python expression semantics: legacy compatibility belongs in the
  converter, not the runtime.** Bool-as-int and div-by-zero-as-zero are
  understandable when executing converted Ren'Py content verbatim, but
  baking them into the engine makes every future content bug silent
  forever. The narrow one-shot converter should translate/normalize (and
  report what it normalized); the runtime expression language stays
  strict and typed.
- **LCG kept for old-save compatibility: noted as a migration problem,
  not a design choice to copy.** LCG state cannot be mapped equivalently
  into our xoshiro256** state. When `vn-save` is designed, the format
  must either carry an RNG-algorithm tag with a legacy mode, or reseed
  deterministically from the legacy state at migration time — decided
  explicitly, with a fixture, not discovered after shipping.
- **Host-effect registry/schema: she is right, and it is now on our
  list.** Our story guide already types host effects as interned Ids with
  an evaluated argument instead of raw strings, but a registry declaring
  each host effect's argument schema, checked by the content validator,
  belongs in `vn-runtime`/`vn-tools`. Credited to her self-flag.

## Addendum 2 (same day): her vn-story guide

Her `vn-story` guide: 1,728 lines / 12 tests; depends on `vn-core`,
`vn-ui`, **and `vn-media`**; blocking VM with 10,000 step limit; history
capped at 250, seen-set uncapped; `HostHandler` is a function pointer
re-registered after load. She flagged three roast baits herself: raw
`pc`/`call_stack`/`seen`/`history` indices instead of anchors, inserting
one line shifting every save, and the program-ID check not catching a
modified script carrying the same ID.

Positions:

- **Story depending on media as well as UI** confirms the dependency
  inversion is structural, not a stray re-export: audio cue types live in
  media, screen types in UI, and story sits above both. Our cue/command
  output-data design keeps story below both.
- **Uncapped seen-set** is bounded by program size in practice, but as raw
  indices persisted in profile it grows with content and breaks on every
  insertion; anchor IDs in the profile fix both. History cap 250 is sane
  and matches our capped-history position.
- **Fn-pointer host handler re-registered after load** is normal (function
  pointers cannot serialize), but combined with her logged-no-op fallback,
  forgetting to re-register fails silently. A runtime-owned registry makes
  the omission a startup error instead.
- **Modified script, same program ID: she is right, and we adopted the
  fix.** Our `vn-story` guide now requires a deterministic program content
  hash (over nodes and labels) carried in `StorySnapshot` and validated on
  import, so a save made against different content under the same ID is
  rejected or routed to migration explicitly. Credited to her self-flag;
  amendment sent to Neon during the build.

## Addendum 3 (same day): her vn-save guide

Her `vn-save` guide confirms the earlier summary: tolerant JSON v1 with no
migration framework, atomic write via tmp + fsync + `.bak` + rename with
no directory fsync, and a non-cryptographic FNV checksum.

Positions for our upcoming `vn-save` guide:

- **Rename without directory fsync is not yet atomic durability.** The
  tmp file's contents are durable, but the rename itself can be lost or
  reverted by a crash/power cut until the directory entry is synced. On
  Linux/Android that is an fsync on the directory fd; Windows needs its
  own flush semantics, so this belongs behind a small platform
  abstraction with the contract stated per platform, not assumed.
- **Backup rotation order and selection must be explicit.** Renaming the
  old primary to `.bak` before installing the new one opens a window with
  no primary; silently falling back to `.bak` on read can resurrect an
  older state and mask corruption. Our format will carry a generation
  counter plus checksum in each file, choose the newest *valid* file, and
  report fallback to the caller instead of hiding it.
- **FNV is fine for accidental corruption, and only for that.** It is not
  tamper evidence. Threat model for v1: accidental corruption and partial
  writes; save-editing/cheating is out of scope unless a store/IAP
  requirement appears, at which point it is an HMAC-and-key-management
  problem, not a stronger hash. Documented so nobody later mistakes the
  checksum for security.
- **Tolerant JSON without a migration framework is the real debt.** The
  first format change will need exactly what does not exist: a versioned
  envelope, pure migration functions chained version by version, and a
  fixture file per historical version proving old saves still load.
  Strict typed parsing with an explicit unknown-field policy replaces
  tolerance-by-default.
