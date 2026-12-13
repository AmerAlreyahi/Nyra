// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn ac_video_6_the_readout_shows_the_speed() {
    assert_eq!(super::speed_label(1.0), "1×");
    assert_eq!(super::speed_label(1.25), "1.25×");
    assert_eq!(super::speed_label(0.5), "0.5×");
    assert_eq!(super::speed_label(4.0), "4×");
}
