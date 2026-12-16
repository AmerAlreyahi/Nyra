// SPDX-License-Identifier: GPL-3.0-or-later
//! EXIF orientation 1–8 (AC-VIEW-6): how the stored pixels are turned to be shown upright.
//! Applied on the decode worker to every level (the embedded preview included).

/// The EXIF `Orientation` tag. Anything outside 1–8 is treated as 1 (as browsers do).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Orientation(u8);

impl Orientation {
    pub const UPRIGHT: Orientation = Orientation(1);

    pub fn new(tag: u32) -> Orientation {
        match tag {
            1..=8 => Orientation(tag as u8),
            _ => Orientation(1),
        }
    }

    pub fn tag(self) -> u8 {
        self.0.max(1)
    }

    /// The stored image's width and height swap (orientations 5–8 turn it a quarter).
    pub fn swaps(self) -> bool {
        self.0 >= 5
    }

    /// The shown size of a stored `w × h` image.
    pub fn shown(self, w: u32, h: u32) -> (u32, u32) {
        match self.swaps() {
            true => (h, w),
            false => (w, h),
        }
    }

    /// The upright RGBA of `pixels` (stored, `w × h`, 4 bytes a pixel) and its size. 1 returns
    /// the input unchanged and 2 mirrors it in place (no copy); the turns write a new buffer.
    pub fn apply(self, mut pixels: Vec<u8>, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
        if self.tag() == 1 || w == 0 || h == 0 {
            return (pixels, w, h);
        }
        if self.0 == 2 {
            mirror(&mut pixels, w);
            return (pixels, w, h);
        }
        let (ow, oh) = self.shown(w, h);
        let (w, h) = (w as usize, h as usize);
        let mut out = vec![0u8; pixels.len()];
        let src = |x: usize, y: usize| (y * w + x) * 4;
        for oy in 0..oh as usize {
            for ox in 0..ow as usize {
                // the stored pixel shown at (ox, oy)
                let (x, y) = match self.0 {
                    2 => (w - 1 - ox, oy),
                    3 => (w - 1 - ox, h - 1 - oy),
                    4 => (ox, h - 1 - oy),
                    5 => (oy, ox),
                    6 => (oy, h - 1 - ox),
                    7 => (w - 1 - oy, h - 1 - ox),
                    _ => (w - 1 - oy, ox), // 8
                };
                let at = (oy * ow as usize + ox) * 4;
                out[at..at + 4].copy_from_slice(&pixels[src(x, y)..src(x, y) + 4]);
            }
        }
        (out, ow, oh)
    }
}

/// Mirrors RGBA rows of `w` pixels left to right, in place (EXIF 2 and the Viewer's flip).
pub fn mirror(pixels: &mut [u8], w: u32) {
    let w = w as usize;
    if w == 0 {
        return;
    }
    for row in pixels.chunks_exact_mut(w * 4) {
        for x in 0..w / 2 {
            let (a, b) = (x * 4, (w - 1 - x) * 4);
            for c in 0..4 {
                row.swap(a + c, b + c);
            }
        }
    }
}

#[cfg(test)]
#[path = "orient_tests.rs"]
mod tests;
