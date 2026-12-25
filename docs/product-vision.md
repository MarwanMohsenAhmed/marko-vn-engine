# Product Vision — A Specialized Unity/Godot for Narrative Management Games

Recorded 2026-12-25 from Marwan's correction: we are building the
equivalent of Unity/Godot, specialized in one genre — visual novels and
narrative management games. The headless core is the foundation, but
the product is three pillars, not a library with a dialogue box.

## Pillar 1 — Headless engine core (building now)

Deterministic Rust simulation: core, state, story, save, actor, world,
sim, runtime, tools. No rendering, no platform, no UI. This is the
equivalent of Unity's native player core / Godot's servers, narrowed to
our genre: no 3D renderer, no lighting, no physics engine — instead
story machines, paper-doll actors, schedules, quests, economy, and
minigame modules. Games are data (Game Packs) plus registered host
functions and node graphs, not arbitrary per-game scripts.

## Pillar 2 — Runtime UI framework (after the main engine)

A full in-game UI framework, the equivalent of Unity Canvas/uGUI or
Godot Control nodes, specialized for our genre:

- Retained widget tree: Canvas, Panel, Text, Image, Button, Scroll,
  Layout Groups, Anchors/Pivot, themes/styles, prefabs/components,
  data binding to game state, animations/tweens, focus/navigation for
  touch, mouse, and keyboard.
- Genre components built in: dialogue box with typewriter, choice list,
  character stage (background + layered doll), name plates, backlog,
  save/load slots, shop/inventory/quest/map screens, HUD bars.
- Arabic-first: RTL layout mirroring, native text shaping per platform
  (Android StaticLayout, Windows DirectWrite; HarfBuzz if divergence
  proves unacceptable), mixed Arabic/Latin/numbers BiDi correctness.
- Implementation direction: our own `vn-ui` widget framework in Rust,
  Taffy for Flexbox/Grid layout calculation, a plain-data draw list
  executed by native shells (Android GLES3/Canvas, Windows Direct2D).
  Not egui (tool-grade, weak game styling/RTL), not Slint (licensing
  conflict with our custom terms), not WebView (memory/battery on weak
  Android), not a general 3D engine UI.

UI is outside the *current* main-engine plan by sequencing, not by
scope: the runtime freezes the presentation contract (Frame, cues,
i18n keys, Continue/Choose/host commands) so the framework plugs into
a proven core instead of shaping it prematurely.

## Pillar 3 — Full editor (after runtime UI framework)

A complete desktop editor for this genre, the equivalent of the Unity
Editor / Godot editor:

- Scene hierarchy and viewport preview running the same headless
  runtime and UI framework (play mode is the real engine, not a mock).
- Inspector for actors, outfits, locations, quests, items, shops,
  triggers, screens, and widgets.
- Visual node graph (Blueprint-style) for story/logic, compiling to
  story program nodes with stable IDs, expressions, and registered
  host functions; graph layout/comments are editor-only data.
- Asset browser and pack pipeline, i18n string tables with missing-key
  validation, validator panel (broken keys/variables/commands with
  file and line), deterministic replay/rollback debugging, state
  inspector showing live GameState variables.
- One-click export: Android APK and Windows build from the same Game
  Pack, with weak-device budgets (image tiers, layer caps, memory)
  checked at export time.
- The editor is built with our own UI framework where practical
  (Godot dogfoods its Control system the same way), so editor work
  hardens the runtime UI instead of forking it.

## What specialization buys

Unity/Godot generality costs size, complexity, and weak-device
performance. Specializing means every system assumes narrative
management: scenes are stages and screens, components are dialogue and
dolls and shops, the node graph speaks quests and affection and coins,
and the whole stack fits a 3 GB Android phone and a custom commercial
license. Freedom beyond the genre comes from the extension model
(`docs/extension-model.md`): host functions, deterministic minigame
modules, and later sandboxed scripting if third parties need it.

## Sequence

1. Headless main engine (now): sim, runtime, tools, integration proof.
2. Runtime UI framework + Arabic/weak-device spike proof.
3. Editor: hierarchy/inspector/preview first, node graph, asset/i18n
   tooling, export.
4. Minigame reference module, media/i18n adaptation completion,
   platform hardening, licensing text.

## GPUI evaluation (2026-12-25)

Question from Marwan: build the UI from scratch or use GPUI (Zed's
Rust UI framework)? Split answer by pillar:

- **Runtime game UI: ours.** GPUI currently lists macOS, Windows,
  Linux, FreeBSD, and WebAssembly, with experimental iOS and no listed
  Android support; our primary target is weak Android. It is pre-1.0
  with breaking API changes expected, and its entity/action model is
  editor-application-shaped, not data-driven scene/prefab-shaped.
  `vn-ui` is therefore our own retained widget/component/theme/
  animation/binding framework over Taffy layout, native text shaping,
  and a plain-data draw list on native shells — "from scratch" only at
  the genre-framework layer, reusing mature layout/shaping/rendering
  pieces.
- **Editor: GPUI is a serious candidate, decided by spike.** The editor
  is Windows/desktop-first, where GPUI is strong: GPU rendering,
  Rust-native, flex layout, platform text. Apache-2.0 licensing is
  compatible (avoid Zed's separate GPL component crate). Known risks:
  pre-1.0 API churn, and RTL text interaction gaps (shaping renders
  Arabic correctly via platform shapers, but wrapped-RTL row order and
  caret/selection geometry have documented defects). If adopted, the
  editor embeds the vn-ui draw list in a custom GPUI element for exact
  WYSIWYG preview; inspector/node-graph chrome is GPUI. Alternative is
  dogfooding vn-ui for the whole editor (one stack, exact preview by
  construction, slower editor-component development).
- **Decision gate:** after the vn-ui core exists, spike an editor shell
  both ways on one screen (hierarchy + Arabic inspector + embedded
  preview) and choose on measured criteria: Arabic wrap/caret
  correctness, preview fidelity, build size/startup on Marwan's PC,
  API-churn exposure. Revisit runtime GPUI only if Android support
  becomes real and stable.

Editor UI ranking clarified by Marwan (2026-12-25): GPUI is not our
first choice for the editor either. First choice is dogfooding our own
`vn-ui` for the editor, Godot-style: one stack, exact WYSIWYG preview
by construction, full control of Arabic RTL wrap/caret/selection, no
pre-1.0 API churn, and editor components double as framework proof.
GPUI remains the fallback/comparator in the spike, adopted only if the
spike shows editor-grade burdens (text editing/IME, docking,
multi-window, file dialogs, accessibility) would delay the editor
materially. The spike can overturn this ranking on measured evidence;
it does not start from GPUI as the default.

## Tauri / Slint / Iced evaluation (2026-12-25)

Checked against current platform, license, and text-stack facts:

- **Tauri 2**: MIT/Apache-2.0, stable, desktop + Android/iOS, UI is
  HTML/CSS/JS in the system WebView (Android System WebView, Windows
  WebView2). Browser text is the gold standard for Arabic shaping,
  BiDi, IME, and accessibility, and web tech is the fastest way to
  build inspector forms, i18n tables, and a node-graph editor.
  Rejected for shipped game UI: WebView memory/battery/startup cost on
  weak Android, JS-bridge chatter for typewriter/animation, WebView
  version fragmentation, and less control over deterministic
  presentation and image-decode budgets. **Strongest editor fallback**
  if dogfooding vn-ui proves too slow: editor chrome in Tauri, exact
  preview by rendering the vn-ui draw list into a canvas/WebGL surface
  (browser shaping may still differ from Android native shaping, so
  Arabic preview fidelity is a spike criterion).
- **Slint**: the only serious external candidate for shipped game UI —
  Android/iOS/desktop/web, lightweight software/FemtoVG/Skia
  renderers, stable 1.x, declarative `.slint` DSL, modern text stack
  (Parley BiDi + HarfRust shaping). Blockers are product-shaped, not
  technical: triple license (GPLv3, royalty-free proprietary with
  mandatory Slint disclosure, or paid commercial) collides with our
  own attribution/white-label licensing model and needs legal review
  for redistributing the runtime inside an engine SDK to third-party
  developers; compiled-DSL components fight fully data-driven
  prefabs/scenes (runtime interpreter exists but is a heavier,
  second-class path); genre components, binding to GameState, and
  deterministic presentation would still be ours to build on top.
  Editor candidate behind Tauri: declarative and native, but node
  graph/text-editing depth is custom work either way.
- **Iced**: MIT, Elm architecture, wgpu + tiny-skia fallback,
  cosmic-text/HarfRust renders Arabic/BiDi correctly in current
  tests. Out for game UI: no Android/iOS targets (desktop + web),
  pre-1.0 API breaks between minor releases, accessibility gap.
  Weakest editor candidate of the four: complex editor burdens
  (docking, node graph, rich text editing) are mostly ours to build,
  without GPUI's GPU-editor pedigree or Tauri's web ecosystem.

Ranking after this evaluation:
- Game runtime UI: 1) our `vn-ui`; 2) Slint (only if licensing and
  data-driven prefab questions resolve); 3) Tauri; GPUI/Iced out
  (no Android).
- Editor: 1) dogfood `vn-ui`; 2) Tauri (strongest fallback);
  3) Slint/GPUI; 4) Iced. The editor spike compares vn-ui against
  Tauri first, not GPUI.

Sequencing confirmed by Marwan (2026-12-25): finish the main engine
first (vn-runtime, then vn-tools, then headless integration proof).
Only after that, open a dedicated Neon discussion on the UI/editor
topic — vn-ui architecture, editor dogfooding versus Tauri fallback,
Arabic RTL spike criteria — argued properly before any UI code is
written. No UI/editor implementation starts during the main-engine
sequence.
