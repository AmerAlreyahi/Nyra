// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/dropdown.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
/// W90d.4: a menu is as wide as its longest label (an Arabic + Latin label is never cut).
#[test]
fn a_menu_fits_its_longest_label() {
    let rows = vec![
        (
            "Walkthrough: GIF, MP4, WebM and a much longer label than that".to_string(),
            false,
            (),
        ),
        ("x".to_string(), false, ()),
    ];
    assert!(menu_fit(&rows) > 260.0, "{}", menu_fit(&rows));
    assert!(menu_fit::<()>(&[]) < 20.0 + 2.0 * MENU_PAD + 5.0);
}

use iced::{Point, Size};

use super::super::testing::shot;

const LANGS: [&str; 6] = ["Arabic", "English", "Japanese", "العربية", "Hindi", "Wolof"];

/// Changing a dropdown's value leaves no part of the old text on screen
/// (#53): each change redrawn only where it differs, as the window does,
/// equals the same view drawn whole, at 100 % and 150 %.
#[test]
fn a_changed_dropdown_leaves_no_ghost_text() {
    for scale in [1.0, 1.5] {
        let view = |i: usize| {
            (i <= 20).then(|| {
                let field = super::dropdown(&LANGS[..], Some(LANGS[i % LANGS.len()]), "", |_| ());
                iced::widget::container(field).padding(20).into()
            })
        };
        let size = iced::Size::new(360.0, 80.0);
        let (window, fresh) = shot::redrawn(view, size, scale);
        let differ = window.iter().zip(&fresh).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "{differ} stale bytes at {scale}x");
    }
}

/// The open menu as drawn, longer than it can show: the kit's rows, the
/// kit's scrollbar (the same as every scroll area), in both themes.
#[test]
fn the_open_menu_matches_its_golden_image() {
    use super::super::testing::golden;
    const MANY: [&str; 14] = [
        "Arabic", "Chinese", "Dutch", "English", "French", "German", "Hindi", "Italian",
        "Japanese", "Korean", "Polish", "Russian", "Spanish", "Turkish",
    ];
    if !golden::enabled() {
        return;
    }
    let size = Size::new(340.0, 360.0);
    let at = Point::new(60.0, 36.0);
    golden::each_theme(|theme, failed| {
        let view = || {
            iced::widget::container(super::dropdown(&MANY[..], Some("English"), "", |_| ()))
                .padding(20)
                .width(iced::Fill)
                .height(iced::Fill)
                .into()
        };
        let px = shot::after_clicks(view, size, &[at]);
        let name = format!("dropdown_open-{}@1x", theme.id);
        if let Err(e) = golden::compare("kit", &name, 340, 360, &px) {
            failed.push(e);
        }
    });
}

/// A combo as the Model row shows it: a value, a note, rows with the
/// provider's price tags, the typed id, the foot's action.
fn combo_view(more: usize) -> iced::Element<'static, &'static str> {
    let mut rows = vec![
        ("gemini-flash-lite-latest".into(), None, true, "a"),
        (
            "gemini-3.8-flash".into(),
            Some("Free tier at Google".to_string()),
            false,
            "b",
        ),
        (
            "gemini-4-argon".into(),
            Some("Paid at Google".to_string()),
            false,
            "c",
        ),
    ];
    rows.extend((0..more).map(|i| (format!("model-{i}"), None, false, "m")));
    let search = super::Search {
        id: "combo-search",
        hint: "Search or type a model id",
        query: "",
        on_query: Box::new(|_| "typed"),
        on_submit: "first",
    };
    let field = super::combo(
        Some("gemini-flash-lite-latest"),
        "",
        search,
        Some("Pricing is set by Google".to_string()),
        rows,
        Some(("Load models from Google Gemini".to_string(), Some("load"))),
        "open",
    );
    iced::widget::container(field)
        .padding(20)
        .width(iced::Fill)
        .height(iced::Fill)
        .into()
}

/// The Model row with long OpenRouter ids and tags: the opener's value and
/// every row on one line, cut in the middle, tags clear of the ids.
#[test]
fn the_open_combo_with_long_ids_matches_its_golden_image() {
    use super::super::testing::golden;
    if !golden::enabled() {
        return;
    }
    let long = "nvidia/nemotron-3-ultra-550b-a55b-instruct-extra-long-id:free";
    golden::each_theme(|theme, failed| {
        let view = || {
            let rows = vec![
                (
                    "openrouter/free".into(),
                    Some("Free at OpenRouter".to_string()),
                    false,
                    "a",
                ),
                (
                    long.into(),
                    Some("Free at OpenRouter".to_string()),
                    true,
                    "b",
                ),
                (
                    "anthropic/claude-sonnet-5.5".into(),
                    Some("Paid at OpenRouter".to_string()),
                    false,
                    "c",
                ),
                (
                    "a-provider/an-extremely-long-model-name-for-a-vision-chat-model".into(),
                    None,
                    false,
                    "d",
                ),
            ];
            let search = super::Search {
                id: "combo-search",
                hint: "Search or type a model id",
                query: "",
                on_query: Box::new(|_| "typed"),
                on_submit: "first",
            };
            let field = super::combo(Some(long), "", search, None, rows, None, "open");
            iced::widget::container(field)
                .padding(20)
                .width(iced::Fill)
                .height(iced::Fill)
                .into()
        };
        let px = shot::after_clicks(view, Size::new(400.0, 260.0), &[Point::new(60.0, 36.0)]);
        let name = format!("combo_long_open-{}@1x", theme.id);
        if let Err(e) = golden::compare("kit", &name, 400, 260, &px) {
            failed.push(e);
        }
    });
}

/// The open combo in both themes.
#[test]
fn the_open_combo_matches_its_golden_image() {
    use super::super::testing::golden;
    if !golden::enabled() {
        return;
    }
    golden::each_theme(|theme, failed| {
        let px = shot::after_clicks(
            || combo_view(0),
            Size::new(400.0, 300.0),
            &[Point::new(60.0, 36.0)],
        );
        let name = format!("combo_open-{}@1x", theme.id);
        if let Err(e) = golden::compare("kit", &name, 400, 300, &px) {
            failed.push(e);
        }
    });
}

/// Opening says so (the caller focuses the search); the foot's action
/// leaves the menu open, so a row can still be picked after it.
#[test]
fn the_combo_foot_keeps_it_open() {
    let size = Size::new(400.0, 300.0);
    // opener 20..52; menu from 56: 4 in, search 32, gap 4, note 24, rows 30 each
    let (opener, row_b, foot) = (
        Point::new(60.0, 36.0),
        Point::new(60.0, 120.0 + 45.0),
        Point::new(60.0, 120.0 + 90.0 + 9.0 + 15.0),
    );
    let got = shot::clicks(|| combo_view(0), size, &[opener, foot, row_b]);
    assert_eq!(got, ["open", "load", "b"]);
    // a row closes it: the next click there picks nothing
    let got = shot::clicks(|| combo_view(0), size, &[opener, row_b, row_b]);
    assert_eq!(got, ["open", "b"]);
    // a long list scrolls inside; the foot stays at the menu's end (360 in)
    let size = Size::new(400.0, 480.0);
    let foot = Point::new(60.0, 56.0 + 4.0 + 360.0 - 15.0);
    let got = shot::clicks(|| combo_view(60), size, &[opener, foot]);
    assert_eq!(got, ["open", "load"]);
}

/// `open` opens a combo by its search's id (an error card's "Choose
/// another model"): a row can be picked with no click on the opener;
/// another id opens nothing.
#[test]
fn open_opens_the_combo_by_its_id() {
    let size = Size::new(400.0, 300.0);
    let row_b = Point::new(60.0, 120.0 + 45.0);
    let mut op = super::open_op::<()>("combo-search");
    let got = shot::clicks_after(|| combo_view(0), size, Some(&mut op), &[row_b]);
    assert_eq!(got, ["b"]);
    let mut op = super::open_op::<()>("another");
    let got = shot::clicks_after(|| combo_view(0), size, Some(&mut op), &[row_b]);
    assert!(got.is_empty(), "{got:?}");
}

/// A click opens the menu (the kit's rows, every choice), a row's click
/// picks it and closes the menu.
#[test]
fn a_click_opens_the_menu_and_a_row_picks() {
    let size = Size::new(400.0, 400.0);
    let view = || {
        iced::widget::container(super::dropdown(&LANGS[..], Some("English"), "", |l| l))
            .padding(20)
            .into()
    };
    let opener = Point::new(60.0, 36.0);
    // closed: only the value
    let texts = shot::texts(view());
    assert!(!texts.iter().any(|t| t == "Wolof"), "{texts:?}");
    let picked = shot::clicks(
        view,
        size,
        &[opener, Point::new(60.0, 60.0 + 30.0 * 2.0 + 15.0)],
    );
    assert_eq!(picked, ["Japanese"]);
}

/// AC-ML-6 (MENU): an opened drop-down's menu grows and fades in: it asks for a frame on the
/// 16 ms beat while it does, and for none once it has settled (idle costs nothing).
#[test]
fn ac_ml_6_the_menu_asks_for_frames_only_while_it_opens() {
    use iced::advanced::clipboard;
    use iced::{Event, mouse::Button, mouse::Event as Mouse, window};
    use iced_runtime::user_interface::{Cache, State as Ui, UserInterface};
    use std::time::{Duration, Instant};
    let size = Size::new(400.0, 400.0);
    let view = || -> iced::Element<'static, &'static str> {
        iced::widget::container(super::dropdown(&LANGS[..], Some("English"), "", |l| l))
            .padding(20)
            .into()
    };
    let mut r = shot::renderer();
    let mut cache = Cache::default();
    let mut send = |e: Event, at: Point, cache: Cache| -> (Cache, window::RedrawRequest) {
        crate::fade::set_cpu(false);
        crate::motion::set_reduced(false);
        let mut ui = UserInterface::build(view(), size, cache, &mut r);
        let (state, _) = ui.update(
            &[e],
            mouse::Cursor::Available(at),
            &mut r,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        let ask = match state {
            Ui::Updated { redraw_request, .. } => redraw_request,
            _ => window::RedrawRequest::Wait,
        };
        (ui.into_cache(), ask)
    };
    let at = Point::new(60.0, 36.0);
    for e in [
        Event::Mouse(Mouse::CursorMoved { position: at }),
        Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ] {
        cache = send(e, at, cache).0;
    }
    // (the first frame lays the overlay out; it is asked for the beat after)
    let t = Instant::now();
    let (c, first) = send(Event::Window(window::Event::RedrawRequested(t)), at, cache);
    cache = c;
    let (c, frame) = send(
        Event::Window(window::Event::RedrawRequested(
            t + Duration::from_millis(30),
        )),
        at,
        cache,
    );
    cache = c;
    let beat = t + Duration::from_millis(30) + crate::motion::FRAME;
    assert!(
        frame == window::RedrawRequest::At(beat)
            || first == window::RedrawRequest::At(t + crate::motion::FRAME),
        "opening: {first:?} {frame:?}"
    );
    let (_, done) = send(
        Event::Window(window::Event::RedrawRequested(t + Duration::from_secs(3))),
        at,
        cache,
    );
    assert_eq!(done, window::RedrawRequest::Wait, "settled: no frame asked");
}

/// AC-ML-8 (MENU): under reduced motion the menu is there at once: no frame is ever asked.
#[test]
fn ac_ml_8_the_menu_asks_for_no_frames_when_motion_is_reduced() {
    use iced::advanced::clipboard;
    use iced::{Event, mouse::Button, mouse::Event as Mouse, window};
    use iced_runtime::user_interface::{Cache, State as Ui, UserInterface};
    use std::time::{Duration, Instant};
    let size = Size::new(400.0, 400.0);
    let view = || -> iced::Element<'static, &'static str> {
        iced::widget::container(super::dropdown(&LANGS[..], Some("English"), "", |l| l))
            .padding(20)
            .into()
    };
    let mut r = shot::renderer();
    let mut cache = Cache::default();
    let mut send = |e: Event, at: Point, cache: Cache| -> (Cache, window::RedrawRequest) {
        crate::fade::set_cpu(false);
        crate::motion::set_reduced(true);
        let mut ui = UserInterface::build(view(), size, cache, &mut r);
        let (state, _) = ui.update(
            &[e],
            mouse::Cursor::Available(at),
            &mut r,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        let ask = match state {
            Ui::Updated { redraw_request, .. } => redraw_request,
            _ => window::RedrawRequest::Wait,
        };
        (ui.into_cache(), ask)
    };
    let at = Point::new(60.0, 36.0);
    for e in [
        Event::Mouse(Mouse::CursorMoved { position: at }),
        Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ] {
        cache = send(e, at, cache).0;
    }
    // (the first frame lays the overlay out; it is asked for the beat after)
    let t = Instant::now();
    let (c, first) = send(Event::Window(window::Event::RedrawRequested(t)), at, cache);
    cache = c;
    let (c, frame) = send(
        Event::Window(window::Event::RedrawRequested(
            t + Duration::from_millis(30),
        )),
        at,
        cache,
    );
    cache = c;
    for ask in [&first, &frame] {
        assert_eq!(*ask, window::RedrawRequest::Wait, "reduced: no frame");
    }
    let (c, done) = send(
        Event::Window(window::Event::RedrawRequested(t + Duration::from_secs(3))),
        at,
        cache,
    );
    assert_eq!(done, window::RedrawRequest::Wait, "settled: no frame asked");
    // Esc closes the open list, and says so, once; the next Esc is somebody else's
    use iced::keyboard::{self, key};
    let esc = || {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Escape),
            modified_key: keyboard::Key::Named(key::Named::Escape),
            physical_key: key::Physical::Code(key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };
    assert!(!super::took_escape());
    let (c, _) = send(esc(), at, c);
    assert!(super::took_escape() && !super::took_escape());
    let _ = send(esc(), at, c);
    assert!(!super::took_escape(), "the list was closed");
    crate::motion::set_reduced(false);
}

/// F8 (#213): the labelled menu opener starts at the start edge (right in Arabic) with a
/// F8: a press on the opener at the start edge (left; right in Arabic) opens the menu, and
/// a press on its first row picks it.
#[test]
fn f8_clicking_the_labelled_opener_opens_its_menu() {
    let size = iced::Size::new(240.0, 200.0);
    for rtl in [false, true] {
        let _ar = rtl.then(crate::testing::arabic);
        let x = if rtl { size.width - 20.0 } else { 20.0 };
        let picked = shot::clicks(
            || {
                menu_labelled(
                    '\u{e140}',
                    "Add step",
                    vec![("Pictures".into(), false, 7u8)],
                    240.0,
                )
            },
            size,
            &[iced::Point::new(x, 16.0), iced::Point::new(x, 56.0)],
        );
        assert_eq!(picked, [7], "rtl {rtl}");
    }
}

/// caret at the end: most of its ink is in the start half.
#[test]
fn f8_a_labelled_menu_opener_starts_at_the_start_edge() {
    let (w, h) = (240.0_f32, 32.0_f32);
    let ink = |rtl: bool| {
        let _ar = rtl.then(crate::testing::arabic);
        let view = menu_labelled('\u{e140}', "Add step", vec![("a".into(), false, ())], w);
        let px = shot::render_with(view, iced::Size::new(w, h), None, &[]);
        let at = |x: usize, y: usize| {
            let i = (y * w as usize + x) * 4;
            [px[i], px[i + 1], px[i + 2]]
        };
        let fill = at(w as usize / 2, 4);
        let half = |from: usize, to: usize| {
            (from..to)
                .flat_map(|x| (6..h as usize - 6).map(move |y| (x, y)))
                .filter(|&(x, y)| at(x, y) != fill)
                .count()
        };
        (half(0, w as usize / 2), half(w as usize / 2, w as usize))
    };
    let (left, right) = ink(false);
    assert!(left > 2 * right, "LTR: {left} vs {right}");
    let (left, right) = ink(true);
    assert!(right > 2 * left, "RTL: {left} vs {right}");
}
