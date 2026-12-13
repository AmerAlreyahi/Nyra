// SPDX-License-Identifier: GPL-3.0-or-later
//! What a zoom level means for the grid (docs/specs/timeline-zoom.md AC-TZ-2): the tile size, the
//! gap and the heading row, and whether the page groups by day, month or year.
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;

use crate::grid::Metrics;
use crate::library::TIMELINE;

/// How the page's sections are cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grouping {
    Day,
    Month,
    Year,
}

/// The layout setting and the zoom level together: everything a dated grid's layout depends on
/// besides the width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub mode: GridLayout,
    pub zoom: Zoom,
}

impl From<GridLayout> for Shape {
    fn from(mode: GridLayout) -> Shape {
        Shape {
            mode,
            zoom: Zoom::Medium,
        }
    }
}

/// The covers one year card shows.
pub const COVERS: usize = 6;

impl Shape {
    /// The grid's metrics at this level. Months and Years are always square mosaics.
    pub fn metrics(self) -> Metrics {
        let (target, gap, header) = match self.zoom {
            Zoom::Large => (440.0, 8.0, 44.0),
            Zoom::Medium => (TIMELINE.target, TIMELINE.gap, TIMELINE.header),
            Zoom::Small => (112.0, 4.0, 36.0),
            Zoom::Tiny => (56.0, 2.0, 26.0),
            Zoom::Months => (72.0, 2.0, 40.0),
            Zoom::Years => (130.0, 8.0, 56.0),
        };
        Metrics {
            mode: match self.zoom.is_overview() {
                true => GridLayout::Square,
                false => self.mode,
            },
            target,
            gap,
            header,
            // (AC-TZ-9: the small levels run edge to edge)
            fill_last: matches!(self.zoom, Zoom::Small | Zoom::Tiny),
            ..TIMELINE
        }
    }

    pub fn grouping(self) -> Grouping {
        match self.zoom {
            Zoom::Months => Grouping::Month,
            Zoom::Years => Grouping::Year,
            _ => Grouping::Day,
        }
    }

    /// Day headings shrink to thin labels at the smallest tiles.
    pub fn thin_heads(self) -> bool {
        self.zoom == Zoom::Tiny
    }
}
