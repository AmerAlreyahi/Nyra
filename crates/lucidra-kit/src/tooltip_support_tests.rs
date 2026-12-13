// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tooltip.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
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
