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

/// AC-ROT-1: a frame stored sideways and flagged with quarter turns is drawn turned clockwise, and
/// letterboxed by its turned shape. The stored frame is 2 x 1: red on the left, blue on the right.
/// (Needs an adapter, lavapipe in CI; `LUCIDRA_REQUIRE_GPU=1` fails without one.)
#[test]
fn ac_rot_1_the_surface_draws_a_flagged_frame_turned_clockwise() {
    use iced::widget::shader;
    use iced::{Fill, Size};
    use lucidra_kit::testing::{Direction, ThemeId, gpu};
    use lucidra_player::{Frame, Frames};

    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none_or(|v| v != "1"),
            "LUCIDRA_REQUIRE_GPU=1 but no adapter"
        );
        eprintln!("SKIP (no GPU adapter here)");
        return;
    };
    // (where the red half and the blue half are centred in a 100 x 100 stage, per turn)
    let at = |turns: u8| match turns {
        0 => ((25, 50), (75, 50)),
        1 => ((50, 25), (50, 75)),
        2 => ((75, 50), (25, 50)),
        _ => ((50, 75), (50, 25)),
    };
    for turns in 0..4u8 {
        let frames = Frames::new();
        let mut back = Frame::default();
        back.reserve(2, 1);
        back.data[..4].copy_from_slice(&[255, 0, 0, 0]);
        back.data[4..8].copy_from_slice(&[0, 0, 255, 0]);
        back.turns = turns;
        frames.publish(&mut back);
        let mut pixels = Vec::new();
        for _ in 0..2 {
            let f = frames.clone();
            let (w, _, px, _) = gpu::frame(
                &mut r,
                move || -> iced::Element<'_, crate::app::Message> {
                    shader(super::Surface {
                        frames: f,
                        radius: 0.0,
                    })
                    .width(Fill)
                    .height(Fill)
                    .into()
                },
                Size::new(100.0, 100.0),
                1.0,
                ThemeId::Sapphire,
                Direction::Ltr,
            );
            pixels = px;
            assert_eq!(w, 100);
        }
        let px = |(x, y): (usize, usize)| {
            let i = (y * 100 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let (red, blue) = at(turns);
        let (a, b) = (px(red), px(blue));
        assert!(
            a[0] > 200 && a[2] < 60,
            "turns {turns}: red at {red:?} is {a:?}"
        );
        assert!(
            b[2] > 200 && b[0] < 60,
            "turns {turns}: blue at {blue:?} is {b:?}"
        );
    }
}

/// AC-ROT-1: a quarter-turned frame is letterboxed by its turned shape (a landscape store of a
/// portrait film is a tall picture).
#[test]
fn ac_rot_1_a_turned_frame_letterboxes_with_its_sides_swapped() {
    use lucidra_player::video::turned;
    let landscape = (1920, 1080);
    let (x, y) = super::letterbox(turned(landscape, 1), (1280.0, 800.0));
    assert!((x - 0.3516).abs() < 1e-3 && y == 1.0, "{x} {y}");
    assert_eq!(
        super::letterbox(turned(landscape, 2), (1280.0, 800.0)),
        super::letterbox(landscape, (1280.0, 800.0))
    );
}

/// Owner 2026-12-23: the film in the floating card had sharp corners (a container's corners do not
/// cut what the GPU draws). With a radius the surface leaves its corners clear; without, none.
#[test]
fn owner_2026_12_23_the_surface_rounds_the_films_corners() {
    use iced::widget::shader;
    use iced::{Fill, Size};
    use lucidra_kit::testing::{Direction, ThemeId, gpu};
    use lucidra_player::{Frame, Frames};

    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none_or(|v| v != "1"),
            "LUCIDRA_REQUIRE_GPU=1 but no adapter"
        );
        return;
    };
    for (radius, square) in [(0.0f32, true), (20.0, false)] {
        for turns in 0..2u8 {
            let frames = Frames::new();
            let mut back = Frame::default();
            back.reserve(2, 2);
            for px in back.data[..].chunks_mut(4) {
                px.copy_from_slice(&[255, 255, 255, 0]);
            }
            back.turns = turns;
            frames.publish(&mut back);
            let mut pixels = Vec::new();
            for _ in 0..2 {
                let f = frames.clone();
                pixels = gpu::frame(
                    &mut r,
                    move || -> iced::Element<'_, crate::app::Message> {
                        shader(super::Surface { frames: f, radius })
                            .width(Fill)
                            .height(Fill)
                            .into()
                    },
                    Size::new(100.0, 100.0),
                    1.0,
                    ThemeId::Sapphire,
                    Direction::Ltr,
                )
                .2;
            }
            let white = |x: usize, y: usize| pixels[(y * 100 + x) * 4] > 240;
            for (x, y) in [(1, 1), (98, 1), (1, 98), (98, 98)] {
                assert_eq!(white(x, y), square, "corner {x},{y} at radius {radius}");
            }
            for (x, y) in [(50, 1), (1, 50), (50, 98), (98, 50), (10, 10)] {
                assert!(white(x, y), "{x},{y} is the film at radius {radius}");
            }
        }
    }
}
