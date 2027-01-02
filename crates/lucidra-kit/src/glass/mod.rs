// SPDX-License-Identifier: GPL-3.0-or-later
//! Liquid Glass behind the floating chrome over media (ADR 0008, owner 2026-12-07: "real Liquid
//! Glass, not dimming"). The chrome surface (`chrome::surface`) asks for glass while it draws;
//! this module decides whether it gets it and hands the GPU effect (`gpu`) what lies behind.
//!
//! - **What lies behind** is registered by the media stage while it draws ([`behind`]: the
//!   Viewer's photo with its small backdrop copy and the rectangle it is shown in; the Player's
//!   video surface), inside a [`scope`] round the media window. Chrome drawn later in the same
//!   frame picks it up. No media registered (the empty Viewer, a loading photo): no glass.
//! - **Who gets glass:** wgpu only. The CPU renderer (tiny-skia: `--tiny-skia`, no adapter, the
//!   goldens) cannot run shaders, so the surface keeps its flat translucent fill there — which
//!   is also what users see with "Reduce transparency" on ([`set_enabled`]), and on a device
//!   without storage buffers in fragment shaders (`gpu::Pipeline::supported`).
//! - **Cost:** see `gpu`: over a still photo the blur is computed once and only the glass quads
//!   are drawn while something else moves; nothing at all when nothing moves (no redraw).
//!
//! The kit is renderer-agnostic (ADR 0001) everywhere but here: this folder is the one place that
//! names wgpu (`tests/architecture.rs`).
pub mod gpu;
pub mod material;
mod snapshot;
mod warm;
pub use warm::warm;

pub use material::Style;
pub use snapshot::{
    RETAKE_GAP, SNAPSHOT_MAX, frosted, frosted_clear, frosted_preview, frosting, live, snapshot,
    veil,
};

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use super::themes;

use iced::advanced::Widget;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, tree};
use iced::wgpu;
use iced::widget::image::Handle;
use iced::{Color, Element, Rectangle, mouse};

use super::wrap;

/// What the media stage shows behind the chrome.
#[derive(Debug, Clone)]
pub enum Source {
    /// The photo: a small copy of the drawn level (≤ `BACKDROP_MAX` px on its long side, made off
    /// the UI thread), sRGB RGBA. Glass only needs a frosted, refracted backdrop.
    Image(Handle),
    /// The Player's video frame (its surface publishes the texture: `gpu::publish_video`).
    Video,
}

/// The long side of the photo's backdrop copy (px): glass frosts it by 13 pt and composes it at
/// half the window's resolution, so more would only cost memory.
pub const BACKDROP_MAX: u32 = 1024;

/// The media behind the chrome this frame.
#[derive(Debug, Clone)]
pub struct Backdrop {
    pub source: Source,
    /// Where the media is drawn (logical px, window coordinates; a video's surface bounds: the
    /// frame is letterboxed into them).
    pub at: Rectangle,
    /// Quarter turns clockwise the stage draws the image with.
    pub turns: u8,
    /// The stage's colour round the media.
    pub stage: Color,
}

thread_local! {
    static BEHIND: RefCell<Option<Backdrop>> = const { RefCell::new(None) };
    static IN_SCOPE: Cell<bool> = const { Cell::new(false) };
    /// A snapshot is being rendered (`snapshot`): glass primitives in it are left out.
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
}

/// A snapshot of the window is being rendered on this thread.
pub(crate) fn capturing() -> bool {
    CAPTURING.get()
}

/// The frame being drawn (each `scope` draw starts one).
static EPOCH: AtomicU64 = AtomicU64::new(1);
/// Glass is allowed (Settings › Appearance › Reduce transparency off).
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Counters of the GPU work done (tests and `docs/perf.md` read them).
pub struct Stats {
    /// Pipelines made (1 per run: lazily, on the first glass drawn, or by `warm` while idle).
    pub pipelines: AtomicU64,
    /// What making the pipeline took (µs: the shaders compiled, the pipelines created).
    pub pipeline_us: AtomicU64,
    /// Photo backdrop copies uploaded.
    pub uploads: AtomicU64,
    /// Frames that recomposed and re-blurred part of the backdrop.
    pub rebuilds: AtomicU64,
    /// Target pixels recomposed and re-blurred, summed.
    pub rebuilt_px: AtomicU64,
    /// Glass surfaces drawn.
    pub draws: AtomicU64,
    /// Window snapshots taken (`snapshot`: one per open floating layer).
    pub snapshots: AtomicU64,
    /// The last snapshot's capture time (µs: the offscreen render and its read-back).
    pub snapshot_us: AtomicU64,
    /// The content texture's size now (bytes): a quarter of the window, Liquid's the window's.
    pub content_bytes: AtomicU64,
}

pub static STATS: Stats = Stats {
    pipelines: AtomicU64::new(0),
    pipeline_us: AtomicU64::new(0),
    uploads: AtomicU64::new(0),
    rebuilds: AtomicU64::new(0),
    rebuilt_px: AtomicU64::new(0),
    draws: AtomicU64::new(0),
    snapshots: AtomicU64::new(0),
    snapshot_us: AtomicU64::new(0),
    content_bytes: AtomicU64::new(0),
};

/// Unknown (no glass pipeline made yet), supported, not supported (`gpu::Pipeline::new`).
const UNKNOWN: u8 = 0;
const YES: u8 = 1;
const NO: u8 = 2;
static SUPPORT: AtomicU8 = AtomicU8::new(UNKNOWN);
/// The wgpu adapter's kind: unknown (not probed yet), hardware, software (lavapipe, llvmpipe,
/// WARP: a CPU rasteriser behind wgpu, treated like the CPU renderer: no glass, no fades).
static ADAPTER: AtomicU8 = AtomicU8::new(UNKNOWN);
static PROBING: AtomicBool = AtomicBool::new(false);

/// The glass pipeline was made: whether this device can draw it (storage buffers in fragment
/// shaders, the pipelines valid).
pub(crate) fn note_support(ok: bool) {
    SUPPORT.store(if ok { YES } else { NO }, Ordering::Relaxed);
}

/// The glass pipeline is being made (`Err`), or was made then (`Ok`).
static COMING: Mutex<Option<Result<Instant, ()>>> = Mutex::new(None);

pub(crate) fn note_coming(making: bool) {
    let state = if making { Err(()) } else { Ok(Instant::now()) };
    *COMING.lock().unwrap_or_else(|e| e.into_inner()) = Some(state);
}

/// The glass is on its way (its pipeline is being made on its thread, or it fades in over the flat
/// faces now): frames are wanted, or a still window would never show it.
pub fn coming() -> bool {
    match *COMING.lock().unwrap_or_else(|e| e.into_inner()) {
        None => false,
        Some(Err(())) => true,
        // (twice its length: the first frame with it may be a little late)
        Some(Ok(at)) => at.elapsed() < super::motion::CHROME_IN * 2,
    }
}

/// Whether this device draws glass: `None` until the first glass pipeline is made.
pub fn support() -> Option<bool> {
    match SUPPORT.load(Ordering::Relaxed) {
        YES => Some(true),
        NO => Some(false),
        _ => None,
    }
}

/// Tests: as if the pipeline had (or had not, or not yet) been made.
#[doc(hidden)]
pub fn force_support(support: Option<bool>) {
    let v = match support {
        Some(true) => YES,
        Some(false) => NO,
        None => UNKNOWN,
    };
    SUPPORT.store(v, Ordering::Relaxed);
}

/// A wgpu adapter of `kind` is a software rasteriser (`DeviceType::Cpu`: lavapipe, llvmpipe,
/// WARP, SwiftShader).
pub fn is_software(kind: wgpu::DeviceType) -> bool {
    kind == wgpu::DeviceType::Cpu
}

/// Records the wgpu adapter's kind (the probe does; tests and the GPU harness say "hardware" to
/// draw glass on lavapipe on purpose).
pub fn note_adapter(kind: wgpu::DeviceType) {
    let v = if is_software(kind) { NO } else { YES };
    ADAPTER.store(v, Ordering::Relaxed);
}

/// Tests and the GPU harness: the adapter counts as hardware (glass and fades on lavapipe).
pub fn assume_hardware() {
    note_adapter(wgpu::DeviceType::DiscreteGpu);
}

/// The adapter probe's verdict so far, without starting it: `true` only once it found a software
/// adapter (fades use it: they must not make start-up pay for a second wgpu instance).
pub fn software_adapter_known() -> bool {
    ADAPTER.load(Ordering::Relaxed) == NO
}

/// The wgpu adapter is a software rasteriser. Unknown counts as hardware; the first call starts a
/// one-time probe on its own thread (iced hands out no adapter information: the probe asks wgpu
/// for the adapter iced's defaults pick, reads its kind and drops it).
// ponytail: the probe mirrors iced's adapter choice (backends and power preference from the
// environment, no surface); read iced's own adapter if it ever exposes it.
pub fn software_adapter() -> bool {
    match ADAPTER.load(Ordering::Relaxed) {
        NO => true,
        YES => false,
        _ => {
            if !PROBING.swap(true, Ordering::Relaxed) {
                let _ = std::thread::Builder::new()
                    .name("adapter probe".into())
                    .spawn(probe);
            }
            false
        }
    }
}

fn probe() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::all()),
        ..wgpu::InstanceDescriptor::from_env_or_default()
    });
    let options = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::from_env()
            .unwrap_or(wgpu::PowerPreference::HighPerformance),
        compatible_surface: None,
        force_fallback_adapter: false,
    };
    let mut request = std::pin::pin!(instance.request_adapter(&options));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let adapter = loop {
        if let std::task::Poll::Ready(a) = request.as_mut().poll(&mut cx) {
            break a;
        }
        std::thread::yield_now();
    };
    match adapter {
        Ok(a) => probed(a.get_info().device_type),
        // (none: iced falls back to the CPU renderer, which the fades see themselves)
        Err(_) => probed(wgpu::DeviceType::Other),
    }
}

/// The probe's answer: it only fills an unknown verdict, so a late probe never undoes what
/// `note_adapter` / `assume_hardware` said first (a test's "hardware" on a software runner).
fn probed(kind: wgpu::DeviceType) {
    let v = if is_software(kind) { NO } else { YES };
    let _ = ADAPTER.compare_exchange(UNKNOWN, v, Ordering::Relaxed, Ordering::Relaxed);
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    /// The macOS CI failure (AC-SC-1 "a cover made now fades in"): the probe thread, started by
    /// another test's glass draw, answered "software" after `assume_hardware` and turned fades off.
    #[test]
    fn a_late_probe_answer_does_not_undo_assume_hardware() {
        assume_hardware();
        probed(wgpu::DeviceType::Cpu);
        assert!(!software_adapter_known());
    }
}

/// The glass look in use (`Style` as a number: Tinted, Liquid, Smoked).
static STYLE: AtomicU8 = AtomicU8::new(0);

/// Chooses the glass look (Settings › Appearance › Glass): the next frame draws it, with the
/// same pipeline (only the material's values change).
pub fn set_style(style: Style) {
    STYLE.store(style as u8, Ordering::Relaxed);
}

/// Test hook (as `chrome::keep_rim_under_glass`): the material's saturation, whatever the style
/// says (`u32::MAX`: none).
// ponytail: a test hook in the shipped draw path (one relaxed load per glass draw); a cargo
// feature if the draw path is ever measured on it.
static FORCE_SAT: AtomicU32 = AtomicU32::new(u32::MAX);

#[doc(hidden)]
pub fn force_sat(sat: Option<f32>) {
    FORCE_SAT.store(sat.map_or(u32::MAX, f32::to_bits), Ordering::Relaxed);
}

fn test_sat() -> Option<f32> {
    match FORCE_SAT.load(Ordering::Relaxed) {
        u32::MAX => None,
        bits => Some(f32::from_bits(bits)),
    }
}

pub fn style() -> Style {
    match STYLE.load(Ordering::Relaxed) {
        1 => Style::Liquid,
        2 => Style::Smoked,
        _ => Style::Tinted,
    }
}

/// Turns glass on or off (Reduce transparency): off, every surface keeps its flat fill.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The media stage tells the chrome what lies behind it (call while drawing, inside a `scope`).
pub fn behind(backdrop: Backdrop) {
    if IN_SCOPE.get() {
        BEHIND.with_borrow_mut(|b| *b = Some(backdrop));
    }
}

/// What lies behind the chrome being drawn now, if any.
pub fn current() -> Option<Backdrop> {
    BEHIND.with_borrow(|b| b.clone())
}

/// A media window (`content`): each draw is one frame of glass, and what its stage registers
/// ([`behind`]) is forgotten when the draw ends.
pub fn scope<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(content, Scope)
}

struct Scope;

impl<M> wrap::Hook<M> for Scope {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        struct Close;
        impl Drop for Close {
            fn drop(&mut self) {
                BEHIND.with_borrow_mut(|b| *b = None);
                IN_SCOPE.set(false);
            }
        }
        EPOCH.fetch_add(1, Ordering::Relaxed);
        BEHIND.with_borrow_mut(|b| *b = None);
        IN_SCOPE.set(true);
        let _close = Close;
        content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// Glass for a surface at `bounds` with corner `radius` (logical px) and, when `rim`, its lit rim
/// and edge hairline (none for the viewer's and player's floating chrome, AC-UXF-9), when this frame has a
/// backdrop, glass is on and the renderer is wgpu. `true`: a glass primitive was drawn (over the
/// caller's flat fill, which stays as the fallback underneath). The caller draws its content in
/// a layer of its own after this (iced draws a layer's quads before its primitives).
pub fn draw(
    renderer: &mut iced::Renderer,
    theme: &iced::Theme,
    style: &renderer::Style,
    bounds: Rectangle,
    radius: f32,
    dark: bool,
    rim: bool,
) -> bool {
    let mut material = self::style().material(themes::c().accent, dark);
    if !rim {
        material = material.rimless();
    }
    draw_material(renderer, theme, style, bounds, radius, dark, material)
}

/// [`draw`] with the glass's `material` given (the dialogs' veil is blur alone).
pub fn draw_material(
    renderer: &mut iced::Renderer,
    theme: &iced::Theme,
    style: &renderer::Style,
    bounds: Rectangle,
    radius: f32,
    dark: bool,
    mut material: material::Material,
) -> bool {
    // (support unknown: drawn, so the pipeline gets made, over the caller's flat face)
    if !enabled() || !matches!(renderer, iced::Renderer::Primary(_)) || support() == Some(false) {
        return false;
    }
    // (the adapter probe waits for a backdrop: a start-up chrome with nothing behind it costs no
    // second wgpu instance)
    let Some(backdrop) = current() else {
        return false;
    };
    if software_adapter() {
        return false;
    }
    // (inside a `fade` scope: at its opacity, where its shift draws the content)
    let alpha = super::fade::alpha();
    if alpha <= 0.0 {
        return true;
    }
    let shift = super::fade::shift();
    // (2 px round it: the glass's darkened outer hairline sits just outside its shape. Where it is
    // laid out: the shift is in the renderer's transformation too, which moves this clip, and moved
    // twice it cut the glass off while its words slid on)
    let room = bounds.expand(2.0);
    let bounds = shift.map(bounds);
    let radius = radius * shift.scale;
    let epoch = EPOCH.load(Ordering::Relaxed);
    if let Some(sat) = test_sat() {
        material.sat = sat;
    }
    // iced hands a primitive to the renderer through its shader widget only: draw one, once
    let shader = iced::widget::Shader::<(), _>::new(Once(Cell::new(Some(gpu::Primitive::new(
        epoch, bounds, radius, dark, alpha, backdrop, material,
    )))));
    let tree = Tree {
        tag: tree::Tag::of::<()>(),
        state: tree::State::new(()),
        children: Vec::new(),
    };
    let node = layout::Node::new(room.size()).move_to(room.position());
    Widget::<(), iced::Theme, iced::Renderer>::draw(
        &shader,
        &tree,
        renderer,
        theme,
        style,
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &room,
    );
    true
}

/// [`draw`] draws glass here now **for sure**: glass is on, the renderer is wgpu on a hardware
/// adapter, the device is known to draw it and something lies behind (a media stage's picture or
/// a window snapshot). Only then may a surface leave out its flat face.
pub fn available(renderer: &iced::Renderer) -> bool {
    enabled()
        && matches!(renderer, iced::Renderer::Primary(_))
        && support() == Some(true)
        && current().is_some()
        && !software_adapter()
}

/// A shader program that hands over one primitive.
struct Once(Cell<Option<gpu::Primitive>>);

impl<M> iced::widget::shader::Program<M> for Once {
    type State = ();
    type Primitive = gpu::Primitive;

    fn draw(&self, _: &(), _: mouse::Cursor, bounds: Rectangle) -> gpu::Primitive {
        // (drawn twice: an empty surface, which `prepare` skips)
        self.0
            .take()
            .unwrap_or_else(|| gpu::Primitive::empty(bounds))
    }
}

/// A still picture fitted whole in its space (`media::contain`) that is also what lies behind the
/// chrome (the Player's still frame in renders and tests, where no video surface runs).
// ponytail: registers the still itself (any size) as the backdrop; give it a small copy if a
// shipped path ever shows a still under glass.
pub fn contained<'a, M: 'a>(handle: Handle, stage: Color) -> Element<'a, M> {
    contained_round(handle, stage, 0.0)
}

/// [`contained`] with corners of `radius`.
pub fn contained_round<'a, M: 'a>(handle: Handle, stage: Color, radius: f32) -> Element<'a, M> {
    wrap::wrap(
        super::media::contain_round(handle.clone(), radius),
        Contained {
            handle,
            stage,
            cover: false,
        },
    )
}

/// A small picture that fills its space (`media::cover_round`) and is what lies behind the chrome.
pub fn covered<'a, M: 'a>(handle: Handle, stage: Color, radius: f32) -> Element<'a, M> {
    wrap::wrap(
        super::media::cover_round(handle.clone(), radius),
        Contained {
            handle,
            stage,
            cover: true,
        },
    )
}

struct Contained {
    handle: Handle,
    stage: Color,
    cover: bool,
}

impl<M> wrap::Hook<M> for Contained {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
        let Handle::Rgba { width, height, .. } = &self.handle else {
            return;
        };
        let b = layout.bounds();
        let (fw, fh) = (*width.max(&1) as f32, *height.max(&1) as f32);
        let (across, down) = (b.width / fw, b.height / fh);
        let z = match self.cover {
            true => across.max(down),
            false => across.min(down),
        };
        let (w, h) = (fw * z, fh * z);
        behind(Backdrop {
            source: Source::Image(self.handle.clone()),
            at: Rectangle {
                x: b.x + (b.width - w) / 2.0,
                y: b.y + (b.height - h) / 2.0,
                width: w,
                height: h,
            },
            turns: 0,
            stage: self.stage,
        });
    }
}

/// A small copy of `rgba` (`w` × `h`) at most [`BACKDROP_MAX`] px on its long side, by box
/// averaging: the photo's backdrop for glass. Off the UI thread (the decode pool calls it).
pub fn backdrop_copy(rgba: &[u8], w: u32, h: u32) -> Handle {
    let (w, h) = (w.max(1), h.max(1));
    let step = w.max(h).div_ceil(BACKDROP_MAX).max(1);
    let (ow, oh) = (w.div_ceil(step), h.div_ceil(step));
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for oy in 0..oh {
        for ox in 0..ow {
            let (x0, y0) = (ox * step, oy * step);
            let (x1, y1) = ((x0 + step).min(w), (y0 + step).min(h));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let row = (y * w) as usize * 4;
                for x in x0..x1 {
                    let i = row + x as usize * 4;
                    if let Some(px) = rgba.get(i..i + 4) {
                        for (s, v) in sum.iter_mut().zip(px) {
                            *s += u32::from(*v);
                        }
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)).max(1);
            let o = ((oy * ow + ox) * 4) as usize;
            for (k, s) in sum.iter().enumerate() {
                out[o + k] = (s / n) as u8;
            }
        }
    }
    crate::upload::handle(ow, oh, out)
}

#[cfg(test)]
mod tests;
