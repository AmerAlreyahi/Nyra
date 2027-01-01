// SPDX-License-Identifier: GPL-3.0-or-later
//! The virtual grid: only the rows on screen are built.

use super::*;
use iced::widget::column;

/// The rows of `grid` around `[y, y + h)` (one screen above and below), the empty space before
/// and after them keeping the scroll area's height.
pub(super) fn virtual_rows<'a>(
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
    let mut first_tile = true;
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
                        let tile = match entering {
                            true => lib.stagger.view(state.now, place, build),
                            false => build(),
                        };
                        // (the tour's mark 4 points at the first tile on screen of the Timeline)
                        match first_tile && r.y + r.h > y && entering && which == Which::Timeline {
                            true => {
                                first_tile = false;
                                crate::onboarding::anchor::anchor(
                                    crate::onboarding::Anchor::Tile,
                                    tile,
                                )
                            }
                            false => tile,
                        }
                    })
                    .collect();
                dir::row(tiles)
                    .spacing(match which {
                        Which::Timeline
                        | Which::Videos
                        | Which::Search
                        | Which::Favorites
                        | Which::Category => shape.metrics().gap,
                        Which::Folder(_) => library::FOLDER.gap,
                    })
                    .height(r.h)
                    .into()
            }
        });
        bottom = r.y + r.h;
    }
    out = out.push(Space::new().height((grid.height - bottom).max(0.0)));
    // (the Videos page's discs and links, in the room the grid leaves them; not built once they are scrolled away)
    match lib.links_room(which, grid.width) {
        room if room > y => {
            let mut top = column![].width(grid.width);
            if lib.discs > 0 {
                let discs = crate::view::drive::view(state, s, grid.width);
                top = top.push(container(discs).height(crate::view::drive::height(lib.discs)));
            }
            if lib.links > 0 {
                top = top.push(crate::view::opened::view(state, s, grid.width));
            }
            stack![out, top].into()
        }
        _ => out.into(),
    }
}

/// The catalog item behind each index of a grid: a folder's items, or the order of the zoom level.
pub(super) fn grid_items<'o>(
    lib: &'o library::Library,
    which: Which,
    ord: &'o Ordered,
) -> &'o [u32] {
    match which {
        Which::Folder(_) => lib.items_of(which),
        _ => &ord.order,
    }
}

/// Where a tile of grid `which` at `shape` was opened from: a year card's cover opens nothing, it
/// zooms to its year.
pub(super) fn from_of(which: Which, shape: Shape) -> From {
    match (which, shape.grouping()) {
        (Which::Folder(_), _) => From::Folder,
        (_, Grouping::Year) => From::Cover,
        (Which::Search, _) => From::Search,
        (Which::Favorites, _) => From::Favorites,
        (Which::Category, _) => From::Category,
        _ => From::Timeline,
    }
}

/// A heading row: a day's, or at the Months and Years levels a month's or a year's.
pub(super) fn head<'a>(
    state: &'a State,
    which: Which,
    shape: Shape,
    ord: &Ordered,
    sec: u32,
    h: f32,
    s: &'static Strings,
) -> Element<'a, Message> {
    match shape.grouping() {
        Grouping::Day => section_head(state, which, sec, h, shape.thin_heads(), s),
        by => crate::zoom::view::group_head(state, ord, by, sec, h, s),
    }
}
