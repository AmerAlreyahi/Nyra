//! Spike C — virtualised library grid: iced 0.14 + wgpu shader widget. Throwaway code.
//!
//! 100k items (placeholders), up to 5k with real thumbnails. Only visible rows are drawn, in ONE
//! instanced draw call. Thumbnails stream through a texture-array atlas (256 px cells, LRU,
//! capacity --atlas-cells) fed by worker threads that decode JPEG thumbnail bytes (standing in
//! for the on-disk thumbnail cache, PLAN.md §6.3); requests that scrolled out of range are
//! cancelled before decoding (generation/range check, PLAN.md §4.2).
//!
//!   grid [--items 100000] [--thumbs 5000] [--thumbs-dir DIR] [--mode justified|square]
//!        [--atlas-cells 1024] [--uploads-per-frame 32]
//!        [--autoscroll [--speed 4000]] [--exit-after N] [--json out.json]
//!
//! With --exit-after N it measures N frames after 30 warm-up frames and prints JSON: frame-interval p50/p95/p99, hitches (> 2 frames),
//! prepare (CPU) time, uploads, evictions, cancelled decodes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Element, Event, Length, Rectangle, Subscription, Task};
use spike_grid::{Layout, Mode, sample_aspects};

const CELL: u32 = 256;
const LAYER: u32 = 4096;
const PER_LAYER: u32 = (LAYER / CELL) * (LAYER / CELL); // 256 cells per layer
const NO_LAYER: u32 = u32::MAX;
/// Frames ignored at the start of a measured run.
const WARMUP: usize = 30;

// ------------------------------------------------------------------------------ thumbnail feed

struct Ready {
    item: u32,
    w: u32,
    h: u32,
    px: Vec<u8>,
}

/// Shared between the render-side pipeline and the decode workers.
struct Feed {
    /// Encoded thumbnails (JPEG bytes, long edge <= 256), indexed by source id.
    sources: Vec<Vec<u8>>,
    /// Which items have a real thumbnail: every `stride`-th item, up to `thumbs`.
    stride: u32,
    thumbs: u32,
    req_tx: Mutex<mpsc::Sender<u32>>,
    ready: Mutex<Vec<Ready>>,
    /// Current wanted item range (lo, hi); workers drop requests outside it (cancellation).
    lo: AtomicUsize,
    hi: AtomicUsize,
    decoded: AtomicU64,
    cancelled: AtomicU64,
}

impl Feed {
    fn has_thumb(&self, item: u32) -> bool {
        item.is_multiple_of(self.stride) && item / self.stride < self.thumbs
    }
}

fn start_workers(feed: &Arc<Feed>, rx: mpsc::Receiver<u32>) {
    let rx = Arc::new(Mutex::new(rx));
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .saturating_sub(1)
        .max(1);
    for _ in 0..n {
        let (feed, rx) = (feed.clone(), rx.clone());
        std::thread::spawn(move || {
            loop {
                let item = match rx.lock().unwrap().recv() {
                    Ok(i) => i,
                    Err(_) => return,
                };
                let (lo, hi) = (
                    feed.lo.load(Ordering::Relaxed),
                    feed.hi.load(Ordering::Relaxed),
                );
                if (item as usize) < lo || (item as usize) >= hi {
                    feed.cancelled.fetch_add(1, Ordering::Relaxed);
                    // Tell the pipeline it may request this item again later.
                    feed.ready.lock().unwrap().push(Ready {
                        item,
                        w: 0,
                        h: 0,
                        px: Vec::new(),
                    });
                    continue;
                }
                let src = &feed.sources[(item / feed.stride) as usize % feed.sources.len()];
                let img = image::load_from_memory(src)
                    .expect("thumb decode")
                    .into_rgba8();
                feed.decoded.fetch_add(1, Ordering::Relaxed);
                feed.ready.lock().unwrap().push(Ready {
                    item,
                    w: img.width(),
                    h: img.height(),
                    px: img.into_raw(),
                });
            }
        });
    }
}

/// Encoded thumbnail sources: from a directory of images, or procedural.
fn load_sources(dir: Option<&str>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let encode = |img: image::RgbaImage| {
        let rgb = image::DynamicImage::ImageRgba8(img).into_rgb8();
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 82)
            .encode_image(&rgb)
            .expect("encode");
        buf
    };
    if let Some(dir) = dir {
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .map(|r| r.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        paths.sort();
        // Skip huge files: decoding a 96 MP fixture to make a 256 px thumb only slows startup.
        let small =
            |p: &std::path::PathBuf| p.metadata().map(|m| m.len() < 12 << 20).unwrap_or(false);
        for p in paths.into_iter().filter(small).take(256) {
            if let Ok(img) = image::open(&p) {
                out.push(encode(img.thumbnail(CELL, CELL).into_rgba8()));
            }
        }
        eprintln!("loaded {} thumbnail sources from {dir}", out.len());
    }
    if out.is_empty() {
        for k in 0..64u32 {
            let (w, h) = if k % 3 == 0 {
                (256, 192)
            } else if k % 3 == 1 {
                (192, 256)
            } else {
                (256, 144)
            };
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                let v = ((x ^ y) & 0x1f) as u8 * 3;
                image::Rgba([
                    (k * 37 % 200) as u8 + v / 2,
                    (x * 255 / w) as u8,
                    (y * 255 / h) as u8,
                    255,
                ])
            });
            out.push(encode(img));
        }
    }
    out
}

// ------------------------------------------------------------------------------ GPU pipeline

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4], // NDC x0 y0 x1 y1
    uv: [f32; 4],   // u0 v0 u1 v1 inside the layer
    layer: u32,
    color: u32, // placeholder RGBA8
}

const SHADER: &str = r#"
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) color: vec4<f32>,
};
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) r: vec4<f32>, @location(1) uv: vec4<f32>,
              @location(2) layer: u32, @location(3) color: u32) -> Out {
    var c = array<vec2<f32>, 6>(vec2(0.,0.), vec2(1.,0.), vec2(0.,1.), vec2(0.,1.), vec2(1.,0.), vec2(1.,1.));
    let k = c[i];
    var o: Out;
    o.pos = vec4(mix(r.x, r.z, k.x), mix(r.y, r.w, k.y), 0.0, 1.0);
    o.uv = vec2(mix(uv.x, uv.z, k.x), mix(uv.y, uv.w, k.y));
    o.layer = layer;
    o.color = unpack4x8unorm(color);
    return o;
}
@group(0) @binding(0) var atlas: texture_2d_array<f32>;
@group(0) @binding(1) var s: sampler;
@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    if (i.layer == 0xffffffffu) { return i.color; }
    return textureSample(atlas, s, i.uv, i.layer);
}
"#;

pub struct GridPipeline {
    pipeline: wgpu::RenderPipeline,
    atlas: wgpu::Texture,
    bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    cap: u64,
    count: u32,
    // atlas bookkeeping
    cells: u32,
    item_cell: HashMap<u32, u32>,
    cell_item: Vec<u32>,
    cell_used: Vec<u64>,
    cell_uv: Vec<[f32; 2]>, // used fraction (w, h) of each cell
    free: Vec<u32>,
    requested: std::collections::HashSet<u32>,
    frame: u64,
}

fn make_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat, cells: u32) -> GridPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("grid"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("grid"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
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
        label: Some("grid"),
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("grid"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array!(0 => Float32x4, 1 => Float32x4, 2 => Uint32, 3 => Uint32),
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
    let layers = cells.div_ceil(PER_LAYER).max(1);
    let tex_format = if format.is_srgb() {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let atlas = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("thumb atlas"),
        size: wgpu::Extent3d {
            width: LAYER,
            height: LAYER,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: tex_format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = atlas.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("grid"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let cap = 4096u64;
    let instances = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("grid instances"),
        size: cap * std::mem::size_of::<Instance>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let cells = layers * PER_LAYER;
    GridPipeline {
        pipeline,
        atlas,
        bind,
        instances,
        cap,
        count: 0,
        cells,
        item_cell: HashMap::new(),
        cell_item: vec![u32::MAX; cells as usize],
        cell_used: vec![0; cells as usize],
        cell_uv: vec![[0.0; 2]; cells as usize],
        free: (0..cells).rev().collect(),
        requested: Default::default(),
        frame: 0,
    }
}

/// Atlas size is a runtime option, but `Pipeline::new` has no access to app state: the pipeline
/// is created lazily inside `prepare` (first frame), and this wrapper holds it.
pub struct Lazy {
    format: wgpu::TextureFormat,
    inner: Option<GridPipeline>,
}

impl shader::Pipeline for Lazy {
    fn new(_device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Lazy {
            format,
            inner: None,
        }
    }
}

#[derive(Default)]
pub struct Stats {
    uploads: AtomicU64,
    evictions: AtomicU64,
    prepare_us: AtomicU64,
    instances: AtomicU64,
    atlas_cells: AtomicU64,
}

pub struct Shared {
    feed: Arc<Feed>,
    stats: Stats,
    atlas_cells: u32,
    uploads_per_frame: usize,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shared")
    }
}

#[derive(Debug)]
pub struct GridPrimitive {
    shared: Arc<Shared>,
    layout: Arc<Layout>,
    scroll: f32,
}

fn placeholder_color(i: u32) -> u32 {
    // Muted greys with a slight tint; RGBA8 little-endian for unpack4x8unorm.
    let v = 40 + (i.wrapping_mul(2654435761) >> 27);
    let (r, g, b) = (v, v + 4, v + 10);
    r | (g << 8) | (b << 16) | (255 << 24)
}

impl shader::Primitive for GridPrimitive {
    type Pipeline = Lazy;

    fn prepare(
        &self,
        lazy: &mut Lazy,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _vp: &Viewport,
    ) {
        let t0 = Instant::now();
        let format = lazy.format;
        let p = lazy
            .inner
            .get_or_insert_with(|| make_pipeline(device, format, self.shared.atlas_cells));
        p.frame += 1;
        let feed = &self.shared.feed;
        let l = &self.layout;

        // Visible range + one screen of margin each way for prefetch.
        let vis = l.visible(self.scroll, self.scroll + bounds.height);
        let want = l.visible(
            self.scroll - bounds.height,
            self.scroll + 2.0 * bounds.height,
        );
        feed.lo.store(want.start, Ordering::Relaxed);
        feed.hi.store(want.end, Ordering::Relaxed);

        // 1. Upload finished decodes (bounded per frame so a fling never stalls a frame).
        let ready: Vec<Ready> = {
            let mut r = feed.ready.lock().unwrap();
            let n = r.len().min(self.shared.uploads_per_frame);
            r.drain(..n).collect()
        };
        for t in ready {
            p.requested.remove(&t.item);
            if t.px.is_empty() || p.item_cell.contains_key(&t.item) {
                continue; // cancelled by a worker, or duplicate
            }
            let cell = if let Some(c) = p.free.pop() {
                c
            } else {
                // Evict the least recently drawn cell that is not visible this frame.
                let Some((c, _)) = p
                    .cell_used
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| **u != p.frame)
                    .min_by_key(|(_, u)| **u)
                else {
                    continue;
                };
                let c = c as u32;
                p.item_cell.remove(&p.cell_item[c as usize]);
                self.shared.stats.evictions.fetch_add(1, Ordering::Relaxed);
                c
            };
            let (layer, idx) = (cell / PER_LAYER, cell % PER_LAYER);
            let per_row = LAYER / CELL;
            let (cx, cy) = ((idx % per_row) * CELL, (idx / per_row) * CELL);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &p.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: cx,
                        y: cy,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &t.px,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(t.w * 4),
                    rows_per_image: Some(t.h),
                },
                wgpu::Extent3d {
                    width: t.w,
                    height: t.h,
                    depth_or_array_layers: 1,
                },
            );
            p.cell_item[cell as usize] = t.item;
            p.cell_used[cell as usize] = p.frame;
            p.cell_uv[cell as usize] = [t.w as f32 / CELL as f32, t.h as f32 / CELL as f32];
            p.item_cell.insert(t.item, cell);
            self.shared.stats.uploads.fetch_add(1, Ordering::Relaxed);
        }

        // 2. Request missing thumbnails: visible first, then the prefetch margin.
        if let Ok(tx) = feed.req_tx.lock() {
            for i in vis.clone().chain(want.clone()) {
                let i = i as u32;
                if feed.has_thumb(i) && !p.item_cell.contains_key(&i) && p.requested.insert(i) {
                    let _ = tx.send(i);
                }
            }
        }

        // 3. Instances for visible items only.
        let mut inst = Vec::with_capacity(vis.len());
        let (bw, bh) = (bounds.width, bounds.height);
        for i in vis {
            let r = l.rects[i];
            let y = r.y - self.scroll;
            let rect = [
                r.x / bw * 2.0 - 1.0,
                1.0 - y / bh * 2.0,
                (r.x + r.w) / bw * 2.0 - 1.0,
                1.0 - (y + r.h) / bh * 2.0,
            ];
            let item = i as u32;
            let (layer, uv) = match p.item_cell.get(&item) {
                Some(&c) => {
                    p.cell_used[c as usize] = p.frame;
                    let (layer, idx) = (c / PER_LAYER, c % PER_LAYER);
                    let per_row = LAYER / CELL;
                    let (u0, v0) = (
                        (idx % per_row) as f32 * CELL as f32 / LAYER as f32,
                        (idx / per_row) as f32 * CELL as f32 / LAYER as f32,
                    );
                    let [fw, fh] = p.cell_uv[c as usize];
                    // Thumbnails are letterboxed in their cell; the layout aspect may differ
                    // slightly from the thumb's (spike: stretch, real app: crop to fill).
                    (
                        layer,
                        [
                            u0,
                            v0,
                            u0 + fw * CELL as f32 / LAYER as f32,
                            v0 + fh * CELL as f32 / LAYER as f32,
                        ],
                    )
                }
                None => (NO_LAYER, [0.0; 4]),
            };
            inst.push(Instance {
                rect,
                uv,
                layer,
                color: placeholder_color(item),
            });
        }
        if inst.len() as u64 > p.cap {
            p.cap = (inst.len() as u64).next_power_of_two();
            p.instances = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid instances"),
                size: p.cap * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !inst.is_empty() {
            queue.write_buffer(&p.instances, 0, bytemuck::cast_slice(&inst));
        }
        p.count = inst.len() as u32;
        let s = &self.shared.stats;
        s.instances.store(inst.len() as u64, Ordering::Relaxed);
        s.atlas_cells.store(p.cells as u64, Ordering::Relaxed);
        s.prepare_us
            .store(t0.elapsed().as_micros() as u64, Ordering::Relaxed);
    }

    fn draw(&self, lazy: &Lazy, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(p) = &lazy.inner else { return true };
        if p.count > 0 {
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &p.bind, &[]);
            pass.set_vertex_buffer(0, p.instances.slice(..));
            pass.draw(0..6, 0..p.count);
        }
        true
    }
}

// ------------------------------------------------------------------------------ iced app

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Scroll(f32),
    Resized(f32, f32),
}

struct Program {
    shared: Arc<Shared>,
    layout: Arc<Layout>,
    scroll: f32,
}

impl shader::Program<Message> for Program {
    type State = ();
    type Primitive = GridPrimitive;

    fn update(
        &self,
        _s: &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => -y * 120.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y,
                };
                Some(shader::Action::publish(Message::Scroll(dy)))
            }
            Event::Window(iced::window::Event::RedrawRequested(_)) => {
                if (bounds.width - self.layout.width).abs() > 0.5 {
                    Some(shader::Action::publish(Message::Resized(
                        bounds.width,
                        bounds.height,
                    )))
                } else if !self.shared.feed.ready.lock().unwrap().is_empty() {
                    // Keep drawing while decoded thumbnails wait for upload.
                    Some(shader::Action::request_redraw())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn draw(&self, _s: &(), _c: mouse::Cursor, _b: Rectangle) -> GridPrimitive {
        GridPrimitive {
            shared: self.shared.clone(),
            layout: self.layout.clone(),
            scroll: self.scroll,
        }
    }
}

struct App {
    shared: Arc<Shared>,
    aspects: Arc<Vec<f32>>,
    layout: Arc<Layout>,
    view_h: f32,
    scroll: f32,
    autoscroll: Option<f32>, // px/s
    dir: f32,
    exit_after: Option<usize>,
    json: Option<String>,
    last: Option<Instant>,
    intervals: Vec<f64>,
    prepare_us: Vec<u64>,
    relayout_ms: Vec<f64>,
    proc_start: Instant,
}

impl App {
    fn clamp(&mut self) {
        self.scroll = self
            .scroll
            .clamp(0.0, (self.layout.height - self.view_h).max(0.0));
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Scroll(dy) => {
                self.scroll += dy;
                self.clamp();
            }
            Message::Resized(w, h) => {
                let t = Instant::now();
                let mut l = (*self.layout).clone();
                l.relayout(&self.aspects, w);
                self.relayout_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                // Keep the same fraction of the list at the top.
                let frac = if self.layout.height > 0.0 {
                    self.scroll / self.layout.height
                } else {
                    0.0
                };
                self.layout = Arc::new(l);
                self.view_h = h;
                self.scroll = frac * self.layout.height;
                self.clamp();
            }
            Message::Frame(now) => {
                if let Some(last) = self.last {
                    let dt = (now - last).as_secs_f64();
                    self.intervals.push(dt * 1000.0);
                    self.prepare_us
                        .push(self.shared.stats.prepare_us.load(Ordering::Relaxed));
                    if let Some(speed) = self.autoscroll {
                        self.scroll += self.dir * speed * dt as f32;
                        let max = (self.layout.height - self.view_h).max(0.0);
                        if self.scroll >= max || self.scroll <= 0.0 {
                            self.dir = -self.dir;
                        }
                        self.clamp();
                    }
                } else {
                    println!(
                        "PERF first_frame_ms={:.1}",
                        (now - self.proc_start).as_secs_f64() * 1000.0
                    );
                }
                self.last = Some(now);
                if let Some(n) = self.exit_after
                    && self.intervals.len() >= n + WARMUP
                {
                    self.report();
                    return iced::exit();
                }
            }
        }
        Task::none()
    }

    fn report(&self) {
        let pct = |v: &[f64], p: f64| {
            if v.is_empty() {
                0.0
            } else {
                v[((v.len() - 1) as f64 * p).round() as usize]
            }
        };
        // Stats over the N frames after a warm-up (window mapping, pipeline creation, first uploads).
        let warm = WARMUP.min(self.intervals.len());
        let warmup_max = self.intervals[..warm].iter().cloned().fold(0.0, f64::max);
        let intervals = &self.intervals[warm..];
        let mut s = intervals.to_vec();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = pct(&s, 0.5);
        let hitches = intervals.iter().filter(|&&d| d > 2.0 * p50).count();
        let mut pu: Vec<f64> = self.prepare_us[warm..]
            .iter()
            .map(|&u| u as f64 / 1000.0)
            .collect();
        pu.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let st = &self.shared.stats;
        let f = &self.shared.feed;
        let out = serde_json::json!({
            "tool": "spike-grid grid",
            "os": std::env::consts::OS,
            "items": self.layout.rects.len(),
            "mode": format!("{:?}", self.layout.mode),
            "thumbs": f.thumbs,
            "autoscroll_px_s": self.autoscroll,
            "frames": intervals.len(),
            "warmup_frames": warm,
            "warmup_max_frame_ms": warmup_max,
            "frame_ms": {"p50": p50, "p95": pct(&s, 0.95), "p99": pct(&s, 0.99), "max": s.last().copied().unwrap_or(0.0)},
            "hitches_over_2_frames": hitches,
            "prepare_ms": {"p50": pct(&pu, 0.5), "p95": pct(&pu, 0.95), "p99": pct(&pu, 0.99)},
            "relayout_ms": self.relayout_ms,
            "uploads": st.uploads.load(Ordering::Relaxed),
            "evictions": st.evictions.load(Ordering::Relaxed),
            "decoded": f.decoded.load(Ordering::Relaxed),
            "cancelled": f.cancelled.load(Ordering::Relaxed),
            "atlas_cells": st.atlas_cells.load(Ordering::Relaxed),
            "last_instances": st.instances.load(Ordering::Relaxed),
        });
        let text = serde_json::to_string_pretty(&out).unwrap();
        println!("{text}");
        if let Some(p) = &self.json {
            std::fs::write(p, &text).expect("write json");
        }
    }

    fn view(&self) -> Element<'_, Message> {
        iced::widget::shader(Program {
            shared: self.shared.clone(),
            layout: self.layout.clone(),
            scroll: self.scroll,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.autoscroll.is_some() || self.exit_after.is_some() {
            iced::window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        }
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
    let num = |name: &str, d: u32| arg(&args, name).and_then(|s| s.parse().ok()).unwrap_or(d);
    let items = num("--items", 100_000);
    let thumbs = num("--thumbs", 5_000).min(items);
    let atlas_cells = num("--atlas-cells", 1024);
    let uploads_per_frame = num("--uploads-per-frame", 32) as usize;
    let mode = match arg(&args, "--mode").as_deref() {
        Some("square") => Mode::Square { cell: 180.0 },
        _ => Mode::Justified { row_h: 220.0 },
    };
    let autoscroll = args.iter().any(|a| a == "--autoscroll").then(|| {
        arg(&args, "--speed")
            .and_then(|s| s.parse().ok())
            .unwrap_or(4000.0f32)
    });
    let exit_after: Option<usize> = arg(&args, "--exit-after").and_then(|s| s.parse().ok());
    let json = arg(&args, "--json");

    let t = Instant::now();
    let sources = load_sources(arg(&args, "--thumbs-dir").as_deref());
    eprintln!(
        "{} thumbnail sources ready in {:.0} ms",
        sources.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    let (tx, rx) = mpsc::channel();
    let feed = Arc::new(Feed {
        sources,
        stride: (items / thumbs.max(1)).max(1),
        thumbs,
        req_tx: Mutex::new(tx),
        ready: Mutex::new(Vec::new()),
        lo: AtomicUsize::new(0),
        hi: AtomicUsize::new(0),
        decoded: AtomicU64::new(0),
        cancelled: AtomicU64::new(0),
    });
    start_workers(&feed, rx);
    let shared = Arc::new(Shared {
        feed,
        stats: Stats::default(),
        atlas_cells,
        uploads_per_frame,
    });
    let aspects = Arc::new(sample_aspects(items as usize, 0x5eed));
    let (ww, wh) = (1600.0f32, 1000.0f32);
    let t = Instant::now();
    let layout = Arc::new(Layout::new(&aspects, mode, ww, 4.0));
    eprintln!(
        "layout of {items} items: {:.1} ms, {:.0} px tall",
        t.elapsed().as_secs_f64() * 1000.0,
        layout.height
    );

    let boot = move || App {
        shared: shared.clone(),
        aspects: aspects.clone(),
        layout: layout.clone(),
        view_h: wh,
        scroll: 0.0,
        autoscroll,
        dir: 1.0,
        exit_after,
        json: json.clone(),
        last: None,
        intervals: Vec::new(),
        prepare_us: Vec::new(),
        relayout_ms: Vec::new(),
        proc_start,
    };
    iced::application(boot, App::update, App::view)
        .subscription(App::subscription)
        .title("Lucidra spike — grid")
        .window_size(iced::Size::new(ww, wh))
        .run()
}
