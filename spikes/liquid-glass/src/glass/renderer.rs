//! wgpu 27 renderer for Liquid Glass.
//!
//! Ported from liquid-rust 0.2.6 `src/renderer.rs` (https://github.com/al1h3n/liquid-rust,
//! commit e5558ce). Copyright (c) 2026 al1h3n, MIT OR Apache-2.0, used here under MIT (see
//! LICENSE-liquid-rust, NOTICE).
//!
//! LUCIDRA changes (spike):
//! - wgpu 30 -> 27 API (no `multiview_mask`, pipeline `multiview: None`).
//! - No `Scene`/springs/motion/touch: the caller hands in static [`GlassRect`]s each frame.
//! - One shape per group (no liquid merging of neighbours), one z-layer (no glass-on-glass
//!   re-render), so the second pyramid and the two layer textures are not ported.
//! - Split into `prepare` (needs `&mut self`, uploads) and `encode` (`&self`, records passes),
//!   because iced 0.14's `shader::Primitive::render` only gets `&Pipeline`.
//! - Bind groups are cached by a caller-provided content key (wgpu 27 views are not `Eq`).
//! - `OUT_ENCODE` override for non-sRGB targets.
//!
//! Per frame (unchanged from liquid-rust):
//! 1. copy `content` into `target`;
//! 2. build (or reuse) a blur pyramid of the content, only inside the region glass samples;
//! 3. draw every glass shape as one instanced quad.

use bytemuck::{Pod, Zeroable};

use super::material::{Appearance, Material, Resolved, Tone};

/// Corner style of one glass shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// Fully round ends (pill / circle).
    Capsule,
    /// iOS continuous corner (Figma smoothing 60 %) with this radius in points.
    Smooth(f32),
}

/// One glass surface, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub corner: Corner,
    pub material: Material,
}

/// iOS corner smoothing (Figma 60 %). From liquid-rust `scene.rs`.
const IOS_SMOOTHING: f32 = 0.6;

/// From liquid-rust `scene.rs`: maps a Figma smoothed corner to a superellipse corner
/// (extent along each edge, exponent).
fn smooth_corner(radius: f32, smoothing: f32, budget: f32) -> (f32, f32) {
    let r = radius.min(budget).max(0.0);
    if r <= 0.0 {
        return (0.0, 2.0);
    }
    let s = smoothing.clamp(0.0, 1.0).min((budget / r - 1.0).max(0.0));
    (
        r * (1.0 + 0.42 * s + 0.18 * s * s),
        2.0 + 0.95 * s + 0.6 * s * s,
    )
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct Globals {
    viewport: [f32; 4],
    misc: [f32; 4],
    light: [f32; 4],
    touch: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct ShapeGpu {
    center_half: [f32; 4],
    params: [f32; 4],
    stretch: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct GroupGpu {
    bounds: [f32; 4],
    info: [u32; 4],
    geo: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
struct MaterialGpu {
    optics: [f32; 4],
    lighting: [f32; 4],
    edge: [f32; 4],
    shadow: [f32; 4],
    light_a: [f32; 4],
    light_b: [f32; 4],
    dark_a: [f32; 4],
    dark_b: [f32; 4],
    tint: [f32; 4],
}

type Bounds = [f32; 4];

fn union(a: Bounds, b: Bounds) -> Bounds {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn expand(b: Bounds, by: f32) -> Bounds {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}

fn contains(outer: Bounds, inner: Bounds) -> bool {
    outer[0] <= inner[0] && outer[1] <= inner[1] && outer[2] >= inner[2] && outer[3] >= inner[3]
}

fn clamp_bounds(b: Bounds, screen: Bounds) -> Bounds {
    [
        b[0].max(screen[0]),
        b[1].max(screen[1]),
        b[2].min(screen[2]),
        b[3].min(screen[3]),
    ]
}

/// GPU form of a resolved material (liquid-rust `material_gpu`, presence 1, press 0).
fn material_gpu(resolved: &Resolved, scale: f32) -> MaterialGpu {
    let (m, s) = (resolved.material, scale);
    let tone_a = |t: Tone| [t.lift, t.luminance, t.luminance_mix, t.lighten];
    let tone_b = |t: Tone| [t.darken_to, t.darken, 0.0, 0.0];
    let tint = m.tint.map_or([0.0; 4], |c| {
        let lab = c.to_oklab();
        [lab[0], lab[1], lab[2], c.a * 0.85]
    });
    MaterialGpu {
        optics: [
            m.refraction,
            resolved.adapt,
            m.dispersion,
            m.frost * 0.5 * s,
        ],
        lighting: [m.splay, m.specular, m.rim, m.rim_shade],
        edge: [m.hairline, m.edge, resolved.contrast, m.dim],
        shadow: [
            m.shadow.offset_y * s,
            m.shadow.blur * 0.5 * s,
            m.shadow.opacity,
            0.0,
        ],
        light_a: tone_a(m.light_tone),
        light_b: tone_b(m.light_tone),
        dark_a: tone_a(m.dark_tone),
        dark_b: tone_b(m.dark_tone),
        tint,
    }
}

#[derive(Default)]
struct Packed {
    shapes: Vec<ShapeGpu>,
    materials: Vec<MaterialGpu>,
    groups: Vec<GroupGpu>,
    /// Union of every group's quad, px.
    bounds: Option<Bounds>,
    /// Farthest any group samples beyond its bounds (refraction + blur), px.
    reach: f32,
}

fn pack(
    shapes: &[GlassRect],
    appearance: &Appearance,
    scale: f32,
    size: (u32, u32),
    out: &mut Packed,
) {
    out.shapes.clear();
    out.materials.clear();
    out.groups.clear();
    out.bounds = None;
    out.reach = 0.0;
    let s = scale;
    let screen = [0.0, 0.0, size.0 as f32, size.1 as f32];
    for g in shapes {
        let half = (g.w * 0.5, g.h * 0.5);
        let budget = half.0.min(half.1);
        let (radius, exponent) = match g.corner {
            Corner::Capsule => (budget, 2.0),
            Corner::Smooth(r) => smooth_corner(r, IOS_SMOOTHING, budget),
        };
        let resolved = g.material.resolve(budget * 2.0, appearance);
        let m = resolved.material;
        let depth = (m.depth * s).min(budget * s).max(1.0);
        let (cx, cy) = ((g.x + half.0) * s, (g.y + half.1) * s);
        let first = out.shapes.len() as u32;
        out.shapes.push(ShapeGpu {
            center_half: [cx, cy, half.0 * s, half.1 * s],
            params: [radius * s, 0.0, 1.0, 0.0],
            stretch: [1.0, 1.0, exponent, 0.0],
            extra: [depth, 0.0, 0.0, 0.0],
        });
        out.materials.push(material_gpu(&resolved, s));
        let margin = (2.0 * s).max(m.shadow.offset_y.abs() * s + 1.5 * m.shadow.blur * s);
        out.reach = out
            .reach
            .max(depth * 1.2 * m.refraction + 8.0 * m.frost * 0.5 * s + 8.0);
        let b = clamp_bounds(
            expand(
                [
                    cx - half.0 * s,
                    cy - half.1 * s,
                    cx + half.0 * s,
                    cy + half.1 * s,
                ],
                margin + 1.0,
            ),
            screen,
        );
        out.groups.push(GroupGpu {
            bounds: b,
            info: [first, 1, 0, 0],
            geo: [0.0, 1.0, 0.0, 0.0],
        });
        out.bounds = Some(out.bounds.map_or(b, |a| union(a, b)));
    }
}

fn scissor(pass: &mut wgpu::RenderPass<'_>, b: Bounds, size: (u32, u32)) -> bool {
    let x0 = b[0].floor().max(0.0) as u32;
    let y0 = b[1].floor().max(0.0) as u32;
    let x1 = (b[2].ceil().max(0.0) as u32).min(size.0);
    let y1 = (b[3].ceil().max(0.0) as u32).min(size.1);
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
    true
}

struct Pipelines {
    glass: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

pub const PYRAMID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const MAX_LEVELS: u32 = 7;

struct Pyramid {
    size: (u32, u32),
    levels: u32,
    full: wgpu::TextureView,
    mips: Vec<wgpu::TextureView>,
    chain: Vec<wgpu::BindGroup>,
    bytes: u64,
}

impl Pyramid {
    fn new(device: &wgpu::Device, pipelines: &Pipelines, size: (u32, u32)) -> Self {
        let min_side = size.0.min(size.1).max(2);
        let levels = (min_side.ilog2().saturating_sub(3)).clamp(1, MAX_LEVELS);
        let (w0, h0) = (size.0.div_ceil(2), size.1.div_ceil(2));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass pyramid"),
            size: wgpu::Extent3d {
                width: w0,
                height: h0,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PYRAMID_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let bytes = (0..levels)
            .map(|i| u64::from((w0 >> i).max(1)) * u64::from((h0 >> i).max(1)) * 8)
            .sum();
        let mips: Vec<_> = (0..levels)
            .map(|i| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let chain = mips[..mips.len() - 1]
            .iter()
            .map(|view| down_bind_group(device, &pipelines.down, &pipelines.sampler, view))
            .collect();
        Self {
            size,
            levels,
            full: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            mips,
            chain,
            bytes,
        }
    }

    fn build(
        &self,
        pipelines: &Pipelines,
        encoder: &mut wgpu::CommandEncoder,
        first: &wgpu::BindGroup,
        region: Bounds,
    ) {
        for (i, mip) in self.mips.iter().enumerate() {
            let f = (1u32 << (i + 1)) as f32;
            let mip_size = (
                (self.size.0.div_ceil(2) >> i).max(1),
                (self.size.1.div_ceil(2) >> i).max(1),
            );
            let b = expand(
                [region[0] / f, region[1] / f, region[2] / f, region[3] / f],
                2.0,
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass downsample"),
                color_attachments: &[Some(attachment(mip))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !scissor(&mut pass, b, mip_size) {
                continue;
            }
            if i == 0 {
                pass.set_pipeline(&pipelines.down_first);
                pass.set_bind_group(0, first, &[]);
            } else {
                pass.set_pipeline(&pipelines.down);
                pass.set_bind_group(0, &self.chain[i - 1], &[]);
            }
            pass.draw(0..3, 0..1);
        }
    }
}

fn attachment(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        },
    }
}

fn down_bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    sampler: &wgpu::Sampler,
    src: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("glass downsample"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(src),
            },
        ],
    })
}

fn storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    topology: wgpu::PrimitiveTopology,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

/// Everything one frame needs, decided in `prepare`, used by `encode`.
struct Plan {
    size: (u32, u32),
    /// Rebuild the content pyramid in this region (px) before drawing glass.
    build: Option<Bounds>,
    content_key: u64,
}

/// Draws glass over content. Create one per target format and reuse it.
pub struct Renderer {
    pipelines: Pipelines,
    globals: wgpu::Buffer,
    shapes: wgpu::Buffer,
    materials: wgpu::Buffer,
    groups: wgpu::Buffer,
    pyramid: Option<Pyramid>,
    /// Region of `pyramid` that currently holds a valid blur of the content, and its key.
    cached: Option<(Bounds, u64)>,
    packed: Packed,
    /// (content key, blit bind group, down_first bind group, glass bind group)
    binds: Option<(u64, wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup)>,
    plan: Option<Plan>,
    uploaded: (
        Option<Globals>,
        Vec<ShapeGpu>,
        Vec<MaterialGpu>,
        Vec<GroupGpu>,
    ),
}

/// Per-frame inputs.
pub struct Frame<'a> {
    /// What is behind the glass. `TEXTURE_BINDING`, sRGB format, same size as the target.
    pub content: &'a wgpu::TextureView,
    /// Changes whenever `content` is a different texture (bind groups are cached by it).
    pub content_key: u64,
    /// Size in px of content and target.
    pub size: (u32, u32),
    /// Pixels per point.
    pub scale: f32,
    /// The content's pixels changed since last frame (video). `false` reuses the blur.
    pub content_changed: bool,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let glass = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/glass.wgsl").into()),
        });
        let pyramid = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass pyramid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/pyramid.wgsl").into()),
        });
        let encode: &[(&str, f64)] = if format.is_srgb() {
            &[]
        } else {
            &[("OUT_ENCODE", 1.0)]
        };
        let strip = wgpu::PrimitiveTopology::TriangleStrip;
        let list = wgpu::PrimitiveTopology::TriangleList;
        let pipelines = Pipelines {
            glass: pipeline(
                device,
                &glass,
                "vs_glass",
                "fs_glass",
                format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                strip,
                encode,
            ),
            blit: pipeline(
                device, &pyramid, "vs_full", "fs_blit", format, None, list, encode,
            ),
            down_first: pipeline(
                device,
                &pyramid,
                "vs_full",
                "fs_down_first",
                PYRAMID_FORMAT,
                None,
                list,
                &[],
            ),
            down: pipeline(
                device,
                &pyramid,
                "vs_full",
                "fs_down",
                PYRAMID_FORMAT,
                None,
                list,
                &[],
            ),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glass linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        };
        Self {
            globals: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass globals"),
                size: size_of::<Globals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            shapes: storage(device, "glass shapes", size_of::<ShapeGpu>() as u64 * 16),
            materials: storage(
                device,
                "glass materials",
                size_of::<MaterialGpu>() as u64 * 16,
            ),
            groups: storage(device, "glass groups", size_of::<GroupGpu>() as u64 * 16),
            pipelines,
            pyramid: None,
            cached: None,
            packed: Packed::default(),
            binds: None,
            plan: None,
            uploaded: (None, Vec::new(), Vec::new(), Vec::new()),
        }
    }

    /// Bytes of GPU memory the renderer owns (pyramid + buffers), for the cost report.
    pub fn gpu_bytes(&self) -> u64 {
        self.pyramid.as_ref().map_or(0, |p| p.bytes)
            + self.shapes.size()
            + self.materials.size()
            + self.groups.size()
            + self.globals.size()
    }

    /// Number of pyramid levels (= extra render passes when the content changes).
    pub fn pyramid_levels(&self) -> u32 {
        self.pyramid.as_ref().map_or(0, |p| p.levels)
    }

    /// Packs and uploads `shapes`; decides whether the blur must be rebuilt.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame<'_>,
        shapes: &[GlassRect],
        appearance: &Appearance,
        light_angle_deg: f32,
    ) {
        let size = frame.size;
        if size.0 == 0 || size.1 == 0 {
            self.plan = None;
            return;
        }
        pack(shapes, appearance, frame.scale, size, &mut self.packed);
        if self.pyramid.as_ref().is_none_or(|p| p.size != size) {
            self.pyramid = Some(Pyramid::new(device, &self.pipelines, size));
            self.cached = None;
            self.binds = None;
        }
        let pyramid = self.pyramid.as_ref().expect("made above");

        // Globals.
        let (w, h) = (size.0 as f32, size.1 as f32);
        let angle = light_angle_deg.to_radians();
        let globals = Globals {
            viewport: [w, h, 1.0 / w, 1.0 / h],
            misc: [
                frame.scale,
                pyramid.levels as f32,
                if appearance.dark { 0.0 } else { 1.0 },
                0.0,
            ],
            light: [angle.sin(), -angle.cos(), 0.0, 0.0],
            touch: [0.0; 4],
        };
        if self.uploaded.0 != Some(globals) {
            queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
            self.uploaded.0 = Some(globals);
        }
        let grown = write_storage(
            device,
            queue,
            &mut self.shapes,
            "glass shapes",
            &self.packed.shapes,
            &mut self.uploaded.1,
        ) | write_storage(
            device,
            queue,
            &mut self.materials,
            "glass materials",
            &self.packed.materials,
            &mut self.uploaded.2,
        ) | write_storage(
            device,
            queue,
            &mut self.groups,
            "glass groups",
            &self.packed.groups,
            &mut self.uploaded.3,
        );

        if grown || self.binds.as_ref().is_none_or(|b| b.0 != frame.content_key) {
            let p = &self.pipelines;
            let blit = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass blit"),
                layout: &p.blit.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(frame.content),
                }],
            });
            let first = down_bind_group(device, &p.down_first, &p.sampler, frame.content);
            let glass = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass"),
                layout: &p.glass.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.globals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.shapes.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.groups.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&p.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(frame.content),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&pyramid.full),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: self.materials.as_entire_binding(),
                    },
                ],
            });
            self.binds = Some((frame.content_key, blit, first, glass));
        }

        // Blur: content that holds still is blurred over the whole screen once (glass can then
        // move anywhere for free); changing content only inside the region glass samples.
        let screen = [0.0, 0.0, w, h];
        let build = self.packed.bounds.and_then(|b| {
            let region = clamp_bounds(expand(b, self.packed.reach), screen);
            let valid = self
                .cached
                .is_some_and(|(c, key)| key == frame.content_key && contains(c, region));
            if frame.content_changed || !valid {
                let region = if frame.content_changed {
                    region
                } else {
                    screen
                };
                self.cached = Some((region, frame.content_key));
                Some(region)
            } else {
                None
            }
        });
        self.plan = Some(Plan {
            size,
            build,
            content_key: frame.content_key,
        });
    }

    /// Records: content -> target copy, pyramid (if needed), glass. `blit_content` false skips
    /// the copy when the caller already drew the content into the target.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        blit_content: bool,
    ) {
        let (Some(plan), Some(binds), Some(pyramid)) = (&self.plan, &self.binds, &self.pyramid)
        else {
            return;
        };
        debug_assert_eq!(plan.content_key, binds.0);
        let p = &self.pipelines;
        if blit_content {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass blit"),
                color_attachments: &[Some(attachment(target))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&p.blit);
            pass.set_bind_group(0, &binds.1, &[]);
            pass.draw(0..3, 0..1);
        }
        if self.packed.groups.is_empty() {
            return;
        }
        if let Some(region) = plan.build {
            pyramid.build(p, encoder, &binds.2, region);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass"),
            color_attachments: &[Some(attachment(target))],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let _ = plan.size;
        pass.set_pipeline(&p.glass);
        pass.set_bind_group(0, &binds.3, &[]);
        pass.draw(0..4, 0..self.packed.groups.len() as u32);
    }
}

fn write_storage<T: Pod + PartialEq>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut wgpu::Buffer,
    label: &str,
    data: &[T],
    last: &mut Vec<T>,
) -> bool {
    let bytes: &[u8] = bytemuck::cast_slice(data);
    let grown = bytes.len() as u64 > buffer.size();
    if grown {
        *buffer = storage(device, label, (bytes.len() as u64).next_power_of_two());
    }
    if grown || data != last.as_slice() {
        if !bytes.is_empty() {
            queue.write_buffer(buffer, 0, bytes);
        }
        last.clear();
        last.extend_from_slice(data);
    }
    grown
}
