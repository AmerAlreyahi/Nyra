// SPDX-License-Identifier: GPL-3.0-or-later
//! The motion gallery (AC-ML-1, AC-ML-8): every motion widget and token on one sheet, drawn at
//! three moments of its motion (start, middle, end), in Daylight and Sapphire, left to right and
//! right to left. `motion_gallery_goldens` compares the sheets with
//! `tests/fixtures/motion/<phase>-<theme>-<dir>@1x.png` (`LUCIDRA_UPDATE_GOLDEN=1` writes them;
//! look at every one); `sheet(phase, rtl)` is the same view for a window or a screenshot. The
//! owner tunes `motion.rs` and `docs/design/motion.md` while looking at these.
use std::time::{Duration, Instant};

use iced::widget::{Space, column, container, text};
use iced::{Border, Element, Fill, Length, Rectangle};

use super::super::context_menu::inert;
use super::super::dir;
use super::super::motion::{self, Moving};
use super::super::themes::{c, edge};
use super::{Appear, Crossfade, Expand, Glide, Look, Morph, Reactive, Stagger, Switch, Track};

/// The moments a sheet shows, as time since the motion began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Start,
    Mid,
    End,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::Start, Phase::Mid, Phase::End];

    pub fn name(self) -> &'static str {
        match self {
            Phase::Start => "start",
            Phase::Mid => "mid",
            Phase::End => "end",
        }
    }

    /// Time since the motion began: nothing, a fifth of a spring, all of it.
    pub fn after(self) -> Duration {
        Duration::from_millis(match self {
            Phase::Start => 0,
            Phase::Mid => 60,
            Phase::End => 800,
        })
    }
}

const CELL: (f32, f32) = (150.0, 90.0);

fn block(label: &'static str, colour: iced::Color) -> Element<'static, ()> {
    container(text(label).size(12).color(iced::Color::WHITE))
        .center(Fill)
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: Border::default().rounded(8),
            ..container::Style::default()
        })
        .into()
}

fn card(label: &'static str) -> Element<'static, ()> {
    container(block(label, c().accent))
        .width(100)
        .height(56)
        .into()
}

/// One cell of the gallery: its name (the token) and its view at `now` of a motion begun at `t0`.
pub struct Cell {
    pub name: &'static str,
    view: Box<dyn Fn(Instant, Instant) -> Element<'static, ()>>,
    /// Whether it is still moving `after` the start (for the widget tests).
    moving: Box<dyn Fn(Instant, Instant) -> bool>,
}

impl Cell {
    /// The cell's stage at `t0 + after`.
    pub fn at(&self, t0: Instant, after: Duration) -> Element<'static, ()> {
        (self.view)(t0, t0 + after)
    }

    pub fn moving(&self, t0: Instant, after: Duration) -> bool {
        (self.moving)(t0, t0 + after)
    }
}

fn cell<S: Moving + 'static>(
    name: &'static str,
    make: impl Fn(Instant) -> S + 'static,
    view: impl Fn(&S, Instant) -> Element<'static, ()> + 'static,
) -> Cell {
    let make = std::rc::Rc::new(make);
    let m2 = make.clone();
    Cell {
        name,
        view: Box::new(move |t0, now| view(&make(t0), now)),
        moving: Box::new(move |t0, now| m2(t0).moving(now)),
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

/// Every widget and token with a motion, each started at `t0` by the thing it shows.
pub fn cells() -> Vec<Cell> {
    vec![
        cell(
            "DIALOG  Appear",
            |t0| {
                let mut a = Appear::new(motion::DIALOG, motion::DIALOG_ENTER, t0);
                a.show("Dialog", t0);
                a
            },
            |a, now| {
                centred(
                    a.view(now, None, |t| card(t))
                        .unwrap_or_else(|| Space::new().into()),
                )
            },
        ),
        cell(
            "MENU  Appear",
            |t0| {
                let mut a = Appear::new(motion::WIDGET, motion::MENU_ENTER, t0);
                a.show("Menu", t0);
                a
            },
            |a, now| {
                centred(
                    a.view(now, None, |t| card(t))
                        .unwrap_or_else(|| Space::new().into()),
                )
            },
        ),
        cell(
            "TOAST  Appear (leaving)",
            |t0| {
                let mut a = Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, t0);
                // (in and settled a second ago, leaving from now)
                a.show(
                    "Copied",
                    t0.checked_sub(Duration::from_secs(1)).unwrap_or(t0),
                );
                a.hide(t0);
                a
            },
            |a, now| {
                centred(
                    a.view(now, None, |t| inert(card(t)))
                        .unwrap_or_else(|| Space::new().into()),
                )
            },
        ),
        cell(
            "PAGE  Switch",
            |t0| {
                let mut s = Switch::page("A", t0);
                s.go("B", true, t0);
                s
            },
            |s, now| {
                s.view(now, |k| {
                    block(k, if *k == "A" { c().accent } else { c().text_sub })
                })
            },
        ),
        cell(
            "SLIDE  Switch (back)",
            |t0| {
                let mut s = Switch::slide("A", t0);
                s.go("B", false, t0);
                s
            },
            |s, now| {
                s.view(now, |k| {
                    block(k, if *k == "A" { c().accent } else { c().text_sub })
                })
            },
        ),
        cell(
            "EXPAND  Expand",
            |t0| {
                let mut e = Expand::new(false, t0);
                e.set(true, t0);
                e
            },
            |e, now| {
                column![
                    e.height(now, 56.0, block("Details", c().accent)),
                    block("Below", c().text_sub).into_row_h()
                ]
                .spacing(4)
                .into()
            },
        ),
        cell(
            "HERO  Morph",
            |t0| {
                // (the start edge is the right one in RTL)
                let at = |x: f32, w: f32| match dir::rtl() {
                    true => CELL.0 - x - w,
                    false => x,
                };
                let mut m = Morph::new(rect(at(8.0, 40.0), 8.0, 40.0, 26.0), t0);
                m.to(rect(at(8.0, 130.0), 8.0, 130.0, 74.0), t0);
                m
            },
            |m, now| m.view(now, block("Hero", c().accent)),
        ),
        cell(
            "GLIDE  Glide",
            |t0| {
                let mut g = Glide::new([8.0], t0);
                g.set([112.0], t0);
                g
            },
            |g, now| {
                dir::row([
                    Space::new().width(g.get(0, now)).into(),
                    container(Space::new())
                        .width(30)
                        .height(30)
                        .style(|_| container::Style {
                            background: Some(c().accent.into()),
                            border: Border::default().rounded(15),
                            ..container::Style::default()
                        })
                        .into(),
                ])
                .align_y(iced::Center)
                .width(Fill)
                .height(Fill)
                .into()
            },
        ),
        cell(
            "CROSSFADE  Crossfade",
            |t0| {
                let mut x = Crossfade::new("old", t0);
                x.show("new", t0);
                x
            },
            |x, now| {
                x.view(now, |k| {
                    block(
                        k,
                        if *k == "old" {
                            c().text_sub
                        } else {
                            c().accent
                        },
                    )
                })
            },
        ),
        cell(
            "STAGGER  Stagger",
            |t0| {
                let mut s = Stagger::new();
                s.restart(t0);
                s
            },
            |s, now| {
                dir::row((0..4).map(|i| {
                    container(s.view(now, i, || block("", c().accent)))
                        .width(Length::FillPortion(1))
                        .height(Fill)
                        .padding(3)
                        .into()
                }))
                .into()
            },
        ),
        reactive("HOVER  Reactive (Lift)", Look::TILE, false),
        reactive("PRESS  Reactive (Press)", Look::TILE, true),
    ]
}

/// A `Reactive` as the pointer brings it: over the card from `t0` (and pressed, if `press`).
fn reactive(name: &'static str, look: Look, press: bool) -> Cell {
    let at = move |t0: Instant| {
        let mut t = Track::new(t0);
        t.pointer(true, press, t0);
        t
    };
    Cell {
        name,
        view: Box::new(move |t0, now| {
            let (h, p) = at(t0).at(now);
            centred(Reactive::new(card("Tile"), look).posed(h, p).into())
        }),
        moving: Box::new(move |t0, now| at(t0).moving(now)),
    }
}

fn centred(e: Element<'static, ()>) -> Element<'static, ()> {
    container(e).center(Fill).into()
}

trait RowH {
    fn into_row_h(self) -> Element<'static, ()>;
}
impl RowH for Element<'static, ()> {
    fn into_row_h(self) -> Element<'static, ()> {
        container(self).height(20).into()
    }
}

/// The whole sheet at `phase` (3 columns of stages with their token names).
pub fn sheet(phase: Phase, t0: Instant) -> Element<'static, ()> {
    let cells = cells();
    let stage = |cell: &Cell| -> Element<'static, ()> {
        column![
            text(cell.name)
                .size(10)
                .color(c().text_sub)
                .width(Fill)
                .align_x(dir::start()),
            container(cell.at(t0, phase.after()))
                .width(CELL.0)
                .height(CELL.1)
                .clip(true)
                .style(|_| container::Style {
                    background: Some(c().elevated.into()),
                    border: Border::default().rounded(10).color(edge()).width(1),
                    ..container::Style::default()
                }),
        ]
        .spacing(3)
        .width(CELL.0)
        .into()
    };
    let mut rows = column![].spacing(8).padding(10);
    for chunk in cells.chunks(3) {
        rows = rows.push(dir::row(chunk.iter().map(stage)).spacing(8));
    }
    container(rows)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            background: Some(c().bg.into()),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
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
            assert!(
                start == end,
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
}
