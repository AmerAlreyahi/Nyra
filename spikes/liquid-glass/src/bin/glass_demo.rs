//! Windowed demo: Lucidra's viewer chrome as Liquid Glass inside iced 0.14 (wgpu 27).
//!
//! cargo run --release --bin glass-demo -- [--flat] [--backdrop photo|video|gradient]
//!     [--measure [SECS]] [--exit-after SECS] [--screenshot PATH.png]
//!
//! Keys: G toggles Glass/Flat, B cycles the backdrop, Esc quits. Buttons top-left do the same.
//! `--measure` runs SECS (default 8) with glass and SECS flat over the current backdrop and
//! prints frame-time stats for both, then exits.
//!
//! How it is drawn: one `shader` widget fills the window. Its primitive renders the media
//! (procedural here; in Lucidra the decoded image or mpv frame) into an offscreen content
//! texture, copies it to the frame and draws the glass over it (liquid-rust's passes, ported to
//! wgpu 27). Labels and icons are an iced `canvas` stacked on top, so they are never refracted.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use iced::widget::canvas::{self, Cache, Frame, Geometry, Path};
use iced::widget::shader::{self, Viewport};
use iced::widget::{button, column, container, row, stack, text};
use iced::{
    Color, Element, Font, Length, Point, Rectangle, Size, Subscription, Task, Theme, keyboard,
    mouse, window,
};

use liquid_glass_spike::backdrop::{self, Backdrop, Scene};
use liquid_glass_spike::chrome::{self, Item};
use liquid_glass_spike::glass::renderer::{Corner, Frame as GlassFrame, GlassRect, Renderer};
use liquid_glass_spike::overlay::{INTER, LUCIDE};

#[derive(Clone, Debug)]
struct Args {
    glass: bool,
    scene: Scene,
    measure: Option<f32>,
    exit_after: Option<f32>,
    screenshot: Option<std::path::PathBuf>,
}

fn args() -> Args {
    let mut a = Args {
        glass: true,
        scene: Scene::Alpine,
        measure: None,
        exit_after: None,
        screenshot: None,
    };
    let mut backdrop_given = false;
    let mut it = std::env::args().skip(1).peekable();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--flat" => a.glass = false,
            "--backdrop" => {
                backdrop_given = true;
                a.scene = match it.next().as_deref() {
                    Some("photo") => Scene::Alpine,
                    Some("night") => Scene::Night,
                    Some("video") => Scene::Beach,
                    Some("gradient") => Scene::Gradient,
                    other => panic!("--backdrop photo|night|video|gradient, got {other:?}"),
                }
            }
            "--measure" => {
                let secs = it.peek().and_then(|s| s.parse::<f32>().ok());
                if secs.is_some() {
                    it.next();
                }
                a.measure = Some(secs.unwrap_or(8.0));
            }
            "--screenshot" => a.screenshot = Some(it.next().expect("--screenshot PATH").into()),
            "--exit-after" => {
                a.exit_after = Some(
                    it.next()
                        .and_then(|s| s.parse().ok())
                        .expect("--exit-after SECS"),
                )
            }
            other => panic!("unknown argument {other}"),
        }
    }
    // Measuring defaults to the moving backdrop (the video case, blur rebuilt every frame).
    if a.measure.is_some() && !backdrop_given {
        a.scene = Scene::Gradient;
    }
    a
}

fn main() -> iced::Result {
    let a = args();
    let window = (chrome::W, chrome::H);
    iced::application(move || Demo::boot(a.clone()), Demo::update, Demo::view)
        .title("Lucidra spike — Liquid Glass (iced 0.14 / wgpu 27)")
        .subscription(Demo::subscription)
        .window_size(window)
        .font(INTER)
        .font(LUCIDE)
        .default_font(Font::with_name("Inter"))
        .theme(|_: &Demo| Theme::Dark)
        .run()
}

#[derive(Debug, Clone)]
enum Msg {
    Frame(Instant),
    Shot(window::Screenshot),
    ToggleGlass,
    NextBackdrop,
    Quit,
}

/// CPU time spent in the glass primitive's `prepare` (pack + upload + bookkeeping).
#[derive(Default)]
struct PrimStats {
    prepare_us: Vec<f32>,
    size: (u32, u32),
    format: Option<wgpu::TextureFormat>,
}

struct Phase {
    glass: bool,
    frames: Vec<f32>,
    prepare_us: Vec<f32>,
}

struct Demo {
    args: Args,
    glass: bool,
    scene: Scene,
    start: Instant,
    last_frame: Option<Instant>,
    overlay: Cache,
    stats: Arc<Mutex<PrimStats>>,
    phase: Option<Phase>,
    phase_start: Instant,
    results: Vec<Phase>,
    frame_no: u64,
}

impl Demo {
    fn boot(args: Args) -> (Self, Task<Msg>) {
        let now = Instant::now();
        let demo = Self {
            glass: args.glass,
            scene: args.scene,
            start: now,
            last_frame: None,
            overlay: Cache::new(),
            stats: Arc::default(),
            phase: args.measure.map(|_| Phase {
                glass: true,
                frames: Vec::new(),
                prepare_us: Vec::new(),
            }),
            phase_start: now,
            results: Vec::new(),
            frame_no: 0,
            args,
        };
        let mut demo = demo;
        if demo.phase.is_some() {
            demo.glass = true;
        }
        (demo, Task::none())
    }

    fn animated(&self) -> bool {
        matches!(self.scene, Scene::Beach | Scene::Gradient)
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Frame(now) => {
                self.frame_no += 1;
                if self.frame_no == 20 && self.args.screenshot.is_some() {
                    return window::latest().and_then(window::screenshot).map(Msg::Shot);
                }
                if let Some(prev) = self.last_frame.replace(now)
                    && let Some(phase) = &mut self.phase
                {
                    phase.frames.push((now - prev).as_secs_f32() * 1000.0);
                }
                if let Some(secs) = self.args.exit_after
                    && self.start.elapsed().as_secs_f32() > secs
                {
                    return self.finish();
                }
                if let (Some(secs), Some(phase)) = (self.args.measure, &mut self.phase)
                    && self.phase_start.elapsed().as_secs_f32() > secs
                {
                    phase.prepare_us = std::mem::take(&mut self.stats.lock().unwrap().prepare_us);
                    let done = Phase {
                        glass: phase.glass,
                        frames: std::mem::take(&mut phase.frames),
                        prepare_us: std::mem::take(&mut phase.prepare_us),
                    };
                    let next_glass = !done.glass;
                    self.results.push(done);
                    if self.results.len() >= 2 {
                        return self.finish();
                    }
                    phase.glass = next_glass;
                    self.glass = next_glass;
                    self.overlay.clear();
                    self.phase_start = Instant::now();
                    self.last_frame = None;
                }
            }
            Msg::Shot(shot) => {
                if let Some(path) = &self.args.screenshot {
                    match save_png(path, &shot) {
                        Ok(()) => println!(
                            "glass-demo: screenshot {} ({}x{})",
                            path.display(),
                            shot.size.width,
                            shot.size.height
                        ),
                        Err(e) => eprintln!("glass-demo: screenshot failed: {e}"),
                    }
                }
            }
            Msg::ToggleGlass => {
                self.glass = !self.glass;
                self.overlay.clear();
            }
            Msg::NextBackdrop => {
                self.scene = match self.scene {
                    Scene::Alpine => Scene::Night,
                    Scene::Night => Scene::Beach,
                    Scene::Beach => Scene::Gradient,
                    Scene::Gradient => Scene::Alpine,
                };
            }
            Msg::Quit => return self.finish(),
        }
        Task::none()
    }

    fn finish(&mut self) -> Task<Msg> {
        let st = self.stats.lock().unwrap();
        println!(
            "glass-demo: size {}x{} px, surface format {:?}, backdrop {}",
            st.size.0,
            st.size.1,
            st.format,
            self.scene.name()
        );
        for p in &self.results {
            let mut f = p.frames.clone();
            f.sort_by(f32::total_cmp);
            if f.is_empty() {
                println!("  {}: no frames", if p.glass { "glass" } else { "flat " });
                continue;
            }
            let q = |x: f32| f[((f.len() as f32 * x) as usize).min(f.len() - 1)];
            let mean = f.iter().sum::<f32>() / f.len() as f32;
            let mut prep = p.prepare_us.clone();
            prep.sort_by(f32::total_cmp);
            let prep_med = prep.get(prep.len() / 2).copied().unwrap_or(0.0);
            println!(
                "  {}: {} frames, {:.1} fps, frame ms p50 {:.2} p95 {:.2} p99 {:.2} max {:.2}; primitive prepare (CPU) p50 {:.1} us",
                if p.glass { "glass" } else { "flat " },
                f.len(),
                1000.0 / mean,
                q(0.5),
                q(0.95),
                q(0.99),
                f[f.len() - 1],
                prep_med
            );
        }
        iced::exit()
    }

    fn subscription(&self) -> Subscription<Msg> {
        let keys = keyboard::listen().filter_map(|e| match e {
            keyboard::Event::KeyPressed { key, .. } => match key.as_ref() {
                keyboard::Key::Character("g") => Some(Msg::ToggleGlass),
                keyboard::Key::Character("b") => Some(Msg::NextBackdrop),
                keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Msg::Quit),
                _ => None,
            },
            _ => None,
        });
        // Frames only while something moves or we measure: a still photo costs no redraws.
        let ticking = self.animated()
            || self.args.measure.is_some()
            || self.args.exit_after.is_some()
            || self.args.screenshot.is_some();
        if ticking {
            Subscription::batch([keys, window::frames().map(Msg::Frame)])
        } else {
            keys
        }
    }

    fn view(&self) -> Element<'_, Msg> {
        let t = self.start.elapsed().as_secs_f32();
        let media = iced::widget::Shader::new(GlassProgram {
            scene: self.scene,
            time: if self.animated() { t } else { 0.0 },
            shapes: if self.glass {
                chrome::glass_shapes()
            } else {
                Vec::new()
            },
            stats: Arc::clone(&self.stats),
        })
        .width(Length::Fill)
        .height(Length::Fill);
        let labels = canvas::Canvas::new(Chrome {
            cache: &self.overlay,
            flat: !self.glass,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        let mode = if self.glass { "Glass (G)" } else { "Flat (G)" };
        let controls = container(
            row![
                button(text(mode).size(13)).on_press(Msg::ToggleGlass),
                button(text(format!("Backdrop: {} (B)", self.scene.name())).size(13))
                    .on_press(Msg::NextBackdrop),
            ]
            .spacing(8),
        )
        .padding(12);
        stack![media, labels, column![controls]].into()
    }
}

fn save_png(path: &std::path::Path, shot: &window::Screenshot) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, shot.size.width, shot.size.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    // Screenshots are opaque; force alpha so viewers don't show the clear colour through.
    let px: Vec<u8> = shot
        .rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    w.write_image_data(&px).map_err(std::io::Error::other)
}

// ------------------------------------------------------------------------------- labels

struct Chrome<'a> {
    cache: &'a Cache,
    flat: bool,
}

fn rgb(c: [u8; 3], a: f32) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], a)
}

impl canvas::Program<Msg> for Chrome<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        // Chrome is laid out for 1440 × 900 pt; scale to the window so the demo resizes.
        let k = (bounds.width / chrome::W).min(bounds.height / chrome::H);
        let geo = self
            .cache
            .draw(renderer, bounds.size(), |frame: &mut Frame| {
                if self.flat {
                    for g in chrome::glass_shapes() {
                        draw_flat(frame, &g, k);
                    }
                }
                for it in chrome::overlay() {
                    match it {
                        Item::Icon {
                            ch,
                            x,
                            y,
                            size,
                            rgb: c,
                            alpha,
                        } => frame.fill_text(canvas::Text {
                            content: ch.to_string(),
                            position: Point::new(x * k, y * k),
                            color: rgb(c, alpha),
                            size: (size * k).into(),
                            font: Font::with_name("lucide"),
                            align_x: iced::advanced::text::Alignment::Center,
                            align_y: iced::alignment::Vertical::Center,
                            ..Default::default()
                        }),
                        Item::Text {
                            s,
                            x,
                            y,
                            size,
                            rgb: c,
                            alpha,
                        } => frame.fill_text(canvas::Text {
                            content: s,
                            position: Point::new(x * k, y * k),
                            color: rgb(c, alpha),
                            size: (size * k).into(),
                            font: Font::with_name("Inter"),
                            ..Default::default()
                        }),
                        Item::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            alpha,
                        } => {
                            let (w, h) = (((x1 - x0) * k).max(1.0), ((y1 - y0) * k).max(1.0));
                            frame.fill_rectangle(
                                Point::new(x0 * k, y0 * k),
                                Size::new(w, h),
                                Color::from_rgba(1.0, 1.0, 1.0, alpha),
                            );
                        }
                    }
                }
            });
        vec![geo]
    }
}

fn draw_flat(frame: &mut Frame, g: &GlassRect, k: f32) {
    let r = match g.corner {
        Corner::Capsule => g.w.min(g.h) / 2.0,
        Corner::Smooth(r) => r,
    } * k;
    let path = Path::rounded_rectangle(
        Point::new(g.x * k, g.y * k),
        Size::new(g.w * k, g.h * k),
        r.into(),
    );
    let fill = match g.material.tint {
        Some(t) => Color::from_rgb(t.r, t.g, t.b), // primary button: accent fill today
        None => Color::from_rgba(
            chrome::FLAT[0],
            chrome::FLAT[1],
            chrome::FLAT[2],
            chrome::FLAT[3],
        ),
    };
    frame.fill(&path, fill);
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_width(1.0)
            .with_color(Color::from_rgba(
                chrome::RIM[0],
                chrome::RIM[1],
                chrome::RIM[2],
                chrome::RIM[3],
            )),
    );
}

// ------------------------------------------------------------------------------- media + glass

struct GlassProgram {
    scene: Scene,
    time: f32,
    shapes: Vec<GlassRect>,
    stats: Arc<Mutex<PrimStats>>,
}

impl shader::Program<Msg> for GlassProgram {
    type State = ();
    type Primitive = GlassPrimitive;

    fn draw(&self, _: &(), _: mouse::Cursor, _: Rectangle) -> GlassPrimitive {
        GlassPrimitive {
            scene: self.scene,
            time: self.time,
            shapes: self.shapes.clone(),
            stats: Arc::clone(&self.stats),
        }
    }
}

#[derive(Debug)]
struct GlassPrimitive {
    scene: Scene,
    time: f32,
    shapes: Vec<GlassRect>,
    stats: Arc<Mutex<PrimStats>>,
}

impl std::fmt::Debug for PrimStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PrimStats")
    }
}

struct GlassPipeline {
    backdrop: Backdrop,
    renderer: Renderer,
    content: Option<(wgpu::Texture, wgpu::TextureView)>,
    content_key: u64,
    /// What the content texture holds: (scene, time), to skip redrawing a still photo.
    drawn: Option<(Scene, u32, bool)>,
    /// Set in prepare: the backdrop must be redrawn in render.
    redraw: bool,
    format: wgpu::TextureFormat,
}

impl shader::Pipeline for GlassPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            backdrop: Backdrop::new(device),
            renderer: Renderer::new(device, format),
            content: None,
            content_key: 0,
            drawn: None,
            redraw: false,
            format,
        }
    }
}

impl shader::Primitive for GlassPrimitive {
    type Pipeline = GlassPipeline;

    fn prepare(
        &self,
        p: &mut GlassPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let t0 = Instant::now();
        let s = viewport.scale_factor();
        let size = (
            (bounds.width * s).round().max(1.0) as u32,
            (bounds.height * s).round().max(1.0) as u32,
        );
        // Chrome is laid out in 1440 × 900 pt; fit it to the window like the canvas does.
        let k = (bounds.width / chrome::W).min(bounds.height / chrome::H) * s;
        if p.content
            .as_ref()
            .is_none_or(|(t, _)| (t.width(), t.height()) != size)
        {
            let t = backdrop::content_texture(device, size);
            let v = t.create_view(&Default::default());
            p.content = Some((t, v));
            p.content_key += 1;
            p.drawn = None;
        }
        let scrim = self.shapes.is_empty(); // today's flat design draws SCRIM_BOTTOM; glass does not
        let key = (self.scene, self.time.to_bits(), scrim);
        p.redraw = p.drawn != Some(key);
        if p.redraw {
            p.backdrop
                .prepare(queue, size, k, self.scene, self.time, scrim);
            p.drawn = Some(key);
        }
        let (_, view) = p.content.as_ref().expect("made above");
        let frame = GlassFrame {
            content: view,
            content_key: p.content_key,
            size,
            scale: k,
            content_changed: p.redraw,
        };
        p.renderer.prepare(
            device,
            queue,
            &frame,
            &self.shapes,
            &chrome::appearance(),
            0.0,
        );
        let mut st = self.stats.lock().unwrap();
        st.prepare_us.push(t0.elapsed().as_secs_f32() * 1e6);
        st.size = size;
        st.format = Some(p.format);
    }

    fn render(
        &self,
        p: &GlassPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        _clip: &Rectangle<u32>,
    ) {
        if p.redraw
            && let Some((_, view)) = &p.content
        {
            p.backdrop.encode(encoder, view);
        }
        p.renderer.encode(encoder, target, true);
    }
}
