//! vn-gpu — cross-platform hardware GPU renderer (`wgpu` + WGSL) for
//! [`vn_ui::DrawCmd`] lists.
//!
//! Three GPU pipelines preserve exact painter's order with zero CPU
//! pixel-blending loops:
//! - Instanced SDF rounded-rect pipeline (drop shadow, vertical fill
//!   gradient, uniform rounded border, matching inner double-rule).
//! - Textured quad pipeline (backgrounds, sprites with hardware
//!   bilinear filtering, and cached shaped-text textures from
//!   `cosmic-text`).
//! - Instanced analytic SDF vector icon pipeline (all `vn_ui::Icon`
//!   variants evaluated per-pixel in WGSL).

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache,
};
use vn_media::DecodedImage;
use vn_ui::{Align, Color, Direction, DrawCmd, Icon, Rect};
use wgpu::util::DeviceExt;

const SHADERS: &str = include_str!("shaders.wgsl");

/// GPU renderer errors.
#[derive(Debug)]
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
struct IconInstance {
    geom: [f32; 4], // cx, cy, size, icon_id
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct QuadUniform {
    rect: [f32; 4],
    uv: [f32; 4],
    tint: [f32; 4],
}

struct GpuImage {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct CachedTextTex {
    w: u32,
    h: u32,
    min_x: f32,
    max_x: f32,
    lines: f32,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

enum Batch {
    Rects(std::ops::Range<u32>),
    Icons(std::ops::Range<u32>),
    Quad {
        bind_group: wgpu::BindGroup,
        uniform_buf: wgpu::Buffer,
    },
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

/// Hardware GPU renderer for [`vn_ui::DrawCmd`] lists.
pub struct GpuRenderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    target_format: wgpu::TextureFormat,
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    quad_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    rect_pipeline: wgpu::RenderPipeline,
    quad_pipeline: wgpu::RenderPipeline,
    icon_pipeline: wgpu::RenderPipeline,
    images: HashMap<String, GpuImage>,
    text_cache: HashMap<u64, CachedTextTex>,
    font_system: FontSystem,
    swash: SwashCache,
    adapter_label: String,
    offscreen: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl GpuRenderer {
    /// Create a headless offscreen GPU renderer (for screenshots, CI, and benchmarks).
    pub fn new_headless(width: u32, height: u32) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or_else(|| GpuError("no suitable GPU adapter found".to_string()))?;

        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer =
            Self::from_adapter(instance, adapter, None, target_format, width, height)?;
        renderer.ensure_offscreen(width.max(1), height.max(1));
        Ok(renderer)
    }

    /// Create a windowed GPU renderer targeting `surface_target` (e.g. `Arc<winit::window::Window>`).
    pub fn new_windowed(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(target)
            .map_err(|e| GpuError(format!("create_surface: {e}")))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| GpuError("no compatible GPU adapter found".to_string()))?;

        let caps = surface.get_capabilities(&adapter);
        let target_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or_else(|| caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: target_format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };

        let mut renderer = Self::from_adapter(
            instance,
            adapter,
            Some(surface),
            target_format,
            width,
            height,
        )?;
        if let Some(surf) = &renderer.surface {
            surf.configure(&renderer.device, &config);
        }
        renderer.surface_config = Some(config);
        Ok(renderer)
    }

    fn from_adapter(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        surface: Option<wgpu::Surface<'static>>,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        let info = adapter.get_info();
        let adapter_label = format!("{} ({:?})", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("vn-gpu device"),
                required_features: wgpu::Features::empty(),
                required_limits:
                    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| GpuError(format!("request_device: {e}")))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vn-gpu shaders"),
            source: wgpu::ShaderSource::Wgsl(SHADERS.into()),
        });

        let globals = Globals {
            viewport: [width.max(1) as f32, height.max(1) as f32],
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

        let quad_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("quad bgl"),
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vn-gpu linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);

        let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rect layout"),
            bind_group_layouts: &[&globals_bgl],
            push_constant_ranges: &[],
        });
        let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rect pipeline"),
            layout: Some(&rect_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_rect"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<RectInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Uint32x4,
                        3 => Uint32x2
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
            multiview: None,
            cache: None,
        });

        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad layout"),
            bind_group_layouts: &[&globals_bgl, &tex_bgl, &quad_bgl],
            push_constant_ranges: &[],
        });
        let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quad pipeline"),
            layout: Some(&quad_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_quad"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
            multiview: None,
            cache: None,
        });

        let icon_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("icon layout"),
            bind_group_layouts: &[&globals_bgl],
            push_constant_ranges: &[],
        });
        let icon_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("icon pipeline"),
            layout: Some(&icon_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_icon"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<IconInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
            multiview: None,
            cache: None,
        });

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            surface,
            surface_config: None,
            target_format,
            globals_buf,
            globals_bg,
            tex_bgl,
            quad_bgl,
            sampler,
            rect_pipeline,
            quad_pipeline,
            icon_pipeline,
            images: HashMap::new(),
            text_cache: HashMap::new(),
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
            adapter_label,
            offscreen: None,
        })
    }

    /// Human-readable GPU adapter name and backend (e.g. `"RTX ... (Dx12)"`).
    pub fn adapter_info(&self) -> &str {
        &self.adapter_label
    }

    /// Load an embedded TTF/OTF font into the shaping engine.
    pub fn load_font_data(&mut self, bytes: Vec<u8>) {
        self.font_system.db_mut().load_font_data(bytes);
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
    pub fn attach_surface(
        &mut self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<(), GpuError> {
        let surface = self
            .instance
            .create_surface(target)
            .map_err(|e| GpuError(format!("create_surface: {e}")))?;
        let caps = surface.get_capabilities(&self.adapter);
        let format = if caps.formats.contains(&self.target_format) {
            self.target_format
        } else {
            caps.formats[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&self.device, &config);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        Ok(())
    }

    /// Reconfigure the surface for a new logical/physical viewport size.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (w, h) = (width.max(1), height.max(1));
        if let (Some(surface), Some(cfg)) = (&self.surface, &mut self.surface_config) {
            if cfg.width != w || cfg.height != h {
                cfg.width = w;
                cfg.height = h;
                surface.configure(&self.device, cfg);
            }
        }
    }

    /// Upload a decoded RGBA8 image into the GPU texture cache if not already present.
    pub fn ensure_image(&mut self, id: &str, image: &DecodedImage) {
        if self.images.contains_key(id) {
            return;
        }
        let texture = self.upload_rgba_texture(id, image.width, image.height, &image.rgba);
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
        self.images.insert(
            id.to_string(),
            GpuImage {
                width: image.width,
                height: image.height,
                _texture: texture,
                bind_group,
            },
        );
    }

    /// Whether `id` is already uploaded in the GPU image cache.
    pub fn has_image(&self, id: &str) -> bool {
        self.images.contains_key(id)
    }

    fn upload_rgba_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> wgpu::Texture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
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
                bytes_per_row: Some(4 * width.max(1)),
                rows_per_image: Some(height.max(1)),
            },
            wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
        );
        texture
    }

    fn ensure_offscreen(&mut self, width: u32, height: u32) {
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
        text: &str,
        size: f32,
        rect: Rect,
        direction: Direction,
    ) -> &CachedTextTex {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        size.to_bits().hash(&mut hasher);
        rect.w.to_bits().hash(&mut hasher);
        rect.h.to_bits().hash(&mut hasher);
        matches!(direction, Direction::Rtl).hash(&mut hasher);
        let key = hasher.finish();
        if !self.text_cache.contains_key(&key) {
            if self.text_cache.len() > 512 {
                self.text_cache.clear();
            }
            let metrics = Metrics::new(size, size * 1.35);
            let mut buffer = Buffer::new(&mut self.font_system, metrics);
            buffer.set_size(
                &mut self.font_system,
                Some(rect.w.max(1.0)),
                Some(rect.h.max(size * 1.6)),
            );
            let attrs = Attrs::new().family(Family::SansSerif);
            buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
            buffer.shape_until_scroll(&mut self.font_system, false);

            let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
            for run in buffer.layout_runs() {
                for glyph in run.glyphs {
                    min_x = min_x.min(glyph.x);
                    max_x = max_x.max(glyph.x + glyph.w);
                }
            }
            if min_x == f32::MAX {
                min_x = 0.0;
                max_x = 0.0;
            }
            let lines = buffer.layout_runs().count().max(1) as f32;
            let tex_w = (rect.w.ceil() as u32).max(1);
            let tex_h = (lines * size * 1.35).ceil().max(size * 1.6) as u32;
            let mut rgba = vec![0u8; (tex_w * tex_h * 4) as usize];
            buffer.draw(
                &mut self.font_system,
                &mut self.swash,
                TextColor::rgba(255, 255, 255, 255),
                |gx, gy, gw, gh, glyph_color| {
                    let a = glyph_color.a();
                    if a == 0 {
                        return;
                    }
                    for dy in 0..gh as i32 {
                        let py = gy + dy;
                        if py < 0 || py >= tex_h as i32 {
                            continue;
                        }
                        for dx in 0..gw as i32 {
                            let px = gx + dx;
                            if px < 0 || px >= tex_w as i32 {
                                continue;
                            }
                            let i = ((py as u32 * tex_w + px as u32) * 4) as usize;
                            rgba[i] = 255;
                            rgba[i + 1] = 255;
                            rgba[i + 2] = 255;
                            rgba[i + 3] = rgba[i + 3].max(a);
                        }
                    }
                },
            );
            let texture = self.upload_rgba_texture("text_tex", tex_w, tex_h, &rgba);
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
            self.text_cache.insert(
                key,
                CachedTextTex {
                    w: tex_w,
                    h: tex_h,
                    min_x,
                    max_x,
                    lines,
                    _texture: texture,
                    bind_group,
                },
            );
        }
        self.text_cache.get(&key).expect("just inserted")
    }

    fn make_quad_bg(&self, uniform: QuadUniform) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("quad uniform"),
                contents: bytemuck::bytes_of(&uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("quad bg"),
            layout: &self.quad_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        });
        (buf, bg)
    }

    fn encode_frame(
        &mut self,
        view: &wgpu::TextureView,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) {
        let globals = Globals {
            viewport: [width.max(1) as f32, height.max(1) as f32],
            target_is_srgb: u32::from(self.target_format.is_srgb()),
            _pad: 0,
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut rect_instances: Vec<RectInstance> = Vec::new();
        let mut icon_instances: Vec<IconInstance> = Vec::new();
        let mut batches: Vec<Batch> = Vec::new();

        for cmd in cmds {
            match cmd {
                DrawCmd::PushClip { .. } | DrawCmd::PopClip => {}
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
                    let idx = rect_instances.len() as u32;
                    rect_instances.push(RectInstance {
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
                    if let Some(Batch::Rects(range)) = batches.last_mut() {
                        range.end = idx + 1;
                    } else {
                        batches.push(Batch::Rects(idx..idx + 1));
                    }
                }
                DrawCmd::Icon {
                    icon,
                    cx,
                    cy,
                    size,
                    color,
                } => {
                    let idx = icon_instances.len() as u32;
                    icon_instances.push(IconInstance {
                        geom: [*cx, *cy, *size, icon_id(*icon)],
                        color: color_f4(*color),
                    });
                    if let Some(Batch::Icons(range)) = batches.last_mut() {
                        range.end = idx + 1;
                    } else {
                        batches.push(Batch::Icons(idx..idx + 1));
                    }
                }
                DrawCmd::Image {
                    asset,
                    rect,
                    opacity,
                    cover,
                } => {
                    if let Some(img) = self.images.get(asset) {
                        let aspect = img.width as f32 / img.height.max(1) as f32;
                        let dest = if *cover {
                            rect.cover_aspect(aspect)
                        } else {
                            rect.fit_aspect(aspect)
                        };
                        let bg_img = img.bind_group.clone();
                        let (uniform_buf, _) = self.make_quad_bg(QuadUniform {
                            rect: [dest.x, dest.y, dest.w, dest.h],
                            uv: [0.0, 0.0, 1.0, 1.0],
                            tint: [1.0, 1.0, 1.0, *opacity],
                        });
                        // Store texture bg separately? Keep paired struct cleanly.
                        let _ = bg_img;
                        batches.push(Batch::Quad {
                            bind_group: img.bind_group.clone(),
                            uniform_buf,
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
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let (tw, th, min_x, max_x, lines, tex_bg) = {
                        let entry = self.shape_text_cached(text, *size, *rect, *direction);
                        (
                            entry.w as f32,
                            entry.h as f32,
                            entry.min_x,
                            entry.max_x,
                            entry.lines,
                            entry.bind_group.clone(),
                        )
                    };
                    let text_w = (max_x - min_x).max(0.0);
                    let desired_left = match (align, direction) {
                        (Align::Center, _) => rect.x + (rect.w - text_w).max(0.0) / 2.0,
                        (Align::Start, Direction::Ltr) | (Align::End, Direction::Rtl) => {
                            rect.x + 6.0
                        }
                        (Align::Start, Direction::Rtl) | (Align::End, Direction::Ltr) => {
                            rect.right() - text_w - 6.0
                        }
                    };
                    let x = (desired_left - min_x).round();
                    let text_h = lines * *size * 1.35;
                    let y = (rect.y + (rect.h - text_h).max(0.0) / 2.0).round();
                    let (uniform_buf, _) = self.make_quad_bg(QuadUniform {
                        rect: [x, y, tw, th],
                        uv: [0.0, 0.0, 1.0, 1.0],
                        tint: color_f4(*color),
                    });
                    batches.push(Batch::Quad {
                        bind_group: tex_bg,
                        uniform_buf,
                    });
                }
            }
        }

        let rect_buf = if !rect_instances.is_empty() {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("rect instances"),
                        contents: bytemuck::cast_slice(&rect_instances),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        } else {
            None
        };
        let icon_buf = if !icon_instances.is_empty() {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("icon instances"),
                        contents: bytemuck::cast_slice(&icon_instances),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        } else {
            None
        };
        // Build quad bind groups referencing their uniform buffers (kept alive in Vec).
        let quad_bgs: Vec<Option<wgpu::BindGroup>> = batches
            .iter()
            .map(|b| match b {
                Batch::Quad { uniform_buf, .. } => {
                    Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("quad ubg"),
                        layout: &self.quad_bgl,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform_buf.as_entire_binding(),
                        }],
                    }))
                }
                _ => None,
            })
            .collect();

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
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_col),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            for (bi, batch) in batches.iter().enumerate() {
                match batch {
                    Batch::Rects(range) => {
                        if let Some(buf) = &rect_buf {
                            pass.set_pipeline(&self.rect_pipeline);
                            pass.set_vertex_buffer(0, buf.slice(..));
                            pass.draw(0..6, range.clone());
                        }
                    }
                    Batch::Icons(range) => {
                        if let Some(buf) = &icon_buf {
                            pass.set_pipeline(&self.icon_pipeline);
                            pass.set_vertex_buffer(0, buf.slice(..));
                            pass.draw(0..6, range.clone());
                        }
                    }
                    Batch::Quad { bind_group, .. } => {
                        if let Some(ubg) = &quad_bgs[bi] {
                            pass.set_pipeline(&self.quad_pipeline);
                            pass.set_bind_group(1, bind_group, &[]);
                            pass.set_bind_group(2, ubg, &[]);
                            pass.draw(0..6, 0..1);
                        }
                    }
                }
            }
        }
        self.queue.submit(Some(encoder.finish()));
    }

    /// Render `cmds` directly to the attached window surface and present.
    pub fn render_to_surface(
        &mut self,
        cmds: &[DrawCmd],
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
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                if let Some(cfg) = &self.surface_config {
                    surface.configure(&self.device, cfg);
                }
                return Ok(());
            }
            Err(e) => return Err(GpuError(format!("surface error: {e}"))),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.encode_frame(&view, cmds, clear, width, height);
        frame.present();
        Ok(())
    }

    /// Render `cmds` offscreen on the GPU and read back tightly packed RGBA8 pixels.
    pub fn render_to_rgba(
        &mut self,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, GpuError> {
        let (w, h) = (width.max(1), height.max(1));
        self.ensure_offscreen(w, h);
        let view = self
            .offscreen
            .as_ref()
            .expect("offscreen created")
            .3
            .clone();
        self.encode_frame(&view, cmds, clear, w, h);

        let tex = &self.offscreen.as_ref().expect("offscreen created").2;
        let bytes_per_row = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = bytes_per_row.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vn-gpu readback"),
            size: (padded_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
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
                buffer: &readback,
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

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| GpuError(format!("readback channel: {e}")))?
            .map_err(|e| GpuError(format!("map_async: {e}")))?;

        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded_row) as usize;
            out.extend_from_slice(&data[start..start + bytes_per_row as usize]);
        }
        drop(data);
        readback.unmap();
        Ok(out)
    }

    /// Render a frame offscreen and wait for GPU completion (for benchmarking without readback overhead).
    pub fn render_offscreen_sync(
        &mut self,
        cmds: &[DrawCmd],
        clear: Color,
        width: u32,
        height: u32,
    ) {
        let (w, h) = (width.max(1), height.max(1));
        self.ensure_offscreen(w, h);
        let view = self
            .offscreen
            .as_ref()
            .expect("offscreen created")
            .3
            .clone();
        self.encode_frame(&view, cmds, clear, w, h);
        self.device.poll(wgpu::Maintain::Wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vn_ui::{draw_list, resolve, ButtonStyle, Layout, Node, Size, Theme, UiState};

    #[test]
    fn headless_gpu_renders_parchment_ui() {
        let mut gpu = match GpuRenderer::new_headless(320, 120) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("skipping GPU test (no adapter): {e}");
                return;
            }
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
        // Center pixel should be parchment-bright, not clear espresso.
        let i = ((60 * 320 + 160) * 4) as usize;
        assert!(
            rgba[i] > 200 && rgba[i + 1] > 180,
            "expected parchment pixel, got {:?}",
            &rgba[i..i + 4]
        );
    }
}
