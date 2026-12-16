//! Spike B — tiled GPU image viewer (iced 0.14 + wgpu shader widget). Throwaway code.
//!
//! The image is decoded once, a CPU tile pyramid is built (level 0 = full size, each next level
//! half the size, until it fits one tile), and tiles are uploaded on demand as wgpu textures with
//! an LRU and a VRAM budget. The coarsest level is always drawn first, the level that matches
//! the zoom is drawn over it as its tiles arrive (a few uploads per frame), so zoom/pan never
//! shows holes (Loupe's approach, PLAN.md §4.3).
//!
//!   tiles <image> [--tile 512|1024] [--vram-mb 512]
//!   tiles <image> --bench-pyramid               # headless: decode + pyramid timing, JSON
//!   tiles <image> --autopan --exit-after 600 [--json out.json]   # frame-time run, then exit
//!
//! Controls: wheel = zoom around cursor, drag = pan, F = fit, 1 = 100 %.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use iced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Element, Event, Length, Point, Rectangle, Subscription, Task};

// ------------------------------------------------------------------------------------- pyramid

struct Level {
    w: u32,
    h: u32,
    cols: u32,
    rows: u32,
    /// Tiles row-major; each RGBA8, at most `tile` x `tile`.
    tiles: Vec<TileData>,
}

struct TileData {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

struct Pyramid {
    tile: u32,
    levels: Vec<Level>,
}

fn decode(path: &str) -> (u32, u32, Vec<u8>) {
    let img = image::open(path).expect("decode image").into_rgba8();
    (img.width(), img.height(), img.into_raw())
}

fn half(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    use fast_image_resize as fr;
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let src = fr::images::ImageRef::new(w, h, px, fr::PixelType::U8x4).unwrap();
    let mut dst = fr::images::Image::new(nw, nh, fr::PixelType::U8x4);
    let opts = fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Box));
    fr::Resizer::new().resize(&src, &mut dst, &opts).unwrap();
    (nw, nh, dst.into_vec())
}

fn cut(w: u32, h: u32, px: &[u8], tile: u32) -> Level {
    let (cols, rows) = (w.div_ceil(tile), h.div_ceil(tile));
    let mut tiles = Vec::with_capacity((cols * rows) as usize);
    for ty in 0..rows {
        for tx in 0..cols {
            let (x0, y0) = (tx * tile, ty * tile);
            let (tw, th) = ((w - x0).min(tile), (h - y0).min(tile));
            let mut t = Vec::with_capacity((tw * th * 4) as usize);
            for y in y0..y0 + th {
                let s = ((y * w + x0) * 4) as usize;
                t.extend_from_slice(&px[s..s + (tw * 4) as usize]);
            }
            tiles.push(TileData {
                w: tw,
                h: th,
                px: t,
            });
        }
    }
    Level {
        w,
        h,
        cols,
        rows,
        tiles,
    }
}

fn build_pyramid(w: u32, h: u32, px: Vec<u8>, tile: u32) -> Pyramid {
    let mut levels = Vec::new();
    let (mut cw, mut ch, mut cur) = (w, h, px);
    loop {
        levels.push(cut(cw, ch, &cur, tile));
        if cw <= tile && ch <= tile {
            break;
        }
        let (nw, nh, next) = half(cw, ch, &cur);
        cw = nw;
        ch = nh;
        cur = next;
    }
    Pyramid { tile, levels }
}

// ------------------------------------------------------------------------------------- GPU side

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Quad {
    /// NDC rect: x0, y0, x1, y1
    pos: [f32; 4],
}

const SHADER: &str = r#"
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) r: vec4<f32>) -> Out {
    var c = array<vec2<f32>, 6>(vec2(0.,0.), vec2(1.,0.), vec2(0.,1.), vec2(0.,1.), vec2(1.,0.), vec2(1.,1.));
    let k = c[i];
    var o: Out;
    o.pos = vec4(mix(r.x, r.z, k.x), mix(r.y, r.w, k.y), 0.0, 1.0);
    o.uv = k;
    return o;
}
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
@fragment fn fs(i: Out) -> @location(0) vec4<f32> { return textureSample(t, s, i.uv); }
"#;

struct GpuTile {
    bind: wgpu::BindGroup,
    bytes: u64,
    last_used: u64,
}

/// Lives in iced's primitive storage for the whole app lifetime.
pub struct TilePipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    tex_format: wgpu::TextureFormat,
    quads: wgpu::Buffer,
    quad_cap: u64,
    tiles: HashMap<(u32, u32), GpuTile>, // (level, index)
    vram: u64,
    frame: u64,
    /// Per frame: which resident tiles to draw, in order (coarse first).
    draw_list: Vec<(u32, u32)>,
}

impl shader::Pipeline for TilePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tiles"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tile"),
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
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tiles"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tiles"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Quad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array!(0 => Float32x4),
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let quad_cap = 1024;
        let quads = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile quads"),
            size: quad_cap * std::mem::size_of::<Quad>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tex_format = if format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        Self {
            pipeline,
            layout,
            sampler,
            tex_format,
            quads,
            quad_cap,
            tiles: HashMap::new(),
            vram: 0,
            frame: 0,
            draw_list: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct View {
    /// Screen px per image px.
    zoom: f32,
    /// Image point shown at the widget centre.
    cx: f32,
    cy: f32,
}

#[derive(Debug)]
pub struct TilePrimitive {
    pyr: Arc<PyramidHandle>,
    view: View,
}

pub struct PyramidHandle {
    pyr: Pyramid,
    vram_budget: u64,
    uploads_per_frame: usize,
    pending: AtomicBool,
    resident_mb: AtomicU64,
    prepare_us: AtomicU64,
}

impl std::fmt::Debug for PyramidHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PyramidHandle")
    }
}

impl shader::Primitive for TilePrimitive {
    type Pipeline = TilePipeline;

    fn prepare(
        &self,
        p: &mut TilePipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        let t0 = Instant::now();
        p.frame += 1;
        p.draw_list.clear();
        let pyr = &self.pyr.pyr;
        let v = self.view;
        let tile = pyr.tile as f32;
        let coarsest = (pyr.levels.len() - 1) as u32;
        // Level whose pixels are >= 1 screen px: floor(log2(1/zoom)).
        let want = ((1.0 / v.zoom).log2().floor().max(0.0) as u32).min(coarsest);

        // Visible image rect (level-0 px).
        let (hw, hh) = (bounds.width / 2.0 / v.zoom, bounds.height / 2.0 / v.zoom);
        let vis = (v.cx - hw, v.cy - hh, v.cx + hw, v.cy + hh);

        let mut quads: Vec<Quad> = Vec::new();
        let mut uploads = 0usize;
        let mut pending = false;
        for level in [coarsest, want] {
            if level == coarsest && level == want && !quads.is_empty() {
                break;
            }
            let lv = &pyr.levels[level as usize];
            let scale = (1u32 << level) as f32; // level px -> level-0 px
            let (c0, r0) = (
                ((vis.0 / scale) / tile).floor().max(0.0) as u32,
                ((vis.1 / scale) / tile).floor().max(0.0) as u32,
            );
            let (c1, r1) = (
                (((vis.2 / scale) / tile).ceil() as u32).min(lv.cols),
                (((vis.3 / scale) / tile).ceil() as u32).min(lv.rows),
            );
            for r in r0..r1 {
                for c in c0..c1 {
                    let idx = r * lv.cols + c;
                    let key = (level, idx);
                    if !p.tiles.contains_key(&key) {
                        if uploads >= self.pyr.uploads_per_frame && level != coarsest {
                            pending = true;
                            continue;
                        }
                        uploads += 1;
                        let td = &lv.tiles[idx as usize];
                        let tex = device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("tile"),
                            size: wgpu::Extent3d {
                                width: td.w,
                                height: td.h,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: p.tex_format,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        });
                        queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &tex,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            &td.px,
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(td.w * 4),
                                rows_per_image: Some(td.h),
                            },
                            wgpu::Extent3d {
                                width: td.w,
                                height: td.h,
                                depth_or_array_layers: 1,
                            },
                        );
                        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("tile"),
                            layout: &p.layout,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: wgpu::BindingResource::TextureView(&view),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 1,
                                    resource: wgpu::BindingResource::Sampler(&p.sampler),
                                },
                            ],
                        });
                        let bytes = (td.w * td.h * 4) as u64;
                        p.vram += bytes;
                        p.tiles.insert(
                            key,
                            GpuTile {
                                bind,
                                bytes,
                                last_used: 0,
                            },
                        );
                    }
                    if let Some(t) = p.tiles.get_mut(&key) {
                        t.last_used = p.frame;
                    }
                    // Tile rect in level-0 px -> widget px -> NDC (viewport == widget bounds).
                    let td = &lv.tiles[idx as usize];
                    let x0 = c as f32 * tile * scale;
                    let y0 = r as f32 * tile * scale;
                    let x1 = x0 + td.w as f32 * scale;
                    let y1 = y0 + td.h as f32 * scale;
                    let sx = |x: f32| {
                        ((x - v.cx) * v.zoom + bounds.width / 2.0) / bounds.width * 2.0 - 1.0
                    };
                    let sy = |y: f32| {
                        1.0 - ((y - v.cy) * v.zoom + bounds.height / 2.0) / bounds.height * 2.0
                    };
                    quads.push(Quad {
                        pos: [sx(x0), sy(y0), sx(x1), sy(y1)],
                    });
                    p.draw_list.push(key);
                }
            }
        }

        // LRU eviction over budget (never evict what this frame draws).
        if p.vram > self.pyr.vram_budget {
            let mut lru: Vec<((u32, u32), u64, u64)> = p
                .tiles
                .iter()
                .filter(|(k, t)| t.last_used != p.frame && k.0 != coarsest)
                .map(|(k, t)| (*k, t.last_used, t.bytes))
                .collect();
            lru.sort_by_key(|e| e.1);
            for (k, _, bytes) in lru {
                if p.vram <= self.pyr.vram_budget {
                    break;
                }
                p.tiles.remove(&k);
                p.vram -= bytes;
            }
        }

        if quads.len() as u64 > p.quad_cap {
            p.quad_cap = (quads.len() as u64).next_power_of_two();
            p.quads = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tile quads"),
                size: p.quad_cap * std::mem::size_of::<Quad>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !quads.is_empty() {
            queue.write_buffer(&p.quads, 0, bytemuck::cast_slice(&quads));
        }
        self.pyr.pending.store(pending, Ordering::Relaxed);
        self.pyr
            .resident_mb
            .store(p.vram / (1 << 20), Ordering::Relaxed);
        self.pyr
            .prepare_us
            .store(t0.elapsed().as_micros() as u64, Ordering::Relaxed);
    }

    fn draw(&self, p: &TilePipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&p.pipeline);
        pass.set_vertex_buffer(0, p.quads.slice(..));
        for (i, key) in p.draw_list.iter().enumerate() {
            if let Some(t) = p.tiles.get(key) {
                pass.set_bind_group(0, &t.bind, &[]);
                pass.draw(0..6, i as u32..i as u32 + 1);
            }
        }
        true
    }
}

// ------------------------------------------------------------------------------------- iced app

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Zoom {
        factor: f32,
        at: Point,
        size: (f32, f32),
    },
    Pan(f32, f32),
    Fit,
    Actual,
}

struct Program {
    pyr: Arc<PyramidHandle>,
    view: View,
}

#[derive(Default)]
struct DragState {
    last: Option<Point>,
}

impl shader::Program<Message> for Program {
    type State = DragState;
    type Primitive = TilePrimitive;

    fn update(
        &self,
        state: &mut DragState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let pos = cursor.position_in(bounds)?;
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 50.0,
                };
                Some(shader::Action::publish(Message::Zoom {
                    factor: 1.25f32.powf(y),
                    at: pos,
                    size: (bounds.width, bounds.height),
                }))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.last = cursor.position_in(bounds);
                state.last.map(|_| shader::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.last = None;
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let last = state.last?;
                state.last = Some(*position);
                Some(shader::Action::publish(Message::Pan(
                    position.x - last.x,
                    position.y - last.y,
                )))
            }
            Event::Window(iced::window::Event::RedrawRequested(_))
                if self.pyr.pending.load(Ordering::Relaxed) =>
            {
                Some(shader::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &DragState,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> TilePrimitive {
        TilePrimitive {
            pyr: self.pyr.clone(),
            view: self.view,
        }
    }
}

struct App {
    pyr: Arc<PyramidHandle>,
    view: View,
    window: (f32, f32),
    autopan: bool,
    exit_after: Option<usize>,
    json: Option<String>,
    start: Option<Instant>,
    last: Option<Instant>,
    intervals: Vec<f64>,
    prepare_us: Vec<u64>,
    proc_start: Instant,
}

impl App {
    fn fit(&mut self) {
        let lv = &self.pyr.pyr.levels[0];
        self.view = View {
            zoom: (self.window.0 / lv.w as f32).min(self.window.1 / lv.h as f32),
            cx: lv.w as f32 / 2.0,
            cy: lv.h as f32 / 2.0,
        };
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Frame(now) => {
                if let Some(last) = self.last {
                    self.intervals.push((now - last).as_secs_f64() * 1000.0);
                    self.prepare_us
                        .push(self.pyr.prepare_us.load(Ordering::Relaxed));
                }
                if self.last.is_none() {
                    // Approximate: the first RedrawRequested after the window appears.
                    println!(
                        "PERF first_frame_ms={:.1}",
                        (now - self.proc_start).as_secs_f64() * 1000.0
                    );
                }
                self.last = Some(now);
                let start = *self.start.get_or_insert(now);
                if self.autopan {
                    // Zoom in and out between fit and 2x while orbiting: forces level changes,
                    // uploads and evictions.
                    let t = (now - start).as_secs_f32();
                    let lv = &self.pyr.pyr.levels[0];
                    let fit = (self.window.0 / lv.w as f32).min(self.window.1 / lv.h as f32);
                    let z = fit * (2.0 / fit).powf(0.5 - 0.5 * (t * 0.6).cos());
                    self.view = View {
                        zoom: z,
                        cx: lv.w as f32 * (0.5 + 0.35 * (t * 0.37).sin()),
                        cy: lv.h as f32 * (0.5 + 0.35 * (t * 0.23).cos()),
                    };
                }
                if let Some(n) = self.exit_after
                    && self.intervals.len() >= n + WARMUP
                {
                    report(
                        &self.intervals,
                        &self.prepare_us,
                        &self.pyr,
                        self.json.as_deref(),
                    );
                    return iced::exit();
                }
            }
            Message::Zoom { factor, at, size } => {
                let v = &mut self.view;
                // Keep the image point under the cursor fixed.
                let ix = v.cx + (at.x - size.0 / 2.0) / v.zoom;
                let iy = v.cy + (at.y - size.1 / 2.0) / v.zoom;
                v.zoom = (v.zoom * factor).clamp(0.01, 32.0);
                v.cx = ix - (at.x - size.0 / 2.0) / v.zoom;
                v.cy = iy - (at.y - size.1 / 2.0) / v.zoom;
            }
            Message::Pan(dx, dy) => {
                self.view.cx -= dx / self.view.zoom;
                self.view.cy -= dy / self.view.zoom;
            }
            Message::Fit => self.fit(),
            Message::Actual => self.view.zoom = 1.0,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        iced::widget::shader(Program {
            pyr: self.pyr.clone(),
            view: self.view,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        let frames = if self.autopan || self.exit_after.is_some() {
            iced::window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        };
        let keys = iced::keyboard::listen().filter_map(|e| match e {
            iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Character(c),
                ..
            } => match c.as_str() {
                "f" => Some(Message::Fit),
                "1" => Some(Message::Actual),
                _ => None,
            },
            _ => None,
        });
        Subscription::batch([frames, keys])
    }
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// Frames ignored at the start of a measured run (window mapping, pipeline creation, first uploads).
const WARMUP: usize = 30;

fn report(all: &[f64], prepare_us: &[u64], pyr: &PyramidHandle, json: Option<&str>) {
    let warm = WARMUP.min(all.len());
    let warmup_max = all[..warm].iter().cloned().fold(0.0, f64::max);
    let intervals = &all[warm..];
    let prepare_us = &prepare_us[warm..];
    let mut s = intervals.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = pct(&s, 0.5);
    let hitches = intervals.iter().filter(|&&d| d > 2.0 * p50).count();
    let mut pu: Vec<f64> = prepare_us.iter().map(|&u| u as f64 / 1000.0).collect();
    pu.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let out = serde_json::json!({
        "tool": "spike-images tiles",
        "os": std::env::consts::OS,
        "frames": intervals.len(),
        "warmup_frames": warm,
        "warmup_max_frame_ms": warmup_max,
        "frame_ms": {"p50": p50, "p95": pct(&s, 0.95), "p99": pct(&s, 0.99), "max": s.last().copied().unwrap_or(0.0)},
        "hitches_over_2_frames": hitches,
        "prepare_ms": {"p50": pct(&pu, 0.5), "p95": pct(&pu, 0.95), "p99": pct(&pu, 0.99)},
        "resident_vram_mb": pyr.resident_mb.load(Ordering::Relaxed),
        "tile": pyr.pyr.tile,
        "levels": pyr.pyr.levels.len(),
    });
    let text = serde_json::to_string_pretty(&out).unwrap();
    println!("{text}");
    if let Some(p) = json {
        std::fs::write(p, text).expect("write json");
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() -> iced::Result {
    let proc_start = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1).filter(|a| !a.starts_with("--")).cloned() else {
        eprintln!(
            "usage: tiles <image> [--tile 512] [--vram-mb 512] [--bench-pyramid] [--autopan] [--exit-after N] [--json out]"
        );
        std::process::exit(2);
    };
    let tile: u32 = arg(&args, "--tile")
        .and_then(|s| s.parse().ok())
        .unwrap_or(512);
    let vram_mb: u64 = arg(&args, "--vram-mb")
        .and_then(|s| s.parse().ok())
        .unwrap_or(512);

    let t = Instant::now();
    let (w, h, px) = decode(&path);
    let decode_ms = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let pyr = build_pyramid(w, h, px, tile);
    let pyramid_ms = t.elapsed().as_secs_f64() * 1000.0;
    let cpu_mb: usize = pyr
        .levels
        .iter()
        .flat_map(|l| &l.tiles)
        .map(|t| t.px.len())
        .sum::<usize>()
        >> 20;
    if args.iter().any(|a| a == "--bench-pyramid") {
        println!(
            "{}",
            serde_json::json!({
                "file": path, "w": w, "h": h, "tile": tile, "levels": pyr.levels.len(),
                "tiles": pyr.levels.iter().map(|l| l.tiles.len()).sum::<usize>(),
                "decode_ms": decode_ms, "pyramid_ms": pyramid_ms, "pyramid_cpu_mb": cpu_mb,
            })
        );
        return Ok(());
    }
    println!("PERF decode_ms={decode_ms:.1}\nPERF pyramid_ms={pyramid_ms:.1}");
    eprintln!(
        "decoded {w}x{h} in {decode_ms:.0} ms, pyramid ({} levels, {cpu_mb} MB) in {pyramid_ms:.0} ms",
        pyr.levels.len()
    );

    let handle = Arc::new(PyramidHandle {
        pyr,
        vram_budget: vram_mb << 20,
        uploads_per_frame: 8,
        pending: AtomicBool::new(false),
        resident_mb: AtomicU64::new(0),
        prepare_us: AtomicU64::new(0),
    });
    let autopan = args.iter().any(|a| a == "--autopan");
    let exit_after = arg(&args, "--exit-after").and_then(|s| s.parse().ok());
    let json = arg(&args, "--json");
    let window = (1600.0f32, 900.0f32);
    let boot = move || {
        let mut app = App {
            pyr: handle.clone(),
            view: View {
                zoom: 1.0,
                cx: 0.0,
                cy: 0.0,
            },
            window,
            autopan,
            exit_after,
            json: json.clone(),
            start: None,
            last: None,
            intervals: Vec::new(),
            prepare_us: Vec::new(),
            proc_start,
        };
        app.fit();
        app
    };
    iced::application(boot, App::update, App::view)
        .subscription(App::subscription)
        .title("Lucidra spike — tiles")
        .window_size(iced::Size::new(window.0, window.1))
        .run()
}
