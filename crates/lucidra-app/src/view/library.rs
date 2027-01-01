// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's pages (docs/specs/library-1.md): Timeline (`design/canvas/LibraryTimeline.dc.html`,
//! `LibraryTimelineRTL.dc.html`), Folders (`LibraryFolders.dc.html`), the empty state
//! (`EmptyStates.dc.html`) and the title bar's indexing line. A pure function of the state: the
//! grid is virtualised (only the rows on screen and one screen around them are built; the rest
//! of the height is empty space), thumbnails are the textures `library::Library` holds.
use iced::widget::{Space, button, column, container, mouse_area, pin, responsive, stack};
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

/// The room a page's head has for its sort button, beside its title and `others` (wide). In a
/// window too narrow for even the smallest button beside the title, the title gives its place up
/// (the sidebar's lit row still says it): `false`.
fn head_room(state: &State, title: &str, others: f32) -> (bool, f32) {
    // (`text::line` cuts a title in whole px of its room: one more than it is wide is enough)
    let title = text::width(title, text::size(Role::PAGE), text::font(Role::PAGE)) + 1.0;
    let room = state.content_width() - 2.0 * PAD_X - 16.0 - others;
    match room - title >= super::sort::least() {
        true => (true, room - title),
        false => (false, room),
    }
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

    /// A list page's (Videos, Favorites): the same, by whether its list is empty.
    pub fn of_list(lib: &library::Library, order: &[u32]) -> Body {
        match (lib.loading(), order.is_empty()) {
            (true, _) => Body::Waiting,
            (false, true) => Body::Empty,
            (false, false) => Body::Grid,
        }
    }

    /// The Videos page's: by whether the library has a video.
    pub fn of_videos(lib: &library::Library) -> Body {
        // (the links or a disc alone are a page too)
        match Body::of_list(lib, &lib.videos.order) {
            Body::Empty
                if lib.links + lib.discs > 0
                    && lib.origin(crate::origin::Shelf::Media) == crate::origin::Origin::All =>
            {
                Body::Grid
            }
            body => body,
        }
    }

    /// The Favorites page's: by whether anything is a favourite.
    pub fn of_favorites(lib: &library::Library) -> Body {
        Body::of_list(lib, &lib.favorites.order)
    }

    /// A smart category page's: waits while loading, empty when no item belongs, grid otherwise
    /// (keeping Timeline chips visible even if a chip filter leaves zero items).
    pub fn of_category(lib: &library::Library) -> Body {
        match (
            lib.loading() || lib.category.loading,
            lib.category.all.is_empty(),
        ) {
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

// One part of the library pages per file (ADR 0019); the children see this file's items and
// imports, and what was public here stays public here.
mod folders;
mod grid;
mod notices;
mod rail;
mod tiles;
mod timeline;
mod words;

pub use self::folders::*;
use self::grid::*;
pub use self::notices::*;
use self::rail::*;
use self::tiles::*;
pub(crate) use self::tiles::{SECTION_HEAD, blank};
pub use self::timeline::*;
pub use self::words::*;

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
