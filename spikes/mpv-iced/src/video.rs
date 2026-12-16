//! The video surface: an iced `shader` widget whose primitive draws the newest mpv frame as a
//! letterboxed textured quad on iced's own wgpu device. Two sources feed it:
//!
//! - GPU export: an `ExportedFrame` (DMA-BUF / shared D3D11 texture / IOSurface) imported
//!   zero-copy (`gpu_import::import`);
//! - SW fallback: RGBA bytes from mpv's software renderer, uploaded with `queue.write_texture`.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse};
use mpv_engine::ExportedFrame;

use crate::gpu_import;

pub struct SwFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// State shared between the iced app, the mpv callbacks and the render primitive.
#[derive(Default)]
pub struct VideoShared {
    pub gpu_slot: Mutex<Option<ExportedFrame>>,
    pub sw_slot: Mutex<Option<SwFrame>>,
    /// Widget size in physical pixels, packed `w << 32 | h` (0 = unknown).
    pub target_size: AtomicU64,
    pub first_window_frame: OnceLock<Instant>,
    pub first_video_frame: OnceLock<Instant>,
    /// Set once mpv reported `file-loaded`; frames before that are idle/black redraws.
    pub armed: std::sync::atomic::AtomicBool,
    pub frames_presented: AtomicU64,
    pub import_error: Mutex<Option<String>>,
    pub backend: OnceLock<&'static str>,
}

impl VideoShared {
    pub fn target_size(&self) -> (u32, u32) {
        let v = self.target_size.load(Ordering::Relaxed);
        ((v >> 32) as u32, v as u32)
    }
}

pub struct VideoProgram {
    pub shared: Arc<VideoShared>,
}

impl<Message> shader::Program<Message> for VideoProgram {
    type State = ();
    type Primitive = VideoPrimitive;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> VideoPrimitive {
        VideoPrimitive {
            shared: Arc::clone(&self.shared),
        }
    }
}

pub struct VideoPrimitive {
    shared: Arc<VideoShared>,
}

impl fmt::Debug for VideoPrimitive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VideoPrimitive")
    }
}

struct Current {
    bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    // Kept so the texture outlives the bind group users; wgpu refcounts anyway.
    _texture: wgpu::Texture,
}

pub struct VideoPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    srgb_target: bool,
    current: Option<Current>,
    /// GPU frames whose textures may still be in flight; dropping a frame returns its buffer
    /// to mpv-engine's pool, so keep the last few alive (see gpu_import.rs).
    held: VecDeque<ExportedFrame>,
    sw_texture: Option<wgpu::Texture>,
}

const HELD_FRAMES: usize = 2;

const SHADER: &str = r#"
struct U { scale: vec2<f32>, srgb: f32, pad: f32 };
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> u: U;
struct VO { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> VO {
    let x = f32(i & 1u);
    let y = f32((i >> 1u) & 1u);
    var o: VO;
    o.pos = vec4<f32>((x * 2.0 - 1.0) * u.scale.x, (1.0 - y * 2.0) * u.scale.y, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}
fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
@fragment fn fs_main(v: VO) -> @location(0) vec4<f32> {
    var c = textureSample(tex, samp, v.uv).rgb;
    // Video pixels are already display-encoded; an sRGB target would encode them twice.
    if (u.srgb > 0.5) { c = to_linear(c); }
    return vec4<f32>(c, 1.0);
}
"#;

impl shader::Pipeline for VideoPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("video"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("video"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("video"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("video"),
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
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("video"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("video uniforms"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            sampler,
            uniforms,
            srgb_target: format.is_srgb(),
            current: None,
            held: VecDeque::new(),
            sw_texture: None,
        }
    }
}

impl VideoPipeline {
    fn bind(&self, device: &wgpu::Device, texture: wgpu::Texture) -> Current {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("video"),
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
            bind_group,
            width: texture.width(),
            height: texture.height(),
            _texture: texture,
        }
    }
}

impl shader::Primitive for VideoPrimitive {
    type Pipeline = VideoPipeline;

    fn prepare(
        &self,
        pipeline: &mut VideoPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let s = &self.shared;
        let now = Instant::now();
        s.first_window_frame.get_or_init(|| now);
        s.backend.get_or_init(|| gpu_import::backend_name(device));
        let scale = viewport.scale_factor();
        let (pw, ph) = (
            (bounds.width * scale).round().max(1.0) as u32,
            (bounds.height * scale).round().max(1.0) as u32,
        );
        s.target_size
            .store((u64::from(pw) << 32) | u64::from(ph), Ordering::Relaxed);

        let mut new_frame = false;
        if let Some(frame) = s.gpu_slot.lock().unwrap().take() {
            match gpu_import::import(&frame, device) {
                Ok(texture) => {
                    pipeline.current = Some(pipeline.bind(device, texture));
                    pipeline.held.push_back(frame);
                    while pipeline.held.len() > HELD_FRAMES {
                        pipeline.held.pop_front();
                    }
                    new_frame = true;
                }
                Err(e) => {
                    *s.import_error.lock().unwrap() = Some(e);
                }
            }
        }
        if let Some(sw) = s.sw_slot.lock().unwrap().take() {
            let size = wgpu::Extent3d {
                width: sw.width,
                height: sw.height,
                depth_or_array_layers: 1,
            };
            let reuse = pipeline
                .sw_texture
                .as_ref()
                .is_some_and(|t| t.width() == sw.width && t.height() == sw.height);
            if !reuse {
                pipeline.sw_texture = Some(device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("video sw frame"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                }));
            }
            let texture = pipeline.sw_texture.clone().expect("created above");
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &sw.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * sw.width),
                    rows_per_image: Some(sw.height),
                },
                size,
            );
            if !reuse || !pipeline.held.is_empty() || pipeline.current.is_none() {
                // Switched from GPU frames (or first frame): rebind and release held frames.
                pipeline.held.clear();
                pipeline.current = Some(pipeline.bind(device, texture));
            }
            new_frame = true;
        }
        if new_frame {
            s.frames_presented.fetch_add(1, Ordering::Relaxed);
            if s.armed.load(Ordering::Relaxed) {
                s.first_video_frame.get_or_init(Instant::now);
            }
        }

        if let Some(cur) = &pipeline.current {
            let va = cur.width as f32 / cur.height.max(1) as f32;
            let wa = bounds.width / bounds.height.max(1.0);
            let (sx, sy) = if va > wa {
                (1.0, wa / va)
            } else {
                (va / wa, 1.0)
            };
            let srgb = if pipeline.srgb_target { 1.0f32 } else { 0.0 };
            let data: [f32; 4] = [sx, sy, srgb, 0.0];
            let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_ne_bytes()).collect();
            queue.write_buffer(&pipeline.uniforms, 0, &bytes);
        }
    }

    fn draw(&self, pipeline: &VideoPipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(cur) = &pipeline.current {
            render_pass.set_pipeline(&pipeline.pipeline);
            render_pass.set_bind_group(0, &cur.bind_group, &[]);
            render_pass.draw(0..4, 0..1);
        }
        true
    }
}
