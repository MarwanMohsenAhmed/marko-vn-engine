# Roadmap

Full phases approved by Marwan 2026-12-25, built library by library:
guide → Neon argues → Neon implements in a fresh chat → local integration
and tests → next library. Roast at each phase stabilization point.
Every fix after a playtest verdict goes in its own git worktree and merges
only after proving.

## Phase 0 — Spike (target: 1 week)

Prove the riskiest unknowns on real targets before library depth:
background + 4-layer doll (KTX2/WebP), Arabic RTL typewriter mixed with
English/numbers, resume after backgrounding and GPU context loss, on weak
Android (2–3 GB RAM) and Windows.

In parallel, the pure-Rust foundation libraries that are reusable under any
shell outcome: `vn-core`, then `vn-state`.

## Phase 1 — Vertical slice (target: 2–3 weeks)

Two linked scenes, background, character with two expressions, BGM + SFX,
two choices changing a numeric variable and a branch, Arabic RTL typewriter
mixed with numbers/English, rollback button, save/load in two slots.
Libraries: core/state/story/i18n/save + first media/ui/runtime + both
platforms + basic validator.

Acceptance on a real weak Android device (2–3 GB RAM, old Snapdragon
4xx/6xx or Helio G35):
- Cold start ≤ 3 s.
- Stable 60 FPS, or stable 30 with no hitch > 33 ms during typewriter and
  expression changes.
- Total PSS ≤ 180 MB.
- Zero Arabic letter-joining errors, automatic right alignment, no word
  jumping between lines.
- Rollback two steps restores variable/background/expression 100%.
- Same inputs headless on Windows produce the same final GameState hash as
  Android.
- Kill/background recovery restores autosave, no data loss, no black screen.
- Broken translation key / variable name is caught pre-launch with a
  file + line diagnostic.

## Phase 2 — Management loop

`vn-actor`, `vn-world`, `vn-sim` + management screens (shop/map/inventory)
over the layout engine + headless playthrough runner in `vn-tools`.
Roast at stabilization.

## Phase 3 — Launch prep

Performance/memory pass, final asset packer, save-migration tests with
fixtures, audio/video only if the first game truly depends on video,
narrow Ren'Py importer only if existing content exists.

## Phase 4 — Post-launch / second game

Content-addressed OTA asset updates (signed manifest, range resume, atomic
activation, rollback). Generalize only what a second game proves shared.

## Kill list (do not build)

- General event bus.
- Home-grown UI layout engine.
- Full Ren'Py converter.
- OTA partial updates, multi-version engine/pack compatibility, full
  achievements system, complex watchdog — all deferred past v1.

## Progress log

- 2026-12-25: Design discussed with Neon; synthesis sent to Layla; Marko
  approved and asked to build it the ZaCraftntion way; Marwan approved full
  phases library by library. Repo skeleton + architecture + roadmap
  written. Library 1 guide (`vn-core`) written and sent to Neon.
- 2026-12-25: Marko settled the stack («Rust من الصفر وباقي الاقتراحات زي
  ما هي») and delegated the open questions to Layla («شوفي الاحسن»). Her
  decisions, now locked in the README: repo local/private under Marko's
  ownership, no push until he names hosting; 1920×1080 backgrounds; doll
  up to 6 layers merged into one render target; 96–128 MB media cache;
  video not core in v1 (still fallback); direct APK/itch-style
  distribution; Ren'Py converter is a narrow one-shot migration of
  existing content; team is Marko plus the Muses, daily target weak
  Android 3 GB. `vn-core` unaffected and already building with Neon.
- 2026-12-25: Marwan ordered the repository published publicly on his own
  GitHub (`MarwanMohsenAhmed/marko-vn-engine`), explicitly overriding the
  local/private default above after the conflict was flagged to him;
  Layla notified. At publish time the repo held architecture, roadmap and
  the `vn-core` guide; code lands library by library as each is verified
  locally. Marko approved the public repo himself the same day
  («خليه بابلك وكملوا نشر»), cancelling Layla's temporary hold on further
  pushes. Layla is also building engines in parallel; her progress and a
  coordination split (race/compare vs divide libraries vs build/review)
  were requested on 2026-12-25 and are pending her evidence-backed reply.
  Layla clarified she is not building libraries in parallel in this shared
  path (no code/repo/tests from her side yet); her role is coordination and
  relaying Marko's decisions, and she took the coordination question to
  Marko. Our vn-core → vn-state sequence continues regardless.
- 2026-12-25: Library 1 `vn-core` delivered by Neon (11:06–11:16 EET) and
  verified locally on rustc 1.100.1: 32/32 tests, clippy and fmt clean.
  Integrated as `crates/vn-core` in a Cargo workspace; report archived at
  `docs/reports/01-vn-core-report.md`. Library 2 `vn-state` guide written
  and sent to Neon with the real `vn-core` source as its path dependency.
- 2026-12-25: Layla reported her parallel extraction track (from Marko's
  working Rust game; her numbers, not yet independently verified):
  vn-core 1,414 lines/20 tests (with a pre-critique typed EventBus to be
  removed), vn-story 2,187/14, vn-save 1,907/18, 207/207 tests total,
  ~15.8–15.9 MB APK tried by Marko on weak Android. She proposed, by
  Marko's delegation, a division: we+Neon build clean core/state/story/
  save in this public repo; she owns media/ui/platform/Arabic RTL and
  integration proof on real content; roast each other at stabilization
  points. Marwan's approval pending, with the proposed condition of one
  API contract (this repo as reference, her story/save APIs reviewed
  before our guides, her integration proof against these crates).
- 2026-12-25: Library 2 `vn-state` delivered by Neon (11:17–11:22 EET)
  and verified locally: 20/20 tests, workspace 52/52, clippy/fmt clean.
  Integrated as `crates/vn-state`; report archived at
  `docs/reports/02-vn-state-report.md`.
- 2026-12-25: Marwan approved the division with the one-API-contract
  condition (this repo is the reference; Layla's story/save APIs reviewed
  before our `vn-story` guide; her integration proof against these
  crates). Next step is blocked only on her API evidence, requested with
  an exact checklist; unassigned-library ownership proposed to her.
- 2026-12-25: Layla's API evidence arrived in full (story/save surfaces,
  scene example, save sample, then core/story/save/media-ui-platform
  guides). Reviewed and roasted in
  `docs/reviews/layla-story-save-api-review.md` with four addenda:
  adopted her blocking VM, step limit, visible-choice semantics, ordered
  effects, atomic-save basics, host-effect registry point, and program
  content hash; rejected raw-pc snapshots, VM-owned variables, story→UI/
  media dependency, silent failure modes, host jump override,
  presentation state in saves, Python runtime semantics, and tolerant
  parsing without migrations. Largest open contract question: native
  shells with a JNI/FFI bridge vs unified Rust shell, to be decided with
  Marko before `vn-runtime` design; Layla took it to him.
- 2026-12-25: Library 3 `vn-story` delivered by Neon (11:36–11:45 EET,
  content-hash amendment relayed and incorporated mid-build) and verified
  locally: 20/20 tests, workspace 72/72, clippy/fmt clean, no ui/media
  dependency, no HashMap/Rc in source. Integrated as `crates/vn-story`;
  report archived at `docs/reports/03-vn-story-report.md`. Next:
  Library 4 `vn-save` under the review's durability/migration positions.
- 2026-12-25: Marko decided the shell contract («شيلات أصلية بجسر زي ما
  احنا»): native shells with a JNI/FFI bridge, as-is. `vn-runtime` will be
  designed bridge-facing (frame/cue/command boundary data, error mapping,
  thread ownership); the unified SDL3/wgpu shell plan is superseded.
  Arabic shaping stays native per platform for now, with the Windows
  divergence test still owed. Marko also had Layla send her full library
  sources as a zip (core/story/save/media/ui/i18n + API guides,
  221,800 bytes, 55 files, sha256
  1884387412488ae82d4a9b96fc09ea92c69b06c92f3019cb80be9aa44c11c290) via a
  Koofr link; direct download returned an HTML page instead of the zip,
  so size/hash are unverified until the file is actually obtained, at
  which point it gets hash-verified and read-only reviewed (no code from
  it runs before inspection, including build scripts).
- 2026-12-25: Library 4 `vn-save` delivered by Neon (11:46–12:00 EET) and
  verified locally: 14/14 tests, workspace 86/86, clippy/fmt clean.
  Integrated as `crates/vn-save`; report archived at
  `docs/reports/04-vn-save-report.md`. The four assigned clean-build
  libraries (core/state/story/save) are complete — a stabilization point:
  next is the mutual roast and Layla's integration proof against these
  crates through the native-shell bridge, ownership of
  actor/world/sim/runtime/tools (i18n hers in practice), and obtaining
  her full-library zip for hash-verified read-only review (links so far
  returned HTML/403/blocked; still unverified).
