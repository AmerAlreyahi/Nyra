// SPDX-License-Identifier: GPL-3.0-or-later
//! Which chrome regions the pointer is over (AC-UXF-1): one bit per region, so two regions that
//! enter and leave in any order never desynchronise the way one shared `bool` did.

/// A set of up to eight regions (each screen numbers its own, 0..8).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hover(u8);

impl Hover {
    /// The pointer entered (`on`) or left `region`.
    pub fn set(&mut self, region: u8, on: bool) {
        debug_assert!(region < 8);
        match on {
            true => self.0 |= 1 << region,
            false => self.0 &= !(1 << region),
        }
    }

    /// Over any region.
    pub fn any(self) -> bool {
        self.0 != 0
    }

    /// Over none (a region that went away under the pointer never says it left).
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_are_independent() {
        let mut h = Hover::default();
        h.set(0, true);
        h.set(2, true);
        h.set(0, false);
        assert!(h.any(), "region 2 is still hovered");
        h.set(2, false);
        assert!(!h.any());
    }
}
