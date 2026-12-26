# `vn-gpu` API Summary

- **Version:** `0.1.0`
- **Purpose:** Cross-platform wgpu + WGSL GPU renderer for vn-ui draw lists (Windows DX12/Vulkan, Linux Vulkan/GLES3, macOS Metal, Android Vulkan/GLES3, WebGPU).
- **Workspace dependencies:** `vn-ui`, `vn-media`
- **External dependencies:** `wgpu`, `bytemuck`, `cosmic-text`, `pollster`

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-gpu/src/lib.rs` | vn-gpu — cross-platform hardware GPU renderer (`wgpu` + WGSL) for [`vn_ui::DrawCmd`] lists. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const DEFAULT_IMAGE_CACHE_BUDGET: usize = 64 * 1024 * 1024` | `lib` | Default byte budget for the GPU RGBA image LRU cache (64 MiB). |
| `pub const DEFAULT_TEXT_CACHE_BUDGET: usize = 8 * 1024 * 1024` | `lib` | Default byte budget for the GPU R8 shaped-text LRU cache (8 MiB). |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `GpuError` | `lib` | GPU renderer errors. |
| `struct` | `GpuRenderer` | `lib` | Hardware GPU renderer for [`vn_ui::DrawCmd`] lists. |

## Type Methods

### `GpuRenderer`

- `pub fn new_headless(width: u32, height: u32) -> Result<Self, GpuError>` — Create a headless offscreen GPU renderer using the system font database.
- `pub fn new_headless_with_fonts( width: u32, height: u32, fonts: Vec<Vec<u8>>, ) -> Result<Self, GpuError>` — Create a headless offscreen GPU renderer using only the supplied TTF/OTF font blobs with zero OS font directory scanning.
- `pub fn new_windowed( target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32, ) -> Result<Self, GpuError>` — Create a windowed GPU renderer targeting `surface_target` (e.g. `Arc<winit::window::Window>`) using the system font database.
- `pub fn new_windowed_with_fonts( target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32, fonts: Vec<Vec<u8>>, ) -> Result<Self, GpuError>` — Create a windowed GPU renderer targeting `surface_target` using only the supplied TTF/OTF font blobs with zero OS font directory scanning.
- `pub fn adapter_info(&self) -> &str` — Human-readable GPU adapter name and backend (e.g. `"RTX ... (Dx12)"`).
- `pub fn target_format(&self) -> wgpu::TextureFormat` — Active render target texture format.
- `pub fn max_texture_dimension_2d(&self) -> u32` — Maximum supported 2D texture dimension on the active GPU device.
- `pub fn font_count(&self) -> usize` — Number of loaded font faces in the shaping database.
- `pub fn buffer_alloc_count(&self) -> u64` — Total number of persistent instance buffer allocations since creation (steady-state frames perform zero allocations).
- `pub fn rebuild_pipelines_for_format(&mut self, format: wgpu::TextureFormat)` — Rebuild all render pipelines for a new target format and invalidate any cached offscreen render target.
- `pub fn load_font_data(&mut self, bytes: Vec<u8>)` — Load an embedded TTF/OTF font into the shaping engine.
- `pub fn has_surface(&self) -> bool` — Whether a live window surface is currently attached.
- `pub fn detach_surface(&mut self)` — Detach the window surface (Android `suspended`).
- `pub fn attach_surface( &mut self, target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32, ) -> Result<(), GpuError>` — Attach or recreate a window surface on the existing device (Android `resumed`). Rebuilds render pipelines automatically if the new surface requires a different texture format.
- `pub fn resize(&mut self, width: u32, height: u32)` — Reconfigure the surface for a new logical/physical viewport size.
- `pub fn try_ensure_image(&mut self, id: &str, image: &DecodedImage) -> Result<(), GpuError>` — Upload a decoded RGBA8 image into the bounded LRU GPU texture cache if not already present, returning an error if the texture is invalid or exceeds the cache byte budget.
- `pub fn ensure_image(&mut self, id: &str, image: &DecodedImage)` — Upload a decoded RGBA8 image into the GPU texture cache if not already present. Invalid textures are safely ignored without panicking.
- `pub fn has_image(&self, id: &str) -> bool` — Whether `id` is already uploaded in the GPU image cache.
- `pub fn set_image_cache_budget(&mut self, max_bytes: usize)` — Update the GPU image cache byte budget, immediately evicting LRU entries if current usage exceeds `max_bytes`.
- `pub fn image_cache_budget(&self) -> usize` — Configured byte budget of the GPU image cache.
- `pub fn image_cache_bytes(&self) -> usize` — Current GPU memory usage (bytes) of cached RGBA images.
- `pub fn image_cache_len(&self) -> usize` — Number of images currently held in the GPU image cache.
- `pub fn evict_image(&mut self, id: &str) -> bool` — Explicitly evict a single image from the GPU cache by `id`.
- `pub fn clear_images(&mut self)` — Clear all cached GPU image textures.
- `pub fn set_text_cache_budget(&mut self, max_bytes: usize)` — Update the R8 shaped-text cache byte budget, immediately evicting LRU entries if current usage exceeds `max_bytes`.
- `pub fn text_cache_budget(&self) -> usize` — Configured byte budget of the R8 shaped-text cache.
- `pub fn text_cache_bytes(&self) -> usize` — Current GPU memory usage (bytes) of cached R8 text textures.
- `pub fn text_cache_len(&self) -> usize` — Number of entries currently held in the R8 shaped-text cache.
- `pub fn clear_text_cache(&mut self)` — Clear all cached R8 shaped-text textures.
- `pub fn clear_caches(&mut self)` — Clear both the GPU image cache and the R8 shaped-text cache.
- `pub fn render_to_surface( &mut self, cmds: &[DrawCmd], clear: Color, width: u32, height: u32, ) -> Result<(), GpuError>` — Render `cmds` directly to the attached window surface and present.
- `pub fn render_to_surface_with_reveals( &mut self, cmds: &[DrawCmd], reveals: &[(usize, usize)], clear: Color, width: u32, height: u32, ) -> Result<(), GpuError>` — Render `cmds` directly to the attached window surface with optional per-command glyph-cluster `reveal_chars` overrides `(cmd_index, chars)`.
- `pub fn render_to_rgba( &mut self, cmds: &[DrawCmd], clear: Color, width: u32, height: u32, ) -> Result<Vec<u8>, GpuError>` — Render `cmds` offscreen on the GPU and read back tightly packed RGBA8 pixels.
- `pub fn render_to_rgba_with_reveals( &mut self, cmds: &[DrawCmd], reveals: &[(usize, usize)], clear: Color, width: u32, height: u32, ) -> Result<Vec<u8>, GpuError>` — Render `cmds` offscreen on the GPU with optional per-command glyph-cluster `reveal_chars` overrides `(cmd_index, chars)` and read back tightly packed RGBA8 pixels.
- `pub fn render_offscreen_sync( &mut self, cmds: &[DrawCmd], clear: Color, width: u32, height: u32, )` — Render a frame offscreen and wait for GPU completion (for benchmarking without readback overhead).
