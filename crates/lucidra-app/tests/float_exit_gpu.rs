// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's floating card leaves as one thing (owner 2027-01-01: "when i close the video widget
//! it goes in this way instead of smooth animation like fade"): its picture, its glass, its words
//! and its buttons fade together, each in its own place. Before, the picture went at once, the row
//! jumped to the card's top, and the title stood there solid until the end.
//!
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! `LUCIDRA_EXIT_PNG=<dir>`: writes the frames there.
use std::time::Duration;

mod common;
use common::floating::{film_in_card, settle, song};
use common::mock_library::{SIZE, state};
use lucidra_app::app::{Message, State};
use lucidra_app::current;
use lucidra_kit::float_player::{self as fp, Press};
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_player::{Frame, Frames};

fn draw(r: &mut iced::Renderer, s: &State, kept: &mut Kept, theme: ThemeId) -> Vec<u8> {
    gpu::frame_kept(
        r,
        kept,
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        theme,
        Direction::Ltr,
    )
    .2
}

/// A film in the card whose picture comes from the player, as in the app (no still): orange.
fn live_film(theme: ThemeId) -> State {
    let mut s = state(theme);
    film_in_card(&mut s);
    s.video.still = None;
    let frames = Frames::new();
    frames.set_video(408, 230);
    let mut back = Frame::default();
    back.reserve(408, 230);
    for px in back.data.chunks_mut(4) {
        px.copy_from_slice(&[240, 130, 40, 0]);
    }
    frames.publish(&mut back);
    s.video.frames = Some(frames);
    settle(&mut s);
    s
}

/// How far the pixels of `at` (x, y, w, h) that the card changes are from the page to the card:
/// 1 as the card was, 0 gone. Their mean. (Each part of a card fades on its own, `kit::fade`: over
/// a bright tile the glass under a part adds its own share. So the parts are measured where the
/// page behind them is dark.)
fn part(px: &[u8], card: &[u8], page: &[u8], at: (usize, usize, usize, usize)) -> f32 {
    let (mut sum, mut n) = (0.0, 0);
    for y in at.1..at.1 + at.3 {
        for x in at.0..at.0 + at.2 {
            let i = (y * SIZE.width as usize + x) * 4;
            let d = |a: &[u8], k: usize| f32::from(a[i + k]) - f32::from(page[i + k]);
            if (0..3).any(|k| page[i + k] > 80) {
                continue;
            }
            let k = (0..3)
                .max_by(|a, b| d(card, *a).abs().total_cmp(&d(card, *b).abs()))
                .unwrap();
            // (only pixels the card changes clearly say how much of it is there)
            if d(card, k).abs() < 90.0 {
                continue;
            }
            (sum, n) = (sum + d(px, k) / d(card, k), n + 1);
        }
    }
    assert!(n > 40, "{at:?}: the card changes only {n} pixels there");
    sum / n as f32
}

/// The player `s` draws, closed with ×: each frame of its leaving with the opacity it is meant to
/// have, then the page alone.
#[allow(clippy::type_complexity)]
fn leave(
    r: &mut iced::Renderer,
    s: &mut State,
    name: &str,
) -> (Vec<u8>, Vec<(u64, f32, Vec<u8>)>, Vec<u8>) {
    let theme = ThemeId::Sapphire;
    let mut kept = Kept::default();
    for _ in 0..3 {
        let _ = draw(r, s, &mut kept, theme);
    }
    let card = draw(r, s, &mut kept, theme);
    let save = |at: &str, px: &[u8]| {
        if let Some(dir) = std::env::var_os("LUCIDRA_EXIT_PNG") {
            let to = std::path::Path::new(&dir).join(format!("{name}-{at}.png"));
            testing::write_png(&to, SIZE.width as u32, SIZE.height as u32, px).unwrap();
        }
    };
    save("card", &card);
    // (`settle` put the app's clock a second ahead of the real one, which × is pressed by: a card
    // closed before it came in has nothing to fade)
    let there = s.now + lucidra_kit::motion::TOAST;
    std::thread::sleep(there.saturating_duration_since(std::time::Instant::now()));
    let _ = s.update(Message::Current(current::Msg::Press(Press::Stop)));
    assert!(s.float_shown().is_none() && s.animating(), "on its way out");
    s.current.toast = None; // (it would lie over the words in a window this narrow)
    let t0 = s.now;
    let mut frames = Vec::new();
    for i in 1..=40u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let alpha = s.current.exit.alpha(s.now);
        if !s.current.exit.visible(s.now) {
            break;
        }
        let px = draw(r, s, &mut kept, theme);
        save(&format!("{:03}", i * 16), &px);
        frames.push((i * 16, alpha, px));
    }
    let page = draw(r, s, &mut kept, theme);
    save("page", &page);
    (card, frames, page)
}

/// A place in a frame: left, top, width, height.
type Place = (usize, usize, usize, usize);

/// Every frame has each of `parts` (name, place) there by the fade's own opacity, and no frame
/// takes more than a fifth of it away (a fade that is seen, not a cut).
fn fades_as_one(r: &mut iced::Renderer, s: &mut State, name: &str, parts: &[(&str, Place)]) {
    let (card, frames, page) = leave(r, s, name);
    assert!(frames.len() >= 12, "{name}: {} frames", frames.len());
    let mut before = 1.0;
    for (ms, alpha, px) in &frames {
        assert!(
            (0.0..0.2).contains(&(before - alpha)),
            "{name} {ms} ms: {before:.2} to {alpha:.2} in a frame"
        );
        before = *alpha;
        for (what, at) in parts {
            let there = part(px, &card, &page, *at);
            eprintln!("{name} {ms} ms: {what} {there:.2} at {alpha:.2}");
            assert!(
                (there - alpha).abs() < 0.12,
                "{name} {ms} ms: the {what} is {there:.2} there at {alpha:.2}"
            );
        }
    }
}

static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn renderer() -> Option<iced::Renderer> {
    let r = gpu::renderer();
    assert!(
        r.is_some() || std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
        "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
    );
    if r.is_none() {
        eprintln!("float_exit_gpu: no wgpu adapter, skipped");
    }
    common::gpu();
    r
}

/// The bottom right corner of the player, and where it starts.
fn place(width: f32, height: f32) -> (usize, usize) {
    let (x, y) = (SIZE.width - 8.0 - fp::INSET, SIZE.height - 8.0 - fp::INSET);
    ((x - width) as usize, (y - height) as usize)
}

#[test]
fn the_films_card_fades_as_one() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let mut s = live_film(ThemeId::Sapphire);
    let size = s.float_card();
    let (x, y) = place(size.width, size.height());
    let (w, row) = (size.width as usize, y + 6 + size.picture as usize);
    let parts = [
        (
            "picture",
            (x + 60, y + 30, w - 140, size.picture as usize - 60),
        ),
        ("title", (x + 10, row + 8, 150, 24)),
        ("play button", (w + x - 90, row + 12, 40, 40)),
    ];
    fades_as_one(&mut r, &mut s, "film", &parts);
}

/// Owner, 2027-01-01: "btw same prob happen with the music widget".
#[test]
fn the_songs_pill_fades_as_one() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let mut s = state(ThemeId::Sapphire);
    song(&mut s);
    settle(&mut s);
    let (x, y) = place(s.float_width(), fp::PILL_H);
    let parts = [
        ("art", (x + 10, y + 12, 40, 40)),
        ("title", (x + 60, y + 12, 120, 20)),
        (
            "play button",
            (x + s.float_width() as usize - 190, y + 10, 90, 44),
        ),
    ];
    fades_as_one(&mut r, &mut s, "song", &parts);
}
