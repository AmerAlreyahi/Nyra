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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use iced::Rectangle;
use iced::wgpu;
use iced::widget::image::Handle;
use iced::widget::shader::{self, Viewport};

use super::material::{Appearance, Material, Resolved, Tone};
use super::{Backdrop, STATS, Source};
use crate::motion::{self, Shown};

/// The video frame the Player's surface uploaded this frame (it draws before the chrome and
/// publishes its texture here; the glass composes from it).
struct VideoFrame {
    view: wgpu::TextureView,
    size: (u32, u32),
    used: [f32; 2],
    seq: u64,
}

static VIDEO: Mutex<Option<VideoFrame>> = Mutex::new(None);
static VIDEO_SEQ: AtomicU64 = AtomicU64::new(1);

/// The video surface's texture after it uploaded a new frame of `size` (display-encoded RGBA).
/// Called from the surface primitive's `prepare`, which iced runs before the chrome's.
///
/// `used`: the share of the texture's width and height the frame fills, from its first row and column
/// (1 and 1 but for the film player's own textures, which are a little larger than the frame).
pub fn publish_video(view: &wgpu::TextureView, size: (u32, u32), used: [f32; 2]) {
    let seq = VIDEO_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut v) = VIDEO.lock() {
        *v = Some(VideoFrame {
            view: view.clone(),
            size,
            used,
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
    /// Its look (`Style::material` for the theme being drawn).
    material: Material,
    /// Its instance in this frame's buffers (written in `prepare`).
    index: AtomicU32,
}

impl Primitive {
    /// A primitive that draws nothing (epoch 0: `prepare` skips it, but the pipeline it is
    /// handed to is made first).
    pub fn empty(bounds: Rectangle) -> Self {
        Primitive::new(
            0,
            bounds,
            0.0,
            true,
            1.0,
            Backdrop {
                source: Source::Video,
                at: bounds,
                turns: 0,
                stage: iced::Color::BLACK,
            },
            Material::lucidra(),
        )
    }

    pub fn new(
        epoch: u64,
        rect: Rectangle,
        radius: f32,
        dark: bool,
        alpha: f32,
        backdrop: Backdrop,
        material: Material,
    ) -> Self {
        Primitive {
            epoch,
            rect,
            radius,
            dark,
            alpha,
            backdrop,
            material,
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
        p: &Pipes,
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

/// The render pipelines and the sampler.
struct Pipes {
    glass: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

/// What every glass of a renderer shares.
pub struct Pipeline {
    supported: bool,
    pipes: Pipes,
    /// One per layer with its own backdrop (an epoch) in the frame: the Viewer's chrome over its
    /// photo, and the Undo toast over the window. iced prepares every layer before it draws the
    /// first, so with one sheet for them all the later layer took it over and the earlier one's
    /// surfaces drew nothing (owner 2027-01-01: "ruining the glass for the info and the right
    /// click bar").
    sheets: Vec<Sheet>,
    /// How many of them this frame has taken.
    live: usize,
}

/// One layer's glass: its surfaces, and its backdrop composed and blurred.
struct Sheet {
    globals: wgpu::Buffer,
    compose_uniform: wgpu::Buffer,
    shapes: wgpu::Buffer,
    materials: wgpu::Buffer,
    groups: wgpu::Buffer,
    capacity: usize,
    /// Target size (px) the textures below are made for.
    screen: (u32, u32),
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
    /// The epoch whose compose / blur passes are recorded (the layer's first glass does it).
    built: AtomicU64,
}

impl Pipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let started = Instant::now();
        // ponytail: an error scope is the device's, not the thread's (wgpu 27): another thread's
        // validation error in the meantime would count as the glass's, and the glass stay flat.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut p = Self::make(device, format);
        p.supported = ready(device.pop_error_scope()).flatten().is_none();
        STATS.pipelines.fetch_add(1, Ordering::Relaxed);
        STATS
            .pipeline_us
            .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
        p
    }
}

/// The pipeline as iced holds it. Its shaders take the driver most of a second to compile (0.89 s
/// on DX12 with an RTX 3090): in the first frame that is a window standing empty for so long with
/// the photo ready behind it (owner 2026-12-23: "something flashes then the app works"). So a
/// thread makes it while the surfaces show their flat face, and the glass then fades in over it.
pub struct Shared {
    made: Option<Pipeline>,
    /// The thread's answer (a `Mutex` only because iced wants the pipeline `Sync`).
    coming: Mutex<Option<Receiver<Pipeline>>>,
    /// When the glass was first drawn with (`None`: made in place, nothing to fade in).
    since: Option<Shown>,
}

/// Tests draw a frame and look at it: the pipeline is made in place there.
static IN_PLACE: AtomicBool = AtomicBool::new(cfg!(any(test, feature = "testing")));

/// Tests of the first frames: make the pipeline as the app does.
#[doc(hidden)]
pub fn make_in_place(on: bool) {
    IN_PLACE.store(on, Ordering::Relaxed);
}

/// The pipelines alone (`direct3d::shaders_ahead` collects their shaders). Whether they work.
#[cfg(feature = "testing")]
pub fn make(device: &wgpu::Device, format: wgpu::TextureFormat) -> bool {
    Pipeline::new(device, format).supported
}

/// Taken by the thread that makes the pipeline.
static MAKING: Mutex<()> = Mutex::new(());

/// Tests of the first frames: while this is held, the pipeline is not ready, however fast the driver.
#[doc(hidden)]
pub fn hold_pipeline() -> std::sync::MutexGuard<'static, ()> {
    MAKING.lock().unwrap_or_else(|e| e.into_inner())
}

impl shader::Pipeline for Shared {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let mut shared = Shared {
            made: None,
            coming: Mutex::new(None),
            since: None,
        };
        let limits = device.limits();
        if limits.max_storage_buffers_per_shader_stage < 3
            || limits.max_storage_buffer_binding_size < 65_536
        {
            super::note_support(false);
            return shared;
        }
        if !IN_PLACE.load(Ordering::Relaxed) {
            let (to, from) = std::sync::mpsc::channel();
            let its = device.clone();
            super::note_coming(true);
            let thread = std::thread::Builder::new()
                .name("glass pipeline".into())
                .spawn(move || {
                    // (told also when it panics: the frames asked for meanwhile must end)
                    struct Told;
                    impl Drop for Told {
                        fn drop(&mut self) {
                            super::note_coming(false);
                        }
                    }
                    let _told = Told;
                    drop(hold_pipeline());
                    let _ = to.send(Pipeline::new(&its, format));
                });
            if thread.is_ok() {
                shared.coming = Mutex::new(Some(from));
                return shared;
            }
            super::note_coming(false);
        }
        shared.take(Pipeline::new(device, format));
        shared
    }

    fn trim(&mut self) {
        // (a snapshot taken in the middle of a frame is not that frame's end)
        if let Some(p) = self.made.as_mut().filter(|_| !super::capturing()) {
            p.frame_over();
        }
    }
}

impl Shared {
    /// (what `glass::available` reads: until this is known the surfaces keep their flat face)
    fn take(&mut self, p: Pipeline) {
        super::note_support(p.supported);
        self.made = Some(p);
    }

    /// The pipeline, once the thread has made it.
    fn ready(&mut self) -> Option<&mut Pipeline> {
        if self.made.is_none() {
            let coming = self.coming.get_mut().unwrap_or_else(|e| e.into_inner());
            let p = coming.as_ref()?.try_recv().ok()?;
            *coming = None;
            self.since = Some(Shown::opening(motion::CHROME, Instant::now()));
            self.take(p);
        }
        self.made.as_mut()
    }

    /// How far the glass has faded in over the flat face (0..1).
    fn shown(&self) -> f32 {
        self.since.map_or(1.0, |s| s.alpha(Instant::now()))
    }
}

mod pipeline; // `impl Pipeline` (ADR 0019)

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
    type Pipeline = Shared;

    fn prepare(
        &self,
        shared: &mut Shared,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        if shared.ready().is_none() {
            return;
        }
        let alpha = self.alpha.clamp(0.0, 1.0) * shared.shown();
        let Some(p) = shared.made.as_mut() else {
            return;
        };
        // (epoch 0: a primitive drawn twice by mistake, empty; a snapshot being taken renders the
        // layers drawn so far at its own size: glass in them is left out, the real frame draws it)
        if !p.supported || self.epoch == 0 || super::capturing() {
            return;
        }
        let size = (viewport.physical_width(), viewport.physical_height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let s = viewport.scale_factor();
        let (pipes, p, begins) = p.sheet(device, self.epoch);
        if begins {
            p.frame.epoch = self.epoch;
            p.frame.count = 0;
            p.frame.shapes.clear();
            p.frame.materials.clear();
            p.frame.groups.clear();
            p.frame.pending.clear();
            p.frame.changed = false;
            p.frame.dark = self.dark;
            p.ensure_size(pipes, device, size);
            p.frame.ok = p.begin(pipes, device, queue, &self.backdrop, s);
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
        push4(&mut f.groups, [0.0, alpha, 0.0, 0.0]);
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
        p.upload(pipes, device, queue, s);
    }

    fn render(
        &self,
        shared: &Shared,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let Some(made) = shared.made.as_ref().filter(|p| p.supported) else {
            return;
        };
        let Some(p) = (made.sheets.iter())
            .find(|s| s.frame.epoch == self.epoch && s.frame.ok)
            .filter(|_| !super::capturing())
        else {
            return;
        };
        let index = self.index.load(Ordering::Relaxed);
        let Some(bind) = &p.glass_bind else {
            return;
        };
        if index == u32::MAX {
            return;
        }
        if p.built.swap(self.epoch, Ordering::Relaxed) != self.epoch {
            p.rebuild(&made.pipes, encoder);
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
        pass.set_pipeline(&made.pipes.glass);
        pass.set_bind_group(0, bind, &[]);
        pass.draw(0..4, index..index + 1);
        STATS.draws.fetch_add(1, Ordering::Relaxed);
    }
}
