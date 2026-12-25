// SPDX-License-Identifier: GPL-3.0-or-later
//! The hover zoom of a media tile on the GPU (the CPU goldens neither round nor zoom): the picture
//! grows inside a still frame, so a round picture stays round and a rounded cover keeps its
//! corners (AC-CH-3; owner 2026-12-22: flat sides on hover).
use iced::advanced::image::Handle;
use iced::widget::{Space, column, container, scrollable};
use iced::{ContentFit, Element, Fill, Size};
use lucidra_kit::anim::{Look, Reactive};
use lucidra_kit::media;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{Direction, ThemeId};

const SIDE: usize = 200;
/// The tile: its side and where it starts.
const TILE: f32 = 160.0;
const AT: f32 = 20.0;

/// Red rises to the right, green downwards: a zoom is read off one pixel.
fn gradient(w: u32, h: u32) -> Handle {
    let px = (0..h)
        .flat_map(|y| (0..w).map(move |x| [(x * 255 / w) as u8, (y * 255 / h) as u8, 200, 255]))
        .flatten()
        .collect::<Vec<u8>>();
    lucidra_kit::upload::handle(w, h, px)
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    radius: f32,
    /// The thumbnail's size.
    thumb: (u32, u32),
    fit: ContentFit,
    /// A square cell's crop layer, as the library's.
    clip: bool,
    play: bool,
    opacity: f32,
    /// The tile is cut by the pane's bottom edge at this y.
    cut: Option<f32>,
}

const ROUND: Case = Case {
    name: "round (a person, an artist)",
    radius: TILE / 2.0,
    thumb: (320, 320),
    fit: ContentFit::Cover,
    clip: false,
    play: false,
    opacity: 1.0,
    cut: None,
};

fn view(c: Case, handle: Handle, hover: f32) -> Element<'static, ()> {
    let pic = media::picture(handle)
        .width(TILE)
        .height(TILE)
        .border_radius(c.radius)
        .content_fit(c.fit)
        .opacity(c.opacity);
    let pic: Element<'static, ()> = match c.clip {
        true => media::clip(pic),
        false => pic.into(),
    };
    let mut tile = Reactive::new(pic, Look::MEDIA)
        .radius(c.radius)
        .posed(hover);
    if c.play {
        tile = tile.play();
    }
    let body = container(Element::from(tile)).padding(AT);
    match c.cut {
        Some(y) => {
            let pane = scrollable(body)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(y);
            column![pane, Space::new().height(Fill)].into()
        }
        None => body.into(),
    }
}

/// How far outside the tile's rounded frame the pixel's centre is (negative: inside).
fn outside(x: usize, y: usize, radius: f32) -> f32 {
    let half = TILE / 2.0;
    let q = |p: usize| (p as f32 + 0.5 - AT - half).abs() - half + radius;
    let (qx, qy) = (q(x), q(y));
    qx.max(qy).min(0.0) + qx.max(0.0).hypot(qy.max(0.0)) - radius
}

#[test]
fn ac_ch_3_a_hovered_tile_keeps_its_round_frame() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("hover_zoom_gpu: no wgpu adapter, skipped");
        return;
    };
    let rounded = Case {
        name: "rounded (a category, an album)",
        radius: 14.0,
        ..ROUND
    };
    let cases = [
        ROUND,
        rounded,
        Case {
            name: "a square cell's crop, a video, fading in",
            thumb: (480, 320),
            clip: true,
            play: true,
            opacity: 0.6,
            ..rounded
        },
        Case {
            name: "a justified timeline tile",
            fit: ContentFit::Fill,
            ..rounded
        },
        Case {
            name: "cut by the pane's edge",
            cut: Some(120.0),
            ..ROUND
        },
    ];
    for c in cases {
        let handle = gradient(c.thumb.0, c.thumb.1);
        let mut draw = |hover| {
            let mut kept = Kept::default();
            gpu::settle(|| {
                gpu::frame_kept(
                    &mut r,
                    &mut kept,
                    || view(c, handle.clone(), hover),
                    Size::new(SIDE as f32, SIDE as f32),
                    1.0,
                    ThemeId::Sapphire,
                    Direction::Ltr,
                )
            })
            .2
        };
        let (rest, hot) = (draw(0.0), draw(1.0));
        let at = |px: &[u8], x: usize, y: usize| {
            let i = (y * SIDE + x) * 4;
            [px[i], px[i + 1], px[i + 2]]
        };
        let bg = at(&rest, 2, 2);
        let cut = c.cut.map_or(SIDE, |y| y as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                if y >= cut || outside(x, y, c.radius) > 1.5 {
                    assert_eq!(at(&rest, x, y), bg, "{} at rest ({x}, {y})", c.name);
                    assert_eq!(at(&hot, x, y), bg, "{} hovered ({x}, {y})", c.name);
                }
            }
        }
        // the outline is drawn over the picture, not under it: the accent's red on the left edge (the gradient has almost none there)
        let edge = (AT as usize, 100);
        let inner = (AT as usize + 4, 100);
        let step = |px: &[u8]| {
            let (a, b) = (at(px, edge.0, edge.1), at(px, inner.0, inner.1));
            i32::from(a[0]) - i32::from(b[0])
        };
        assert!(
            (step(&hot) - step(&rest)).abs() > 12,
            "{}: no outline over the picture ({} at rest, {} hovered)",
            c.name,
            step(&rest),
            step(&hot)
        );
        // the picture itself is zoomed: 60 px from the centre now shows what was nearer to it
        let y = 80;
        assert!(
            at(&hot, 160, y)[0] < at(&rest, 160, y)[0] && at(&hot, 40, y)[0] > at(&rest, 40, y)[0],
            "{}: the picture did not zoom",
            c.name
        );
    }
}
