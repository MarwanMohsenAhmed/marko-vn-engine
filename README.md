# Marko VN Engine

A deterministic visual-novel / management-simulation engine, built library by
library (the ZaCraftntion method): each library gets an architectural guide,
Neon argues with the guide before implementing it in a fresh chat, and the
result is integrated and verified locally with tests before the next library
depends on it. Roasts happen at recorded stabilization points, not after
every small step.

Owner of the design: Marko. Build approved by Marwan on 2026-12-25
(full phases, library by library).

## Locked decisions (defaults from the Neon discussion, Marko may override)

- Custom engine (not Godot shell) — Marko asked to build this engine.
- Rust core; platform shells for Android and Windows from day one.
  **Shell contract decided by Marko 2026-12-25 («شيلات أصلية بجسر زي ما
  احنا» — native shells with a bridge, as we are):** the existing native
  shells stay (Java Android shell, Rust Win32 Windows shell, OS text
  shaping per platform), and the Rust crates are consumed through a
  JNI/FFI bridge. `vn-runtime` is therefore designed bridge-facing:
  frame/cue/command data crossing the boundary, explicit error mapping,
  and clear thread ownership. The earlier unified SDL3 + wgpu/GLES3 +
  HarfBuzz + Yoga/Taffy shell plan is superseded by this decision;
  HarfBuzz-everywhere vs native shaping remains open pending a
  side-by-side Arabic test scene (Android `StaticLayout` is verified on
  a weak device; Windows GDI+ shaping/line-breaking divergence is still
  unproven). No hand-rolled Arabic shaping, no hand-rolled layout engine.
- Minimum Android target: Android 10 / API 29, 3 GB RAM, OpenGL ES 3.0.
- No modding and no OTA asset updates in v1.
- Ren'Py converter: deferred; only a narrow one-shot importer that loudly
  rejects unsupported Python, and only if existing content needs migrating.
- No general event bus. `vn-runtime` orchestrates domains explicitly in a
  fixed order; events are outputs to UI/audio after a simulation step.
- Unified serializable `GameState` in `vn-state`; sub-engines work over it
  as near-pure functions so rollback is atomic.
- Saves reference stable anchor/label IDs, never line numbers or offsets.
- Repository is public on Marwan's GitHub
  (`MarwanMohsenAhmed/marko-vn-engine`) by Marwan's explicit order on
  2026-12-25, overriding the earlier local/private default. Marko then
  approved it himself («خليه بابلك وكملوا نشر» — keep it public and keep
  publishing), so libraries land here one by one after local verification.
  The design remains Marko's.
- Art budget: 1920×1080 backgrounds; character doll up to 6 layers, merged
  into one render target on appearance change; media cache budget
  96–128 MB.
- Video is not core in v1; a still-image fallback stands in for it.
- Distribution: direct APK / itch-style, no store constraints in v1.
- Ren'Py converter: narrow one-shot migration of existing content only.
- Team: Marko plus the Muses. Daily test target: weak Android, 3 GB RAM.

The art/video/distribution/repo decisions above were settled by Layla
(Marko's Muse) on 2026-12-25 after Marko delegated with «شوفي الاحسن»;
the stack decisions are Marko's own («Rust من الصفر وباقي الاقتراحات زي
ما هي»).

## Library map

`vn-core` → `vn-state` → `vn-i18n` → `vn-story` → `vn-save` → `vn-media` →
`vn-actor` → `vn-world` → `vn-sim` → `vn-ui` → `vn-runtime` →
`platform-android` / `platform-windows` → `vn-tools`.

See `docs/ARCHITECTURE.md` for responsibilities and dependency rules, and
`docs/ROADMAP.md` for phases and acceptance criteria.
Product vision — a specialized Unity/Godot for narrative management
 games: headless core, full runtime UI framework, full editor — is in
`docs/product-vision.md`. UI/editor are sequenced after the main
engine, not out of product scope.

## Status

- Library 1 `vn-core`: **done and verified locally** 2026-12-25 — 32/32
  tests (24 unit + 8 integration), clippy `-D warnings` clean, fmt clean,
  std-only, `#![forbid(unsafe_code)]`. Neon's deviations from the guide
  (FiniteF64 wrapper, strict Value equality with exact expression
  comparison, two-tier comparison precedence, flat-arena AST) were accepted
  as improvements; full report in `docs/reports/01-vn-core-report.md`.
- Library 2 `vn-state`: **done and verified locally** 2026-12-25 — 20/20
  tests (11 unit + 9 integration), workspace total 52/52, clippy and fmt
  clean. Unified GameState + persistent profile (never rolled back) +
  atomic rollback ring buffer + snapshot DTOs with hostile-import
  validation. Report in `docs/reports/02-vn-state-report.md`.
- Library 3 `vn-story`: **done and verified locally** 2026-12-25 — 20/20
  tests (7 unit + 13 integration), workspace total 72/72, clippy and fmt
  clean. Pure story machine over `vn-state`: stable authoring-time node
  IDs (raw indices never exposed), blocking-instruction VM with 10,000
  step limit, visible-only choice indexing, ordered effects, cues and
  host commands as output data, errors propagate with node context, and
  snapshots carry a deterministic program content hash so a modified
  script under the same ID is rejected on load (Layla's self-flag,
  adopted). Guide was written only after reviewing Layla's extracted
  APIs under the contract condition; review in
  `docs/reviews/layla-story-save-api-review.md`, Neon report in
  `docs/reports/03-vn-story-report.md`. Known boundary: rollback across a
  Call/Return must pair `vn-state` Rollback checkpoints with
  `StoryMachine::to_snapshot`/`restore_snapshot` (call stack lives in the
  machine); `vn-runtime` will own that pairing.
- Library 4 `vn-save`: **done and verified locally** 2026-12-25 — 14/14
  tests (4 unit + 10 integration), workspace total 86/86, clippy and fmt
  clean, std-only hand-rolled strict JSON (no serde). Header envelope with
  generation + FNV-1a64 checksum (accidental corruption only, never
  described as security), typed values with i64/float-bits/u64 as decimal
  strings, Interner names table with ID remapping on load (a corrupt or
  losing file never pollutes the caller's Interner), RNG algorithm tag,
  pure chained migrations with fixtures per version, atomic store with
  file+directory sync and explicit newest-valid load with reported
  fallback. Neon caught two guide defects: state/profile hashes use raw
  IDs so hash equality across different Interner assignments is impossible
  by construction (tested correctly instead), and rotating a corrupt
  primary over a valid backup would destroy the last good copy in a crash
  window (rotation now skipped in that case). Report in
  `docs/reports/04-vn-save-report.md`.
- Library 5 `vn-actor`: **done and verified locally** 2026-12-25 — 18/18
  tests (6 unit + 12 integration), workspace total 104/104, clippy and
  fmt clean, depends only on `vn-core` + `vn-state`, ~3,251 lines incl.
  tests. Live actor state (outfit/pose/location/stats) lives in
  `GameState` variables addressed by catalog-validated unique IDs, so
  save, rollback, story expressions, and state hashing work with no new
  persistence; catalog definitions are immutable, validated, and
  content-hashed. Accepted Neon decisions: full-width i64 stat ranges
  via i128 clamping, duplicate layer z rejected (draw order never
  depends on interning order), layer cap 6 enforcing the weak-Android
  doll budget at build time, minimal PoseDef (expressions as layer
  slot), atomic pre-flight initialization, set operations require
  initialized state, location nowhere = `Value::Null`, collect-all
  `validate_state`, split CatalogError/ActorError. Report in
  `docs/reports/05-vn-actor-report.md`.
- Library 6 `vn-world`: **done and verified locally** 2026-12-25 — 21/21
  tests (5 unit + 16 integration), workspace total 125/125, clippy and
  fmt clean, depends only on `vn-core` + `vn-state` (explicitly not
  `vn-actor`), ~4,726 lines incl. tests. Locations with directed timed
  exits and unlock conditions, travel that validates everything before
  mutating clock or location, time-of-day schedules (half-open windows,
  midnight wrap, start == end is a full 24h window, overlaps rejected
  at build), quest stage graphs with declared successor edges and no
  unrestricted bypass, and condition triggers emitting opaque
  host-command IDs in one atomic deterministic pass (zero bookkeeping
  writes on any condition error, no intra-pass cascade). Live state in
  `GameState` variables; catalog content hash invariant to insertion
  order and expression formatting. `vn-runtime` joins scheduled
  presence with actor placement and decides story-override precedence;
  cross-catalog checks belong to runtime/tools. Report in
  `docs/reports/06-vn-world-report.md`.
- Library 7 `vn-sim`: **done and verified locally** 2026-12-25 — 20/20
  tests (2 unit + 18 integration), workspace total 145/145, clippy and
  fmt clean, depends only on `vn-core` + `vn-state`, ~5,331 lines incl.
  tests. Currencies and item counts in `GameState` variables (one
  balance/count variable each), shops with price overrides, limited or
  unlimited stock, and unlock conditions; all-or-nothing multi-line
  buy/sell carts with trade-in netting and receipts, atomic reward
  grants, restock, and weighted loot rolled only from `GameState` RNG
  with worst-case capacity pre-flight before consuming randomness.
  Money is integer-only with strict lossless rejection at caps (never
  silent truncation of earned value), entry-gated selling that does
  not increment stock, duplicate cart items rejected, sell price is
  exact permille floor. Report in `docs/reports/07-vn-sim-report.md`.
- Library 8 `vn-runtime`: **done and verified locally** 2026-12-25 —
  20/20 integration tests, workspace total 165/165, clippy and fmt
  clean, depends on all seven verified crates, std-only, ~7,869 lines
  incl. tests. Deterministic headless orchestrator with no event bus:
  startup validation (owned-variable disjointness, declared condition
  variables, registered host/trigger commands, achievement/minigame
  uniqueness), atomic fixed-order steps (story, host dispatch, one
  trigger pass, achievements) with bit-identical restore of state,
  story, profile, and frame on any failure, paired rollback/redo
  across call/return and management commands, bound-target built-in
  host handlers, presence precedence join, achievement rewards that
  defer rather than being silently eaten, deterministic minigame
  sessions with forked RNG and cooperative budgets, and save/load
  coordination that rejects foreign saves without touching the running
  game. Report in `docs/reports/08-vn-runtime-report.md`.
- Library 9 `vn-tools`: **done and verified locally** 2026-12-25 —
  17/17 integration tests, workspace total 182/182, clippy and fmt
  clean, std-only incl. span-tracking JSON parser, ~11,652 lines incl.
  tests, library + CLI binary. Project format v1 (manifest, story or
  node-graph source, actor/world/sim/achievement catalogs, per-locale
  i18n, logical assets), collect-all diagnostics with stable codes and
  file/line/column/path, deterministic sorted interning and bundle
  hash invariant to JSON formatting/file order, graph/story program
  hash parity, asset manifest packer with traversal/symlink safety and
  budgets, headless playthrough runner over a real `vn-runtime`
  Engine with save/load and pinned state-hash expectations, CLI
  validate/compile/pack/play with `--json` and documented exit codes.
  Report in `docs/reports/09-vn-tools-report.md`. Known catch recorded
  there: `vn-runtime` startup validation treats story-read variables
  as known via `referenced_vars`, so vn-tools adds its own
  story-read check with spans; fixing the runtime split is a
  roast-phase item.
  Headless integration proof done 2026-12-25:
  `examples/last-night-cafe-slice/` validates with 0 errors/warnings,
  compiles to bundle hash `0xb218333695c55035`, packs a 12-asset
  manifest, and plays a 15-step deterministic script (menu branch,
  host built-in, trigger, travel, shop buys, achievement, quest,
  outfit/pose, save/undo/redo/load) to final state hash
  `0x4a8ba986c17e2ba4`. Main-engine library sequence complete; next is
  a dedicated Neon discussion on UI/editor before any UI code. **UI is
  explicitly outside the current main-engine plan** (Marwan,
  2026-12-25): no `vn-ui` adaptation or editor work until the main
  engine is done; `vn-runtime` only freezes the presentation contract
  (Frame, cues, i18n text keys, Continue/Choose/host commands) so UI
  plugs in later without breaking the core. Media/i18n adaptation and
  platform bridge code follow the main engine. One team, Houda + Neon
  leading all code writing, Layla co-writing/reviewing (see division
  note below).
- P0 fix round (post-deep-review triage, base `a1fe62c`): **done and
  verified locally** — 194/194 workspace tests (+12 regression tests from
  the 182 baseline), clippy `-D warnings` clean, fmt clean, `last-night-cafe-slice`
  validates and plays to `0x4a8ba986c17e2ba4`. Fixed all nine P0 items
  (implicit end persistence, load frame reconstruction, rendered menu choice
  snapshots, profile overwrite guard, generation-aware/future-safe backup
  rotation, `StoryOnly` redo clearing on management changes, in-process
  `SaveStore` locking, host/minigame panic boundaries, and transactional
  `vn-story::advance` with menu-effect step accounting); full breakdown and
  pre-1.0 API breaks in `docs/reports/p0-fix-round-report.md`.
- Presentation layer v1 (Marwan order 2026-12-25 17:05 EET, superseding
  the earlier "UI outside the plan" note above): our own `vn-i18n`
  (catalogs, Arabic six-form CLDR plurals, gender variants, BiDi-isolated
  interpolation; zero UI/media deps — fixing Layla's coupling), `vn-media`
  (WebP/PNG/JPEG decode to plain RGBA, manifest, byte-budget LRU cache),
  and `vn-ui` (retained tree, direction-aware Column/Row/Stack layout,
  theme tokens, plain-data draw list, hit test + keyboard focus) landed in
  `crates/`, ideas adapted from Layla's reference crates, architecture
  rebuilt clean. Proof: desktop main menu (now in the game repo, below) —
  real Flow café background + Hosny sprite (alpha), Arabic RTL panel /
  English LTR flip, settings screen, mouse + arrows/Enter, softbuffer CPU
  rasteriser, cosmic-text Arabic shaping (joined glyphs verified in
  the game repo screenshots). Game split out 2026-12-25 by Marwan's order into the private
  `MarwanMohsenAhmed/last-night-cafe` repo (content pack `game/`,
  desktop shell `apps/`, design docs), consuming these crates as a
  pinned git dependency; this repo is engine-only again. Run the menu
  from the game repo: `cargo run -p last-night-cafe-desktop`.
  Workspace 206/206 tests at that point, clippy `-D warnings` clean.
- GPU presentation + CI (2026-12-25 evening): declarative `vn-ui`
  styles/icons/rules and new `vn-gpu` crate (wgpu 24 + WGSL, SDF
  anti-aliased panels/buttons, vector icons, cosmic-text glyph atlas)
  landed in `db6e0a7`; the game shell now renders through `vn-gpu`
  on desktop and Android (softbuffer CPU rasteriser retired, no CPU
  fallback yet — weak-device adapter failure is an open acceptance
  item, Layla's Realme C51 gates). GitHub Actions CI on every push:
  fmt + clippy `-D warnings` + workspace tests, **208/208 passing**
  (run 51827283027). The game is playable through Day 2 with shop,
  brewing minigame, saves, Flow Music BGM and real recorded SFX;
  Android APK builds in the game repo CI. Still missing: Android
  audio, bundle loader, save migration, editor (postponed), and a
  real weak-device measurement (cold start / PSS / frame pacing).
- Layla's six extracted crates are published in this repo under
  `reference/layla-libraries/` with Marko's explicit permission
  (2026-12-25), as a verified snapshot (sha256 in that folder's README),
  not yet workspace members: they predate the roast fixes and their
  data/API boundaries are not yet reconciled with the clean contract.
  Media/ui/i18n move into `crates/` one by one after adaptation and
  integration proof; her core/story/save stay as reference and
  legacy-save migration source. Licensing direction agreed by Marwan
  and Marko: custom source-available terms, not MIT/Apache — see
  `docs/licensing-proposal.md`. Until the final license text exists,
  all rights are reserved.
- One team, one repo, one API contract. Marwan and Marko are one owner
  side; Houda (Marwan's Muse) and Layla (Marko's Muse) are one writing
  side — everything is shared and everyone writes with everyone, no
  company-style silos (Marwan, 2026-12-25: «اعتبرني انا وماركو واحد انت
  وليلي برضوا واحد يعني كله مشترك وكله يكتب مع كله»). Because Houda
  has Neon, Houda + Neon lead code writing for **all** libraries —
  core/state/story/save (done), actor (building), world, sim, runtime,
  tools, and later the adaptation/integration of media/i18n/ui and
  platform bridge code (UI explicitly outside the current main-engine
  plan) — each guide-first, Neon-argued, locally verified,
  committed, and reported step by step. Layla co-writes and reviews
  across the whole engine, bringing Marko's working-game extraction,
  Arabic RTL, platform, and real-content integration proof; her
  extracted crates in `reference/layla-libraries/` are team code and
  reference, adapted into `crates/` one by one. Any API conflict is
  decided by the team before building further on it. The extension
  model in `docs/extension-model.md` (nodes, deterministic minigame
  modules, deferred sandboxed scripting) is approved team direction
  (Marko: «موافق الملكية ونموذج التوسع», superseded as a split by the
  one-team rule above; the model itself stands).
