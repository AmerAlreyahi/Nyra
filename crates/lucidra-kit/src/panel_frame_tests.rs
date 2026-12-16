// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/panel_frame.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

const SCREEN: Size = Size::new(1920.0, 1080.0);

fn inside(r: Rectangle, screen: Size) -> bool {
    r.x >= GAP - 0.01
        && r.y >= GAP - 0.01
        && r.x + r.width <= screen.width - GAP + 0.01
        && r.y + r.height <= screen.height - GAP + 0.01
}

fn sel(x: f32) -> Option<Rectangle> {
    Some(Rectangle::new(
        Point::new(x, 300.0),
        Size::new(200.0, 100.0),
    ))
}

#[test]
fn it_floats_on_the_users_side_unless_it_would_cover_the_selection() {
    // the default side (right), 40 % wide, inset all round
    let r = place(SCREEN, sel(200.0), None);
    assert_eq!(r.width, 768.0);
    assert_eq!(r.x, SCREEN.width - GAP - 768.0);
    assert_eq!((r.y, r.height), (GAP, SCREEN.height - 2.0 * GAP));
    assert!(inside(r, SCREEN));
    assert_eq!(side(r, SCREEN), Side::Left, "it resizes by its inner edge");
    // right of the middle but clear of the card: still right (as Google's card)
    assert_eq!(place(SCREEN, sel(860.0), None).x, r.x);
    // under the card: the other side, for this one only
    assert_eq!(place(SCREEN, sel(1100.0), None).x, GAP);
    assert_eq!(place(SCREEN, sel(1500.0), None).x, GAP);
    assert_eq!(side(place(SCREEN, sel(1500.0), None), SCREEN), Side::Right);
    // a small screen: at least SIDE_WIDTH wide
    let small = Size::new(1000.0, 700.0);
    assert_eq!(place(small, None, None).width, SIDE_WIDTH);
}

#[test]
fn narrow_or_portrait_screens_get_a_card_at_the_bottom() {
    for screen in [
        Size::new(600.0, 1000.0),
        Size::new(1080.0, 1920.0),
        Size::new(800.0, 400.0),
        Size::new(300.0, 200.0),
    ] {
        let r = place(screen, sel(100.0), None);
        assert!(inside(r, screen), "{screen:?} -> {r:?}");
        assert!((r.y + r.height - (screen.height - GAP)).abs() < 0.01);
        assert!((r.center_x() - screen.width / 2.0).abs() < 0.01, "centred");
        assert!(r.width <= 640.0);
        assert_eq!(side(r, screen), Side::Top);
    }
}

#[test]
fn a_moved_or_resized_card_stays_where_put_and_on_screen() {
    let r = place(SCREEN, None, None); // right side: resizes by its left edge
    let moved = drag(r, Drag::Move, Vector::new(-300.0, -10.0), SCREEN);
    assert!(inside(moved, SCREEN));
    assert_eq!(place(SCREEN, sel(1500.0), Some(moved)), moved, "remembered");
    let far = drag(r, Drag::Move, Vector::new(5000.0, 5000.0), SCREEN);
    assert!(inside(far, SCREEN), "{far:?}");
    // the left edge out: wider, the right edge stays
    let wider = drag(r, Drag::Resize, Vector::new(-100.0, 0.0), SCREEN);
    assert_eq!((wider.x, wider.width), (r.x - 100.0, r.width + 100.0));
    assert_eq!(wider.x + wider.width, r.x + r.width);
    // never under MIN, never past the screen
    let thin = drag(r, Drag::Resize, Vector::new(5000.0, 0.0), SCREEN);
    assert_eq!(thin.width, MIN.width);
    let huge = drag(r, Drag::Resize, Vector::new(-5000.0, 0.0), SCREEN);
    assert!(inside(huge, SCREEN), "{huge:?}");
    // a card on the left grows by its right edge; one at the bottom by its top
    let left = place(SCREEN, sel(1500.0), None);
    let grown = drag(left, Drag::Resize, Vector::new(50.0, 0.0), SCREEN);
    assert_eq!((grown.x, grown.width), (left.x, left.width + 50.0));
    let phone = Size::new(600.0, 1000.0);
    let b = place(phone, None, None);
    let taller = drag(b, Drag::Resize, Vector::new(0.0, -100.0), phone);
    assert_eq!((taller.y, taller.height), (b.y - 100.0, b.height + 100.0));
    // a remembered card on a smaller screen shrinks to fit
    let small_screen = Size::new(1280.0, 600.0);
    let fit = place(small_screen, None, Some(huge));
    assert!(inside(fit, small_screen), "{fit:?}");
}

#[test]
fn the_chat_docks_left_or_right_at_the_designs_size() {
    // 1920: 35 % = 672, capped at 640; 95 % of the height over a 48 px taskbar
    let right = docked(SCREEN, Side::Right, 48.0, None);
    assert_eq!(right.size(), Size::new(640.0, (1080.0 - 48.0) * 0.95));
    assert_eq!((right.x + right.width, right.y), (1920.0 - 16.0, 14.0));
    let left = docked(SCREEN, Side::Left, 48.0, None);
    assert_eq!((left.x, left.width), (16.0, 640.0));
    // 1440: 504 wide (the design's measure); a small screen: 340, inside it
    assert_eq!(
        docked(Size::new(1440.0, 900.0), Side::Left, 48.0, None).width,
        504.0
    );
    assert_eq!(
        docked(Size::new(800.0, 600.0), Side::Left, 0.0, None).width,
        340.0
    );
    let tiny = docked(Size::new(300.0, 200.0), Side::Right, 0.0, None);
    assert!(tiny.x >= 0.0 && tiny.y + tiny.height <= 200.0, "{tiny:?}");
    // the user's width, kept 340 wide and inside the screen
    let wide = docked(SCREEN, Side::Right, 48.0, Some(900.0));
    assert_eq!((wide.width, wide.x + wide.width), (900.0, 1920.0 - 16.0));
    assert_eq!(docked(SCREEN, Side::Left, 48.0, Some(10.0)).width, 340.0);
    assert_eq!(
        docked(SCREEN, Side::Left, 48.0, Some(5000.0)).width,
        1920.0 - 32.0
    );
}

#[test]
fn the_free_part_is_beside_or_above_the_card() {
    assert_eq!(free(SCREEN, None), Rectangle::with_size(SCREEN));
    let right = place(SCREEN, sel(200.0), None);
    let f = free(SCREEN, Some(right));
    assert_eq!((f.x, f.width), (0.0, right.x - GAP));
    assert!(f.intersection(&right).is_none());
    let left = place(SCREEN, sel(1500.0), None);
    let f = free(SCREEN, Some(left));
    assert_eq!(f.x, left.x + left.width + GAP);
    assert!(f.intersection(&left).is_none());
    let phone = Size::new(600.0, 1000.0);
    let b = place(phone, None, None);
    let f = free(phone, Some(b));
    assert_eq!(f.height, b.y - GAP);
}
