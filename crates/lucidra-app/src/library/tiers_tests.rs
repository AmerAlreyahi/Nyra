// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/thumb-tiers.md AC-TT-1..3, 5 in the app: which tier each tile asks for, how a sharper
//! picture replaces a smaller one, and what is kept in memory.
use super::tests::catalog;
use super::*;

fn pic(side: u32) -> Option<Arc<Rgba>> {
    Some(Arc::new(Rgba {
        width: side,
        height: side * 9 / 16,
        pixels: vec![90; (side * (side * 9 / 16) * 4) as usize],
    }))
}

/// A library of 3000 photos showing the Timeline's first screen at `scale`, requests out.
fn asking(scale: f32) -> Library {
    let mut l = Library::default();
    l.show(catalog(3000));
    l.cache = Some(std::env::temp_dir().join(format!("lucidra-tiers-app-{}", std::process::id())));
    let (to, _from) = mpsc::unbounded();
    l.to_app = Some(to);
    l.scale = scale;
    l.scroll.insert(Which::Timeline, (0.0, 900.0, 1200.0));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    l
}

/// The long side, in device px, the Timeline's tile for catalog item `id` has at `scale`.
fn device_px(l: &Library, id: &Id, scale: f32) -> f32 {
    let grid = l.layout(Which::Timeline, 1200.0, GridLayout::Justified);
    let cat = l.catalog.as_ref().unwrap();
    let at = l
        .ordered(Which::Timeline, Grouping::Day)
        .order
        .iter()
        .position(|&i| cat.items[i as usize].id == *id)
        .unwrap();
    let (_, _, w, h) = grid.place(at as u32).unwrap();
    w.max(h) * scale
}

/// AC-TT-1: a tile on screen asks for the smallest tier that covers it in device pixels.
#[test]
fn ac_tt_1_each_tile_on_screen_asks_the_smallest_tier_that_covers_it() {
    for scale in [1.0, 2.0, 3.0] {
        let l = asking(scale);
        assert!(!l.pending.is_empty());
        for (id, (_, tier)) in &l.pending {
            let px = device_px(&l, id, scale);
            let want = thumb::tier_for(px);
            // (what is only around the screen asks the base tier: AC-TT-3)
            assert!(
                *tier == want || *tier == thumb::SIDE,
                "scale {scale}: {px} px asked {tier}, wants {want}"
            );
        }
    }
    let tiers = |scale| -> HashSet<u32> { asking(scale).pending.values().map(|p| p.1).collect() };
    assert_eq!(
        tiers(1.0),
        HashSet::from([320]),
        "168 px rows: today's size"
    );
    assert!(tiers(2.0).contains(&640), "a 300 px tile on a 200 % screen");
    assert!(tiers(3.0).contains(&1280), "a 900 px tile at 300 %");
}

/// AC-TT-3: nothing sharper than the base is asked for what is off screen, and scrolling away
/// cancels the sharp requests with the others.
#[test]
fn ac_tt_3_sharper_tiers_only_for_what_is_on_screen_and_cancelled_on_scroll() {
    let mut l = asking(3.0);
    let sharp: Vec<_> = l.pending.values().filter(|p| p.1 > 320).cloned().collect();
    let on_screen = l
        .layout(Which::Timeline, 1200.0, GridLayout::Justified)
        .items_in(0.0, 900.0)
        .len();
    assert!(!sharp.is_empty() && sharp.len() <= on_screen);
    l.scroll.insert(Which::Timeline, (200_000.0, 900.0, 1200.0));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    assert!(sharp.iter().all(|(t, _)| t.cancelled()));
}

/// AC-TT-3 and AC-TT-2: a tile whose 320 picture shows asks the next tier up when it grows, and a
/// still-running smaller request is replaced by the sharper one.
#[test]
fn ac_tt_3_a_sharper_request_replaces_a_smaller_one_and_a_met_tier_is_not_asked_again() {
    let mut l = asking(2.0);
    let (id, (ticket, tier)) = l
        .pending
        .iter()
        .find(|(_, p)| p.1 == 640)
        .map(|(i, p)| (*i, p.clone()))
        .unwrap();
    assert_eq!(tier, 640);
    // the screen is now a sharper one: the same tile wants 1280 at once
    l.scale = 4.0;
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    let now = &l.pending[&id];
    assert!(ticket.cancelled(), "the smaller request is stopped");
    assert!(
        !now.0.cancelled() && now.1 == 1280,
        "and replaced by the sharper"
    );
    // it arrives: met, and (screen unchanged) not asked again
    l.sharp(id, 1280, pic(1280), 100, u64::MAX);
    assert!(!l.pending.contains_key(&id));
    assert!(matches!(
        l.thumbs.peek(&id),
        Some(Thumb::Picture { tier: 1280, .. })
    ));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    assert!(!l.pending.contains_key(&id));
}

/// AC-TT-2: a sharper picture takes the smaller one's place at once, with no fade and no empty
/// frame; a late smaller or preview picture never takes a sharper one's place.
#[test]
fn ac_tt_2_a_sharper_tier_swaps_in_without_a_flash_and_nothing_smaller_replaces_it() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut l = Library::default();
    l.show(catalog(10));
    let id = l.catalog.as_ref().unwrap().items[0].id;
    let tier = |l: &Library| match l.thumbs.peek(&id) {
        Some(Thumb::Picture { tier, w, .. }) => Some((*tier, *w)),
        _ => None,
    };
    l.thumb(id, pic(320), true, 0, u64::MAX);
    assert_eq!(tier(&l), Some((320, 320)));
    l.sharp(id, 1280, pic(1280), 5000, u64::MAX);
    assert_eq!(tier(&l), Some((1280, 1280)), "swapped");
    assert!(!l.fading(), "a swap is not a fade-in from empty");
    assert_eq!(l.thumb_alpha(&id), 1.0);
    // a late 320 (its request was replaced) and a preview do not take the place
    l.thumb(id, pic(320), true, 0, u64::MAX);
    l.thumb(id, pic(160), false, 0, u64::MAX);
    assert_eq!(tier(&l), Some((1280, 1280)));
    // a tile with no picture shows a smaller tier from the disk as a preview, at once
    let other = l.catalog.as_ref().unwrap().items[1].id;
    l.thumb(other, pic(640), false, 0, u64::MAX);
    assert!(matches!(
        l.thumbs.peek(&other),
        Some(Thumb::Picture { w: 640, .. })
    ));
}

/// AC-TT-4: a file with nothing sharper (a RAW without a large enough preview) keeps its picture
/// and is not asked that tier again.
#[test]
fn ac_tt_4_nothing_sharper_keeps_the_picture_and_is_not_asked_again() {
    let mut l = asking(3.0);
    let (id, (_, tier)) = l
        .pending
        .iter()
        .find(|(_, p)| p.1 > 320)
        .map(|(i, p)| (*i, p.clone()))
        .unwrap();
    l.thumb(id, pic(320), true, 0, u64::MAX);
    l.sharp(id, tier, None, 0, u64::MAX);
    assert!(matches!(
        l.thumbs.peek(&id),
        Some(Thumb::Picture { tier: t, w: 320, .. }) if *t == tier
    ));
    l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
    assert!(!l.pending.contains_key(&id), "met: not asked again");
}

/// AC-TT-5: a bigger tier counts its real bytes against the memory budget.
#[test]
fn ac_tt_5_a_bigger_tier_counts_its_real_bytes() {
    let mut l = Library::default();
    l.show(catalog(3));
    let id = l.catalog.as_ref().unwrap().items[0].id;
    l.thumb(id, pic(320), true, 0, u64::MAX);
    let small = l.thumbs.bytes();
    assert_eq!(small, 320 * 180 * 4);
    l.sharp(id, 1280, pic(1280), 0, u64::MAX);
    assert_eq!(
        l.thumbs.bytes(),
        1280 * 720 * 4,
        "the sharper replaces, not adds"
    );
}
