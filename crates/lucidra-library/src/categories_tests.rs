// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::kind::Kind;

#[test]
fn ac_tag_1_a_screenshot_and_selfie_rules() {
    let cases = [
        (
            "iPhone front-camera JPEG",
            Kind::Image,
            false,
            Some((1170, 2532)),
            Some("Apple iPhone 15"),
            Some("iPhone 15 front TrueDepth camera"),
            "IMG_0001.jpg",
            None,
            false,
            true,
        ),
        (
            "PNG at 1170x2532 with no EXIF",
            Kind::Image,
            true,
            Some((1170, 2532)),
            None,
            None,
            "IMG_0002.png",
            None,
            false,
            false,
        ),
        (
            "PNG at 2532x1170 rotated with no EXIF",
            Kind::Image,
            true,
            Some((2532, 1170)),
            None,
            None,
            "IMG_0002r.png",
            None,
            false,
            false,
        ),
        (
            "PNG at 1170x2532 WITH camera (not a screenshot)",
            Kind::Image,
            true,
            Some((1170, 2532)),
            Some("Apple iPhone 15"),
            None,
            "IMG_0003.png",
            None,
            false,
            false,
        ),
        (
            "Screenshot filename",
            Kind::Image,
            true,
            Some((500, 400)),
            None,
            None,
            "Screenshot_20241012-101500.png",
            None,
            true,
            false,
        ),
        (
            "1920x1080 PNG named wallpaper.png is a wallpaper",
            Kind::Image,
            true,
            Some((1920, 1080)),
            None,
            None,
            "wallpaper.png",
            None,
            false,
            false,
        ),
        (
            "JPEG with UserComment Screenshot",
            Kind::Image,
            false,
            Some((800, 600)),
            None,
            None,
            "IMG_0004.jpg",
            Some("Screenshot"),
            true,
            false,
        ),
        (
            "Localized German screenshot name",
            Kind::Image,
            true,
            Some((400, 300)),
            None,
            None,
            "Bildschirmfoto 2024-10-12.png",
            None,
            true,
            false,
        ),
        (
            "Localized French screenshot name",
            Kind::Image,
            false,
            Some((400, 300)),
            None,
            None,
            "Capture d’écran 2024-10-12.jpg",
            None,
            true,
            false,
        ),
        (
            "Localized Arabic screenshot name",
            Kind::Image,
            true,
            Some((400, 300)),
            None,
            None,
            "لقطة_شاشة_2024.png",
            None,
            true,
            false,
        ),
        (
            "Localized Russian screenshot name",
            Kind::Image,
            true,
            Some((400, 300)),
            None,
            None,
            "Снимок экрана.png",
            None,
            true,
            false,
        ),
        (
            "Selfie filename",
            Kind::Image,
            false,
            Some((3000, 4000)),
            None,
            None,
            "beach_SELFIE_01.jpg",
            None,
            false,
            true,
        ),
        (
            "Video named screenshot is not a photo screenshot",
            Kind::Video,
            false,
            Some((1920, 1080)),
            None,
            None,
            "screenshot.mp4",
            None,
            false,
            false,
        ),
    ];

    // (whether it is a PNG and how big it is says nothing about being a screenshot)
    for (name, kind, _png, _size, camera, lens, file_name, uc, want_shot, want_selfie) in cases {
        let got_shot = is_screenshot(
            kind == Kind::Image,
            camera.is_some() || lens.is_some(),
            file_name,
            uc,
        );
        let got_selfie = is_selfie(kind == Kind::Image, lens, file_name);
        assert_eq!(got_shot, want_shot, "screenshot mismatch for {name}");
        assert_eq!(got_selfie, want_selfie, "selfie mismatch for {name}");
    }
}

#[test]
fn ac_tag_1_c_aspect_and_4k_video_categories() {
    let ids = |kind: Kind, w: u32, h: u32| -> Vec<&'static str> {
        rule_categories_for(kind, Some((w, h)), false, false, false)
            .into_iter()
            .map(|c| c.id)
            .collect()
    };
    assert_eq!(ids(Kind::Image, 3000, 1000), vec!["ultrawide"]);
    assert_eq!(ids(Kind::Image, 1000, 4000), vec!["panorama"]);
    assert_eq!(ids(Kind::Image, 4000, 1000), vec!["panorama"]);
    assert_eq!(ids(Kind::Video, 3840, 2160), vec!["res_4k"]);
    assert_eq!(ids(Kind::Video, 7680, 4320), vec!["res_8k"]);
    assert!(ids(Kind::Image, 4032, 3024).is_empty(), "photos are not 4K");
    assert_eq!(ids(Kind::Video, 4400, 2000), vec!["ultrawide", "res_4k"]);
}

#[test]
fn ac_tag_2_registry_lookup_and_counts() {
    assert_eq!(ALL.len(), 92);
    assert_eq!(resolve("cat").map(|c| c.id), Some("cat"));
    assert_eq!(resolve("Cat").map(|c| c.id), Some("cat"));
    assert_eq!(resolve("قطة").map(|c| c.id), Some("cat"));
    assert_eq!(resolve("Screenshots").map(|c| c.id), Some("screenshot"));
    assert_eq!(resolve("screenshot").map(|c| c.id), Some("screenshot"));
    assert_eq!(resolve("Selfie").map(|c| c.id), Some("selfie"));
    assert_eq!(resolve("Ultrawide").map(|c| c.id), Some("ultrawide"));
    assert_eq!(resolve("4K").map(|c| c.id), Some("res_4k"));
    assert_eq!(resolve("wall"), None);
}
