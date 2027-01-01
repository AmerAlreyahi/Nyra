// SPDX-License-Identifier: GPL-3.0-or-later
//! The Timeline page and its dated grid.

use super::*;
use crate::origin::{Origin, Shelf};
use crate::view::origin;
use iced::widget::column;
use lucidra_core::sorting::SortPage;

/// Timeline (AC-LIB-10).
pub fn timeline<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let kind = Body::of(lib);
    let mode = state.settings.library.layout;
    let (title, room) = match kind {
        Body::Grid => sorted_head(state, s, s.timeline, 0.0),
        _ => (s.timeline, 0.0),
    };
    let switch = (kind == Body::Grid).then(|| {
        crate::select::view::head_end(state, s, Which::Timeline, || {
            sorted_switch(state, s, SortPage::Timeline, mode, room)
        })
    });
    let content = move |k: &Body| -> Element<'a, Message> {
        match k {
            Body::Waiting => Space::new().width(Fill).height(Fill).into(),
            Body::Empty => empty_block(state, s),
            Body::Grid => timeline_body(state, s, mode),
        }
    };
    // (the empty state and the grid fade into each other; a state the last update has not seen
    // yet is drawn as it is)
    let body = match state.body.value() == &kind {
        true => state.body.view(state.now, content),
        false => content(&kind),
    };
    page(title, switch, body)
}

/// A dated list page (Videos, Favorites): the title, the layout switch, and the body, which is
/// `empty` while the list has nothing and the grid `which` otherwise (fading into each other, in
/// `fade`; a state the last update has not seen yet is drawn as it is).
pub fn dated_page<'a>(
    state: &'a State,
    s: &'static Strings,
    title: &'a str,
    which: Which,
    kind: Body,
    fade: &'a lucidra_kit::anim::Crossfade<Body>,
    empty: impl Fn() -> Element<'a, Message> + 'a,
) -> Element<'a, Message> {
    let mode = state.settings.library.layout;
    // (the Videos page can open what is not in it: a file, a link, a playlist)
    let opens = which == Which::Videos;
    let (title, room) = match (opens, kind) {
        (true, Body::Grid) => sorted_head(state, s, title, crate::view::link::beside_width(s)),
        _ => (title, 0.0),
    };
    let switch = match kind {
        Body::Grid => Some(crate::select::view::head_end(
            state,
            s,
            which,
            || match opens {
                true => {
                    let end = sorted_switch(state, s, SortPage::Videos, mode, room);
                    crate::view::link::beside(end, s)
                }
                false => layout_switch(state, s, mode),
            },
        )),
        _ => opens.then(|| crate::view::link::open_button(s)),
    };
    let content = move |k: &Body| -> Element<'a, Message> {
        match k {
            Body::Waiting => Space::new().width(Fill).height(Fill).into(),
            Body::Empty if state.library.origin(Shelf::Media) != Origin::All => {
                origin::nothing(state, s, Shelf::Media)
            }
            Body::Empty => empty(),
            Body::Grid => responsive(move |size| dated_grid(state, s, size, mode, which)).into(),
        }
    };
    let body = match fade.value() == &kind {
        true => fade.view(state.now, content),
        false => content(&kind),
    };
    let body = match origin::bar(state, s) {
        Some(bar) => column![bar, body].width(Fill).height(Fill).into(),
        None => body,
    };
    page(title, switch, body)
}

/// What a sorted grid page's head shows of its `title`, and the room its sort button has, beside
/// the layout switch and a `button` (wide).
fn sorted_head<'a>(
    state: &State,
    s: &'static Strings,
    title: &'a str,
    button: f32,
) -> (&'a str, f32) {
    let switch = lucidra_kit::segmented::inline_width(&[s.l_justified, s.l_square]);
    let (fits, room) = head_room(state, title, button + switch + 12.0);
    // (the bar of a selection is narrower than the three controls)
    let whole = fits || state.select.active();
    (if whole { title } else { "" }, room)
}

/// The sort button (docs/specs/sorting.md) and the layout switch after it.
fn sorted_switch<'a>(
    state: &'a State,
    s: &'static Strings,
    on: SortPage,
    mode: GridLayout,
    room: f32,
) -> Element<'a, Message> {
    dir::row([
        crate::view::sort::chip(state, s, on, room),
        layout_switch(state, s, mode),
    ])
    .spacing(12)
    .align_y(iced::Center)
    .into()
}

/// The Justified / Square switch at the end of a grid page's head (the Timeline's, the Videos
/// page's, the Search page's).
pub fn layout_switch<'a>(
    state: &'a State,
    s: &'static Strings,
    mode: GridLayout,
) -> Element<'a, Message> {
    crate::lively::inline(
        state,
        crate::lively::Pick::Layout,
        &[
            (GridLayout::Justified, s.l_justified),
            (GridLayout::Square, s.l_square),
        ],
        mode,
        |l| lm(Msg::Layout(l)),
    )
}

/// Filter chips (`All media`, `Photos`, `Videos`) padded to the grid's start edge.
pub fn media_chips<'a>(
    state: &'a State,
    s: &'static Strings,
    active: Filter,
    on_pick: impl Fn(Filter) -> Msg + 'a,
) -> Element<'a, Message> {
    in_row(kinds(state, s, active, on_pick))
}

fn kinds<'a>(
    state: &'a State,
    s: &'static Strings,
    active: Filter,
    on_pick: impl Fn(Filter) -> Msg + 'a,
) -> Element<'a, Message> {
    crate::lively::chips(
        state,
        &[
            (Filter::All, s.l_all_media),
            (Filter::Photos, s.l_photos),
            (Filter::Videos, s.videos),
        ],
        active,
        move |f| lm(on_pick(f)),
    )
}

/// A row of chips under a page's title, at the page's sides.
fn in_row<'a>(chips: Element<'a, Message>) -> Element<'a, Message> {
    container(chips)
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, PAD_X])
        .into()
}

/// The chips and the grid under the Timeline's title.
pub(super) fn timeline_body<'a>(
    state: &'a State,
    s: &'static Strings,
    mode: GridLayout,
) -> Element<'a, Message> {
    let chips = kinds(state, s, state.library.filter, Msg::Filter);
    let chips = in_row(match origin::chip(state, s, Shelf::Media) {
        Some(from) => dir::row([chips, origin::rule(), from])
            .spacing(12)
            .align_y(iced::Center)
            .wrapped(8.0),
        None => chips,
    });
    // (the shown page is the one the filter emptied)
    let from = state.library.origin(Shelf::Media) != Origin::All;
    let grid = match from && state.library.order.is_empty() {
        true => origin::nothing(state, s, Shelf::Media),
        false => responsive(move |size| timeline_grid(state, s, size, mode)).into(),
    };
    column![chips, Space::new().height(8), grid]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The Timeline's scroll area and year rail in `size` (the card's inner width, the height left
/// under the chips). Public for the frame measurement (`tests/library_perf.rs`): the page builds
/// it inside a `responsive`.
pub fn timeline_grid<'a>(
    state: &'a State,
    s: &'static Strings,
    size: Size,
    mode: GridLayout,
) -> Element<'a, Message> {
    dated_grid(state, s, size, mode, Which::Timeline)
}

/// A grid by day with its year rail (the Timeline's; the Videos page's, `which`).
pub fn dated_grid<'a>(
    state: &'a State,
    s: &'static Strings,
    size: Size,
    mode: GridLayout,
    which: Which,
) -> Element<'a, Message> {
    let lib = &state.library;
    let shape = Shape {
        mode,
        zoom: state.zoom_of(Some(which)),
    };
    // (the card changed width, or the zoom level: the tiles glide from the old layout to the one
    // at the new width and level)
    let reflow = state
        .reflow
        .as_ref()
        .filter(|r| r.which == which && r.moving(state.now));
    let grid_w = reflow.map_or_else(|| grid_width(size.width, true), |r| r.to_w());
    let grid = lib.layout(which, grid_w, shape);
    let bottom = state.clearance().max(16.0);
    let (y, h) = lib.viewport(which, grid.height + bottom, size.height);
    let rows = match reflow {
        Some(r) => reflow_rows(state, s, r, &grid, which, shape, y, h),
        None => virtual_rows(state, s, &grid, which, shape, y, h),
    };
    // (no scrollbar: the year rail is the Timeline's scroll indicator, as the design draws it;
    // the wheel, the keys and the rail scroll it)
    let area = iced::widget::scrollable(container(rows).padding(Padding::ZERO.bottom(bottom)))
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::hidden(),
        ))
        .id(match which {
            Which::Videos => library::VIDEOS_ID,
            Which::Search => library::RESULTS_ID,
            Which::Favorites => library::FAVORITES_ID,
            Which::Category => library::CATEGORY_ID,
            _ => library::TIMELINE_ID,
        })
        .on_scroll(move |v| {
            lm(Msg::Scrolled(
                which,
                v.absolute_offset().y,
                v.bounds().height,
                v.bounds().width,
            ))
        })
        .width(Fill)
        .height(Fill);
    // (the Years level has no rail: its cards are the years; the room stays so the width holds)
    let rail: Element<'a, Message> = match shape.zoom {
        Zoom::Years => Space::new().width(RAIL_W).into(),
        // (sorted by something else there are no years to jump to)
        _ if !lib.heads_of(which).is_empty() => Space::new().width(RAIL_W).into(),
        _ => rail(state, s, &grid, which, shape, y, h),
    };
    let area = crate::select::view::sweepable(state, which, area);
    let body = container(dir::row([area, rail])).padding(dir::pad(Padding {
        top: 0.0,
        right: RAIL_END,
        bottom: 0.0,
        left: PAD_X,
    }));
    // (Ctrl + wheel and a pinch zoom instead of scrolling: `zoom::update`)
    lucidra_kit::zoom_input::zoomable(body, |z| Message::Zoom(crate::zoom::Msg::Wheel(z)))
}

/// The room after the year rail (the card's end edge).
pub(super) const RAIL_END: f32 = 8.0;

/// The Timeline grid's width in a card `outer` wide (the page's padding and the rail out).
pub fn grid_width(outer: f32, rail: bool) -> f32 {
    let rail = if rail { RAIL_W + RAIL_END } else { PAD_X };
    (outer - rail - PAD_X).max(120.0)
}
