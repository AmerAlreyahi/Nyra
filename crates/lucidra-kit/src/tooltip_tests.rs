// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tooltip.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use iced::{Point, Size, mouse};

/// AC-POLISH-11: familiar controls (close, back / forward, play / pause, previous / next,
/// zoom ±) show no tooltip, not even a shortcut one, but keep their accessible name; other
/// icon-only controls still show theirs.
#[test]
fn ac_polish_11_familiar_controls_show_no_tooltip() {
    use crate::icon::Icon;
    use crate::icon_button::{State, icon_button};
    SHOWN.with(|s| s.borrow_mut().clear());
    TIPS.with(|t| t.borrow_mut().clear());
    for icon in [
        Icon::Close,
        Icon::Back,
        Icon::Forward,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::Play,
        Icon::Pause,
        Icon::SkipBack,
        Icon::SkipForward,
        Icon::ZoomIn,
        Icon::ZoomOut,
    ] {
        assert!(familiar(icon), "{icon:?}");
        let b = icon_button(icon.glyph(), State::default(), Some(()));
        let _: Element<'_, ()> = hint_for(icon, b, "name", Why::Keys("Esc"), Position::Top);
    }
    assert!(
        tests_support::shown().is_empty(),
        "{:?}",
        tests_support::shown()
    );
    assert_eq!(TIPS.with(|t| t.borrow().len()), 11, "their names stay");
    for icon in [Icon::Settings, Icon::Info, Icon::PanelLeft, Icon::Copy] {
        assert!(!familiar(icon), "{icon:?}");
    }
    let b = icon_button(Icon::Info.glyph(), State::default(), Some(()));
    let _: Element<'_, ()> = hint_for(Icon::Info, b, "Info", Why::Keys("I"), Position::Top);
    assert_eq!(tests_support::shown(), ["Info · I"]);
    SHOWN.with(|s| s.borrow_mut().clear());
}

/// AC-UXF-7: the tooltip shows after the pointer has rested for `DELAY`, not at once.
#[test]
fn ac_uxf_7_a_tooltip_waits_for_the_pointer_to_rest() {
    use crate::icon_button::{State, icon_button};
    use iced_runtime::user_interface::{Cache, UserInterface};
    let size = Size::new(240.0, 80.0);
    let back = icon_button('\u{e048}', State::default(), Some(()));
    let view = hint(back, "Back to the chat", Why::Icon, Position::Bottom);
    let mut renderer = shot::renderer();
    let mut ui = UserInterface::build(view, size, Cache::default(), &mut renderer);
    let at = mouse::Cursor::Available(Point::new(10.0, 10.0));
    let run = |ui: &mut UserInterface<'_, (), _, _>, renderer: &mut _| {
        let mut messages = Vec::new();
        ui.update(
            &[iced::Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))],
            at,
            renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        )
    };
    let moved = iced::Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(10.0, 10.0),
    });
    let mut messages = Vec::new();
    ui.update(
        &[moved],
        at,
        &mut renderer,
        &mut iced::advanced::clipboard::Null,
        &mut messages,
    );
    assert!(
        !run(&mut ui, &mut renderer).0.has_layout_changed(),
        "nothing opens the moment the pointer arrives"
    );
    std::thread::sleep(DELAY + std::time::Duration::from_millis(60));
    assert!(
        run(&mut ui, &mut renderer).0.has_layout_changed(),
        "it opens once the pointer has rested"
    );
    assert_eq!(DELAY, std::time::Duration::from_millis(500));
}

/// A control at the window's left edge: its tooltip stays `EDGE` inside
/// the window (the drawer's back button, gate 0.1.2 bug 10).
#[test]
fn a_tooltip_keeps_clear_of_the_window_edge() {
    let size = Size::new(240.0, 80.0);
    let view = || {
        use crate::icon_button::{State, icon_button};
        let back = icon_button('\u{e048}', State::default(), Some(()));
        hint(back, "Back to the chat", Why::Icon, Position::Bottom)
    };
    let at = Point::new(10.0, 10.0);
    let moved = [iced::Event::Mouse(mouse::Event::CursorMoved {
        position: at,
    })];
    let plain = shot::render_with(view(), size, None, &[]);
    let shown = shot::render_with(view(), size, Some(at), &moved);
    let w = size.width as usize;
    // below the (hovered) button: only the pill differs there
    let below = (crate::tokens::size::ICON_BUTTON as usize + 2) * w;
    let left = (plain
        .as_chunks::<4>()
        .0
        .iter()
        .zip(shown.as_chunks::<4>().0))
    .enumerate()
    .filter(|(i, (a, b))| *i >= below && a != b)
    .map(|(i, _)| i % w)
    .min()
    .expect("the tooltip shows");
    assert!(left as f32 >= EDGE - 1.0, "the pill starts at x {left}");
}
