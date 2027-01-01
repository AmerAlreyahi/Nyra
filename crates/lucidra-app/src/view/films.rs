// SPDX-License-Identifier: GPL-3.0-or-later
//! The Films page (docs/specs/films.md, `design/canvas/source-filter`, "Films and series"): what was left half way, then
//! every film and series by its poster; a series' page has its seasons and episodes. Pure.
use iced::widget::{Space, button, column, container, responsive, stack};
use iced::{Alignment, Border, Center, ContentFit, Element, Fill, Padding, Size};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::tokens::media as m;
use lucidra_kit::{dir, focus, media, segmented, text};
use lucidra_library::films::Film;
use lucidra_library::{Catalog, Item};

use super::library::{PAD_X, plural};
use crate::app::{Message, State};
use crate::context::Place;
use crate::i18n::{self, Strings};
use crate::library::films_page::{
    Entry, FILMS_ID, FilmMsg, GAP, Going, Kinds, Plan, Season, seasons,
};
use crate::library::{self, From, Msg, Thumb};
use crate::route::Route;

fn msg(m: FilmMsg) -> Message {
    Message::Library(Msg::Films(m))
}

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = Route::Films.title(s);
    let open = Some(super::link::open_button(s));
    let Some(cat) = lib.catalog.as_ref() else {
        return super::library::page(title, open, Space::new().width(Fill).height(Fill).into());
    };
    if cat.films.is_empty() {
        let empty = empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Clapperboard,
            headline: s.fm_none,
            body: s.fm_none_d,
            primary: None,
            secondary: None,
            keys: &[],
        }));
        return super::library::page(title, open, empty);
    }
    if let Some(e) = lib.films.series(&cat.films) {
        return series(state, s, cat, e);
    }
    let grid = responsive(move |size| grid(state, s, cat, size)).into();
    let body: Element<'a, Message> = match lib.films.both() {
        true => column![chips(state, s), grid].into(),
        false => grid,
    };
    super::library::page(title, open, body)
}

fn chips<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let all = [
        (Kinds::All, s.fm_all),
        (Kinds::Films, s.fm_films),
        (Kinds::Series, s.fm_series),
    ];
    let now = state.library.films.kind;
    let (from, k) = crate::lively::thumb(state, crate::lively::Pick::FilmKind, &all, now);
    let chips = segmented::filters(&all, now, from, k, |k| msg(FilmMsg::Kind(k)));
    container(chips)
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, PAD_X])
        .into()
}

fn head<'a>(words: &'a str) -> Element<'a, Message> {
    super::music::covers::head(words)
}

fn row<'a>(tiles: Vec<Element<'a, Message>>, pitch: f32) -> Element<'a, Message> {
    container(dir::row(tiles).spacing(GAP))
        .width(Fill)
        .align_x(dir::start())
        .height(pitch)
        .into()
}

fn grid<'a>(
    state: &'a State,
    s: &'static Strings,
    cat: &'a Catalog,
    size: Size,
) -> Element<'a, Message> {
    let films = &state.library.films;
    let width = (size.width - 2.0 * PAD_X).max(1.0);
    let plan = Plan::of(width, !films.going.is_empty());
    let mut col = column![].width(Fill);
    if plan.going {
        let tiles = films
            .going
            .iter()
            .take(plan.wide_cols)
            .map(|g| going(state, s, cat, g, plan.wide));
        col = col
            .push(head(s.fm_going))
            .push(row(tiles.collect(), plan.wide_pitch()));
    }
    col = col.push(head(match films.kind {
        Kinds::All if films.both() => s.fm_both,
        Kinds::Films => s.fm_films,
        Kinds::Series => s.fm_series,
        Kinds::All if films.entries.iter().any(|e| e.series) => s.fm_series,
        Kinds::All => s.fm_films,
    }));
    let shown: Vec<&Entry> = films.shown().collect();
    let rows = plan.rows(films.scroll.0, size.height, shown.len());
    let all = shown.len().div_ceil(plan.cols);
    let after = all - rows.end;
    col = col.push(Space::new().height(rows.start as f32 * plan.pitch()));
    for r in rows {
        let some = shown.iter().skip(r * plan.cols).take(plan.cols);
        let tiles = some.map(|e| poster(state, s, cat, e, plan.poster));
        col = col.push(row(tiles.collect(), plan.pitch()));
    }
    let bottom = state.clearance().max(24.0);
    col = col.push(Space::new().height(after as f32 * plan.pitch() + bottom));
    scroll(col.into())
}

fn scroll<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    lucidra_kit::scroll::scroll(container(content).padding(Padding::ZERO.left(PAD_X).right(PAD_X)))
        .id(FILMS_ID)
        .on_scroll(|v| msg(FilmMsg::Scrolled(v.absolute_offset().y, v.bounds().height)))
        .width(Fill)
        .height(Fill)
        .into()
}

/// The picture of `item`, filling `w` × `h`; until it is there, the page's glyph.
fn picture<'a>(state: &'a State, it: &Item, (w, h): (f32, f32)) -> Element<'a, Message> {
    let lib = &state.library;
    match lib.thumbs.peek(&it.id) {
        Some(Thumb::Picture { handle, .. }) => {
            let img = media::picture(handle.clone())
                .width(w)
                .height(h)
                .border_radius(m::TILE_RADIUS)
                .opacity(lib.thumb_alpha(&it.id))
                .content_fit(ContentFit::Cover);
            let ground = super::library::blank(w, h, 1.0, Space::new().into());
            stack![ground, media::clip(img)].into()
        }
        _ => {
            let glyph = icon::icon(Icon::Film, 24.0).color(c().text_muted);
            super::library::blank(w, h, 1.0, glyph.into())
        }
    }
}

/// How long, as "1 h 52 min".
pub(super) fn length(ms: u32, s: &Strings) -> Option<String> {
    let min = (ms + 30_000) / 60_000;
    match (min / 60, min % 60) {
        (0, 0) => None,
        (0, m) => Some(i18n::fmt(s.minutes, &[&m])),
        (h, m) => Some(i18n::fmt(s.hours_minutes, &[&h, &m])),
    }
}

fn number(f: &Film, s: &Strings) -> Option<String> {
    f.episode
        .map(|(season, e)| i18n::fmt(s.fm_number, &[&season, &e]))
}

fn sign<'a>(
    glyph: Icon,
    (w, h): (f32, f32),
    at: iced::alignment::Horizontal,
    up: bool,
) -> Element<'a, Message> {
    container(media::glass_pill(icon::icon(glyph, 11.0)))
        .width(w)
        .height(h)
        .align_x(at)
        .align_y(if up { Alignment::Start } else { Alignment::End })
        .padding(6)
        .into()
}

/// A tile: a picture, its marks, two lines under it; a press does `press`, a right-click has the film's menu.
fn tile<'a>(
    state: &'a State,
    pic: Element<'a, Message>,
    (w, h): (f32, f32),
    words: (&str, String),
    press: Message,
    menu: Option<(u32, &Item)>,
) -> Element<'a, Message> {
    let pic = lucidra_kit::anim::Reactive::new(pic, lucidra_kit::anim::Look::MEDIA)
        .radius(m::TILE_RADIUS)
        .play();
    let b = button(pic)
        .padding(0)
        .width(w)
        .height(h)
        .style(|_, _| button::Style::default());
    let stop = focus::press(b, m::TILE_RADIUS, Some(press));
    let pic: Element<'a, Message> = match menu {
        Some((item, it)) => {
            let (id, file) = (it.id, it.file);
            lucidra_kit::context_menu::area(stop, false, move |at, key| {
                let place = Place::Tile {
                    item,
                    id,
                    file,
                    from: From::Timeline,
                };
                Message::Ctx(crate::context::Msg::Open(place, at, key))
            })
        }
        None => stop.into(),
    };
    let targeted = menu.is_some_and(|(i, _)| {
        let open = state.ctx.as_ref().map(|m| &m.place);
        matches!(open, Some(Place::Tile { item, .. }) if *item == i)
    });
    let ring = container(Space::new().width(w).height(h)).style(move |_| container::Style {
        border: Border::default()
            .rounded(m::TILE_RADIUS)
            .width(if targeted { 2.0 } else { 0.0 })
            .color(c().accent),
        ..container::Style::default()
    });
    let lines = column![
        text::line(Role::ROW_TITLE, words.0, c().text),
        text::line(Role::META, &words.1, c().text_sub),
    ]
    .spacing(2)
    .width(w);
    column![stack![pic, ring], Space::new().height(8), lines]
        .width(w)
        .into()
}

fn poster<'a>(
    state: &'a State,
    s: &'static Strings,
    cat: &'a Catalog,
    e: &Entry,
    size: (f32, f32),
) -> Element<'a, Message> {
    let f = &cat.films[e.films.start];
    let it = &cat.items[f.item as usize];
    let shown = &cat.items[f.poster.unwrap_or(f.item) as usize];
    let mut layers = vec![picture(state, shown, size)];
    if cat.is_remote(f.item) {
        layers.push(sign(Icon::Server, size, dir::start(), false));
    }
    let seen = cat.films[e.films.clone()].iter().all(|f| f.seen);
    if seen {
        layers.push(sign(Icon::Check, size, dir::end(), true));
    }
    let pic = stack(layers).into();
    if e.series {
        let n = seasons(&cat.films[e.films.clone()]).len();
        let n = plural(
            n,
            [
                s.fm_seasons_one,
                s.fm_seasons_two,
                s.fm_seasons_few,
                s.fm_seasons_many,
            ],
        );
        let sub = format!("{} · {n}", s.fm_one_series);
        return tile(
            state,
            pic,
            size,
            (&f.title, sub),
            msg(FilmMsg::Open(f.title.clone())),
            None,
        );
    }
    let year = (f.year > 0).then(|| f.year.to_string());
    let sub: Vec<String> = year.into_iter().chain(length(it.duration_ms, s)).collect();
    let play = msg(FilmMsg::Play(f.item, it.id));
    tile(
        state,
        pic,
        size,
        (&f.title, sub.join(" · ")),
        play,
        Some((f.item, it)),
    )
}

/// How much of a film was seen, at the foot of its picture.
fn bar<'a>(share: f32, (w, h): (f32, f32)) -> Element<'a, Message> {
    let line = |w: f32, colour| {
        container(Space::new().width(w).height(4)).style(move |_| container::Style {
            background: Some(iced::Color::into(colour)),
            border: Border::default().rounded(2),
            ..container::Style::default()
        })
    };
    let room = w - 20.0;
    let under = line(room, m::ON_GLASS.scale_alpha(0.4));
    let done = container(line((room * share).max(4.0), c().accent))
        .width(room)
        .align_x(dir::start());
    container(stack![under, done])
        .width(w)
        .height(h)
        .align_x(Center)
        .align_y(Alignment::End)
        .padding(10)
        .into()
}

fn going<'a>(
    state: &'a State,
    s: &'static Strings,
    cat: &'a Catalog,
    g: &Going,
    size: (f32, f32),
) -> Element<'a, Message> {
    let f = &cat.films[g.film];
    let it = &cat.items[f.item as usize];
    let pic = stack![picture(state, it, size), bar(g.share, size)].into();
    let name = match number(f, s) {
        Some(n) => format!("{} · {n}", f.title),
        None => f.title.to_string(),
    };
    let left = length(g.left * 60_000, s).unwrap_or_default();
    let left = i18n::fmt(s.fm_left, &[&left]);
    tile(
        state,
        pic,
        size,
        (&name, left),
        msg(FilmMsg::Play(f.item, it.id)),
        Some((f.item, it)),
    )
}

const BIG: (f32, f32) = (200.0, 300.0);
const STILL: (f32, f32) = (132.0, 74.0);
const EPISODE: f32 = 86.0;

fn series<'a>(
    state: &'a State,
    s: &'static Strings,
    cat: &'a Catalog,
    e: Entry,
) -> Element<'a, Message> {
    let view = &state.library.films;
    let first = &cat.films[e.films.start];
    let next = &cat.films[view.next(&cat.films, &e)];
    let all = &cat.films[e.films];
    let of = seasons(all);
    let counts = format!(
        "{} · {}",
        plural(
            of.len(),
            [
                s.fm_seasons_one,
                s.fm_seasons_two,
                s.fm_seasons_few,
                s.fm_seasons_many
            ]
        ),
        plural(
            all.len(),
            [s.fm_eps_one, s.fm_eps_two, s.fm_eps_few, s.fm_eps_many]
        ),
    );
    let go = lucidra_kit::button::button(
        text::own(
            Role::ROW_TITLE,
            i18n::fmt(s.fm_go_on, &[&number(next, s).unwrap_or_default()]),
        )
        .color(lucidra_kit::themes::on(c().accent)),
        lucidra_kit::button::Kind::Accent,
        Some(msg(FilmMsg::Play(
            next.item,
            cat.items[next.item as usize].id,
        ))),
    );
    let mut bar = vec![container(go).width(190).into()];
    if of.len() > 1 {
        bar.push(switch(state));
    }
    let bar = dir::row(bar).spacing(14).align_y(Center).wrapped(10.0);
    let words = column![text::sub(Role::ROW_DESC, counts), bar]
        .spacing(14)
        .width(Fill)
        .align_x(dir::start());
    let shown = all
        .iter()
        .filter(|f| f.episode.is_some_and(|e| e.0 == view.season));
    let list = shown.fold(
        column![words, Space::new().height(8)].width(Fill),
        |col, f| col.push(episode(state, s, cat, f)),
    );
    let shown = &cat.items[first.poster.unwrap_or(first.item) as usize];
    // (a narrow window: the episodes have the room)
    let big = (state.content_width() >= 640.0).then(|| picture(state, shown, BIG));
    let body = dir::row(big.into_iter().chain([list.into()])).spacing(32);
    let body = container(body).padding(Padding::ZERO.top(8.0).bottom(state.clearance().max(24.0)));
    let back = super::music::detail::back(s, msg(FilmMsg::Close));
    super::library::page(
        &first.title,
        None,
        column![back, scroll(body.into())].into(),
    )
}

/// The seasons: a switch while they fit in one, else a list that opens.
fn switch<'a>(state: &'a State) -> Element<'a, Message> {
    let view = &state.library.films;
    let now = Season(view.season);
    if view.seasons.len() > 4 {
        let on = |n: Season| msg(FilmMsg::Season(n.0));
        let list = lucidra_kit::dropdown::dropdown(&view.seasons, Some(now), "", on);
        return container(list).width(170).into();
    }
    let of: Vec<(Season, &str)> = view
        .seasons
        .iter()
        .copied()
        .zip(view.names.iter().map(|n| &**n))
        .collect();
    segmented::inline(&of, now, now, 1.0, |n| msg(FilmMsg::Season(n.0)))
}

fn episode<'a>(
    state: &'a State,
    s: &'static Strings,
    cat: &'a Catalog,
    f: &'a Film,
) -> Element<'a, Message> {
    let it = &cat.items[f.item as usize];
    let n = f.episode.map_or(0, |e| e.1);
    let mut still = vec![picture(state, it, STILL)];
    let going = state
        .library
        .films
        .going
        .iter()
        .find(|g| cat.films[g.film].item == f.item);
    still.extend(going.map(|g| self::bar(g.share, STILL)));
    let name = match &f.name {
        Some(name) => name.to_string(),
        None => i18n::fmt(s.fm_episode, &[&n]),
    };
    let tick: Element<'a, Message> = match f.seen {
        true => icon::icon(Icon::Check, 16.0).color(c().accent).into(),
        false => Space::new().width(16).into(),
    };
    let row = dir::row([
        stack(still).into(),
        container(text::sub(Role::ROW_DESC, n.to_string()))
            .width(28)
            .align_x(Center)
            .into(),
        container(text::line(Role::ROW_TITLE, &name, c().text))
            .width(Fill)
            .into(),
        tick,
        text::sub(Role::META, length(it.duration_ms, s).unwrap_or_default()).into(),
    ])
    .spacing(14)
    .align_y(Center);
    let b = button(
        container(row)
            .center_y(Fill)
            .padding(Padding::ZERO.left(6.0).right(14.0)),
    )
    .padding(0)
    .width(Fill)
    .height(EPISODE)
    .style(|_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then(|| c().hover.into()),
        text_color: c().text,
        border: Border::default().rounded(m::TILE_RADIUS),
        ..button::Style::default()
    });
    let (item, id, file) = (f.item, it.id, it.file);
    let b = focus::press(b, m::TILE_RADIUS, Some(msg(FilmMsg::Play(item, id))));
    lucidra_kit::context_menu::area(b, false, move |at, key| {
        let place = Place::Tile {
            item,
            id,
            file,
            from: library::From::Timeline,
        };
        Message::Ctx(crate::context::Msg::Open(place, at, key))
    })
}
