//! `--headless`: no window, no GPU. Proves libmpv loads, demuxes, decodes and (by default)
//! renders real frames through the software render API. CI smoke on all three OSes.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use mpv_engine::{EndReason, Engine, PlaybackEvent};

use crate::Args;
use crate::metrics::{self, MpvStats, Report, RssSamples};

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
    /// Wait up to `timeout` for a notification; true if one arrived.
    fn wait(&self, timeout: Duration) -> bool {
        let guard = self.pending.lock().unwrap();
        let (mut guard, _) = self.cv.wait_timeout_while(guard, timeout, |p| !*p).unwrap();
        std::mem::take(&mut *guard)
    }
}

pub fn run(args: &Args, t_start: Instant) -> i32 {
    let mut report = Report {
        mode: if args.null_vo {
            "headless-null-vo"
        } else {
            "headless-sw-render"
        },
        file: args.file.clone(),
        os: metrics::os_name(),
        render_path: if args.null_vo {
            "none (vo=null)".into()
        } else {
            "sw (render API, offscreen)".into()
        },
        wgpu_backend: "n/a".into(),
        ..Report::default()
    };
    report.rss_idle_mib = metrics::rss_mib();

    let builder = if args.null_vo {
        Engine::headless()
    } else {
        Engine::video()
    };
    // hwdec in SW render mode can only be a copy-back mode; "auto-copy" picks one if any.
    let hwdec = if args.null_vo || args.hwdec != "auto-safe" {
        args.hwdec.as_str()
    } else {
        "auto-copy"
    };
    let engine = match builder
        .property("hwdec", hwdec)
        .property("audio", "no") // CI runners have no audio device; keep the smoke deterministic
        .property("keep-open", "yes") // pause at EOF so stats stay readable
        .build()
    {
        Ok(e) => Arc::new(e),
        Err(e) => {
            report.errors.push(format!("libmpv init failed: {e}"));
            report.emit(args.json.as_deref());
            return 1;
        }
    };

    let signal = Arc::new(Signal::default());
    {
        let s = Arc::clone(&signal);
        engine.set_wakeup_callback(move || s.notify());
    }
    if !args.null_vo {
        let s = Arc::clone(&signal);
        if let Err(e) = engine.attach_sw_render(move || s.notify()) {
            report.errors.push(format!("attach_sw_render failed: {e}"));
            report.emit(args.json.as_deref());
            return 1;
        }
    }

    let t_load = Instant::now();
    if let Err(e) = engine.load(&args.file) {
        report.errors.push(format!("load failed: {e}"));
        report.emit(args.json.as_deref());
        return 1;
    }

    let exit_after = Duration::from_secs_f64(args.exit_after.unwrap_or(10.0));
    let mut buf = Vec::new();
    let mut first_frame: Option<Instant> = None;
    let mut frames = 0u64;
    let mut content_ok = false;
    let mut rss = RssSamples::default();
    let mut last_sample = Instant::now();
    let mut ended = false;
    let mut failed = false;

    while t_load.elapsed() < exit_after && !ended {
        signal.wait(Duration::from_millis(50));
        for ev in engine.pump_events() {
            match ev {
                PlaybackEvent::Failed { message, .. } => {
                    report.errors.push(format!("playback failed: {message}"));
                    failed = true;
                    ended = true;
                }
                PlaybackEvent::Ended {
                    reason: EndReason::Eof,
                    ..
                } => ended = true,
                PlaybackEvent::PlaybackRestart if args.null_vo && first_frame.is_none() => {
                    first_frame = Some(Instant::now());
                }
                _ => {}
            }
        }
        if engine.get_property::<bool>("eof-reached").unwrap_or(false) {
            ended = true;
        }
        if !args.null_vo {
            let w = engine.get_property::<i64>("dwidth").unwrap_or(0);
            let h = engine.get_property::<i64>("dheight").unwrap_or(0);
            if w > 0 && h > 0 {
                // Render at the video's size, capped to 1080p (what a SW fallback would draw).
                let scale = (1920.0 / w as f64).min(1080.0 / h as f64).min(1.0);
                let (rw, rh) = (((w as f64) * scale) as i32, ((h as f64) * scale) as i32);
                if engine.render_sw(rw, rh, &mut buf).is_ok() && !buf.is_empty() {
                    frames += 1;
                    if first_frame.is_none() {
                        first_frame = Some(Instant::now());
                        report.render_path_note = format!("rendered at {rw}x{rh} RGBA");
                    }
                    if !content_ok {
                        content_ok = has_content(&buf);
                    }
                }
            }
        }
        if last_sample.elapsed() >= Duration::from_millis(500) {
            rss.push(metrics::rss_mib());
            last_sample = Instant::now();
        }
    }

    report.time_to_first_frame_ms = first_frame.map(|t| metrics::ms_since(t_load, t));
    report.process_start_to_first_window_frame_ms = None;
    report.frames_presented = frames;
    report.played_s = engine.position();
    report.rss_playback = rss;
    report.cpu_time_s = metrics::cpu_time_s();
    report.mpv = MpvStats::read(&engine);

    let ok = !failed && first_frame.is_some() && (args.null_vo || (frames > 0 && content_ok));
    if !args.null_vo && frames > 0 && !content_ok {
        report
            .errors
            .push("rendered frames are uniform (black?)".into());
    }
    if first_frame.is_none() {
        report.errors.push("no frame within the time limit".into());
    }
    println!(
        "headless: {} — first frame {:?} ms, {} frames, process {:.0} ms",
        if ok { "OK" } else { "FAILED" },
        report.time_to_first_frame_ms.map(|v| v.round()),
        frames,
        t_start.elapsed().as_secs_f64() * 1000.0
    );
    report.emit(args.json.as_deref());
    drop(engine);
    if ok { 0 } else { 1 }
}

/// True if the RGBA buffer is not a single flat colour (a test pattern has many colours).
fn has_content(buf: &[u8]) -> bool {
    let first = &buf[..4.min(buf.len())];
    let (pixels, _) = buf.as_chunks::<4>();
    pixels.iter().step_by(97).any(|px| px[..3] != first[..3])
}
