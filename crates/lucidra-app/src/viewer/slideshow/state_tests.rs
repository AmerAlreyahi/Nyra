// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn review_ss_5_shuffle_seed_has_entropy() {
    let mut a = Slideshow::default();
    let mut b = Slideshow::default();
    // Two fresh slideshows starting at the same synthetic Instant must not share a seed.
    let s1 = a.next_seed();
    let s2 = b.next_seed();
    assert_ne!(
        s1, s2,
        "fresh slideshows must get independent OS-seeded entropy"
    );
    assert_ne!(a.next_seed(), s1, "repeated calls must advance entropy");
}

#[test]
fn review_ss_7_slideshow_helpers_cover_neighbours_keys_and_visibility() {
    use crate::viewer::Key;
    use crate::viewer::slideshow::Msg as SsMsg;

    let files: Vec<PathBuf> = (0..5)
        .map(|i| PathBuf::from(format!("/p/{i}.jpg")))
        .collect();
    let mut ss = Slideshow {
        active: true,
        order: Order::new(5, 0, false, 1),
        pending: Some(files[3].clone()),
        ..Slideshow::default()
    };
    let n = ss.neighbours(&files, 2);
    assert_eq!(n[0], (files[3].clone(), 0), "pending gets priority 0");
    assert!(n.iter().any(|(p, prio)| *p == files[1] && *prio == 1));
    assert!(n.iter().any(|(p, prio)| *p == files[4] && *prio == 1));

    assert_eq!(Slideshow::map_key(Key::Slideshow, false), Some(SsMsg::Stop));
    assert_eq!(
        Slideshow::map_key(Key::NextPhoto, false),
        Some(SsMsg::PauseToggle)
    );
    assert_eq!(Slideshow::map_key(Key::Left, false), Some(SsMsg::Previous));
    assert_eq!(Slideshow::map_key(Key::Left, true), Some(SsMsg::Next));
    assert_eq!(Slideshow::map_key(Key::ZoomIn, false), None);

    assert!(!ss.allows_info());
    ss.controls = false;
    assert!(!ss.controls_visible(true, false));
    ss.controls = true;
    assert!(ss.controls_visible(false, true));
    assert!(ss.may_hide(true, false, false));
    ss.interval_menu = true;
    assert!(!ss.may_hide(true, false, false));
}
