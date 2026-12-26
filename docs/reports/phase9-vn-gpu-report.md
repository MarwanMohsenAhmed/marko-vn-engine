# Phase 9 — `vn-gpu` Implementation Report

## 1. Scope & Files Changed

Phase 9 only (`vn-gpu` crate only, parallel with Phase 10, zero changes to other crates or `Cargo.toml`/`Cargo.lock`, no KTX2):

- `crates/vn-gpu/src/lib.rs` — Crasher fixes, `PushClip`/`PopClip` scissor stack, cover UV crop, bounded byte-budget LRU caches, instanced quads & persistent growable buffers, `new_*_with_fonts` (zero OS font scan), per-line RTL alignment, R8 text cache with full structural key, glyph-cluster `reveal_chars`, and unit tests.
- `crates/vn-gpu/src/shaders.wgsl` — Instanced `QuadIn` vertex buffer pipeline replacing per-quad uniform bind groups, plus `mode == 1u` R8Unorm alpha-mask sampling for shaped text.
- `crates/vn-gpu/tests/phase9_headless.rs` — Headless GPU integration tests for vertical cover crop, hostile unbalanced/non-finite clips & zero viewport, R8 text cache LRU eviction, and Arabic Lam-Alef ligature cluster reveal.
- `docs/reports/phase9-vn-gpu-report.md` — This report.

## 2. Implemented Changes

1. **Crasher Fixes & Crate Hardening (`crates/vn-gpu/src/lib.rs`)**
   - Added `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` with full public documentation and zero clippy warnings.
   - **Surface format pipeline rebuild**: Stored `shader`, `globals_bgl`, and `tex_bgl` and added `rebuild_pipelines_for_format`; `attach_surface` now detects format changes, rebuilds all three render pipelines for the new surface format, and invalidates any cached offscreen target.
   - **Surface capability guards**: Added `pick_surface_config` rejecting empty `caps.formats` or `caps.alpha_modes` with `GpuError`, selecting safe `PresentMode` (`AutoVsync` -> `Fifo` -> first supported), and clamping surface/offscreen dimensions to `1..=max_texture_dimension_2d`.
   - **Texture validation & clamping**: Added `validate_rgba_texture` and `try_ensure_image` rejecting zero dimensions, `max_texture_dimension_2d` overflow, byte-size multiplication overflow, and mismatched RGBA buffer lengths; non-fallible `ensure_image` safely skips invalid textures without panicking; internal R8 text and offscreen textures clamp dimensions to `1..=max_texture_dimension_2d`.
   - **`LowPower` adapter fallback**: Shared `request_adapter` helper used by both headless and windowed constructors tries `HighPerformance (false)` -> `LowPower (false)` -> `LowPower (true)`.
   - **Empty font database guard**: `shape_text_cached` returns `None` cleanly when no font faces are loaded, preventing a `cosmic-text` panic on `new_*_with_fonts(..., vec![])`.

2. **`PushClip` Scissor Stack & Cover UV Crop (`crates/vn-gpu/src/lib.rs`)**
   - Implemented `DrawCmd::PushClip` / `DrawCmd::PopClip` using an intersected clip stack (`intersect_clip`, `clip_to_scissor`) clamped strictly within viewport bounds; empty/disjoint clips skip draw emission safely, and batches split/issue `pass.set_scissor_rect` only when scissor state changes.
   - Replaced overflowing `rect.cover_aspect` destination quads with `cover_uv_crop(rect, img_w, img_h)`, keeping the rendered quad strictly inside `rect` and cropping UVs along the overflowing axis with zero pixel bleed.

3. **Bounded LRU GPU Caches (`crates/vn-gpu/src/lib.rs`)**
   - Added generic byte-budgeted `LruCache<K, V>` for both RGBA images (`DEFAULT_IMAGE_CACHE_BUDGET = 64 MiB`) and R8 text masks (`DEFAULT_TEXT_CACHE_BUDGET = 8 MiB`).
   - Added public budget/inspection/eviction controls: `set_image_cache_budget`, `image_cache_budget`, `image_cache_bytes`, `image_cache_len`, `evict_image`, `clear_images`, `set_text_cache_budget`, `text_cache_budget`, `text_cache_bytes`, `text_cache_len`, `clear_text_cache`, and `clear_caches`.

4. **Zero Per-Frame Buffer/BindGroup Churn (`crates/vn-gpu/src/lib.rs`, `crates/vn-gpu/src/shaders.wgsl`)**
   - Converted `quad_pipeline` from per-quad uniform buffers/bind groups (`@group(2)`) to hardware-instanced `QuadInstance` vertices (`rect`, `uv`, `tint`, `mode`) batching consecutive quads sharing `(tex_id, scissor)`.
   - Added persistent `GrowableBuffer`s for `rect_buf`, `quad_buf`, `icon_buf`, and `readback_buf` plus reusable `FrameScratch` vectors, yielding zero GPU buffer or bind-group allocations on steady-state frames (verified via `buffer_alloc_count()`).

5. **Fonts, Per-Line RTL Alignment, R8 Text Cache & Glyph-Cluster Reveal (`crates/vn-gpu/src/lib.rs`)**
   - Added `new_headless_with_fonts` and `new_windowed_with_fonts` using `FontSystem::new_with_locale_and_db` with zero OS font directory scanning (`font_count() == 0` when empty).
   - Mapped `(Align, Direction)` to `cosmic_text::Align` per line (`line.set_align(Some(cosmic_align))`) before `shape_until_scroll`, aligning each line independently in multi-line RTL/LTR/centered text.
   - Upgraded text cache from `u64`-hashed RGBA8 textures to **R8Unorm** (1 byte/pixel, 4x VRAM reduction) keyed by full structural `TextCacheKey { text, size_bits, width_bits, height_bits, align, direction, reveal_chars }`.
   - Added glyph-cluster `reveal_chars` support via `render_to_rgba_with_reveals` / `render_to_surface_with_reveals`: shapes the full string first so Arabic contextual joining, Lam-Alef ligatures, and line breaks remain pixel-stable while rasterizing only revealed glyph clusters.

## 3. Verification Commands & Exact Test Counts

- `cargo fmt -p vn-gpu -- --check` — **PASS** (0 diffs)
- `cargo clippy -p vn-gpu --all-targets -- -D warnings` — **PASS** (0 warnings)
- `VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu` — **PASS** (**12 passed, 0 failed**: 8 unit tests in `src/lib.rs` + 4 headless integration tests in `tests/phase9_headless.rs`, executed on Lavapipe Vulkan adapter)
- Arabic `.rs` codepoint scan (`crates/vn-gpu/**/*.rs`) — **PASS** (**0** Arabic codepoints)
- KTX2 dependency/code check — **PASS** (**0** KTX2 references)
- Workspace isolation check — **PASS** (only `crates/vn-gpu/` and `docs/reports/phase9-vn-gpu-report.md` modified/added)
