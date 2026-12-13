// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's pages (docs/specs/library-1.md): Timeline (`design/canvas/LibraryTimeline.dc.html`,
//! `LibraryTimelineRTL.dc.html`), Folders (`LibraryFolders.dc.html`), the empty state
//! (`EmptyStates.dc.html`) and the title bar's indexing line. A pure function of the state: the
//! grid is virtualised (only the rows on screen and one screen around them are built; the rest
//! of the height is empty space), thumbnails are the textures `library::Library` holds.
use iced::widget::{
    Space, button, column, container, image, mouse_area, pin, responsive, row, stack,
};
use iced::{Alignment, Border, Center, Element, Fill, Length, Padding, Point, Size};
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::motion::Moving as _;
use lucidra_kit::scroll::scroll;
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, media as m, radius};
use lucidra_kit::{dir, focus, media, setting_row};
use lucidra_library::{Kind, RootState};

use crate::app::{Message, State};
use crate::grid::{Grid, Kind as RowKind};
use crate::i18n::{self, Strings};
use crate::library::{self, Filter, From, Msg, Ordered, Thumb, Which};
use crate::view::pill::Pill;
use crate::zoom::shape::{Grouping, Shape};

/// The page's side padding (the title's, `view::content`'s): polish 2026-12-07, 32 (was 24).
pub const PAD_X: f32 = 32.0;
/// The room above a page's title and between it and the page's first content (28 / 20).
pub const PAD_TOP: f32 = 28.0;
pub const HEAD_GAP: f32 = 20.0;

/// A page head's padding inside the content card.
pub fn head_pad() -> Padding {
    Padding {
        top: PAD_TOP,
        right: PAD_X,
        bottom: HEAD_GAP,
        left: PAD_X,
    }
}
/// The year rail's width at the grid's end.
pub const RAIL_W: f32 = 44.0;
/// Room kept for the floating scrollbar at the grid's end.
pub const BAR_ROOM: f32 = 8.0;
/// The Folders view's tree column.
pub const TREE_W: f32 = 292.0;

fn lm(msg: Msg) -> Message {
    Message::Library(msg)
}

/// Days since 1970-01-01 as (year, month 1–12, day 1–31) (H. Hinnant's `civil_from_days`).
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The weekday of a day (0 = Sunday; 1970-01-01 was a Thursday).
pub fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(7) as usize
}

pub(crate) fn nth(list: &'static str, i: usize) -> &'static str {
    list.split(' ').nth(i).unwrap_or("")
}

/// A section's heading and its line (`Today` / `Saturday 6 December · 7 items`; older than a
/// week: `4 December 2025` / `12 items`).
pub fn section_words(day: i64, today: i64, n: usize, s: &Strings) -> (String, String) {
    let (y, mo, d) = civil(day);
    let wd = nth(s.l_weekdays, weekday(day));
    let month = nth(s.l_months, mo as usize - 1);
    let count = items(n, s);
    // (the same order in both languages: `Saturday 6 December`, `السبت 6 ديسمبر`)
    let date = format!("{wd} {d} {month}");
    let ago = today - day;
    let head = match ago {
        0 => s.l_today.to_string(),
        1 => s.l_yesterday.to_string(),
        2..=6 => wd.to_string(),
        _ if civil(today).0 == y => format!("{d} {month}"),
        _ => format!("{d} {month} {y}"),
    };
    let line = match ago {
        0..=6 => format!("{date} · {count}"),
        _ => count,
    };
    (head, line)
}

/// "N items" (Arabic counts one, two, a few and many apart).
pub fn items(n: usize, s: &Strings) -> String {
    match n {
        1 => s.l_items_one.to_string(),
        2 => s.l_items_two.to_string(),
        3..=10 => i18n::fmt(s.l_items_few, &[&group(n as u64)]),
        _ => i18n::fmt(s.l_items_many, &[&group(n as u64)]),
    }
}

/// `12,480` (the design's grouping, in both languages).
pub fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `1.4 GB`, `412 MB`, `86 KB` (Arabic: its own unit words, so the figure stays before them in a
/// right-to-left line).
pub fn bytes(n: u64, s: &Strings) -> String {
    let units = [(s.u_gb, 1u64 << 30), (s.u_mb, 1 << 20), (s.u_kb, 1 << 10)];
    for (unit, size) in units {
        if n >= size {
            let v = n as f64 / size as f64;
            let figure = match v < 10.0 {
                true => format!("{v:.1}"),
                false => format!("{v:.0}"),
            };
            return i18n::fmt(unit, &[&figure]);
        }
    }
    i18n::fmt(s.u_b, &[&n])
}

/// `0:42`, `12:08`, `1:02:03`.
pub fn duration(ms: u32) -> String {
    let s = ms / 1000;
    match s >= 3600 {
        true => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        false => format!("{}:{:02}", s / 60, s % 60),
    }
}

/// The card's page: the title row, then `body`.
pub fn page<'a>(
    title: &'a str,
    end: Option<Element<'a, Message>>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    // (the title takes the room the end control leaves and is cut with "…" before it)
    let head = dir::row([
        text::line(Role::PAGE, title, c().text),
        end.unwrap_or_else(|| Space::new().into()),
    ])
    .spacing(16)
    .align_y(Center)
    .padding(head_pad());
    column![head, body].width(Fill).height(Fill).into()
}

/// The empty state (`EmptyStates.dc.html`): no library folder yet; the user's standard folders
/// offered as a checklist when they were found (`view::found`, the Onboarding board's list).
pub fn empty<'a>(state: &'a State, title: &'a str, s: &'static Strings) -> Element<'a, Message> {
    page(title, None, empty_block(state, s))
}

fn empty_block<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    super::found::empty(
        state,
        s,
        super::found::Offer {
            glyph: Icon::Folder,
            headline: s.l_empty_title,
            body: s.l_empty_body,
            kind: None,
            other: Some((s.l_open_file, Message::Open)),
            hint: Some(s.l_drop_hint),
        },
    )
}

/// What the Timeline's body is: nothing yet (the catalog is not there), the empty state, or the
/// grid. A change between the last two is a `Crossfade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Waiting,
    Empty,
    Grid,
}

impl Body {
    pub fn of(lib: &library::Library) -> Body {
        match (lib.loading(), lib.empty()) {
            (true, _) => Body::Waiting,
            (false, true) => Body::Empty,
            (false, false) => Body::Grid,
        }
    }

    /// The Videos page's: the same, by whether the library has a video.
    pub fn of_videos(lib: &library::Library) -> Body {
        match (lib.loading(), lib.videos.order.is_empty()) {
            (true, _) => Body::Waiting,
            (false, true) => Body::Empty,
            (false, false) => Body::Grid,
        }
    }
}

/// The page while the catalog is not there yet (the first frame): the title alone, no spinner,
/// no empty state (it shows only once the catalog says there is no folder).
pub fn waiting<'a>(title: &'a str) -> Element<'a, Message> {
    page(title, None, Space::new().width(Fill).height(Fill).into())
}

/// Timeline (AC-LIB-10).
pub fn timeline<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = s.timeline;
    let kind = Body::of(lib);
    let mode = state.settings.library.layout;
    let switch = (kind == Body::Grid).then(|| {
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

/// The chips and the grid under the Timeline's title.
fn timeline_body<'a>(
    state: &'a State,
    s: &'static Strings,
    mode: GridLayout,
) -> Element<'a, Message> {
    let lib = &state.library;
    let chips = crate::lively::chips(
        state,
        &[
            (Filter::All, s.l_all_media),
            (Filter::Photos, s.l_photos),
            (Filter::Videos, s.videos),
        ],
        lib.filter,
        |f| lm(Msg::Filter(f)),
    );
    let chips = container(chips)
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, PAD_X]);
    let grid = responsive(move |size| timeline_grid(state, s, size, mode));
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
        _ => rail(state, s, &grid, which, shape, y, h),
    };
    let body = container(dir::row([area.into(), rail])).padding(dir::pad(Padding {
        top: 0.0,
        right: RAIL_END,
        bottom: 0.0,
        left: PAD_X,
    }));
    // (Ctrl + wheel and a pinch zoom instead of scrolling: `zoom::update`)
    lucidra_kit::zoom_input::zoomable(body, |z| Message::Zoom(crate::zoom::Msg::Wheel(z)))
}

/// The room after the year rail (the card's end edge).
const RAIL_END: f32 = 8.0;

/// The Timeline grid's width in a card `outer` wide (the page's padding and the rail out).
pub fn grid_width(outer: f32, rail: bool) -> f32 {
    let rail = if rail { RAIL_W + RAIL_END } else { PAD_X };
    (outer - rail - PAD_X).max(120.0)
}

/// The rows of `grid` around `[y, y + h)` (one screen above and below), the empty space before
/// and after them keeping the scroll area's height.
fn virtual_rows<'a>(
    state: &'a State,
    s: &'static Strings,
    grid: &Grid,
    which: Which,
    shape: Shape,
    y: f32,
    h: f32,
) -> Element<'a, Message> {
    let lib = &state.library;
    let ord = lib.ordered(which, shape.grouping());
    let shown = grid.visible((y - h).max(0.0), y + 2.0 * h);
    let mut out = column![].width(Fill).align_x(dir::start());
    let top = shown.clone().next().map_or(grid.height, |i| grid.rows[i].y);
    out = out.push(Space::new().height(top));
    let mut bottom = top;
    let mut placed = 0usize;
    // (a page sliding out keeps its full grid: only the grid of the page being shown brings tiles in)
    let entering = state.shown_grid() == Some(which);
    for i in shown {
        let r = grid.rows[i];
        // (rows sit at their computed places: the gap is the space before the next one)
        if r.y > bottom {
            out = out.push(Space::new().height(r.y - bottom));
        }
        out = out.push(match r.kind {
            RowKind::Header(sec) => head(state, which, shape, &ord, sec, r.h, s),
            RowKind::Tiles { items } => {
                let ids = grid_items(lib, which, &ord);
                let from = from_of(which, shape);
                let label = matches!(which, Which::Folder(_));
                let pill = shape.zoom != lucidra_core::zoom::Zoom::Tiny;
                let tiles: Vec<Element<'a, Message>> = (items.0..items.1)
                    .map(|k| {
                        let item = ids[k as usize];
                        // (`STAGGER`: the first tiles on screen enter 30 ms apart; a tile is
                        // numbered by its place among the visible ones, not in the catalog)
                        let place = match r.y + r.h > y {
                            true => {
                                placed += 1;
                                placed - 1
                            }
                            // (above the screen: nobody sees it enter)
                            false => 0,
                        };
                        let build = || {
                            tile(
                                state,
                                item,
                                grid.widths[k as usize],
                                r.h,
                                from,
                                label,
                                pill,
                                s,
                            )
                        };
                        match entering {
                            true => lib.stagger.view(state.now, place, build),
                            false => build(),
                        }
                    })
                    .collect();
                dir::row(tiles)
                    .spacing(match which {
                        Which::Timeline | Which::Videos => shape.metrics().gap,
                        Which::Folder(_) => library::FOLDER.gap,
                    })
                    .height(r.h)
                    .into()
            }
        });
        bottom = r.y + r.h;
    }
    out = out.push(Space::new().height((grid.height - bottom).max(0.0)));
    out.into()
}

/// The catalog item behind each index of a grid: a folder's items, or the order of the zoom level.
fn grid_items<'o>(lib: &'o library::Library, which: Which, ord: &'o Ordered) -> &'o [u32] {
    match which {
        Which::Folder(_) => lib.items_of(which),
        _ => &ord.order,
    }
}

/// Where a tile of grid `which` at `shape` was opened from: a year card's cover opens nothing, it
/// zooms to its year.
fn from_of(which: Which, shape: Shape) -> From {
    match (which, shape.grouping()) {
        (Which::Folder(_), _) => From::Folder,
        (_, Grouping::Year) => From::Cover,
        _ => From::Timeline,
    }
}

/// A heading row: a day's, or at the Months and Years levels a month's or a year's.
fn head<'a>(
    state: &'a State,
    which: Which,
    shape: Shape,
    ord: &Ordered,
    sec: u32,
    h: f32,
    s: &'static Strings,
) -> Element<'a, Message> {
    match shape.grouping() {
        Grouping::Day => section_head(&state.library, which, sec, h, shape.thin_heads(), s),
        by => crate::zoom::view::group_head(state, ord, by, sec, h, s),
    }
}

/// `virtual_rows` while the tiles glide (`Reflow`): each tile near the screen, in the old layout or
/// the new, is pinned at its place between the two; the headings too. The box is as wide as the
/// new layout and as tall as the glide's height. A zoom step (`Reflow::zoomed`) glides between
/// layouts cut by other levels: a tile is found in both by its place in the full day order, and
/// rides the scroll offset's move (`Reflow::lag`).
// ponytail: no `STAGGER` wrapper on a gliding tile (a filter change is not a reflow, so the two
// rarely overlap); wrap `tile` in `lib.stagger.view` if they ever do.
#[allow(clippy::too_many_arguments)]
fn reflow_rows<'a>(
    state: &'a State,
    s: &'static Strings,
    r: &crate::reflow::Reflow,
    grid: &Grid,
    which: Which,
    shape: Shape,
    y: f32,
    h: f32,
) -> Element<'a, Message> {
    let lib = &state.library;
    let now = state.now;
    let ord = lib.ordered(which, shape.grouping());
    let lag = r.lag(now);
    let (y0, y1) = ((y - h).max(0.0), y + 2.0 * h);
    let yf = r.from_y(y);
    let (f0, f1) = ((yf - h).max(0.0), yf + 2.0 * h);
    let (a, b) = (grid.items_in(y0, y1), r.from().items_in(f0, f1));
    let from_ord = r.from_ord().unwrap_or(&ord);
    let w = r.to_w();
    let ids = grid_items(lib, which, &ord);
    let old_ids = grid_items(lib, which, from_ord);
    let from = from_of(which, shape);
    let pill = shape.zoom != lucidra_core::zoom::Zoom::Tiny;
    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(a.len() + b.len() + 8);
    for i in grid.visible(y0, y1) {
        if let RowKind::Header(sec) = grid.rows[i].kind
            && let Some((hy, hh)) = r.head(grid, sec, now)
        {
            layers.push(
                pin(container(head(state, which, shape, &ord, sec, hh, s)).width(w))
                    .position(Point::new(0.0, hy + lag))
                    .into(),
            );
        }
    }
    let mut put = |item: u32, (x, ty, tw, th): (f32, f32, f32, f32)| {
        // (x counts from the start edge: the end edge in right-to-left)
        let x = if dir::rtl() { w - x - tw } else { x };
        layers.push(
            pin(tile(state, item, tw, th, from, false, pill, s))
                .position(Point::new(x, ty + lag))
                .into(),
        );
    };
    // only the tiles near the screen in the new layout or in the old, never the span between them
    // (deep in 100k that span is thousands of tiles)
    for k in a.clone() {
        // (a tile near the screen in one layout only has no glide to show: it is where it is
        // there, so nothing flies a screen's height or a whole library's)
        let near_old = r
            .old_of(&ord, k as u32)
            .filter(|o| b.contains(&(*o as usize)));
        let place = match near_old {
            Some(_) => r.tile(grid, &ord, k as u32, now),
            None => grid.place(k as u32),
        };
        if let (Some(&item), Some(p)) = (ids.get(k), place) {
            put(item, p);
        }
    }
    for k in b {
        let seen_new = r
            .new_of(&ord, k as u32)
            .is_some_and(|n| a.contains(&(n as usize)));
        if seen_new {
            continue;
        }
        if let (Some(&item), Some(p)) = (old_ids.get(k), r.from_place(k as u32)) {
            put(item, p);
        }
    }
    let content = iced::widget::Stack::with_children(layers)
        .width(w)
        .height(r.height(grid, now));
    container(content).width(Fill).align_x(dir::start()).into()
}

/// A day's heading row: `Today  Saturday 6 December · 7 items`.
fn section_head<'a>(
    lib: &'a library::Library,
    which: Which,
    sec: u32,
    h: f32,
    thin: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let (sections, days) = lib.sections_of(which);
    let day = days.get(sec as usize).copied().unwrap_or(0);
    let n = sections.get(sec as usize).map_or(0, |x| x.len as usize);
    let (head, line) = section_words(day, lib.today, n, s);
    // (the Tiny level: a thin label)
    let (role, pad) = match thin {
        true => (Role::META_STRONG, 4.0),
        false => (SECTION_HEAD, 10.0),
    };
    container(
        dir::row([
            text::text(role, head).into(),
            text::sub(Role::NOTE, line).into(),
        ])
        .spacing(10)
        .align_y(Alignment::End),
    )
    .height(h)
    .width(Fill)
    .align_x(dir::start())
    .align_y(Alignment::End)
    .padding(Padding::ZERO.bottom(pad))
    .into()
}

/// A section heading's role (the canvas's 17 px semibold; the kit's nearest, 16 px).
const SECTION_HEAD: Role = Role::PAGE_TITLE;

/// The plain tile (the kind's glyph, or nothing while a photo loads), dimmed by `opacity`.
fn blank<'a>(w: f32, h: f32, opacity: f32, inner: Element<'a, Message>) -> Element<'a, Message> {
    container(inner)
        .center_x(w)
        .center_y(h)
        .style(move |_| container::Style {
            background: Some(
                iced::Color {
                    a: c().hover.a * opacity,
                    ..c().hover
                }
                .into(),
            ),
            border: Border::default().rounded(m::TILE_RADIUS),
            ..container::Style::default()
        })
        .into()
}

/// One tile: the thumbnail cropped to the tile (or the kind's placeholder), a video's `▶ 0:42`
/// pill at its bottom end, dimmed while its root is offline; a press (or Enter) opens it.
#[allow(clippy::too_many_arguments)]
fn tile<'a>(
    state: &'a State,
    item: u32,
    w: f32,
    h: f32,
    from: From,
    label: bool,
    pill: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let lib = &state.library;
    let Some(cat) = lib.catalog.as_ref() else {
        return Space::new().width(w).height(h).into();
    };
    let it = &cat.items[item as usize];
    let pic_h = if label { h - library::FOLDER.label } else { h };
    let dim = lib.offline(item);
    let opacity = if dim { 0.4 } else { 1.0 };
    let pic: Element<'a, Message> = match lib.thumbs.peek(&it.id) {
        Some(Thumb::Picture {
            handle,
            w: tw,
            h: th,
            ..
        }) => {
            let tile_a = w / pic_h.max(1.0);
            let thumb_a = *tw as f32 / (*th).max(1) as f32;
            let fade = lib.thumb_alpha(&it.id);
            let img = image(handle.clone())
                .width(w)
                .height(pic_h)
                .border_radius(m::TILE_RADIUS)
                .opacity(opacity * fade);
            let img: Element<'a, Message> = match ((thumb_a - tile_a) / tile_a).abs() < 0.03 {
                // a justified tile has the thumbnail's own aspect: drawn as it is
                true => img.content_fit(iced::ContentFit::Fill).into(),
                // a square cell: cropped to it in a layer of its own (the CPU renderer ignores
                // an image's own clip; `media::cover`'s note)
                false => media::clip(img.content_fit(iced::ContentFit::Cover)),
            };
            match fade < 1.0 {
                // arriving (AC-MR-6): the picture comes up over the plain tile
                true => stack![blank(w, pic_h, opacity, Space::new().into()), img].into(),
                false => img,
            }
        }
        _ => {
            let glyph = match it.kind {
                Kind::Video => Some(Icon::Film),
                Kind::Audio => Some(Icon::Music),
                // (a photo still loading: the plain tile, no glyph flashing by)
                Kind::Image => {
                    matches!(lib.thumbs.peek(&it.id), Some(Thumb::None)).then_some(Icon::Picture)
                }
            };
            let inner: Element<'a, Message> = match glyph {
                Some(g) => icon::icon(g, 22.0).color(c().text_muted).into(),
                None => Space::new().into(),
            };
            blank(w, pic_h, opacity, inner)
        }
    };
    // (every level but Tiny; the pill fits its tile by its own width: `pill::Pill`)
    let len =
        (pill && it.kind == Kind::Video && it.duration_ms > 0).then(|| duration(it.duration_ms));
    let form = len
        .as_ref()
        .map_or(Pill::None, |l| Pill::fit(w, pic_h, l.chars().count()));
    let pic: Element<'a, Message> = match len {
        Some(len) if form != Pill::None => {
            let label = text::text(Role::META_STRONG, len).color(m::ON_GLASS);
            let pill = media::glass_pill(match form {
                Pill::Full => row![icon::icon(Icon::Play, 10.0).color(m::ON_GLASS), label]
                    .spacing(4)
                    .align_y(Center)
                    .into(),
                _ => Element::from(label),
            });
            stack![
                pic,
                container(pill)
                    .width(w)
                    .height(pic_h)
                    .align_x(dir::end())
                    .align_y(Alignment::End)
                    .padding(form.margin())
            ]
            .into()
        }
        _ => pic,
    };
    let content: Element<'a, Message> = match label {
        true => column![
            pic,
            container(
                text::own(Role::LABEL, it.name.to_string_lossy().into_owned())
                    .wrapping(iced::widget::text::Wrapping::None)
            )
            .width(w)
            .height(library::FOLDER.label)
            .clip(true)
            .align_x(dir::start())
            .align_y(Alignment::End)
        ]
        .into(),
        false => pic,
    };
    let name = it.name.to_string_lossy();
    let what = match it.kind {
        Kind::Image => s.l_photo_tile,
        Kind::Video => s.l_video_tile,
        Kind::Audio => s.l_audio_tile,
    };
    let b = button(content)
        .padding(0)
        .width(w)
        .height(h)
        .style(|_, _| button::Style::default());
    // (hover lifts the tile 4 px and grows it 1.02, a press shrinks it: `Look::TILE`)
    let stop = focus::press(b, m::TILE_RADIUS, Some(lm(Msg::Open(item, it.id, from))))
        .look(lucidra_kit::anim::Look::TILE);
    // (flow 7 §3.4: the tile's menu; while it is open the tile wears the board's 2 px accent
    // ring, AC-CTX-3)
    let id = it.id;
    let stop = lucidra_kit::context_menu::area(stop, false, move |at, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::Tile { item, id, from },
            at,
            key,
        ))
    });
    let targeted = state.ctx.as_ref().is_some_and(
        |m| matches!(m.place, crate::context::Place::Tile { item: i, .. } if i == item),
    );
    let stop: Element<'a, Message> = match targeted {
        true => stack![
            stop,
            container(Space::new().width(w).height(h)).style(|_| container::Style {
                border: Border::default()
                    .rounded(m::TILE_RADIUS)
                    .width(2.0)
                    .color(c().accent),
                ..container::Style::default()
            })
        ]
        .into(),
        false => stop,
    };
    lucidra_kit::tooltip::tip(
        stop,
        i18n::fmt(what, &[&name]),
        iced::widget::tooltip::Position::Bottom,
    )
}

/// The year rail (`LibraryTimeline.dc.html`'s end column): each year at its place down the
/// grid, the thumb at the scroll position; a click on a year jumps there.
fn rail<'a>(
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
    let thumb_y = 8.0 + 20.0 + (y / total).clamp(0.0, 1.0) * (room - 20.0);
    let thumb = container(Space::new().width(6).height(22)).style(|_| {
        container::Style::default()
            .background(c().accent)
            .border(Border::default().rounded(3))
    });
    let thumb = column![
        Space::new().height(thumb_y),
        container(thumb).center_x(RAIL_W)
    ];
    let line = container(Space::new().width(1).height(Fill))
        .style(|_| container::Style::default().background(c().divider));
    let track = container(line).center_x(RAIL_W).padding([8.0, 0.0]);
    let rail = stack![track, thumb, col].width(RAIL_W).height(Fill);
    lucidra_kit::tooltip::tip(rail, s.l_year_rail, iced::widget::tooltip::Position::Left)
}

/// Folders (AC-LIB-11): the tree as on disk, the chosen folder's breadcrumb, line, subfolders and
/// grid.
pub fn folders<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = s.folders;
    if lib.loading() {
        return waiting(title);
    }
    if lib.empty() {
        return empty(state, title, s);
    }
    let Some(cat) = lib.catalog.as_ref() else {
        return empty(state, title, s);
    };
    let tree = tree(state, s);
    let side: Element<'a, Message> = match lib.folder.filter(|d| (*d as usize) < cat.dirs.len()) {
        Some(dir) => folder_side(state, s, dir),
        None => Space::new().width(Fill).into(),
    };
    let divider = container(Space::new().width(1).height(Fill))
        .style(|_| container::Style::default().background(c().divider));
    let body = dir::row([tree, divider.into(), side]).height(Fill).into();
    page(title, None, body)
}

/// The tree column: per root a heading (name, path, Offline / Online), its folders (open ones
/// show their children), **+ Add folder** at the bottom.
fn tree<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let mut col = column![].spacing(2).width(Fill);
    for (ri, root) in cat.roots.iter().enumerate() {
        let st = lib.states.get(&root.id).copied();
        let offline = st == Some(RootState::Offline);
        let name = root
            .path
            .file_name()
            .map_or_else(|| root.path.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned();
        let badge: Element<'a, Message> = match offline {
            true => status_pill(s.l_offline, fixed::WARN, true),
            false => status_pill(s.l_online, fixed::SUCCESS, false),
        };
        let head = dir::row([
            column![
                text::own(Role::CARD_HEADING, name).color(if offline {
                    c().text_sub
                } else {
                    c().text
                }),
                text::own(Role::META, root.path.to_string_lossy().into_owned())
                    .color(c().text_muted),
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            badge,
        ])
        .align_y(Center)
        .padding(Padding {
            top: if ri == 0 { 4.0 } else { 14.0 },
            right: 8.0,
            bottom: 6.0,
            left: 8.0,
        });
        let rd = cat.root_dirs[ri];
        // (flow 7 §3.6: the root's heading opens the root's menu; mouse only, as the heading
        // is not a focus stop — its rows are)
        col = col.push(lucidra_kit::context_menu::area(
            head,
            true,
            move |at, key| {
                // (its path is built only now, on the right-click)
                Message::Ctx(match crate::context::Place::folder(cat, rd) {
                    Some(place) => crate::context::Msg::Open(place, at, key),
                    None => crate::context::Msg::Nothing,
                })
            },
        ));
        let (rows, n) = folder_rows(state, rd, 0, offline);
        if n > 0 {
            col = col.push(rows);
        }
        // a root with media of its own (no subfolder holds them): the root's own row
        if !cat.dirs[rd as usize].items.is_empty() {
            col = col.push(tree_row(state, rd, 0, offline));
        }
    }
    let list = scroll(container(col).padding([8.0, 8.0])).height(Fill);
    let add = container(setting_row::action(
        s.l_add_folder_btn,
        lucidra_kit::button::Kind::Elevated,
        Some(lm(Msg::PickFolder)),
    ))
    .padding(12);
    column![list, add].width(TREE_W).height(Fill).into()
}

/// The rows of `d`'s subfolders at `depth`, each open one followed by its own (an `Expand` by
/// height: the rows grow and shrink, the ones below follow), and how many rows there are.
fn folder_rows<'a>(
    state: &'a State,
    d: u32,
    depth: u16,
    offline: bool,
) -> (Element<'a, Message>, usize) {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let mut col = column![].spacing(TREE_GAP).width(Fill);
    let mut rows = 0;
    for &child in &cat.dirs[d as usize].children {
        col = col.push(tree_row(state, child, depth, offline));
        rows += 1;
        let x = lib.tree_x.get(&child);
        // (closed at rest: not there; closing: there until it has shut)
        if !lib.open_dirs.contains(&child) && !x.is_some_and(|x| x.moving(state.now)) {
            continue;
        }
        let (sub, n) = folder_rows(state, child, depth + 1, offline);
        if n > 0 {
            rows += n;
            col = col.push(match x {
                Some(x) => x.height(
                    state.now,
                    n as f32 * (TREE_ROW_H + TREE_GAP) - TREE_GAP,
                    sub,
                ),
                None => sub,
            });
        }
    }
    (col.into(), rows)
}

/// A tree row's height, and the gap under it (the rows of a subfolder list are this far apart).
const TREE_ROW_H: f32 = 30.0;
const TREE_GAP: f32 = 2.0;

/// A round status pill (`Offline` amber with a warning glyph, `Online` green with a dot).
fn status_pill<'a>(label: &'a str, tone: iced::Color, warn: bool) -> Element<'a, Message> {
    let mark: Element<'a, Message> = match warn {
        true => icon::icon(Icon::TriangleAlert, 11.0).color(tone).into(),
        false => lucidra_kit::chip::dot(tone),
    };
    let inner = dir::row([
        mark,
        text::text(Role::META_STRONG, label).color(tone).into(),
    ])
    .spacing(4)
    .align_y(Center);
    container(inner)
        .padding([2.0, 8.0])
        .style(move |_| container::Style {
            background: warn.then(|| iced::Color { a: 0.12, ..tone }.into()),
            border: Border::default()
                .rounded(radius::FULL)
                .width(if warn { 1.0 } else { 0.0 })
                .color(iced::Color { a: 0.5, ..tone }),
            ..container::Style::default()
        })
        .into()
}

/// A folder's row in the tree: ▸ / ▾ (when it has subfolders), its name, its count.
fn tree_row<'a>(state: &'a State, d: u32, depth: u16, offline: bool) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let dir_ = &cat.dirs[d as usize];
    let chosen = lib.folder == Some(d);
    let open = lib.open_dirs.contains(&d);
    let chevron: Element<'a, Message> = match dir_.children.is_empty() {
        true => Space::new().width(16).into(),
        false => {
            let g = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight.directed()
            };
            mouse_area(container(icon::icon(g, 12.0).color(c().text_muted)).center(16))
                .on_press(lm(Msg::Toggle(d))) // mouse only: Enter on the row opens the folder
                .into()
        }
    };
    let name = match dir_.parent {
        Some(_) => dir_.name.to_string_lossy().into_owned(),
        None => "·".to_string(),
    };
    let ink = if offline { c().text_muted } else { c().text };
    let line = dir::row([
        Space::new().width(f32::from(depth) * 16.0).into(),
        chevron,
        icon::icon(Icon::Folder, 13.0).color(c().text_muted).into(),
        text::own(Role::NOTE, name).color(ink).width(Fill).into(),
        text::sub(Role::META, group(u64::from(dir_.total))).into(),
    ])
    .spacing(8)
    .align_y(Center)
    .height(TREE_ROW_H)
    .padding([0.0, 8.0]);
    let b = button(line)
        .padding(0)
        .width(Fill)
        .style(move |_, status| button::Style {
            background: match (chosen, status) {
                (true, _) => Some(c().accent_soft.into()),
                (false, button::Status::Hovered) => Some(c().hover.into()),
                _ => None,
            },
            border: Border::default().rounded(radius::MENU),
            text_color: c().text,
            ..button::Style::default()
        });
    // (flow 7 §3.6: a folder's menu; a root's has Rescan and Remove folder from library…)
    lucidra_kit::context_menu::area(
        focus::press(b, radius::MENU, Some(lm(Msg::Select(d)))),
        true,
        move |at, key| {
            // (its path is built only now, on the right-click)
            Message::Ctx(match crate::context::Place::folder(cat, d) {
                Some(place) => crate::context::Msg::Open(place, at, key),
                None => crate::context::Msg::Nothing,
            })
        },
    )
}

/// The chosen folder's side: breadcrumb, `86 items · 1.4 GB · Date taken ↓`, subfolder chips and
/// its own items in a square grid.
fn folder_side<'a>(state: &'a State, s: &'static Strings, d: u32) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let trail = cat.trail(d);
    let mut crumbs: Vec<Element<'a, Message>> = Vec::new();
    for (k, &t) in trail.iter().enumerate() {
        let x = &cat.dirs[t as usize];
        let name = match x.parent {
            Some(_) => x.name.to_string_lossy().into_owned(),
            None => cat.roots[x.root as usize]
                .path
                .file_name()
                .map_or_else(
                    || cat.roots[x.root as usize].path.to_string_lossy(),
                    |n| n.to_string_lossy(),
                )
                .into_owned(),
        };
        if k > 0 {
            crumbs.push(
                icon::icon(Icon::ChevronRight.directed(), 11.0)
                    .color(c().text_muted)
                    .into(),
            );
        }
        let last = k + 1 == trail.len();
        let role = if last { Role::CARD_HEADING } else { Role::NOTE };
        let label = text::own(role, name).color(if last { c().text } else { c().text_sub });
        crumbs.push(
            mouse_area(label)
                .on_press(lm(Msg::Select(t))) // mouse only: the tree is the keyboard's way
                .into(),
        );
    }
    let dir_ = &cat.dirs[d as usize];
    let info = format!(
        "{} · {} · {}",
        items(dir_.items.len(), s),
        bytes(dir_.bytes, s),
        s.l_date_taken
    );
    let head = dir::row([
        dir::row(crumbs)
            .spacing(6)
            .align_y(Center)
            .width(Fill)
            .into(),
        text::sub(Role::META, info).into(),
    ])
    .align_y(Center)
    .spacing(12);
    let chips: Vec<Element<'a, Message>> = dir_
        .children
        .iter()
        .map(|&k| {
            let x = &cat.dirs[k as usize];
            let label = format!(
                "{} · {}",
                x.name.to_string_lossy(),
                group(u64::from(x.total))
            );
            lucidra_kit::chip::action(label, lm(Msg::Select(k)))
        })
        .collect();
    let mut col = column![head].spacing(14).width(Fill);
    if !chips.is_empty() {
        // ponytail: wrapped chips flow left to right in Arabic too (iced's wrapping row); a
        // mirrored wrap needs a kit `dir` wrapping row.
        col = col.push(iced::widget::Row::with_children(chips).spacing(8).wrap());
    }
    let which = Which::Folder(d);
    let grid = responsive(move |size| folder_grid(state, s, which, size));
    col = col.push(grid);
    container(col)
        .padding(Padding {
            top: 4.0,
            right: PAD_X,
            bottom: 0.0,
            left: PAD_X,
        })
        .width(Fill)
        .height(Fill)
        .into()
}

fn folder_grid<'a>(
    state: &'a State,
    s: &'static Strings,
    which: Which,
    size: Size,
) -> Element<'a, Message> {
    let lib = &state.library;
    let grid_w = (size.width - BAR_ROOM).max(120.0);
    let shape = Shape::from(GridLayout::Square);
    let grid = lib.layout(which, grid_w, shape);
    let bottom = state.clearance().max(16.0);
    let (y, h) = lib.viewport(which, grid.height + bottom, size.height);
    let rows = virtual_rows(state, s, &grid, which, shape, y, h);
    scroll(container(rows).padding(Padding {
        top: 0.0,
        right: if dir::rtl() { 0.0 } else { BAR_ROOM },
        bottom,
        left: if dir::rtl() { BAR_ROOM } else { 0.0 },
    }))
    .on_scroll(move |v| {
        lm(Msg::Scrolled(
            which,
            v.absolute_offset().y,
            v.bounds().height,
            (v.bounds().width - BAR_ROOM).max(120.0),
        ))
    })
    .width(Fill)
    .height(Length::Fill)
    .into()
}

/// Why a folder was not added, in words (AC-LIB-1).
pub fn refusal(r: &lucidra_library::Refusal, s: &'static Strings) -> String {
    use lucidra_library::Refusal as R;
    let p = |p: &std::path::Path| p.to_string_lossy().into_owned();
    match r {
        R::NotAFolder(x) => i18n::fmt(s.r_not_folder, &[&p(x)]),
        R::Duplicate(x) => i18n::fmt(s.r_duplicate, &[&p(x)]),
        R::Nested { path, other } => i18n::fmt(s.r_nested, &[&p(path), &p(other)]),
        R::Failed(why) => i18n::fmt(s.r_failed, &[why]),
    }
}

/// The page's notice line (a folder that was not added, a catalog that was replaced or did not
/// open), at the card's bottom in the warning colour; none when all is well.
pub fn notice<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let lib = &state.library;
    let words = match (&lib.refusal, &lib.notice) {
        (Some(r), _) => refusal(r, s),
        (None, Some(n)) => n.clone(),
        (None, None) => return None,
    };
    Some(
        container(
            dir::row([
                icon::icon(Icon::TriangleAlert, 13.0)
                    .color(fixed::WARN)
                    .into(),
                text::text(Role::NOTE, words).color(c().text_sub).into(),
            ])
            .spacing(8)
            .align_y(Center),
        )
        .width(Fill)
        .align_x(dir::start())
        .padding([10.0, PAD_X])
        .into(),
    )
}

/// The title bar's line while indexing (`Indexing 2 of 3 folders · 84%` and a 100 px bar).
pub fn progress<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    // (`Appear`: the line fades in with the first scan event and out after the last, as a copy;
    // its bar glides to each share)
    state.indexing.view(state.now, None, |p| {
        let n = (p.done_roots + 1).min(p.of.max(1));
        let share = state.index_share.get(0, state.now).clamp(0.0, 1.0);
        let pct = (share * 100.0).round() as u32;
        let line = i18n::fmt(s.l_indexing, &[&n, &p.of.max(1), &pct]);
        let bar = container(lucidra_kit::progress::bar(share)).width(100);
        dir::row([text::sub(Role::META, line).into(), bar.into()])
            .spacing(10)
            .align_y(Center)
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{LANGUAGES, Lang};

    #[test]
    fn civil_dates_round_trip() {
        for day in [-1000i64, 0, 59, 10_957, 20_428, 30_000] {
            let (y, m, d) = civil(day);
            assert_eq!(
                lucidra_media::image::probe::days_from_civil(y, i64::from(m), i64::from(d)),
                day
            );
        }
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(weekday(0), 4, "1970-01-01 was a Thursday");
        let day = lucidra_media::image::probe::days_from_civil(2026, 12, 6);
        assert_eq!(weekday(day), 0, "6 December 2026 is a Sunday");
    }

    #[test]
    fn ac_lib_10_section_words_in_both_languages() {
        let today = lucidra_media::image::probe::days_from_civil(2026, 12, 7);
        i18n::set(Lang::EN);
        let s = i18n::s();
        assert_eq!(section_words(today, today, 7, s).0, "Today");
        assert_eq!(
            section_words(today - 1, today, 7, s),
            ("Yesterday".into(), "Sunday 6 December · 7 items".into())
        );
        assert_eq!(section_words(today - 3, today, 4, s).0, "Friday");
        assert_eq!(
            section_words(today - 30, today, 12, s),
            ("7 November".into(), "12 items".into())
        );
        assert_eq!(section_words(today - 400, today, 1, s).1, "1 item");
        assert!(section_words(today - 400, today, 1, s).0.ends_with("2025"));
        let ar = LANGUAGES[1].strings;
        assert_eq!(
            section_words(today, today, 2, ar).1,
            "الاثنين 7 ديسمبر · عنصران"
        );
        assert_eq!(items(7, ar), "7 عناصر");
        assert_eq!(items(12_480, ar), "12,480 عنصرًا");
    }

    #[test]
    fn numbers_sizes_and_durations() {
        assert_eq!(group(12_480), "12,480");
        assert_eq!(group(3), "3");
        assert_eq!(group(1_234_567), "1,234,567");
        i18n::set(Lang::EN);
        assert_eq!(bytes(1_503_238_553, i18n::s()), "1.4 GB");
        assert_eq!(bytes(412 << 20, i18n::s()), "412 MB");
        assert_eq!(bytes(412 << 20, LANGUAGES[1].strings), "412 ميغابايت");
        assert_eq!(duration(42_000), "0:42");
        assert_eq!(duration(728_000), "12:08");
        assert_eq!(duration(3_723_000), "1:02:03");
    }
}
