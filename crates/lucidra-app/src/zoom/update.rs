// SPDX-License-Identifier: GPL-3.0-or-later
//! A zoom step (docs/specs/timeline-zoom.md AC-TZ-1, AC-TZ-3, AC-TZ-4, AC-TZ-5): the new level's
//! layout, the scroll offset that keeps the anchor where it was, the tiles gliding there (the
//! grid's reflow), the level remembered. Nothing here decodes or reads a disk: the layouts are
//! the grid's own O(n) math and the thumbnails are the cached 320 px ones the grid already asks.
use iced::{Point, Size, Task};
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;

use super::anchor::Anchor;
use super::keys::Step;
use super::shape::Shape;
use crate::app::{Message, State};
use crate::library::Which;
use crate::reflow::Reflow;
use crate::view::library::{PAD_X, grid_width};

/// What asks for a zoom step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Msg {
    /// A shortcut: the top-left tile stays.
    Key(Step),
    /// Ctrl + wheel or a pinch over the grid: the tile under the pointer stays.
    Wheel(lucidra_kit::zoom_input::Zoomed),
    /// A month or a year heading (or a year's cover) was clicked: the next level down, scrolled
    /// to it. The section's index at the current level.
    Into(u32),
}

/// What the step keeps in place.
enum Pin {
    TopLeft,
    Pointer(Point, Size),
    Group(u32),
}

impl State {
    /// The zoom level of grid `which` (a folder has none).
    pub fn zoom_of(&self, which: Option<Which>) -> Zoom {
        match which {
            // (the results zoom as the Timeline does: one level for both)
            Some(Which::Timeline | Which::Search | Which::Favorites | Which::Category) => {
                self.settings.library.timeline_zoom
            }
            Some(Which::Videos) => self.settings.library.videos_zoom,
            _ => Zoom::Medium,
        }
    }

    /// The layout setting and zoom level of grid `which`.
    pub fn shape_of(&self, which: Option<Which>) -> Shape {
        match which {
            Some(Which::Folder(_)) => Shape {
                mode: GridLayout::Square,
                zoom: Zoom::Medium,
            },
            _ => Shape {
                mode: self.settings.library.layout,
                zoom: self.zoom_of(which),
            },
        }
    }

    /// The pointer's distance from the grid's start edge (the grid's padding is on that edge,
    /// mirrored in Arabic) for a point `at` in an area `size` wide.
    pub fn pointer_x(&self, at: Point, size: Size) -> f32 {
        let x = match self.rtl() {
            true => size.width - at.x,
            false => at.x,
        };
        x - PAD_X
    }

    /// A zoom request: on the Timeline or the Videos page only, and only with something to zoom.
    pub fn zoom(&mut self, msg: Msg) -> Task<Message> {
        let Some(which) = self
            .library_grid()
            .filter(|w| !matches!(w, Which::Folder(_)))
        else {
            return Task::none();
        };
        if self.library.items_of(which).is_empty() {
            return Task::none();
        }
        let cur = self.zoom_of(Some(which));
        let (target, pin) = match msg {
            Msg::Key(Step::Bigger) => (cur.bigger(), Pin::TopLeft),
            Msg::Key(Step::Smaller) => (cur.smaller(), Pin::TopLeft),
            Msg::Key(Step::Reset) => (Zoom::Medium, Pin::TopLeft),
            Msg::Wheel(z) => {
                let mut to = cur;
                for _ in 0..z.steps.unsigned_abs() {
                    to = if z.steps > 0 {
                        to.bigger()
                    } else {
                        to.smaller()
                    };
                }
                (to, Pin::Pointer(z.at, z.area))
            }
            Msg::Into(group) => match cur {
                Zoom::Months => (Zoom::Small, Pin::Group(group)),
                Zoom::Years => (Zoom::Months, Pin::Group(group)),
                _ => return Task::none(),
            },
        };
        match target == cur {
            true => Task::none(),
            false => self.zoom_to(which, cur, target, pin),
        }
    }

    fn zoom_to(&mut self, which: Which, cur: Zoom, target: Zoom, pin: Pin) -> Task<Message> {
        let width = grid_width(self.content_width(), true).floor();
        let mode = self.settings.library.layout;
        let (from, to) = (Shape { mode, zoom: cur }, Shape { mode, zoom: target });
        let bottom = self.clearance().max(16.0);
        let area = self.grid_area();
        let lib = &self.library;
        let (old, old_ord) = (
            lib.layout(which, width, from),
            lib.ordered(which, from.grouping()),
        );
        let (y, h, _) = match lib.scroll.get(&which).copied() {
            Some((y, h, w)) if h > 0.0 => (y, h, w),
            _ => (0.0, area.height, width),
        };
        let y = y.clamp(0.0, (old.height + bottom - h).max(0.0));
        let anchor = match pin {
            Pin::TopLeft => Anchor::top_left(&old, &old_ord, y),
            Pin::Pointer(at, size) => {
                Anchor::at_point(&old, &old_ord, self.pointer_x(at, size).max(0.0), at.y, y)
            }
            Pin::Group(g) => Anchor::of_group(&old_ord, g),
        };
        let (new, new_ord) = (
            lib.layout(which, width, to),
            lib.ordered(which, to.grouping()),
        );
        let new_y = anchor
            .and_then(|a| a.scroll_in(&new, &new_ord, h, bottom))
            .unwrap_or(0.0);
        let (generation, filter) = (lib.generation, lib.filter);
        // the level is remembered per page
        match which {
            Which::Timeline | Which::Search | Which::Favorites | Which::Category => {
                self.settings.library.timeline_zoom = target
            }
            _ => self.settings.library.videos_zoom = target,
        }
        self.remember();
        // the tiles glide from where they were drawn; the offset is at its new place at once
        let now = self.now;
        // (a step made mid-glide leaves from where the tiles are drawn, not from the old layout)
        let prev = self
            .reflow
            .take()
            .filter(|r| r.which == which && lucidra_kit::motion::Moving::moving(r, now));
        let mut r = Reflow::start(which, old, width, now);
        if let Some(prev) = prev {
            r = r.after(prev, old_ord.clone(), now);
        }
        let r = r.zoomed(new_y - y, old_ord, from.grouping() != to.grouping());
        self.reflow = lucidra_kit::motion::Moving::moving(&r, now).then_some(r);
        self.grid_seen = Some((which, generation, filter, to, width as u32));
        self.library.scroll.entry(which).or_insert((0.0, h, width));
        self.library.scroll_to(which, new_y).map(Message::Library)
    }
}
