# Status with numbers — vn-media / vn-ui / platform / Arabic

Snapshot 2026-12-25. Two different things, kept separate: (A) what actually
runs today in the existing playable game, (B) extraction/plan state of the
new library split. Stage 3 (vn-media + vn-ui extraction) is in progress;
the crates below already exist in the workspace and are wired in, but the
stage is not signed off and no release APK carries it yet.

## Library split so far (all zero external crates)
| crate | lines | tests | state |
|---|---|---|---|
| vn-core | 1,325 | 17 | extracted, shipped in game updates |
| vn-story | 1,728 | 12 | extracted, shipped |
| vn-save | 1,907 | 18 | extracted, shipped |
| vn-media | 718 | 5 | extracted stage 3, in progress |
| vn-ui | 2,698 | 31 | extracted stage 3, in progress |

Total test suite at last shipped update: 207/207 (vn-core 20 incl. doc/unit
mix as counted then, vn-story 14, vn-save 18, game engine 155).

## vn-media (718 lines)
- `inflate` (349): raw-DEFLATE decoder for embedded data — **runs in the
  game today** (script data 16.6 MB raw → 3.54 MB deflated, loaded through it).
- `audio` (155): descriptive cues (channel/action/asset/volume/loop/fade)
  shells play; cue encoding shared with vn-story. Runs today.
- `cache` (94): byte-budget LRU `ByteCache`, default budget in the
  96–128 MB weak-Android band. **New in stage 3; shells do not use it yet**
  (Android shell still decodes bitmaps itself).
- `asset` (102): pack manifest + override→own→base resolution matching the
  small-update system (16 MB engine updates reading assets from the full
  install). Resolution logic extracted; the Android `AssetResolver.java`
  (157 lines) is still the running implementation.

## vn-ui (2,698 lines)
- `layout` (2,189): data-driven screen/transform/style interpreter producing
  a descriptive draw list shells rasterise verbatim — **runs in the game
  today** (moved from the game engine in stage 3, compatibility re-export).
- `screen` (288): Screen/Widget/Rect/ScreenAction data; picking a widget
  returns commanded effects/action explicitly, no event bus. Runs today.
- `theme` (91): one Theme value (colors/direction) for the whole look —
  our own design, not a clone of any source GUI. Stage 3, partial adoption.
- `text` (111): Arabic/RTL helpers — direction detection, cluster-safe
  typewriter reveal in logical order. Stage 3; see Arabic below.

## Platform shells (running today, not yet library-split)
- Android: Java shell 3,860 lines total (MainActivity 2,770; AudioPlayer
  262; SaveStore 243; VideoCgView 331; AssetResolver 157; Engine 97).
  Canvas rendering, MediaPlayer audio/video, native Rust core via JNI.
  arm64 only, minSdk 23, weak 3 GB device is the daily test target;
  full install ~173 MB, engine updates ~16 MB.
- Windows: single Rust shell 4,157 lines, Win32/GDI+, vendored pure-Rust
  WebP decoder. Movie CG is poster-fallback only; not yet verified on a
  real Windows machine by the owner.
- No SDL3/wgpu/HarfBuzz/Yoga yet — those are the agreed future shell stack,
  not current code. Current shells render the descriptive Frame/draw list
  directly.

## Arabic / RTL (running today vs plan)
- Running: native Android text shaping (StaticLayout) + bundled Arabic
  font, logical-order strings end to end, RTL dialogue/namebox/choices/
  history; full Arabic localization of the existing content (63,794 lines)
  plus synthetic UI strings. Verified on the owner's weak Android device.
- Stage 3: `vn-ui::text` cluster-safe typewriter reveal (letter-connection
  safe) + direction detection in the library, so shells stop improvising.
- Plan, not code: HarfBuzz shaping in the future SDL3 shell, shaped-glyph
  cache, BiDi mixed Arabic/English/numbers spike with acceptance criteria
  (zero connection breaks / line jumps). Windows Arabic rendering exists
  via GDI+ but is the least-verified path.

## Honest gaps
- vn-state does not exist yet; state lives in Variables + VmSnapshot.
- Saves anchor to instruction indices, not stable label ids.
- ByteCache and asset-pack resolution are extracted but not yet the running
  shell path. Theme adoption partial.
- No migration framework for save v2; tolerant v1 parsing only.
