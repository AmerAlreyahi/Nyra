// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::settings::Library;

#[test]
fn ac_so_1_a_first_choice_goes_the_way_people_expect() {
    for (key, desc) in [
        (SortKey::Taken, true),
        (SortKey::Modified, true),
        (SortKey::Size, true),
        (SortKey::Quality, true),
        (SortKey::Name, false),
        (SortKey::Type, false),
        (SortKey::Folder, false),
    ] {
        assert_eq!(Sort::default().chosen(key).desc, desc, "{key:?}");
    }
    let turned = Sort {
        key: SortKey::Size,
        desc: false,
    };
    assert_eq!(turned.chosen(SortKey::Size), turned, "its way is kept");
}

#[test]
fn ac_so_1_each_page_offers_what_it_can_sort_by() {
    assert!(!SortPage::Timeline.keys().contains(&SortKey::Length));
    assert!(SortPage::Videos.keys().contains(&SortKey::Length));
    assert!(!SortPage::Folders.keys().contains(&SortKey::Folder));
}

#[test]
fn ac_so_6_the_settings_keep_each_pages_sort_and_read_junk_as_the_default() {
    let kept = Library {
        timeline_sort: Sort {
            key: SortKey::Name,
            desc: true,
        },
        ..Library::default()
    };
    let text = toml::to_string(&kept).unwrap();
    assert_eq!(toml::from_str::<Library>(&text).unwrap(), kept);
    for junk in [
        "timeline_sort = 3",
        "timeline_sort = { by = \"smell\", desc = 7 }",
        "",
    ] {
        let read: Library = toml::from_str(junk).unwrap();
        assert_eq!(read.timeline_sort, Sort::default(), "{junk}");
    }
    let half: Library = toml::from_str("videos_sort = { by = \"size\" }").unwrap();
    assert_eq!(half.videos_sort, Sort::by(SortKey::Size));
}
