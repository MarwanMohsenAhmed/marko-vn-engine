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
