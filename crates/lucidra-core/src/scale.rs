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
#[path = "scale_tests.rs"]
mod tests;
