// SPDX-License-Identifier: GPL-3.0-or-later
//! The Folders page: tree, rows, side and grid.

use super::*;
use crate::view::sort;
use iced::widget::column;
use lucidra_core::sorting::SortPage;

/// Folders (AC-LIB-11): the tree as on disk, the chosen folder's breadcrumb, line, subfolders and
/// grid.
pub fn folders<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = s.folders;
    if lib.loading() {
        return waiting(title);
    }
    if lib.empty() {
        return empty(state, title, s);
    }
    let Some(cat) = lib.catalog.as_ref() else {
        return empty(state, title, s);
    };
    let tree = tree(state, s);
    let side: Element<'a, Message> = match lib.folder.filter(|d| (*d as usize) < cat.dirs.len()) {
        Some(dir) => folder_side(state, s, dir),
        None => Space::new().width(Fill).into(),
    };
    let divider = container(Space::new().width(1).height(Fill))
        .style(|_| container::Style::default().background(c().divider));
    let body = dir::row([tree, divider.into(), side]).height(Fill).into();
    let end = lib.folder.map(Which::Folder).map(|w| {
        crate::select::view::head_end(state, s, w, || {
            let (_, room) = head_room(state, title, 0.0);
            crate::view::sort::chip(state, s, SortPage::Folders, room)
        })
    });
    page(title, end, body)
}

/// What a library folder is called: its name, or its server's.
pub(super) fn root_name(state: &State, root: &std::path::Path) -> String {
    match state.server_name(root) {
        Some(name) => name.to_string(),
        None => root
            .file_name()
            .map_or_else(|| root.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned(),
    }
}

/// The tree column: per root a heading (name, path, Offline / Online), its folders (open ones
/// show their children), **+ Add folder** at the bottom.
/// The page is too narrow for the tree and a folder side by side at their full size.
fn narrow(state: &State) -> bool {
    state.content_width() < 640.0
}

pub(super) fn tree<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let mut col = column![].spacing(2).width(Fill);
    for (ri, root) in cat.roots.iter().enumerate() {
        let st = lib.states.get(&root.id).copied();
        let offline = st == Some(RootState::Offline);
        let server = lucidra_core::remote::source_of(&root.path).and_then(|id| state.server(&id));
        let name = root_name(state, &root.path);
        // (a server's own path is Nyra's number for it: its kind says more)
        let place = match server {
            Some(server) => crate::servers::kind_name(server.kind).to_string(),
            None => root.path.to_string_lossy().into_owned(),
        };
        let badge: Element<'a, Message> = match offline {
            true => status_pill(s.l_offline, fixed::WARN, true),
            false => status_pill(s.l_online, fixed::SUCCESS, false),
        };
        let head = dir::row([
            column![
                text::own(Role::CARD_HEADING, name).color(if offline {
                    c().text_sub
                } else {
                    c().text
                }),
                text::own(Role::META, place).color(c().text_muted),
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            badge,
        ])
        .align_y(Center)
        .padding(Padding {
            top: if ri == 0 { 4.0 } else { 14.0 },
            right: 8.0,
            bottom: 6.0,
            left: 8.0,
        });
        let rd = cat.root_dirs[ri];
        // (flow 7 §3.6: the root's heading opens the root's menu; mouse only, as the heading
        // is not a focus stop — its rows are)
        col = col.push(lucidra_kit::context_menu::area(
            head,
            true,
            move |at, key| {
                // (its path is built only now, on the right-click)
                Message::Ctx(match crate::context::Place::folder(cat, rd) {
                    Some(place) => crate::context::Msg::Open(place, at, key),
                    None => crate::context::Msg::Nothing,
                })
            },
        ));
        let (rows, n) = folder_rows(state, rd, 0, offline);
        if n > 0 {
            col = col.push(rows);
        }
        // a root with media of its own (no subfolder holds them): the root's own row
        if !cat.dirs[rd as usize].items.is_empty() {
            col = col.push(tree_row(state, rd, 0, offline));
        }
    }
    let list = scroll(container(col).padding([8.0, 8.0])).height(Fill);
    let add = container(setting_row::action(
        s.l_add_folder_btn,
        lucidra_kit::button::Kind::Elevated,
        Some(lm(Msg::PickFolder)),
    ))
    .padding(12);
    // (in a narrow window the folder's own side keeps some room)
    let width = if narrow(state) { 210.0 } else { TREE_W };
    column![list, add].width(width).height(Fill).into()
}

/// The rows of `d`'s subfolders at `depth`, each open one followed by its own (an `Expand` by
/// height: the rows grow and shrink, the ones below follow), and how many rows there are.
pub(super) fn folder_rows<'a>(
    state: &'a State,
    d: u32,
    depth: u16,
    offline: bool,
) -> (Element<'a, Message>, usize) {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let mut col = column![].spacing(TREE_GAP).width(Fill);
    let mut rows = 0;
    for &child in &cat.dirs[d as usize].children {
        col = col.push(tree_row(state, child, depth, offline));
        rows += 1;
        let x = lib.tree_x.get(&child);
        // (closed at rest: not there; closing: there until it has shut)
        if !lib.open_dirs.contains(&child) && !x.is_some_and(|x| x.moving(state.now)) {
            continue;
        }
        let (sub, n) = folder_rows(state, child, depth + 1, offline);
        if n > 0 {
            rows += n;
            col = col.push(match x {
                Some(x) => x.height(
                    state.now,
                    n as f32 * (TREE_ROW_H + TREE_GAP) - TREE_GAP,
                    sub,
                ),
                None => sub,
            });
        }
    }
    (col.into(), rows)
}

/// A tree row's height, and the gap under it (the rows of a subfolder list are this far apart).
pub(super) const TREE_ROW_H: f32 = 30.0;
pub(super) const TREE_GAP: f32 = 2.0;

/// A round status pill (`Offline` amber with a warning glyph, `Online` green with a dot).
pub(super) fn status_pill<'a>(
    label: &'a str,
    tone: iced::Color,
    warn: bool,
) -> Element<'a, Message> {
    let mark: Element<'a, Message> = match warn {
        true => icon::icon(Icon::TriangleAlert, 11.0).color(tone).into(),
        false => lucidra_kit::chip::dot(tone),
    };
    let inner = dir::row([
        mark,
        text::text(Role::META_STRONG, label).color(tone).into(),
    ])
    .spacing(4)
    .align_y(Center);
    container(inner)
        .padding([2.0, 8.0])
        .style(move |_| container::Style {
            background: warn.then(|| iced::Color { a: 0.12, ..tone }.into()),
            border: Border::default()
                .rounded(radius::FULL)
                .width(if warn { 1.0 } else { 0.0 })
                .color(iced::Color { a: 0.5, ..tone }),
            ..container::Style::default()
        })
        .into()
}

/// A folder's row in the tree: ▸ / ▾ (when it has subfolders), its name, its count.
pub(super) fn tree_row<'a>(
    state: &'a State,
    d: u32,
    depth: u16,
    offline: bool,
) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let dir_ = &cat.dirs[d as usize];
    let chosen = lib.folder == Some(d);
    let open = lib.open_dirs.contains(&d);
    let chevron: Element<'a, Message> = match dir_.children.is_empty() {
        true => Space::new().width(16).into(),
        false => {
            let g = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight.directed()
            };
            mouse_area(container(icon::icon(g, 12.0).color(c().text_muted)).center(16))
                .on_press(lm(Msg::Toggle(d))) // mouse only: Enter on the row opens the folder
                .into()
        }
    };
    let name = match dir_.parent {
        Some(_) => dir_.name.to_string_lossy().into_owned(),
        None => "·".to_string(),
    };
    let ink = if offline { c().text_muted } else { c().text };
    let line = dir::row([
        Space::new().width(f32::from(depth) * 16.0).into(),
        chevron,
        icon::icon(Icon::Folder, 13.0).color(c().text_muted).into(),
        text::own(Role::NOTE, name).color(ink).width(Fill).into(),
        text::sub(Role::META, group(u64::from(dir_.total))).into(),
    ])
    .spacing(8)
    .align_y(Center)
    .height(TREE_ROW_H)
    .padding([0.0, 8.0]);
    let b = button(line)
        .padding(0)
        .width(Fill)
        .style(move |_, status| button::Style {
            background: match (chosen, status) {
                (true, _) => Some(c().accent_soft.into()),
                (false, button::Status::Hovered) => Some(c().hover.into()),
                _ => None,
            },
            border: Border::default().rounded(radius::MENU),
            text_color: c().text,
            ..button::Style::default()
        });
    // (flow 7 §3.6: a folder's menu; a root's has Rescan and Remove folder from library…)
    lucidra_kit::context_menu::area(
        focus::press(b, radius::MENU, Some(lm(Msg::Select(d)))),
        true,
        move |at, key| {
            // (its path is built only now, on the right-click)
            Message::Ctx(match crate::context::Place::folder(cat, d) {
                Some(place) => crate::context::Msg::Open(place, at, key),
                None => crate::context::Msg::Nothing,
            })
        },
    )
}

/// The chosen folder's side: breadcrumb, `86 items · 1.4 GB · Date taken ↓`, subfolder chips and
/// its own items in a square grid.
pub(super) fn folder_side<'a>(
    state: &'a State,
    s: &'static Strings,
    d: u32,
) -> Element<'a, Message> {
    let lib = &state.library;
    let cat = lib.catalog.as_ref().expect("checked by the caller");
    let trail = cat.trail(d);
    let mut crumbs: Vec<Element<'a, Message>> = Vec::new();
    for (k, &t) in trail.iter().enumerate() {
        let x = &cat.dirs[t as usize];
        let name = match x.parent {
            Some(_) => x.name.to_string_lossy().into_owned(),
            None => root_name(state, &cat.roots[x.root as usize].path),
        };
        if k > 0 {
            crumbs.push(
                icon::icon(Icon::ChevronRight.directed(), 11.0)
                    .color(c().text_muted)
                    .into(),
            );
        }
        let last = k + 1 == trail.len();
        let role = if last { Role::CARD_HEADING } else { Role::NOTE };
        let label = text::own(role, name).color(if last { c().text } else { c().text_sub });
        crumbs.push(
            mouse_area(label)
                .on_press(lm(Msg::Select(t))) // mouse only: the tree is the keyboard's way
                .into(),
        );
    }
    let dir_ = &cat.dirs[d as usize];
    let info = format!(
        "{} · {} · {}",
        items(dir_.items.len(), s),
        bytes(dir_.bytes, s),
        sort::key_words(lib.sort(SortPage::Folders).key, s)
    );
    let crumbs = dir::row(crumbs).spacing(6).align_y(Center).width(Fill);
    let quiet = c().text_sub;
    // (too narrow for both on one line: the one stood on the other)
    let head: Element<'a, Message> = match narrow(state) {
        true => column![
            container(crumbs).clip(true),
            text::line(Role::META, &info, quiet)
        ]
        .spacing(4)
        .align_x(dir::start())
        .into(),
        false => dir::row([crumbs.into(), text::sub(Role::META, info).into()])
            .align_y(Center)
            .spacing(12)
            .into(),
    };
    let chips: Vec<Element<'a, Message>> = dir_
        .children
        .iter()
        .map(|&k| {
            let x = &cat.dirs[k as usize];
            let label = format!(
                "{} · {}",
                x.name.to_string_lossy(),
                group(u64::from(x.total))
            );
            lucidra_kit::chip::action(label, lm(Msg::Select(k)))
        })
        .collect();
    let mut col = column![head].spacing(14).width(Fill);
    if !chips.is_empty() {
        // ponytail: wrapped chips flow left to right in Arabic too (iced's wrapping row); a
        // mirrored wrap needs a kit `dir` wrapping row.
        col = col.push(iced::widget::Row::with_children(chips).spacing(8).wrap());
    }
    let which = Which::Folder(d);
    let grid = responsive(move |size| folder_grid(state, s, which, size));
    col = col.push(grid);
    container(col)
        .padding(Padding {
            top: 4.0,
            right: PAD_X,
            bottom: 0.0,
            left: PAD_X,
        })
        .width(Fill)
        .height(Fill)
        .into()
}

pub(super) fn folder_grid<'a>(
    state: &'a State,
    s: &'static Strings,
    which: Which,
    size: Size,
) -> Element<'a, Message> {
    let lib = &state.library;
    let grid_w = (size.width - BAR_ROOM).max(120.0);
    let shape = Shape::from(GridLayout::Square);
    let grid = lib.layout(which, grid_w, shape);
    let bottom = state.clearance().max(16.0);
    let (y, h) = lib.viewport(which, grid.height + bottom, size.height);
    let rows = virtual_rows(state, s, &grid, which, shape, y, h);
    let area = scroll(container(rows).padding(Padding {
        top: 0.0,
        right: if dir::rtl() { 0.0 } else { BAR_ROOM },
        bottom,
        left: if dir::rtl() { BAR_ROOM } else { 0.0 },
    }))
    .id(library::FOLDER_ID)
    .on_scroll(move |v| {
        lm(Msg::Scrolled(
            which,
            v.absolute_offset().y,
            v.bounds().height,
            (v.bounds().width - BAR_ROOM).max(120.0),
        ))
    })
    .width(Fill)
    .height(Length::Fill);
    crate::select::view::sweepable(state, which, area)
}
