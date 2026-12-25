# Scope Cuts & The Smallest Shippable "Real Engine" Bar (Q5)

A single small team (Marwan + Marko + Muses) cannot out-Unity Unity or out-Godot Godot. Our advantage is **ruthless specialization**: every hour spent building a generic engine feature that no visual novel or management game needs is an hour stolen from Arabic polish, weak-Android performance, and shipping games.

---

## 1. What NOT to Build — Godot / Unity Features Deliberately Omitted

| Omitted Feature | Why Godot/Unity Has It | Why We Cut It (Hard Rule) |
|---|---|---|
| **1. 3D Scene Graph, Lighting, Cameras, Physics** | General 3D games | 100% outside genre. Our stage is 2D layers (BG + ≤ 6-layer merged dolls + UI). |
| **2. Custom Shader Graph / Post-Processing Pipeline** | AAA visual effects | Destroys weak-Android GPU budgets (GLES3 Adreno 505 / PowerVR GE8320). v1 supports only built-in alpha fade, color tint, cross-dissolve, and screen shake/flash. |
| **3. Skeletal / Spine / Live2D Rigging** | High-budget anime VNs | Massive runtime + authoring tool complexity. Our 6-layer paper-doll system (`vn-actor`) + swap/fade tweens covers 95% of VN/management games at a fraction of the RAM. *(Defer to v2+ extension if ever needed.)* |
| **4. Arbitrary Per-Game Scripting (C# / GDScript / Lua / Python)** | Unlimited genre freedom | Breaks determinism, rollback safety, weak-Android budgets, and node-editor authoring (`docs/extension-model.md`). Layer 1 (nodes + expressions + host built-ins) + Layer 2 (Rust minigame modules) is enough for v1. |
| **5. Home-Grown Layout Engine or Arabic Shaper** | Historical engine baggage | Explicitly on the kill list (`docs/ROADMAP.md`). Use **Taffy 0.13** for Flex/Grid and **`Parley`+`HarfRust`** (or OS shapers) for text. |
| **6. Full WYSIWYG Drag-and-Drop UI Canvas in Editor MVP (E1)** | Unity uGUI / Godot Control designer | Building full visual gizmos, snap guides, constraint handles, and multi-select transforms takes as long as the rest of the editor. In **MVP (E1)**, edit `ui/*.json` via the **Schema Inspector + instant live viewport reload**; add visual drag handles in **E2**. |
| **7. Timeline / Keyframe Curve Animation Editor** | Cutscenes & motion graphics | Overkill for VN transitions. Named easing presets (`fade_in 250ms ease_out`, `slide_from_right 300ms`) in JSON cover all VN/management UI motion. |
| **8. Multi-Window Floating OS Tear-Off Docking** | Multi-monitor AAA studios | Complex OS window/DPI/focus edge cases. Single main window with **resizable split panes and workspace presets** (*Graph / UI / i18n / Play*) is clean and fast. |
| **9. Built-In Image / Audio / Video Editors** | All-in-one suites | Artists already use Photoshop/Krita/Audacity. Our Asset Browser only imports, validates budgets, previews, and packs. Video stays still-image fallback in v1 (`README.md`). |
| **10. Custom In-Game Rich Text Editor / Arabic IME** | Desktop productivity apps | Games only need single-line player-name input → delegate to native Android `EditText` / Windows IME. Editor multi-line Arabic editing → delegated to Tauri/Chromium. |
| **11. Plugin Marketplace, Collaborative Cloud Editing, OTA Delta Patching** | Platform ecosystems | Post-launch / second-game scope (`docs/ROADMAP.md` Phase 4). Zero networking in v1. |
| **12. Full Ren'Py Python Converter** | Legacy migration | Explicitly deferred (`README.md`); if ever built, narrow one-shot static importer only. |

---

## 2. The Smallest Shippable UI + Editor That Still Feels Like a Real Engine

A tool feels like a "toy" when authors have to hand-edit raw JSON blindly, guess why a key failed at runtime, or run CLI commands to test a scene. It feels like a **real specialized engine** the moment these **6 non-negotiable traits** work together end to end:

### Pillar 2 Minimum Shippable Runtime UI (`vn-ui`)
1. **Zero Rust per game:** A complete vertical slice (`examples/last-night-cafe-slice/`) runs from `project.json` + `ui/theme.json` + `ui/screens/*.json` + `ui/prefabs/*.json` with zero game-specific Rust UI code.
2. **Flawless Arabic-First Presentation:** Automatic RTL layout mirroring, `GAP-6` 6-form plural + gender + BiDi-isolated `{egp}`/`{pc_name}` binding, and zero-jump / zero-flicker pre-shaped typewriter.
3. **Complete Genre Kit:** Dialogue box, choice list, 6-layer merged paper-doll stage, virtualized backlog, save/load slots, data-driven Shop/Inventory/Quest/Map/HUD screens, and a working Layer-2 minigame surface — all staying **≤ 180 MB Total PSS** on a 3 GB Android phone.

### Pillar 3 Minimum Shippable Desktop Editor (`vn-editor` MVP — E1)
4. **Visual Story Authoring + Instant Validation:** Blueprint-style node graph (`graph.json`) + Schema-driven Inspector (actors, outfits, locations, quests, shops, items, UI) with a live **Problems Panel** (powered by `vn-tools`) where clicking any error highlights the exact node, field, or i18n row.
5. **Real-Engine Play Mode & State Debugger:** One-click **Play** runs the exact `vn-runtime` + `vn-ui` inside the editor viewport with live `GameState` variable inspection, Undo/Redo rollback testing, and instant hot-reload of UI/i18n edits.
6. **One-Click Ship to Android & Windows:** One-click export runs weak-device budget checks (resolution, 6-layer cap, 112 MB decoded cache estimate) and outputs a runnable **Windows `.exe` folder** and a signed **Android `.apk`** without requiring the game author to install Rust or Android Studio.

---

## 3. Discipline Rule for Every Future Guide

Before adding any widget, inspector panel, or editor feature to a library guide, it must answer **"YES"** to at least one of these two tests:
1. **Reference-Game Test:** Does `examples/last-night-cafe-slice/` (or `docs/reference-game/`) fail to ship cleanly without it?
2. **Authoring-Friction Test:** Would a non-programmer author writing a 20,000-line Arabic VN have to edit raw JSON or run terminal commands without it?

If both answers are **"NO"**, it goes straight to the v2 backlog.
