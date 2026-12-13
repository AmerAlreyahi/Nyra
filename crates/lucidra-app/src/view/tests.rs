// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Instant;

use lucidra_core::settings::Settings;

use super::*;

/// AC-ML-5 HERO (review): the first frame after a viewer, player or stage opens already draws
/// it (fully opaque, a little smaller), never an empty window.
#[test]
fn ac_ml_5_the_first_frame_after_opening_draws_the_page() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let mut s = State::new(Settings::default());
    s.fades.hero = lucidra_kit::fade::Fader::new(lucidra_kit::motion::HERO, false, t0);
    let _ = s.fades.hero.set(true, t0);
    let (alpha, shift) = hero_look(&s);
    assert!(s.fades.hero.moving(), "it is growing");
    assert_eq!(alpha, 1.0, "drawn at once");
    assert!(
        shift.scale < 1.0 && shift.scale > 0.0,
        "a little smaller: {}",
        shift.scale
    );
    assert!(
        crate::fades::layer(alpha, shift, || -> Element<'_, Message> {
            Space::new().into()
        })
        .is_some(),
        "a layer, not an empty slot"
    );
}
