//! The windowed spike: iced 0.14 app with the video surface and a floating control card on top.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iced::futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use iced::futures::stream::{self, BoxStream, StreamExt};
use iced::widget::{button, container, row, shader, slider, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use mpv_engine::{Engine, ExportOptions, PlaybackEvent};

use crate::Args;
use crate::metrics::{self, MpvStats, Report, RssSamples};
use crate::video::{SwFrame, VideoProgram, VideoShared};

static EXIT_CODE: AtomicI32 = AtomicI32::new(0);
static EVENTS: OnceLock<Mutex<Option<UnboundedReceiver<Msg>>>> = OnceLock::new();

#[derive(Debug, Clone)]
pub enum Msg {
    MpvWakeup,
    FrameReady,
    Tick,
    TogglePause,
    ToggleMute,
    Seek(f64),
    SeekRelease,
    CloseRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Gpu,
    Sw,
}

/// Wakes the SW render worker.
#[derive(Default)]
struct Signal {
    pending: Mutex<bool>,
    cv: Condvar,
}

impl Signal {
    fn notify(&self) {
        *self.pending.lock().unwrap() = true;
        self.cv.notify_one();
    }
    fn wait(&self) {
        let g = self.pending.lock().unwrap();
        let mut g = self.cv.wait_while(g, |p| !*p).unwrap();
        *g = false;
    }
}

struct App {
    args: Args,
    t_start: Instant,
    engine: Arc<Engine>,
    shared: Arc<VideoShared>,
    tx: UnboundedSender<Msg>,
    path: Path,
    path_note: String,
    export_size: (u32, u32),
    load_issued: Option<Instant>,
    rss_idle: Option<f64>,
    rss: RssSamples,
    tick_no: u64,
    paused: bool,
    muted: bool,
    position: f64,
    duration: f64,
    seeking: Option<f64>,
    errors: Vec<String>,
    done: bool,
}

pub fn run(args: Args, t_start: Instant) -> i32 {
    if !args.sw && std::env::var_os("WGPU_BACKEND").is_none() {
        // The GPU export path needs iced on the backend we can import into.
        // SAFETY: single-threaded at this point (before iced/mpv start any threads).
        #[cfg(target_os = "windows")]
        unsafe {
            std::env::set_var("WGPU_BACKEND", "dx12")
        };
        #[cfg(target_os = "linux")]
        unsafe {
            std::env::set_var("WGPU_BACKEND", "vulkan")
        };
    }
    let result = iced::application(
        move || App::boot(args.clone(), t_start),
        App::update,
        App::view,
    )
    .title("Lucidra spike — mpv + iced")
    .subscription(App::subscription)
    .window_size((1280.0, 720.0))
    .exit_on_close_request(false)
    .theme(|_: &App| Theme::Dark)
    .run();
    if let Err(e) = result {
        eprintln!("iced error: {e}");
        return 1;
    }
    EXIT_CODE.load(Ordering::SeqCst)
}

fn events() -> BoxStream<'static, Msg> {
    match EVENTS.get().and_then(|m| m.lock().unwrap().take()) {
        Some(rx) => rx.boxed(),
        None => stream::pending().boxed(),
    }
}

impl App {
    fn boot(args: Args, t_start: Instant) -> (Self, Task<Msg>) {
        let (tx, rx) = mpsc::unbounded();
        let _ = EVENTS.set(Mutex::new(Some(rx)));
        // 4 Hz ticker for the time label, RSS sampling and --exit-after (spike only: the real
        // player must not tick while idle, PLAN §1 pillar 2).
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                while tx.unbounded_send(Msg::Tick).is_ok() {
                    std::thread::sleep(Duration::from_millis(250));
                }
            });
        }
        let shared = Arc::new(VideoShared::default());
        let hwdec = if args.sw && args.hwdec == "auto-safe" {
            "auto-copy"
        } else {
            args.hwdec.as_str()
        };
        let engine = Engine::video()
            .property("hwdec", hwdec)
            .property("keep-open", "yes")
            .build()
            .map(Arc::new)
            .unwrap_or_else(|e| {
                eprintln!("libmpv init failed: {e}");
                std::process::exit(1)
            });
        {
            let tx = tx.clone();
            engine.set_wakeup_callback(move || {
                let _ = tx.unbounded_send(Msg::MpvWakeup);
            });
        }
        let mut app = Self {
            args,
            t_start,
            engine,
            shared,
            tx,
            path: Path::Sw,
            path_note: String::new(),
            export_size: (1280, 720),
            load_issued: None,
            rss_idle: None,
            rss: RssSamples::default(),
            tick_no: 0,
            paused: false,
            muted: false,
            position: 0.0,
            duration: 0.0,
            seeking: None,
            errors: Vec::new(),
            done: false,
        };
        if app.args.sw {
            app.path_note = "forced by --sw".into();
            app.attach_sw();
        } else {
            app.attach_gpu();
        }
        (app, Task::none())
    }

    fn attach_gpu(&mut self) {
        let tx = self.tx.clone();
        let (w, h) = self.export_size;
        // pool 4: one rendering, one published, up to two held by the video pipeline.
        match self
            .engine
            .attach_exported_render(ExportOptions::new(w, h).pool_size(4), move || {
                let _ = tx.unbounded_send(Msg::FrameReady);
            }) {
            Ok(()) => {
                self.path = Path::Gpu;
                self.path_note =
                    "exported frames imported zero-copy into iced's wgpu device".into();
            }
            Err(e) => {
                self.path_note = format!("GPU export unavailable ({e}); fell back to SW");
                self.errors.push(self.path_note.clone());
                self.attach_sw();
            }
        }
    }

    fn attach_sw(&mut self) {
        let signal = Arc::new(Signal::default());
        let notify = Arc::clone(&signal);
        if let Err(e) = self.engine.attach_sw_render(move || notify.notify()) {
            self.errors.push(format!("attach_sw_render failed: {e}"));
            return;
        }
        self.path = Path::Sw;
        let engine = Arc::downgrade(&self.engine);
        let shared = Arc::clone(&self.shared);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            loop {
                signal.wait();
                let Some(engine) = engine.upgrade() else {
                    break;
                };
                let (mut w, mut h) = shared.target_size();
                if w == 0 || h == 0 {
                    (w, h) = (1280, 720);
                }
                // Render at window size (mpv letterboxes inside), like a real SW fallback would.
                if engine.render_sw(w as i32, h as i32, &mut buf).is_err() || buf.is_empty() {
                    continue;
                }
                *shared.sw_slot.lock().unwrap() = Some(SwFrame {
                    width: w,
                    height: h,
                    rgba: std::mem::take(&mut buf),
                });
                if tx.unbounded_send(Msg::FrameReady).is_err() {
                    break;
                }
            }
        });
    }

    fn fall_back_to_sw(&mut self, why: String) {
        let pos = self.engine.position().unwrap_or(0.0);
        self.path_note = format!("GPU import failed ({why}); fell back to SW at {pos:.1}s");
        self.errors.push(self.path_note.clone());
        self.engine.detach_render();
        self.shared.gpu_slot.lock().unwrap().take();
        self.attach_sw();
        if self.load_issued.is_some() {
            // The VO went away with the render context; reload at the same position.
            let _ = self.engine.set_property("start", format!("{pos}"));
            let _ = self.engine.load(&self.args.file);
        }
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::MpvWakeup => {
                for ev in self.engine.pump_events() {
                    match ev {
                        PlaybackEvent::Failed { message, .. } => {
                            self.errors.push(format!("playback failed: {message}"));
                            EXIT_CODE.store(1, Ordering::SeqCst);
                        }
                        PlaybackEvent::Loaded => {
                            self.shared.armed.store(true, Ordering::Relaxed);
                        }
                        PlaybackEvent::PlaybackRestart => self.seeking = None,
                        _ => {}
                    }
                }
            }
            Msg::FrameReady => {
                if self.path == Path::Gpu {
                    if let Ok(Some(frame)) = self.engine.acquire_frame() {
                        *self.shared.gpu_slot.lock().unwrap() = Some(frame);
                    }
                    let err = self.shared.import_error.lock().unwrap().take();
                    if let Some(why) = err {
                        self.fall_back_to_sw(why);
                    }
                }
            }
            Msg::Tick => return self.tick(),
            Msg::TogglePause => {
                let _ = self.engine.set_paused(!self.engine.is_paused());
            }
            Msg::ToggleMute => {
                let _ = self.engine.set_muted(!self.engine.is_muted());
            }
            Msg::Seek(v) => self.seeking = Some(v),
            Msg::SeekRelease => {
                if let Some(v) = self.seeking {
                    let _ = self.engine.seek_absolute(v);
                }
            }
            Msg::CloseRequested => return self.finish(),
        }
        Task::none()
    }

    fn tick(&mut self) -> Task<Msg> {
        self.tick_no += 1;
        let e = &self.engine;
        self.paused = e.is_paused();
        self.muted = e.is_muted();
        self.position = e.position().unwrap_or(0.0);
        self.duration = e.duration().unwrap_or(0.0);

        // Keep mpv's output size equal to the widget's physical size.
        let (w, h) = self.shared.target_size();
        if self.path == Path::Gpu && w > 0 && h > 0 && (w, h) != self.export_size {
            self.export_size = (w, h);
            let _ = self.engine.set_export_size(w, h);
        }

        match self.load_issued {
            None => {
                let window_up = self.shared.first_window_frame.get().copied();
                let ready = window_up
                    .is_some_and(|t| t.elapsed().as_secs_f64() >= self.args.load_delay)
                    || self.t_start.elapsed() > Duration::from_secs(15);
                if ready {
                    self.rss_idle = metrics::rss_mib();
                    self.load_issued = Some(Instant::now());
                    if let Err(err) = self.engine.load(&self.args.file) {
                        self.errors.push(format!("load failed: {err}"));
                        EXIT_CODE.store(1, Ordering::SeqCst);
                    }
                }
            }
            Some(t) => {
                if self.tick_no.is_multiple_of(2) {
                    self.rss.push(metrics::rss_mib());
                }
                if self
                    .args
                    .exit_after
                    .is_some_and(|s| t.elapsed().as_secs_f64() >= s)
                {
                    return self.finish();
                }
            }
        }
        Task::none()
    }

    fn finish(&mut self) -> Task<Msg> {
        if self.done {
            return Task::none();
        }
        self.done = true;
        let s = &self.shared;
        let first_video = s.first_video_frame.get().copied();
        let mut report = Report {
            mode: "window",
            file: self.args.file.clone(),
            os: metrics::os_name(),
            render_path: match self.path {
                Path::Gpu => "gpu-export".into(),
                Path::Sw => "sw-readback".into(),
            },
            render_path_note: self.path_note.clone(),
            wgpu_backend: s
                .backend
                .get()
                .map_or(
                    "none (wgpu pipeline never ran: tiny-skia fallback renderer?)",
                    |b| b,
                )
                .to_string(),
            process_start_to_first_window_frame_ms: s
                .first_window_frame
                .get()
                .map(|t| metrics::ms_since(self.t_start, *t)),
            time_to_first_frame_ms: self
                .load_issued
                .zip(first_video)
                .map(|(l, f)| metrics::ms_since(l, f)),
            frames_presented: s.frames_presented.load(Ordering::Relaxed),
            played_s: self.engine.position(),
            rss_idle_mib: self.rss_idle,
            rss_playback: self.rss.clone(),
            cpu_time_s: metrics::cpu_time_s(),
            mpv: MpvStats::read(&self.engine),
            errors: self.errors.clone(),
        };
        if first_video.is_none() {
            report
                .errors
                .push("no video frame reached the screen".into());
            EXIT_CODE.store(1, Ordering::SeqCst);
        }
        report.emit(self.args.json.as_deref());
        iced::exit()
    }

    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run(events),
            iced::window::close_requests().map(|_| Msg::CloseRequested),
        ])
    }

    fn view(&self) -> Element<'_, Msg> {
        let video = container(
            shader(VideoProgram {
                shared: Arc::clone(&self.shared),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .style(|_| container::Style {
            background: Some(Background::Color(Color::BLACK)),
            ..Default::default()
        });

        let pos = self.seeking.unwrap_or(self.position);
        let max = self.duration.max(0.1);
        let path = match self.path {
            Path::Gpu => "GPU",
            Path::Sw => "SW",
        };
        let card = container(
            row![
                button(text(if self.paused { "Play" } else { "Pause" })).on_press(Msg::TogglePause),
                text(format!("{} / {}", hms(pos), hms(self.duration))).size(14),
                slider(0.0..=max, pos.min(max), Msg::Seek)
                    .step(0.1)
                    .on_release(Msg::SeekRelease)
                    .width(Length::Fill),
                button(text(if self.muted { "Unmute" } else { "Mute" })).on_press(Msg::ToggleMute),
                text(path).size(12),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding(14)
        .max_width(920)
        .style(|_| container::Style {
            // Floating card: fill + 1 px rim, no drawn shadow (PLAN §4.3 / OpenCircle rule).
            background: Some(Background::Color(Color::from_rgba8(20, 22, 28, 0.82))),
            border: Border {
                color: Color::from_rgba8(255, 255, 255, 0.14),
                width: 1.0,
                radius: 16.0.into(),
            },
            text_color: Some(Color::WHITE),
            ..Default::default()
        });
        let overlay = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .padding(24);
        stack![video, overlay].into()
    }
}

fn hms(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}
