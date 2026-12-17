// SPDX-License-Identifier: GPL-3.0-or-later
//! A page that has faded away leaves nothing on the real renderer (owner reports: Settings'
//! Appearance page showed dimly under Sources; the song view stayed half-clear after Back).
//! Real wgpu frames (lavapipe in CI): the window as a run of ticks draws it, compared with the
//! same window built at rest.
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
use std::time::Duration;

use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{Direction, ThemeId};

mod common;
use common::mock_library::{SIZE, state};

static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn draw(r: &mut iced::Renderer, s: &State, kept: &mut Kept) -> Vec<u8> {
    gpu::frame_kept(
        r,
        kept,
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
    .2
}

fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = (a.chunks(4).zip(b.chunks(4)))
        .map(|(p, q)| (0..3).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>())
        .sum();
    sum as f64 / (a.len() / 4 * 3) as f64
}

/// Settings open on `page`, at rest, in a window that has drawn.
fn open(r: &mut iced::Renderer, page: SettingsPage) -> (State, Kept) {
    let mut s = state(ThemeId::Sapphire);
    s.window_size = SIZE;
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let mut kept = Kept::default();
    let _ = draw(r, &s, &mut kept);
    let _ = s.update(Message::OpenSettings);
    if page != SettingsPage::Appearance {
        let _ = s.update(Message::SettingsPage(page));
    }
    rest(r, &mut s, &mut kept);
    (s, kept)
}

/// Ticks past every animation, drawing each.
fn rest(r: &mut iced::Renderer, s: &mut State, kept: &mut Kept) {
    let t0 = s.now;
    for i in 1..=60u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let _ = draw(r, s, kept);
    }
}

#[test]
fn a_settings_page_that_left_leaves_nothing_behind() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "no adapter"
        );
        return;
    };
    common::gpu();
    let (reference, mut k) = open(&mut r, SettingsPage::Sources);
    let want = draw(&mut r, &reference, &mut k);
    let (mut s, mut kept) = open(&mut r, SettingsPage::Appearance);
    let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Sources));
    let t0 = s.now;
    let mut worst = 0.0f64;
    for i in 1..=40u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let got = draw(&mut r, &s, &mut kept);
        let d = mean_diff(&got, &want);
        eprintln!("frame {i} ({} ms): diff to rest {d:.3}", i * 16);
        worst = d;
    }
    assert!(
        worst < 0.05,
        "the frame after the switch still shows the old page ({worst:.3})"
    );
}

/// The page's frame at 256 ms (the end of the slide) is the new page, and no frame of the
/// switch shows the old page's mode and theme cards over the new one (they drew with fixed
/// colours, fully opaque, until the move ended, then vanished at once).
#[test]
fn the_old_settings_page_is_gone_before_the_new_one_shows() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else { return };
    common::gpu();
    let (reference, mut k) = open(&mut r, SettingsPage::Sources);
    let want = draw(&mut r, &reference, &mut k);
    let (mut s, mut kept) = open(&mut r, SettingsPage::Appearance);
    let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
    let t0 = s.now;
    for i in 1..=16u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let got = draw(&mut r, &s, &mut kept);
        let d = mean_diff(&got, &want);
        if i == 16 {
            assert!(d < 1.0, "256 ms: the old page is still drawn ({d:.2})");
        }
    }
}

fn dist_to_segment(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2: f32 = ab.iter().map(|x| x * x).sum();
    let t = match len2 > 0.0 {
        true => (ap.iter().zip(ab).map(|(x, y)| x * y).sum::<f32>() / len2).clamp(0.0, 1.0),
        false => 0.0,
    };
    (0..3)
        .map(|i| (p[i] - (a[i] + ab[i] * t)).powi(2))
        .sum::<f32>()
        .sqrt()
}

/// The song stage folding away over a page with bright tiles: wherever the page differs from the
/// stage's backdrop, every pixel of every frame lies between the two (the page and the backdrop
/// blended, or the backdrop and the words) and never the words through the page (a double
/// exposure).
#[test]
fn the_song_stage_exit_never_mixes_its_words_with_the_page() {
    use lucidra_app::current;
    use lucidra_app::player::Track;
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else { return };
    common::gpu();
    let mut s = state(ThemeId::Sapphire);
    s.window_size = SIZE;
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    s.player
        .queue
        .add(["/m/a.flac", "/m/b.flac"].map(|p| Track::new(p.into())));
    s.player.queue.set_current(0);
    let _ = s.update(Message::Current(current::Msg::Toggle));
    // (a frame as the stage opens: its grow begins there, AC-OL-4)
    let _ = s.update(Message::Tick(s.now));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let mut kept = Kept::default();
    let _ = draw(&mut r, &s, &mut kept);
    let stage = draw(&mut r, &s, &mut kept);
    let _ = s.update(Message::Current(current::Msg::Collapse));
    let t0 = s.now;
    let mut frames = Vec::new();
    for i in 1..=40u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        frames.push(draw(&mut r, &s, &mut kept));
    }
    let page = frames.last().unwrap().clone();
    let back = lucidra_kit::media::stage_colour(lucidra_kit::media::Stage::Theme);
    let b = [back.r * 255.0, back.g * 255.0, back.b * 255.0];
    let px = |f: &[u8], i: usize| {
        [
            f32::from(f[i * 4]),
            f32::from(f[i * 4 + 1]),
            f32::from(f[i * 4 + 2]),
        ]
    };
    let n = page.len() / 4;
    let pages: Vec<usize> = (0..n)
        // (not the corner where the pill itself comes in)
        .filter(|&i| !(i % 1280 > 700 && i / 1280 > 500))
        .filter(|&i| dist_to_segment(px(&page, i), b, b) > 60.0)
        .collect();
    assert!(
        pages.len() > 5_000,
        "the page has bright tiles under the stage ({})",
        pages.len()
    );
    assert!(mean_diff(&stage, &page) > 5.0, "the stage covered the page");
    for (n, f) in frames.iter().enumerate() {
        let worst = pages
            .iter()
            .map(|&i| {
                // (the page and the backdrop blended, or the backdrop and the stage's words)
                let p = px(f, i);
                dist_to_segment(p, px(&page, i), b).min(dist_to_segment(p, b, px(&stage, i)))
            })
            .fold(0.0f32, f32::max);
        eprintln!("frame {n}: worst {worst:.0}");
        assert!(
            worst < 24.0,
            "frame {n}: a pixel shows more than the page and the backdrop ({worst:.0})"
        );
    }
}

/// A page switch from the sidebar (Timeline to Videos) on real frames: the old page leaves, then
/// the new one comes; the frames end as the page at rest, and the middle one shows neither
/// page's content (no overlap of "Timeline" and "Videos" titles).
#[test]
fn a_page_switch_shows_one_page_at_a_time() {
    use lucidra_app::route::Route;
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else { return };
    common::gpu();
    let mut s = state(ThemeId::Sapphire);
    s.window_size = SIZE;
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let mut kept = Kept::default();
    rest(&mut r, &mut s, &mut kept);
    let old = draw(&mut r, &s, &mut kept);
    let _ = s.update(Message::Go(Route::Videos));
    rest(&mut r, &mut s, &mut kept);
    let new = draw(&mut r, &s, &mut kept);
    let _ = s.update(Message::Go(Route::Timeline));
    rest(&mut r, &mut s, &mut kept);
    let _ = s.update(Message::Go(Route::Videos));
    let t0 = s.now;
    // the content card (right of the sidebar)
    let inside = |i: usize| i % 1280 > 300 && i / 1280 > 60 && i / 1280 < 760;
    let differs = |a: &[u8], b: &[u8], i: usize| {
        (0..3)
            .map(|k| u32::from(a[i * 4 + k].abs_diff(b[i * 4 + k])))
            .sum::<u32>()
            > 40
    };
    let n = old.len() / 4;
    let content: Vec<usize> = (0..n)
        .filter(|&p| inside(p) && differs(&old, &new, p))
        .collect();
    assert!(
        content.len() > 5_000,
        "the pages differ ({})",
        content.len()
    );
    // (how many of the pages' own pixels each frame still shows as the old page's, or as the new's)
    for i in 1..=18u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let f = draw(&mut r, &s, &mut kept);
        let as_old = content.iter().filter(|&&p| !differs(&f, &old, p)).count();
        let as_new = content.iter().filter(|&&p| !differs(&f, &new, p)).count();
        eprintln!(
            "{} ms: old {as_old} new {as_new} of {}",
            i * 16,
            content.len()
        );
        // one at a time: a frame is not mostly both pages
        assert!(
            as_old.min(as_new) * 5 < content.len(),
            "{} ms: both pages show ({as_old} / {as_new})",
            i * 16
        );
    }
    let end = draw(&mut r, &s, &mut kept);
    assert!(mean_diff(&end, &new) < 0.05, "ends as the new page");
}
