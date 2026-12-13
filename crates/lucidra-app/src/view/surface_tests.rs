// SPDX-License-Identifier: GPL-3.0-or-later
/// Re-review 4: the CPU renderer is picked only from what drew — never before the window
/// drew (minimised, occluded), and a pipeline made later wins (no sticking).
#[test]
fn rereview4_cpu_renderer_from_what_drew_and_recovers() {
    use super::decide;
    assert!(
        !decide(false, false, 0),
        "nothing drawn yet: not the CPU renderer"
    );
    assert!(
        !decide(false, false, 1),
        "the first draw may still be presented on the GPU"
    );
    assert!(
        decide(false, false, 2),
        "drawn and presented, no pipeline: CPU"
    );
    assert!(
        !decide(false, true, 50),
        "a pipeline made later switches back"
    );
    assert!(decide(true, true, 0), "--tiny-skia");
}

#[test]
fn ac_video_2_the_frame_is_letterboxed_into_the_surface() {
    assert_eq!(super::letterbox((1920, 1080), (1280.0, 720.0)), (1.0, 1.0));
    let (x, y) = super::letterbox((1920, 1080), (1280.0, 800.0));
    assert_eq!(x, 1.0);
    assert!((y - 0.9).abs() < 1e-3);
    let (x, y) = super::letterbox((1080, 1920), (1280.0, 800.0));
    assert!((x - 0.3516).abs() < 1e-3 && y == 1.0);
}
