// SPDX-License-Identifier: GPL-3.0-or-later
//! One tile, a section head and a reflowed row.

use super::*;
use crate::select::Key;
use iced::widget::{column, row};

/// The room the server sign takes at its end of a tile, with a gap beside it.
const SERVER_SIGN: f32 = 36.0;

/// `virtual_rows` while the tiles glide (`Reflow`): each tile near the screen, in the old layout or
/// the new, is pinned at its place between the two; the headings too. The box is as wide as the
/// new layout and as tall as the glide's height. A zoom step (`Reflow::zoomed`) glides between
/// layouts cut by other levels: a tile is found in both by its place in the full day order, and
/// rides the scroll offset's move (`Reflow::lag`).
// ponytail: no `STAGGER` wrapper on a gliding tile (a filter change is not a reflow, so the two
// rarely overlap); wrap `tile` in `lib.stagger.view` if they ever do.
#[allow(clippy::too_many_arguments)]
pub(super) fn reflow_rows<'a>(
    state: &'a State,
    s: &'static Strings,
    r: &crate::reflow::Reflow,
    grid: &Grid,
    which: Which,
    shape: Shape,
    y: f32,
    h: f32,
) -> Element<'a, Message> {
    let lib = &state.library;
    let now = state.now;
    let ord = lib.ordered(which, shape.grouping());
    let lag = r.lag(now);
    let (y0, y1) = ((y - h).max(0.0), y + 2.0 * h);
    let yf = r.from_y(y);
    let (f0, f1) = ((yf - h).max(0.0), yf + 2.0 * h);
    let (a, b) = (grid.items_in(y0, y1), r.from().items_in(f0, f1));
    let from_ord = r.from_ord().unwrap_or(&ord);
    let w = r.to_w();
    let ids = grid_items(lib, which, &ord);
    let old_ids = grid_items(lib, which, from_ord);
    let from = from_of(which, shape);
    let pill = shape.zoom != lucidra_core::zoom::Zoom::Tiny;
    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(a.len() + b.len() + 8);
    for i in grid.visible(y0, y1) {
        if let RowKind::Header(sec) = grid.rows[i].kind
            && let Some((hy, hh)) = r.head(grid, sec, now)
        {
            layers.push(
                pin(container(head(state, which, shape, &ord, sec, hh, s)).width(w))
                    .position(Point::new(0.0, hy + lag))
                    .into(),
            );
        }
    }
    let mut put = |item: u32, (x, ty, tw, th): (f32, f32, f32, f32)| {
        // (x counts from the start edge: the end edge in right-to-left)
        let x = if dir::rtl() { w - x - tw } else { x };
        layers.push(
            pin(tile(state, item, tw, th, from, false, pill, s))
                .position(Point::new(x, ty + lag))
                .into(),
        );
    };
    // only the tiles near the screen in the new layout or in the old, never the span between them
    // (deep in 100k that span is thousands of tiles)
    for k in a.clone() {
        // (a tile near the screen in one layout only has no glide to show: it is where it is
        // there, so nothing flies a screen's height or a whole library's)
        let near_old = r
            .old_of(&ord, k as u32)
            .filter(|o| b.contains(&(*o as usize)));
        let place = match near_old {
            Some(_) => r.tile(grid, &ord, k as u32, now),
            None => grid.place(k as u32),
        };
        if let (Some(&item), Some(p)) = (ids.get(k), place) {
            put(item, p);
        }
    }
    for k in b {
        let seen_new = r
            .new_of(&ord, k as u32)
            .is_some_and(|n| a.contains(&(n as usize)));
        if seen_new {
            continue;
        }
        if let (Some(&item), Some(p)) = (old_ids.get(k), r.from_place(k as u32)) {
            put(item, p);
        }
    }
    let content = iced::widget::Stack::with_children(layers)
        .width(w)
        .height(r.height(grid, now));
    container(content).width(Fill).align_x(dir::start()).into()
}

/// A day's heading row: `Today  Saturday 6 December · 7 items`.
pub(super) fn section_head<'a>(
    state: &'a State,
    which: Which,
    sec: u32,
    h: f32,
    thin: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let lib = &state.library;
    let (sections, days) = lib.sections_of(which);
    let day = days.get(sec as usize).copied().unwrap_or(0);
    let n = sections.get(sec as usize).map_or(0, |x| x.len as usize);
    let named = lib.heads_of(which).get(sec as usize);
    let (head, line) = match named {
        Some(h) => (head_words(h, state, s), items(n, s)),
        None => section_words(day, lib.today, n, s),
    };
    // (selecting here: "· 3 selected" and Select day / Deselect day; the counts are cached per
    // change, so a frame counts nothing)
    let picked = match (state.select.active_in(which), lib.catalog.as_ref()) {
        (true, Some(cat)) => state
            .select
            .day_counts(
                lib.select_stamp(),
                which,
                cat,
                lib.items_of(which),
                sections,
            )
            .get(sec as usize)
            .copied(),
        _ => None,
    };
    let line = match picked {
        Some(k) => format!("{line}{}", crate::select::view::day_words(k, s)),
        None => line,
    };
    // (the Tiny level: a thin label)
    let (role, pad) = match thin {
        true => (Role::META_STRONG, 4.0),
        false => (SECTION_HEAD, 10.0),
    };
    let mut parts: Vec<Element<'a, Message>> = vec![
        text::text(role, head).into(),
        text::sub(Role::NOTE, line).into(),
    ];
    if let Some(k) = picked {
        parts.push(Space::new().width(Fill).into());
        parts.push(crate::select::view::day_link(sec, k, n, named.is_none(), s));
    }
    container(dir::row(parts).spacing(10).align_y(Alignment::End))
        .height(h)
        .width(Fill)
        .align_x(dir::start())
        .align_y(Alignment::End)
        .padding(Padding::ZERO.bottom(pad))
        .into()
}

/// A section heading's role (the canvas's 17 px semibold; the kit's nearest, 16 px).
pub(crate) const SECTION_HEAD: Role = Role::PAGE_TITLE;

/// The plain tile (the kind's glyph, or nothing while a photo loads), dimmed by `opacity`.
pub(crate) fn blank<'a>(
    w: f32,
    h: f32,
    opacity: f32,
    inner: Element<'a, Message>,
) -> Element<'a, Message> {
    container(inner)
        .center_x(w)
        .center_y(h)
        .style(move |_| container::Style {
            background: Some(
                iced::Color {
                    a: c().hover.a * opacity,
                    ..c().hover
                }
                .into(),
            ),
            border: Border::default().rounded(m::TILE_RADIUS),
            ..container::Style::default()
        })
        .into()
}

/// One tile: the thumbnail cropped to the tile (or the kind's placeholder), a video's `▶ 0:42`
/// pill at its bottom end, dimmed while its root is offline; a press (or Enter) opens it.
#[allow(clippy::too_many_arguments)]
pub(super) fn tile<'a>(
    state: &'a State,
    item: u32,
    w: f32,
    h: f32,
    from: From,
    label: bool,
    pill: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let lib = &state.library;
    let Some(cat) = lib.catalog.as_ref() else {
        return Space::new().width(w).height(h).into();
    };
    let it = &cat.items[item as usize];
    let pic_h = if label { h - library::FOLDER.label } else { h };
    let dim = lib.offline(item);
    let opacity = if dim { 0.4 } else { 1.0 };
    let pic: Element<'a, Message> = match lib.thumbs.peek(&it.id) {
        Some(Thumb::Picture {
            handle,
            w: tw,
            h: th,
            ..
        }) => {
            let tile_a = w / pic_h.max(1.0);
            let thumb_a = *tw as f32 / (*th).max(1) as f32;
            let fade = lib.thumb_alpha(&it.id);
            let img = media::picture(handle.clone())
                .width(w)
                .height(pic_h)
                .border_radius(m::TILE_RADIUS)
                .opacity(opacity * fade);
            let img: Element<'a, Message> = match ((thumb_a - tile_a) / tile_a).abs() < 0.03 {
                // a justified tile has the thumbnail's own aspect: drawn as it is
                true => img.content_fit(iced::ContentFit::Fill).into(),
                // a square cell: cropped to it in a layer of its own (the CPU renderer ignores
                // an image's own clip; `media::cover`'s note)
                false => media::clip(img.content_fit(iced::ContentFit::Cover)),
            };
            match fade < 1.0 {
                // arriving (AC-MR-6): the picture comes up over the plain tile
                true => stack![blank(w, pic_h, opacity, Space::new().into()), img].into(),
                false => img,
            }
        }
        _ => {
            let glyph = match it.kind {
                Kind::Video => Some(Icon::Film),
                Kind::Audio => Some(Icon::Music),
                // (a photo still loading: the plain tile, no glyph flashing by)
                Kind::Image => {
                    matches!(lib.thumbs.peek(&it.id), Some(Thumb::None)).then_some(Icon::Picture)
                }
            };
            let inner: Element<'a, Message> = match glyph {
                Some(g) => icon::icon(g, 22.0).color(c().text_muted).into(),
                None => Space::new().into(),
            };
            blank(w, pic_h, opacity, inner)
        }
    };
    // (hover: the picture zooms inside its still frame, a soft outline and, for a video or a track,
    // a play icon fade in: `Look::MEDIA`, AC-CH-3; a still tile of a gliding reflow has no hover)
    let key = Key::of(it);
    let pic: Element<'a, Message> = {
        // (the selection's marks: the outline, the ring and the check; a press on the disc is the
        // tile's own toggle; a year card's cover has none, and Tiny only the outline)
        let selecting = state.select.active();
        let r = lucidra_kit::anim::Reactive::new(pic, lucidra_kit::anim::Look::MEDIA)
            .radius(m::TILE_RADIUS)
            .posed_if(state.select.posed(&key).then_some(1.0))
            .pick(lucidra_kit::anim::Pick {
                selecting,
                selected: selecting && state.select.has(&key),
                ring: pill && from != From::Cover,
                press: Message::Select(crate::select::Msg::Check(item, key, from)),
            });
        match it.kind {
            Kind::Image => r.into(),
            Kind::Video | Kind::Audio => r.play().into(),
        }
    };
    // (every level but Tiny; the pill fits its tile by its own width: `pill::Pill`)
    let len =
        (pill && it.kind == Kind::Video && it.duration_ms > 0).then(|| duration(it.duration_ms));
    // (beside the server sign, which stands at the other end of the same line)
    let sign = pill && cat.is_remote(item);
    let room = if sign { w - SERVER_SIGN } else { w };
    let form = len
        .as_ref()
        .map_or(Pill::None, |l| Pill::fit(room, pic_h, l.chars().count()));
    let pic: Element<'a, Message> = match len {
        Some(len) if form != Pill::None => {
            let label = text::text(Role::META_STRONG, len).color(m::ON_GLASS);
            let pill = media::glass_pill(match form {
                Pill::Full => row![icon::icon(Icon::Play, 10.0).color(m::ON_GLASS), label]
                    .spacing(4)
                    .align_y(Center)
                    .into(),
                _ => Element::from(label),
            });
            stack![
                pic,
                container(pill)
                    .width(w)
                    .height(pic_h)
                    .align_x(dir::end())
                    .align_y(Alignment::End)
                    .padding(form.margin())
            ]
            .into()
        }
        _ => pic,
    };
    // (a server's item wears a small server sign at the bottom start; the design's "source badge")
    let pic: Element<'a, Message> = match sign {
        true => stack![
            pic,
            container(media::glass_pill(icon::icon(Icon::Server, 11.0)))
                .width(w)
                .height(pic_h)
                .align_x(dir::start())
                .align_y(Alignment::End)
                .padding(6)
        ]
        .into(),
        false => pic,
    };
    // (a favourite wears a small heart at the top end, on glass like the video's pill; the
    // Tiny level has no badges; AC-FAV-1)
    let pic: Element<'a, Message> = match it.favorite && pill {
        true => stack![
            pic,
            container(media::glass_pill(
                lucidra_kit::floating_toolbar::glyph_filled(Icon::Heart, 12.0)
            ))
            .width(w)
            .height(pic_h)
            .align_x(dir::end())
            .align_y(Alignment::Start)
            .padding(6)
        ]
        .into(),
        false => pic,
    };
    let content: Element<'a, Message> = match label {
        true => column![
            pic,
            container(
                text::own(Role::LABEL, it.name.to_string_lossy().into_owned())
                    .wrapping(iced::widget::text::Wrapping::None)
            )
            .width(w)
            .height(library::FOLDER.label)
            .clip(true)
            .align_x(dir::start())
            .align_y(Alignment::End)
        ]
        .into(),
        false => pic,
    };
    let name = it.name.to_string_lossy();
    let what = match it.kind {
        Kind::Image => s.l_photo_tile,
        Kind::Video => s.l_video_tile,
        Kind::Audio => s.l_audio_tile,
    };
    let b = button(content)
        .padding(0)
        .width(w)
        .height(h)
        .style(|_, _| button::Style::default());
    // (the tile's frame never moves on hover or press: only its picture zooms, above)
    // (every grid's tile sends `Message::Tile`: the one place a press is decided; its keys while
    // it has the focus: the arrows, Space, Enter, Delete, Esc)
    let stop = focus::press(b, m::TILE_RADIUS, Some(Message::Tile(item, key, from))).keys(
        move |k, mods| {
            crate::select::Act::of(k, mods)
                .map(|a| Message::Select(crate::select::Msg::Key(item, key, from, a)))
        },
    );
    // (only the keyboard's tile has an id: the arrows move the focus to it)
    let stop = match state.select.cursor() == Some(key) {
        true => stop.id(key.tile_id()),
        false => stop,
    };
    // (flow 7 §3.4: the tile's menu; while it is open the tile wears the board's 2 px accent
    // ring, AC-CTX-3)
    let id = it.id;
    let stop = lucidra_kit::context_menu::area(stop, false, move |at, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::Tile {
                item,
                id,
                file: it.file,
                from,
            },
            at,
            key,
        ))
    });
    let targeted = state.ctx.as_ref().is_some_and(
        |m| matches!(m.place, crate::context::Place::Tile { item: i, .. } if i == item),
    );
    let stop: Element<'a, Message> = match targeted {
        true => stack![
            stop,
            container(Space::new().width(w).height(h)).style(|_| container::Style {
                border: Border::default()
                    .rounded(m::TILE_RADIUS)
                    .width(2.0)
                    .color(c().accent),
                ..container::Style::default()
            })
        ]
        .into(),
        false => stop,
    };
    lucidra_kit::tooltip::tip(
        stop,
        i18n::fmt(what, &[&name]),
        iced::widget::tooltip::Position::Bottom,
    )
}
