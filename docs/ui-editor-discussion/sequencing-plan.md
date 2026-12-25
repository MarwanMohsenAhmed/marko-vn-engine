# Library-by-Library Sequencing Plan, Step-0 Spike & Risk Register

This plan extends our verified **ZaCraftntion method** (`architectural guide → Neon argues → build in fresh chat → local verify (tests + clippy -D warnings + fmt) → roast at stabilization points`) from the 9 completed headless crates (`vn-core`..`vn-tools`) through Pillar 2 (`vn-ui` + native shells) and Pillar 3 (`vn-editor`).

---

## 1. Step 0 — Arabic RTL Shaping & Typewriter Spike (Mandatory Gate)

**Duration:** 3–5 days (throwaway spike, ~800 lines total, **not** merged into `crates/`).  
**Purpose:** Empirically settle **OS shaping (`StaticLayout` on Android + `DirectWrite` on Windows)** vs **Unified Rust shaping (`Parley` + `HarfRust`)**, and verify **pre-shaped full-paragraph typewriter masking** before `vn-ui-core`'s guide is written.

### 1.1 Target Devices
1. **Weak Android (Primary):** Marko's daily 2–3 GB RAM device (Android 10 / API 29+, Snapdragon 4xx/6xx or Helio G35 class, arm64-v8a).
2. **Windows PC (Secondary):** Marwan's Windows 10/11 desktop (Direct2D + DirectWrite, **never GDI+**).
3. **Bundled Font (Identical on Both):** `IBM Plex Sans Arabic` Regular + Bold (or `Tajawal` Regular + Bold, ~450 KB TTF) loaded from pack assets — zero system font fallback allowed for Arabic/Latin.

### 1.2 Exact 12-String Arabic / Egyptian / BiDi Test Corpus
Every string is rendered in a fixed **600 logical-px wide** RTL dialogue box at **24 logical-px** font size, both static and with typewriter reveal at **30 clusters/sec**:

| ID | Category | Exact Test String (Logical UTF-8) | What It Catches |
|---|---|---|---|
| `T01` | Pure Egyptian Arabic | `القهوة زي السكة الحديد يا ابني، لو استعجلت عليها تفور.` | Baseline contextual joining (initial/medial/final), comma placement |
| `T02` | Heavy Tashkeel & Shadda | `بَّا — مُعَلِّمٌ صَابِرٌ يَشْرَبُ قَهْوَةً سَادَةً مَعاً.` | Combining marks (`U+064B..065F`, shadda+fatha, tanwin on alef `معاً`) never split from base letter during typewriter |
| `T03` | Lam-Alef Ligatures | `لا، لأ، لإ، لآ — السلام والإسلام والآخرة في الإسكندرية.` | Mandatory `ل+ا/أ/إ/آ` ligatures never flash as separate `ل` then snap |
| `T04` | Mixed Arabic + ASCII Digits + Currency | `معاك \u{2066}500\u{2069} ج.م وباقي \u{2066}3\u{2069} أيام على الإيجار!` | LTR numeric isolation + trailing `!` stays on visual left edge |
| `T05` | Mixed Arabic + Arabic-Indic Digits | `الساعة ١١:٣٠ مساءً — المبلغ ١٧٥ جنيهاً فقط.` | Arabic-Indic digits (`U+0660..0669`) stay LTR (`١٧٥`, never `٥٧١`) |
| `T06` | Embedded Latin Player Name | `أهلاً يا \u{2068}Marko\u{2069}، الترابيزة رقم 4 فاضية دلوقتي.` | Mixed RTL/LTR run order, Latin word never reverses, comma stays attached |
| `T07` | Leading Latin in RTL Paragraph | `\u{2068}Table 4\u{2069} عليها جواب قديم من سنة 1998.` | Explicit paragraph `Direction::Rtl` overrides first-strong Latin character |
| `T08` | Punctuation & Paths / Versions | `تم حفظ الملف \u{2068}save_01.json\u{2069} بنجاح (v1.2.0).` | Punctuation inside LTR island (`_`, `.`) stays intact; outer `()` mirror properly |
| `T09` | Zero-Width Joiner / Tatweel | `مـــرحباً بـك في مقهى آخر الليل!` | Kashida/tatweel (`U+0640`) and ZWJ joining preserved under reveal |
| `T10` | 3-Line Wrap Boundary (Stress) | `عم صابر قال إن سعر الحبهان يوم الجمعة هيزيد من 18 لـ 24 جنيه عشان الشحنة اتأخرت في المنشية، بس مدام هدى عاملة خصم على البسكوت.` | Exact line-break parity Android vs Windows + **zero mid-word line jumps** during typewriter |
| `T11` | Pure English (LTR Mode) | `Order ready: 2 Turkish Coffees (36 EGP) for Hosny.` | Switching `Theme.direction = Ltr` cleanly mirrors back |
| `T12` | Emoji + Star Rating + Arabic | `تقييم المقهى ارتفع إلى \u{2066}4.5★\u{2069} ☕ — مبروك!` | Color emoji fallback + symbol isolation without breaking baseline height |

### 1.3 Step-0 Pass / Fail Thresholds
- **Typewriter Correctness (Hard Gate):** **0** letter-joining flickers, **0** split tashkeel/ligature frames, **0** mid-word line jumps across `T01`–`T12` on both devices (verified by capturing frames at 25%, 50%, 75%, 100% reveal and diffing line-Y coordinates of every revealed word).
- **Cross-Platform Divergence Gate (Decides OS Shaping vs `Parley`+`HarfRust`):**
  - **Pass for OS Shaping:** `0` line-count differences across `T01`–`T12` between Android `StaticLayout` and Windows `DirectWrite`, max line-width delta **≤ 2%**, and cached `measure_text` JNI round-trip **≤ 1.0 ms** per screen layout on weak Android.
  - **Trigger Switch to `Parley` + `HarfRust`:** Any line-count divergence (`>= 1` line difference on `T01`–`T12`), OR width delta `> 2%`, OR JNI layout overhead `> 2.0 ms` on weak Android.
- **Weak-Android Performance Gate:** Frame time **≤ 16.6 ms** (60 FPS) or **≤ 33.0 ms** (30 FPS) with **0** hitches > 33 ms during typewriter + 6-layer merged doll + 1920×1080 background; spike Total PSS **≤ 140 MB**; APK size delta for `HarfRust`+`Parley` **≤ 1.5 MB** stripped `arm64`.

---

## 2. Library-by-Library Build Sequence

| Order | Crate | Responsibility | Dependencies | Acceptance Tests |
|---|---|---|---|---|
| **L10** | `vn-i18n` | Arena string table (`Arc`, `Send`), `{var}` interpolation, CLDR Arabic 6-form plural (`.zero`..`.other`), `pc_gender` (`masc`/`fem`/`neutral` fallback), automatic `\u{2068}`/`\u{2066}` BiDi isolation, RTL metadata | `vn-core` (`std`-only, `#![forbid(unsafe_code)]`) | 20+ tests: 64k-row arena load < 50 ms, all 6 Arabic plural bands (0,1,2,3,10,11,99,100,103), gender fallback, BiDi isolate round-trip, `Send + Sync` check |
| **L11** | `vn-media` | Byte-budget deterministic LRU `ByteCache` (default 112 MB, configurable 96–128 MB), raw-DEFLATE reader, audio channel cues, `AssetManifest` loader (`vn-tools` parity), 6-layer doll composite cache key, KTX2/WebP decode trait (shell-implemented) | `vn-core`, `vn-story` (`std`-only) | 18+ tests: exact byte-cap eviction, oversize bypass, 6-layer doll key invariance, audio fade/loop cues, `onTrimMemory` purge, zero-alloc hot lookup |
| **L12** | `vn-ui-core` | Retained widget arena (`NodeHandle` + `WidgetId`), Taffy 0.13 Flexbox/Grid (`Direction::Rtl`) + Unity-style Anchor/Pivot pass, Theme tokens, dirty-flag layout, focus/keyboard/gamepad/touch routing, reverse-z + `blocking` + `alpha_mask` hit-test, `VirtualList`, logical-clock tweens, pre-shaped typewriter engine, compact binary `DrawList` | `vn-core`, `taffy` (MIT), + `parley`/`harfrust` (if Step-0 selects) | 35+ headless tests: RTL mirror coordinates, anchor/pivot math, zero-alloc static frame, pre-shaped typewriter 0-line-jump proof, focus traversal in RTL, virtualized 10k-row scroll |
| **L13** | `vn-ui-vn` | Data-driven `ui/` JSON loader & validator (plugged into `vn-tools`!), prefabs, `GameState` expression binding (`state_hash`-gated), genre components (Dialogue+Typewriter, Choices, Stage+6-layer Doll, Backlog, Save Slots, Shop, Inventory, Quest, Map, HUD, Minigame Surface), `vn-runtime` `EngineOutput`→`EngineCommand` adapter | `vn-core`..`vn-runtime`, `vn-i18n`, `vn-media`, `vn-ui-core` | 25+ headless tests: full `examples/last-night-cafe-slice/` rendered to `DrawList` across Story/Menu/Shop/Map/Undo/Load, `GAP-6` `{egp}`/`stock_left` binding, tween snap on `Undo` |
| **—** | **ROAST #1** | **Stabilization Point (Pillar 2 Core):** Full audit of `vn-i18n`, `vn-media`, `vn-ui-core`, `vn-ui-vn` + `vn-runtime` `GAP-1` rollback-barrier fix | — | All workspace tests pass, `clippy -D warnings` clean, zero `unsafe` in core crates |
| **L14** | `platform-bridge` + Android/Win Shells | Thin C-ABI / JNI bridge (`catch_unwind` at every entry point, single-thread `Engine` ownership), Android Java Canvas/GLES3 `DrawList` rasterizer, Windows Rust Direct2D/DirectWrite rasterizer (retiring GDI+), native single-line IME hook, audio/save/lifecycle | `vn-runtime`, `vn-ui-vn`, `vn-media` | **Phase 1 Weak-Android Gate:** Cold start ≤ 3 s, Total PSS ≤ 180 MB, 60/30 FPS stable, kill/resume restores autosave, Windows/Android `state_hash` parity on `last-night-cafe-slice` |
| **E0** | **Editor Spike** | 2-week prototype: Tauri 2 + embedded Rust `vn-ui` viewport vs Dogfood `vn-ui` (3-pane slice + 64k i18n table) | `vn-editor-core` stub | Pass/fail thresholds in `editor-architecture.md` §2 |
| **L15** | `vn-editor-core` | Headless Rust editor backend: editable project AST, authoring Undo/Redo command stack, `VirtualFs` live `vn-tools` validation, schema descriptors, Play Mode `vn-runtime`+`vn-ui` host, replay/state debugger, Windows `.exe` + Android `.apk` export pipeline | `vn-tools`, `vn-runtime`, `vn-ui-vn` | 25+ headless tests: round-trip JSON edit without data loss, undo/redo invariants, live `Diagnostic` span mapping, Play Mode replay parity, export budget gate rejection |
| **L16** | `vn-editor-app` | Desktop Editor UI (Tauri 2 default, or `vn-ui` if E0 flips): Hierarchy, Live Viewport, Schema Inspector, Visual Node Graph (`graph.json`), Virtualized i18n Table, Asset Browser, Problems Panel, Export Dialog | `vn-editor-core` | End-to-end authoring test: edit `last-night-cafe-slice` node + Arabic string + shop price in editor → live Play Mode → export runnable Windows `.exe` + Android `.apk` |
| **—** | **ROAST #2** | **Stabilization Point (Pillar 3 MVP):** End-to-end game-authoring roast on real content | — | Zero crashes, weak-Android export passes all Phase 1 checks |

---

## 3. Layla's Reference Libraries: Adapt vs Rewrite Audit

Layla's snapshot (`reference/layla-libraries/`) is real production evidence from a shipped 3 GB Android game. Here is the exact line-by-line disposition:

| Layla Crate / File | Lines | Disposition | Why |
|---|---:|---|---|
| `vn-i18n/src/table.rs` | 206 | **ADAPT** | Concatenated arena + sorted `[u32; 4]` index saves ~99k heap allocations on 63,794 Arabic lines! Change `Rc` → `Arc` (for `Send` FFI), replace TSV-only parser with `vn-tools` JSON loader, add `GAP-6` 6-form plural, gender, and `\u{2068}`/`\u{2066}` BiDi isolation. |
| `vn-i18n/src/lib.rs` & `json.rs` | 2,380 | **REWRITE / DROP** | Contains source-game-specific TSV/JSONL heuristics and duplicate JSON parser; reuse `vn-tools::json` / clean `vn-i18n` API. |
| `vn-media/src/cache.rs` | 94 | **ADAPT** | Clean, deterministic byte-budget `ByteCache` (112 MB default). Upgrade O(n) LRU scan to O(1) linked/indexed LRU or `BTreeMap` if entry count grows, keep exact byte-budget semantics. |
| `vn-media/src/inflate.rs` | 349 | **ADAPT** | Battle-tested zero-dep raw-DEFLATE decoder (16.6 MB → 3.54 MB in production). Audit for `#![forbid(unsafe_code)]` and hostile-input bounds checks. |
| `vn-media/src/audio.rs` & `asset.rs` | 257 | **ADAPT** | Clean descriptive audio cues and Override→Own→Base asset resolution. Align `AssetId` with `vn_core::Id` and `vn-tools::AssetManifest`. |
| `vn-ui/src/layout.rs` | 2,189 | **REWRITE (Keep Vocabulary)** | Proves `DrawList` + `HitArea` (`blocking`, `mask`, `rotate`) + `Viewport::fit` + `Len::Px/Frac` + `Frame9`. **Rewrite** because it hand-rolls a Ren'Py box/transform interpreter (violating "no home-grown layout engine") and encodes frames into `\x1f` strings. Replace layout math with **Taffy 0.13 + 30-line anchor/pivot pass** and binary `DrawList`. |
| `vn-ui/src/screen.rs` | 288 | **REWRITE** | Permille-only (`0..=1000`) flat widget list coupled to old `Instruction::Screen` and string-encoded `ScreenView`. Superseded by retained `vn-ui-core` tree + `ui/screens/*.json`. |
| `vn-ui/src/theme.rs` | 91 | **ADAPT (Expand)** | Good `Direction::for_language` and semantic color token philosophy; expand into JSON-loaded token hierarchy. |
| `vn-ui/src/text.rs` | 111 | **REWRITE** | Keep `detect_direction` idea (fixing Arabic-Indic digit handling), **replace** prefix-slicing `Typewriter` with **pre-shaped full-paragraph cluster masking** to fix line-jumping and ligature flicker. |

---

## 4. Relative Size Estimate vs the 9 Core Libraries

- **9 Core Crates (Verified Baseline):** `32,566` src + `11,165` tests = **`43,731` lines** (`vn-tools` alone is 11,652; `vn-runtime` is 7,869).
- **Pillar 2 (`vn-i18n` + `vn-media` + `vn-ui-core` + `vn-ui-vn` + `platform-bridge`/shells):** **~25,700 lines** (~0.59× core engine).
- **Pillar 3 (`vn-editor-core` + `vn-editor-app` on Tauri 2):** **~12,000 lines** (~0.27× core engine).
- **Combined Pillar 2 + Pillar 3 (Tauri Editor):** **~37,700 lines (~0.86× core engine)**.
- **Combined Pillar 2 + Pillar 3 (If Dogfooding `vn-ui` for Editor):** **~58,000–65,000 lines (~1.35–1.50× core engine)** — nearly doubling total UI/editor code solely for desktop-only widgets.

---

## 5. Top 5 Risks & Hard Kill Criteria

| # | Risk | Impact | Mitigation | Hard Kill / Pivot Criterion |
|---|---|---|---|---|
| **1** | **Arabic Shaping / Line-Break Divergence** between Android `StaticLayout` and Windows `DirectWrite` | Dialogue clips on Android that looked fine in Windows editor | Step-0 spike tests OS shaping vs `Parley`+`HarfRust` on `T01`–`T12` | If OS shaping has `>= 1` line-count mismatch or `> 2 ms` JNI layout cost → **kill OS shaping**, lock `Parley`+`HarfRust` everywhere. |
| **2** | **Editor Scope Explosion (Desktop Toolkit Trap)** if dogfooding `vn-ui` | Team spends 3–6 months on Win32 IME, docking, and 64k-row tables instead of shipping games | Step E0 2-week spike + headless `vn-editor-core` | If Dogfood `vn-ui` fails any Arabic IME/caret or 5-day effort threshold → **kill Dogfood for v1**, lock Tauri 2 + Rust viewport. |
| **3** | **Weak-Android PSS Ceiling (> 180 MB)** when adding UI atlases + fonts + 6-layer dolls | OOM kills on 2–3 GB phones | RGB565 opaque BGs, ASTC/ETC2 on GLES3, 112 MB `ByteCache`, merged doll render target, `onTrimMemory` purge | If Phase 1 slice exceeds **180 MB PSS** on 3 GB device → **drop Canvas RGBA8 path**, mandate GLES3 + ETC2/ASTC compressed textures before Pillar 3 starts. |
| **4** | **Tauri Native Viewport Embedding Friction** (child `HWND` z-order over web dropdowns/modals) | Dropdown menus clip behind Direct2D viewport | Test both Option V1 (child `HWND`) and Option V2 (shared-memory BGRA8 `<canvas>` blit) in Step E0 | If child `HWND` causes z-order glitches with Tauri menus → **switch immediately to Option V2** (offscreen Rust render → `<canvas>` blit at 30–60 FPS). |
| **5** | **`vn-ui` Over-Generalization** (rebuilding Unity/Godot features no VN needs) | Delays Pillar 2 and bloats APK | Strict `scope-and-cuts.md` kill list enforced in every library guide | Any proposed `vn-ui-core` feature not required by `last-night-cafe-slice` or a documented VN/management screen is **cut to v2**. |
