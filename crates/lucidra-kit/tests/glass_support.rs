// SPDX-License-Identifier: GPL-3.0-or-later
//! Glass only where it is sure to draw (review 2026-12-12, ADR 0008 amendment): a device that
//! cannot draw it, and a software wgpu adapter (lavapipe, llvmpipe, WARP), keep the flat card
//! and take no snapshot; a software adapter gets no fades either. One test: it sets the
//! process-wide adapter and support records (nothing else in this binary reads them).
use std::sync::atomic::Ordering;
use std::time::Instant;

use iced::wgpu::DeviceType;
use iced::widget::{Space, column, container, image, row, stack};
use iced::{Element, Fill, Point, Size};
use lucidra_kit::context_menu::{self, Face, Row};
use lucidra_kit::fade::{self, Fader};
use lucidra_kit::glass::{self, STATS};
use lucidra_kit::icon::Icon;
use lucidra_kit::motion;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::mock::{Scene, handle};
use lucidra_kit::testing::{Direction, ThemeId};

const SIZE: Size = Size::new(800.0, 500.0);

/// A page of pictures with a right-click menu over it (the library's `Face::Flat` card).
fn view() -> Element<'static, ()> {
    let tiles = (0..3u64).map(|r| {
        row((0..4u64).map(|i| {
            image(handle(Scene::pick(r * 4 + i), 180, 120, r * 4 + i))
                .width(180)
                .height(120)
                .into()
        }))
        .spacing(8)
        .into()
    });
    let page = container(column(tiles).spacing(8))
        .padding(16)
        .width(Fill)
        .height(Fill);
    let rows = ["Open", "Show in folder", "Open with…"]
        .into_iter()
        .map(|label| {
            context_menu::row(Row {
                icon: Icon::Check,
                label,
                hint: None,
                submenu: false,
                note: None,
                checked: false,
                focused: false,
                on_press: Some(()),
                on_enter: None,
            })
        })
        .collect();
    let card = context_menu::card(Face::Flat, 220.0, (120.0, 400.0), rows);
    let menu = context_menu::layer(vec![(card, Point::new(240.0, 120.0))], (), |_| ());
    stack![page, menu, Space::new()].into()
}

/// A card over media (a backdrop registered, as in the Viewer): `glass::frosted` decides alone.
fn over_media() -> Element<'static, ()> {
    let card = context_menu::card(Face::Flat, 220.0, (120.0, 400.0), Vec::new());
    glass::scope(stack![
        glass::contained(handle(Scene::Mountains, 800, 500, 1), iced::Color::BLACK),
        container(card).padding(iced::Padding {
            top: 120.0,
            left: 240.0,
            ..iced::Padding::ZERO
        }),
    ])
}

fn draw(r: &mut iced::Renderer, kept: &mut Kept) -> Vec<u8> {
    gpu::frame_kept(r, kept, view, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr).2
}

/// The menu's area differs from the flat card's by this much (mean RGB).
fn menu_diff(a: &[u8], b: &[u8]) -> f64 {
    let (x0, y0, w, h) = (240u32, 120u32, 220u32, 110u32);
    let mut sum = 0u64;
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            let i = ((y * SIZE.width as u32 + x) * 4) as usize;
            sum += (0..3)
                .map(|k| u64::from(a[i + k].abs_diff(b[i + k])))
                .sum::<u64>();
        }
    }
    sum as f64 / f64::from(w * h * 3)
}

#[test]
fn ac_glass_snap_3_glass_only_where_it_is_sure_to_draw() {
    // which adapters count as software
    assert!(glass::is_software(DeviceType::Cpu));
    for hw in [
        DeviceType::DiscreteGpu,
        DeviceType::IntegratedGpu,
        DeviceType::VirtualGpu,
        DeviceType::Other,
    ] {
        assert!(!glass::is_software(hw), "{hw:?}");
    }
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("glass_support: no wgpu adapter, skipped");
        return;
    };
    // the flat card, for reference (glass off)
    glass::set_enabled(false);
    let flat = draw(&mut r, &mut Kept::default());
    glass::set_enabled(true);
    // (this thread draws with wgpu, as the app's `context_menu::root` notes)
    fade::set_cpu(false);
    assert!(!fade::cpu(), "wgpu on a hardware adapter: fades run");

    // a device that cannot draw glass: the flat card (its fill kept), no snapshot
    glass::force_support(Some(false));
    let snaps = STATS.snapshots.load(Ordering::Relaxed);
    let px = draw(&mut r, &mut Kept::default());
    assert_eq!(STATS.snapshots.load(Ordering::Relaxed), snaps, "no capture");
    assert!(menu_diff(&px, &flat) < 0.05, "the flat card, not a hole");

    // the same over media (something lies behind already): the card keeps its fill
    let media = |r: &mut iced::Renderer| {
        gpu::frame(r, over_media, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr).2
    };
    glass::set_enabled(false);
    let media_flat = media(&mut r);
    glass::set_enabled(true);
    let px = media(&mut r);
    assert!(
        menu_diff(&px, &media_flat) < 0.05,
        "over media too: the flat card where glass cannot draw"
    );

    // a software adapter (lavapipe): flat, no snapshot, and fades are instant
    glass::force_support(None);
    glass::note_adapter(DeviceType::Cpu);
    let px = draw(&mut r, &mut Kept::default());
    assert_eq!(STATS.snapshots.load(Ordering::Relaxed), snaps, "no capture");
    assert!(
        menu_diff(&px, &flat) < 0.05,
        "the flat card on a software adapter"
    );
    assert!(fade::cpu(), "a software adapter counts as the CPU renderer");
    let t0 = Instant::now();
    let mut f = Fader::new(motion::WIDGET, false, t0);
    f.set(true, t0);
    assert_eq!(
        (f.alpha(), f.moving()),
        (1.0, false),
        "instant: no frame clock"
    );

    // a hardware adapter, support not known yet: the card keeps its fill (glass drawn over it,
    // the pipeline gets made); once known, the glass
    glass::assume_hardware();
    let mut kept = Kept::default();
    let first = draw(&mut r, &mut kept);
    assert_eq!(glass::support(), Some(true), "lavapipe draws glass");
    let later = draw(&mut r, &mut kept);
    assert!(
        menu_diff(&later, &flat) > 2.0,
        "glass once support is known"
    );
    // the first frame's card is no worse than the flat card under glass: never a hole
    assert!(menu_diff(&first, &flat) < menu_diff(&later, &flat) + 1.0);

    // a window resized under the open menu: flat while the size changes, one capture when it
    // holds again
    let snaps = STATS.snapshots.load(Ordering::Relaxed);
    for i in 0..6 {
        let size = Size::new(SIZE.width + 10.0 * (i + 1) as f32, SIZE.height);
        let _ = gpu::frame_kept(
            &mut r,
            &mut kept,
            view,
            size,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        );
    }
    assert_eq!(
        STATS.snapshots.load(Ordering::Relaxed),
        snaps,
        "no capture per resize frame"
    );
    let still = Size::new(SIZE.width + 60.0, SIZE.height);
    let _ = gpu::frame_kept(
        &mut r,
        &mut kept,
        view,
        still,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    assert_eq!(
        STATS.snapshots.load(Ordering::Relaxed),
        snaps + 1,
        "one when it holds"
    );
}
