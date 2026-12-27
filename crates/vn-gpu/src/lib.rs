//! vn-gpu — cross-platform hardware GPU renderer (`wgpu` + WGSL) for
//! [`vn_ui::DrawCmd`] lists.
//!
//! Three GPU pipelines preserve exact painter's order with zero CPU
//! pixel-blending loops:
//! - Instanced SDF rounded-rect pipeline (drop shadow, vertical fill
//!   gradient, uniform rounded border, matching inner double-rule).
//! - Instanced textured quad pipeline (RGBA8 backgrounds/sprites with
//!   hardware bilinear filtering and cover UV crop, plus R8Unorm cached
//!   shaped-text alpha masks from `cosmic-text`).
//! - Instanced analytic SDF vector icon pipeline (all `vn_ui::Icon`
//!   variants evaluated per-pixel in WGSL).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Wrap,
};
use unicode_segmentation::UnicodeSegmentation;
use vn_media::DecodedImage;
use vn_ui::{Align, Color, Direction, DrawCmd, Icon, Rect, TextMeasurer};
use wgpu::util::DeviceExt;

const SHADERS: &str = include_str!("shaders.wgsl");

/// Default byte budget for the GPU RGBA image LRU cache (64 MiB).
pub const DEFAULT_IMAGE_CACHE_BUDGET: usize = 64 * 1024 * 1024;

/// Default byte budget for the GPU R8 shaped-text LRU cache (8 MiB).
pub const DEFAULT_TEXT_CACHE_BUDGET: usize = 8 * 1024 * 1024;

/// GPU renderer errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuError(pub String);

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GpuError {}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    viewport: [f32; 2],
    target_is_srgb: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RectInstance {
    rect: [f32; 4],
    params: [f32; 4], // radius, border_w, inner_inset, shadow_blur
    colors: [u32; 4], // packed RGBA8: fill_top, fill_bot, border, inner_rule
    extra: [u32; 2],  // packed RGBA8 shadow, f32::to_bits(shadow_offset_y)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct QuadInstance {
    rect: [f32; 4], // x, y, w, h
    uv: [f32; 4],   // u0, v0, u1, v1
    tint: [f32; 4], // sRGB RGBA multiplier
    mode: u32,      // 0 = RGBA texture, 1 = R8 alpha mask
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct IconInstance {
    geom: [f32; 4], // cx, cy, size, icon_id
    color: [f32; 4],
}

struct GpuImage {
    tex_id: u64,
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

fn is_arabic_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0610}'..='\u{061a}'
            | '\u{064b}'..='\u{065f}'
            | '\u{0670}'
            | '\u{06d6}'..='\u{06dc}'
            | '\u{06df}'..='\u{06e4}'
            | '\u{06e7}'..='\u{06e8}'
            | '\u{06ea}'..='\u{06ed}'
            | '\u{0640}'
    )
}

fn is_lam_cluster(slice: &str) -> bool {
    let mut chars = slice.chars();
    matches!(chars.next(), Some('\u{0644}')) && chars.all(is_arabic_mark)
}

fn is_alef_cluster(slice: &str) -> bool {
    let mut chars = slice.chars();
    matches!(
        chars.next(),
        Some('\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0627}')
    ) && chars.all(is_arabic_mark)
}

/// Computes per-logical-line shaped cluster byte ranges in logical text order.
///
/// Each shaped glyph span `glyph.start..glyph.end` from `cosmic-text` (HarfBuzz)
/// is expanded to enclosing UAX #29 grapheme boundaries and overlapping intervals
/// are merged. As a result:
/// - Arabic contextual joining and ligatures (e.g. Lam-Alef `\u{0644}\u{0627}`
///   with or without tashkeel) are treated as a single atomic cluster.
/// - Combining diacritics (tashkeel, shadda, tanween) never split from their base.
/// - Mixed Arabic + Latin + digits BiDi lines reveal strictly in logical order
///   while preserving the exact full-string shaped glyph coordinates.
#[must_use]
pub fn shaped_cluster_ranges(buffer: &Buffer) -> Vec<Vec<Range<usize>>> {
    let line_count = buffer.lines.len();
    let mut per_line: Vec<Vec<Range<usize>>> = vec![Vec::new(); line_count];

    for run in buffer.layout_runs() {
        if run.line_i >= line_count {
            continue;
        }
        let bucket = &mut per_line[run.line_i];
        for glyph in run.glyphs {
            if glyph.start < glyph.end {
                bucket.push(glyph.start..glyph.end);
            }
        }
    }

    for (line_i, spans) in per_line.iter_mut().enumerate() {
        let line_text = buffer.lines[line_i].text();
        if line_text.is_empty() {
            spans.clear();
            continue;
        }
        // Build grapheme byte spans so no cluster can ever cut inside a UAX #29 grapheme.
        let graphemes: Vec<Range<usize>> = line_text
            .grapheme_indices(true)
            .map(|(start, g)| start..(start + g.len()))
            .collect();

        if spans.is_empty() {
            *spans = graphemes;
            continue;
        }

        // Expand each shaped glyph span to enclose any overlapping UAX #29 grapheme(s).
        for span in spans.iter_mut() {
            let mut s = span.start.min(line_text.len());
            let mut e = span.end.min(line_text.len());
            for g in &graphemes {
                if g.start < e && s < g.end {
                    s = s.min(g.start);
                    e = e.max(g.end);
                }
            }
            span.start = s;
            span.end = e;
        }

        // Sort into logical reading order and merge overlapping intervals.
        spans.sort_by_key(|r| (r.start, r.end));
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
        for span in spans.drain(..) {
            if let Some(last) = merged.last_mut() {
                if span.start < last.end {
                    last.end = last.end.max(span.end);
                    continue;
                }
                // Merge mandatory Arabic Lam-Alef ligature clusters even when a font
                // implements Lam-Alef as a 2-glyph contextual GPOS pair instead of a
                // single GSUB ligature glyph (e.g. Noto Naskh Arabic).
                if is_lam_cluster(&line_text[last.start..last.end])
                    && is_alef_cluster(&line_text[span.start..span.end])
                {
                    last.end = last.end.max(span.end);
                    continue;
                }
            }
            merged.push(span);
        }
        *spans = merged;
    }

    per_line
}

/// Computes per-logical-line byte cutoffs for revealing `limit` shaped clusters.
///
/// For each logical line:
/// - `Some(0)` means reveal zero glyphs on this line.
/// - `Some(byte_end)` means reveal glyphs with `glyph.start < byte_end`.
/// - `None` means reveal the entire line.
#[must_use]
pub fn compute_shaped_reveal_cutoffs(buffer: &Buffer, limit: usize) -> Vec<Option<usize>> {
    let clusters_per_line = shaped_cluster_ranges(buffer);
    let mut remaining = limit;
    let mut cutoffs = Vec::with_capacity(clusters_per_line.len());

    for line_clusters in clusters_per_line {
        let count = line_clusters.len();
        if remaining == 0 {
            cutoffs.push(Some(0));
        } else if remaining >= count {
            cutoffs.push(None);
            remaining = remaining.saturating_sub(count);
        } else {
            let byte_end = line_clusters[remaining - 1].end;
            cutoffs.push(Some(byte_end));
            remaining = 0;
        }
    }

    cutoffs
}

/// Measures wrapped text `(width, height)` in logical pixels using the exact same
/// `cosmic-text` `Metrics` (`size * 1.35`), `Wrap::WordOrGlyph`, and `Shaping::Advanced`
/// configuration used by [`GpuRenderer`] during rasterization.
pub fn measure_text_with_font_system(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    max_width: f32,
    direction: Direction,
) -> (f32, f32) {
    let size = if font_size.is_finite() {
        font_size.max(1.0)
    } else {
        16.0
    };
    let width = if max_width.is_finite() {
        max_width.max(1.0)
    } else {
        1.0
    };
    let line_height = size * 1.35;
    let metrics = Metrics::new(size, line_height);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_wrap(font_system, Wrap::WordOrGlyph);
    buffer.set_size(font_system, Some(width), None);
    let cosmic_align = match direction {
        Direction::Ltr => cosmic_text::Align::Left,
        Direction::Rtl => cosmic_text::Align::Right,
    };
    let attrs = Attrs::new().family(Family::SansSerif);
    buffer.set_text(font_system, text, attrs, Shaping::Advanced);
    for line in &mut buffer.lines {
        line.set_align(Some(cosmic_align));
    }
    buffer.shape_until_scroll(font_system, false);

    let mut max_line_w = 0.0_f32;
    let mut run_count = 0usize;
    for run in buffer.layout_runs() {
        max_line_w = max_line_w.max(run.line_w);
        run_count += 1;
    }
    let lines = run_count.max(1) as f32;
    (max_line_w.min(width), (lines * line_height).max(size * 1.6))
}

/// Borrowed [`vn_ui::TextMeasurer`] backed by [`GpuRenderer`]'s `cosmic-text`
/// [`FontSystem`], guaranteeing identical text measurement between editor preview
/// and standalone player.
pub struct GpuTextMeasurer<'a> {
    font_system: RefCell<&'a mut FontSystem>,
}

impl TextMeasurer for GpuTextMeasurer<'_> {
    fn measure_text(
        &self,
        text: &str,
        font_size: f32,
        max_width: f32,
        direction: Direction,
    ) -> (f32, f32) {
        let mut fs = self.font_system.borrow_mut();
        measure_text_with_font_system(&mut fs, text, font_size, max_width, direction)
    }
}

struct TextShapeReq<'a> {
    text: &'a str,
    size: f32,
    inner_w: f32,
    rect_h: f32,
    align: Align,
    direction: Direction,
    reveal_chars: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LayoutCacheKey {
    text: String,
    size_bits: u32,
    width_bits: u32,
    height_bits: u32,
    align: Align,
    direction: Direction,
}

const DEFAULT_LAYOUT_CACHE_MAX_ENTRIES: usize = 64;

struct CachedTextTex {
    tex_id: u64,
    w: u32,
    h: u32,
    lines: f32,
    reveal_chars: Option<usize>,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct LruEntry<V> {
    value: V,
    bytes: usize,
    last_used: u64,
}

struct LruCache<K, V> {
    max_bytes: usize,
    current_bytes: usize,
    tick: u64,
    entries: HashMap<K, LruEntry<V>>,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            current_bytes: 0,
            tick: 0,
            entries: HashMap::new(),
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    fn budget(&self) -> usize {
        self.max_bytes
    }

    fn bytes(&self) -> usize {
        self.current_bytes
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn contains_key<Q: ?Sized + Hash + Eq>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
    {
        self.entries.contains_key(key)
    }

    fn get_touch<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
    {
        if self.entries.contains_key(key) {
            let t = self.next_tick();
            if let Some(entry) = self.entries.get_mut(key) {
                entry.last_used = t;
                return Some(&entry.value);
            }
        }
        None
    }

    fn set_budget(&mut self, max_bytes: usize) {
        self.max_bytes = max_bytes;
        self.evict_to_fit(0);
    }

    fn evict_one(&mut self) -> bool
    where
        K: Clone,
    {
        let victim = self
            .entries
            .iter()
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(k, _)| k.clone());
        if let Some(k) = victim {
            if let Some(removed) = self.entries.remove(&k) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.bytes);
                return true;
            }
        }
        false
    }

    fn evict_to_fit(&mut self, incoming_bytes: usize)
    where
        K: Clone,
    {
        while !self.entries.is_empty()
            && self.current_bytes.saturating_add(incoming_bytes) > self.max_bytes
        {
            if !self.evict_one() {
                break;
            }
        }
    }

    fn insert(&mut self, key: K, value: V, bytes: usize) -> bool
    where
        K: Clone,
    {
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.bytes);
        }
        if bytes > self.max_bytes {
            self.clear();
            return false;
        }
        self.evict_to_fit(bytes);
        let t = self.next_tick();
        self.entries.insert(
            key,
            LruEntry {
                value,
                bytes,
                last_used: t,
            },
        );
        self.current_bytes = self.current_bytes.saturating_add(bytes);
        true
    }

    fn remove<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
    {
        if let Some(removed) = self.entries.remove(key) {
            self.current_bytes = self.current_bytes.saturating_sub(removed.bytes);
            true
        } else {
            false
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.current_bytes = 0;
    }
}

struct GrowableBuffer {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: Option<wgpu::Buffer>,
    capacity_bytes: u64,
    alloc_count: u64,
}

impl GrowableBuffer {
    fn new(label: &'static str, usage: wgpu::BufferUsages) -> Self {
        Self {
            label,
            usage,
            buffer: None,
            capacity_bytes: 0,
            alloc_count: 0,
        }
    }

    fn write<T: Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[T],
    ) -> Option<&wgpu::Buffer> {
        if data.is_empty() {
            return None;
        }
        let bytes = bytemuck::cast_slice(data);
        let needed = bytes.len() as u64;
        if self.buffer.is_none() || needed > self.capacity_bytes {
            let cap = needed.next_power_of_two().max(256);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: cap,
                usage: self.usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity_bytes = cap;
            self.alloc_count += 1;
        }
        if let Some(buf) = &self.buffer {
            queue.write_buffer(buf, 0, bytes);
        }
        self.buffer.as_ref()
    }

    fn ensure_capacity(&mut self, device: &wgpu::Device, needed: u64) -> &wgpu::Buffer {
        let needed = needed.max(4);
        if self.buffer.is_none() || needed > self.capacity_bytes {
            let cap = needed.next_power_of_two().max(256);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: cap,
                usage: self.usage,
                mapped_at_creation: false,
            }));
            self.capacity_bytes = cap;
            self.alloc_count += 1;
        }
        self.buffer.as_ref().expect("buffer allocated")
    }
}

enum Batch {
    Rects {
        range: std::ops::Range<u32>,
        scissor: [u32; 4],
    },
    Icons {
        range: std::ops::Range<u32>,
        scissor: [u32; 4],
    },
    Quads {
        tex_id: u64,
        bind_group: wgpu::BindGroup,
        range: std::ops::Range<u32>,
        scissor: [u32; 4],
    },
}

#[derive(Default)]
struct FrameScratch {
    rect_instances: Vec<RectInstance>,
    quad_instances: Vec<QuadInstance>,
    icon_instances: Vec<IconInstance>,
    batches: Vec<Batch>,
    clip_stack: Vec<Rect>,
}

impl FrameScratch {
    fn clear(&mut self) {
        self.rect_instances.clear();
        self.quad_instances.clear();
        self.icon_instances.clear();
        self.batches.clear();
        self.clip_stack.clear();
    }
}

#[inline]
fn color_f4(c: Color) -> [f32; 4] {
    [
        c.r as f32 / 255.0,
        c.g as f32 / 255.0,
        c.b as f32 / 255.0,
        c.a as f32 / 255.0,
    ]
}

#[inline]
fn pack_rgba(c: Color) -> u32 {
    c.r as u32 | ((c.g as u32) << 8) | ((c.b as u32) << 16) | ((c.a as u32) << 24)
}

#[inline]
fn icon_id(icon: Icon) -> f32 {
    match icon {
        Icon::Coin => 0.0,
        Icon::Bolt => 1.0,
        Icon::Star => 2.0,
        Icon::Moon => 3.0,
        Icon::Sun => 4.0,
        Icon::Save => 5.0,
        Icon::Load => 6.0,
        Icon::Undo => 7.0,
        Icon::Log => 8.0,
        Icon::Auto => 9.0,
        Icon::Skip => 10.0,
        Icon::Menu => 11.0,
        Icon::Custom(_) => 11.0,
    }
}

fn sanitize_rect(r: Rect) -> Rect {
    let x = if r.x.is_finite() { r.x } else { 0.0 };
    let y = if r.y.is_finite() { r.y } else { 0.0 };
    let w = if r.w.is_finite() { r.w.max(0.0) } else { 0.0 };
    let h = if r.h.is_finite() { r.h.max(0.0) } else { 0.0 };
    Rect::new(x, y, w, h)
}

fn intersect_clip(parent: Rect, child: Rect) -> Rect {
    let p = sanitize_rect(parent);
    let c = sanitize_rect(child);
    let x0 = p.x.max(c.x);
    let y0 = p.y.max(c.y);
    let x1 = p.right().min(c.right());
    let y1 = p.bottom().min(c.bottom());
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn clip_to_scissor(clip: Rect, width: u32, height: u32) -> Option<[u32; 4]> {
    let wf = width as f32;
    let hf = height as f32;
    let x0 = clip.x.floor().clamp(0.0, wf) as u32;
    let y0 = clip.y.floor().clamp(0.0, hf) as u32;
    let x1 = clip.right().ceil().clamp(0.0, wf) as u32;
    let y1 = clip.bottom().ceil().clamp(0.0, hf) as u32;
    if x1 <= x0 || y1 <= y0 {
        None
    } else {
        Some([x0, y0, x1 - x0, y1 - y0])
    }
}

/// Compute UV crop `[u0, v0, u1, v1]` for cover-fitting an image of size
/// `(img_w, img_h)` strictly inside `rect` with zero bleed.
fn cover_uv_crop(rect: Rect, img_w: u32, img_h: u32) -> [f32; 4] {
    if rect.w <= 0.0 || rect.h <= 0.0 || img_w == 0 || img_h == 0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let img_aspect = img_w as f32 / img_h as f32;
    let rect_aspect = rect.w / rect.h;
    if img_aspect > rect_aspect {
        let u_span = (rect_aspect / img_aspect).clamp(0.0, 1.0);
        let u0 = (1.0 - u_span) * 0.5;
        [u0, 0.0, u0 + u_span, 1.0]
    } else if img_aspect < rect_aspect {
        let v_span = (img_aspect / rect_aspect).clamp(0.0, 1.0);
        let v0 = (1.0 - v_span) * 0.5;
        [0.0, v0, 1.0, v0 + v_span]
    } else {
        [0.0, 0.0, 1.0, 1.0]
    }
}

fn validate_rgba_texture(
    width: u32,
    height: u32,
    rgba_len: usize,
    max_dim: u32,
) -> Result<usize, GpuError> {
    if width == 0 || height == 0 {
        return Err(GpuError(format!(
            "invalid texture dimensions: {width}x{height} (must be non-zero)"
        )));
    }
    if width > max_dim || height > max_dim {
        return Err(GpuError(format!(
            "texture dimensions {width}x{height} exceed device limit {max_dim}"
        )));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| GpuError(format!("texture byte size overflow for {width}x{height}")))?;
    if rgba_len != expected {
        return Err(GpuError(format!(
            "invalid RGBA buffer length {rgba_len} for {width}x{height} (expected {expected})"
        )));
    }
    Ok(expected)
}

fn request_adapter(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, GpuError> {
    let attempts = [
        (wgpu::PowerPreference::HighPerformance, false),
        (wgpu::PowerPreference::LowPower, false),
        (wgpu::PowerPreference::LowPower, true),
    ];
    for (power_preference, force_fallback_adapter) in attempts {
        if let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference,
                compatible_surface,
                force_fallback_adapter,
                apply_limit_buckets: false,
            }))
        {
            return Ok(adapter);
        }
    }
    Err(GpuError("no suitable GPU adapter found".to_string()))
}

fn pick_surface_config(
    caps: &wgpu::SurfaceCapabilities,
    preferred_format: Option<wgpu::TextureFormat>,
    width: u32,
    height: u32,
    max_dim: u32,
) -> Result<wgpu::SurfaceConfiguration, GpuError> {
    if caps.formats.is_empty() {
        return Err(GpuError("surface reports no supported formats".to_string()));
    }
    let alpha_mode = caps
        .alpha_modes
        .first()
        .copied()
        .ok_or_else(|| GpuError("surface reports no supported alpha modes".to_string()))?;

    let format = match preferred_format {
        Some(pref) if caps.formats.contains(&pref) => pref,
        _ => caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]),
    };

    let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::AutoVsync) {
        wgpu::PresentMode::AutoVsync
    } else if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
        wgpu::PresentMode::Fifo
    } else {
        caps.present_modes
            .first()
            .copied()
            .unwrap_or(wgpu::PresentMode::Fifo)
    };

    Ok(wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: width.clamp(1, max_dim.max(1)),
        height: height.clamp(1, max_dim.max(1)),
        present_mode,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
        color_space: wgpu::SurfaceColorSpace::default(),
    })
}

struct FontConfig<'a> {
    blobs: Option<Vec<Vec<u8>>>,
    locale: Option<&'a str>,
}

fn build_font_system(config: FontConfig<'_>) -> FontSystem {
    let locale_tag = config
        .locale
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("en-US");
    match config.blobs {
        None => {
            if config.locale.is_some() {
                let mut db = cosmic_text::fontdb::Database::new();
                db.load_system_fonts();
                FontSystem::new_with_locale_and_db(locale_tag.to_string(), db)
            } else {
                FontSystem::new()
            }
        }
        Some(blobs) => {
            let mut db = cosmic_text::fontdb::Database::new();
            for bytes in blobs {
                db.load_font_data(bytes);
            }
            let first_family = db
                .faces()
                .next()
                .and_then(|face| face.families.first())
                .map(|(name, _)| name.clone());
            if let Some(family) = first_family {
                db.set_sans_serif_family(family);
            }
            FontSystem::new_with_locale_and_db(locale_tag.to_string(), db)
        }
    }
}

fn build_pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    globals_bgl: &wgpu::BindGroupLayout,
    tex_bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> (
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let blend = Some(wgpu::BlendState::ALPHA_BLENDING);

    let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("rect layout"),
        bind_group_layouts: &[Some(globals_bgl)],
        immediate_size: 0,
    });
    let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("rect pipeline"),
        layout: Some(&rect_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_rect"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<RectInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Uint32x4,
                    3 => Uint32x2
                ],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_rect"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("quad layout"),
        bind_group_layouts: &[Some(globals_bgl), Some(tex_bgl)],
        immediate_size: 0,
    });
    let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("quad pipeline"),
        layout: Some(&quad_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_quad"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<QuadInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Uint32
                ],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_quad"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    let icon_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("icon layout"),
        bind_group_layouts: &[Some(globals_bgl)],
        immediate_size: 0,
    });
    let icon_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("icon pipeline"),
        layout: Some(&icon_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_icon"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<IconInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4
                ],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_icon"),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    (rect_pipeline, quad_pipeline, icon_pipeline)
}

/// Hardware GPU renderer for [`vn_ui::DrawCmd`] lists.
pub struct GpuRenderer {
    instance: Option<wgpu::Instance>,
    adapter: Option<wgpu::Adapter>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    target_format: wgpu::TextureFormat,
    shader: wgpu::ShaderModule,
    globals_buf: wgpu::Buffer,
    globals_bgl: wgpu::BindGroupLayout,
    globals_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    rect_pipeline: wgpu::RenderPipeline,
    quad_pipeline: wgpu::RenderPipeline,
    icon_pipeline: wgpu::RenderPipeline,
    rect_buf: GrowableBuffer,
    quad_buf: GrowableBuffer,
    icon_buf: GrowableBuffer,
    readback_buf: GrowableBuffer,
    scratch: FrameScratch,
    next_tex_id: u64,
    images: LruCache<String, GpuImage>,
    text_cache: LruCache<LayoutCacheKey, CachedTextTex>,
    layout_cache: LruCache<LayoutCacheKey, Buffer>,
    font_system: FontSystem,
    swash: SwashCache,
    adapter_label: String,
    offscreen: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl GpuRenderer {
    /// Create a headless offscreen GPU renderer using the system font database.
    pub fn new_headless(width: u32, height: u32) -> Result<Self, GpuError> {
        Self::new_headless_inner(width, height, None, None)
    }

    /// Create a headless offscreen GPU renderer using only the supplied TTF/OTF
    /// font blobs with zero OS font directory scanning.
    pub fn new_headless_with_fonts(
        width: u32,
        height: u32,
        fonts: Vec<Vec<u8>>,
    ) -> Result<Self, GpuError> {
        Self::new_headless_inner(width, height, Some(fonts), None)
    }

    /// Create a headless offscreen GPU renderer using only the supplied TTF/OTF
    /// font blobs and an explicit BCP-47 shaping locale (e.g. `"ar-EG"`,
    /// `"fr-FR"`, `"zh-Hans"`, `"zh-Hant"`, `"ja"`, `"ko"`).
    pub fn new_headless_with_fonts_and_locale(
        width: u32,
        height: u32,
        fonts: Vec<Vec<u8>>,
        locale: &str,
    ) -> Result<Self, GpuError> {
        Self::new_headless_inner(width, height, Some(fonts), Some(locale))
    }

    fn new_headless_inner(
        width: u32,
        height: u32,
        fonts: Option<Vec<Vec<u8>>>,
        locale: Option<&str>,
    ) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = request_adapter(&instance, None)?;
        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = Self::from_adapter(
            instance,
            adapter,
            None,
            target_format,
            width,
            height,
            FontConfig {
                blobs: fonts,
                locale,
            },
        )?;
        let (w, h) = renderer.clamp_dims(width, height);
        renderer.ensure_offscreen(w, h);
        Ok(renderer)
    }

    /// Create a windowed GPU renderer targeting `surface_target` (e.g.
    /// `Arc<winit::window::Window>`) using the system font database.
    pub fn new_windowed(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        Self::new_windowed_inner(target, width, height, None, None)
    }

    /// Create a windowed GPU renderer targeting `surface_target` using only the
    /// supplied TTF/OTF font blobs with zero OS font directory scanning.
    pub fn new_windowed_with_fonts(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        fonts: Vec<Vec<u8>>,
    ) -> Result<Self, GpuError> {
        Self::new_windowed_inner(target, width, height, Some(fonts), None)
    }

    /// Create a windowed GPU renderer targeting `surface_target` using only the
    /// supplied TTF/OTF font blobs and an explicit BCP-47 shaping locale (e.g.
    /// `"ar-EG"`, `"fr-FR"`, `"zh-Hans"`, `"zh-Hant"`, `"ja"`, `"ko"`).
    pub fn new_windowed_with_fonts_and_locale(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        fonts: Vec<Vec<u8>>,
        locale: &str,
    ) -> Result<Self, GpuError> {
        Self::new_windowed_inner(target, width, height, Some(fonts), Some(locale))
    }

    fn new_windowed_inner(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        fonts: Option<Vec<Vec<u8>>>,
        locale: Option<&str>,
    ) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(target)
            .map_err(|e| GpuError(format!("create_surface: {e}")))?;
        let adapter = request_adapter(&instance, Some(&surface))?;
        let caps = surface.get_capabilities(&adapter);
        let max_dim = adapter.limits().max_texture_dimension_2d.max(1);
        let config = pick_surface_config(&caps, None, width, height, max_dim)?;
        let target_format = config.format;

        let mut renderer = Self::from_adapter(
            instance,
            adapter,
            Some(surface),
            target_format,
            config.width,
            config.height,
            FontConfig {
                blobs: fonts,
                locale,
            },
        )?;
        let (w, h) = renderer.clamp_dims(config.width, config.height);
        let mut config = config;
        config.width = w;
        config.height = h;
        if let Some(surf) = &renderer.surface {
            surf.configure(&renderer.device, &config);
        }
        renderer.surface_config = Some(config);
        Ok(renderer)
    }

    /// Create a GPU renderer sharing an existing `wgpu::Device` and `wgpu::Queue`
    /// (e.g. from `eframe`/`egui_wgpu::RenderState`) for zero-copy texture rendering.
    pub fn from_shared_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        fonts: Option<Vec<Vec<u8>>>,
        locale: Option<&str>,
    ) -> Result<Self, GpuError> {
        Self::init_with_device(
            None,
            None,
            device,
            queue,
            None,
            target_format,
            width,
            height,
            "shared wgpu device".to_string(),
            FontConfig {
                blobs: fonts,
                locale,
            },
        )
    }

    fn from_adapter(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        surface: Option<wgpu::Surface<'static>>,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        font_config: FontConfig<'_>,
    ) -> Result<Self, GpuError> {
        let info = adapter.get_info();
        let adapter_label = format!("{} ({:?})", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vn-gpu device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| GpuError(format!("request_device: {e}")))?;

        Self::init_with_device(
            Some(instance),
            Some(adapter),
            device,
            queue,
            surface,
            target_format,
            width,
            height,
            adapter_label,
            font_config,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn init_with_device(
        instance: Option<wgpu::Instance>,
        adapter: Option<wgpu::Adapter>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: Option<wgpu::Surface<'static>>,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        adapter_label: String,
        font_config: FontConfig<'_>,
    ) -> Result<Self, GpuError> {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vn-gpu shaders"),
            source: wgpu::ShaderSource::Wgsl(SHADERS.into()),
        });

        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let globals = Globals {
            viewport: [
                width.clamp(1, max_dim) as f32,
                height.clamp(1, max_dim) as f32,
            ],
            target_is_srgb: u32::from(target_format.is_srgb()),
            _pad: 0,
        };
        let globals_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vn-gpu globals"),
            contents: bytemuck::bytes_of(&globals),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bg"),
            layout: &globals_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tex bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vn-gpu linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let (rect_pipeline, quad_pipeline, icon_pipeline) =
            build_pipelines(&device, &shader, &globals_bgl, &tex_bgl, target_format);

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            surface,
            surface_config: None,
            target_format,
            shader,
            globals_buf,
            globals_bgl,
            globals_bg,
            tex_bgl,
            sampler,
            rect_pipeline,
            quad_pipeline,
            icon_pipeline,
            rect_buf: GrowableBuffer::new("rect instances", wgpu::BufferUsages::VERTEX),
            quad_buf: GrowableBuffer::new("quad instances", wgpu::BufferUsages::VERTEX),
            icon_buf: GrowableBuffer::new("icon instances", wgpu::BufferUsages::VERTEX),
            readback_buf: GrowableBuffer::new(
                "vn-gpu readback",
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            ),
            scratch: FrameScratch::default(),
            next_tex_id: 0,
            images: LruCache::new(DEFAULT_IMAGE_CACHE_BUDGET),
            text_cache: LruCache::new(DEFAULT_TEXT_CACHE_BUDGET),
            layout_cache: LruCache::new(DEFAULT_LAYOUT_CACHE_MAX_ENTRIES),
            font_system: build_font_system(font_config),
            swash: SwashCache::new(),
            adapter_label,
            offscreen: None,
        })
    }

    fn max_texture_dim(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d.max(1)
    }

    fn clamp_dims(&self, width: u32, height: u32) -> (u32, u32) {
        let max_dim = self.max_texture_dim();
        (width.clamp(1, max_dim), height.clamp(1, max_dim))
    }

    fn alloc_tex_id(&mut self) -> u64 {
        self.next_tex_id = self.next_tex_id.wrapping_add(1);
        self.next_tex_id
    }

    /// Human-readable GPU adapter name and backend (e.g. `"RTX ... (Dx12)"`).
    pub fn adapter_info(&self) -> &str {
        &self.adapter_label
    }

    /// Active render target texture format.
    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Maximum supported 2D texture dimension on the active GPU device.
    pub fn max_texture_dimension_2d(&self) -> u32 {
        self.max_texture_dim()
    }

    /// Number of loaded font faces in the shaping database.
    pub fn font_count(&self) -> usize {
        self.font_system.db().faces().count()
    }

    /// Active BCP-47 locale configured on the shaping font system.
    pub fn font_locale(&self) -> &str {
        self.font_system.locale()
    }

    /// Total number of persistent instance buffer allocations since creation
    /// (steady-state frames perform zero allocations).
    pub fn buffer_alloc_count(&self) -> u64 {
        self.rect_buf.alloc_count + self.quad_buf.alloc_count + self.icon_buf.alloc_count
    }

    /// Rebuild all render pipelines for a new target format and invalidate any
    /// cached offscreen render target.
    pub fn rebuild_pipelines_for_format(&mut self, format: wgpu::TextureFormat) {
        if self.target_format == format {
            return;
        }
        self.target_format = format;
        let (rect_pipeline, quad_pipeline, icon_pipeline) = build_pipelines(
            &self.device,
            &self.shader,
            &self.globals_bgl,
            &self.tex_bgl,
            format,
        );
        self.rect_pipeline = rect_pipeline;
        self.quad_pipeline = quad_pipeline;
        self.icon_pipeline = icon_pipeline;
        self.offscreen = None;
    }

    /// Load an embedded TTF/OTF font into the shaping engine.
    pub fn load_font_data(&mut self, bytes: Vec<u8>) {
        let had_faces = self.font_system.db().faces().next().is_some();
        self.font_system.db_mut().load_font_data(bytes);
        if !had_faces {
            let first_family = self
                .font_system
                .db()
                .faces()
                .next()
                .and_then(|face| face.families.first())
                .map(|(name, _)| name.clone());
            if let Some(family) = first_family {
                self.font_system.db_mut().set_sans_serif_family(family);
            }
        }
        self.text_cache.clear();
    }

    /// Whether a live window surface is currently attached.
    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    /// Detach the window surface (Android `suspended`).
    pub fn detach_surface(&mut self) {
        self.surface = None;
        self.surface_config = None;
    }

    /// Attach or recreate a window surface on the existing device (Android `resumed`).
    /// Rebuilds render pipelines automatically if the new surface requires a
    /// different texture format.
    pub fn attach_surface(
        &mut self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<(), GpuError> {
        let (Some(instance), Some(adapter)) = (&self.instance, &self.adapter) else {
            return Err(GpuError(
                "cannot attach a window surface to a shared-device renderer".to_string(),
            ));
        };
        let surface = instance
            .create_surface(target)
            .map_err(|e| GpuError(format!("create_surface: {e}")))?;
        let caps = surface.get_capabilities(adapter);
        let max_dim = self.max_texture_dim();
        let config = pick_surface_config(&caps, Some(self.target_format), width, height, max_dim)?;
        if config.format != self.target_format {
            self.rebuild_pipelines_for_format(config.format);
        }
        surface.configure(&self.device, &config);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        Ok(())
    }

    /// Reconfigure the surface for a new logical/physical viewport size.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (w, h) = self.clamp_dims(width, height);
        if let (Some(surface), Some(cfg)) = (&self.surface, &mut self.surface_config) {
            if cfg.width != w || cfg.height != h {
                cfg.width = w;
                cfg.height = h;
                surface.configure(&self.device, cfg);
            }
        }
    }

    /// Upload a decoded RGBA8 image into the bounded LRU GPU texture cache if
    /// not already present, returning an error if the texture is invalid or
    /// exceeds the cache byte budget.
    pub fn try_ensure_image(&mut self, id: &str, image: &DecodedImage) -> Result<(), GpuError> {
        if self.images.get_touch(id).is_some() {
            return Ok(());
        }
        let max_dim = self.max_texture_dim();
        let byte_size =
            validate_rgba_texture(image.width, image.height, image.rgba.len(), max_dim)?;
        if byte_size > self.images.budget() {
            return Err(GpuError(format!(
                "image '{id}' ({byte_size} bytes) exceeds image cache budget ({} bytes)",
                self.images.budget()
            )));
        }
        let texture = self.upload_rgba_texture(id, image.width, image.height, &image.rgba)?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(id),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let tex_id = self.alloc_tex_id();
        self.images.insert(
            id.to_string(),
            GpuImage {
                tex_id,
                width: image.width,
                height: image.height,
                _texture: texture,
                bind_group,
            },
            byte_size,
        );
        Ok(())
    }

    /// Upload a decoded RGBA8 image into the GPU texture cache if not already
    /// present. Invalid textures are safely ignored without panicking.
    pub fn ensure_image(&mut self, id: &str, image: &DecodedImage) {
        let _ = self.try_ensure_image(id, image);
    }

    /// Whether `id` is already uploaded in the GPU image cache.
    pub fn has_image(&self, id: &str) -> bool {
        self.images.contains_key(id)
    }

    /// Update the GPU image cache byte budget, immediately evicting LRU entries
    /// if current usage exceeds `max_bytes`.
    pub fn set_image_cache_budget(&mut self, max_bytes: usize) {
        self.images.set_budget(max_bytes);
    }

    /// Configured byte budget of the GPU image cache.
    pub fn image_cache_budget(&self) -> usize {
        self.images.budget()
    }

    /// Current GPU memory usage (bytes) of cached RGBA images.
    pub fn image_cache_bytes(&self) -> usize {
        self.images.bytes()
    }

    /// Number of images currently held in the GPU image cache.
    pub fn image_cache_len(&self) -> usize {
        self.images.len()
    }

    /// Explicitly evict a single image from the GPU cache by `id`.
    pub fn evict_image(&mut self, id: &str) -> bool {
        self.images.remove(id)
    }

    /// Clear all cached GPU image textures.
    pub fn clear_images(&mut self) {
        self.images.clear();
    }

    /// Update the R8 shaped-text cache byte budget, immediately evicting LRU
    /// entries if current usage exceeds `max_bytes`.
    pub fn set_text_cache_budget(&mut self, max_bytes: usize) {
        self.text_cache.set_budget(max_bytes);
    }

    /// Configured byte budget of the R8 shaped-text cache.
    pub fn text_cache_budget(&self) -> usize {
        self.text_cache.budget()
    }

    /// Current GPU memory usage (bytes) of cached R8 text textures.
    pub fn text_cache_bytes(&self) -> usize {
        self.text_cache.bytes()
    }

    /// Number of entries currently held in the R8 shaped-text cache.
    pub fn text_cache_len(&self) -> usize {
        self.text_cache.len()
    }

    /// Number of shaped full-paragraph buffers held in the reveal-independent layout cache.
    pub fn layout_cache_len(&self) -> usize {
        self.layout_cache.len()
    }

    /// Clear all cached R8 shaped-text textures and shaped paragraph layout buffers.
    pub fn clear_text_cache(&mut self) {
        self.text_cache.clear();
        self.layout_cache.clear();
    }

    /// Clear both the GPU image cache and the R8 shaped-text/layout caches.
    pub fn clear_caches(&mut self) {
        self.images.clear();
        self.text_cache.clear();
        self.layout_cache.clear();
    }

    /// Returns a [`GpuTextMeasurer`] borrowing this renderer's `FontSystem` so
    /// `vn-ui` / `vn-player` layout uses exact shaped text measurements.
    #[must_use]
    pub fn text_measurer(&mut self) -> GpuTextMeasurer<'_> {
        GpuTextMeasurer {
            font_system: RefCell::new(&mut self.font_system),
        }
    }

    fn upload_rgba_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<wgpu::Texture, GpuError> {
        let max_dim = self.max_texture_dim();
        validate_rgba_texture(width, height, rgba.len(), max_dim)?;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok(texture)
    }

    fn upload_r8_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
        alpha: &[u8],
    ) -> wgpu::Texture {
        let max_dim = self.max_texture_dim();
        let w = width.clamp(1, max_dim);
        let h = height.clamp(1, max_dim);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            alpha,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        texture
    }

    fn ensure_offscreen(&mut self, width: u32, height: u32) {
        let (width, height) = self.clamp_dims(width, height);
        let matches = self
            .offscreen
            .as_ref()
            .is_some_and(|(w, h, _, _)| *w == width && *h == height);
        if matches {
            return;
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vn-gpu offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.offscreen = Some((width, height, tex, view));
    }

    fn shape_text_cached(
        &mut self,
        req: TextShapeReq<'_>,
    ) -> Option<(u64, f32, f32, f32, wgpu::BindGroup)> {
        self.font_system.db().faces().next()?;
        let text = req.text;
        let align = req.align;
        let direction = req.direction;
        let reveal_chars = req.reveal_chars;
        let size = if req.size.is_finite() {
            req.size.max(1.0)
        } else {
            16.0
        };
        let inner_w = if req.inner_w.is_finite() {
            req.inner_w.max(1.0)
        } else {
            1.0
        };
        let rect_h = if req.rect_h.is_finite() {
            req.rect_h.max(size * 1.6)
        } else {
            size * 1.6
        };

        let layout_key = LayoutCacheKey {
            text: text.to_string(),
            size_bits: size.to_bits(),
            width_bits: inner_w.to_bits(),
            height_bits: rect_h.to_bits(),
            align,
            direction,
        };

        if let Some(entry) = self.text_cache.get_touch(&layout_key) {
            if entry.reveal_chars == reveal_chars {
                return Some((
                    entry.tex_id,
                    entry.w as f32,
                    entry.h as f32,
                    entry.lines,
                    entry.bind_group.clone(),
                ));
            }
        }

        if self.layout_cache.get_touch(&layout_key).is_none() {
            let metrics = Metrics::new(size, size * 1.35);
            let mut buffer = Buffer::new(&mut self.font_system, metrics);
            buffer.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
            buffer.set_size(&mut self.font_system, Some(inner_w), Some(rect_h));

            let cosmic_align = match (align, direction) {
                (Align::Center, _) => cosmic_text::Align::Center,
                (Align::Start, Direction::Ltr) | (Align::End, Direction::Rtl) => {
                    cosmic_text::Align::Left
                }
                (Align::Start, Direction::Rtl) | (Align::End, Direction::Ltr) => {
                    cosmic_text::Align::Right
                }
            };

            let attrs = Attrs::new().family(Family::SansSerif);
            buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
            for line in &mut buffer.lines {
                line.set_align(Some(cosmic_align));
            }
            buffer.shape_until_scroll(&mut self.font_system, false);
            self.layout_cache.insert(layout_key.clone(), buffer, 1);
        }

        let max_dim = self.max_texture_dim();
        let buffer = self.layout_cache.get_touch(&layout_key)?;

        // Compute per-logical-line byte cutoffs by shaped clusters.
        // Shaping always runs on the full string so Arabic contextual joining,
        // Lam-Alef ligatures, tashkeel marks, and line breaks stay 100% stable.
        let line_byte_cutoffs: Option<Vec<Option<usize>>> =
            reveal_chars.map(|limit| compute_shaped_reveal_cutoffs(buffer, limit));

        let lines = buffer.layout_runs().count().max(1) as f32;
        let tex_w = (inner_w.ceil() as u32).clamp(1, max_dim);
        let tex_h = ((lines * size * 1.35).ceil().max(size * 1.6) as u32).clamp(1, max_dim);
        let mut alpha = vec![0u8; (tex_w as usize) * (tex_h as usize)];

        for run in buffer.layout_runs() {
            let cutoff_opt = line_byte_cutoffs
                .as_ref()
                .and_then(|c| c.get(run.line_i).copied().flatten());
            if cutoff_opt == Some(0) {
                continue;
            }
            for glyph in run.glyphs.iter() {
                if let Some(byte_cutoff) = cutoff_opt {
                    if glyph.start >= byte_cutoff {
                        continue;
                    }
                }
                let physical = glyph.physical((0.0, 0.0), 1.0);
                self.swash.with_pixels(
                    &mut self.font_system,
                    physical.cache_key,
                    TextColor::rgba(255, 255, 255, 255),
                    |gx, gy, glyph_color| {
                        let a = glyph_color.a();
                        if a == 0 {
                            return;
                        }
                        let px = physical.x + gx;
                        let py = run.line_y as i32 + physical.y + gy;
                        if px >= 0 && px < tex_w as i32 && py >= 0 && py < tex_h as i32 {
                            let idx = (py as u32 * tex_w + px as u32) as usize;
                            alpha[idx] = alpha[idx].max(a);
                        }
                    },
                );
            }
        }

        let texture = self.upload_r8_texture("text_r8", tex_w, tex_h, &alpha);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text bg"),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let tex_id = self.alloc_tex_id();
        let result = (
            tex_id,
            tex_w as f32,
            tex_h as f32,
            lines,
            bind_group.clone(),
        );
        let byte_size = alpha.len();
        self.text_cache.insert(
            layout_key,
            CachedTextTex {
                tex_id,
                w: tex_w,
                h: tex_h,
                lines,
                reveal_chars,
                _texture: texture,
                bind_group,
            },
            byte_size,
        );
        Some(result)
    }

    fn encode_frame(
        &mut self,
        view: &wgpu::TextureView,
        cmds: &[DrawCmd],
        reveals: &[(usize, usize)],
        clear: Color,
        width: u32,
        height: u32,
    ) {
        let (width, height) = self.clamp_dims(width, height);
        let globals = Globals {
            viewport: [width as f32, height as f32],
            target_is_srgb: u32::from(self.target_format.is_srgb()),
            _pad: 0,
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        let viewport_rect = Rect::new(0.0, 0.0, width as f32, height as f32);
        let full_scissor = [0u32, 0u32, width, height];

        for (cmd_idx, cmd) in cmds.iter().enumerate() {
            match cmd {
                DrawCmd::PushClip { rect } => {
                    let parent = scratch.clip_stack.last().copied().unwrap_or(viewport_rect);
                    scratch.clip_stack.push(intersect_clip(parent, *rect));
                }
                DrawCmd::PopClip => {
                    scratch.clip_stack.pop();
                }
                DrawCmd::Rect {
                    rect,
                    fill_top,
                    fill_bot,
                    radius,
                    border,
                    border_width,
                    inner_rule,
                    inner_rule_inset,
                    shadow,
                    shadow_blur,
                    shadow_offset_y,
                } => {
                    let scissor = match scratch.clip_stack.last() {
                        Some(&c) => match clip_to_scissor(c, width, height) {
                            Some(s) => s,
                            None => continue,
                        },
                        None => full_scissor,
                    };
                    let idx = scratch.rect_instances.len() as u32;
                    scratch.rect_instances.push(RectInstance {
                        rect: [rect.x, rect.y, rect.w, rect.h],
                        params: [*radius, *border_width, *inner_rule_inset, *shadow_blur],
                        colors: [
                            pack_rgba(*fill_top),
                            pack_rgba(*fill_bot),
                            pack_rgba(border.unwrap_or(Color::TRANSPARENT)),
                            pack_rgba(inner_rule.unwrap_or(Color::TRANSPARENT)),
                        ],
                        extra: [
                            pack_rgba(shadow.unwrap_or(Color::TRANSPARENT)),
                            shadow_offset_y.to_bits(),
                        ],
                    });
                    if let Some(Batch::Rects {
                        range,
                        scissor: prev_s,
                    }) = scratch.batches.last_mut()
                    {
                        if *prev_s == scissor {
                            range.end = idx + 1;
                            continue;
                        }
                    }
                    scratch.batches.push(Batch::Rects {
                        range: idx..idx + 1,
                        scissor,
                    });
                }
                DrawCmd::Icon {
                    icon,
                    cx,
                    cy,
                    size,
                    color,
                } => {
                    let scissor = match scratch.clip_stack.last() {
                        Some(&c) => match clip_to_scissor(c, width, height) {
                            Some(s) => s,
                            None => continue,
                        },
                        None => full_scissor,
                    };
                    let idx = scratch.icon_instances.len() as u32;
                    scratch.icon_instances.push(IconInstance {
                        geom: [*cx, *cy, *size, icon_id(*icon)],
                        color: color_f4(*color),
                    });
                    if let Some(Batch::Icons {
                        range,
                        scissor: prev_s,
                    }) = scratch.batches.last_mut()
                    {
                        if *prev_s == scissor {
                            range.end = idx + 1;
                            continue;
                        }
                    }
                    scratch.batches.push(Batch::Icons {
                        range: idx..idx + 1,
                        scissor,
                    });
                }
                DrawCmd::Image {
                    asset,
                    rect,
                    opacity,
                    cover,
                } => {
                    let scissor = match scratch.clip_stack.last() {
                        Some(&c) => match clip_to_scissor(c, width, height) {
                            Some(s) => s,
                            None => continue,
                        },
                        None => full_scissor,
                    };
                    let r = sanitize_rect(*rect);
                    if r.w <= 0.0 || r.h <= 0.0 {
                        continue;
                    }
                    if let Some(img) = self.images.get_touch(asset) {
                        let (dest, uv) = if *cover {
                            (r, cover_uv_crop(r, img.width, img.height))
                        } else {
                            let aspect = img.width as f32 / img.height.max(1) as f32;
                            (r.fit_aspect(aspect), [0.0, 0.0, 1.0, 1.0])
                        };
                        let tex_id = img.tex_id;
                        let bind_group = img.bind_group.clone();
                        let idx = scratch.quad_instances.len() as u32;
                        scratch.quad_instances.push(QuadInstance {
                            rect: [dest.x, dest.y, dest.w, dest.h],
                            uv,
                            tint: [1.0, 1.0, 1.0, *opacity],
                            mode: 0,
                        });
                        if let Some(Batch::Quads {
                            tex_id: prev_id,
                            range,
                            scissor: prev_s,
                            ..
                        }) = scratch.batches.last_mut()
                        {
                            if *prev_id == tex_id && *prev_s == scissor {
                                range.end = idx + 1;
                                continue;
                            }
                        }
                        scratch.batches.push(Batch::Quads {
                            tex_id,
                            bind_group,
                            range: idx..idx + 1,
                            scissor,
                        });
                    }
                }
                DrawCmd::Text {
                    text,
                    rect,
                    size,
                    color,
                    align,
                    direction,
                    reveal_clusters,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let scissor = match scratch.clip_stack.last() {
                        Some(&c) => match clip_to_scissor(c, width, height) {
                            Some(s) => s,
                            None => continue,
                        },
                        None => full_scissor,
                    };
                    let reveal_chars = reveals
                        .iter()
                        .rev()
                        .find(|(idx, _)| *idx == cmd_idx)
                        .map(|(_, count)| *count)
                        .or(*reveal_clusters);
                    if reveal_chars == Some(0) {
                        continue;
                    }
                    let r = sanitize_rect(*rect);
                    let pad = if r.w > 16.0 { 6.0 } else { 0.0 };
                    let inner_w = (r.w - pad * 2.0).max(1.0);
                    let Some((tex_id, tw, th, lines, tex_bg)) =
                        self.shape_text_cached(TextShapeReq {
                            text,
                            size: *size,
                            inner_w,
                            rect_h: r.h,
                            align: *align,
                            direction: *direction,
                            reveal_chars,
                        })
                    else {
                        continue;
                    };
                    let x = (r.x + pad).round();
                    let text_h = lines * (*size).max(1.0) * 1.35;
                    let y = (r.y + (r.h - text_h).max(0.0) / 2.0).round();
                    let idx = scratch.quad_instances.len() as u32;
                    scratch.quad_instances.push(QuadInstance {
                        rect: [x, y, tw, th],
                        uv: [0.0, 0.0, 1.0, 1.0],
                        tint: color_f4(*color),
                        mode: 1,
                    });
                    if let Some(Batch::Quads {
                        tex_id: prev_id,
                        range,
                        scissor: prev_s,
                        ..
                    }) = scratch.batches.last_mut()
                    {
                        if *prev_id == tex_id && *prev_s == scissor {
                            range.end = idx + 1;
                            continue;
                        }
                    }
                    scratch.batches.push(Batch::Quads {
                        tex_id,
                        bind_group: tex_bg,
                        range: idx..idx + 1,
                        scissor,
                    });
                }
            }
        }

        let rect_buf = self
            .rect_buf
            .write(&self.device, &self.queue, &scratch.rect_instances);
        let quad_buf = self
            .quad_buf
            .write(&self.device, &self.queue, &scratch.quad_instances);
        let icon_buf = self
            .icon_buf
            .write(&self.device, &self.queue, &scratch.icon_instances);

        let clear_rgba = color_f4(clear);
        let clear_col = if self.target_format.is_srgb() {
            let s2l = |c: f32| {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            wgpu::Color {
                r: s2l(clear_rgba[0]) as f64,
                g: s2l(clear_rgba[1]) as f64,
                b: s2l(clear_rgba[2]) as f64,
                a: 1.0,
            }
        } else {
            wgpu::Color {
                r: clear_rgba[0] as f64,
                g: clear_rgba[1] as f64,
                b: clear_rgba[2] as f64,
                a: 1.0,
            }
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vn-gpu frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vn-gpu main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_col),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            let mut current_scissor = full_scissor;
            for batch in &scratch.batches {
                match batch {
                    Batch::Rects { range, scissor } => {
                        if let Some(buf) = rect_buf {
                            if *scissor != current_scissor {
                                pass.set_scissor_rect(
                                    scissor[0], scissor[1], scissor[2], scissor[3],
                                );
                                current_scissor = *scissor;
                            }
                            pass.set_pipeline(&self.rect_pipeline);
                            pass.set_vertex_buffer(0, buf.slice(..));
                            pass.draw(0..6, range.clone());
                        }
                    }
                    Batch::Icons { range, scissor } => {
                        if let Some(buf) = icon_buf {
                            if *scissor != current_scissor {
                                pass.set_scissor_rect(
                                    scissor[0], scissor[1], scissor[2], scissor[3],
                                );
                                current_scissor = *scissor;
                            }
                            pass.set_pipeline(&self.icon_pipeline);
                            pass.set_vertex_buffer(0, buf.slice(..));
                            pass.draw(0..6, range.clone());
                        }
                    }
                    Batch::Quads {
                        bind_group,
                        range,
                        scissor,
                        ..
                    } => {
                        if let Some(buf) = quad_buf {
                            if *scissor != current_scissor {
                                pass.set_scissor_rect(
                                    scissor[0], scissor[1], scissor[2], scissor[3],
                                );
                                current_scissor = *scissor;
                            }
                            pass.set_pipeline(&self.quad_pipeline);
                            pass.set_bind_group(1, bind_group, &[]);
                            pass.set_vertex_buffer(0, buf.slice(..));
                            pass.draw(0..6, range.clone());
                        }
                    }
                }
            }
        }
        self.queue.submit(Some(encoder.finish()));
        self.scratch = scratch;
    }

    /// Render `cmds` directly to the attached window surface and present.
    pub fn render_to_surface(
        &mut self,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) -> Result<(), GpuError> {
        self.render_to_surface_with_reveals(cmds, &[], clear, width, height)
    }

    /// Render `cmds` directly to the attached window surface with optional
    /// per-command glyph-cluster `reveal_chars` overrides `(cmd_index, chars)`.
    pub fn render_to_surface_with_reveals(
        &mut self,
        cmds: &[DrawCmd],
        reveals: &[(usize, usize)],
        clear: Color,
        width: u32,
        height: u32,
    ) -> Result<(), GpuError> {
        self.resize(width, height);
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| GpuError("no surface attached".to_string()))?;
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                if let Some(cfg) = &self.surface_config {
                    surface.configure(&self.device, cfg);
                }
                return Ok(());
            }
            other => return Err(GpuError(format!("surface error: {other:?}"))),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.encode_frame(&view, cmds, reveals, clear, width, height);
        self.queue.present(frame);
        Ok(())
    }

    /// Render `cmds` directly into a caller-owned `wgpu::TextureView` (zero CPU readback),
    /// ideal for embedding inside `egui_wgpu` / `eframe` on a shared `wgpu::Device`.
    pub fn render_to_texture_view(
        &mut self,
        view: &wgpu::TextureView,
        cmds: &[DrawCmd],
        reveals: &[(usize, usize)],
        clear: Color,
        width: u32,
        height: u32,
    ) {
        let (w, h) = self.clamp_dims(width, height);
        self.encode_frame(view, cmds, reveals, clear, w, h);
    }

    /// Render `cmds` offscreen on the GPU and read back tightly packed RGBA8 pixels.
    pub fn render_to_rgba(
        &mut self,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, GpuError> {
        self.render_to_rgba_with_reveals(cmds, &[], clear, width, height)
    }

    /// Render `cmds` offscreen on the GPU with optional per-command
    /// glyph-cluster `reveal_chars` overrides `(cmd_index, chars)` and read
    /// back tightly packed RGBA8 pixels.
    pub fn render_to_rgba_with_reveals(
        &mut self,
        cmds: &[DrawCmd],
        reveals: &[(usize, usize)],
        clear: Color,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, GpuError> {
        let (w, h) = self.clamp_dims(width, height);
        self.ensure_offscreen(w, h);
        let view = self
            .offscreen
            .as_ref()
            .expect("offscreen created")
            .3
            .clone();
        self.encode_frame(&view, cmds, reveals, clear, w, h);

        let bytes_per_row = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = bytes_per_row.div_ceil(align) * align;
        let copy_size = (padded_row as u64) * (h as u64);
        let readback = self.readback_buf.ensure_capacity(&self.device, copy_size);
        let tex = &self.offscreen.as_ref().expect("offscreen created").2;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vn-gpu copy"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(0..copy_size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|e| GpuError(format!("readback channel: {e}")))?
            .map_err(|e| GpuError(format!("map_async: {e}")))?;

        let data = slice
            .get_mapped_range()
            .map_err(|e| GpuError(format!("map range: {e}")))?;
        let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for row in 0..h {
            let start = (row * padded_row) as usize;
            out.extend_from_slice(&data[start..start + bytes_per_row as usize]);
        }
        drop(data);
        readback.unmap();
        Ok(out)
    }

    /// Render a frame offscreen and wait for GPU completion (for benchmarking
    /// without readback overhead).
    pub fn render_offscreen_sync(
        &mut self,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) {
        let (w, h) = self.clamp_dims(width, height);
        self.ensure_offscreen(w, h);
        let view = self
            .offscreen
            .as_ref()
            .expect("offscreen created")
            .3
            .clone();
        self.encode_frame(&view, cmds, &[], clear, w, h);
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vn_ui::{draw_list, resolve, ButtonStyle, Layout, Node, Size, Theme, UiState};

    fn require_adapter() -> bool {
        std::env::var("VN_GPU_REQUIRE_ADAPTER")
            .map(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    }

    fn headless_or_skip(
        width: u32,
        height: u32,
        fonts: Option<Vec<Vec<u8>>>,
    ) -> Option<GpuRenderer> {
        let res = match fonts {
            Some(f) => GpuRenderer::new_headless_with_fonts(width, height, f),
            None => GpuRenderer::new_headless(width, height),
        };
        match res {
            Ok(g) => Some(g),
            Err(e) => {
                if require_adapter() {
                    panic!("VN_GPU_REQUIRE_ADAPTER is set, but no GPU adapter was available: {e}");
                }
                eprintln!("skipping GPU test (no adapter): {e}");
                None
            }
        }
    }

    fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn load_arabic_font() -> Option<Vec<u8>> {
        let candidates = [
            "/usr/share/fonts/truetype/noto/NotoKufiArabic-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    #[test]
    fn headless_gpu_renders_parchment_ui() {
        let Some(mut gpu) = headless_or_skip(320, 120, None) else {
            return;
        };
        let tree = Node::panel(
            "bar",
            Layout::Row,
            vec![
                Node::icon("coin", Icon::Coin, 16.0, None),
                Node::button("save", "Save", true)
                    .with_button_style(ButtonStyle::Underline)
                    .with_icon(Icon::Save)
                    .with_size(Size::Fixed(96.0)),
            ],
        )
        .with_padding(12.0)
        .with_gap(8.0);
        let placed = resolve(&tree, Rect::new(0.0, 0.0, 320.0, 120.0), Direction::Ltr);
        let theme = Theme::parchment();
        let cmds = draw_list(&placed, &theme, &UiState::default(), Direction::Ltr);
        let rgba = gpu.render_to_rgba(&cmds, theme.clear, 320, 120).unwrap();
        assert_eq!(rgba.len(), 320 * 120 * 4);
        let p = pixel(&rgba, 320, 160, 60);
        assert!(
            p[0] > 200 && p[1] > 180,
            "expected parchment pixel, got {p:?}"
        );
    }

    #[test]
    fn cover_uv_crop_has_zero_bleed_pixels() {
        let Some(mut gpu) = headless_or_skip(200, 150, Some(vec![])) else {
            return;
        };
        // 200x50 wide image: left 50px red, center 100px green, right 50px blue.
        let (img_w, img_h) = (200u32, 50u32);
        let mut data = Vec::with_capacity((img_w * img_h * 4) as usize);
        for _y in 0..img_h {
            for x in 0..img_w {
                if x < 50 {
                    data.extend_from_slice(&[255, 0, 0, 255]);
                } else if x < 150 {
                    data.extend_from_slice(&[0, 255, 0, 255]);
                } else {
                    data.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        gpu.try_ensure_image(
            "wide",
            &DecodedImage {
                width: img_w,
                height: img_h,
                rgba: data,
            },
        )
        .unwrap();

        let cmds = vec![DrawCmd::Image {
            asset: "wide".to_string(),
            rect: Rect::new(50.0, 25.0, 100.0, 100.0),
            opacity: 1.0,
            cover: true,
        }];
        let rgba = gpu
            .render_to_rgba(&cmds, Color::rgb(0, 0, 0), 200, 150)
            .unwrap();

        // Center of destination rect must sample the cropped green center band.
        let center = pixel(&rgba, 200, 100, 75);
        assert!(
            center[1] > 220 && center[0] < 20 && center[2] < 20,
            "expected green cropped center, got {center:?}"
        );
        // Pixels outside the destination rect must remain pure black (zero bleed).
        for &(x, y) in &[
            (10, 75),
            (48, 75),
            (152, 75),
            (190, 75),
            (100, 10),
            (100, 140),
        ] {
            let p = pixel(&rgba, 200, x, y);
            assert_eq!(p, [0, 0, 0, 255], "unexpected bleed at ({x},{y}): {p:?}");
        }
    }

    #[test]
    fn push_clip_scissor_clips_nested_and_restores() {
        let Some(mut gpu) = headless_or_skip(160, 120, Some(vec![])) else {
            return;
        };
        let cmds = vec![
            DrawCmd::PushClip {
                rect: Rect::new(20.0, 20.0, 80.0, 80.0),
            },
            DrawCmd::simple_rect(
                Rect::new(0.0, 0.0, 160.0, 120.0),
                Color::rgb(240, 20, 20),
                0.0,
                None,
            ),
            DrawCmd::PushClip {
                rect: Rect::new(40.0, 40.0, 30.0, 30.0),
            },
            DrawCmd::simple_rect(
                Rect::new(0.0, 0.0, 160.0, 120.0),
                Color::rgb(20, 20, 240),
                0.0,
                None,
            ),
            DrawCmd::PopClip,
            // Disjoint nested clip must not panic and must draw nothing.
            DrawCmd::PushClip {
                rect: Rect::new(120.0, 20.0, 30.0, 30.0),
            },
            DrawCmd::simple_rect(
                Rect::new(0.0, 0.0, 160.0, 120.0),
                Color::rgb(255, 255, 0),
                0.0,
                None,
            ),
            DrawCmd::PopClip,
            DrawCmd::PopClip,
            // After all pops, drawing outside the old clip must succeed.
            DrawCmd::simple_rect(
                Rect::new(120.0, 20.0, 25.0, 25.0),
                Color::rgb(20, 230, 20),
                0.0,
                None,
            ),
        ];

        let rgba = gpu
            .render_to_rgba(&cmds, Color::rgb(0, 0, 0), 160, 120)
            .unwrap();

        // Outside outer clip: clear black.
        assert_eq!(pixel(&rgba, 160, 5, 5), [0, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 160, 110, 60), [0, 0, 0, 255]);
        // Inside outer clip, outside inner clip: red.
        let outer = pixel(&rgba, 160, 30, 30);
        assert!(
            outer[0] > 220 && outer[2] < 40,
            "expected red, got {outer:?}"
        );
        // Inside inner clip: blue.
        let inner = pixel(&rgba, 160, 55, 55);
        assert!(
            inner[2] > 220 && inner[0] < 40,
            "expected blue, got {inner:?}"
        );
        // Restored after PopClip: green.
        let restored = pixel(&rgba, 160, 130, 30);
        assert!(
            restored[1] > 210 && restored[0] < 40,
            "expected green, got {restored:?}"
        );
    }

    #[test]
    fn image_lru_cache_enforces_byte_budget_evict_and_clear() {
        let Some(mut gpu) = headless_or_skip(64, 64, Some(vec![])) else {
            return;
        };
        // Each 16x16 RGBA image is 1024 bytes.
        let mk = |r: u8| DecodedImage {
            width: 16,
            height: 16,
            rgba: vec![r; 16 * 16 * 4],
        };
        gpu.set_image_cache_budget(2048);
        gpu.try_ensure_image("a", &mk(10)).unwrap();
        gpu.try_ensure_image("b", &mk(20)).unwrap();
        assert_eq!(gpu.image_cache_bytes(), 2048);
        assert_eq!(gpu.image_cache_len(), 2);

        // Touch "a" so "b" becomes least recently used.
        gpu.try_ensure_image("a", &mk(10)).unwrap();
        gpu.try_ensure_image("c", &mk(30)).unwrap();
        assert!(gpu.has_image("a"));
        assert!(!gpu.has_image("b"));
        assert!(gpu.has_image("c"));
        assert_eq!(gpu.image_cache_bytes(), 2048);

        assert!(gpu.evict_image("a"));
        assert!(!gpu.evict_image("a"));
        assert_eq!(gpu.image_cache_bytes(), 1024);

        gpu.clear_images();
        assert_eq!(gpu.image_cache_len(), 0);
        assert_eq!(gpu.image_cache_bytes(), 0);
    }

    #[test]
    fn invalid_textures_are_rejected_without_panic() {
        let Some(mut gpu) = headless_or_skip(64, 64, Some(vec![])) else {
            return;
        };
        // Zero width / height.
        assert!(gpu
            .try_ensure_image(
                "z0",
                &DecodedImage {
                    width: 0,
                    height: 4,
                    rgba: vec![]
                }
            )
            .is_err());
        assert!(gpu
            .try_ensure_image(
                "z1",
                &DecodedImage {
                    width: 4,
                    height: 0,
                    rgba: vec![]
                }
            )
            .is_err());
        // Mismatched buffer length.
        assert!(gpu
            .try_ensure_image(
                "short",
                &DecodedImage {
                    width: 4,
                    height: 4,
                    rgba: vec![0; 12]
                }
            )
            .is_err());
        // Overflowing dimensions.
        assert!(gpu
            .try_ensure_image(
                "overflow",
                &DecodedImage {
                    width: u32::MAX,
                    height: u32::MAX,
                    rgba: vec![]
                }
            )
            .is_err());
        // Exceeding device max_texture_dimension_2d.
        let over_dim = gpu.max_texture_dimension_2d() + 1;
        assert!(gpu
            .try_ensure_image(
                "oversized",
                &DecodedImage {
                    width: over_dim,
                    height: 1,
                    rgba: vec![0; (over_dim as usize) * 4],
                }
            )
            .is_err());

        // Non-fallible ensure_image must also not panic and must not cache invalid entries.
        gpu.ensure_image(
            "safe_skip",
            &DecodedImage {
                width: 2,
                height: 2,
                rgba: vec![0; 3],
            },
        );
        assert!(!gpu.has_image("safe_skip"));
        assert_eq!(gpu.image_cache_len(), 0);
    }

    #[test]
    fn new_with_fonts_skips_os_scan_and_steady_frames_have_zero_buffer_churn() {
        let Some(mut gpu) = headless_or_skip(128, 64, Some(vec![])) else {
            return;
        };
        assert_eq!(
            gpu.font_count(),
            0,
            "new_headless_with_fonts must not scan OS fonts"
        );

        let img = DecodedImage {
            width: 8,
            height: 8,
            rgba: vec![255; 8 * 8 * 4],
        };
        gpu.try_ensure_image("white", &img).unwrap();
        let cmds = vec![
            DrawCmd::simple_rect(
                Rect::new(4.0, 4.0, 40.0, 20.0),
                Color::rgb(200, 100, 50),
                4.0,
                None,
            ),
            DrawCmd::Image {
                asset: "white".to_string(),
                rect: Rect::new(50.0, 4.0, 20.0, 20.0),
                opacity: 1.0,
                cover: false,
            },
            DrawCmd::Icon {
                icon: Icon::Star,
                cx: 96.0,
                cy: 24.0,
                size: 16.0,
                color: Color::rgb(255, 220, 40),
            },
        ];

        gpu.render_offscreen_sync(&cmds, Color::rgb(0, 0, 0), 128, 64);
        let after_first = gpu.buffer_alloc_count();
        assert!(after_first > 0);
        for _ in 0..5 {
            gpu.render_offscreen_sync(&cmds, Color::rgb(0, 0, 0), 128, 64);
        }
        assert_eq!(
            gpu.buffer_alloc_count(),
            after_first,
            "steady-state frames must not reallocate instance buffers"
        );

        // Verify pipeline rebuild on target format switch works cleanly.
        gpu.rebuild_pipelines_for_format(wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(gpu.target_format(), wgpu::TextureFormat::Rgba8UnormSrgb);
        let rgba = gpu
            .render_to_rgba(&cmds, Color::rgb(0, 0, 0), 128, 64)
            .unwrap();
        assert_eq!(rgba.len(), 128 * 64 * 4);
    }

    #[test]
    fn arabic_rtl_reveal_clusters_and_per_line_alignment() {
        let Some(font_bytes) = load_arabic_font() else {
            eprintln!("skipping Arabic font test (no Arabic TTF found on host)");
            return;
        };
        let Some(mut gpu) = headless_or_skip(400, 140, Some(vec![font_bytes])) else {
            return;
        };
        assert!(gpu.font_count() >= 1);

        // Escaped Arabic phrase ("Last Night Cafe"): no raw Arabic codepoints in .rs.
        let ar_phrase = "\u{0645}\u{0642}\u{0647}\u{0649} \u{0622}\u{062E}\u{0631} \u{0627}\u{0644}\u{0644}\u{064A}\u{0644}";
        let cmd = vec![DrawCmd::Text {
            text: ar_phrase.to_string(),
            rect: Rect::new(20.0, 20.0, 360.0, 60.0),
            size: 28.0,
            color: Color::rgb(255, 255, 255),
            align: Align::Start,
            direction: Direction::Rtl,
            reveal_clusters: None,
        }];
        let clear = Color::rgb(0, 0, 0);

        let r0 = gpu
            .render_to_rgba_with_reveals(&cmd, &[(0, 0)], clear, 400, 140)
            .unwrap();
        let r4 = gpu
            .render_to_rgba_with_reveals(&cmd, &[(0, 4)], clear, 400, 140)
            .unwrap();
        let rfull = gpu
            .render_to_rgba_with_reveals(&cmd, &[], clear, 400, 140)
            .unwrap();

        let lit_coords = |buf: &[u8]| -> Vec<(u32, u32)> {
            let mut pts = Vec::new();
            for y in 0..140u32 {
                for x in 0..400u32 {
                    let p = pixel(buf, 400, x, y);
                    if p[0] > 40 {
                        pts.push((x, y));
                    }
                }
            }
            pts
        };

        let pts0 = lit_coords(&r0);
        let pts4 = lit_coords(&r4);
        let pts_full = lit_coords(&rfull);

        assert!(pts0.is_empty(), "reveal_chars=0 must draw zero text pixels");
        assert!(
            !pts4.is_empty(),
            "reveal_chars=4 must draw visible Arabic glyphs"
        );
        assert!(
            pts_full.len() > pts4.len(),
            "full text ({}) must have more lit pixels than reveal_chars=4 ({})",
            pts_full.len(),
            pts4.len()
        );

        // Pre-shaped cluster guarantee: every pixel lit at reveal=4 stays lit at
        // the exact same coordinate in the full render (no shaping/position jump).
        let mut stable = 0usize;
        for &(x, y) in &pts4 {
            if pixel(&rfull, 400, x, y)[0] > 40 {
                stable += 1;
            }
        }
        assert_eq!(
            stable,
            pts4.len(),
            "all pixels from partial Arabic reveal must match exact full-text positions"
        );

        // Multi-line RTL alignment: shorter second line must align to the right edge.
        let multiline = format!("{ar_phrase}\n\u{0642}\u{0647}\u{0648}\u{0629}");
        let multi_cmd = vec![DrawCmd::Text {
            text: multiline,
            rect: Rect::new(20.0, 10.0, 360.0, 120.0),
            size: 24.0,
            color: Color::rgb(255, 255, 255),
            align: Align::Start,
            direction: Direction::Rtl,
            reveal_clusters: None,
        }];
        let rmulti = gpu.render_to_rgba(&multi_cmd, clear, 400, 140).unwrap();
        let multi_pts = lit_coords(&rmulti);
        assert!(!multi_pts.is_empty());
        let min_y = multi_pts.iter().map(|&(_, y)| y).min().unwrap();
        let max_y = multi_pts.iter().map(|&(_, y)| y).max().unwrap();
        let mid_y = (min_y + max_y) / 2;
        let line1_max_x = multi_pts
            .iter()
            .filter(|&&(_, y)| y < mid_y)
            .map(|&(x, _)| x)
            .max()
            .unwrap_or(0);
        let line2_max_x = multi_pts
            .iter()
            .filter(|&&(_, y)| y > mid_y)
            .map(|&(x, _)| x)
            .max()
            .unwrap_or(0);
        assert!(
            line2_max_x > 250 && line1_max_x.abs_diff(line2_max_x) < 25,
            "second RTL line should align to right edge near line1 (line1_max_x={line1_max_x}, line2_max_x={line2_max_x})"
        );

        // Verify R8 text cache full key distinguishes Align::Start vs Align::End and enforces LRU budget.
        let before_entries = gpu.text_cache_len();
        let end_cmd = vec![DrawCmd::Text {
            text: ar_phrase.to_string(),
            rect: Rect::new(20.0, 20.0, 360.0, 60.0),
            size: 28.0,
            color: Color::rgb(255, 255, 255),
            align: Align::End,
            direction: Direction::Rtl,
            reveal_clusters: None,
        }];
        gpu.render_offscreen_sync(&end_cmd, clear, 400, 140);
        assert_eq!(
            gpu.text_cache_len(),
            before_entries + 1,
            "text cache key must distinguish Align variants"
        );

        let small_budget = 32 * 1024;
        gpu.set_text_cache_budget(small_budget);
        assert!(gpu.text_cache_bytes() <= small_budget);
        gpu.clear_text_cache();
        assert_eq!(gpu.text_cache_bytes(), 0);
        assert_eq!(gpu.text_cache_len(), 0);
    }

    #[test]
    fn surface_caps_guards_reject_empty_formats_and_alpha_modes() {
        let empty_formats = wgpu::SurfaceCapabilities {
            formats: vec![],
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format_capabilities: vec![],
        };
        assert!(pick_surface_config(&empty_formats, None, 800, 600, 4096).is_err());

        let empty_alpha = wgpu::SurfaceCapabilities {
            formats: vec![wgpu::TextureFormat::Bgra8Unorm],
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format_capabilities: vec![],
        };
        assert!(pick_surface_config(&empty_alpha, None, 800, 600, 4096).is_err());

        // Valid caps with dimension clamping.
        let valid = wgpu::SurfaceCapabilities {
            formats: vec![
                wgpu::TextureFormat::Bgra8UnormSrgb,
                wgpu::TextureFormat::Bgra8Unorm,
            ],
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format_capabilities: vec![],
        };
        let cfg = pick_surface_config(&valid, None, 0, 99999, 2048).unwrap();
        assert_eq!(cfg.format, wgpu::TextureFormat::Bgra8Unorm);
        assert_eq!(cfg.width, 1);
        assert_eq!(cfg.height, 2048);
        assert_eq!(cfg.present_mode, wgpu::PresentMode::Fifo);
    }

    #[test]
    fn phase_d_shaped_clusters_keep_tashkeel_lam_alef_and_bidi_intact() {
        const AR_FONT: &[u8] =
            include_bytes!("../../vn-editor-app/assets/fonts/NotoNaskhArabic-Regular.ttf");

        let mut fs = FontSystem::new_with_locale_and_db(
            "ar-EG".to_string(),
            cosmic_text::fontdb::Database::new(),
        );
        fs.db_mut().load_font_data(AR_FONT.to_vec());

        let shape = |fs: &mut FontSystem, text: &str, width: f32| -> Buffer {
            let mut buf = Buffer::new(fs, Metrics::new(28.0, 28.0 * 1.35));
            buf.set_wrap(fs, Wrap::WordOrGlyph);
            buf.set_size(fs, Some(width), Some(200.0));
            buf.set_text(
                fs,
                text,
                Attrs::new().family(Family::SansSerif),
                Shaping::Advanced,
            );
            for line in &mut buf.lines {
                line.set_align(Some(cosmic_text::Align::Right));
            }
            buf.shape_until_scroll(fs, false);
            buf
        };

        // 1. Lam-Alef ligature with tashkeel: sin+fatha, lam+fatha+alef, mim.
        let salam_tashkeel = "\u{0633}\u{064e}\u{0644}\u{064e}\u{0627}\u{0645}";
        let buf_salam = shape(&mut fs, salam_tashkeel, 320.0);
        let clusters_salam = shaped_cluster_ranges(&buf_salam);
        assert_eq!(clusters_salam.len(), 1);
        // Raw UAX #29 has 4 graphemes (sin+fatha, lam+fatha, alef, mim),
        // but shaped clusters merge lam+fatha+alef into ONE ligature cluster => 3 clusters!
        assert_eq!(
            clusters_salam[0].len(),
            3,
            "Lam-Alef + tashkeel must be a single shaped cluster, got {:?}",
            clusters_salam[0]
        );
        // Verify cutoff at reveal=2 covers the entire Lam-Alef ligature byte range.
        let cut2 = compute_shaped_reveal_cutoffs(&buf_salam, 2);
        let lam_alef_end = "\u{0633}\u{064e}\u{0644}\u{064e}\u{0627}".len();
        assert_eq!(cut2, vec![Some(lam_alef_end)]);

        // 2. Heavy tashkeel (fatha, sukun, tanween fath): marhaban.
        let marhaban = "\u{0645}\u{064e}\u{0631}\u{0652}\u{062d}\u{064e}\u{0628}\u{064b}\u{0627}";
        let buf_m = shape(&mut fs, marhaban, 320.0);
        let clusters_m = shaped_cluster_ranges(&buf_m);
        // No cluster boundary may fall on a combining tashkeel mark (U+064B..=U+065F).
        for c in &clusters_m[0] {
            let first = marhaban[c.start..].chars().next().unwrap();
            assert!(
                !('\u{064b}'..='\u{065f}').contains(&first),
                "cluster must never start on a combining tashkeel mark: U+{:04X}",
                first as u32
            );
        }

        // 3. Mixed Arabic + Latin + digits BiDi order.
        let bidi = "\u{062a}\u{0642}\u{064a}\u{064a}\u{0645} 4.5 Cafe \u{0645}\u{0628}\u{0631}\u{0648}\u{0643}!";
        let buf_bidi = shape(&mut fs, bidi, 480.0);
        let clusters_bidi = shaped_cluster_ranges(&buf_bidi);
        assert!(clusters_bidi[0].len() >= 10);
        // Clusters must be strictly increasing in logical byte order and non-overlapping.
        for pair in clusters_bidi[0].windows(2) {
            assert!(
                pair[0].end <= pair[1].start,
                "shaped clusters must be non-overlapping in logical order: {pair:?}"
            );
        }
        // Progressive reveal must monotonically add glyphs without ever changing any glyph's (x, line_y).
        let mut prev_count = 0usize;
        let total = clusters_bidi[0].len();
        for step in 0..=total {
            let cutoffs = compute_shaped_reveal_cutoffs(&buf_bidi, step);
            let mut drawn = 0usize;
            for run in buf_bidi.layout_runs() {
                let cutoff_opt = cutoffs.get(run.line_i).copied().flatten();
                if cutoff_opt == Some(0) {
                    continue;
                }
                for g in run.glyphs {
                    if let Some(bc) = cutoff_opt {
                        if g.start >= bc {
                            continue;
                        }
                    }
                    drawn += 1;
                }
            }
            assert!(
                drawn >= prev_count,
                "reveal step {step} regressed glyph count from {prev_count} to {drawn}"
            );
            prev_count = drawn;
        }
        let all_glyphs: usize = buf_bidi.layout_runs().map(|r| r.glyphs.len()).sum();
        assert_eq!(prev_count, all_glyphs);

        // 4. Text measurement returns positive finite dimensions for Arabic RTL text.
        let (mw, mh) = measure_text_with_font_system(&mut fs, bidi, 24.0, 260.0, Direction::Rtl);
        assert!(mw > 0.0 && mw <= 260.0);
        assert!(mh >= 24.0 * 1.6);
    }
}
