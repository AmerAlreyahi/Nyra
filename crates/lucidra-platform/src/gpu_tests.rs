// SPDX-License-Identifier: GPL-3.0-or-later
use super::backend;
use std::ffi::OsStr;

#[test]
fn windows_picks_one_api_the_user_can_override() {
    assert_eq!(backend(None, true), Some("dx12"));
    assert_eq!(backend(Some(OsStr::new("vulkan")), true), None);
    assert_eq!(backend(None, false), None);
}
