// SPDX-License-Identifier: GPL-3.0-or-later
//! The context menu: what each row does (ctx_msg, ctx_act, copy, text edits).

use super::*;
use crate::library::people::PeopleMsg;
use lucidra_core::sorting::Sort;

impl State {
    /// Closes the dialog; the focus goes back where it was.
    /// The right-click menus (`context.rs`): open, move, pick, close.
    pub(super) fn ctx_msg(&mut self, msg: context::Msg) -> Task<Message> {
        use lucidra_kit::context_menu::Key;
        let s = i18n::s();
        match msg {
            context::Msg::Open(place, at, keyboard) => {
                // (a dialog keeps the page's menus shut; the text fields in it have theirs)
                let in_dialog = matches!(place, Place::Text(Field::SettingsSearch, _));
                if self.modal != Modal::None && !in_dialog {
                    return Task::none();
                }
                if self.viewer.slideshow.active
                    && matches!(place, Place::ViewerImage | Place::ViewerError)
                {
                    return Task::none();
                }
                // the file-manager rule: a right-click outside the selection replaces it with that
                // tile; on a selected tile the menu is the selection's (`context::picked`). With
                // nothing selected it acts on the one tile and starts no mode (AC-CTX-3).
                if let Place::Tile { id, file, .. } = place
                    && let Some(which) = self.library_grid()
                    && self.select.active_in(which)
                {
                    let key = crate::select::Key { asset: id, file };
                    if !self.select.has(&key) {
                        self.select.only(which, key);
                    }
                }
                let rows = context::rows(&place, self);
                self.ctx = (!rows.is_empty())
                    .then(|| context::Menu::new(place, at, rows, keyboard).counted(self));
            }
            context::Msg::KeyOpen => {
                if self.modal != Modal::None {
                    return Task::none();
                }
                let place = match () {
                    _ if self.video.covers() => Some(Place::VideoStage),
                    _ if self.viewer.shown
                        && !self.viewer.files.is_empty()
                        && !self.viewer.slideshow.active =>
                    {
                        match self.viewer.slot().is_some_and(|s| s.error.is_some()) {
                            true => Some(Place::ViewerError),
                            false => Some(Place::ViewerImage),
                        }
                    }
                    _ => None,
                };
                if let Some(place) = place {
                    let w = self.window_size;
                    let at = Point::new(w.width / 2.0, w.height / 2.0);
                    let rows = context::rows(&place, self);
                    self.ctx =
                        (!rows.is_empty()).then(|| context::Menu::new(place, at, rows, true));
                }
            }
            context::Msg::Hover(i) => {
                if let Some(m) = self.ctx.as_mut() {
                    let sub = m
                        .rows
                        .get(i)
                        .filter(|r| r.enabled)
                        .and_then(|r| context::Sub::of(r.action));
                    // ponytail: the submenu opens as the pointer comes onto its row, with no
                    // 200 ms hover intent; add the intent (a deadline checked on pointer moves).
                    m.sub = sub.map(|sub| context::SubMenu {
                        parent: i,
                        sub,
                        focus: None,
                    });
                }
            }
            context::Msg::Pick(i) => {
                let Some(m) = self.ctx.as_ref() else {
                    return Task::none();
                };
                let Some(row) = m.rows.get(i).copied().filter(|r| r.enabled) else {
                    return Task::none();
                };
                if let Some(sub) = context::Sub::of(row.action) {
                    let m = self.ctx.as_mut().expect("checked");
                    let keyboard = m.focus.is_some();
                    m.sub = Some(context::SubMenu {
                        parent: i,
                        sub,
                        focus: keyboard.then_some(0),
                    });
                    return Task::none();
                }
                // the menu closes at once: the action's result shows immediately (motion.md)
                let place = self.ctx.take().expect("checked").place;
                return self.ctx_act(place, row.action);
            }
            context::Msg::Choose(choice) => {
                self.ctx = None;
                return match choice {
                    Choice::Speed(x) => self.video_msg(video::Msg::Speed(x)),
                    Choice::Audio(id) => self.video_msg(video::Msg::Audio(Some(id))),
                    Choice::Subtitle(id) => self.video_msg(video::Msg::Subtitle(id)),
                    Choice::LoadSubtitle => self.video_msg(video::Msg::LoadSubtitle),
                    Choice::Size(size) => self.video_msg(video::Msg::Size(size)),
                    Choice::Wallpaper(scope) => self.wallpaper(scope),
                };
            }
            context::Msg::Key(k) => {
                let Some(m) = self.ctx.as_ref() else {
                    return Task::none();
                };
                // an open submenu the keyboard is in takes the keys first
                if let Some(sub) = m.sub.filter(|sub| sub.focus.is_some()) {
                    let rows = context::sub_rows(sub.sub, self, s);
                    let n = rows.len().max(1);
                    let f = sub.focus.unwrap_or(0);
                    let choice = rows.get(f).map(|r| r.2);
                    let focus = match k {
                        Key::Up => (f + n - 1) % n,
                        Key::Down => (f + 1) % n,
                        Key::Home => 0,
                        Key::End => n - 1,
                        Key::Letter(_) => f,
                        Key::Out => {
                            if let Some(m) = self.ctx.as_mut() {
                                m.sub = None;
                            }
                            return Task::none();
                        }
                        Key::Activate | Key::Into => {
                            return match choice {
                                Some(c) => self.ctx_msg(context::Msg::Choose(c)),
                                None => Task::none(),
                            };
                        }
                    };
                    if let Some(sub) = self.ctx.as_mut().and_then(|m| m.sub.as_mut()) {
                        sub.focus = Some(focus);
                    }
                    return Task::none();
                }
                let m = self.ctx.as_mut().expect("checked");
                match k {
                    Key::Up => m.step(-1),
                    Key::Down => m.step(1),
                    Key::Home => m.focus = (!m.rows.is_empty()).then_some(0),
                    Key::End => m.focus = m.rows.len().checked_sub(1),
                    Key::Out => m.sub = None,
                    Key::Into | Key::Activate => {
                        let submenu = m
                            .focus
                            .and_then(|f| m.rows.get(f))
                            .map(|r| context::Sub::of(r.action).is_some());
                        if let (Some(f), Some(sub)) = (m.focus, submenu)
                            && (sub || k == Key::Activate)
                        {
                            return self.ctx_msg(context::Msg::Pick(f));
                        }
                    }
                    Key::Letter(c) => {
                        let labels: Vec<String> = (m.rows.iter())
                            .map(|r| m.label(r.action, s).to_string())
                            .collect();
                        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                        m.typed(c, Instant::now(), &labels);
                    }
                }
            }
            // (dismissed by a press outside: it fades out)
            context::Msg::Close => {
                if let Some(m) = self.ctx.take() {
                    self.fades.dismiss(m);
                }
            }
            context::Msg::Launched(open, Err(why)) => {
                self.ctx_failed = Some(context::Failed {
                    open,
                    why,
                    copy: false,
                });
            }
            context::Msg::Copied(Err(_)) => self.ctx_failed = Some(context::Failed::copy()),
            context::Msg::Copied(Ok(_)) => {
                self.notify(crate::activity::New::info(crate::activity::What::Copied))
            }
            context::Msg::Launched(_, Ok(())) | context::Msg::Nothing => {}
            context::Msg::DismissFailure => self.ctx_failed = None,
        }
        Task::none()
    }

    /// The catalog items a tile's menu acts on: the whole selection (`many`), else the tile's own,
    /// found again by its key (a catalog may have come in between).
    pub(crate) fn tile_targets(&self, item: u32, key: crate::select::Key, many: bool) -> Vec<u32> {
        let Some(cat) = self.library.catalog.as_ref() else {
            return vec![];
        };
        if many {
            return self.select.grid().map_or_else(Vec::new, |w| {
                self.select.items_in(cat, self.library.items_of(w))
            });
        }
        let same = |it: &lucidra_library::Item| crate::select::Key::of(it) == key;
        match cat.items.get(item as usize) {
            Some(it) if same(it) => vec![item],
            _ => cat
                .items
                .iter()
                .position(same)
                .map(|i| i as u32)
                .into_iter()
                .collect(),
        }
    }

    /// Does what a picked row says, on what the menu was opened on.
    pub(super) fn ctx_act(&mut self, place: Place, action: Action) -> Task<Message> {
        use lucidra_kit::float_player::Press as Fp;
        use lucidra_kit::now_playing::Press as Np;
        let file_job = |path: Option<std::path::PathBuf>, open: bool| -> Task<Message> {
            let Some(path) = path else {
                return Task::none();
            };
            Task::perform(
                crate::jobs::blocking("lucidra-menu-job", move || match open {
                    true => lucidra_platform::reveal::open_default(&path),
                    false => lucidra_platform::reveal::show_in_folder(&path),
                }),
                // (the menu closed at the pick: the result never touches a menu opened since)
                move |r| {
                    let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                    Message::Ctx(context::Msg::Launched(open, r))
                },
            )
        };
        match (place, action) {
            // the Player's picture
            (Place::VideoStage, Action::Play | Action::Pause) => {
                self.video_msg(video::Msg::PlayPause)
            }
            (Place::VideoStage, Action::FullScreen) => self.video_msg(video::Msg::Fullscreen),
            (Place::VideoStage | Place::OpenButton, Action::OpenFile) => pick_media(),
            (Place::OpenButton, Action::OpenList) => self.link_msg(links::LinkMsg::PickList),
            (Place::VideoStage | Place::OpenButton, Action::OpenLink) => {
                self.link_msg(links::LinkMsg::Ask)
            }
            (Place::Link(l), Action::Play) => self.link_msg(links::LinkMsg::Play(l)),
            (Place::Link(l), Action::AddFavorite | Action::RemoveFavorite) => {
                self.link_msg(links::LinkMsg::Keep(l))
            }
            (Place::Link(l), Action::ForgetLink) => self.link_msg(links::LinkMsg::Forget(l)),
            (Place::Link(_), Action::ClearLinks) => self.link_msg(links::LinkMsg::Clear),
            (Place::Origin(shelf), Action::From(o)) => {
                self.library_msg(library::Msg::Origin(shelf, o))
            }
            (Place::Sort(page), Action::SortBy(key)) => {
                let sort = self.library.sort(page).chosen(key);
                self.library_msg(library::Msg::Sort(page, sort))
            }
            (Place::Sort(page), Action::SortWay(key, desc)) => {
                self.library_msg(library::Msg::Sort(page, Sort { key, desc }))
            }
            // the Viewer
            (Place::ViewerImage, Action::ActualSize) => {
                self.viewer_msg(viewer::Msg::Zoom(viewer::zoom::Mode::Scale(1.0)))
            }
            (Place::ViewerImage, Action::Fit) => {
                self.viewer_msg(viewer::Msg::Zoom(viewer::zoom::Mode::Fit))
            }
            (Place::ViewerImage, Action::Fill) => {
                self.viewer_msg(viewer::Msg::Zoom(viewer::zoom::Mode::Fill))
            }
            (Place::ViewerImage, Action::FullScreen) => self.viewer_msg(viewer::Msg::Fullscreen),
            (Place::ViewerImage, Action::Info) => self.viewer_msg(viewer::Msg::Info),
            (Place::ViewerImage, Action::HideControls) => self.viewer_msg(viewer::Msg::Zen),
            (Place::VideoStage, Action::ShowInFolder) => {
                file_job(self.video.local().map(Into::into), false)
            }
            (Place::VideoStage, Action::MoveToTrash) => self.trash_film(),
            (Place::VideoStage, Action::HideControls) => self.video_msg(video::Msg::Hide),
            (Place::ViewerImage | Place::ViewerError, Action::ShowInFolder) => {
                file_job(self.viewer.current().cloned(), false)
            }
            (Place::ViewerImage | Place::ViewerError, Action::Rename) => {
                self.viewer_msg(viewer::Msg::Files(viewer::files::Act::Rename))
            }
            (Place::ViewerImage | Place::ViewerError, Action::MoveToTrash) => {
                self.viewer_msg(viewer::Msg::Files(viewer::files::Act::Ask))
            }
            (Place::ViewerImage, Action::OpenWith) => {
                file_job(self.viewer.current().cloned(), true)
            }
            (Place::ViewerImage, Action::CopyImage) => self.copy_image(),
            (Place::ViewerImage, Action::AddFavorite | Action::RemoveFavorite) => {
                self.favourite_shown()
            }
            // People (docs/specs/people.md): a person on the People page, a photo on their page
            (Place::Person(id), Action::NamePerson) => {
                self.go(Route::Person(id));
                self.library_msg(library::Msg::People(PeopleMsg::StartName(id)))
            }
            (Place::Person(id), Action::MergePerson) => {
                self.go(Route::Person(id));
                self.library_msg(library::Msg::People(PeopleMsg::AskMerge(id)))
            }
            (Place::Person(id), Action::HidePerson | Action::ShowPerson) => self.library_msg(
                library::Msg::People(PeopleMsg::Hide(id, action == Action::HidePerson)),
            ),
            // a library tile
            (
                Place::Tile {
                    item,
                    id,
                    file,
                    from,
                },
                Action::Open | Action::Play,
            ) => self.open_tile(item, crate::select::Key { asset: id, file }, from),
            (Place::Tile { id, file, .. }, Action::Select) => {
                self.select_msg(crate::select::Msg::Pick(crate::select::Key {
                    asset: id,
                    file,
                }))
            }
            // the rest act on every tile the menu is for: the selection, or this one (`targets`)
            (ref place @ Place::Tile { item, id, file, .. }, action) => {
                let many = context::picked(place, self) > 1;
                let key = crate::select::Key { asset: id, file };
                match action {
                    Action::MoveToTrash => self.select_msg(match self.select.has(&key) {
                        true => crate::select::Msg::Trash,
                        false => crate::select::Msg::TrashTile(key),
                    }),
                    Action::AddFavorite | Action::RemoveFavorite if many => {
                        self.favorite_selected()
                    }
                    Action::AddFavorite | Action::RemoveFavorite => {
                        self.library_msg(library::Msg::Favorite(id, action == Action::AddFavorite))
                    }
                    Action::IsFilm | Action::NotFilm | Action::Watched | Action::NotWatched => {
                        let targets = self.tile_targets(item, key, many);
                        self.library.say_film(&targets, action);
                        self.select_msg(crate::select::Msg::Key(
                            item,
                            key,
                            crate::library::From::Timeline,
                            crate::select::Act::Clear,
                        ))
                    }
                    _ => {
                        let targets = self.tile_targets(item, key, many);
                        let Some(cat) = self.library.catalog.as_ref() else {
                            return Task::none();
                        };
                        let first = targets.first().copied();
                        match action {
                            Action::Copy => {
                                let paths: Vec<_> = targets
                                    .iter()
                                    .filter(|&&i| !self.library.offline(i) && !cat.is_remote(i))
                                    .filter_map(|&i| cat.path(i))
                                    .collect();
                                match paths.is_empty() {
                                    true => Task::none(),
                                    false => {
                                        copy(lucidra_platform::clipboard::Content::Files(paths))
                                    }
                                }
                            }
                            Action::ShowInFolder | Action::OpenWith => file_job(
                                first.and_then(|i| cat.path(i)),
                                action == Action::OpenWith,
                            ),
                            Action::UseAsPhoto | Action::NotThisPerson => {
                                // (the permanent item ids: what the faces are keyed by)
                                let ids: Vec<_> = targets.iter().map(|&i| cat.item_id(i)).collect();
                                let msg = match (action, ids.first()) {
                                    (Action::UseAsPhoto, Some(&id)) => PeopleMsg::UseAsPhoto(id),
                                    (Action::NotThisPerson, Some(_)) => {
                                        PeopleMsg::NotThisPerson(ids)
                                    }
                                    _ => return Task::none(),
                                };
                                self.library_msg(library::Msg::People(msg))
                            }
                            _ => Task::none(),
                        }
                    }
                }
            }
            // a folder, a root
            (Place::Folder { dir, .. }, Action::Open) => {
                self.library_msg(library::Msg::Select(dir))
            }
            (Place::Folder { dir, .. }, Action::ShowInFolder) => {
                // (a folder shows itself in its parent, selected)
                let path = self.library.catalog.as_ref().and_then(|c| c.dir_path(dir));
                file_job(path, false)
            }
            (Place::Folder { path, .. }, Action::FilmFolder) => {
                let marks = self.library.catalog.as_ref().map(|c| &c.film_folders);
                let on = !marks.is_some_and(|m| m.contains(&path));
                self.library
                    .send(lucidra_library::Cmd::FilmFolder(path, on));
                Task::none()
            }
            (Place::Folder { dir, .. }, Action::Rescan | Action::RemoveFolder) => {
                let root = self.library.catalog.as_ref().and_then(|c| {
                    let d = c.dirs.get(dir as usize)?;
                    c.roots.get(d.root as usize).map(|r| r.id)
                });
                match (root, action) {
                    (Some(id), Action::Rescan) => self.library_msg(library::Msg::Rescan(id)),
                    (Some(id), _) => {
                        self.modal = Modal::RemoveFolder(id, None);
                        Task::none()
                    }
                    (None, _) => Task::none(),
                }
            }
            // a queue row
            (Place::QueueRow(i), Action::Play | Action::PlayNext | Action::RemoveFromQueue) => {
                // (`i` is the song; the player's keys act on a row)
                let Some(row) = self.player.queue.row_of(i) else {
                    return Task::none();
                };
                self.player.focus = Some(row);
                self.player_msg(player::Msg::Key(match action {
                    Action::Play => PlayerKey::Enter,
                    Action::PlayNext => PlayerKey::PlayNext,
                    _ => PlayerKey::Remove,
                }))
            }
            // the floating player
            (Place::FloatPlayer, Action::Play | Action::Pause) => {
                self.current_msg(current::Msg::Press(Fp::PlayPause))
            }
            (Place::FloatPlayer, Action::Previous) => {
                self.player_msg(player::Msg::Press(Np::Previous))
            }
            (Place::FloatPlayer, Action::Next) => self.player_msg(player::Msg::Press(Np::Next)),
            (Place::FloatPlayer, Action::GoToNowPlaying) => {
                self.current_msg(current::Msg::Press(Fp::Expand))
            }
            // the sidebar
            (Place::Sidebar(_), Action::CollapseSidebar) => self.step(Message::ToggleSidebar),
            (Place::Sidebar(_), Action::AddFolder) => self.library_msg(library::Msg::PickFolder),
            // a text field: its value and its setter
            (Place::Text(field, sel), _) => self.ctx_text(field, sel, action),
            _ => Task::none(),
        }
    }

    /// Set as wallpaper (the Viewer's menu, AC-WP-1): asks iced where the window is (an event,
    /// not a poll), then `wallpaper_at` acts.
    pub(super) fn wallpaper(&mut self, scope: lucidra_platform::wallpaper::Scope) -> Task<Message> {
        match self.window {
            Some(id) => window::position(id).map(move |p| Message::Wallpaper(scope, p)),
            None => self.wallpaper_at(scope, None),
        }
    }

    /// The window's centre as the OS's desktop measures it (physical px; a window the toolkit
    /// cannot place, as on Wayland, counts as at the desktop's origin), then the photo is set.
    pub(super) fn wallpaper_at(
        &mut self,
        scope: lucidra_platform::wallpaper::Scope,
        at: Option<Point>,
    ) -> Task<Message> {
        let (k, size) = (f64::from(self.device_scale()), self.window_size);
        let (x, y) = at.map_or((0.0, 0.0), |p| {
            (
                f64::from(p.x + size.width / 2.0) * k,
                f64::from(p.y + size.height / 2.0) * k,
            )
        });
        let spot = lucidra_platform::wallpaper::Spot {
            x,
            y,
            scale: f64::from(self.os_scale),
        };
        self.viewer_msg(viewer::Msg::Files(viewer::files::Act::Wallpaper(
            scope, spot,
        )))
    }

    /// Copy image (the Viewer's menu row, Ctrl+C): the picture on screen to the clipboard, on
    /// the clipboard thread (the pixels are the texture's shared bytes: nothing is copied on the
    /// UI thread).
    pub(super) fn copy_image(&mut self) -> Task<Message> {
        match viewer::picture(&self.viewer) {
            Some((width, height, pixels)) => copy(lucidra_platform::clipboard::Content::Image {
                width,
                height,
                rgba: Box::new(pixels),
            }),
            None => Task::none(),
        }
    }

    /// The text fields' edit menu: Cut, Copy, Paste (the clipboard read only now, on the
    /// pick), Select all.
    pub(super) fn ctx_text(
        &mut self,
        field: Field,
        sel: lucidra_kit::context_menu::Selection,
        action: Action,
    ) -> Task<Message> {
        use iced::widget::operation;
        let (value, id) = match field {
            Field::Search => (self.search.clone(), SEARCH_ID),
            Field::SettingsSearch => (self.find.query.clone(), SETTINGS_SEARCH_ID),
        };
        let set = move |v: String| match field {
            Field::Search => Message::Search(v),
            Field::SettingsSearch => Message::SettingsSearch(v),
        };
        let caret = |v: &str, bytes: usize| {
            iced::widget::text_input::Value::new(&v[..bytes.min(v.len())]).len()
        };
        match action {
            Action::Copy => iced::clipboard::write(context::selected(&value, sel).to_string()),
            Action::Cut => {
                let cut = context::selected(&value, sel).to_string();
                let (rest, at) = context::replaced(&value, sel, "");
                let to = caret(&rest, at);
                let task = self.step(set(rest));
                Task::batch([
                    iced::clipboard::write(cut),
                    task,
                    operation::focus(id),
                    operation::move_cursor_to(id, to),
                ])
            }
            Action::Paste => iced::clipboard::read().map(move |got| match got {
                Some(text) => {
                    // (one line: a field takes no line breaks)
                    let text = text.replace(['\r', '\n'], " ");
                    let (v, _) = context::replaced(&value, sel, &text);
                    set(v)
                }
                None => Message::Ctx(context::Msg::Nothing),
            }),
            Action::SelectAll => Task::batch([operation::focus(id), operation::select_all(id)]),
            _ => Task::none(),
        }
    }

    pub(crate) fn close_modal(&mut self) -> Task<Message> {
        // (the reset card sits over Settings: it closes first)
        if std::mem::take(&mut self.prefs.reset_ask) {
            return Task::none();
        }
        // (so do the smart categories' download and People's: the opt-in and Delete all face data)
        let sm = &mut self.library.smart;
        if sm.confirm || sm.faces_confirm || sm.delete_confirm {
            sm.confirm = false;
            sm.faces_confirm = false;
            sm.delete_confirm = false;
            return Task::none();
        }
        // (the confirm asked from Settings › Library goes back to it)
        if let Modal::RemoveFolder(_, Some(page)) | Modal::ConfirmXmp(Some(page)) = self.modal {
            self.modal = Modal::Settings(page);
            return Task::none();
        }
        self.modal = Modal::None;
        self.find.clear();
        self.mark = None;
        match self.focus_before.take() {
            Some(id) => iced::widget::operation::focus(id),
            None => Task::none(),
        }
    }
}
