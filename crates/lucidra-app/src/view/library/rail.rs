// SPDX-License-Identifier: GPL-3.0-or-later
//! The years rail beside the grid.

use super::*;
use iced::widget::column;

/// Where the thumb's top sits (down the rail) for a grid scrolled to `y` of `total`, with `room`
/// the rail's height less its margins: it starts under the first year, as the design draws it.
pub(super) fn thumb_y(y: f32, total: f32, room: f32) -> f32 {
    8.0 + 20.0 + (y / total).clamp(0.0, 1.0) * (room - 20.0)
}

/// The grid offset for a thumb whose top is at `top`: `thumb_y`'s inverse, kept inside the grid
/// (the last offset is `total - view`, where the viewport's bottom meets the grid's).
pub(super) fn offset_of(top: f32, total: f32, room: f32, view: f32) -> f32 {
    let share = ((top - 28.0) / (room - 20.0)).clamp(0.0, 1.0);
    (share * total).min((total - view).max(0.0))
}

/// The year rail (`LibraryTimeline.dc.html`'s end column): each year at its place down the
/// grid, the thumb at the scroll position; a click on a year jumps there.
pub(super) fn rail<'a>(
    state: &'a State,
    s: &'static Strings,
    grid: &Grid,
    which: Which,
    shape: Shape,
    y: f32,
    h: f32,
) -> Element<'a, Message> {
    let lib = &state.library;
    let years = lib.years(which, grid, shape);
    let total = grid.height.max(1.0);
    let room = (h - 40.0).max(40.0);
    // the year shown at the top of the view (bold)
    let now = years
        .iter()
        .rev()
        .find(|(_, at)| *at <= y + 1.0)
        .map(|(yr, _)| *yr);
    let mut col = column![].width(RAIL_W);
    let mut at = 0.0f32;
    for (year, top) in years {
        let want = 8.0 + top / total * room;
        if want < at {
            continue; // (too close to the one above: skipped)
        }
        col = col.push(Space::new().height(want - at));
        let role = if Some(year) == now {
            Role::META_STRONG
        } else {
            Role::META
        };
        let label = mouse_area(
            container(
                container(
                    text::text(role, year.to_string()).color(if Some(year) == now {
                        c().text
                    } else {
                        c().text_sub
                    }),
                )
                .padding([1.0, 2.0])
                .style(|_| container::Style::default().background(c().widget)),
            )
            .center_x(RAIL_W)
            .height(18),
        )
        .on_press(lm(Msg::Jump(top))) // mouse only: the keyboard scrolls the grid itself
        .interaction(iced::mouse::Interaction::Pointer);
        col = col.push(label);
        at = want + 18.0;
    }
    // (the thumb starts under the first year, as the design draws it; a year it passes is drawn
    // over it)
    let thumb_y = thumb_y(y, total, room);
    let thumb = container(Space::new().width(6).height(22)).style(|_| {
        container::Style::default()
            .background(c().accent)
            .border(Border::default().rounded(3))
    });
    // (the tour's mark 5 points at the handle)
    let thumb = crate::onboarding::anchor::anchor(crate::onboarding::Anchor::Rail, thumb);
    let thumb = column![
        Space::new().height(thumb_y),
        container(thumb).center_x(RAIL_W)
    ];
    let line = container(Space::new().width(1).height(Fill))
        .style(|_| container::Style::default().background(c().divider));
    let track = container(line).center_x(RAIL_W).padding([8.0, 0.0]);
    let rail = stack![track, thumb, col].width(RAIL_W).height(Fill);
    // a drag on it follows the pointer at once (`Scrub`); a click on a year still glides (`Jump`)
    let rail = lucidra_kit::drag::vertical(rail, (thumb_y, 22.0), move |top| {
        lm(Msg::Scrub(offset_of(top, total, room, h)))
    });
    lucidra_kit::tooltip::tip(rail, s.l_year_rail, iced::widget::tooltip::Position::Left)
}

#[cfg(test)]
#[path = "rail_tests.rs"]
mod tests;
