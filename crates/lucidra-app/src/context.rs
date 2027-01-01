// SPDX-License-Identifier: GPL-3.0-or-later
//! Right-click (context) menus, first PR (`docs/specs/context-menus-1.md`; flow 7,
//! `docs/design/flows/context-menus.md`; component `docs/design/components/context-menu.md`).
//!
//! One menu for the whole app: a [`Place`] (what was right-clicked) gives its rows, built when it
//! opens from state already in memory (no disk, SQLite, `stat` or clipboard read: AC-CTX-6).
//! Every action has ONE label, key and icon ([`vocab`], the flow's §1.2 table) and ONE group;
//! the rows come in the fixed group order with a hairline between groups (§1.1). Rows for
//! features not built yet are not there at all (owner 2026-12-07: hidden, not dimmed); a row
//! that exists but does not apply now is dimmed (an offline file's Show in folder).
//!
//! The kit draws it (`kit::context_menu`); `app.rs` acts on the picked row.
use std::time::{Duration, Instant};

use iced::{Point, Size};
use lucidra_core::sorting::{SortKey, SortPage};
use lucidra_kit::context_menu::{self as kit, Selection};
use lucidra_kit::icon::Icon;
use lucidra_library::ident::Id;
use lucidra_player::video::TrackKind;

use crate::app::State;
use crate::i18n::Strings;
use crate::library::From;
use crate::origin::{Line, Origin, Shelf};
use crate::route::Route;
use crate::video::SPEEDS;

/// What a menu was opened on.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// The Open button of the Videos and Music pages (docs/specs/player-features.md AC-PF-14).
    OpenButton,
    /// A link that was opened, on the Videos page (docs/specs/links.md): its address.
    Link(String),
    /// A page's "where it comes from" button (docs/specs/source-filter.md).
    Origin(Shelf),
    /// A page's sort button (docs/specs/sorting.md).
    Sort(SortPage),
    /// The expanded Player's picture (flow §3.1).
    VideoStage,
    /// The Viewer's photo (§3.3).
    ViewerImage,
    /// The Viewer's error card (§3.3: Show in folder only).
    ViewerError,
    /// A library grid tile: the catalog's item, its id (a catalog that came in between finds it
    /// again) and the grid it is in (§3.4).
    Tile {
        item: u32,
        id: Id,
        /// The tile's own path key (a twin copy of the asset is another tile: `select::Key`).
        file: u64,
        from: From,
    },
    /// A folder's row in the Folders tree; a root's row when it has no parent (§3.6). `path` is
    /// its identity (a catalog reload renumbers the folders; roots never nest, so a folder's
    /// path names one folder), `dir` where it was last seen.
    Folder { dir: u32, path: std::path::PathBuf },
    /// A row of the music queue (§3.8): the song it shows, by its list index (the rows move
    /// while the menu is open, with shuffle on: the song stays).
    QueueRow(usize),
    /// The floating player (the docked bar's successor, §3.9).
    FloatPlayer,
    /// A sidebar entry (§3.11).
    Sidebar(Route),
    /// A person on the People page (docs/specs/people.md AC-PEOPLE-4c).
    Person(i64),
    /// A text field and what it had selected (§3.13).
    Text(Field, Selection),
}

/// The app's text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The title bar's search.
    Search,
    /// The Settings dialog's search.
    SettingsSearch,
}

/// The fixed group order (flow §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Primary,
    PlaybackView,
    Organise,
    Copy,
    Locate,
    Info,
    Destructive,
}

/// Every action a menu row can take (flow §1.2: the ones that exist today).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Play,
    Pause,
    Previous,
    Next,
    PlayNext,
    AddToQueue,
    Speed,
    Audio,
    Subtitles,
    /// The Player's Video size: Fit, Fill, Stretch, 100 %.
    VideoSize,
    ActualSize,
    Fit,
    Fill,
    FullScreen,
    /// Cut / Copy / Paste / Select all: the text fields' edit menu. Copy is also a library
    /// tile's: its file to the clipboard (owner 2026-12-12).
    Cut,
    Copy,
    /// The Viewer's picture to the clipboard (owner 2026-12-12).
    CopyImage,
    Paste,
    SelectAll,
    /// A library tile: start a selection with it, or toggle it.
    Select,
    ShowInFolder,
    OpenWith,
    OpenFile,
    OpenLink,
    OpenList,
    AddFolder,
    GoToNowPlaying,
    Rescan,
    CollapseSidebar,
    Info,
    /// The Viewer's zen: the controls away until the key or a click brings them back.
    HideControls,
    RemoveFromQueue,
    RemoveFolder,
    /// The Viewer's photo: rename in place (F2).
    Rename,
    /// The Viewer's photo, the Player's video, a tile: to the OS trash, with Undo (Del).
    MoveToTrash,
    /// ♥ the photo, video or tile (AC-FAV-1): the two rows are one toggle, named by what it does now.
    AddFavorite,
    RemoveFavorite,
    /// The Viewer's photo as the wallpaper: a submenu, This screen / All screens (docs/specs/wallpaper.md).
    SetWallpaper,
    /// People: name, merge, hide or show a person; on a person's photo, the cover and "Not this
    /// person".
    NamePerson,
    MergePerson,
    HidePerson,
    ShowPerson,
    UseAsPhoto,
    NotThisPerson,
    /// The user's word on a video (docs/specs/films.md), and on what is in a folder.
    IsFilm,
    NotFilm,
    Watched,
    NotWatched,
    FilmFolder,
    ForgetLink,
    ClearLinks,
    /// Show only what comes from there.
    From(Origin),
    /// Sort by this; and which way (`true`: from the top, newest or largest first).
    SortBy(SortKey),
    SortWay(SortKey, bool),
}

/// An action's one label, key, icon and group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vocab {
    pub label: &'static str,
    pub key: Option<&'static str>,
    pub icon: Icon,
    pub group: Group,
    /// It opens a submenu.
    pub submenu: bool,
}

/// The shortcut hints (Latin, as the design spec's §10.3 writes them; macOS: Cmd).
const CTRL: bool = !cfg!(target_os = "macos");

/// The shared vocabulary (flow §1.2): the same action has the same label, key and icon in every
/// place it appears (AC-CTX-2).
pub fn vocab(a: Action, s: &'static Strings) -> Vocab {
    use Group::*;
    let v = |label, key, icon, group| Vocab {
        label,
        key,
        icon,
        group,
        submenu: false,
    };
    let sub = |label, key, icon| Vocab {
        label,
        key,
        icon,
        group: PlaybackView,
        submenu: true,
    };
    let cmd = |ctrl: &'static str, mac: &'static str| Some(if CTRL { ctrl } else { mac });
    match a {
        Action::Open => v(s.m_open, Some("Enter"), Icon::ArrowUpRight, Primary),
        Action::Play => v(s.m_play, Some("Enter"), Icon::Play, Primary),
        Action::Pause => v(s.m_pause, Some("Space"), Icon::Pause, Primary),
        Action::Previous => v(s.m_previous, Some("P"), Icon::SkipBack, Primary),
        Action::Next => v(s.m_next, Some("N"), Icon::SkipForward, Primary),
        Action::PlayNext => v(s.m_play_next, Some("Shift+Enter"), Icon::ListStart, Primary),
        Action::AddToQueue => v(s.m_add_to_queue, None, Icon::ListPlus, Primary),
        Action::Speed => sub(s.m_speed, Some("[ ] \\"), Icon::Gauge),
        Action::Audio => sub(s.m_audio, Some("A"), Icon::AudioLines),
        Action::Subtitles => sub(s.m_subtitles, Some("C"), Icon::Captions),
        Action::VideoSize => sub(s.m_video_size, None, Icon::Scan),
        Action::ActualSize => v(s.m_actual_size, Some("1"), Icon::ZoomIn, PlaybackView),
        Action::Fit => v(s.m_fit, Some("0"), Icon::Scan, PlaybackView),
        Action::Fill => v(s.m_fill, Some("Shift+0"), Icon::Maximize2, PlaybackView),
        Action::FullScreen => v(s.m_full_screen, Some("F"), Icon::Fullscreen, PlaybackView),
        Action::Cut => v(s.m_cut, cmd("Ctrl+X", "Cmd+X"), Icon::Scissors, Copy),
        Action::Copy => v(s.m_copy, cmd("Ctrl+C", "Cmd+C"), Icon::Copy, Copy),
        Action::CopyImage => v(s.m_copy_image, cmd("Ctrl+C", "Cmd+C"), Icon::Copy, Copy),
        Action::Paste => v(
            s.m_paste,
            cmd("Ctrl+V", "Cmd+V"),
            Icon::ClipboardPaste,
            Copy,
        ),
        // (the edit menu's last section, after a hairline, as every OS has it)
        Action::SelectAll => v(
            s.m_select_all,
            cmd("Ctrl+A", "Cmd+A"),
            Icon::TextSelect,
            Locate,
        ),
        Action::ShowInFolder => v(s.m_show_folder, None, Icon::FolderOpen, Locate),
        Action::OpenWith => v(s.m_open_with, None, Icon::AppWindow, Locate),
        Action::OpenFile => v(s.m_open_file, cmd("Ctrl+O", "Cmd+O"), Icon::File, Locate),
        Action::OpenLink => v(s.m_open_link, cmd("Ctrl+N", "Cmd+N"), Icon::Globe, Locate),
        Action::OpenList => v(s.p_open_list, None, Icon::ListVideo, Locate),
        // (a library entry's first row: what the place is for)
        Action::AddFolder => v(s.m_add_folder, None, Icon::FolderPlus, Primary),
        Action::GoToNowPlaying => v(s.m_now_playing, None, Icon::Disc, Locate),
        // (a root's Rescan stands with the view's rows: it acts on what the view shows)
        Action::Rescan => v(s.m_rescan, None, Icon::Refresh, PlaybackView),
        Action::CollapseSidebar => v(
            s.collapse_sidebar,
            cmd("Ctrl+B", "Cmd+B"),
            Icon::PanelLeft,
            PlaybackView,
        ),
        Action::Info => v(s.m_info, Some("I"), Icon::Info, Group::Info),
        Action::HideControls => v(s.m_hide_controls, Some("H"), Icon::EyeOff, PlaybackView),
        Action::RemoveFromQueue => v(s.m_remove_queue, Some("Del"), Icon::Close, Destructive),
        Action::RemoveFolder => v(s.m_remove_folder, None, Icon::FolderMinus, Destructive),
        Action::AddFavorite => v(s.m_add_favorite, None, Icon::Heart, Organise),
        Action::RemoveFavorite => v(s.m_remove_favorite, None, Icon::Heart, Organise),
        Action::IsFilm => v(s.fm_is, None, Icon::Clapperboard, Organise),
        Action::NotFilm => v(s.fm_not, None, Icon::Film, Organise),
        Action::Watched => v(s.fm_seen, None, Icon::Check, Organise),
        Action::NotWatched => v(s.fm_unseen, None, Icon::Refresh, Organise),
        Action::FilmFolder => v(s.fm_folder, None, Icon::Clapperboard, Organise),
        Action::ForgetLink => v(s.lk_forget, None, Icon::Close, Destructive),
        Action::ClearLinks => v(s.lk_clear, None, Icon::Trash, Destructive),
        // (its words are the menu's: [`Menu::label`])
        Action::From(o) => v("", None, crate::view::origin::glyph(o), Primary),
        Action::SortBy(key) => v(
            crate::view::sort::key_words(key, s),
            None,
            Icon::ArrowUpDown,
            Primary,
        ),
        // (after a hairline: what to sort by, then which way)
        Action::SortWay(key, desc) => v(
            crate::view::sort::way_words(key, desc, s),
            None,
            Icon::ArrowUpDown,
            PlaybackView,
        ),
        Action::NamePerson => v(s.people_name_m, None, Icon::Pencil, Primary),
        Action::MergePerson => v(s.people_merge_with, None, Icon::Copy, Organise),
        Action::HidePerson => v(s.people_hide, None, Icon::EyeOff, Organise),
        Action::ShowPerson => v(s.people_show, None, Icon::Eye, Organise),
        // (the label names the person: the menu fills it in, see `label_of`)
        Action::UseAsPhoto => v(s.people_use_cover, None, Icon::Picture, Organise),
        Action::NotThisPerson => v(s.people_not_this, None, Icon::Close, Destructive),
        Action::Rename => v(s.v_rename, Some("F2"), Icon::Pencil, Organise),
        Action::Select => v(s.m_select, None, Icon::CircleCheck, Organise),
        Action::MoveToTrash => v(s.v_trash, Some("Del"), Icon::Trash, Destructive),
        // (a submenu of the Organise group, beside Rename: unlike the Player's, it acts on the file)
        Action::SetWallpaper => Vocab {
            submenu: true,
            ..v(s.m_wallpaper, None, Icon::Monitor, Organise)
        },
    }
}

/// One row of an open menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub action: Action,
    /// Off: dimmed (it exists but does not apply now).
    pub enabled: bool,
    /// A toggle that is on (Full screen, Info).
    pub checked: bool,
}

impl Row {
    fn on(action: Action) -> Row {
        Row {
            action,
            enabled: true,
            checked: false,
        }
    }
    fn when(action: Action, enabled: bool) -> Row {
        Row {
            enabled,
            ..Row::on(action)
        }
    }
    fn check(action: Action, checked: bool) -> Row {
        Row {
            checked,
            ..Row::on(action)
        }
    }
}

/// The rows `place` shows now, in the group order (empty: no menu there now). Built from what
/// `state` holds; nothing is read from the disk or the clipboard (AC-CTX-6).
pub fn rows(place: &Place, state: &State) -> Vec<Row> {
    use Action::*;
    let s = crate::i18n::s();
    let mut rows = match place {
        Place::OpenButton => vec![Row::on(OpenFile), Row::on(OpenLink), Row::on(OpenList)],
        Place::Link(address) => {
            let links = &state.settings.video.links;
            match links.iter().find(|l| l.address == *address) {
                Some(l) => vec![
                    Row::on(Play),
                    Row::on(favorite_action(l.kept)),
                    Row::on(ForgetLink),
                    Row::on(ClearLinks),
                ],
                None => vec![],
            }
        }
        Place::Origin(shelf) => {
            let now = state.library.origin(*shelf);
            let servers: Vec<_> = state
                .origins(*shelf)
                .map(|(id, _)| Origin::Server(id))
                .collect();
            if servers.is_empty() {
                return vec![];
            }
            ([Origin::All, Origin::Here].into_iter().chain(servers))
                .map(|o| Row::check(From(o), o == now))
                .collect()
        }
        Place::Sort(page) => {
            let now = state.library.sort(*page);
            let first = now.key.starts_desc();
            (page
                .keys()
                .iter()
                .map(|&k| Row::check(SortBy(k), k == now.key)))
            .chain([first, !first].map(|d| Row::check(SortWay(now.key, d), d == now.desc)))
            .collect()
        }
        Place::VideoStage => {
            let v = &state.video;
            let mut rows = vec![
                Row::on(if v.playing() { Pause } else { Play }),
                Row::on(Speed),
            ];
            if v.tracks.iter().any(|t| t.kind == TrackKind::Audio) {
                rows.push(Row::on(Audio));
            }
            rows.push(Row::on(Subtitles));
            rows.push(Row::on(VideoSize));
            rows.push(Row::check(FullScreen, v.fullscreen));
            rows.push(Row::check(HideControls, v.away));
            // (a link or a server's film has no file here)
            if v.local().is_some() {
                rows.push(Row::on(ShowInFolder));
                rows.push(Row::on(MoveToTrash));
            }
            rows.push(Row::on(OpenFile));
            rows.push(Row::on(OpenLink));
            rows
        }
        Place::ViewerImage => {
            let vw = &state.viewer;
            // (at 100 % already, fitted or set: a small photo fits at 100 %)
            let actual = vw.zoom().is_some_and(|z| (z - 1.0).abs() < 1e-3);
            let mut rows = vec![
                Row::when(ActualSize, !actual),
                Row::when(Fit, vw.view.mode != crate::viewer::zoom::Mode::Fit),
                Row::when(Fill, vw.view.mode != crate::viewer::zoom::Mode::Fill),
                Row::check(FullScreen, vw.fullscreen),
                Row::check(HideControls, vw.zen),
                // (dimmed until a picture is decoded)
                Row::when(CopyImage, crate::viewer::picture(vw).is_some()),
                Row::on(ShowInFolder),
                Row::on(OpenWith),
                Row::check(Info, state.settings.viewer.info),
                Row::on(Rename),
                // (dimmed until a picture is decoded, like Copy image: never on an error card)
                Row::when(SetWallpaper, crate::viewer::picture(vw).is_some()),
                Row::on(MoveToTrash),
            ];
            // (a photo outside the library has no asset to mark: no row)
            if let Some((_, on)) = vw.current().and_then(|p| state.library.favorite_at(p)) {
                rows.push(Row::on(favorite_action(on)));
            }
            rows
        }
        Place::ViewerError => {
            let missing = state
                .viewer
                .slot()
                .is_some_and(|s| matches!(s.error, Some(lucidra_media::image::Error::Missing)));
            match missing {
                true => vec![],
                false => vec![Row::on(ShowInFolder), Row::on(Rename), Row::on(MoveToTrash)],
            }
        }
        // several selected: only what makes sense for all of them (the file-manager rule)
        Place::Tile { .. } if picked(place, state) > 1 => {
            let mut rows = vec![
                Row::on(Copy),
                Row::on(favorite_action(state.selection_all_favorite())),
                Row::on(MoveToTrash),
            ];
            if matches!(state.route(), Route::Person(_)) {
                rows.push(Row::on(NotThisPerson));
            }
            if state.route() == Route::Videos {
                rows.push(Row::on(IsFilm));
            }
            rows
        }
        Place::Tile { item, .. } => {
            let lib = &state.library;
            let kind = lib
                .catalog
                .as_ref()
                .and_then(|c| c.items.get(*item as usize))
                .map(|it| it.kind);
            let offline = lib.offline(*item);
            let mut rows = match kind {
                None => return vec![],
                Some(lucidra_library::Kind::Image) => vec![Row::on(Open)],
                Some(_) => vec![Row::on(Play)],
            };
            // (flow 7 §3.4: an offline tile dims Copy, Show in folder and Open with)
            rows.push(Row::when(Copy, !offline));
            rows.push(Row::when(ShowInFolder, !offline));
            rows.push(Row::when(OpenWith, !offline));
            // (Select starts or toggles the selection)
            rows.push(Row::on(Select));
            rows.push(Row::on(MoveToTrash));
            if let Some(it) = (lib.catalog.as_ref()).and_then(|c| c.items.get(*item as usize)) {
                rows.push(Row::on(favorite_action(it.favorite)));
            }
            if kind == Some(lucidra_library::Kind::Video) {
                let films = lib.catalog.as_ref().map_or(&[][..], |c| &c.films);
                match films.iter().find(|f| f.item == *item) {
                    Some(f) => {
                        rows.push(Row::on(if f.seen { NotWatched } else { Watched }));
                        rows.push(Row::on(NotFilm));
                    }
                    None => rows.push(Row::on(IsFilm)),
                }
            }
            // (a person's page: this photo as their picture, or not them at all)
            if matches!(state.route(), Route::Person(_)) {
                rows.push(Row::on(UseAsPhoto));
                rows.push(Row::on(NotThisPerson));
            }
            // ponytail: a tile's Rename, Info, tags and rating are hidden until INFO-LIB, TAG and
            // RATE land (owner 2026-12-07: hidden, not dimmed).
            rows
        }
        Place::Folder { dir, .. } => {
            let Some(cat) = state.library.catalog.as_ref() else {
                return vec![];
            };
            let Some(d) = cat.dirs.get(*dir as usize) else {
                return vec![];
            };
            let offline = root_offline(state, *dir);
            let mut rows = vec![Row::on(Open), Row::when(ShowInFolder, !offline)];
            if d.parent.is_none() {
                rows.push(Row::when(Rescan, !offline));
                rows.push(Row::on(RemoveFolder));
            }
            // (in a marked folder, everything is: the mark is taken off where it was put)
            if let Some(path) = cat.dir_path(*dir) {
                let marked = cat.film_folders.contains(&path);
                let inside = cat.film_folders.iter().any(|f| path.starts_with(f));
                rows.push(Row {
                    enabled: marked || !inside,
                    ..Row::check(FilmFolder, inside)
                });
            }
            rows
        }
        Place::QueueRow(i) => match state.player.queue.get(*i) {
            Some(_) => vec![Row::on(Play), Row::on(PlayNext), Row::on(RemoveFromQueue)],
            None => vec![],
        },
        Place::FloatPlayer => match state.float_shown() {
            Some(crate::current::Item::Song) => {
                let pl = &state.player;
                vec![
                    Row::on(if pl.playing() { Pause } else { Play }),
                    Row::when(Previous, pl.has_previous()),
                    Row::on(Next),
                    Row::on(GoToNowPlaying),
                ]
            }
            Some(crate::current::Item::Video) => vec![
                Row::on(if state.video.playing() { Pause } else { Play }),
                Row::on(GoToNowPlaying),
            ],
            None => vec![],
        },
        Place::Person(id) => {
            let hidden = state
                .library
                .people
                .list
                .as_ref()
                .is_some_and(|l| l.hidden && l.people.iter().any(|p| p.id == *id));
            vec![
                Row::on(NamePerson),
                Row::on(MergePerson),
                Row::on(if hidden { ShowPerson } else { HidePerson }),
            ]
        }
        Place::Sidebar(route) => {
            let mut rows = vec![Row::on(CollapseSidebar)];
            if matches!(route, Route::Timeline | Route::Folders) {
                rows.push(Row::on(AddFolder));
            }
            rows
        }
        Place::Text(_, sel) => vec![
            Row::when(Cut, !sel.is_empty()),
            Row::when(Copy, !sel.is_empty()),
            // (always on: the clipboard is not read on open)
            Row::on(Paste),
            Row::on(SelectAll),
        ],
    };
    // (a server's item has no file here, and nothing of it is changed but its heart: AC-IMM-11)
    if of_server(place, state) {
        let file = [
            Copy,
            ShowInFolder,
            OpenWith,
            Rename,
            SetWallpaper,
            MoveToTrash,
            Rescan,
            RemoveFolder,
            FilmFolder,
            UseAsPhoto,
            NotThisPerson,
        ];
        rows.retain(|r| !file.contains(&r.action));
    }
    // the fixed group order (stable: the order within a group is the place's)
    rows.sort_by_key(|r| vocab(r.action, s).group);
    rows
}

/// The place is an item (or folder) of a server's.
fn of_server(place: &Place, state: &State) -> bool {
    use lucidra_core::remote::is_remote;
    match place {
        Place::ViewerImage | Place::ViewerError => {
            state.viewer.current().is_some_and(|p| is_remote(p))
        }
        // (several: the menu is for the files among them; Move to Trash leaves the server's out)
        Place::Tile { .. } if picked(place, state) > 1 => false,
        Place::Tile { item, .. } => {
            let cat = state.library.catalog.as_ref();
            cat.is_some_and(|c| c.is_remote(*item))
        }
        Place::Folder { path, .. } => is_remote(path),
        _ => false,
    }
}

/// How many tiles a tile's menu acts on: the whole selection when the tile is part of it, else
/// the tile alone. O(1): a menu refreshes after every message.
pub fn picked(place: &Place, state: &State) -> usize {
    match place {
        Place::Tile { id, file, .. } => {
            let key = crate::select::Key {
                asset: *id,
                file: *file,
            };
            match state.select.has(&key) {
                true => state.select.len(),
                false => 1,
            }
        }
        _ => 1,
    }
}

/// The Trash row's words for several tiles (`None`: its usual label).
fn counted(place: &Place, state: &State) -> Option<String> {
    let n = picked(place, state);
    (n > 1).then(|| {
        let n = crate::view::library::group(n as u64);
        crate::i18n::fmt(crate::i18n::s().m_move_n_trash, &[&n])
    })
}

fn lines(place: &Place, state: &State) -> Vec<Line> {
    match place {
        Place::Origin(shelf) => state.origin_lines(*shelf),
        _ => Vec::new(),
    }
}

/// The row that toggles ♥: what it does now (AC-FAV-1).
fn favorite_action(is_favorite: bool) -> Action {
    match is_favorite {
        true => Action::RemoveFavorite,
        false => Action::AddFavorite,
    }
}

impl Place {
    /// A folder's place (`None`: no such folder in the catalog).
    pub fn folder(cat: &lucidra_library::Catalog, dir: u32) -> Option<Place> {
        Some(Place::Folder {
            dir,
            path: cat.dir_path(dir)?,
        })
    }

    /// The place again after the catalog may have been reloaded: a tile by its item's id, a
    /// folder by its path (their positions move while indexing). `None`: it is gone.
    pub fn found(&self, state: &State) -> Option<Place> {
        let cat = state.library.catalog.as_ref();
        match self {
            Place::Tile {
                item,
                id,
                file,
                from,
            } => {
                let cat = cat?;
                let same = |it: &lucidra_library::Item| it.id == *id && it.file == *file;
                let item = match cat.items.get(*item as usize) {
                    Some(it) if same(it) => *item,
                    _ => cat.items.iter().position(same)? as u32,
                };
                Some(Place::Tile {
                    item,
                    id: *id,
                    file: *file,
                    from: *from,
                })
            }
            Place::Folder { dir, path } => {
                let cat = cat?;
                let dir = match cat.dir_path(*dir) {
                    Some(p) if p == *path => *dir,
                    _ => (0..cat.dirs.len() as u32)
                        .find(|&d| cat.dir_path(d).as_ref() == Some(path))?,
                };
                Some(Place::Folder {
                    dir,
                    path: path.clone(),
                })
            }
            other => Some(other.clone()),
        }
    }
}

/// The place is still on screen (else its open menu closes).
pub fn alive(place: &Place, state: &State) -> bool {
    use crate::app::Modal;
    let page = state.modal == Modal::None && !state.viewer.shown && !state.expanded();
    match place {
        Place::VideoStage => state.video.covers() && state.modal == Modal::None,
        Place::OpenButton => {
            page && matches!(state.route(), Route::Videos | Route::Music) && !state.searching()
        }
        Place::Link(_) => page && state.route() == Route::Videos && !state.searching(),
        Place::Origin(Shelf::Media) => {
            let here = matches!(
                state.route(),
                Route::Timeline | Route::Videos | Route::Favorites
            );
            page && here && !state.searching()
        }
        Place::Sort(on) => {
            let here = match on {
                SortPage::Timeline => Route::Timeline,
                SortPage::Videos => Route::Videos,
                SortPage::Folders => Route::Folders,
            };
            page && state.route() == here && !state.searching()
        }
        Place::Origin(Shelf::Music) => page && state.route() == Route::Music && !state.searching(),
        Place::ViewerImage | Place::ViewerError => {
            state.viewer.shown && !state.video.covers() && state.modal == Modal::None
        }
        // (found again by `Place::found` first: here only whether the page shows)
        Place::Tile { .. } | Place::Folder { .. } => page,
        Place::QueueRow(i) => state.modal == Modal::None && state.player.queue.get(*i).is_some(),
        Place::FloatPlayer => state.modal == Modal::None && state.float_shown().is_some(),
        Place::Sidebar(_) | Place::Person(_) | Place::Text(Field::Search, _) => page,
        Place::Text(Field::SettingsSearch, _) => matches!(state.modal, Modal::Settings(_)),
    }
}

fn root_offline(state: &State, dir: u32) -> bool {
    let lib = &state.library;
    let Some(cat) = lib.catalog.as_ref() else {
        return false;
    };
    let Some(d) = cat.dirs.get(dir as usize) else {
        return false;
    };
    cat.roots
        .get(d.root as usize)
        .is_some_and(|r| lib.states.get(&r.id) == Some(&lucidra_library::RootState::Offline))
}

/// A submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Speed,
    Audio,
    Subtitles,
    VideoSize,
    /// Set as wallpaper: This screen, All screens.
    Wallpaper,
}

impl Sub {
    pub fn of(a: Action) -> Option<Sub> {
        match a {
            Action::Speed => Some(Sub::Speed),
            Action::Audio => Some(Sub::Audio),
            Action::Subtitles => Some(Sub::Subtitles),
            Action::VideoSize => Some(Sub::VideoSize),
            Action::SetWallpaper => Some(Sub::Wallpaper),
            _ => None,
        }
    }
}

/// A submenu row's choice (the Player's own menus' choices).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    Speed(f64),
    Audio(i64),
    Subtitle(Option<i64>),
    LoadSubtitle,
    /// A Video size preset.
    Size(lucidra_player::VideoSize),
    /// Set as wallpaper on these screens.
    Wallpaper(lucidra_platform::wallpaper::Scope),
}

/// The speeds' labels (the Player's speed menu's).
pub const SPEED_LABELS: [&str; 6] = ["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"];

/// A submenu's rows: label, current (radio), choice. The same rows as the Player's own menus.
pub fn sub_rows<'a>(
    sub: Sub,
    state: &'a State,
    s: &'static Strings,
) -> Vec<(&'a str, bool, Choice)> {
    let v = &state.video;
    match sub {
        Sub::Speed => SPEEDS
            .iter()
            .zip(SPEED_LABELS)
            .map(|(x, l)| (l, (v.speed - x).abs() < 1e-6, Choice::Speed(*x)))
            .collect(),
        Sub::Audio => (v.tracks.iter().zip(&v.labels))
            .filter(|(t, _)| t.kind == TrackKind::Audio)
            .map(|(t, l)| (l.as_str(), t.selected, Choice::Audio(t.id)))
            .collect(),
        Sub::Subtitles => {
            let mut rows = vec![(s.off, !v.subtitles_on(), Choice::Subtitle(None))];
            rows.extend(
                (v.tracks.iter().zip(&v.labels))
                    .filter(|(t, _)| t.kind == TrackKind::Subtitle)
                    .map(|(t, l)| (l.as_str(), t.selected, Choice::Subtitle(Some(t.id)))),
            );
            rows.push((s.p_load_file, false, Choice::LoadSubtitle));
            rows
        }
        Sub::VideoSize => {
            use lucidra_player::VideoSize::*;
            [Fit, Fill, Stretch, Actual]
                .into_iter()
                .map(|z| {
                    (
                        crate::view::video_zoom::size_label(z, s),
                        v.size == z,
                        Choice::Size(z),
                    )
                })
                .collect()
        }
        Sub::Wallpaper => {
            use lucidra_platform::wallpaper::Scope;
            vec![
                (s.m_wp_this, false, Choice::Wallpaper(Scope::ThisScreen)),
                (s.m_wp_all, false, Choice::Wallpaper(Scope::AllScreens)),
            ]
        }
    }
}

/// An open submenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubMenu {
    /// Its parent row.
    pub parent: usize,
    pub sub: Sub,
    /// The keyboard's row (`None`: the pointer opened it).
    pub focus: Option<usize>,
}

/// The type-to-select prefix resets after this long (checked on the next key: no timer).
pub const TYPED_FOR: Duration = lucidra_kit::motion::TYPED_FOR;

/// The open menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub place: Place,
    /// Where it opened (window coordinates): the pointer, or the focused element's spot.
    pub at: Point,
    pub rows: Vec<Row>,
    /// The keyboard's row (`None` until a key moves it; a keyboard opening starts on the first).
    pub focus: Option<usize>,
    pub sub: Option<SubMenu>,
    /// "Move 12 to Trash": the Trash row's words when the menu acts on several tiles.
    counted: Option<String>,
    /// The rows of an [`Place::Origin`] list: names, counts, how each server is.
    pub lines: Vec<Line>,
    typed: String,
    typed_at: Option<Instant>,
}

impl Menu {
    /// Brings the menu up to date with `state` after an update: its place found again (a
    /// catalog reload), its rows built anew (Pause turns Play when the film ends, Fit to window
    /// dims after a zoom), the keyboard's row and the submenu kept where they still fit.
    /// `false`: the place is gone or has no row left (the menu closes).
    pub fn refresh(&mut self, state: &State) -> bool {
        let Some(place) = self.place.found(state).filter(|p| alive(p, state)) else {
            return false;
        };
        let rows = rows(&place, state);
        if rows.is_empty() {
            return false;
        }
        self.counted = counted(&place, state);
        self.lines = lines(&place, state);
        self.place = place;
        if rows != self.rows {
            self.focus = self.focus.map(|f| f.min(rows.len() - 1));
            self.sub = self.sub.filter(|sub| {
                rows.get(sub.parent)
                    .is_some_and(|r| r.enabled && Sub::of(r.action) == Some(sub.sub))
            });
            self.rows = rows;
        }
        true
    }

    pub fn new(place: Place, at: Point, rows: Vec<Row>, keyboard: bool) -> Menu {
        let focus = keyboard.then(|| first_live(&rows)).flatten();
        Menu {
            place,
            at,
            rows,
            focus,
            sub: None,
            counted: None,
            lines: Vec::new(),
            typed: String::new(),
            typed_at: None,
        }
    }

    /// The menu with its words for what `state` has selected.
    pub fn counted(mut self, state: &State) -> Menu {
        self.counted = counted(&self.place, state);
        self.lines = lines(&self.place, state);
        self
    }

    fn line(&self, o: Origin) -> Option<&Line> {
        self.lines.iter().find(|l| l.origin == o)
    }

    /// A row's shortcut, or how much it has.
    pub fn hint(&self, action: Action, s: &'static Strings) -> Option<&str> {
        match action {
            Action::From(o) => self.line(o).map(|l| &*l.count),
            _ => vocab(action, s).key,
        }
    }

    /// The line under a row's words: a dot and how it is.
    pub fn note(&self, action: Action) -> Option<(iced::Color, &str)> {
        let Action::From(o) = action else { return None };
        self.line(o)?
            .note
            .as_ref()
            .map(|(dot, words)| (*dot, &**words))
    }

    /// A row's words.
    pub fn label(&self, action: Action, s: &'static Strings) -> &str {
        match (&self.counted, action) {
            (Some(n), Action::MoveToTrash) => n,
            (_, Action::From(o)) => self.line(o).map_or("", |l| &l.name),
            _ => vocab(action, s).label,
        }
    }

    /// The menu's separators: one before each row that starts a new group.
    pub fn breaks(&self) -> Vec<bool> {
        let s = crate::i18n::s();
        let mut last = None;
        self.rows
            .iter()
            .map(|r| {
                let g = vocab(r.action, s).group;
                let b = last.is_some_and(|l| l != g);
                last = Some(g);
                b
            })
            .collect()
    }

    /// Moves the keyboard's row by `d` (wrapping; dimmed rows are reachable but inert).
    pub fn step(&mut self, d: i32) {
        let n = self.rows.len() as i32;
        if n == 0 {
            return;
        }
        self.focus = Some(match self.focus {
            None if d > 0 => 0,
            None => (n - 1) as usize,
            Some(i) => (i as i32 + d).rem_euclid(n) as usize,
        });
    }

    /// Type-to-select: the next row whose label starts with what was typed (the prefix resets
    /// after `TYPED_FOR` since the last letter).
    pub fn typed(&mut self, c: char, now: Instant, labels: &[&str]) {
        if self
            .typed_at
            .is_none_or(|t| now.saturating_duration_since(t) > TYPED_FOR)
        {
            self.typed.clear();
        }
        self.typed_at = Some(now);
        self.typed.extend(c.to_lowercase());
        let n = labels.len();
        let from = self.focus.map_or(0, |f| {
            // (one letter again: the next such row; a longer prefix: from this row)
            if self.typed.chars().count() == 1 {
                f + 1
            } else {
                f
            }
        });
        if let Some(i) = (0..n)
            .map(|k| (from + k) % n)
            .find(|&i| labels[i].to_lowercase().starts_with(&self.typed))
        {
            self.focus = Some(i);
        }
    }
}

fn first_live(rows: &[Row]) -> Option<usize> {
    rows.iter()
        .position(|r| r.enabled)
        .or((!rows.is_empty()).then_some(0))
}

/// A card's size: its width for these rows, its height.
pub fn card_size(labels: &[(&str, Option<&str>, bool)], separators: usize, min: f32) -> Size {
    Size::new(
        kit::width(labels.iter().copied(), min),
        kit::height(labels.len(), separators),
    )
}

/// `value` with `sel` replaced by `with`, and the caret's byte offset after it.
pub fn replaced(value: &str, sel: Selection, with: &str) -> (String, usize) {
    let start = floor_char(value, sel.start.min(value.len()));
    let end = floor_char(value, sel.end.min(value.len())).max(start);
    let mut out = String::with_capacity(value.len() + with.len());
    out.push_str(&value[..start]);
    out.push_str(with);
    out.push_str(&value[end..]);
    (out, start + with.len())
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// `value`'s selected text.
pub fn selected(value: &str, sel: Selection) -> &str {
    let start = floor_char(value, sel.start.min(value.len()));
    let end = floor_char(value, sel.end.min(value.len())).max(start);
    &value[start..end]
}

/// What the menus send.
#[derive(Debug, Clone)]
pub enum Msg {
    /// A place was right-clicked, or got Shift+F10 / the Menu key while focused (`true`): at
    /// this point (window coordinates).
    Open(Place, Point, bool),
    /// Shift+F10 / the Menu key that no focused place took: the shown media's menu, at the
    /// window's middle.
    KeyOpen,
    /// The pointer came onto row `i` (a submenu opens; another closes).
    Hover(usize),
    /// Row `i` picked.
    Pick(usize),
    /// A submenu row picked.
    Choose(Choice),
    Key(kit::Key),
    Close,
    /// A launcher came back (Open with: `true`; Show in folder: `false`). The menu closed when
    /// the row was picked: this never touches a menu open since.
    Launched(bool, Result<(), lucidra_platform::reveal::Failure>),
    /// The clipboard thread came back from a Copy / Copy image (`Err`: said in words).
    Copied(Result<lucidra_platform::clipboard::Copied, lucidra_platform::clipboard::Failed>),
    /// The failure line's Dismiss.
    DismissFailure,
    /// Nothing to do (an empty clipboard on Paste).
    Nothing,
}

/// A launch or a copy that failed, said in words (the line at the window's bottom until
/// dismissed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed {
    /// Open with (`true`) or Show in folder.
    pub open: bool,
    pub why: lucidra_platform::reveal::Failure,
    /// A Copy / Copy image the clipboard did not take (`open` and `why` unused then).
    pub copy: bool,
}

impl Failed {
    /// A copy that failed.
    pub fn copy() -> Failed {
        Failed {
            open: false,
            why: lucidra_platform::reveal::Failure::Failed,
            copy: true,
        }
    }

    /// Its friendly words.
    pub fn words(&self, s: &'static Strings) -> &'static str {
        use lucidra_platform::reveal::Failure;
        if self.copy {
            return s.m_err_copy;
        }
        match (self.why, self.open) {
            (Failure::NoLauncher, _) => s.m_err_no_launcher,
            (Failure::NoApp, _) => s.m_err_no_app,
            (Failure::Failed, true) => s.m_err_open,
            (Failure::Failed, false) => s.m_err_folder,
        }
    }
}

impl Place {
    /// Over media (the Viewer, the Player): the chrome's glass; elsewhere the flat card.
    pub fn face(&self) -> kit::Face {
        match self {
            Place::VideoStage | Place::ViewerImage | Place::ViewerError => kit::Face::Glass,
            _ => kit::Face::Flat,
        }
    }
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
