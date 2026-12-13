// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const BAR: Geometry = Geometry {
    end_inset: 8.0,
    button: (40.0, 32.0),
    gap: 2.0,
    bar: 48.0,
    rim: 1.0,
};

#[test]
fn the_maximise_button_is_next_to_close_at_the_end_side() {
    // 1280 wide at 100 %: close 1231..1271, maximise 1189..1229, both 9..41 tall
    assert_eq!(
        BAR.maximise_rect(1280.0, 1.0, false, false),
        [1189.0, 9.0, 1229.0, 41.0]
    );
    // maximised: no rim
    assert_eq!(
        BAR.maximise_rect(1280.0, 1.0, false, true),
        [1190.0, 8.0, 1230.0, 40.0]
    );
    // RTL: mirrored to the left
    assert_eq!(
        BAR.maximise_rect(1280.0, 1.0, true, false),
        [51.0, 9.0, 91.0, 41.0]
    );
    // 150 %: the same logical place in physical px
    assert_eq!(
        BAR.maximise_rect(1920.0, 1.5, false, false),
        [1783.5, 13.5, 1843.5, 61.5]
    );
}
