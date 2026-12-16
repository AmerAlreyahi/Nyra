// SPDX-License-Identifier: GPL-3.0-or-later
//! `mock/media`: every generated placeholder scene (`lucidra_kit::testing::mock`) at the
//! aspects the screens use, so screen authors can pick one by eye.
use iced::widget::{column, container};
use iced::{Element, Fill};
use lucidra_kit::testing::mock::Scene;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, media, text};

use crate::mock::photo_aspect;
use crate::{REVIEW, Screen};

pub fn screens() -> Vec<Screen> {
    vec![Screen::new("mock", "media", REVIEW, media_sheet)]
}

fn tile(scene: Scene, seed: u64, aspect: f32, h: f32) -> Element<'static, ()> {
    let w = (h * aspect).round();
    column![
        container(media::cover(photo_aspect(scene, seed, aspect, w.max(h))))
            .width(w)
            .height(h)
            .clip(true),
        text::own(Role::META, format!("{scene:?} #{seed}")).color(c().text_sub),
    ]
    .spacing(4)
    .into()
}

fn media_sheet() -> Element<'static, ()> {
    let h = 132.0;
    let rows = [
        // landscape 3:2 and 16:9
        vec![
            tile(Scene::Sunset, 1, 1.5, h),
            tile(Scene::Mountains, 1, 1.5, h),
            tile(Scene::CityNight, 5, 1.5, h),
            tile(Scene::Beach, 11, 16.0 / 9.0, h),
        ],
        // portrait, square, varied seeds
        vec![
            tile(Scene::Portrait, 3, 0.75, h),
            tile(Scene::Portrait, 8, 9.0 / 16.0, h),
            tile(Scene::Abstract, 21, 1.0, h),
            tile(Scene::Abstract, 22, 1.0, h),
            tile(Scene::Abstract, 24, 1.0, h),
            tile(Scene::Sunset, 9, 1.0, h),
            tile(Scene::Mountains, 4, 0.75, h),
        ],
        // ultrawide 32:9 and a panorama
        vec![
            tile(Scene::Dunes, 2, 32.0 / 9.0, h),
            tile(Scene::Mountains, 6, 2.4, h),
        ],
        vec![
            tile(Scene::Beach, 12, 1.5, h),
            tile(Scene::CityNight, 7, 1.5, h),
            tile(Scene::Dunes, 3, 1.5, h),
            tile(Scene::Sunset, 4, 16.0 / 9.0, h),
        ],
    ];
    let body = column(rows.map(|r| dir::row(r).spacing(12).into())).spacing(14);
    container(body)
        .padding(24)
        .width(Fill)
        .height(Fill)
        .align_x(dir::start())
        .style(|_| container::Style::default().background(c().bg))
        .into()
}
