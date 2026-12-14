// SPDX-License-Identifier: GPL-3.0-or-later
use iced::Size;

use super::Photo;
use crate::viewer::zoom;

fn photo(opacity: f32) -> Photo {
    Photo {
        handle: None,
        image: Size::new(100.0, 100.0),
        view: zoom::View::default(),
        turns: 0,
        spin: 0.0,
        scale: 1.0,
        sharp: false,
        hide_pointer: false,
        backdrop: None,
        stage: iced::Color::BLACK,
        dx: 0.0,
        opacity,
        live: true,
    }
}

#[test]
fn review_ss_9_photo_effective_opacity_unchanged_at_rest() {
    // At rest (outside any fade scope), fade::alpha() is 1.0 so Photo opacity is untouched.
    assert_eq!(lucidra_kit::fade::alpha(), 1.0);
    assert_eq!(photo(1.0).effective_opacity(), 1.0);
    assert_eq!(photo(0.5).effective_opacity(), 0.5);

    // Inside a fade scope (used by Crossfade during slideshow), opacity scales by scope alpha.
    let scaled = lucidra_kit::fade::scoped(0.5, || photo(1.0).effective_opacity());
    assert!((scaled - 0.5).abs() < 0.05, "got {scaled}");
}

#[test]
fn review2_ss_4_slot_image_size_and_photo_constructors() {
    use crate::library::Cover;
    use crate::viewer::{Ghost, Slot, Viewer};
    use iced::widget::image::Handle;
    use lucidra_media::image::orient::Orientation;
    use lucidra_media::image::{Format, Header};
    use std::path::PathBuf;

    // Empty slot has no image_size.
    assert_eq!(Slot::default().image_size(), None);

    // Level without header (grid Thumb cover) falls back to level dimensions.
    let files = vec![PathBuf::from("/p/0.jpg")];
    let mut vw = Viewer::default();
    let _ = vw.open_list(
        files.clone(),
        0,
        Size::new(1280.0, 800.0),
        Some(Cover {
            handle: Handle::from_rgba(2, 2, vec![0; 16]),
            w: 320,
            h: 240,
        }),
    );
    let slot = vw.slot().expect("cover slot");
    assert_eq!(slot.image_size(), Some(Size::new(320.0, 240.0)));

    // Once header arrives, header dimensions win.
    vw.show_decoded(
        files,
        0,
        Header {
            width: 4000,
            height: 3000,
            format: Format::Jpeg,
            orientation: Orientation::default(),
            file_bytes: 1024,
        },
        (2, 2, vec![0; 16]),
        None,
    );
    let slot = vw.slot().expect("decoded slot");
    assert_eq!(slot.image_size(), Some(Size::new(4000.0, 3000.0)));

    let live = Photo::from_slot(&vw, slot, iced::Color::BLACK, true, 0.0, false, 0.0, 1.0)
        .expect("live photo");
    assert!(live.live && live.hide_pointer && live.image == Size::new(4000.0, 3000.0));

    let ghost = Ghost {
        handle: Handle::from_rgba(2, 2, vec![0; 16]),
        image: Size::new(800.0, 600.0),
        view: zoom::View::default(),
        turns: 1,
    };
    let leaving = Photo::from_ghost(&ghost, 2.0, iced::Color::BLACK, 12.0, 0.5);
    assert!(!leaving.live && leaving.turns == 1 && leaving.dx == 12.0 && leaving.opacity == 0.5);
}
