//! Measurements printed to stdout and written as JSON (hand-rolled: no serde in a spike).

use std::fmt::Write as _;
use std::time::Instant;

use mpv_engine::Engine;

/// Resident set size of this process in MiB (None if the OS query failed).
pub fn rss_mib() -> Option<f64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as f64 / (1024.0 * 1024.0))
}

/// Process CPU time (user + system) in seconds, where cheaply available.
pub fn cpu_time_s() -> Option<f64> {
    #[cfg(unix)]
    {
        // SAFETY: getrusage writes into a zeroed, correctly sized struct.
        let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) } == 0 {
            let tv = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
            return Some(tv(ru.ru_utime) + tv(ru.ru_stime));
        }
        None
    }
    #[cfg(not(unix))]
    {
        None
    }
}

#[derive(Debug, Default, Clone)]
pub struct RssSamples {
    pub count: u32,
    pub sum: f64,
    pub max: f64,
}

impl RssSamples {
    pub fn push(&mut self, v: Option<f64>) {
        if let Some(v) = v {
            self.count += 1;
            self.sum += v;
            self.max = self.max.max(v);
        }
    }
    pub fn avg(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }
}

/// Everything the spike reports. `None` = not measured / not available.
#[derive(Debug, Default)]
pub struct Report {
    pub mode: &'static str,
    pub file: String,
    pub os: &'static str,
    pub render_path: String,
    pub render_path_note: String,
    pub wgpu_backend: String,
    pub process_start_to_first_window_frame_ms: Option<f64>,
    pub time_to_first_frame_ms: Option<f64>,
    pub frames_presented: u64,
    pub played_s: Option<f64>,
    pub rss_idle_mib: Option<f64>,
    pub rss_playback: RssSamples,
    pub cpu_time_s: Option<f64>,
    pub mpv: MpvStats,
    pub errors: Vec<String>,
}

/// mpv's own counters, read at the end of the run.
#[derive(Debug, Default)]
pub struct MpvStats {
    pub mpv_version: Option<String>,
    pub ffmpeg_version: Option<String>,
    pub video_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub container_fps: Option<f64>,
    pub estimated_vf_fps: Option<f64>,
    pub hwdec_current: Option<String>,
    pub frame_drop_count: Option<i64>,
    pub decoder_frame_drop_count: Option<i64>,
    pub vo_delayed_frame_count: Option<i64>,
    pub mistimed_frame_count: Option<i64>,
}

impl MpvStats {
    pub fn read(engine: &Engine) -> Self {
        let s = |n: &str| engine.get_property::<String>(n).ok();
        let i = |n: &str| engine.get_property::<i64>(n).ok();
        let f = |n: &str| engine.get_property::<f64>(n).ok();
        Self {
            mpv_version: s("mpv-version"),
            ffmpeg_version: s("ffmpeg-version"),
            video_codec: s("video-codec"),
            width: i("width"),
            height: i("height"),
            container_fps: f("container-fps"),
            estimated_vf_fps: f("estimated-vf-fps"),
            hwdec_current: s("hwdec-current"),
            frame_drop_count: i("frame-drop-count"),
            decoder_frame_drop_count: i("decoder-frame-drop-count"),
            vo_delayed_frame_count: i("vo-delayed-frame-count"),
            mistimed_frame_count: i("mistimed-frame-count"),
        }
    }
}

pub fn ms_since(t0: Instant, t: Instant) -> f64 {
    t.duration_since(t0).as_secs_f64() * 1000.0
}

// --- tiny JSON writer ---------------------------------------------------------------------

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

struct Obj(Vec<(String, String)>);

impl Obj {
    fn s(&mut self, k: &str, v: &str) {
        self.0.push((k.into(), esc(v)));
    }
    fn os(&mut self, k: &str, v: &Option<String>) {
        self.0
            .push((k.into(), v.as_deref().map_or("null".into(), esc)));
    }
    fn of(&mut self, k: &str, v: Option<f64>) {
        let v = v.filter(|v| v.is_finite());
        self.0
            .push((k.into(), v.map_or("null".into(), |v| format!("{v:.3}"))));
    }
    fn oi(&mut self, k: &str, v: Option<i64>) {
        self.0
            .push((k.into(), v.map_or("null".into(), |v| v.to_string())));
    }
    fn raw(&mut self, k: &str, v: String) {
        self.0.push((k.into(), v));
    }
    fn finish(self, indent: &str) -> String {
        let inner = format!("{indent}  ");
        let body: Vec<String> = self
            .0
            .into_iter()
            .map(|(k, v)| format!("{inner}{}: {v}", esc(&k)))
            .collect();
        format!("{{\n{}\n{indent}}}", body.join(",\n"))
    }
}

impl Report {
    pub fn to_json(&self) -> String {
        let m = &self.mpv;
        let mut mpv = Obj(vec![]);
        mpv.os("mpv_version", &m.mpv_version);
        mpv.os("ffmpeg_version", &m.ffmpeg_version);
        mpv.os("video_codec", &m.video_codec);
        mpv.oi("width", m.width);
        mpv.oi("height", m.height);
        mpv.of("container_fps", m.container_fps);
        mpv.of("estimated_vf_fps", m.estimated_vf_fps);
        mpv.os("hwdec_current", &m.hwdec_current);
        mpv.oi("frame_drop_count", m.frame_drop_count);
        mpv.oi("decoder_frame_drop_count", m.decoder_frame_drop_count);
        mpv.oi("vo_delayed_frame_count", m.vo_delayed_frame_count);
        mpv.oi("mistimed_frame_count", m.mistimed_frame_count);

        let mut o = Obj(vec![]);
        o.s("spike", "mpv-iced");
        o.s("mode", self.mode);
        o.s("os", self.os);
        o.s("file", &self.file);
        o.s("render_path", &self.render_path);
        o.s("render_path_note", &self.render_path_note);
        o.s("wgpu_backend", &self.wgpu_backend);
        o.of(
            "process_start_to_first_window_frame_ms",
            self.process_start_to_first_window_frame_ms,
        );
        o.of("time_to_first_frame_ms", self.time_to_first_frame_ms);
        o.oi("frames_presented", Some(self.frames_presented as i64));
        o.of("played_s", self.played_s);
        o.of("rss_idle_mib", self.rss_idle_mib);
        o.of("rss_playback_avg_mib", self.rss_playback.avg());
        o.of(
            "rss_playback_max_mib",
            (self.rss_playback.count > 0).then_some(self.rss_playback.max),
        );
        o.of("cpu_time_s", self.cpu_time_s);
        o.raw("mpv", mpv.finish("  "));
        let errs: Vec<String> = self.errors.iter().map(|e| esc(e)).collect();
        o.raw("errors", format!("[{}]", errs.join(", ")));
        o.finish("") + "\n"
    }

    /// Print to stdout and write `path` (if given).
    pub fn emit(&self, path: Option<&str>) {
        let json = self.to_json();
        println!("--- mpv-iced spike report ---\n{json}");
        if let Some(path) = path {
            match std::fs::write(path, &json) {
                Ok(()) => println!("report written to {path}"),
                Err(e) => eprintln!("could not write {path}: {e}"),
            }
        }
    }
}

pub fn os_name() -> &'static str {
    std::env::consts::OS
}
