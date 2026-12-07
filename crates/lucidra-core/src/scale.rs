// SPDX-License-Identifier: GPL-3.0-or-later
//! Interface size (owner 2026-12-07: "I want the size to be based on the screen and screen size:
//! on 2880×1800 at 200 % vs 1920×1080 at 100 % it doesn't have the same size feeling"; spec
//! `docs/specs/chrome-and-scale.md`). A factor the app applies on top of the OS scale (iced's
//! `scale_factor`), so the UI takes a similar share of every screen.
//!
//! **Auto** (the default): a screen of 1440 × 900 logical px (the design's review size, the
//! owner's laptop at 200 %) is 1.0; a bigger one scales with it, by the smaller of width / 1440
//! and height / 900 (a wide screen is not a tall one), clamped to 90–150 % and rounded to 5 %
//! steps (a scale that wobbles by a percent between two monitors would re-lay out for nothing).
//! **Manual**: one of [`InterfaceSize::CHOICES`], whatever the screen.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The reference screen (logical px) Auto calls 100 %.
pub const REFERENCE: (f32, f32) = (1440.0, 900.0);
/// Auto stays within these percents.
pub const AUTO_MIN: u32 = 90;
pub const AUTO_MAX: u32 = 150;
/// Auto moves in steps of this many percent.
pub const STEP: u32 = 5;

/// Settings › Appearance › Interface size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InterfaceSize {
    /// Follows the screen the window is on ([`auto_percent`]).
    #[default]
    Auto,
    /// A fixed percent (one of [`InterfaceSize::CHOICES`]).
    Percent(u32),
}

impl InterfaceSize {
    /// The manual sizes Settings offers (OpenCircle's widget sizes: S 90, M 100, L 110, plus the
    /// two large steps a far-away screen needs).
    pub const CHOICES: [u32; 5] = [90, 100, 110, 125, 150];

    /// The percent to use on a screen of `screen` logical px (`None`: not known yet, Auto falls
    /// back to `last_auto`, the percent the last screen gave).
    pub fn percent(self, screen: Option<(f32, f32)>, last_auto: u32) -> u32 {
        match self {
            InterfaceSize::Percent(p) => p,
            InterfaceSize::Auto => screen.map_or(clamp_auto(last_auto), auto_percent),
        }
    }
}

fn clamp_auto(p: u32) -> u32 {
    p.clamp(AUTO_MIN, AUTO_MAX)
}

/// Auto's percent for a screen of `w` × `h` logical px (the OS scale already applied).
pub fn auto_percent((w, h): (f32, f32)) -> u32 {
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return 100;
    }
    let k = (w / REFERENCE.0).min(h / REFERENCE.1);
    let steps = (f64::from(k) * 100.0 / f64::from(STEP)).round();
    clamp_auto((steps as u32).saturating_mul(STEP))
}

/// The screen in logical px from what iced reports: `monitor_size` divides the monitor's pixels
/// by the window's whole factor (the OS scale times the app's `percent`), so the app's share is
/// put back.
pub fn os_logical(reported: (f32, f32), percent: u32) -> (f32, f32) {
    let k = percent as f32 / 100.0;
    (reported.0 * k, reported.1 * k)
}

impl Serialize for InterfaceSize {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            InterfaceSize::Auto => s.serialize_str("auto"),
            InterfaceSize::Percent(p) => s.serialize_u32(*p),
        }
    }
}

impl<'de> Deserialize<'de> for InterfaceSize {
    /// `"auto"` or a percent; a percent that is not a choice snaps to the nearest one; anything
    /// else is Auto.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = toml::Value::deserialize(d)?;
        Ok(match value {
            toml::Value::Integer(p) if p > 0 => {
                let p = u32::try_from(p).unwrap_or(u32::MAX);
                let near = InterfaceSize::CHOICES
                    .into_iter()
                    .min_by_key(|c| c.abs_diff(p))
                    .unwrap_or(100);
                InterfaceSize::Percent(near)
            }
            _ => InterfaceSize::Auto,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-SCALE-1: Auto's table — the reference screen is 100 %, a bigger screen scales with its
    /// smaller ratio, in 5 % steps, within 90–150 %.
    #[test]
    fn ac_scale_1_auto_follows_the_screen() {
        let cases = [
            // the owner's laptop: 2880 × 1800 at 200 %
            ((1440.0, 900.0), 100),
            // the owner's monitor: 1920 × 1080 at 100 %
            ((1920.0, 1080.0), 120),
            ((1920.0, 1200.0), 135),
            ((1680.0, 1050.0), 115),
            // 2560 × 1440 at 100 %: 160 % clamped
            ((2560.0, 1440.0), 150),
            // 3840 × 2160 at 150 %: logical 2560 × 1440
            ((3840.0 / 1.5, 2160.0 / 1.5), 150),
            // 3840 × 2160 at 200 %: logical 1920 × 1080
            ((1920.0, 1080.0), 120),
            // ultrawide 3440 × 1440: the height decides
            ((3440.0, 1440.0), 150),
            ((2560.0, 1080.0), 120),
            // tiny screens clamp at 90 %
            ((1366.0, 768.0), 90),
            ((1280.0, 800.0), 90),
            ((1024.0, 600.0), 90),
        ];
        for (screen, want) in cases {
            assert_eq!(auto_percent(screen), want, "{screen:?}");
        }
        // nonsense reads as 100 %
        assert_eq!(auto_percent((0.0, 900.0)), 100);
        assert_eq!(auto_percent((f32::NAN, 900.0)), 100);
    }

    /// AC-SCALE-3: a manual choice overrides Auto on every screen; Auto with no screen known
    /// yet uses the last screen's percent.
    #[test]
    fn ac_scale_3_manual_overrides_auto() {
        let big = Some((2560.0, 1440.0));
        assert_eq!(InterfaceSize::Percent(110).percent(big, 100), 110);
        assert_eq!(InterfaceSize::Percent(90).percent(None, 150), 90);
        assert_eq!(InterfaceSize::Auto.percent(big, 100), 150);
        assert_eq!(InterfaceSize::Auto.percent(None, 120), 120);
        assert_eq!(
            InterfaceSize::Auto.percent(None, 0),
            AUTO_MIN,
            "junk clamps"
        );
    }

    /// The monitor size iced reports is divided by the app's own factor too: put it back.
    #[test]
    fn ac_scale_2_reported_monitor_size_is_put_back_into_os_logical_px() {
        // 1920 × 1080 at 100 % while the app runs at 120 %: iced says 1600 × 900
        let screen = os_logical((1600.0, 900.0), 120);
        assert!((screen.0 - 1920.0).abs() < 0.01 && (screen.1 - 1080.0).abs() < 0.01);
        assert_eq!(auto_percent(screen), 120, "stable: no feedback loop");
    }

    #[test]
    fn interface_size_reads_and_writes_as_toml() {
        #[derive(Serialize, Deserialize)]
        struct W {
            s: InterfaceSize,
        }
        let read = |t: &str| toml::from_str::<W>(t).unwrap().s;
        assert_eq!(read("s = \"auto\""), InterfaceSize::Auto);
        assert_eq!(read("s = 125"), InterfaceSize::Percent(125));
        assert_eq!(
            read("s = 120"),
            InterfaceSize::Percent(125),
            "snaps to a choice"
        );
        assert_eq!(read("s = \"big\""), InterfaceSize::Auto);
        assert_eq!(read("s = -3"), InterfaceSize::Auto);
        let out = toml::to_string(&W {
            s: InterfaceSize::Percent(110),
        })
        .unwrap();
        assert_eq!(out.trim(), "s = 110");
        let out = toml::to_string(&W {
            s: InterfaceSize::Auto,
        })
        .unwrap();
        assert_eq!(out.trim(), "s = \"auto\"");
    }
}
