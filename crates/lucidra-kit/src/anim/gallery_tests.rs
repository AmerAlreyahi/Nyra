// SPDX-License-Identifier: GPL-3.0-or-later
use iced::Size;

use super::super::super::testing::{self, Direction, ThemeId, golden};
use super::*;

/// What a cell draws at `after`: its pixels.
fn draw(
    cell: &Cell,
    t0: Instant,
    after: Duration,
    theme: ThemeId,
    dir: Direction,
    prep: fn(),
) -> Vec<u8> {
    testing::render_rgba(
        || {
            // (drawing notes the CPU renderer of the headless test: this thread is put back
            // as the test wants it before each build, as the app's GPU path is)
            prep();
            cell.at(t0, after)
        },
        Size::new(CELL.0, CELL.1),
        1.0,
        theme,
        dir,
    )
    .2
}

fn gpu() {
    super::super::super::fade::set_cpu(false);
    super::super::super::glass::assume_hardware();
    motion::set_reduced(false);
}

/// AC-ML-1: every widget in the gallery draws a start, a middle and an end that differ (it
/// really moves), is still moving in the middle and settled at the end, in both directions.
#[test]
fn ac_ml_1_every_widget_moves_from_start_to_end() {
    gpu();
    let t0 = Instant::now();
    for cell in cells() {
        for dir in [Direction::Ltr, Direction::Rtl] {
            let [s, m, e] = [Phase::Start, Phase::Mid, Phase::End]
                .map(|p| draw(&cell, t0, p.after(), ThemeId::Sapphire, dir, gpu));
            assert!(s != e, "{}: start and end differ ({dir:?})", cell.name);
            assert!(
                m != s && m != e,
                "{}: the middle is neither ({dir:?})",
                cell.name
            );
        }
        gpu();
        assert!(
            cell.moving(t0, Phase::Mid.after()),
            "{}: moving mid-way",
            cell.name
        );
        assert!(
            !cell.moving(t0, Phase::End.after()),
            "{}: settled at the end",
            cell.name
        );
    }
}

/// AC-ML-1 (review 9): the gallery is mirrored in RTL: the sheet differs from the LTR one at
/// every moment, and so does each cell that has a direction (the slides, the glide knob, the
/// stagger order, the morph, the expand's label).
#[test]
fn ac_ml_1_the_gallery_is_mirrored_in_rtl() {
    gpu();
    let t0 = Instant::now();
    for phase in Phase::ALL {
        let sheet_in = |dir: Direction| {
            testing::render_rgba(
                || {
                    gpu();
                    sheet(phase, t0)
                },
                Size::new(500.0, 440.0),
                1.0,
                ThemeId::Daylight,
                dir,
            )
            .2
        };
        assert!(
            sheet_in(Direction::Ltr) != sheet_in(Direction::Rtl),
            "{phase:?}"
        );
    }
    for cell in cells() {
        let directional = ["PAGE", "SLIDE", "HERO", "GLIDE", "STAGGER"]
            .iter()
            .any(|n| cell.name.starts_with(n));
        if !directional {
            continue;
        }
        let at = |dir| draw(&cell, t0, Phase::Mid.after(), ThemeId::Daylight, dir, gpu);
        assert!(
            at(Direction::Ltr) != at(Direction::Rtl),
            "{}: mirrored in RTL",
            cell.name
        );
    }
}

/// AC-ML-8: with reduced motion every widget is at its end at once (one check per widget).
#[test]
fn ac_ml_8_reduced_motion_every_widget_is_instant() {
    gpu();
    let t0 = Instant::now();
    for cell in cells().into_iter() {
        let end = draw(
            &cell,
            t0,
            Phase::End.after(),
            ThemeId::Daylight,
            Direction::Ltr,
            gpu,
        );
        let start = draw(
            &cell,
            t0,
            Duration::ZERO,
            ThemeId::Daylight,
            Direction::Ltr,
            || {
                gpu();
                motion::set_reduced(true);
            },
        );
        assert!(
            !cell.moving(t0, Duration::ZERO),
            "{}: nothing moves",
            cell.name
        );
        motion::set_reduced(false);
        // (the hover cell differs by design: reduced motion shows its outline but does not zoom, AC-CH-3)
        assert!(
            start == end || cell.name.starts_with("HOVER"),
            "{}: reduced motion: the first frame is the last",
            cell.name
        );
    }
}

/// AC-ML-8: the CPU renderer has no frame to spare: every widget is instant there too.
#[test]
fn ac_ml_8_on_the_cpu_renderer_every_widget_is_instant() {
    let t0 = Instant::now();
    for cell in cells().into_iter() {
        let end = draw(
            &cell,
            t0,
            Phase::End.after(),
            ThemeId::Daylight,
            Direction::Ltr,
            gpu,
        );
        let start = draw(
            &cell,
            t0,
            Duration::ZERO,
            ThemeId::Daylight,
            Direction::Ltr,
            || super::super::super::fade::set_cpu(true),
        );
        assert!(
            start == end,
            "{}: CPU renderer: the first frame is the last",
            cell.name
        );
    }
    gpu();
}

/// AC-ML-8: the gallery's goldens: start / middle / end in Daylight and Sapphire, LTR and RTL.
#[test]
fn motion_gallery_goldens() {
    if !golden::enabled() {
        return;
    }
    gpu();
    let t0 = Instant::now();
    let size = Size::new(500.0, 440.0);
    golden::each_theme(|theme, failed| {
        for phase in Phase::ALL {
            for rtl in [false, true] {
                let name = format!(
                    "{}-{}-{}@1x",
                    phase.name(),
                    theme.id,
                    if rtl { "rtl" } else { "ltr" }
                );
                failed.extend(golden::check(
                    "motion",
                    &name.replace("@1x", ""),
                    size,
                    &[1.0],
                    || {
                        gpu();
                        let _d = super::super::super::dir::scope(rtl);
                        sheet(phase, t0)
                    },
                ));
            }
        }
    });
}
