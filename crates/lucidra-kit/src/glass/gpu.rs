// SPDX-License-Identifier: GPL-3.0-or-later
// Parts ported from liquid-rust 0.2.6 `src/renderer.rs` (https://github.com/al1h3n/liquid-rust,
// commit e5558ce): the GPU layouts, `material_gpu`, `smooth_corner`'s round case, the pyramid and
// the pass order. Copyright (c) 2026 al1h3n, MIT OR Apache-2.0, used here under MIT — see
// LICENSES/MIT-liquid-rust.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Liquid Glass GPU effect (ADR 0008), on iced 0.14's own wgpu 27 device, as an iced shader
//! primitive: each chrome surface over media is one [`Primitive`] (its rectangle and radius, and
//! the backdrop the media stage registered this frame); every primitive of a frame shares one
//! [`Pipeline`].
//!
//! Per frame, at most:
//! 1. **compose** — what lies behind the glass, drawn again at **half resolution** (Liquid: the
//!    window's own) into the
//!    glass's own content texture (iced's frame cannot be sampled): the stage colour and the media
//!    (the photo's small backdrop copy, or the video frame) — **only inside the regions the glass
//!    samples** (each surface plus its reach);
//! 2. **blur** — a pyramid of that content (liquid-rust's 13-tap downsample chain), the same
//!    regions only;
//! 3. **glass** — one instanced quad per surface, refraction + frost + rim light, over the frame.
//!
//! Steps 1–2 run only when the backdrop changed (a new photo, a zoom or pan, a new video frame) or
//! a surface appears over a part not blurred yet: over a still photo they run once and every later
//! frame only draws step 3 (and a still photo does not redraw at all: idle stays idle). Nothing is
//! made before the first glass is drawn (iced makes the pipeline lazily). A device that cannot run
//! it (no storage buffers in fragment shaders: some GL/WebGL backends) gets no glass, and the kit
//! surface keeps its flat fill: never a crash.
//!
//! LUCIDRA changes against liquid-rust (beyond the spike's wgpu 30 → 27 port): one shape per group
//! (no liquid merging), no glass-on-glass, no springs/touch, no drop shadow, the content at half
//! resolution and composed per region, buffers packed by hand (no `bytemuck`).
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use iced::Rectangle;
use iced::wgpu;
use iced::widget::image::Handle;
use iced::widget::shader::{self, Viewport};

use super::material::{Appearance, Material, Resolved, Tone};
use super::{Backdrop, STATS, Source};

/// The video frame the Player's surface uploaded this frame (it draws before the chrome and
/// publishes its texture here; the glass composes from it).
struct VideoFrame {
    view: wgpu::TextureView,
    size: (u32, u32),
    seq: u64,
}

static VIDEO: Mutex<Option<VideoFrame>> = Mutex::new(None);
static VIDEO_SEQ: AtomicU64 = AtomicU64::new(1);

/// The video surface's texture after it uploaded a new frame of `size` (display-encoded RGBA).
/// Called from the surface primitive's `prepare`, which iced runs before the chrome's.
pub fn publish_video(view: &wgpu::TextureView, size: (u32, u32)) {
    let seq = VIDEO_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut v) = VIDEO.lock() {
        *v = Some(VideoFrame {
            view: view.clone(),
            size,
            seq,
        });
    }
}

/// No video frame any more (the film closed): glass over the Player falls back to flat.
pub fn forget_video() {
    if let Ok(mut v) = VIDEO.lock() {
        *v = None;
    }
}

/// One glass surface: its rectangle and corner radius (logical px, window coordinates) and what
/// lies behind it. Made by the kit's chrome surface while it draws.
#[derive(Debug)]
pub struct Primitive {
    epoch: u64,
    rect: Rectangle,
    radius: f32,
    /// The dark face (dark themes, the Player); else the light face.
    dark: bool,
    /// Its opacity (a `fade` scope: the glass's coverage, liquid-rust's "presence").
    alpha: f32,
    backdrop: Backdrop,
    /// Its look (`Style::material` for the theme being drawn) and whether the backdrop is
    /// composed at the window's full resolution (`Style::full_res`).
    material: Material,
    full_res: bool,
    /// Its instance in this frame's buffers (written in `prepare`).
    index: AtomicU32,
}

impl Primitive {
    pub fn new(
        epoch: u64,
        rect: Rectangle,
        radius: f32,
        dark: bool,
        alpha: f32,
        backdrop: Backdrop,
        (material, full_res): (Material, bool),
    ) -> Self {
        Primitive {
            epoch,
            rect,
            radius,
            dark,
            alpha,
            backdrop,
            material,
            full_res,
            index: AtomicU32::new(u32::MAX),
        }
    }
}

type Bounds = [f32; 4];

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

fn scale_bounds(b: Bounds, by: f32) -> Bounds {
    [b[0] * by, b[1] * by, b[2] * by, b[3] * by]
}

/// Sets the scissor to `b` (px of a `size` target); `false` when nothing of it is inside.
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

/// `[f32; 4]`s as the GPU reads them.
fn push4(out: &mut Vec<u8>, v: [f32; 4]) {
    for f in v {
        out.extend_from_slice(&f.to_ne_bytes());
    }
}

fn push4u(out: &mut Vec<u8>, v: [u32; 4]) {
    for u in v {
        out.extend_from_slice(&u.to_ne_bytes());
    }
}

/// Bytes per entry of the three storage arrays (`Shape` 4 × vec4, `Group` 3, `Material` 9).
const SHAPE_BYTES: usize = 64;
const GROUP_BYTES: usize = 48;
const MATERIAL_BYTES: usize = 144;
const GLOBALS_BYTES: u64 = 64;
const COMPOSE_BYTES: u64 = 48;
/// Surfaces a frame holds before the buffers grow (the Viewer draws 6–8).
const FIRST_CAPACITY: usize = 32;

/// The GPU form of a resolved material (liquid-rust `material_gpu`, presence 1, press 0).
fn material_gpu(out: &mut Vec<u8>, resolved: &Resolved, s: f32) {
    let m = resolved.material;
    let tone_a = |t: Tone| [t.lift, t.luminance, t.luminance_mix, t.lighten];
    let tone_b = |t: Tone| [t.darken_to, t.darken, 0.0, 0.0];
    push4(
        out,
        [
            m.refraction,
            resolved.adapt,
            m.dispersion,
            m.frost * 0.5 * s,
        ],
    );
    push4(out, [m.splay, m.specular, m.rim, m.rim_shade]);
    push4(out, [m.hairline, m.edge, resolved.contrast, m.dim]);
    push4(
        out,
        [
            m.shadow.offset_y * s,
            m.shadow.blur * 0.5 * s,
            m.shadow.opacity,
            m.sat,
        ],
    );
    push4(out, tone_a(m.light_tone));
    push4(out, tone_b(m.light_tone));
    push4(out, tone_a(m.dark_tone));
    push4(out, tone_b(m.dark_tone));
    push4(out, m.tint);
}

pub const PYRAMID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const CONTENT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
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
    /// For a `size` px target: level 0 is half its size (the content texture's).
    fn new(
        device: &wgpu::Device,
        down: &wgpu::RenderPipeline,
        sampler: &wgpu::Sampler,
        size: (u32, u32),
    ) -> Self {
        let min_side = size.0.min(size.1).max(2);
        let levels = (min_side.ilog2().saturating_sub(3)).clamp(1, MAX_LEVELS);
        let (w0, h0) = half(size);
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
            .map(|view| sampled(device, down, sampler, view))
            .collect();
        Pyramid {
            size,
            levels,
            full: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            mips,
            chain,
            bytes,
        }
    }

    /// How far past a region (in texels of each level) each level is rebuilt, so that no texel
    /// the glass reads was made from a stale one: the top level 2 (its B-spline taps), and each
    /// level below twice the one above plus the 13-tap filter's 2. (A region-limited blur with
    /// less showed seams where two surfaces' regions met.)
    fn margins(&self) -> Vec<f32> {
        let n = self.levels as usize;
        let mut m = vec![2.0; n];
        for i in (0..n.saturating_sub(1)).rev() {
            m[i] = 2.0 * m[i + 1] + 2.0;
        }
        m
    }

    /// Rebuilds the blur inside `regions` (target px).
    fn build(
        &self,
        p: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        first: &wgpu::BindGroup,
        regions: &[Bounds],
    ) {
        for (i, mip) in self.mips.iter().enumerate() {
            let f = (1u32 << (i + 1)) as f32;
            let mip_size = (
                (half(self.size).0 >> i).max(1),
                (half(self.size).1 >> i).max(1),
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass downsample"),
                color_attachments: &[Some(attachment(mip))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            match i {
                0 => {
                    pass.set_pipeline(&p.down_first);
                    pass.set_bind_group(0, first, &[]);
                }
                _ => {
                    pass.set_pipeline(&p.down);
                    pass.set_bind_group(0, &self.chain[i - 1], &[]);
                }
            }
            let margin = self.margins()[i];
            for r in regions {
                if scissor(
                    &mut pass,
                    expand(scale_bounds(*r, 1.0 / f), margin),
                    mip_size,
                ) {
                    pass.draw(0..3, 0..1);
                }
            }
        }
    }
}

/// Half of a target size, rounded up (the content texture and pyramid level 0).
fn half(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(2).max(1), size.1.div_ceil(2).max(1))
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

/// A bind group of (sampler 0, texture 1) for the downsample passes.
fn sampled(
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

fn uniform(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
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

/// A future that is ready at once (wgpu's native error scopes are), polled without a runtime.
fn ready<F: std::future::Future>(f: F) -> Option<F::Output> {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match f.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(v) => Some(v),
        std::task::Poll::Pending => None,
    }
}

/// The frame being prepared: its surfaces packed for the GPU and the regions to rebuild.
#[derive(Default)]
struct Frame {
    epoch: u64,
    /// The backdrop resolved and the frame can draw glass.
    ok: bool,
    count: usize,
    shapes: Vec<u8>,
    materials: Vec<u8>,
    groups: Vec<u8>,
    /// Regions (target px) to compose and blur before the first glass is drawn.
    pending: Vec<Bounds>,
    /// The frame's face (its first surface's: a window's chrome shares one theme).
    dark: bool,
    /// The backdrop changed this frame: only this frame's regions are valid.
    changed: bool,
}

/// What every glass of a frame shares: pipelines, buffers, the content texture, the pyramid.
pub struct Pipeline {
    supported: bool,
    glass: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    globals: wgpu::Buffer,
    compose_uniform: wgpu::Buffer,
    shapes: wgpu::Buffer,
    materials: wgpu::Buffer,
    groups: wgpu::Buffer,
    capacity: usize,
    /// Target size (px) the textures below are made for.
    screen: (u32, u32),
    /// The content texture is `screen` itself (Liquid), not half of it.
    full_res: bool,
    content: Option<(wgpu::Texture, wgpu::TextureView)>,
    pyramid: Option<Pyramid>,
    /// The photo's backdrop copy on the GPU, by its handle's id.
    image: Option<(u64, wgpu::Texture, wgpu::TextureView)>,
    /// The backdrop the content texture holds (a hash of source, place, turns, stage, size).
    composed: Option<u64>,
    /// Regions (target px) of the content and pyramid that hold the backdrop `composed` names.
    valid: Vec<Bounds>,
    /// The compose pass's source for this frame.
    compose_bind: Option<wgpu::BindGroup>,
    first_bind: Option<wgpu::BindGroup>,
    glass_bind: Option<wgpu::BindGroup>,
    last_globals: Vec<u8>,
    frame: Frame,
    /// The epoch whose compose / blur passes are recorded (the first glass of a frame does it).
    built: AtomicU64,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let limits = device.limits();
        let can = limits.max_storage_buffers_per_shader_stage >= 3
            && limits.max_storage_buffer_binding_size >= 65_536;
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = Self::make(device, format);
        let error = ready(device.pop_error_scope()).flatten();
        let mut p = made;
        p.supported = can && error.is_none();
        // (what `glass::available` reads: until this is known the surfaces keep their flat face)
        super::note_support(p.supported);
        STATS.pipelines.fetch_add(1, Ordering::Relaxed);
        p
    }

    /// Called by iced at the end of every frame, glass or not: leaving Liquid frees its
    /// full-size textures now (the content texture and the window-sized photo), not at a next
    /// glass frame that may never come (Reduce transparency, a page without glass).
    fn trim(&mut self) {
        if self.full_res && !super::full_res() {
            self.release_full();
        }
    }
}

impl Pipeline {
    fn make(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let glass = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/glass.wgsl").into()),
        });
        let pyramid = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass pyramid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/pyramid.wgsl").into()),
        });
        let compose = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass compose"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/compose.wgsl").into()),
        });
        let encode: &[(&str, f64)] = if format.is_srgb() {
            &[]
        } else {
            &[("OUT_ENCODE", 1.0)]
        };
        let list = wgpu::PrimitiveTopology::TriangleList;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Pipeline {
            supported: false,
            glass: pipeline(
                device,
                &glass,
                "vs_glass",
                "fs_glass",
                format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                wgpu::PrimitiveTopology::TriangleStrip,
                encode,
            ),
            compose: pipeline(
                device,
                &compose,
                "vs_full",
                "fs_compose",
                CONTENT_FORMAT,
                None,
                list,
                &[],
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
            sampler,
            globals: uniform(device, "glass globals", GLOBALS_BYTES),
            compose_uniform: uniform(device, "glass compose", COMPOSE_BYTES),
            shapes: storage(
                device,
                "glass shapes",
                (SHAPE_BYTES * FIRST_CAPACITY) as u64,
            ),
            materials: storage(
                device,
                "glass materials",
                (MATERIAL_BYTES * FIRST_CAPACITY) as u64,
            ),
            groups: storage(
                device,
                "glass groups",
                (GROUP_BYTES * FIRST_CAPACITY) as u64,
            ),
            capacity: FIRST_CAPACITY,
            screen: (0, 0),
            full_res: false,
            content: None,
            pyramid: None,
            image: None,
            composed: None,
            valid: Vec::new(),
            compose_bind: None,
            first_bind: None,
            glass_bind: None,
            last_globals: Vec::new(),
            frame: Frame::default(),
            built: AtomicU64::new(0),
        }
    }

    /// GPU memory the glass owns now (content texture, pyramid, the photo's copy, buffers).
    pub fn gpu_bytes(&self) -> u64 {
        let tex = |t: &wgpu::Texture, bpp: u64| u64::from(t.width()) * u64::from(t.height()) * bpp;
        self.content.as_ref().map_or(0, |(t, _)| tex(t, 4))
            + self.pyramid.as_ref().map_or(0, |p| p.bytes)
            + self.image.as_ref().map_or(0, |(_, t, _)| tex(t, 4))
            + self.shapes.size()
            + self.materials.size()
            + self.groups.size()
            + GLOBALS_BYTES
            + COMPOSE_BYTES
    }

    /// The device runs the effect (storage buffers in fragment shaders, pipelines made).
    pub fn supported(&self) -> bool {
        self.supported
    }

    /// Textures for a `size` px target. A resize makes them all again; a change of `full_res`
    /// only the content texture (Liquid's is full-size, the others' half; the blur pyramid is
    /// the same). Every cached region goes either way.
    fn ensure_size(&mut self, device: &wgpu::Device, size: (u32, u32), full_res: bool) {
        if self.screen == size && self.full_res == full_res && self.content.is_some() {
            return;
        }
        let (w, h) = if full_res { size } else { half(size) };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass content"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CONTENT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.first_bind = Some(sampled(device, &self.down_first, &self.sampler, &view));
        STATS
            .content_bytes
            .store(u64::from(w) * u64::from(h) * 4, Ordering::Relaxed);
        self.content = Some((texture, view));
        if self.screen != size || self.pyramid.is_none() {
            self.pyramid = Some(Pyramid::new(device, &self.down, &self.sampler, size));
        }
        self.screen = size;
        self.full_res = full_res;
        self.composed = None;
        self.valid.clear();
        self.glass_bind = None;
    }

    /// Leaving Liquid with no glass frame to make the change: frees its content texture and its
    /// window-sized photo (the next glass frame makes the half-size ones); the pyramid stays.
    fn release_full(&mut self) {
        self.content = None;
        self.first_bind = None;
        self.image = None;
        self.full_res = false;
        self.composed = None;
        self.valid.clear();
        self.glass_bind = None;
        STATS.content_bytes.store(0, Ordering::Relaxed);
    }

    /// The photo's backdrop copy on the GPU (uploaded once per handle); its id.
    fn ensure_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        handle: &Handle,
    ) -> Option<u64> {
        let Handle::Rgba {
            id,
            width,
            height,
            pixels,
        } = handle
        else {
            return None;
        };
        let key = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut h);
            h.finish()
        };
        if self.image.as_ref().is_some_and(|(k, _, _)| *k == key) {
            return Some(key);
        }
        let (w, h) = (*width, *height);
        if w == 0 || h == 0 || pixels.len() < (w * h * 4) as usize {
            return None;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass backdrop"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CONTENT_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..(w * h * 4) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.image = Some((key, texture, view));
        STATS.uploads.fetch_add(1, Ordering::Relaxed);
        Some(key)
    }

    /// Resolves the frame's backdrop: its source on the GPU and, when it differs from what the
    /// content texture holds, the compose pass's inputs. `false`: no glass this frame.
    fn begin(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        backdrop: &Backdrop,
        s: f32,
    ) -> bool {
        let (view, source_key, frame_size, encoded) = match &backdrop.source {
            Source::Image(handle) => {
                let Some(key) = self.ensure_image(device, queue, handle) else {
                    return false;
                };
                let (_, t, v) = self.image.as_ref().expect("uploaded above");
                (v.clone(), key, (t.width(), t.height()), false)
            }
            Source::Video => {
                let Ok(video) = VIDEO.lock() else {
                    return false;
                };
                let Some(v) = video.as_ref() else {
                    return false;
                };
                (v.view.clone(), v.seq, v.size, true)
            }
        };
        let at = match backdrop.source {
            // the frame letterboxed into the surface, as the video pass draws it
            Source::Video => contain(frame_size, backdrop.at),
            Source::Image(_) => backdrop.at,
        };
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let dst = [
            at.x * s / w,
            at.y * s / h,
            (at.x + at.width) * s / w,
            (at.y + at.height) * s / h,
        ];
        let stage = linear(backdrop.stage);
        let key = {
            let mut hsh = std::collections::hash_map::DefaultHasher::new();
            source_key.hash(&mut hsh);
            for f in dst.iter().chain(stage.iter()) {
                f.to_bits().hash(&mut hsh);
            }
            backdrop.turns.hash(&mut hsh);
            self.screen.hash(&mut hsh);
            hsh.finish()
        };
        if self.composed != Some(key) {
            let mut bytes = Vec::with_capacity(COMPOSE_BYTES as usize);
            push4(&mut bytes, dst);
            push4(&mut bytes, [stage[0], stage[1], stage[2], 1.0]);
            push4(
                &mut bytes,
                [
                    f32::from(backdrop.turns % 4),
                    if encoded { 1.0 } else { 0.0 },
                    0.0,
                    0.0,
                ],
            );
            queue.write_buffer(&self.compose_uniform, 0, &bytes);
            self.compose_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass compose"),
                layout: &self.compose.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.compose_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            }));
            self.composed = Some(key);
            self.valid.clear();
            self.frame.changed = true;
        }
        true
    }

    /// Writes the frame's buffers (all of them: a handful of entries) and the globals.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, s: f32) {
        let count = self.frame.count;
        if count > self.capacity {
            let cap = count.next_power_of_two();
            self.shapes = storage(device, "glass shapes", (SHAPE_BYTES * cap) as u64);
            self.materials = storage(device, "glass materials", (MATERIAL_BYTES * cap) as u64);
            self.groups = storage(device, "glass groups", (GROUP_BYTES * cap) as u64);
            self.capacity = cap;
            self.glass_bind = None;
        }
        queue.write_buffer(&self.shapes, 0, &self.frame.shapes);
        queue.write_buffer(&self.materials, 0, &self.frame.materials);
        queue.write_buffer(&self.groups, 0, &self.frame.groups);
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let levels = self.pyramid.as_ref().map_or(1, |p| p.levels) as f32;
        let mut globals = Vec::with_capacity(GLOBALS_BYTES as usize);
        push4(&mut globals, [w, h, 1.0 / w, 1.0 / h]);
        // scheme: 1 light, 0 dark (the face follows the theme)
        let scheme = if self.frame.dark { 0.0 } else { 1.0 };
        push4(&mut globals, [s, levels, scheme, 0.0]);
        // the light straight above (liquid-rust's angle 0)
        push4(&mut globals, [0.0, -1.0, 0.0, 0.0]);
        push4(&mut globals, [0.0; 4]);
        if globals != self.last_globals {
            queue.write_buffer(&self.globals, 0, &globals);
            self.last_globals = globals;
        }
        if self.glass_bind.is_none()
            && let (Some((_, content)), Some(pyramid)) = (&self.content, &self.pyramid)
        {
            let entries = [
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
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(content),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&pyramid.full),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: self.materials.as_entire_binding(),
                },
            ];
            self.glass_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass"),
                layout: &self.glass.get_bind_group_layout(0),
                entries: &entries,
            }));
        }
    }

    /// Records the compose and blur passes for the frame's pending regions.
    fn rebuild(&self, encoder: &mut wgpu::CommandEncoder) {
        let regions = &self.frame.pending;
        let (Some((_, content)), Some(pyramid), Some(compose), Some(first)) = (
            &self.content,
            &self.pyramid,
            &self.compose_bind,
            &self.first_bind,
        ) else {
            return;
        };
        if regions.is_empty() {
            return;
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass compose"),
                color_attachments: &[Some(attachment(content))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.compose);
            pass.set_bind_group(0, compose, &[]);
            // (the content texture is `k` of the target: a half-size one, or Liquid's full-size)
            let k = if self.full_res { 1.0 } else { 0.5 };
            let size = if self.full_res {
                self.screen
            } else {
                half(self.screen)
            };
            // (level 0 reads the content 2 texels past its own margin; the margin is the same
            // in target px whatever the content's size)
            let margin = (2.0 * pyramid.margins().first().copied().unwrap_or(2.0) + 2.0) * 2.0 * k;
            for r in regions {
                if scissor(&mut pass, expand(scale_bounds(*r, k), margin), size) {
                    pass.draw(0..3, 0..1);
                }
            }
        }
        pyramid.build(self, encoder, first, regions);
        STATS.rebuilds.fetch_add(1, Ordering::Relaxed);
        let px: f32 = regions
            .iter()
            .map(|r| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0))
            .sum();
        STATS.rebuilt_px.fetch_add(px as u64, Ordering::Relaxed);
    }
}

/// `frame` px fitted whole (letterboxed) into `bounds`, centred.
fn contain(frame: (u32, u32), bounds: Rectangle) -> Rectangle {
    let (fw, fh) = (frame.0.max(1) as f32, frame.1.max(1) as f32);
    let z = (bounds.width / fw).min(bounds.height / fh);
    let (w, h) = (fw * z, fh * z);
    Rectangle {
        x: bounds.x + (bounds.width - w) / 2.0,
        y: bounds.y + (bounds.height - h) / 2.0,
        width: w,
        height: h,
    }
}

/// An sRGB-encoded colour's linear components.
fn linear(c: iced::Color) -> [f32; 3] {
    let l = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [l(c.r), l(c.g), l(c.b)]
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        p: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        // (epoch 0: a primitive drawn twice by mistake, empty; a snapshot being taken renders the
        // layers drawn so far at its own size: glass in them is left out, the real frame draws it)
        if !p.supported || self.epoch == 0 || super::capturing() {
            return;
        }
        let size = (viewport.physical_width(), viewport.physical_height());
        if size.0 == 0 || size.1 == 0 {
            p.frame.ok = false;
            return;
        }
        let s = viewport.scale_factor();
        if self.epoch != p.frame.epoch {
            p.frame.epoch = self.epoch;
            p.frame.count = 0;
            p.frame.shapes.clear();
            p.frame.materials.clear();
            p.frame.groups.clear();
            p.frame.pending.clear();
            p.frame.changed = false;
            p.frame.dark = self.dark;
            p.ensure_size(device, size, self.full_res);
            p.frame.ok = p.begin(device, queue, &self.backdrop, s);
        }
        if !p.frame.ok {
            return;
        }
        // the surface, packed (liquid-rust `pack` for one shape, round corners)
        let r = self.rect;
        let half_size = (r.width * 0.5, r.height * 0.5);
        let budget = half_size.0.min(half_size.1);
        if budget <= 0.0 {
            return;
        }
        let appearance = Appearance {
            dark: p.frame.dark,
            ..Appearance::LUCIDRA
        };
        let resolved = self.material.resolve(budget * 2.0, &appearance);
        let m = resolved.material;
        let depth = (m.depth * s).min(budget * s).max(1.0);
        let radius = self.radius.min(budget).max(0.0);
        let (cx, cy) = ((r.x + half_size.0) * s, (r.y + half_size.1) * s);
        let index = p.frame.count as u32;
        let f = &mut p.frame;
        push4(&mut f.shapes, [cx, cy, half_size.0 * s, half_size.1 * s]);
        push4(&mut f.shapes, [radius * s, 0.0, 1.0, 0.0]);
        push4(&mut f.shapes, [1.0, 1.0, 2.0, 0.0]);
        push4(&mut f.shapes, [depth, 0.0, 0.0, 0.0]);
        material_gpu(&mut f.materials, &resolved, s);
        let screen = [0.0, 0.0, size.0 as f32, size.1 as f32];
        let quad = [
            cx - half_size.0 * s,
            cy - half_size.1 * s,
            cx + half_size.0 * s,
            cy + half_size.1 * s,
        ];
        let b = clamp_bounds(expand(quad, 2.0 * s + 1.0), screen);
        push4(&mut f.groups, b);
        push4u(&mut f.groups, [index, 1, 0, 0]);
        push4(&mut f.groups, [0.0, self.alpha.clamp(0.0, 1.0), 0.0, 0.0]);
        f.count += 1;
        // where it samples: refraction and frost reach past its edge (liquid-rust `reach`)
        let reach = depth * 1.2 * m.refraction + 8.0 * m.frost * 0.5 * s + 8.0;
        let region = clamp_bounds(expand(b, reach), screen);
        if f.changed {
            // a new backdrop (a video frame, a pan): only what this frame's glass samples
            f.pending.push(region);
            p.valid.push(region);
        } else if !p.valid.iter().any(|v| contains(*v, region)) {
            // a still backdrop under a surface not blurred yet: blur it all once, then any
            // surface can appear anywhere over it for free
            f.pending.clear();
            f.pending.push(screen);
            p.valid.clear();
            p.valid.push(screen);
        }
        self.index.store(index, Ordering::Relaxed);
        p.upload(device, queue, s);
    }

    fn render(
        &self,
        p: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        if !p.supported || !p.frame.ok || self.epoch != p.frame.epoch || super::capturing() {
            return;
        }
        let index = self.index.load(Ordering::Relaxed);
        let Some(bind) = &p.glass_bind else {
            return;
        };
        if index == u32::MAX {
            return;
        }
        if p.built.swap(self.epoch, Ordering::Relaxed) != self.epoch {
            p.rebuild(encoder);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass"),
            color_attachments: &[Some(attachment(target))],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if clip.width == 0 || clip.height == 0 {
            return;
        }
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&p.glass);
        pass.set_bind_group(0, bind, &[]);
        pass.draw(0..4, index..index + 1);
        STATS.draws.fetch_add(1, Ordering::Relaxed);
    }
}
