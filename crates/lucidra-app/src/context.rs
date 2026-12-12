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
use lucidra_kit::context_menu::{self as kit, Selection};
use lucidra_kit::icon::Icon;
use lucidra_library::ident::Id;
use lucidra_player::video::TrackKind;

use crate::app::State;
use crate::i18n::Strings;
use crate::library::From;
use crate::route::Route;
use crate::video::SPEEDS;

/// What a menu was opened on.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// The expanded Player's picture (flow §3.1).
    VideoStage,
    /// The Viewer's photo (§3.3).
    ViewerImage,
    /// The Viewer's error card (§3.3: Show in folder only).
    ViewerError,
    /// A library grid tile: the catalog's item, its id (a catalog that came in between finds it
    /// again) and the grid it is in (§3.4).
    Tile { item: u32, id: Id, from: From },
    /// A folder's row in the Folders tree; a root's row when it has no parent (§3.6). `path` is
    /// its identity (a catalog reload renumbers the folders; roots never nest, so a folder's
    /// path names one folder), `dir` where it was last seen.
    Folder { dir: u32, path: std::path::PathBuf },
    /// A row of the music queue (§3.8).
    QueueRow(usize),
    /// The floating player (the docked bar's successor, §3.9).
    FloatPlayer,
    /// A sidebar entry (§3.11).
    Sidebar(Route),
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
    ActualSize,
    Fit,
    FullScreen,
    /// Cut / Copy / Paste / Select all: the text fields' edit menu. Copy is also a library
    /// tile's: its file to the clipboard (owner 2026-12-12).
    Cut,
    Copy,
    /// The Viewer's picture to the clipboard (owner 2026-12-12).
    CopyImage,
    Paste,
    SelectAll,
    ShowInFolder,
    OpenWith,
    OpenFile,
    AddFolder,
    GoToNowPlaying,
    Rescan,
    CollapseSidebar,
    Info,
    /// The Viewer's zen: the controls away until the key or a click brings them back.
    HideControls,
    RemoveFromQueue,
    RemoveFolder,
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
        Action::Previous => v(s.m_previous, Some("Shift+N"), Icon::SkipBack, Primary),
        Action::Next => v(s.m_next, Some("N"), Icon::SkipForward, Primary),
        Action::PlayNext => v(s.m_play_next, Some("Shift+Enter"), Icon::ListStart, Primary),
        Action::AddToQueue => v(s.m_add_to_queue, None, Icon::ListPlus, Primary),
        Action::Speed => sub(s.m_speed, Some("[ ] \\"), Icon::Gauge),
        Action::Audio => sub(s.m_audio, Some("A"), Icon::AudioLines),
        Action::Subtitles => sub(s.m_subtitles, Some("C"), Icon::Captions),
        Action::ActualSize => v(s.m_actual_size, Some("1"), Icon::ZoomIn, PlaybackView),
        Action::Fit => v(s.m_fit, Some("0"), Icon::Scan, PlaybackView),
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
            rows.push(Row::check(FullScreen, v.fullscreen));
            rows.push(Row::on(OpenFile));
            rows
        }
        Place::ViewerImage => {
            let vw = &state.viewer;
            // (at 100 % already, fitted or set: a small photo fits at 100 %)
            let actual = vw.zoom().is_some_and(|z| (z - 1.0).abs() < 1e-3);
            vec![
                Row::when(ActualSize, !actual),
                Row::when(Fit, vw.view.mode != crate::viewer::zoom::Mode::Fit),
                Row::check(FullScreen, vw.fullscreen),
                Row::check(HideControls, vw.zen),
                // (dimmed until a picture is decoded)
                Row::when(CopyImage, crate::viewer::picture(vw).is_some()),
                Row::on(ShowInFolder),
                Row::on(OpenWith),
                Row::check(Info, state.settings.viewer.info),
            ]
        }
        Place::ViewerError => {
            let missing = state
                .viewer
                .slot()
                .is_some_and(|s| matches!(s.error, Some(lucidra_media::image::Error::Missing)));
            match missing {
                true => vec![],
                false => vec![Row::on(ShowInFolder)],
            }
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
            // ponytail: Move to Trash (no OS trash with a safe Undo everywhere; owner 2026-12-12:
            // hidden until Lucidra's own trash), Info, tags, rating and rename are hidden until
            // TRASH, INFO-LIB, TAG, RATE and RENAME land (owner 2026-12-07: hidden, not dimmed).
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
    // the fixed group order (stable: the order within a group is the place's)
    rows.sort_by_key(|r| vocab(r.action, s).group);
    rows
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
            Place::Tile { item, id, from } => {
                let cat = cat?;
                let item = match cat.items.get(*item as usize) {
                    Some(it) if it.id == *id => *item,
                    _ => cat.items.iter().position(|it| it.id == *id)? as u32,
                };
                Some(Place::Tile {
                    item,
                    id: *id,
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
        Place::ViewerImage | Place::ViewerError => {
            state.viewer.shown && !state.video.covers() && state.modal == Modal::None
        }
        // (found again by `Place::found` first: here only whether the page shows)
        Place::Tile { .. } | Place::Folder { .. } => page,
        Place::QueueRow(i) => state.modal == Modal::None && state.player.queue.get(*i).is_some(),
        Place::FloatPlayer => state.modal == Modal::None && state.float_shown().is_some(),
        Place::Sidebar(_) | Place::Text(Field::Search, _) => page,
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
}

impl Sub {
    pub fn of(a: Action) -> Option<Sub> {
        match a {
            Action::Speed => Some(Sub::Speed),
            Action::Audio => Some(Sub::Audio),
            Action::Subtitles => Some(Sub::Subtitles),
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
            typed: String::new(),
            typed_at: None,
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

/// Runs `f` on a thread of its own once awaited (the file manager, the default app: both wait
/// for their launcher).
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (to, from) = iced::futures::channel::oneshot::channel();
    std::thread::Builder::new()
        .name("lucidra-menu-job".into())
        .spawn(move || {
            let _ = to.send(f());
        })
        .ok()?;
    from.await.ok()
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
mod tests {
    use super::*;
    use crate::app::Message;
    use lucidra_core::settings::Settings;

    const ALL: [Action; 28] = [
        Action::Open,
        Action::Play,
        Action::Pause,
        Action::Previous,
        Action::Next,
        Action::PlayNext,
        Action::AddToQueue,
        Action::Speed,
        Action::Audio,
        Action::Subtitles,
        Action::ActualSize,
        Action::Fit,
        Action::FullScreen,
        Action::Cut,
        Action::Copy,
        Action::Paste,
        Action::SelectAll,
        Action::ShowInFolder,
        Action::OpenWith,
        Action::OpenFile,
        Action::AddFolder,
        Action::GoToNowPlaying,
        Action::Rescan,
        Action::CollapseSidebar,
        Action::Info,
        Action::HideControls,
        Action::RemoveFromQueue,
        Action::RemoveFolder,
    ];

    /// AC-CTX-2: the same action has the same label, key and icon everywhere: one table, and it
    /// is flow 7's §1.2 table (English and Arabic labels, keys, Lucide icons, groups).
    #[test]
    fn ac_ctx_2_the_vocabulary_is_the_flows_table() {
        use Group::*;
        let en = crate::i18n::LANGUAGES[0].strings;
        let ar = (crate::i18n::LANGUAGES.iter())
            .find(|l| l.code == "ar")
            .unwrap()
            .strings;
        let ctrl = |k: &'static str| match CTRL {
            true => Some(k),
            false => None,
        };
        // (action, EN, AR, key, icon, group) from docs/design/flows/context-menus.md §1.2;
        // keys with Ctrl are Cmd on macOS
        type Entry = (
            Action,
            &'static str,
            &'static str,
            Option<&'static str>,
            Icon,
            Group,
        );
        let table: [Entry; 21] = [
            (
                Action::Open,
                "Open",
                "فتح",
                Some("Enter"),
                Icon::ArrowUpRight,
                Primary,
            ),
            (
                Action::Play,
                "Play",
                "تشغيل",
                Some("Enter"),
                Icon::Play,
                Primary,
            ),
            (
                Action::Pause,
                "Pause",
                "إيقاف مؤقت",
                Some("Space"),
                Icon::Pause,
                Primary,
            ),
            (
                Action::Previous,
                "Previous",
                "السابق",
                Some("Shift+N"),
                Icon::SkipBack,
                Primary,
            ),
            (
                Action::Next,
                "Next",
                "التالي",
                Some("N"),
                Icon::SkipForward,
                Primary,
            ),
            (
                Action::PlayNext,
                "Play next",
                "تشغيل التالي",
                Some("Shift+Enter"),
                Icon::ListStart,
                Primary,
            ),
            (
                Action::AddToQueue,
                "Add to queue",
                "إضافة إلى قائمة الانتظار",
                None,
                Icon::ListPlus,
                Primary,
            ),
            (
                Action::Speed,
                "Speed",
                "السرعة",
                Some("[ ] \\"),
                Icon::Gauge,
                PlaybackView,
            ),
            (
                Action::Audio,
                "Audio",
                "الصوت",
                Some("A"),
                Icon::AudioLines,
                PlaybackView,
            ),
            (
                Action::Subtitles,
                "Subtitles",
                "الترجمة",
                Some("C"),
                Icon::Captions,
                PlaybackView,
            ),
            (
                Action::ActualSize,
                "Actual size",
                "الحجم الفعلي",
                Some("1"),
                Icon::ZoomIn,
                PlaybackView,
            ),
            (
                Action::Fit,
                "Fit to window",
                "ملاءمة النافذة",
                Some("0"),
                Icon::Scan,
                PlaybackView,
            ),
            (
                Action::FullScreen,
                "Full screen",
                "ملء الشاشة",
                Some("F"),
                Icon::Fullscreen,
                PlaybackView,
            ),
            (
                Action::Copy,
                "Copy",
                "نسخ",
                ctrl("Ctrl+C"),
                Icon::Copy,
                Group::Copy,
            ),
            (
                Action::ShowInFolder,
                "Show in folder",
                "إظهار في المجلد",
                None,
                Icon::FolderOpen,
                Locate,
            ),
            (
                Action::OpenWith,
                "Open with…",
                "فتح باستخدام…",
                None,
                Icon::AppWindow,
                Locate,
            ),
            (
                Action::OpenFile,
                "Open file…",
                "فتح ملف…",
                ctrl("Ctrl+O"),
                Icon::File,
                Locate,
            ),
            (
                Action::GoToNowPlaying,
                "Go to Now playing",
                "الانتقال إلى قيد التشغيل",
                None,
                Icon::Disc,
                Locate,
            ),
            (
                Action::Info,
                "Info",
                "معلومات",
                Some("I"),
                Icon::Info,
                Group::Info,
            ),
            (
                Action::RemoveFromQueue,
                "Remove from queue",
                "إزالة من قائمة الانتظار",
                Some("Del"),
                Icon::Close,
                Destructive,
            ),
            (
                Action::RemoveFolder,
                "Remove folder from library…",
                "إزالة المجلد من المكتبة…",
                None,
                Icon::FolderMinus,
                Destructive,
            ),
        ];
        for (a, label, label_ar, key, icon, group) in table {
            let v = vocab(a, en);
            assert_eq!((v.label, v.icon, v.group), (label, icon, group), "{a:?}");
            if key.is_some() {
                assert_eq!(v.key, key, "{a:?}");
            }
            assert_eq!(vocab(a, ar).label, label_ar, "{a:?}");
            assert_eq!(vocab(a, ar).key, v.key, "{a:?}: hints stay Latin");
        }
        // every action: one label in each language, no two actions share a label, and no label
        // carries a file name (fixed strings)
        let mut seen = std::collections::HashSet::new();
        for a in ALL {
            assert!(seen.insert(vocab(a, en).label), "{a:?}: a label used twice");
            assert!(!vocab(a, ar).label.is_empty());
            assert!(!vocab(a, en).label.contains("{}"));
        }
        // submenus: exactly the Player's three
        let subs: Vec<Action> = ALL.into_iter().filter(|a| vocab(*a, en).submenu).collect();
        assert_eq!(subs, [Action::Speed, Action::Audio, Action::Subtitles]);
    }

    /// AC-CTX-1: every place's rows come in the fixed group order, whatever order they were
    /// listed in.
    #[test]
    fn ac_ctx_1_rows_keep_the_group_order() {
        let s = State::new(Settings::default());
        let en = crate::i18n::LANGUAGES[0].strings;
        let sel = Selection { start: 0, end: 3 };
        for place in [
            Place::Sidebar(Route::Timeline),
            Place::Text(Field::Search, sel),
            Place::Text(Field::SettingsSearch, Selection::default()),
        ] {
            let groups: Vec<Group> = rows(&place, &s)
                .iter()
                .map(|r| vocab(r.action, en).group)
                .collect();
            assert!(groups.windows(2).all(|w| w[0] <= w[1]), "{place:?}");
        }
        let text = rows(&Place::Text(Field::Search, Selection::default()), &s);
        assert!(
            !text[0].enabled && !text[1].enabled,
            "nothing selected: Cut, Copy dimmed"
        );
        assert!(
            text[2].enabled,
            "Paste: always (the clipboard is not read on open)"
        );
        // a place with no rows today opens no menu
        assert!(rows(&Place::FloatPlayer, &s).is_empty());
        assert!(rows(&Place::QueueRow(0), &s).is_empty());
    }

    /// AC-CTX-5: type-to-select finds the next row by its first letters; the prefix starts again
    /// after 600 ms (checked on the next key: no timer).
    #[test]
    fn ac_ctx_5_type_to_select_resets_after_600_ms() {
        let rows = vec![
            Row::on(Action::Open),
            Row::on(Action::Rescan),
            Row::on(Action::ShowInFolder),
            Row::on(Action::RemoveFolder),
        ];
        let labels = [
            "Open",
            "Rescan",
            "Show in folder",
            "Remove folder from library…",
        ];
        let place = Place::Folder {
            dir: 0,
            path: "/p".into(),
        };
        let mut m = Menu::new(place, Point::ORIGIN, rows, false);
        let t0 = Instant::now();
        m.typed('r', t0, &labels);
        assert_eq!(m.focus, Some(1));
        m.typed('r', t0 + Duration::from_millis(100), &labels);
        assert_eq!(m.focus, Some(1), "\"rr\" matches nothing");
        m.typed('r', t0 + Duration::from_millis(800), &labels);
        assert_eq!(m.focus, Some(3), "a new prefix: the next row with R");
        m.typed('e', t0 + Duration::from_millis(900), &labels);
        assert_eq!(m.focus, Some(3), "\"re\": Remove stays");
    }

    /// AC-CTX-1 (text fields): Cut takes the selection out (multi-byte text kept whole), Copy's
    /// text is the selection, Paste replaces it.
    #[test]
    fn ac_ctx_1_the_edit_menu_cuts_and_pastes_on_char_boundaries() {
        let v = "صور العقبة 2026";
        let sel = Selection {
            start: "صور ".len(),
            end: "صور العقبة".len(),
        };
        assert_eq!(selected(v, sel), "العقبة");
        assert_eq!(replaced(v, sel, "").0, "صور  2026");
        assert_eq!(
            replaced(v, sel, "Aqaba"),
            ("صور Aqaba 2026".into(), "صور Aqaba".len())
        );
        // an offset inside a letter falls back to its start (never panics)
        let odd = Selection { start: 1, end: 3 };
        assert_eq!(selected(v, odd), "ص");
        let mut s = State::new(Settings::default());
        s.search = "beach sunset".into();
        let _ = s.update(Message::Ctx(Msg::Open(
            Place::Text(Field::Search, Selection { start: 5, end: 12 }),
            Point::ORIGIN,
            false,
        )));
        let _ = s.update(Message::Ctx(Msg::Pick(0)));
        assert_eq!(s.search, "beach", "Cut");
        assert!(s.ctx.is_none());
    }
}
