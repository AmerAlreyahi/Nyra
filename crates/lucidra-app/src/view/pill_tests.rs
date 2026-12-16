// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-2: the length pill by the tile's room.
use super::pill::Pill;

/// A portrait phone video at Medium (about 94 x 168) and a Months cell (72 x 72) keep the pill;
/// a tile too short or a sliver does not (the Tiny level is left out by the caller).
#[test]
fn ac_tz_2_the_pill_fits_narrow_tiles_by_its_own_width() {
    assert_eq!(Pill::fit(94.5, 168.0, 4), Pill::Full, "portrait at Medium");
    assert_eq!(Pill::fit(94.5, 168.0, 5), Pill::Full, "10:42 at Medium");
    assert_eq!(Pill::fit(72.0, 72.0, 4), Pill::Compact, "a Months cell");
    assert_eq!(
        Pill::fit(300.0, 168.0, 7),
        Pill::Full,
        "1:02:03 on a wide tile"
    );
    assert_eq!(Pill::fit(90.0, 40.0, 4), Pill::None, "too short for it");
    assert_eq!(Pill::fit(40.0, 168.0, 4), Pill::None, "a sliver");
    assert!(Pill::Compact.margin() < Pill::Full.margin());
}
