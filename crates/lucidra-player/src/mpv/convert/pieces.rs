// SPDX-License-Identifier: GPL-3.0-or-later
//! A film made for a TV while it plays there (docs/specs/cast.md): short pieces, one after the other, in a folder of
//! their own. The maker stays a little ahead of the piece the TV is at and waits there.
use std::path::Path;

/// The list mpv writes; its pieces are `s0.ts`, `s1.ts`, … beside it, each there once it is whole.
pub const LIST: &str = "s.m3u8";
/// The file that says which piece the TV asked for last.
pub const WANTED: &str = "wanted";
/// About how long a piece is.
const PIECE: f64 = 4.0;
/// So many pieces ahead it waits, and goes on when the TV came this near.
const AHEAD: u32 = 30;
const NEAR: u32 = 22;

/// Pictures a second, as a fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rate {
    pub n: u32,
    pub d: u32,
}

impl Rate {
    /// The film's own, or half or a quarter of it: older TVs take 30 a second and no more.
    pub fn of(fps: f64) -> Rate {
        let plain = Rate { n: 30, d: 1 };
        if !(1.0..=500.0).contains(&fps) {
            return plain;
        }
        let mut fps = fps;
        while fps > 31.0 {
            fps /= 2.0;
        }
        if fps < 9.0 {
            return Rate { n: 10, d: 1 };
        }
        // (23.976 and 29.97 are 24000 and 30000 over 1001)
        for whole in [24, 30, 15, 12] {
            if (fps - f64::from(whole) * 1000.0 / 1001.0).abs() < 0.004 {
                return Rate {
                    n: whole * 1000,
                    d: 1001,
                };
            }
        }
        if (fps - fps.round()).abs() < 0.004 {
            return Rate {
                n: fps.round() as u32,
                d: 1,
            };
        }
        Rate {
            n: (fps * 1000.0).round() as u32,
            d: 1000,
        }
    }

    /// The pictures in a piece: its first is a key picture, so a piece starts anywhere the TV goes.
    pub(super) fn frames(self) -> u32 {
        (PIECE * f64::from(self.n) / f64::from(self.d)).round() as u32
    }

    /// How long a piece is.
    pub fn piece(self) -> f64 {
        f64::from(self.frames()) * f64::from(self.d) / f64::from(self.n)
    }
}

/// How far ahead the maker is.
#[derive(Debug, Default)]
pub(super) struct Ahead {
    made: u32,
    waits: bool,
}

impl Ahead {
    /// Looks at the folder: must it wait now? `None`: as before.
    pub fn change(&mut self, folder: &Path) -> Option<bool> {
        while folder.join(format!("s{}.ts", self.made)).exists() {
            self.made += 1;
        }
        let wanted = std::fs::read_to_string(folder.join(WANTED));
        let wanted: u32 = wanted.ok().and_then(|w| w.trim().parse().ok()).unwrap_or(0);
        let waits = match self.waits {
            false => self.made > wanted.saturating_add(AHEAD),
            true => self.made > wanted.saturating_add(NEAR),
        };
        (std::mem::replace(&mut self.waits, waits) != waits).then_some(waits)
    }

    pub fn waits(&self) -> bool {
        self.waits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-CAST-6: every film gets a rate an older TV takes, and pieces of whole pictures of about four seconds.
    #[test]
    fn ac_cast_6_rates_tvs_take() {
        for (film, n, d) in [
            (23.976024, 24000, 1001),
            (24.0, 24, 1),
            (25.0, 25, 1),
            (29.97003, 30000, 1001),
            (50.0, 25, 1),
            (59.94006, 30000, 1001),
            (60.0, 30, 1),
            (120.0, 30, 1),
            (18.75, 18750, 1000),
            (1.0, 10, 1),
            (0.0, 30, 1),
            (f64::NAN, 30, 1),
            (90000.0, 30, 1),
        ] {
            let rate = Rate::of(film);
            assert_eq!(rate, Rate { n, d }, "{film}");
            let piece = rate.piece();
            assert!((3.9..4.1).contains(&piece), "{film}: {piece}");
            let pictures = piece * f64::from(n) / f64::from(d);
            assert!((pictures - pictures.round()).abs() < 1e-9);
        }
    }

    #[test]
    fn ac_cast_6_the_maker_waits_for_the_tv() {
        let dir = std::env::temp_dir().join(format!("nyra-ahead-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Ahead::default();
        assert_eq!(a.change(&dir), None);
        for n in 0..31 {
            std::fs::write(dir.join(format!("s{n}.ts")), "").unwrap();
        }
        assert_eq!(a.change(&dir), Some(true));
        assert_eq!(a.change(&dir), None);
        std::fs::write(dir.join(WANTED), "8").unwrap();
        assert_eq!(a.change(&dir), None, "not near yet");
        std::fs::write(dir.join(WANTED), "9").unwrap();
        assert_eq!(a.change(&dir), Some(false));
        // (pieces the TV has passed are gone: it goes on from where it was)
        std::fs::remove_file(dir.join("s0.ts")).unwrap();
        std::fs::write(dir.join("s31.ts"), "").unwrap();
        assert_eq!(a.change(&dir), None);
        assert_eq!(a.made, 32);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
