// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_library::db::Root;
use lucidra_library::{Dir, Item};
use std::ffi::OsString;

/// A catalog of `n` photos (a few videos), one per hour back from day 20000.
pub(crate) fn catalog(n: usize) -> Catalog {
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    for i in 0..n {
        let kind = if i % 10 == 3 {
            Kind::Video
        } else {
            Kind::Image
        };
        cat.items.push(Item {
            id: {
                let mut id = [0u8; 32];
                id[..8].copy_from_slice(&(i as u64).to_le_bytes());
                id
            },
            kind,
            dir: 0,
            name: OsString::from(format!("IMG_{i:05}.jpg")).into_boxed_os_str(),
            size: 1000,
            width: [4000, 3000, 1920][i % 3],
            height: [3000, 4000, 1080][i % 3],
            date: 20_000 * 86_400 - i as i64 * 3600,
            modified: 20_000 * 86_400 - i as i64 * 3600,
            duration_ms: if kind == Kind::Video { 42_000 } else { 0 },
            favorite: false,
            file: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.timeline.push(i as u32);
    }
    cat
}

#[test]
fn ac_lib_10_days_make_sections_and_the_filter_reorders() {
    let mut l = Library::default();
    l.show(catalog(100));
    assert_eq!(l.order.len(), 100);
    // one per hour: 24 a day, the first day starts at midnight
    assert_eq!(l.sections[0].len, 1);
    assert_eq!(l.sections[1].len, 24);
    assert_eq!(l.days[0] - l.days[1], 1);
    let mut s = settings::Library::default();
    let _ = l.update(Msg::Filter(Filter::Videos), &mut s);
    assert_eq!(l.order.len(), 10);
    assert!(l.order.iter().all(|&i| i % 10 == 3));
}

#[test]
fn ac_lib_12_a_photo_opens_with_its_neighbours_a_video_alone() {
    let mut l = Library::default();
    l.show(catalog(2000));
    let Some(Open::Photos(paths, at)) = l.open(1500, From::Timeline) else {
        panic!("photos")
    };
    assert_eq!(paths[at], PathBuf::from("/pics/IMG_01500.jpg"));
    assert!(paths.len() <= 2 * VIEWER_SPAN + 1);
    assert!(
        paths
            .iter()
            .all(|p| !p.to_string_lossy().ends_with("3.jpg")),
        "photos only"
    );
    assert_eq!(
        l.open(3, From::Timeline),
        Some(Open::Video(PathBuf::from("/pics/IMG_00003.jpg")))
    );
}

/// A catalog with folders `names` under one root (each with one photo), in this order.
fn folders(names: &[&str]) -> Catalog {
    let mut cat = catalog(0);
    for (k, n) in names.iter().enumerate() {
        let d = cat.dirs.len() as u32;
        cat.dirs.push(Dir {
            root: 0,
            parent: Some(0),
            name: OsString::from(n),
            children: Vec::new(),
            items: vec![k as u32],
            total: 1,
            bytes: 0,
        });
        cat.dirs[0].children.push(d);
        cat.items.push(Item {
            id: [n
                .bytes()
                .fold(7u8, |h, b| h.wrapping_mul(31).wrapping_add(b)); 32],
            kind: Kind::Image,
            dir: d,
            name: OsString::from(format!("{n}.jpg")).into_boxed_os_str(),
            size: 1,
            width: 4,
            height: 3,
            date: 0,
            modified: 0,
            duration_ms: 0,
            favorite: false,
            file: 0,
        });
    }
    cat
}

/// Review (low): a folder's open / close motion is forgotten once it has finished.
#[test]
fn ac_ml_7_a_finished_tree_motion_is_pruned() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut l = Library::default();
    l.show(folders(&["Amman", "Wadi Rum"]));
    let mut s = settings::Library::default();
    let _ = l.update(Msg::Toggle(1), &mut s);
    let now = Instant::now();
    assert_eq!(l.tree_x.len(), 1);
    l.prune_tree(now);
    assert_eq!(l.tree_x.len(), 1, "still opening");
    l.prune_tree(now + std::time::Duration::from_secs(3));
    assert!(l.tree_x.is_empty());
}

#[test]
fn review_the_chosen_and_open_folders_follow_their_paths_across_catalogs() {
    let mut l = Library::default();
    l.show(folders(&["Amman", "Wadi Rum"]));
    let mut s = settings::Library::default();
    let _ = l.update(Msg::Select(2), &mut s); // Wadi Rum
    let _ = l.update(Msg::Toggle(1), &mut s); // Amman open
    let wadi_photo = l.catalog.as_ref().unwrap().items[1].id;
    // indexing found "Aqaba" first: every folder after it moved one place
    l.show(folders(&["Aqaba", "Amman", "Wadi Rum"]));
    let cat = l.catalog.clone().unwrap();
    let name = |d: u32| cat.dirs[d as usize].name.to_string_lossy().into_owned();
    assert_eq!(l.folder.map(name).as_deref(), Some("Wadi Rum"));
    assert!(l.open_dirs.iter().any(|&d| name(d) == "Amman"));
    assert!(l.open_dirs.iter().all(|&d| name(d) != "Aqaba"));
    // a click on a tile of the old catalog opens that photo, not the one now at its index
    let fx = l.update(Msg::Open(1, wadi_photo, From::Folder), &mut s).1;
    assert_eq!(
        fx.open,
        Some(Open::Photos(
            vec![PathBuf::from("/pics/Wadi Rum/Wadi Rum.jpg")],
            0
        ))
    );
}

#[test]
fn ac_uxf_4_the_grid_scrolls_to_the_photo_the_viewer_showed() {
    let mut l = Library::default();
    l.show(catalog(5000));
    l.scroll.insert(Which::Timeline, (0.0, 900.0, 1200.0));
    let grid = l.layout(Which::Timeline, 1200.0, GridLayout::Justified);
    let cat = l.catalog.clone().unwrap();
    let far = l.order[4000];
    let y = l
        .reveal(Which::Timeline, &cat.path(far).unwrap(), 900.0)
        .expect("a photo far below is brought into view");
    assert!(y > 0.0 && y < grid.height, "{y} of {}", grid.height);
    // the photo's row is on screen at that offset
    let shown = grid.items_in(y, y + 900.0);
    assert!(shown.contains(&4000), "{shown:?}");
    // already on screen: nothing to do; a path that is not in the grid: nothing either
    let near = l.order[1];
    assert_eq!(
        l.reveal(Which::Timeline, &cat.path(near).unwrap(), 900.0),
        None
    );
    assert_eq!(
        l.reveal(Which::Timeline, std::path::Path::new("/no/such.jpg"), 900.0),
        None
    );
}

/// AC-UXF-4 (break B8): a grid never scrolled (no viewport on record) still reveals a far
/// photo, by the window's height; a layout from before a reload or a resize is not trusted.
#[test]
fn ac_uxf_4_reveal_works_on_an_unscrolled_grid_and_trusts_only_a_fresh_layout() {
    let mut l = Library::default();
    l.show(catalog(5000));
    let _ = l.layout(Which::Timeline, 1200.0, GridLayout::Justified);
    let cat = l.catalog.clone().unwrap();
    let far = cat.path(l.order[4000]).unwrap();
    assert!(!l.scroll.contains_key(&Which::Timeline));
    assert!(
        l.reveal(Which::Timeline, &far, 900.0).is_some(),
        "no scroll on record: the window's height stands in"
    );
    // laid out at another width than the grid on screen was: its rows are not these rows
    l.scroll.insert(Which::Timeline, (0.0, 900.0, 800.0));
    assert_eq!(
        l.reveal(Which::Timeline, &far, 900.0),
        None,
        "a stale width"
    );
    // a catalog that came in since: the old layout is gone from trust
    l.scroll.remove(&Which::Timeline);
    l.show(catalog(5000));
    assert_eq!(
        l.reveal(Which::Timeline, &far, 900.0),
        None,
        "a stale catalog"
    );
}

#[test]
fn review_tiles_on_screen_are_never_evicted_by_the_prefetch() {
    let mut l = Library::default();
    l.show(catalog(5000));
    // a budget for ~10 thumbnails: far less than a screen and its neighbours
    l.thumbs = Thumbs::new(10 * 320 * 320 * 4);
    let dir = std::env::temp_dir().join(format!("lucidra-app-pin-{}", std::process::id()));
    l.cache = Some(dir.clone());
    let (to, _from) = mpsc::unbounded();
    l.to_app = Some(to);
    l.scroll.insert(Which::Timeline, (0.0, 1440.0, 2560.0));
    l.want(Some(Which::Timeline), GridLayout::Justified, 2560.0);
    let grid = l.layout(Which::Timeline, 2560.0, GridLayout::Justified);
    let cat = l.catalog.clone().unwrap();
    let on_screen: Vec<Id> = l.order[grid.items_in(0.0, 1440.0)]
        .iter()
        .map(|&i| cat.items[i as usize].id)
        .collect();
    let asked: Vec<Id> = l.order[grid.items_in(0.0, 2880.0)]
        .iter()
        .map(|&i| cat.items[i as usize].id)
        .collect();
    assert!(on_screen.len() > 10);
    // the screen's thumbnails arrive first, then the prefetch's
    for id in &asked {
        let px = Rgba {
            width: 320,
            height: 320,
            pixels: vec![0; 320 * 320 * 4],
        };
        l.thumb(*id, Some(Arc::new(px)), true, 0, u64::MAX);
    }
    let gone = on_screen
        .iter()
        .filter(|id| l.thumbs.peek(id).is_none())
        .count();
    assert_eq!(
        gone, 0,
        "{gone} tiles on screen were evicted and stay blank"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ac_lib_6_only_what_is_on_screen_and_ahead_is_asked_and_stale_is_cancelled() {
    let mut l = Library::default();
    l.show(catalog(5000));
    let dir = std::env::temp_dir().join(format!("lucidra-app-thumbs-{}", std::process::id()));
    l.cache = Some(dir.clone());
    let (to, _from) = mpsc::unbounded();
    l.to_app = Some(to);
    l.scroll.insert(Which::Timeline, (0.0, 900.0, 1200.0));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    let first: HashSet<Id> = l.pending.keys().copied().collect();
    assert!(
        !first.is_empty() && first.len() < 200,
        "{} asked",
        first.len()
    );
    // far down: the first screen's requests are cancelled, new ones asked
    let tickets: Vec<Ticket> = l.pending.values().map(|p| p.0.clone()).collect();
    l.scroll.insert(Which::Timeline, (200_000.0, 900.0, 1200.0));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    assert!(l.pending.keys().all(|id| !first.contains(id)));
    assert!(tickets.iter().all(Ticket::cancelled));
    // leaving the page cancels everything
    l.want(None, GridLayout::Justified, 1200.0);
    assert!(l.pending.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// AC-TZ-6: at every zoom level only the thumbnails on screen and one screen around them are
/// asked (the cached 320 px ones, nothing else is decoded), and the Years level asks a few
/// covers per year, not the library.
#[test]
fn ac_tz_6_every_level_asks_only_what_is_on_screen_and_the_year_cards_only_covers() {
    use lucidra_core::settings::GridLayout;
    use lucidra_core::zoom::Zoom;
    let mut cat = catalog(6000);
    for (i, it) in cat.items.iter_mut().enumerate() {
        it.date = (20_000 - 2 * i as i64) * 86_400 + 3600;
    }
    for zoom in Zoom::ALL {
        let mut l = Library::default();
        l.show(cat.clone());
        let dir =
            std::env::temp_dir().join(format!("lucidra-app-tz6-{}-{zoom:?}", std::process::id()));
        l.cache = Some(dir.clone());
        let (to, _from) = mpsc::unbounded();
        l.to_app = Some(to);
        let shape = Shape {
            mode: GridLayout::Justified,
            zoom,
        };
        let grid = l.layout(Which::Timeline, 958.0, shape);
        let (y, h) = (grid.height / 3.0, 700.0);
        l.scroll.insert(Which::Timeline, (y, h, 958.0));
        l.want(Some(Which::Timeline), shape, 958.0);
        let ahead = grid.items_in((y - h).max(0.0), y + 2.0 * h);
        let ord = l.ordered(Which::Timeline, shape.grouping());
        let allowed: HashSet<Id> = ord.order[ahead.clone()]
            .iter()
            .map(|&i| l.catalog.as_ref().unwrap().items[i as usize].id)
            .collect();
        let asked: HashSet<Id> = l.pending.keys().copied().collect();
        assert!(!asked.is_empty(), "{zoom:?}: nothing asked");
        assert!(asked.is_subset(&allowed), "{zoom:?}: asked past the screen");
        assert!(asked.len() < 1500, "{zoom:?}: {} asked", asked.len());
        if zoom == Zoom::Years {
            assert!(
                ord.order.len() <= crate::zoom::shape::COVERS * ord.sections.len()
                    && ord.order.len() < 300,
                "covers only: {}",
                ord.order.len()
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Bug (breaker, 6e63eaf): a tiny window's viewport (0 or 1 px high, 0 to 120 wide), then a
/// window the grid fits in: iced reports no new viewport, and every tile's thumbnail must
/// still be asked (none was: the visible range of a 0-high viewport is empty).
#[test]
fn bug_a_grid_that_fits_after_a_tiny_window_asks_every_thumbnail() {
    for tiny in [(0.0, 0.0, 0.0), (0.0, 1.0, 1.0), (900.0, 1.0, 120.0)] {
        for which in [Which::Timeline, Which::Folder(0)] {
            let mut l = Library::default();
            let mut cat = catalog(12);
            cat.dirs[0].items = (0..12).collect();
            l.show(cat);
            let dir =
                std::env::temp_dir().join(format!("lucidra-app-resized-{}", std::process::id()));
            l.cache = Some(dir.clone());
            let (to, _from) = mpsc::unbounded();
            l.to_app = Some(to);
            l.scroll.insert(which, tiny);
            l.resized(iced::Size::new(1458.0, 1000.0));
            let mode = match which {
                Which::Timeline
                | Which::Videos
                | Which::Search
                | Which::Favorites
                | Which::Category => GridLayout::Justified,
                Which::Folder(_) => GridLayout::Square,
            };
            l.want(Some(which), mode, 1458.0);
            // (the offset is kept: iced still holds it)
            assert_eq!(l.scroll[&which], (tiny.0, 1000.0, 1458.0));
            assert_eq!(l.pending.len(), 12, "{which:?} after {tiny:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The view's viewport: the area's height, the offset inside the content (none when it fits),
/// whatever was reported before; 0-high areas and no report at all.
#[test]
fn bug_the_drawn_viewport_is_the_area_and_an_offset_inside_the_content() {
    let mut l = Library::default();
    let t = Which::Timeline;
    assert_eq!(l.viewport(t, 3000.0, 800.0), (0.0, 800.0));
    l.scroll.insert(t, (900.0, 1.0, 120.0));
    // fits: no offset, whatever iced last said
    assert_eq!(l.viewport(t, 700.0, 800.0), (0.0, 800.0));
    // overflows: the offset, at most the content's end
    assert_eq!(l.viewport(t, 3000.0, 800.0), (900.0, 800.0));
    assert_eq!(l.viewport(t, 1200.0, 800.0), (400.0, 800.0));
    // a 0-high (or negative: a layout squeezed out) area
    assert_eq!(l.viewport(t, 1200.0, 0.0), (900.0, 0.0));
    assert_eq!(l.viewport(t, 1200.0, -5.0), (900.0, 0.0));
    assert_eq!(l.viewport(t, 0.0, 0.0), (0.0, 0.0));
}

fn found(kind: lucidra_core::folders::Standard, path: &str) -> lucidra_core::folders::Found {
    lucidra_core::folders::Found {
        kind,
        path: PathBuf::from(path),
        shown: path.into(),
        ticked: true,
    }
}

/// Break B9 / B7: a found folder that holds a library folder is not offered either (adding
/// it is refused as nested), and one outside home starts unticked.
#[test]
fn breaker_b9_a_folder_holding_a_library_folder_is_not_offered_and_outside_home_is_unticked() {
    use lucidra_core::folders::Standard;
    let mut l = Library::default();
    let mut set = settings::Library::default();
    l.show(catalog(10));
    let root = l.catalog.as_ref().unwrap().roots[0].path.clone();
    let parent = root.parent().unwrap().to_path_buf();
    let mut away = found(Standard::Videos, "/mnt/disk/Videos");
    away.ticked = false;
    let _ = l.update(
        Msg::In(Inbox::Found(vec![
            found(Standard::Pictures, &parent.to_string_lossy()),
            away,
            found(Standard::Music, "/home/a/Music"),
        ])),
        &mut set,
    );
    assert_eq!(
        l.offered(None),
        [
            PathBuf::from("/mnt/disk/Videos"),
            PathBuf::from("/home/a/Music")
        ]
    );
    let _ = l.update(Msg::AddFound(None), &mut set);
    assert_eq!(
        *l.sent.borrow(),
        [Cmd::AddRoot("/home/a/Music".into())],
        "the folder outside home was never ticked"
    );
}

#[test]
fn ac_mf_2_found_folders_are_offered_never_added_until_the_user_adds_the_ticked_ones() {
    use lucidra_core::folders::Standard;
    let mut l = Library::default();
    let mut set = settings::Library::default();
    l.show(catalog(10));
    let _ = l.update(
        Msg::In(Inbox::Found(vec![
            found(Standard::Pictures, "/pics/inside"),
            found(Standard::Videos, "/home/a/Videos"),
            found(Standard::Music, "/home/a/Music"),
        ])),
        &mut set,
    );
    // nothing sent on its own (no scan before the user's click)
    assert!(l.sent.borrow().is_empty());
    // a folder inside a library folder is indexed already: not offered
    assert_eq!(
        l.offered(None),
        [
            PathBuf::from("/home/a/Videos"),
            PathBuf::from("/home/a/Music")
        ]
    );
    assert_eq!(
        l.offered(Some(Standard::Music)),
        [PathBuf::from("/home/a/Music")]
    );
    // unticked: left out of "Add these folders"
    let _ = l.update(Msg::FoundToggle("/home/a/Music".into()), &mut set);
    let _ = l.update(Msg::AddFound(None), &mut set);
    assert_eq!(
        *l.sent.borrow(),
        [Cmd::AddRoot("/home/a/Videos".into())],
        "only the ticked one"
    );
    // the added one is offered no more; ticking again adds the rest
    assert_eq!(l.offered(None), [PathBuf::from("/home/a/Music")]);
    let _ = l.update(Msg::FoundToggle("/home/a/Music".into()), &mut set);
    let _ = l.update(Msg::AddFound(Some(Standard::Music)), &mut set);
    assert_eq!(l.sent.borrow().len(), 2);
    assert!(l.offered(None).is_empty());
}

#[test]
fn ac_vm_1_the_videos_page_lists_the_library_videos_newest_first_by_day() {
    let mut l = Library::default();
    l.show(catalog(100));
    assert_eq!(l.videos.order.len(), 10);
    let cat = l.catalog.clone().unwrap();
    assert!(
        l.videos
            .order
            .iter()
            .all(|&i| cat.items[i as usize].kind == Kind::Video)
    );
    assert!(
        l.videos
            .order
            .windows(2)
            .all(|w| cat.items[w[0] as usize].date >= cat.items[w[1] as usize].date)
    );
    let total: u32 = l.videos.sections.iter().map(|s| s.len).sum();
    assert_eq!(total, 10);
    assert_eq!(l.items_of(Which::Videos), &l.videos.order[..]);
    // the Timeline's chips do not change it
    let mut set = settings::Library::default();
    let _ = l.update(Msg::Filter(Filter::Photos), &mut set);
    assert_eq!(l.videos.order.len(), 10);
    let grid = l.layout(Which::Videos, 1200.0, GridLayout::Justified);
    assert_eq!(grid.widths.len(), 10);
}

#[test]
fn ac_vm_5_a_song_plays_from_itself_on_in_list_order_found_again_after_a_reload() {
    let mut cat = catalog(4);
    for i in 0..4 {
        cat.items[i].kind = Kind::Audio;
        cat.songs.push(lucidra_library::catalog::Song {
            item: i as u32,
            title: Some(format!("Song {i}").into()),
            ..Default::default()
        });
    }
    let id2 = cat.items[2].id;
    let mut l = Library::default();
    l.show(cat);
    let mut set = settings::Library::default();
    let (_, fx) = l.update(Msg::PlaySong(2, id2), &mut set);
    assert_eq!(
        fx.open,
        Some(Open::Music(vec![
            PathBuf::from("/pics/IMG_00002.jpg"),
            PathBuf::from("/pics/IMG_00003.jpg")
        ]))
    );
    // the list moved under the click (a reload): the song is found by its id
    let (_, fx) = l.update(Msg::PlaySong(0, id2), &mut set);
    assert!(matches!(fx.open, Some(Open::Music(ref p)) if p.len() == 2));
}

use std::time::Duration;

fn one_px() -> Option<Arc<Rgba>> {
    Some(Arc::new(Rgba {
        width: 4,
        height: 4,
        pixels: vec![200; 4 * 4 * 4],
    }))
}

/// AC-MR-6: a thumbnail that arrives (made just now: written to the cache, or an EXIF
/// preview) fades in over `THUMB_IN` (120 ms, `Soft`, opacity only); one read back from the
/// disk cache, a final one after its preview, and a tile scrolled back to appear at once; the
/// clock is wanted only while one fades; reduced motion and the CPU renderer: at once.
#[test]
fn ac_mr_6_new_thumbnails_fade_in_cached_ones_do_not() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut l = Library::default();
    l.show(catalog(10));
    let cat = l.catalog.clone().unwrap();
    let id = |i: usize| cat.items[i].id;
    assert!(!l.fading() && l.thumb_alpha(&id(0)) == 1.0);
    // made now (wrote > 0): fades; read from the cache (wrote 0): not
    l.thumb(id(0), one_px(), true, 900, u64::MAX);
    l.thumb(id(1), one_px(), true, 0, u64::MAX);
    assert!(l.fading());
    assert!(l.thumb_alpha(&id(0)) < 0.05, "starts clear");
    assert_eq!(l.thumb_alpha(&id(1)), 1.0, "already cached: at once");
    let t0 = Instant::now();
    l.tick(t0 + Duration::from_millis(60));
    let mid = l.thumb_alpha(&id(0));
    assert!(mid > 0.2 && mid < 1.0, "{mid}");
    l.tick(t0 + Duration::from_millis(170));
    assert!(
        !l.fading() && l.thumb_alpha(&id(0)) == 1.0,
        "settled: the clock stops"
    );
    // scrolling back to a tile already in memory: no fade (it is not new)
    l.thumb(id(0), one_px(), true, 900, u64::MAX);
    assert!(!l.fading());
    // a preview fades in, its final picture then replaces it without starting over
    l.thumb(id(2), one_px(), false, 0, u64::MAX);
    assert!(l.fading());
    l.thumb(id(2), one_px(), true, 900, u64::MAX);
    assert_eq!(l.fresh.len(), 1);
    // no picture (a video without a frame): nothing to fade
    l.tick(Instant::now() + Duration::from_secs(1));
    l.thumb(id(3), None, true, 0, u64::MAX);
    assert!(!l.fading());
    // reduced motion, then the CPU renderer: at once
    lucidra_kit::motion::set_reduced(true);
    l.thumb(id(4), one_px(), true, 900, u64::MAX);
    assert!(!l.fading());
    lucidra_kit::motion::set_reduced(false);
    lucidra_kit::fade::set_cpu(true);
    l.thumb(id(5), one_px(), true, 900, u64::MAX);
    assert!(!l.fading());
}
