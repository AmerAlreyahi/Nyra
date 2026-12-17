// SPDX-License-Identifier: GPL-3.0-or-later
use super::from_data;

/// AC-SAVER-2 (Windows seam): the notification's DWORD is the saver; short data is ignored.
#[test]
fn ac_saver_2_notification_dword_is_the_saver() {
    assert_eq!(from_data(&0u32.to_ne_bytes()), Some(false));
    assert_eq!(from_data(&1u32.to_ne_bytes()), Some(true));
    assert_eq!(from_data(&[1]), None);
    assert_eq!(from_data(&[]), None);
}
