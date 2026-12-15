// SPDX-License-Identifier: GPL-3.0-or-later
/// AC-UXF-3 (review): the sheet lists every Viewer key: Space / Shift+Space, F11 and the
/// mouse's Back / Forward.
#[test]
fn ac_uxf_3_the_sheet_lists_the_new_viewer_keys() {
    let rows = super::rows(super::Group::Viewer, false, crate::i18n::s());
    let keys = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.to_vec());
    let s = crate::i18n::s();
    assert_eq!(keys(s.k_v_space), Some(vec!["Space", "Shift Space"]));
    assert_eq!(keys(s.k_v_mouse), Some(vec!["Mouse 4", "Mouse 5"]));
    assert_eq!(keys(s.k_v_fullscreen), Some(vec!["F", "F11"]));
}

#[test]
fn review_an_14_shortcuts_sheet_says_shift_space_is_previous_photo() {
    let en = &crate::i18n::LANGUAGES[0].strings;
    let ar = &crate::i18n::LANGUAGES[1].strings;
    assert!(
        en.k_v_anim_prev.to_lowercase().contains("previous photo"),
        "EN label should state Shift Space is previous photo, got: {}",
        en.k_v_anim_prev
    );
    assert!(
        ar.k_v_anim_prev.contains("الصورة السابقة"),
        "AR label should state Shift Space is previous photo, got: {}",
        ar.k_v_anim_prev
    );
}

#[test]
fn review_an_15_shortcuts_sheet_lists_anim_rows() {
    let s = crate::i18n::s();
    let rows = super::rows(super::Group::Viewer, false, s);
    let keys = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.to_vec());
    assert_eq!(keys(s.k_v_anim_play), Some(vec!["Space"]));
    assert_eq!(keys(s.k_v_anim_prev), Some(vec!["Shift Space"]));
    assert_eq!(keys(s.k_v_anim_step), Some(vec![",", "."]));
}

#[test]
fn review2_an_12_shortcuts_sheet_separates_space_and_shift_space_rows() {
    let s = crate::i18n::s();
    let rows = super::rows(super::Group::Viewer, false, s);
    let keys = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.to_vec());
    assert_eq!(
        keys(s.k_v_anim_play),
        Some(vec!["Space"]),
        "play/pause row must have Space only in its key column"
    );
    assert_eq!(
        keys(s.k_v_anim_prev),
        Some(vec!["Shift Space"]),
        "Shift Space: previous photo must be its own row"
    );
}
