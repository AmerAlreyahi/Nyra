// SPDX-License-Identifier: GPL-3.0-or-later
//! The Months and Years levels' sections (docs/specs/timeline-zoom.md AC-TZ-2): the day sections
//! of the Timeline merged by month or by year. A month keeps every item (a dense mosaic); a year
//! keeps only its newest few as covers, so the grid lays out a handful of tiles per year, not the
//! library. Built once per catalog, filter and grouping (cached in `Library::ordered`).
use crate::grid::Section;
use crate::library::Ordered;
use crate::view::library::civil;
use crate::zoom::shape::{COVERS, Grouping};

impl Ordered {
    /// This order cut by `by` (day: the same order, copied).
    // ponytail: a year's covers are its newest `COVERS` items; spread them over the year (every
    // n-th) when a card of six from one afternoon looks wrong to the owner.
    pub fn regrouped(&self, by: Grouping) -> Ordered {
        let key = |day: i64| {
            let (y, m, _) = civil(day);
            match by {
                Grouping::Day => day,
                Grouping::Month => y * 12 + i64::from(m) - 1,
                Grouping::Year => y,
            }
        };
        // (sorted by something else, each heading is its own group at every level)
        let dated = self.heads.is_empty();
        let mut out = Ordered {
            heads: self.heads.clone(),
            ..Ordered::default()
        };
        let mut last = None;
        for (si, sec) in self.sections.iter().enumerate() {
            let day = self.days[si];
            let group = if dated { key(day) } else { si as i64 };
            if last != Some(group) {
                last = Some(group);
                let year = civil(day).0;
                if dated && out.years.last().is_none_or(|y| y.0 != year) {
                    out.years.push((year, out.days.len() as u32));
                }
                out.days.push(day);
                out.starts.push(sec.start);
                out.totals.push(0);
                out.sections.push(Section {
                    start: out.order.len() as u32,
                    len: 0,
                });
            }
            let (Some(group), Some(total)) = (out.sections.last_mut(), out.totals.last_mut())
            else {
                continue;
            };
            *total += sec.len;
            let room = match by {
                Grouping::Year => COVERS.saturating_sub(group.len as usize) as u32,
                _ => sec.len,
            };
            let take = sec.len.min(room);
            let from = sec.start as usize;
            out.order
                .extend_from_slice(&self.order[from..from + take as usize]);
            group.len += take;
        }
        out.covers = by == Grouping::Year;
        out
    }

    /// Section `si`'s item count in the library (a year card holds a few covers of many).
    pub fn total(&self, si: usize) -> u32 {
        self.totals
            .get(si)
            .copied()
            .or_else(|| self.sections.get(si).map(|s| s.len))
            .unwrap_or(0)
    }

    /// The group that holds position `pos` of the full day order.
    pub fn group_of_pos(&self, pos: u32) -> Option<u32> {
        let start = |i: usize| {
            self.starts
                .get(i)
                .copied()
                .unwrap_or(self.sections[i].start)
        };
        let (mut lo, mut hi) = (0, self.sections.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            match start(mid) <= pos {
                true => lo = mid + 1,
                false => hi = mid,
            }
        }
        lo.checked_sub(1).map(|g| g as u32)
    }

    /// Where the grid index `k` sits in the full day order.
    pub fn pos_of(&self, k: u32) -> u32 {
        if !self.covers {
            return k;
        }
        let g = self
            .sections
            .partition_point(|s| s.start <= k)
            .saturating_sub(1);
        let (first, start) = (self.sections.get(g), self.starts.get(g));
        match (first, start) {
            (Some(s), Some(p)) => p + (k - s.start),
            _ => k,
        }
    }

    /// The grid index of position `pos` of the day order (none: a year card shows no cover of it).
    pub fn index_of(&self, pos: u32) -> Option<u32> {
        if !self.covers {
            return Some(pos);
        }
        let g = self.group_of_pos(pos)? as usize;
        let local = pos - self.starts.get(g)?;
        let s = self.sections.get(g)?;
        (local < s.len).then_some(s.start + local)
    }
}
