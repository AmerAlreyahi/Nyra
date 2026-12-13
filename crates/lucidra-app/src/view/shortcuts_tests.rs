// SPDX-License-Identifier: GPL-3.0-or-later
/// AC-UXF-3 (review): the sheet lists every Viewer key: Space / Shift+Space, F11 and the
/// mouse's Back / Forward.
#[test]
fn ac_uxf_3_the_sheet_lists_the_new_viewer_keys() {
    let rows = super::viewer_rows(false, crate::i18n::s());
    let keys = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.to_vec());
    let s = crate::i18n::s();
    assert_eq!(keys(s.k_v_space), Some(vec!["Space", "Shift Space"]));
    assert_eq!(keys(s.k_v_mouse), Some(vec!["Mouse 4", "Mouse 5"]));
    assert_eq!(keys(s.k_v_fullscreen), Some(vec!["F", "F11"]));
}
