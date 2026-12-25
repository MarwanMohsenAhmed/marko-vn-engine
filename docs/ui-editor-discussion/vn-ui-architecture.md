# `vn-ui` Runtime Framework & Arabic Text Shaping Specification

This document specifies **Pillar 2** (the shipped in-game UI framework for Android + Windows) and the **Arabic RTL text shaping + typewriter subsystem**. It is designed to sit cleanly on top of the 9 verified headless crates (`vn-core` through `vn-tools`) and Marko's locked native-shell bridge contract.

---

## 1. Crate Split & Dependency Rule

To preserve `docs/ARCHITECTURE.md`'s acyclic downward-only dependency rule and keep `vn-ui` testable headlessly on CI without GPU/OS handles, split Pillar 2 into two crates:

1. **`vn-ui-core`** — Generic retained-mode UI framework: widget tree, Taffy 0.13 Flexbox/Grid + anchor/pivot layout, themes/styles, RTL mirroring, focus/input/hit-testing, logical-clock tweens, scrolling/virtualization, text-shaping interface, and plain-data `DrawList`.
   - Depends on: `vn-core`, `taffy` (MIT), and `parley`/`harfrust` (if Step-0 selects unified shaping; otherwise zero text-shaping C deps). `#![forbid(unsafe_code)]`, `Send`.
2. **`vn-ui-vn`** — Genre-specific components and `vn-runtime` presentation adapter: dialogue box + pre-shaped typewriter, choice list, character stage + 6-layer paper-doll compositor requests, backlog, save slots, shop/inventory/quest/map screens, HUD bars, minigame surface, prefab/scene loader, and `GAP-6` data binding (`vn-i18n` + `vn-core::Expr`).
   - Depends on: `vn-core`, `vn-state`, `vn-i18n`, `vn-media`, `vn-actor`, `vn-world`, `vn-sim`, `vn-story`, `vn-runtime`, `vn-ui-core`.

---

## 2. Retained Widget Tree & Node Identity

### 2.1 Flat Arena with Generational Handles
Do **not** use `Rc<RefCell<Node>>` (breaks `Send` across JNI/FFI and causes reference cycles). Store widgets in a flat arena (`Vec<Slot<WidgetNode>>`):
- **`NodeHandle { index: u32, generation: u32 }`** — 8-byte `Copy` handle; stale handles safely return `None`.
- **`WidgetId(vn_core::Id)`** — Stable author-assigned logical ID (e.g., `dlg_box`, `btn_shop_buy_0`, `hud_egp_label`), interned via the same `vn_core::Interner` used by `vn-tools`. Survives tree rebuilds, prefab instantiation, and hot-reload.
- **Dirty Flags (per-node bitmask):** `DIRTY_STYLE`, `DIRTY_LAYOUT`, `DIRTY_TEXT`, `DIRTY_PAINT`, `DIRTY_BINDING`. Only dirty subtrees re-run Taffy layout or text measurement; static frames emit a cached `DrawList` with **zero heap allocations** in the hot loop.

### 2.2 Core Widget Primitives (`vn-ui-core`)
`Container` (Flex/Grid/Anchor), `Panel` (color/radius/border or 9-slice), `Label` (styled text + BiDi + typewriter), `Image` (asset ID, fit, crop, tint, flip), `Button` (normal/hover/pressed/focused/disabled states), `ScrollView` (clipped viewport + inertia + virtualized list adapter), `ProgressBar`, `TextInput` (single-line in-game input: player name, save note), `CanvasSurface` (for Stage / Paper-Doll / Minigame custom draw items).

---

## 3. Layout Engine: Taffy 0.13 + Anchor/Pivot Pass

Visual novels and management games genuinely need **both** layout paradigms:
- **Management screens (Shop, Inventory, Quest Log, Settings, Backlog, Choice List, HUD bars)** need responsive **Flexbox and CSS Grid** with automatic RTL mirroring (`Direction::Rtl`).
- **VN Stage, Room Hotspots, Map Pins, Nameplates, and Paper-Doll Anchors** need **Unity-style Anchors & Pivot** (percentage of parent rect + pixel offset + child pivot, directly generalizing Layla's proven `Transform` + `Len::Px/Frac` + `anchor` model in `vn-ui/src/layout.rs`).

### How Both Compose Without Conflict
- **Taffy 0.13 (`MIT`)** owns every `Flex`, `Grid`, and `Block` container, with `Style.direction` set from the active `Theme.direction` (`Direction::Rtl` for Arabic/Persian/Urdu/Hebrew, `Direction::Ltr` for English). Taffy automatically mirrors `flex-direction: row`, `start`/`end` alignment, padding/margin inline edges, and Grid column order.
- **Anchor/Pivot Mode (`PositionMode::Anchored`)**: Nodes placed inside a `Canvas` / `Stage` container (or marked `position: absolute` in Taffy) bypass Flex/Grid flow and resolve via a 30-line pure pass:
  - `anchor_min: (f32, f32)`, `anchor_max: (f32, f32)` in `0.0..=1.0` of parent inner rect (automatically mirrored horizontally `x -> 1.0 - x` when `mirror_in_rtl: true`, disabled on map pins/room hotspots where world geometry must stay fixed!).
  - `pivot: (f32, f32)` in `0.0..=1.0` of child resolved size.
  - `offset_px: (f32, f32)` in logical stage coordinates (default **1920×1080** logical stage, aspect-fitted to device screen via `Viewport::fit` with safe-area insets for Android notches/cutouts).
- **Text Measurement Callback:** Taffy calls `measure_text(node_id, known_w, available_w)` **only** when `DIRTY_TEXT` or `available_w` changes, caching `(width_bucket, height)` per node so layout never thrashes text shaping.

---

## 4. Plain-Data `DrawList` Format (Shell Contract)

Layla's `vn-ui/src/layout.rs` proved that emitting a flat `DrawList` for native shells to rasterize verbatim works on weak Android. However, her `\x1f`/`\x1e` string encoding allocates strings per frame and cannot carry clip stacks or shaped glyph runs cleanly.

**Upgraded `DrawList` Contract:**
- **In-memory Rust struct** passed across FFI as a flat, pointer-free **compact binary buffer** (or C-ABI slice of POD structs + string/glyph arena) — **zero per-frame JSON/string encoding**, single reusable scratch `Vec<u8>` owned by `vn-ui`.
- **Ordered Paint Ops (`DrawOp`, painter's algorithm back-to-front):**
  1. `PushClip { rect: RectF, radius: f32 }` / `PopClip` (essential for `ScrollView`, `Cover` crops, and rounded portraits).
  2. `FillRect { rect: RectF, color: Rgba8, radius: f32, border_w: f32, border_color: Rgba8, alpha: f32 }`.
  3. `DrawImage { rect: RectF, asset: AssetId, crop: Option<RectF>, tint: Rgba8, alpha: f32, rotate_deg: f32, flip_x: bool, flip_y: bool }`.
  4. `DrawNineSlice { rect: RectF, asset: AssetId, borders: [f32; 4], tint: Rgba8, alpha: f32 }`.
  5. `DrawCompositeDoll { rect: RectF, cache_key: u64, layers: SmallVec<[AssetId; 6]>, alpha: f32, flip_x: bool }` — instructs the shell to composite up to 6 layers **once** into a cached offscreen render target/bitmap keyed by `cache_key` (hash of sorted `(z, asset_id)`) and blit that single texture every frame until appearance changes (enforcing `README.md`'s 6-layer merged-doll rule!).
  6. `DrawText { rect: RectF, text_id: u32, style: TextStyleId, direction: Direction, reveal_clusters: u32, alpha: f32 }` (OS-shaping mode) **OR** `DrawGlyphRun { rect: RectF, font_id: u16, size_px: f32, color: Rgba8, glyphs_range: Range<u32>, alpha: f32 }` (unified `HarfRust` mode).
  7. `DrawMinigameQuad / Line` (minimal 2D primitive escape hatch for `MinigameFrame` gauges/bars/reticles without requiring per-minigame shell code).
- **Shell Rasterizers:**
  - **Android:** Java `Canvas` (v1 baseline, already proven at 15.9 MB APK) with an optional **GLES3 batched quad/glyph-atlas backend** if Step-0 or Phase 1 profiling shows Canvas exceeding 16.6 ms/frame on complex management screens.
  - **Windows:** **Direct2D + DirectWrite** (in Rust via `windows` crate) — **replacing GDI+** immediately. Hardware-accelerated, crisp subpixel text, native 9-slice/clip layers, zero GDI+ Arabic shaping bugs.

---

## 5. Image, Atlas & Weak-Device Media Budgets

Hard budgets from `README.md` and `docs/ROADMAP.md`: **Total PSS ≤ 180 MB**, **decoded media cache 96–128 MB** (default **112 MB**, matching Layla's `vn-media/src/cache.rs`), **1920×1080 backgrounds**, **max 6 doll layers**.

- **Memory Math (Why Compression & Merging Matter):**
  - One uncompressed RGBA8 1920×1080 background = `1920 × 1080 × 4 = 8.29 MB`.
  - One uncompressed RGBA8 1024×1536 merged doll = `6.29 MB` (6 unmerged layers = `37.7 MB` — merging saves **31.4 MB per character**!).
  - With **ETC2/ASTC (KTX2/Basis)** on GLES3 (4 bpp for ASTC 6×6 or ETC2 RGB), a 1920×1080 background drops to **~1.0–1.5 MB** VRAM. On Android Canvas fallback (software RGBA8/RGB565), backgrounds without alpha decode as **RGB565 (`4.15 MB`)** — cutting RAM in half!
- **UI Icon / Chrome Atlas:** Pack small UI icons, 9-slice frames, and badges into **1–2 power-of-two texture atlases (max 2048×2048, ~16 MB RGBA8 or ~2 MB ASTC)** at `vn-tools pack` time; keep backgrounds and doll layers as individual on-demand assets in `vn-media::ByteCache`.
- **Prefetch & Eviction:** `vn-ui-vn` peeks the next `vn-story` node's static `Background`/`Show` cues (read-only lookahead) and queues background decode in `vn-media`. Strict LRU eviction by decoded byte cost; on Android `onTrimMemory(TRIM_MEMORY_RUNNING_LOW)` or backgrounding, drop all non-visible cache entries immediately and re-decode on resume.

---

## 6. Animation & Tween System (Determinism Preserved)

**Iron Rule:** Animations are **presentation-only** and **never** mutate `vn_state::GameState` or `vn_core::Rng`.
- **Logical Presentation Clock (`ui_clock_ms: u64`):** Driven by fixed/clamped `dt_ms` (clamped to `<= 100 ms` per frame so backgrounding never causes giant jumps) passed from the shell. In headless tests and Editor Play Mode replay, `ui_clock_ms` is fed deterministically.
- **Tween Targets:** `opacity`, `offset_x/y`, `scale_x/y`, `color_tint`, `progress_value`, `typewriter_progress`.
- **Easing:** `Linear`, `EaseOutCubic`, `EaseInOutCubic`, `Step`.
- **Interrupt / Skip / Rollback Semantics:**
  - Clicking `Continue` while a typewriter or transition tween is running **snaps active presentation tweens to completion** (first tap finishes typewriter; second tap sends `EngineCommand::Continue`).
  - On `EngineCommand::Undo` / `Redo` / `Load`, all in-flight stage/UI tweens **cancel immediately** and snap to the restored `EngineOutput` state — guaranteeing rollback never leaves stale faded sprites on screen.

---

## 7. Input Routing, Focus, Hit Testing, Scrolling, Text Input & Accessibility

- **Hit Testing:** Reverse painter's order (topmost wins), clipped by active `PushClip` stack. Supports Layla's two battle-tested flags (`vn-ui/src/layout.rs`):
  - `blocking: bool` — disabled buttons/modal scrims swallow taps so they don't fall through to the dialogue box or close the screen behind them.
  - `alpha_mask: Option<AssetId>` — optional 1-bit downsampled (1/4 res) opacity mask for irregular room hotspots so transparent bounding boxes don't steal taps.
- **Unified Input Model:** Touch/Mouse (`PointerDown/Move/Up/Wheel`), Keyboard (`Tab/Shift+Tab`, Arrow keys, `Enter/Space`, `Escape`), Gamepad (`DPad`, `A/B`, `LB/RB` for backlog/rollback).
- **Focus & Spatial Navigation:** Explicit `focus_order` + automatic 2D directional focus traversal (mirrored in RTL: `Left` moves forward in an RTL row!). Focus ring rendered via theme token.
- **Scrolling & Virtualization:** `ScrollView` maintains `scroll_offset: f32` with spring/friction decay on `ui_clock_ms`. Long lists (**Backlog** with 500+ lines, **Inventory**, **Shop**) use a **`VirtualList` adapter** that only instantiates visible rows + 2 buffer rows (~12–16 widget nodes instead of 500+), keeping layout < 0.3 ms.
- **In-Game Text Input & IME:** Games rarely need rich editors—only single-line inputs (player name `{pc_name}`, save slot label). Delegate IME composition to the **native shell** (Android `EditText` overlay / Windows `TextInput` Win32 IME hook) and sync the committed UTF-8 string back into `vn-ui::TextInput`. Never hand-roll an Arabic IME inside `vn-ui`!
- **Accessibility (v1 Baseline):** Semantic node metadata (`role: Button|Label|Heading|ListItem`, `label_text`, `enabled`, `selected`) exported in `DrawList` side-table so Android `ExploreByTouchHelper` and Windows UI Automation can announce buttons and dialogue text, plus a global **Text Scale factor (`0.85x..1.5x`)** and **High-Contrast / Reduce-Motion** theme flags.

---

## 8. Theming, Styles & Data-Driven Prefabs/Scenes

Game developers **never write Rust** to build a game's UI. Everything is data in the project directory:

- **Theme Tokens (`ui/theme.json`):** Semantic tokens (`color.surface`, `color.accent`, `color.text`, `color.text_muted`, `font.body`, `font.heading`, `radius.md`, `spacing.sm`, `direction: "auto"|"rtl"|"ltr"`). Supports light/dark or time-of-day theme overrides (e.g., Day vs Night Café palette) by swapping token tables without rebuilding the tree.
- **Prefabs (`ui/prefabs/*.json`):** Reusable parameterized widget subtrees (e.g., `choice_button.json`, `shop_item_row.json`, `save_slot_card.json`) with declared typed props (`label`, `icon`, `price`, `enabled_expr`).
- **Screens (`ui/screens/*.json`):** Root layout trees for `dialogue`, `title`, `save_load`, `backlog`, `shop`, `inventory`, `quest_log`, `map`, `hud`, `settings`, and `minigame_*`.
- **Schema & Versioning:** Extends `vn-tools` Project Format (`format_version: 2`, or additive optional `ui` section in v1):
  - `vn-tools validate` parses every `ui/**/*.json` with its existing `std`-only span-tracking JSON parser, validating unknown fields, prefab prop types, asset IDs, i18n keys, `vn_core::Expr` bindings, and `EngineCommand` action templates with exact `file:line:column` diagnostics!

---

## 9. Data Binding & `GAP-6` (Arabic Plural, Gender, BiDi)

How does a HUD label show `{egp}` or a shop row show `باقي {n} علب` cleanly?

1. **Reactive Binding Spec (in `ui/screens/*.json`):**
   ```json
   {
     "widget": "Label",
     "id": "lbl_stock",
     "text_key": "ui.shop.stock_left",
     "bind_params": {
       "n": { "expr": "shop_stock_cardamom" }
     },
     "plural_param": "n",
     "gender_var": "pc_gender",
     "visible_if": "day >= 1"
   }
   ```
2. **Evaluation Pipeline (Zero Per-Frame Polling):**
   - `vn-ui-vn` re-evaluates bindings **only** when `EngineOutput.state_hash` changes (or locale changes).
   - `vn_core::Expr` evaluates `bind_params` against read-only `&GameState`.
   - `vn-i18n` resolves `text_key` using:
     1. **CLDR Arabic 6-form plural selector** (`zero`, `one`, `two`, `few` 3–10, `many` 11–99, `other`) mapped to explicit suffixed keys (`.zero`..`.other`) validated by `vn-tools` (`GAP-6`).
     2. **Gender selector** (`pc_gender`: `masc` / `fem` / `neutral`) with fallback to `neutral` / base key.
     3. **Automatic BiDi Isolation:** Every interpolated parameter is wrapped in Unicode **First-Strong Isolate** (`\u{2068}...\u{2069}`) for strings (`{pc_name}`) or **Left-to-Right Isolate** (`\u{2066}...\u{2069}`) for numeric values (`{egp}`, `{n}`), guaranteeing punctuation (`!`, `.`, `؟`) and currency (`500 ج.م`) never flip order.

---

## 10. Built-In Genre Components & `vn-runtime` Integration

### 10.1 Genre Components (`vn-ui-vn`)
- **Character Stage + Paper-Doll:** Tracks active background + visible actors from `Cue::Background`, `Cue::Show`, `Cue::Hide`, `Cue::HideAll`, plus `vn-actor`'s resolved 6-layer outfit/pose asset list (`ActorCatalog::resolve_layers`), emitting `DrawCompositeDoll` ops.
- **Dialogue Box + Nameplate + Pre-Shaped Typewriter:** Consumes `FrameKind::Say { speaker, face, text }`, resolves `speaker` display name + `text` via `vn-i18n`, drives cluster-safe typewriter reveal, and displays `face` portrait.
- **Choice List:** Consumes `FrameKind::Menu { text, options }` → renders `options` using the `choice_button` prefab; clicking option `i` emits `EngineCommand::Choose(options[i].visible_index)`.
- **Backlog:** Ring buffer (presentation-side, e.g. last 200 displayed `Say` lines, rebuilt/trimmed cleanly on `Undo`/`Load`) rendered via `VirtualList`.
- **Save/Load Slots:** Queries `vn-save` slot metadata (timestamp, chapter/location label, thumbnail) and emits `EngineCommand::Save { slot }` / `EngineCommand::Load { slot }`.
- **Management Screens (Shop, Inventory, Quest Log, Map, HUD):** Purely data-driven views over `Engine` read queries (`SimCatalog`, `WorldCatalog`, `ActorCatalog`, `effective_location`, `actors_present`, `&GameState`). Clicking Buy/Sell/Travel/Equip emits the exact typed `EngineCommand` (`Transact`, `Travel`, `AdvanceQuest`, `SetOutfit`, `OpenScreen`, `CloseScreen`).
- **Minigame Surface:** When `EngineOutput.mode == Mode::Minigame(id)`, mounts the screen bound to `MinigameFrame.view`, binds `MinigameFrame.values` to widgets/canvas primitives, forwards quantized ticks (`MinigameInput::Tick { elapsed_ms: 100 }`) and pointer/key/action events as `EngineCommand::MinigameInput(...)`.

### 10.2 Exact `vn-runtime` Loop (Zero Determinism/Rollback Leakage)
1. Shell feeds raw input + `dt_ms` to `vn-ui`.
2. `vn-ui` updates presentation-only state (hover, scroll, tweens, typewriter) and produces `Vec<EngineCommand>` (0 or 1+ commands).
3. Shell calls `engine.step(cmd)` → receives plain-data `EngineOutput { frame, minigame_frame, cues, visited, events, mode, state_hash }`.
4. `vn-ui-vn` consumes `EngineOutput` + read-only `&Engine` queries:
   - Applies `cues` (stage background/actors; forwards audio cues to `vn-media` / shell audio player).
   - Displays `events` as transient toasts (e.g. `AchievementUnlocked`, `QuestAdvanced`, `TravelArrived`).
   - Re-evaluates `GameState` bindings if `state_hash` changed.
   - Snaps tweens and trims presentation backlog if `Undone` / `Redone` / `GameLoaded` / `NewGameStarted` appeared in `events`.
5. `vn-ui-core` runs dirty layout + emits `DrawList` → shell rasterizes.

---

## 11. Q2: Text Shaping & Pre-Shaped Arabic RTL Typewriter

### 11.1 Shaping Architecture Comparison

| Approach | Android / Windows Parity | Taffy Layout Overhead | Binary / Font Cost | Arabic Quality | Risk |
|---|---|---|---|---|---|
| **A. OS Shaping** (`StaticLayout` + `DirectWrite`, *never GDI+*) | **Diverges** (Minikin vs DWrite line-break & kerning differences) | **High on Android** (JNI callback per text measurement unless aggressively cached) | ~0 KB code + ~450 KB bundled TTF | Native gold standard on each OS separately | 3-line dialogue on Windows wraps to 4 lines & clips on Android |
| **B. Unified Pure-Rust `Parley` + `HarfRust`** (Apache-2.0/MIT) | **100% bit-identical** on Android, Windows, CI, and Editor | **Zero JNI** (in-process Rust measurement inside Taffy) | ~500–750 KB stripped `arm64` `.so` + ~450 KB bundled TTF | Full HarfBuzz shaping tables (Google Fonts' Rust port) + UAX #9 BiDi | Younger crate than C++ HarfBuzz — must verify Arabic tashkeel/ligatures in Step-0 spike |
| **C. C++ HarfBuzz (`harfbuzz-sys`)** | 100% bit-identical | Zero JNI | ~800 KB–1.2 MB + Android NDK C++ toolchain | Industry reference | Unnecessary C++ cross-compile burden if `HarfRust` passes Step 0 |

**Decision:** **Retire Windows GDI+ immediately.** Run **Step-0 Spike** comparing **(A) `StaticLayout` vs `DirectWrite`** against **(B) `Parley` + `HarfRust`** on the 12-string Arabic corpus (`sequencing-plan.md`).
- **Default Lean:** **Option B (`Parley` + `HarfRust` + `swash` glyph atlas)** — because zero JNI layout chatter + bit-identical Android/Windows/Editor line wrapping eliminates an entire class of QA bugs for ~600 KB of binary size.
- **Bundled Font:** Ship one clean Arabic+Latin font family (e.g., **IBM Plex Sans Arabic** or **Tajawal** Regular+Bold, ~400–500 KB TTF/OTF) inside the Game Pack so cheap Android ROMs never fall back to broken system fonts.

### 11.2 Fixing Layla's Typewriter Bug: Pre-Shaped Full-Paragraph Masking
Layla's `reference/layla-libraries/crates/vn-ui/src/text.rs` implements typewriter reveal by slicing a logical prefix `&self.text[..bounds[shown-1]]` and re-shaping it each tick. That causes **two fatal Arabic visual bugs**:
1. **Mid-word line jumping:** A word partially revealed at the end of line 1 suddenly wraps to line 2 when the next letter widens it past `max_width`.
2. **Joining / ligature flicker:** The trailing revealed Arabic letter renders in **final/isolated** form, then snaps to **medial/initial** form on the next tick; `لا` (Lam-Alef) flashes as `ل` before collapsing into the ligature.

**Required Algorithm (`vn-ui-core::typewriter`):**
1. When a `Say` line arrives, resolve the full logical UTF-8 string (including `\u{2068}...\u{2069}` BiDi isolates) and compute UAX #29 grapheme cluster boundaries (plus keep mandatory ligatures like `ل + ا` / `ل + أ/إ/آ` as one reveal step when shaped into a single ligature glyph).
2. **Shape and line-wrap the ENTIRE full paragraph ONCE** at `t = 0`. Record each glyph's source logical `cluster_index` (provided natively by HarfBuzz/HarfRust `GlyphInfo::cluster`).
3. On every typewriter tick, increment `revealed_clusters` (zero re-shaping, zero allocations).
4. **Render pass:**
   - Under `Parley`/`HarfRust`: emit only glyphs whose `cluster_index < revealed_clusters` at their **pre-computed full-paragraph `(x, y)` positions** (or fade the newest cluster's alpha from `0 -> 1` over 40 ms for silky reveal).
   - Under Android `StaticLayout` fallback: apply `ForegroundColorSpan(Color.TRANSPARENT)` to `logical_byte_offset..len` on the full `SpannableString` so `StaticLayout` preserves full-line wrapping and contextual joining!
5. **Result:** **0 line jumps, 0 joining/ligature flickers, 0 per-tick shaping cost.**
