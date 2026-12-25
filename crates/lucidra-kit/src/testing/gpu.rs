// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless renders on the GPU (iced's wgpu renderer, offscreen): what the CPU goldens cannot
//! show — the Liquid Glass chrome (`glass`). On a machine with no GPU, Mesa's lavapipe (a Vulkan
//! software rasterizer) stands in, as in CI. `None` where no wgpu adapter exists at all.
use std::time::{Duration, Instant};

use iced::advanced::renderer::{self, Headless};
use iced::{Color, Element, Pixels, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use super::super::{dir, themes};
use super::{Direction, ThemeId};

/// A future polled to its end on this thread (wgpu's native adapter and device requests are
/// ready at once; the loop only guards against one that is not).
pub fn block_on<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

/// iced's wgpu renderer, offscreen, with the app's fonts (`None`: no adapter).
pub fn renderer() -> Option<iced::Renderer> {
    super::super::text::load();
    // (the GPU tests draw glass and fades on lavapipe on purpose)
    super::super::glass::assume_hardware();
    let r = block_on(<iced::Renderer as Headless>::new(
        super::super::text::ui_font(),
        Pixels(16.0),
        Some("wgpu"),
    ))?;
    matches!(r, iced::Renderer::Primary(_)).then_some(r)
}

/// The adapter's name as iced reports it (`wgpu`; the device is in the log).
pub fn name(r: &iced::Renderer) -> String {
    r.name()
}

/// One frame of `view` at `logical` × `scale` in `theme` / `direction` on `r`: its RGBA pixels
/// and how long the draw and the GPU work took (`screenshot` waits for the GPU).
pub fn frame<'a, M: 'a>(
    r: &mut iced::Renderer,
    view: impl FnOnce() -> Element<'a, M>,
    logical: Size,
    scale: f32,
    theme: ThemeId,
    direction: Direction,
) -> (u32, u32, Vec<u8>, Duration) {
    frame_kept(
        r,
        &mut Kept::default(),
        view,
        logical,
        scale,
        theme,
        direction,
    )
}

/// Frames of `frame` until the picture is on screen and still: iced_wgpu uploads a photo on a
/// worker thread, so the first frames (and any run of equal ones before the upload lands) have no
/// photo. Done when the last three frames agree and the middle of the frame is not bare (more than
/// a few colours: a photo, not the stage). A frame that never settles fails loudly after
/// `SETTLE_MAX` frames. Use it for every test that reads pixels of a picture.
pub fn settle(mut frame: impl FnMut() -> (u32, u32, Vec<u8>, Duration)) -> (u32, u32, Vec<u8>) {
    const SETTLE_MAX: u32 = 300;
    let mut prev = frame();
    let mut same = 0;
    for _ in 0..SETTLE_MAX {
        // (the upload thread gets the CPU a moment, a frame on lavapipe takes longer anyway)
        std::thread::sleep(Duration::from_millis(5));
        let next = frame();
        same = if next.2 == prev.2 { same + 1 } else { 0 };
        prev = next;
        if same >= 2 && textured(prev.0, prev.1, &prev.2) {
            return (prev.0, prev.1, prev.2);
        }
    }
    panic!("the frame never settled with a picture in it ({SETTLE_MAX} frames)");
}

/// The middle quarter of the frame holds many colours (a photo, not the stage colour).
fn textured(w: u32, h: u32, px: &[u8]) -> bool {
    let mut seen = std::collections::HashSet::new();
    for y in h / 4..h * 3 / 4 {
        for x in w / 4..w * 3 / 4 {
            let i = ((y * w + x) * 4) as usize;
            seen.insert([px[i], px[i + 1], px[i + 2]]);
            if seen.len() >= 300 {
                return true;
            }
        }
    }
    false
}

/// The widget state kept from one frame to the next, as a window keeps it (a snapshot taken
/// once, a scroll position).
#[derive(Default)]
pub struct Kept(Option<Cache>);

/// [`frame`] with the widget state of the frames before it (`kept`), as the app draws.
pub fn frame_kept<'a, M: 'a>(
    r: &mut iced::Renderer,
    kept: &mut Kept,
    view: impl FnOnce() -> Element<'a, M>,
    logical: Size,
    scale: f32,
    theme: ThemeId,
    direction: Direction,
) -> (u32, u32, Vec<u8>, Duration) {
    frame_in(r, kept, view, logical, scale, theme.theme(), direction)
}

/// [`frame_kept`] in any kit theme (Midnight is not one of the two `ThemeId`s).
pub fn frame_in<'a, M: 'a>(
    r: &mut iced::Renderer,
    kept: &mut Kept,
    view: impl FnOnce() -> Element<'a, M>,
    logical: Size,
    scale: f32,
    theme: &'static themes::Theme,
    direction: Direction,
) -> (u32, u32, Vec<u8>, Duration) {
    let before = themes::base();
    themes::set(theme);
    let _dir = dir::scope(direction.is_rtl());
    let (w, h) = (
        (logical.width * scale).round() as u32,
        (logical.height * scale).round() as u32,
    );
    let started = Instant::now();
    let element = view();
    let mut ui = UserInterface::build(element, logical, kept.0.take().unwrap_or_default(), r);
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    ui.draw(r, &Theme::Dark, &style, mouse::Cursor::Unavailable);
    kept.0 = Some(ui.into_cache());
    let bg = themes::c().bg;
    let px = r.screenshot(Size::new(w, h), scale, bg);
    let took = started.elapsed();
    themes::set(before);
    (w, h, px, took)
}
