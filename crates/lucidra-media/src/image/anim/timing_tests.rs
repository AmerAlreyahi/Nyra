// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_an_1_delay_normalization_clamps_under_20ms_to_100ms() {
    assert_eq!(normalize_delay(Duration::ZERO), Duration::from_millis(100));
    assert_eq!(
        normalize_delay(Duration::from_millis(1)),
        Duration::from_millis(100)
    );
    assert_eq!(
        normalize_delay(Duration::from_millis(10)),
        Duration::from_millis(100)
    );
    assert_eq!(
        normalize_delay(Duration::from_millis(19)),
        Duration::from_millis(100)
    );
    assert_eq!(
        normalize_delay(Duration::from_millis(20)),
        Duration::from_millis(20)
    );
    assert_eq!(
        normalize_delay(Duration::from_millis(50)),
        Duration::from_millis(50)
    );
    assert_eq!(
        normalize_delay(Duration::from_millis(250)),
        Duration::from_millis(250)
    );
}

#[test]
fn ac_an_4_zero_and_degenerate_image_delays_become_100ms() {
    assert_eq!(
        from_image_delay(image::Delay::from_saturating_duration(Duration::ZERO)),
        Duration::from_millis(100)
    );
    assert_eq!(
        from_image_delay(image::Delay::from_saturating_duration(
            Duration::from_millis(10)
        )),
        Duration::from_millis(100)
    );
    assert_eq!(
        from_image_delay(image::Delay::from_saturating_duration(
            Duration::from_millis(40)
        )),
        Duration::from_millis(40)
    );
    assert_eq!(
        from_image_delay(image::Delay::from_saturating_duration(
            Duration::from_millis(33) + Duration::from_nanos(333_333)
        )),
        Duration::from_millis(33) + Duration::from_nanos(333_333)
    );
}
