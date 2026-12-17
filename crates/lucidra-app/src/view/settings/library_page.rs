// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Library page and its sources.

use super::*;
use iced::widget::column;

/// Settings › Library's Remove on a root: asks first, naming the folder, as the menu's "Remove
/// folder from library…" (owner 2026-12-12); its files stay on disk.
pub(crate) fn remove_root(id: i64) -> Message {
    Message::AskRemoveFolder(id)
}

/// Library (AC-LIB-1, AC-LIB-3, AC-LIB-6; canvas `SettingsModal-Library.dc.html` in this dialog's
/// layout): LIBRARY FOLDERS (each root: its tile, name, path, status line, Rescan and Remove; Add
/// folder… at the heading's end), Scanning (skip hidden and system folders), Storage (the
/// thumbnail cache's size and Clear).
pub(super) fn library<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    use crate::library::Msg as LibMsg;
    use crate::view::library::{group, items};
    use lucidra_kit::tokens::fixed;
    use lucidra_library::RootState;
    let lib = &state.library;
    let lm = Message::Library;
    // the folders: one row each
    let add = container(setting_row::action(
        s.l_add_folder,
        Kind::Accent,
        Some(lm(LibMsg::PickFolder)),
    ))
    .width(150);
    let mut folders = column![
        dir::row([
            container(text::text(H2, s.sec_library_folders))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            add.into()
        ])
        .align_y(Center)
        .padding(MARK_PAD)
    ]
    .spacing(4);
    let cat = lib.catalog.as_deref();
    let roots = cat.map_or(&[][..], |c| &c.roots[..]);
    if roots.is_empty() {
        folders = folders.push(lines(sub(DESC, s.l_no_folders)));
    }
    for (i, root) in roots.iter().enumerate() {
        let n = cat.map_or(0, |c| c.dirs[c.root_dirs[i] as usize].total as usize);
        let st = lib
            .states
            .get(&root.id)
            .copied()
            .unwrap_or(RootState::Online);
        let (dot, line) = match st {
            RootState::Scanning => {
                let p = lib.progress.as_ref().filter(|p| p.root == root.id);
                let (pct, done, found) = p.map_or((0, 0, 0), |p| {
                    ((p.share() * 100.0).round() as u32, p.done, p.found)
                });
                (
                    c().accent,
                    i18n::fmt(s.l_status_indexing, &[&pct, &group(done), &group(found)]),
                )
            }
            RootState::Queued => (c().text_muted, s.l_status_queued.to_string()),
            RootState::Offline => (fixed::WARN, i18n::fmt(s.l_status_offline, &[&items(n, s)])),
            RootState::Online if root.last_scan_at.is_none() => {
                (c().text_muted, s.l_status_new.to_string())
            }
            RootState::Online => (fixed::SUCCESS, i18n::fmt(s.l_status_ok, &[&items(n, s)])),
        };
        let name = root
            .path
            .file_name()
            .map_or_else(|| root.path.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned();
        let tile = container(icon::icon(Icon::Folder, 16.0).color(c().accent))
            .center(36)
            .style(|_| container::Style {
                background: Some(c().accent_soft.into()),
                border: Border::default().rounded(10),
                ..container::Style::default()
            });
        let words = column![
            dir::row([
                text::own(CHOICE, name).into(),
                text::own(DESC, root.path.to_string_lossy().into_owned())
                    .color(c().text_sub)
                    .into(),
            ])
            .spacing(6)
            .align_y(Center),
            dir::row([lucidra_kit::chip::dot(dot), sub(DESC, line).into(),])
                .spacing(6)
                .align_y(Center),
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
        let offline = st == RootState::Offline;
        let rescan = container(setting_row::action(
            s.l_rescan,
            Kind::Elevated,
            (!offline).then(|| lm(LibMsg::Rescan(root.id))),
        ))
        .width(90);
        let remove = container(setting_row::action(
            s.l_remove,
            Kind::Elevated,
            Some(remove_root(root.id)),
        ))
        .width(90);
        let row = dir::row([tile.into(), words.into(), rescan.into(), remove.into()])
            .spacing(12)
            .align_y(Center);
        if i > 0 {
            folders = folders.push(container(hairline()).padding([0.0, MARK_PAD]));
        }
        folders = folders.push(markable(
            row,
            if i == 0 {
                marked_by(mark, Spot::LibraryFolders)
            } else {
                0.0
            },
        ));
    }
    if let Some(r) = &lib.refusal {
        folders = folders.push(
            container(
                dir::row([
                    icon::icon(Icon::TriangleAlert, 13.0)
                        .color(fixed::WARN)
                        .into(),
                    sub(DESC, crate::view::library::refusal(r, s)).into(),
                ])
                .spacing(8)
                .align_y(Center),
            )
            .padding(MARK_PAD),
        );
    }
    let line = |name: &'a str, desc: String, control: Element<'a, Message>, spot: Spot| {
        markable(
            dir::row([
                column![text::text(CHOICE, name), lines(sub(DESC, desc))]
                    .spacing(2)
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                control,
            ])
            .spacing(16)
            .align_y(Center),
            marked_by(mark, spot),
        )
    };
    let l = &state.settings.library;
    let skip = line(
        s.skip_hidden,
        s.skip_hidden_d.to_string(),
        container(segmented::boolean(
            s.skip_hidden,
            [s.off, s.on],
            l.skip_hidden,
            move |on| Message::Library(LibMsg::SkipHidden(on)),
        ))
        .width(56)
        .into(),
        Spot::SkipHidden,
    );
    let used = lib
        .cache_used
        .map_or_else(|| "…".to_string(), |n| crate::view::library::bytes(n, s));
    let cap = i18n::fmt(s.gb_n, &[&l.thumb_cache_gb]);
    let sizes: Vec<(u8, &'static str)> = lucidra_core::settings::Library::CACHE_GB
        .iter()
        .map(|&g| (g, GB_LABELS[g.trailing_zeros() as usize]))
        .collect();
    let cache_desc = dir::row([
        sub(DESC, i18n::fmt(s.thumb_cache_d, &[&used, &cap])).into(),
        sub(DESC, "\u{a0}·\u{a0}").into(),
        // (the canvas's underlined "Clear": a quiet text button, as wide as its word)
        focus::press(
            button(text::text(DESC, s.l_clear).color(c().accent))
                .padding(0)
                .style(|_, _| button::Style::default()),
            4.0,
            Some(lm(LibMsg::ClearCache)),
        )
        .into(),
    ])
    .align_y(Center);
    let cache = markable(
        dir::row([
            column![
                text::text(CHOICE, s.thumb_cache),
                container(cache_desc).width(Fill).align_x(dir::start())
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            container(crate::lively::inline(
                state,
                crate::lively::Pick::CacheSize,
                &sizes,
                l.thumb_cache_gb,
                move |g| Message::Library(LibMsg::CacheSize(g)),
            ))
            .into(),
        ])
        .spacing(16)
        .align_y(Center),
        marked_by(mark, Spot::ThumbCache),
    );
    // (read-only: the Trash keeps what it takes for a fixed time, owner 2026-12-17)
    let trash = line(
        s.trash_keeps,
        s.trash_keeps_d.to_string(),
        container(text::own(
            OPTION,
            i18n::fmt(s.days_n, &[&lucidra_core::settings_v02::TRASH_KEEP_DAYS]),
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .align_x(dir::end())
        .into(),
        Spot::TrashDays,
    );
    let smart_head = dir::row([
        text::text(H2, s.smart_title).into(),
        lucidra_kit::chip::tag(s.smart_new),
    ])
    .spacing(8)
    .align_y(Center);
    let smart_xmp = line(
        s.smart_xmp,
        s.smart_xmp_d.to_string(),
        container(segmented::boolean(
            s.smart_xmp,
            [s.off, s.on],
            state.settings.smart.xmp,
            Message::ToggleXmp,
        ))
        .width(56)
        .into(),
        Spot::SmartXmp,
    );
    vec![
        folders.into(),
        column![heading(s.sec_scanning), skip].spacing(4).into(),
        column![container(smart_head).padding(MARK_PAD), smart_xmp]
            .spacing(4)
            .into(),
        column![heading(s.sec_lib_storage), cache, trash]
            .spacing(4)
            .into(),
    ]
}

/// The cache sizes' labels (GB counts are figures: the same in both languages).
pub(super) const GB_LABELS: [&str; 5] = ["1 GB", "2 GB", "4 GB", "8 GB", "16 GB"];

/// Sources (owner, 2026-12-06): server connections live here, not in the sidebar. Placeholders
/// until Phase 5: each server "Not connected", its Connect disabled.
pub(super) fn sources<'a>(
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let mut rows = column![
        container(text::text(H2, s.sec_servers))
            .width(Fill)
            .align_x(dir::start())
            .padding(MARK_PAD)
    ];
    for (i, name) in SERVERS.into_iter().enumerate() {
        let row = dir::row([
            column![text::own(CHOICE, name), sub(DESC, s.not_connected)]
                .spacing(2)
                .width(Fill)
                .align_x(dir::start())
                .into(),
            // (the kit's action fills its room: a button's width here)
            container(setting_row::action(s.connect, Kind::Elevated, None))
                .width(120)
                .into(),
        ])
        .spacing(16)
        .align_y(Center);
        rows = rows.push(markable(row, marked_by(mark, Spot::Server(i as u8))));
    }
    let note = container(lines(sub(DESC, s.sources_note)))
        .width(Fill)
        .padding(MARK_PAD);
    vec![rows.push(note).into()]
}
