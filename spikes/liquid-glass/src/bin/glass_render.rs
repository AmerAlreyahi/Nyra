//! Headless renderer: draws Lucidra chrome as Liquid Glass (and as today's flat panel) over
//! procedural media offscreen, saves PNGs, checks contrast and measures the cost.
//!
//! cargo run --release --bin glass-render -- [--out results] [--scales 1,2] [--measure]
//!     [--iters 30] [--no-png]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use liquid_glass_spike::backdrop::{self, Backdrop, Scene};
use liquid_glass_spike::chrome;
use liquid_glass_spike::glass::renderer::{Frame, GlassRect, Renderer};
use liquid_glass_spike::gpu::{self, Gpu};
use liquid_glass_spike::overlay::{self, Image};

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Beach "video" frame time used for the stills.
const VIDEO_T: f32 = 12.0;

struct Args {
    out: PathBuf,
    scales: Vec<u32>,
    measure: bool,
    iters: usize,
    png: bool,
}

fn args() -> Args {
    let mut a = Args {
        out: PathBuf::from("results"),
        scales: vec![1, 2],
        measure: false,
        iters: 30,
        png: true,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" => a.out = PathBuf::from(it.next().expect("--out DIR")),
            "--scales" => {
                a.scales = it
                    .next()
                    .expect("--scales 1,2")
                    .split(',')
                    .map(|s| s.parse().expect("scale"))
                    .collect()
            }
            "--measure" => a.measure = true,
            "--iters" => a.iters = it.next().expect("--iters N").parse().expect("N"),
            "--no-png" => a.png = false,
            other => panic!("unknown argument {other}"),
        }
    }
    a
}

struct Ctx {
    gpu: Gpu,
    backdrop: Backdrop,
    renderer: Renderer,
    content: wgpu::Texture,
    content_view: wgpu::TextureView,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    size: (u32, u32),
    scale: f32,
    /// Draw `media::SCRIM_BOTTOM` into the media (today's flat design uses it; glass does not).
    scrim: bool,
}

impl Ctx {
    fn new(gpu: Gpu, scale: u32) -> Self {
        let size = (chrome::W as u32 * scale, chrome::H as u32 * scale);
        let backdrop = Backdrop::new(&gpu.device);
        let t0 = Instant::now();
        let renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        println!(
            "glass pipelines created in {:.1} ms (WGSL -> backend compile, once, lazily on first use)",
            t0.elapsed().as_secs_f64() * 1000.0
        );
        let content = backdrop::content_texture(&gpu.device, size);
        let target = gpu::target_texture(&gpu.device, size, TARGET_FORMAT);
        Self {
            content_view: content.create_view(&Default::default()),
            target_view: target.create_view(&Default::default()),
            content,
            target,
            gpu,
            backdrop,
            renderer,
            size,
            scale: scale as f32,
            scrim: false,
        }
    }

    /// One frame: optional backdrop redraw, then content (+ glass) into the target.
    fn draw(&mut self, scene: Option<(Scene, f32)>, shapes: &[GlassRect], content_changed: bool) {
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        if let Some((scene, t)) = scene {
            self.backdrop
                .prepare(&self.gpu.queue, self.size, self.scale, scene, t, self.scrim);
            self.backdrop.encode(&mut enc, &self.content_view);
        }
        let frame = Frame {
            content: &self.content_view,
            content_key: 1,
            size: self.size,
            scale: self.scale,
            content_changed,
        };
        self.renderer.prepare(
            &self.gpu.device,
            &self.gpu.queue,
            &frame,
            shapes,
            &chrome::appearance(),
            0.0,
        );
        self.renderer.encode(&mut enc, &self.target_view, true);
        self.gpu.queue.submit([enc.finish()]);
        gpu::wait(&self.gpu.device);
    }
}

/// Wall time per frame (encode + submit + wait). `min` is the statistic used for costs: on a
/// shared CPU (lavapipe runs on the same cores as everything else) it is the least disturbed.
struct Stats {
    min: f64,
    median: f64,
    p95: f64,
}

fn stats(mut v: Vec<f64>) -> Stats {
    v.sort_by(f64::total_cmp);
    Stats {
        min: v[0],
        median: v[v.len() / 2],
        p95: v[(v.len() * 95 / 100).min(v.len() - 1)],
    }
}

fn time(
    ctx: &mut Ctx,
    iters: usize,
    scene: Option<(Scene, f32)>,
    shapes: &[GlassRect],
    content_changed: bool,
) -> Stats {
    for i in 0..3 {
        ctx.draw(
            scene.map(|(s, t)| (s, t + i as f32 * 0.033)),
            shapes,
            content_changed,
        );
    }
    let mut v = Vec::with_capacity(iters);
    for i in 0..iters {
        let t0 = Instant::now();
        ctx.draw(
            scene.map(|(s, t)| (s, t + i as f32 * 0.033)),
            shapes,
            content_changed,
        );
        v.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    stats(v)
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).expect("create out dir");
    let mut json = String::from("{\n");
    let mut report = String::new();
    let mut first = true;
    for &scale in &a.scales {
        let gpu = match gpu::headless() {
            Ok(g) => g,
            Err(e) => {
                eprintln!("glass-render: {e}");
                std::process::exit(2);
            }
        };
        if first {
            println!(
                "adapter: {} ({:?}, {:?}, driver {} {})",
                gpu.info.name,
                gpu.info.device_type,
                gpu.info.backend,
                gpu.info.driver,
                gpu.info.driver_info
            );
            let _ = writeln!(
                json,
                "  \"adapter\": \"{} ({:?}, {:?})\",",
                gpu.info.name, gpu.info.device_type, gpu.info.backend
            );
            first = false;
        }
        let mut ctx = Ctx::new(gpu, scale);
        let (w, h) = ctx.size;
        let tag = format!("{w}x{h}");
        let shapes = chrome::glass_shapes();
        let items = chrome::overlay();

        if a.png {
            for scene in [Scene::Alpine, Scene::Night, Scene::Beach] {
                let t = if scene == Scene::Beach { VIDEO_T } else { 0.0 };
                // Glass.
                ctx.draw(Some((scene, t)), &shapes, true);
                let mut img = gpu::read_rgba(&ctx.gpu, &ctx.target);
                let glass_c: Vec<_> = chrome::contrast_regions()
                    .into_iter()
                    .map(|(n, r)| (n, overlay::contrast(&img, r, ctx.scale)))
                    .collect();
                overlay::draw_overlay(&mut img, &items, ctx.scale);
                save(
                    &a,
                    &img,
                    &format!("glass-{}-{tag}.png", scene.name()),
                    scale,
                );
                // Flat (today): same media under SCRIM_BOTTOM, `fixed::GLASS` panels.
                ctx.scrim = true;
                ctx.draw(Some((scene, t)), &[], true);
                ctx.scrim = false;
                let mut flat = gpu::read_rgba(&ctx.gpu, &ctx.content);
                overlay::draw_flat(&mut flat, &shapes, ctx.scale);
                let flat_c: Vec<_> = chrome::contrast_regions()
                    .into_iter()
                    .map(|(n, r)| (n, overlay::contrast(&flat, r, ctx.scale)))
                    .collect();
                overlay::draw_overlay(&mut flat, &items, ctx.scale);
                save(
                    &a,
                    &flat,
                    &format!("flat-{}-{tag}.png", scene.name()),
                    scale,
                );
                for ((name, g), (_, f)) in glass_c.iter().zip(&flat_c) {
                    let line = format!(
                        "contrast {tag} {:<6} {:<8} glass median {:>5.1}:1 worst(p95) {:>5.1}:1 | flat median {:>5.1}:1 worst {:>5.1}:1",
                        scene.name(),
                        name,
                        g.median,
                        g.worst,
                        f.median,
                        f.worst
                    );
                    println!("{line}");
                    let _ = writeln!(report, "{line}");
                    let _ = writeln!(
                        json,
                        "  \"contrast_{tag}_{}_{name}\": {{\"glass_median\": {:.2}, \"glass_worst\": {:.2}, \"flat_median\": {:.2}, \"flat_worst\": {:.2}}},",
                        scene.name(),
                        g.median,
                        g.worst,
                        f.median,
                        f.worst
                    );
                }
            }
        }

        if a.measure {
            let n = a.iters;
            let none: &[GlassRect] = &[];
            let video = Some((Scene::Beach, VIDEO_T));
            // Photo: content drawn once; per frame only content -> target + glass (blur cached).
            ctx.draw(Some((Scene::Alpine, 0.0)), none, true);
            let photo_base = time(&mut ctx, n, None, none, false);
            let photo_glass = time(&mut ctx, n, None, &shapes, false);
            // Video: content changes every frame (backdrop redraw stands in for a new frame).
            let video_base = time(&mut ctx, n, video, none, true);
            let video_glass = time(&mut ctx, n, video, &shapes, true);
            // CPU side of prepare (pack + upload), µs.
            let t0 = Instant::now();
            for _ in 0..200 {
                let f = Frame {
                    content: &ctx.content_view,
                    content_key: 1,
                    size: ctx.size,
                    scale: ctx.scale,
                    content_changed: true,
                };
                ctx.renderer.prepare(
                    &ctx.gpu.device,
                    &ctx.gpu.queue,
                    &f,
                    &shapes,
                    &chrome::appearance(),
                    0.0,
                );
            }
            let cpu_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;
            let vram = ctx.renderer.gpu_bytes();
            let content_bytes = u64::from(w) * u64::from(h) * 4;
            let levels = ctx.renderer.pyramid_levels();
            let mut lines = vec![
                format!(
                    "== {tag} (software rasterizer: lavapipe; real GPUs are 10-100x faster) =="
                ),
                format!(
                    "photo  baseline (content->frame copy)      min {:7.2} ms  median {:7.2}  p95 {:7.2}",
                    photo_base.min, photo_base.median, photo_base.p95
                ),
                format!(
                    "photo  + glass (3 shapes, blur cached)     min {:7.2} ms  median {:7.2}  p95 {:7.2}  => glass {:+.2} ms (min-min)",
                    photo_glass.min,
                    photo_glass.median,
                    photo_glass.p95,
                    photo_glass.min - photo_base.min
                ),
                format!(
                    "video  baseline (new frame + copy)         min {:7.2} ms  median {:7.2}  p95 {:7.2}",
                    video_base.min, video_base.median, video_base.p95
                ),
                format!(
                    "video  + glass (3 shapes, blur rebuilt)    min {:7.2} ms  median {:7.2}  p95 {:7.2}  => glass {:+.2} ms (min-min)",
                    video_glass.min,
                    video_glass.median,
                    video_glass.p95,
                    video_glass.min - video_base.min
                ),
                format!("cpu prepare (pack+upload)                  {cpu_us:.1} us/frame"),
                format!(
                    "passes: copy 1 + pyramid {levels} (only when content changes) + glass 1 (one instanced draw)"
                ),
                format!(
                    "vram: pyramid+buffers {:.1} MB, content texture {:.1} MB (only needed if media is not already a screen-sized texture)",
                    vram as f64 / 1e6,
                    content_bytes as f64 / 1e6
                ),
            ];
            let _ = writeln!(
                json,
                "  \"cost_{tag}\": {{\"photo_base_ms\": {:.3}, \"photo_glass_ms\": {:.3}, \"video_base_ms\": {:.3}, \"video_glass_ms\": {:.3}, \"cpu_prepare_us\": {cpu_us:.1}, \"pyramid_levels\": {levels}, \"glass_vram_bytes\": {vram}, \"content_bytes\": {content_bytes}}},",
                photo_base.min, photo_glass.min, video_base.min, video_glass.min
            );
            for count in [1usize, 3, 6, 12, 24] {
                let t = chrome::tiles(count);
                let p = time(&mut ctx, n, None, &t, false);
                let v = time(&mut ctx, n, video, &t, true);
                lines.push(format!(
                    "tiles {count:>2} x 200x120pt: photo {:+7.2} ms   video {:+7.2} ms (over baseline, min-min)",
                    p.min - photo_base.min,
                    v.min - video_base.min
                ));
                let _ = writeln!(
                    json,
                    "  \"tiles_{tag}_{count}\": {{\"photo_extra_ms\": {:.3}, \"video_extra_ms\": {:.3}}},",
                    p.min - photo_base.min,
                    v.min - video_base.min
                );
            }
            for l in &lines {
                println!("{l}");
                let _ = writeln!(report, "{l}");
            }
        }
    }
    json.push_str("  \"end\": true\n}\n");
    std::fs::write(a.out.join("report.json"), json).expect("write json");
    std::fs::write(a.out.join("report.txt"), report).expect("write report");
}

fn save(a: &Args, img: &Image, name: &str, scale: u32) {
    let path = a.out.join(name);
    img.save_png(&path).expect("save png");
    println!("wrote {}", path.display());
    if scale == 2 {
        // Detail crop of the toolbar and play button at 2x (full 2x frames are large).
        let l = chrome::layout();
        let (x, y) = (
            ((l.play.0 - 40.0) * 2.0) as u32,
            ((l.toolbar.1 - 70.0) * 2.0) as u32,
        );
        let crop = img.crop(x, y, 1400, img.h - y);
        let crop_name = name.replace(".png", "-crop.png");
        crop.save_png(&a.out.join(&crop_name)).expect("save crop");
        println!("wrote {}", a.out.join(crop_name).display());
    }
}
