// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tooltip.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A control's name and, when it adds something, a visible tooltip: the
//! design's are native `title`s (DESIGN_BEHAVIOR §2, "Tooltips"), drawn here
//! as the one hint pill (`surface::hint`) beside the control.
use iced::Element;
use iced::widget::tooltip::Position;

/// The pill's distance from its control.
const GAP: f32 = 10.0;
/// The pill's least distance from the window's edge: iced snaps a tooltip
/// to the window, flush against its edge, where the window's own border and
/// rounding cut it; a clear margin keeps it whole.
const EDGE: f32 = 8.0;

/// How long the pointer rests on a control before its tooltip shows (AC-UXF-7): a pass over a
/// row of buttons shows nothing.
// ponytail: a fixed 500 ms; the spec's 60 ms for the next neighbour needs state iced's tooltip
// does not keep (sequential reveal) - add it with the motion system.
// motion-lively: move to motion.rs
pub const DELAY: std::time::Duration = crate::motion::TOOLTIP_DELAY;

/// Why a control shows a visible tooltip at all. A tooltip that only repeats
/// what the control already says is noise, so these are the only three reasons.
#[derive(Debug, Clone, Copy)]
pub enum Why<'a> {
    /// Nothing but a glyph on it: the label is its only name.
    Icon,
    /// The shortcut is not written on the control: "Label · Ctrl+C".
    Keys(&'a str),
    /// Its text is cut short: the tooltip is the whole text.
    Cut(&'a str),
    /// It is a drag handle and nothing on it says so (Snip's size chip).
    Drag,
}

/// A control's accessible name (screen readers, automation, the unique-label
/// test) with a visible tooltip for one of the `Why` reasons.
pub fn hint<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    why: Why<'a>,
    side: Position,
) -> Element<'a, Message> {
    #[cfg_attr(not(test), allow(unused_mut))]
    let mut content = content.into();
    let shown = match why {
        Why::Icon | Why::Drag => label.to_string(),
        Why::Keys(keys) => format!("{label} · {keys}"),
        Why::Cut(full) => full.to_string(),
    };
    #[cfg(test)]
    tests_support::record_shown(&mut content, label, why, &shown);
    let pill = iced::widget::container(super::surface::tooltip_pill(shown)).padding(EDGE);
    iced::widget::tooltip(
        super::anim::hint::host(content),
        super::anim::hint::pill(pill.into()),
        side,
    )
    .gap(GAP - EDGE)
    .delay(DELAY)
    .into()
}

/// Controls everyone knows by their glyph alone (design spec §1.4, owner 2026-12-07): close ×,
/// back / forward, play / pause, previous / next, zoom ±. They get no visible tooltip, not even
/// one with a shortcut: their name stays their accessible name (`tip`).
// ponytail: decided by the glyph alone; a control that shows a familiar glyph for an unusual
// action would need its own flag on `Action`.
pub fn familiar(icon: super::icon::Icon) -> bool {
    use super::icon::Icon::*;
    matches!(
        icon,
        Close
            | Minimise
            | Maximise
            | Restore
            | Back
            | Forward
            | ChevronLeft
            | ChevronRight
            | Play
            | Pause
            | SkipBack
            | SkipForward
            | ZoomIn
            | ZoomOut
    )
}

/// `hint` for a control showing `icon`: none visible when the glyph is `familiar`, only its
/// accessible name.
pub fn hint_for<'a, Message: 'a>(
    icon: super::icon::Icon,
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    why: Why<'a>,
    side: Position,
) -> Element<'a, Message> {
    match familiar(icon) {
        true => tip(content, label, side),
        false => hint(content, label, why, side),
    }
}

/// `content` whose text is cut short, with `full` (the whole text) as the
/// visible tooltip above it: a `Why::Cut` for a row whose text isn't a
/// control name of its own (a list's options).
pub fn cut<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    full: String,
) -> Element<'a, Message> {
    let pill = iced::widget::container(super::surface::tooltip_pill(full)).padding(EDGE);
    iced::widget::tooltip(
        super::anim::hint::host(content),
        super::anim::hint::pill(pill.into()),
        Position::Top,
    )
    .gap(GAP - EDGE)
    .delay(DELAY)
    .into()
}

/// A control's accessible name (iced has no a11y tree): what automation calls it,
/// and what the test registry checks is unique per screen. It shows NO tooltip,
/// since the control's own text says it; `hint` is for icon-only, cut or
/// shortcut-carrying controls. `side` stays so a call can become a `hint` in place.
pub fn tip<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    label: impl AsRef<str>,
    _side: Position,
) -> Element<'a, Message> {
    #[cfg(test)]
    TIPS.with(|t| t.borrow_mut().push(label.as_ref().to_string()));
    #[cfg(not(test))]
    let _ = label;
    content.into()
}

#[cfg(test)]
mod tests {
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
}

#[cfg(test)]
thread_local! {
    pub static TIPS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Every visible tooltip built (its text, why, and the texts its control shows).
    pub static SHOWN: std::cell::RefCell<Vec<tests_support::Shown>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tooltip policy as a test: what a screen's visible tooltips say must add
/// something to what their controls already show.
#[cfg(test)]
pub mod tests_support {
    use super::{SHOWN, TIPS, Why};
    use iced::advanced::layout::{Layout, Limits};
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::{Element, Rectangle, Size};

    pub struct Shown {
        pub label: String,
        pub why: String,
        pub tip: String,
        pub visible: Vec<String>,
    }

    /// The texts `content` shows (labels and typed text, glyphs included).
    fn texts<Message>(content: &mut Element<'_, Message>) -> Vec<String> {
        struct Collect(Vec<String>);
        impl Operation for Collect {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn text(&mut self, _: Option<&Id>, _: Rectangle, text: &str) {
                self.0.push(text.to_string());
            }
        }
        let renderer = crate::testing::shot::renderer();
        let mut tree = Tree::new(content.as_widget());
        let limits = Limits::new(Size::ZERO, Size::new(900.0, 700.0));
        let node = content
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits);
        let mut collect = Collect(Vec::new());
        content
            .as_widget_mut()
            .operate(&mut tree, Layout::new(&node), &renderer, &mut collect);
        collect.0
    }

    pub fn record_shown<Message>(
        content: &mut Element<'_, Message>,
        label: &str,
        why: Why<'_>,
        tip: &str,
    ) {
        TIPS.with(|t| t.borrow_mut().push(label.to_string()));
        let visible = texts(content);
        SHOWN.with(|s| {
            s.borrow_mut().push(Shown {
                label: label.to_string(),
                why: format!("{why:?}"),
                tip: tip.to_string(),
                visible,
            })
        });
    }

    /// The visible tooltips built since the last check (their texts).
    pub fn shown() -> Vec<String> {
        SHOWN.with(|s| s.borrow().iter().map(|s| s.tip.clone()).collect())
    }

    fn norm(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    }

    /// Asserts that every visible tooltip built since the last call says something
    /// its control does not: not its text again, not its shortcut again, and an
    /// icon-only control has no words on it. Clears the record.
    pub fn assert_tips_add_something(screen: &str) {
        let shown = SHOWN.with(|s| std::mem::take(&mut *s.borrow_mut()));
        for s in shown {
            let (tip, label) = (norm(&s.tip), norm(&s.label));
            for v in s.visible.iter().map(|v| norm(v)).filter(|v| !v.is_empty()) {
                assert!(
                    v != tip && v != label,
                    "{screen}: the tooltip {:?} repeats {:?} on its control",
                    s.tip,
                    s.visible
                );
                if s.why.starts_with("Keys") {
                    assert!(
                        !tip.ends_with(&v),
                        "{screen}: {:?} already shows its shortcut",
                        s.tip
                    );
                }
            }
            if s.why == "Icon" {
                let words = s
                    .visible
                    .iter()
                    .any(|v| v.chars().any(char::is_alphanumeric));
                assert!(!words, "{screen}: {:?} has words, so no tooltip", s.tip);
            }
        }
    }
}
