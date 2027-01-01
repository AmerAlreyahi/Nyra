// SPDX-License-Identifier: GPL-3.0-or-later
//! The video surface (ADR 0012 §4): an iced `shader` widget that draws the newest frame of
//! [`Frames`] as a letterboxed quad on iced's own wgpu device. The pipeline is made by iced on
//! the first frame (lazily: nothing exists before a video opens); one texture is reused while
//! the frame size stays; each new frame is uploaded once (`queue.write_texture`, no allocation).
//! It also tells the render thread its size in physical pixels, so mpv renders no more than is
//! shown. Ported from the spike (`spikes/mpv-iced/src/video.rs`).
//!
//! On Windows a frame may come as a texture already on the card (ADR 0029, [`card`]): drawn from where
//! it is, nothing uploaded.
// ponytail: Windows only; Linux (dma-buf) and macOS (IOSurface) join in `Pipeline::on_card`.
#[cfg(windows)]
mod card;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse};
use lucidra_player::Frames;
use lucidra_player::video::Seen;

/// The shader pipeline was made: frames are drawn on the GPU (iced's wgpu renderer).
static GPU: AtomicBool = AtomicBool::new(false);

/// The window's device could not open the player's textures: later films do not try.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// The next engine may keep its frames on the graphics card. (`LUCIDRA_FILM_ON_CARD=0`: never, to
/// compare the two ways and for a driver that misbehaves.)
pub fn may_stay_on_card() -> bool {
    cfg!(windows)
        && !cpu_renderer()
        && !REFUSED.load(Ordering::Relaxed)
        && std::env::var_os("LUCIDRA_FILM_ON_CARD").is_none_or(|v| v != "0")
}

/// The app cannot use a frame that is on the card: this film's frames come as bytes from now on.
pub fn refuse_card(frames: &Frames) {
    REFUSED.store(true, Ordering::Relaxed);
    frames.refuse_card();
}

/// Frames the surface widget was drawn in (on either renderer; saturates). The wgpu renderer
/// makes the pipeline while presenting the first of them.
static DRAWS: AtomicU32 = AtomicU32::new(0);

/// The window is drawn by iced's CPU renderer (tiny-skia: `--tiny-skia`, or its automatic
/// fallback where wgpu finds no adapter, ADR 0001), which cannot run the shader widget: the
/// Player shows frames as images there (breaker 5). Decided from what drew: the surface was
/// drawn twice (so a frame was presented) and no pipeline was made. A window that has not drawn
/// yet (minimised, occluded, throttled) is not taken for the CPU renderer, and the view keeps
/// the surface in the tree on the CPU path too, so a pipeline made later switches back.
pub fn cpu_renderer() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let forced = *FORCED.get_or_init(|| {
        std::env::var("ICED_BACKEND").is_ok_and(|b| b.trim().eq_ignore_ascii_case("tiny-skia"))
    });
    decide(
        forced,
        GPU.load(Ordering::Relaxed),
        DRAWS.load(Ordering::Relaxed),
    )
}

fn decide(forced: bool, gpu: bool, draws: u32) -> bool {
    forced || (!gpu && draws >= 2)
}

/// The shader widget's program: one per drawn Player.
pub struct Surface {
    pub frames: Arc<Frames>,
    /// The film's corners, logical px (0: square, the full Player; the floating card rounds it).
    pub radius: f32,
}

impl<Message> shader::Program<Message> for Surface {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _: &(), _: mouse::Cursor, bounds: Rectangle) -> Primitive {
        // what the chrome's glass frosts: the film, letterboxed into these bounds (drawn first)
        lucidra_kit::glass::behind(lucidra_kit::glass::Backdrop {
            source: lucidra_kit::glass::Source::Video,
            at: bounds,
            turns: self.frames.turns(),
            stage: lucidra_kit::tokens::media::STAGE_VIDEO,
        });
        // only "at least two" matters: stop counting there (no overflow, no CAS loop; the
        // newest std deprecates `fetch_update`, and `try_update` is past our MSRV 1.88)
        if DRAWS.load(Ordering::Relaxed) < 2 {
            DRAWS.fetch_add(1, Ordering::Relaxed);
        }
        Primitive {
            radius: self.radius,
            alpha: lucidra_kit::fade::alpha(),
            frames: Arc::clone(&self.frames),
        }
    }
}

pub struct Primitive {
    frames: Arc<Frames>,
    radius: f32,
    /// The fade it is drawn in (1: none).
    alpha: f32,
}

impl std::fmt::Debug for Primitive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VideoPrimitive")
    }
}

/// The frame drawn: its texture (uploaded into, and reused while the size stays; or the player's own,
/// on the card) and bind group.
#[derive(Clone)]
struct Current {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    /// The player's: never written here.
    on_card: bool,
}

pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    srgb_target: bool,
    current: Option<Current>,
    /// The player's textures, opened, each with its bind group.
    #[cfg(windows)]
    opened: Option<(card::Opened, Vec<Current>)>,
    /// The frame on the texture: which engine's `Frames` and its `seq` (a frame is uploaded
    /// once; the pipeline outlives every engine, so a new engine's frames are never "seen").
    seen: Seen,
    /// The frame's size, 0 × 0 = nothing to draw (a new film is loading).
    size: (u32, u32),
    /// Quarter turns clockwise the frame is drawn with.
    turns: u8,
}

/// The uniforms' size, bytes (`U` in the shader).
const UNIFORMS: usize = 48;

const SHADER: &str = r#"
struct U { scale: vec2<f32>, srgb: f32, turns: f32, half_size: vec2<f32>, radius: f32, alpha: f32, used: vec2<f32>, more: vec2<f32> };
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> u: U;
struct VO { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) at: vec2<f32> };
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> VO {
    let x = f32(i & 1u);
    let y = f32((i >> 1u) & 1u);
    var o: VO;
    o.pos = vec4<f32>((x * 2.0 - 1.0) * u.scale.x, (1.0 - y * 2.0) * u.scale.y, 0.0, 1.0);
    // the stored frame's uv for this corner of the picture turned clockwise by `turns` quarters
    // (mpv's software renderer draws the film as stored; the film's rotation flag is ours)
    let t = u32(u.turns + 0.5) % 4u;
    var uv = vec2<f32>(x, y);
    if t == 1u { uv = vec2<f32>(y, 1.0 - x); }
    else if t == 2u { uv = vec2<f32>(1.0 - x, 1.0 - y); }
    else if t == 3u { uv = vec2<f32>(1.0 - y, x); }
    o.uv = uv;
    // px from the picture's centre, for its corners
    o.at = vec2<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0) * u.half_size;
    return o;
}
fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
@fragment fn fs_main(v: VO) -> @location(0) vec4<f32> {
    // rgb0: the fourth byte is undefined: the alpha is the fade's alone
    // (a texture on the card may be larger than the frame: never the texels past it)
    let uv = min(v.uv * u.used, u.used - 0.5 / vec2<f32>(textureDimensions(tex)));
    var c = textureSample(tex, samp, uv).rgb;
    // the frame is display-encoded already; an sRGB target would encode it twice
    if (u.srgb > 0.5) { c = to_linear(c); }
    if (u.radius <= 0.0) { return vec4<f32>(c, 1.0) * u.alpha; }
    // a rounded rectangle's distance, one px of anti-aliasing (premultiplied)
    let q = abs(v.at) - u.half_size + vec2<f32>(u.radius);
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - u.radius;
    let a = clamp(0.5 - d, 0.0, 1.0) * u.alpha;
    return vec4<f32>(c * a, a);
}
"#;

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        GPU.store(true, Ordering::Relaxed);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lucidra video"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lucidra video"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lucidra video"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lucidra video"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lucidra video"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lucidra video uniforms"),
            size: UNIFORMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Pipeline {
            pipeline,
            layout,
            sampler,
            uniforms,
            srgb_target: format.is_srgb(),
            current: None,
            #[cfg(windows)]
            opened: None,
            seen: Seen::default(),
            size: (0, 0),
            turns: 0,
        }
    }
}

impl Pipeline {
    /// A texture of `w × h` and its bind group (only when the frame size changes).
    fn make(&self, device: &wgpu::Device, w: u32, h: u32) -> Current {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lucidra video frame"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.bind(device, texture, false)
    }

    /// `texture` with the bind group that draws it.
    fn bind(&self, device: &wgpu::Device, texture: wgpu::Texture, on_card: bool) -> Current {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lucidra video"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.uniforms.as_entire_binding(),
                },
            ],
        });
        Current {
            texture,
            bind_group,
            on_card,
        }
    }

    /// The share of the texture's width and height the frame fills.
    fn used(&self) -> [f32; 2] {
        let whole = |t: &wgpu::Texture| [t.width() as f32, t.height() as f32];
        match &self.current {
            Some(c) if c.on_card => {
                let [w, h] = whole(&c.texture);
                [self.size.0 as f32 / w, self.size.1 as f32 / h]
            }
            _ => [1.0; 2],
        }
    }

    /// Draws from the texture `frame` is in; `false`: this window cannot.
    #[cfg(windows)]
    fn on_card(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &lucidra_player::video::CardFrame,
    ) -> bool {
        if !(self.opened.as_ref()).is_some_and(|(o, _)| o.is(&frame.ring)) {
            let Some(opened) = card::Opened::new(device, &frame.ring) else {
                return false;
            };
            let slots = (opened.textures.iter())
                .map(|t| self.bind(device, t.clone(), true))
                .collect();
            self.opened = Some((opened, slots));
        }
        let Some((opened, slots)) = &self.opened else {
            return false;
        };
        if !opened.wait(queue, frame) {
            return false;
        }
        frame.ring.show(frame.slot);
        self.current = slots.get(frame.slot).cloned();
        self.current.is_some()
    }

    #[cfg(not(windows))]
    fn on_card(
        &mut self,
        _: &wgpu::Device,
        _: &wgpu::Queue,
        _: &lucidra_player::video::CardFrame,
    ) -> bool {
        false
    }
}

/// The quad's scale in clip space: the frame fitted (letterboxed) into the bounds.
pub fn letterbox(frame: (u32, u32), bounds: (f32, f32)) -> (f32, f32) {
    let frame_aspect = frame.0 as f32 / frame.1.max(1) as f32;
    let bounds_aspect = bounds.0 / bounds.1.max(1.0);
    match frame_aspect > bounds_aspect {
        true => (1.0, bounds_aspect / frame_aspect),
        false => (frame_aspect / bounds_aspect, 1.0),
    }
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        self.frames.set_target(
            (bounds.width * scale).round().max(1.0) as u32,
            (bounds.height * scale).round().max(1.0) as u32,
        );
        let mut refused = false;
        if let Some(frame) = self.frames.take_new(&mut pipeline.seen) {
            if let Some(on_card) = &frame.card {
                if pipeline.on_card(device, queue, on_card) {
                    pipeline.size = (frame.width, frame.height);
                    pipeline.turns = frame.turns;
                    let texture = &pipeline.current.as_ref().expect("on the card").texture;
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    lucidra_kit::glass::gpu::publish_video(&view, pipeline.size, pipeline.used());
                } else {
                    refused = true;
                }
            } else if frame.width > 0 && frame.height > 0 {
                pipeline.size = (frame.width, frame.height);
                pipeline.turns = frame.turns;
                let same = pipeline.current.as_ref().is_some_and(|c| {
                    !c.on_card
                        && c.texture.width() == frame.width
                        && c.texture.height() == frame.height
                });
                if !same {
                    // (a new size: a new texture; the old one goes with its bind group)
                    pipeline.current = Some(pipeline.make(device, frame.width, frame.height));
                }
                let texture = &pipeline.current.as_ref().expect("made above").texture;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &frame.data[..frame.stride * frame.height as usize],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(frame.stride as u32),
                        rows_per_image: Some(frame.height),
                    },
                    wgpu::Extent3d {
                        width: frame.width,
                        height: frame.height,
                        depth_or_array_layers: 1,
                    },
                );
                // the chrome's glass composes this frame behind itself (its own pass, later)
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                lucidra_kit::glass::gpu::publish_video(&view, pipeline.size, [1.0; 2]);
            } else {
                pipeline.size = (0, 0);
                pipeline.turns = frame.turns;
                #[cfg(windows)]
                {
                    // (the film's textures go with it: 3 of the stage's size)
                    pipeline.opened = None;
                    pipeline.current = None;
                }
                lucidra_kit::glass::gpu::forget_video();
            }
        }
        if refused {
            refuse_card(&self.frames);
        }
        if pipeline.size.0 > 0 {
            let shown = lucidra_player::video::turned(pipeline.size, pipeline.turns);
            let (sx, sy) = letterbox(shown, (bounds.width, bounds.height));
            let srgb = if pipeline.srgb_target { 1.0f32 } else { 0.0 };
            let (hw, hh) = (
                bounds.width * scale * sx / 2.0,
                bounds.height * scale * sy / 2.0,
            );
            let radius = (self.radius * scale).min(hw).min(hh);
            let mut bytes = [0u8; UNIFORMS];
            let used = pipeline.used();
            let turns = f32::from(pipeline.turns);
            for (i, f) in [
                sx, sy, srgb, turns, hw, hh, radius, self.alpha, used[0], used[1],
            ]
            .into_iter()
            .enumerate()
            {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
            }
            queue.write_buffer(&pipeline.uniforms, 0, &bytes);
        }
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let (Some(cur), true) = (&pipeline.current, pipeline.size.0 > 0) {
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &cur.bind_group, &[]);
            pass.draw(0..4, 0..1);
            iced_winit::reveal::ready();
        }
        true
    }
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
