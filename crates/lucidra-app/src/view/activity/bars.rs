// SPDX-License-Identifier: GPL-3.0-or-later
//! The thin progress bars of the pill and the cards (16 x 3 in the pill, 6 and 4 px in the card):
//! a track and a fill from the start edge, no glow.
use iced::widget::{Space, container};
use iced::{Border, Element, Length};
use lucidra_kit::dir;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::radius;

/// `share` (0..=1) of a `width` x `height` bar, filled from the start edge.
pub fn bar<'a, M: 'a>(share: f32, width: Length, height: f32) -> Element<'a, M> {
    let share = share.clamp(0.0, 1.0);
    let part = |v: f32| Length::FillPortion((v * 1000.0).round().max(1.0) as u16);
    let mut parts: Vec<Element<'a, M>> = Vec::new();
    if share > 0.001 {
        parts.push(
            container(Space::new().height(height))
                .width(part(share))
                .style(|_| container::Style {
                    background: Some(c().accent.into()),
                    border: Border::default().rounded(radius::FULL),
                    ..container::Style::default()
                })
                .into(),
        );
    }
    if share < 0.999 {
        parts.push(Space::new().width(part(1.0 - share)).into());
    }
    container(dir::row(parts).height(height))
        .width(width)
        .style(|_| container::Style {
            background: Some(c().divider.into()),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        })
        .into()
}
