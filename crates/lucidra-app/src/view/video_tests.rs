// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn ac_video_6_the_readout_shows_the_speed() {
    assert_eq!(super::speed_label(1.0), "1×");
    assert_eq!(super::speed_label(1.25), "1.25×");
    assert_eq!(super::speed_label(0.5), "0.5×");
    assert_eq!(super::speed_label(4.0), "4×");
}

#[test]
fn review_ab_1_chip_matches_design_height_and_uses_measured_width() {
    let px = lucidra_kit::testing::shot::render(
        iced::widget::container(super::status_chip(
            "A–B",
            "Clear A-B loop",
            crate::video::Msg::AbLoop(crate::video::abloop::Action::ClearAb),
        ))
        .width(200)
        .height(40)
        .into(),
        200,
        40,
    );
    let bg = &px[(39 * 200) * 4..(39 * 200) * 4 + 4];
    // Find the vertical span of pixels drawn by the chip pill (different from background).
    let rows: Vec<usize> = (0..40)
        .filter(|&y| (0..200).any(|x| &px[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4] != bg))
        .collect();
    let h = rows.last().copied().unwrap_or(0) + 1 - rows.first().copied().unwrap_or(0);
    // Design ab_chip is Role::CONTROL (~13 px line height) + 2*4 px padding = 24..28 px,
    // not chip::chip's 20 px fixed height.
    assert!(
        h >= 23,
        "expected design ab_chip height >= 23 px (Role::CONTROL + 4x10 pad), got {h} px"
    );
    let s = crate::i18n::s();
    let base = crate::video::Video::default();
    let without = super::title_room(1200.0, &base, s);

    // A-only chip ("A…")
    let mut a_only = crate::video::Video::default();
    a_only.abloop.a = Some(10.0);
    let expected_a = lucidra_kit::chip::ab_chip_width("A…") + lucidra_kit::chip::AB_GAP;
    assert!(
        (without - super::title_room(1200.0, &a_only, s) - expected_a).abs() < 0.01,
        "A-only title_room must deduct measured ab_chip_width(\"A…\") + gap"
    );

    // A–B chip ("A–B")
    let mut ab = crate::video::Video::default();
    ab.abloop.a = Some(10.0);
    ab.abloop.b = Some(20.0);
    let expected_ab = lucidra_kit::chip::ab_chip_width("A–B") + lucidra_kit::chip::AB_GAP;
    assert!(
        (without - super::title_room(1200.0, &ab, s) - expected_ab).abs() < 0.01,
        "A–B title_room must deduct measured ab_chip_width(\"A–B\") + gap"
    );

    // Loop chip ("Loop")
    let mut loop_only = crate::video::Video::default();
    loop_only.abloop.loop_file = true;
    let expected_loop = lucidra_kit::chip::ab_chip_width(s.p_loop_chip) + lucidra_kit::chip::AB_GAP;
    assert!(
        (without - super::title_room(1200.0, &loop_only, s) - expected_loop).abs() < 0.01,
        "Loop title_room must deduct measured ab_chip_width(loop) + gap"
    );

    // Both chips together
    let mut both = ab;
    both.abloop.loop_file = true;
    assert!(
        (without - super::title_room(1200.0, &both, s) - (expected_ab + expected_loop)).abs()
            < 0.01,
        "combined title_room must deduct the sum of both measured chips"
    );
}

#[test]
fn review_ab_5_floating_player_shows_same_chip_and_click_clears() {
    use iced::advanced::clipboard;
    use iced::{Event, Point, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    use lucidra_core::settings::Settings;

    let mut state = crate::app::State::new(Settings::default());
    state.window_size = Size::new(1280.0, 800.0);
    state.video.shown = true;
    state.video.mini = true;
    state.video.loaded = true;
    state.video.duration = Some(100.0);
    state.video.position = 25.0;
    state.video.path = Some("/films/clip.mkv".into());
    state.video.abloop.a = Some(10.0);
    state.video.abloop.b = Some(30.0);

    let s = crate::i18n::s();
    let bounds = Size::new(1280.0, 800.0);
    let with_chip = crate::view::current::layer(&state, s).expect("floating player shown");
    let px_with = lucidra_kit::testing::shot::render(with_chip, 1280, 800);

    let mut clean = crate::app::State::new(Settings::default());
    clean.window_size = bounds;
    clean.video.shown = true;
    clean.video.mini = true;
    clean.video.loaded = true;
    clean.video.duration = Some(100.0);
    clean.video.position = 25.0;
    clean.video.path = Some("/films/clip.mkv".into());
    let without_chip = crate::view::current::layer(&clean, s).expect("floating player shown");
    let px_without = lucidra_kit::testing::shot::render(without_chip, 1280, 800);

    // Find the bounding box of pixels where the A–B chip differs from the clean floating card.
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for y in 0..800usize {
        for x in 0..1280usize {
            let i = (y * 1280 + x) * 4;
            if px_with[i..i + 4] != px_without[i..i + 4] {
                xs.push(x);
                ys.push(y);
            }
        }
    }
    assert!(
        !xs.is_empty(),
        "floating player must render the A–B chip from Video::abloop"
    );
    let cx = (*xs.iter().min().unwrap() + *xs.iter().max().unwrap()) as f32 / 2.0;
    let cy = (*ys.iter().min().unwrap() + *ys.iter().max().unwrap()) as f32 / 2.0;

    // Click the chip's centre on the live floating player layer and verify ClearAb fires.
    let mut r = lucidra_kit::testing::shot::renderer();
    let el = crate::view::current::layer(&state, s).expect("floating player shown");
    let mut ui = UserInterface::build(el, bounds, Cache::default(), &mut r);
    let mut out = Vec::new();
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let _ = ui.update(
        &[press, release],
        mouse::Cursor::Available(Point::new(cx, cy)),
        &mut r,
        &mut clipboard::Null,
        &mut out,
    );
    assert!(
        out.iter().any(|m| matches!(
            m,
            crate::app::Message::Video(crate::video::Msg::AbLoop(
                crate::video::abloop::Action::ClearAb
            ))
        )),
        "clicking the floating-player A–B chip must emit ClearAb, got: {out:?}"
    );
    assert!(
        !out.iter().any(|m| matches!(
            m,
            crate::app::Message::Current(crate::current::Msg::Press(
                lucidra_kit::float_player::Press::Expand
            ))
        )),
        "clicking the chip must not also expand the floating player: {out:?}"
    );
    // Feeding ClearAb into State clears the loop.
    drop(ui);
    let _ = state.update(crate::app::Message::Video(crate::video::Msg::AbLoop(
        crate::video::abloop::Action::ClearAb,
    )));
    assert!(!state.video.abloop.has_ab());
}

#[test]
fn review_ab_5_speed_menu_rows_send_cycle_ab_and_toggle_loop() {
    use iced::advanced::clipboard;
    use iced::{Event, Point, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    use lucidra_core::settings::Settings;

    let mut state = crate::app::State::new(Settings::default());
    let bounds = Size::new(1280.0, 800.0);
    state.window_size = bounds;
    state.video.shown = true;
    state.video.viewport = bounds;
    state.video.loaded = true;
    state.video.duration = Some(100.0);
    state.video.position = 15.0;
    state.video.path = Some("/films/clip.mkv".into());
    state.video.menu = Some(crate::video::Menu::Speed);

    let s = crate::i18n::s();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut saw_cycle = false;
    let mut saw_loop = false;

    // Probe vertical slices through the Speed menu (anchored above the 1x button on the right)
    // to click both the "A-B loop" row and the "Loop this video" row.
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let menu_x = 920.0;
    for y in (420..680).step_by(12) {
        let mut ui = UserInterface::build(super::view(&state, s), bounds, Cache::default(), &mut r);
        let mut out = Vec::new();
        let _ = ui.update(
            &[press.clone(), release.clone()],
            mouse::Cursor::Available(Point::new(menu_x, y as f32)),
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
        for m in &out {
            if matches!(
                m,
                crate::app::Message::Video(crate::video::Msg::AbLoop(
                    crate::video::abloop::Action::CycleAb
                ))
            ) {
                saw_cycle = true;
            }
            if matches!(
                m,
                crate::app::Message::Video(crate::video::Msg::AbLoop(
                    crate::video::abloop::Action::ToggleLoop
                ))
            ) {
                saw_loop = true;
            }
        }
        if saw_cycle && saw_loop {
            break;
        }
    }
    assert!(
        saw_cycle,
        "clicking 'A-B loop' row in Speed menu must send CycleAb"
    );
    assert!(
        saw_loop,
        "clicking 'Loop this video' row in Speed menu must send ToggleLoop"
    );
}

/// The owner's film: its name, once (the card's title and the Up next row both read
/// `Video::title`).
#[test]
fn player_bar_2_the_film_title_is_its_stem_once() {
    let mut v = crate::video::Video::default();
    let stem = "[Reaktor] Akira - 30th Anniversary [1080p][x265][10-bit][Dual-Audio]";
    v.path = Some(format!("/films/{stem}.mkv").into());
    assert_eq!(v.title(), stem);
}

fn state_at(w: f32, panel: bool) -> crate::app::State {
    let mut s = crate::app::State::new(lucidra_core::settings::Settings::default());
    s.window_size = iced::Size::new(w, 700.0);
    s.settings.player.panel = panel;
    s
}

/// Owner, 2026-12-15: the bar never moves or changes width when Up next opens.
#[test]
fn player_bar_1_the_card_does_not_move_when_the_panel_opens() {
    for w in [720.0, 800.0, 1280.0, 1440.0, 2000.0] {
        assert_eq!(
            super::geometry(&state_at(w, false)),
            super::geometry(&state_at(w, true))
        );
        let (cw, gap) = super::geometry(&state_at(w, true));
        assert_eq!(cw, (w - 48.0).min(1200.0));
        assert!((gap - (w - cw) / 2.0).abs() < 0.01);
    }
}

/// The panel never covers the bar: it stops above it where they would overlap (1280, 1440),
/// and keeps its usual inset where they cannot (2000).
#[test]
fn player_bar_1_the_panel_stops_above_the_bar_where_they_overlap() {
    let edge = lucidra_kit::tokens::viewer::EDGE;
    for w in [800.0, 1280.0, 1440.0] {
        let s = state_at(w, true);
        assert_eq!(
            super::panel_bottom(&s),
            edge + super::CARD_H + super::MENU_GAP,
            "w {w}"
        );
    }
    assert_eq!(super::panel_bottom(&state_at(2000.0, true)), edge);
}

/// Owner 2026-12-23: "Volume 65%" lay over "Zoom 110 %". The zoom label waits until the volume
/// note is off the screen, its fade out included.
#[test]
fn owner_2026_12_23_the_zoom_label_waits_for_the_volume_note() {
    use crate::app::{Message, State};
    use std::time::{Duration, Instant};
    lucidra_kit::fade::set_cpu(false);
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.video.shown = true;
    assert!(
        !super::note_on_screen(&s),
        "at rest: the zoom label may show"
    );
    s.video.volume_note = Some(Instant::now());
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(super::note_on_screen(&s));
    std::thread::sleep(Duration::from_millis(400));
    let _ = s.update(Message::Tick(Instant::now()));
    // gone as asked, still fading out
    s.video.volume_note = None;
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(super::note_on_screen(&s), "its copy is still fading");
    std::thread::sleep(Duration::from_millis(600));
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(!super::note_on_screen(&s));
}
