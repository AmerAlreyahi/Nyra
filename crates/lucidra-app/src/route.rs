// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the library window is (every sidebar destination) and the back / forward stack
//! (PLAN.md §4.4). Settings is not a route: it is a dialog over the current page.
use lucidra_kit::icon::Icon;

use crate::i18n::Strings;

/// A sidebar destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    Timeline,
    Folders,
    Albums,
    Favorites,
    /// The smart albums as one page (the rail's single icon for the group).
    SmartAlbums,
    Ultrawide,
    FourK,
    NewSmartAlbum,
    Music,
    Videos,
    Duplicates,
    Wallpapers,
    Storage,
    Trash,
    Category(&'static str),
    /// The People page (docs/specs/people.md AC-PEOPLE-4), and the hidden people's page.
    People,
    PeopleHidden,
    /// One person's page (a permanent `people.id`).
    Person(i64),
}

/// What a page that is not built yet will hold: its empty state says so, honestly (polish
/// 2026-12-07: no "app shell" or "later step" talk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Soon {
    Albums,
    Smart,
    Videos,
    Duplicates,
    Wallpapers,
    Storage,
    Trash,
}

impl Route {
    pub const ALL: [Route; 16] = [
        Route::Timeline,
        Route::Folders,
        Route::Albums,
        Route::Favorites,
        Route::SmartAlbums,
        Route::Ultrawide,
        Route::FourK,
        Route::NewSmartAlbum,
        Route::Music,
        Route::Videos,
        Route::Duplicates,
        Route::Wallpapers,
        Route::Storage,
        Route::Trash,
        Route::People,
        Route::PeopleHidden,
    ];

    /// Its id in the settings file (`last_route`): stable, never shown.
    pub fn id(self) -> &'static str {
        match self {
            Route::Timeline => "timeline",
            Route::Folders => "folders",
            Route::Albums => "albums",
            Route::Favorites => "favorites",
            Route::SmartAlbums => "smart-albums",
            Route::Ultrawide => "smart-ultrawide",
            Route::FourK => "smart-4k",
            Route::NewSmartAlbum => "smart-new",
            Route::Music => "music",
            Route::Videos => "videos",
            Route::Duplicates => "duplicates",
            Route::Wallpapers => "wallpapers",
            Route::Storage => "storage",
            Route::Trash => "trash",
            Route::Category(_) => "category",
            Route::People => "people",
            Route::PeopleHidden => "people-hidden",
            Route::Person(_) => "person",
        }
    }

    /// Persistent `last_route` string (`"category:<id>"` for category pages).
    pub fn setting_id(self) -> String {
        match self {
            Route::Category(id) => format!("category:{id}"),
            // (a person page is not come back to: the People page is)
            Route::Person(_) => Route::People.id().to_string(),
            _ => self.id().to_string(),
        }
    }

    /// The route of an id (`None`: an id this version does not know).
    pub fn of(id: &str) -> Option<Route> {
        if let Some(cid) = id.strip_prefix("category:") {
            return lucidra_library::categories::by_id(cid).map(|c| Route::Category(c.id));
        }
        Route::ALL.into_iter().find(|r| r.id() == id)
    }

    /// Its sidebar row's keyboard focus id (focus goes back to it after a dialog).
    pub fn focus_id(self) -> &'static str {
        match self {
            Route::Timeline => "nav-timeline",
            Route::Folders => "nav-folders",
            Route::Albums => "nav-albums",
            Route::Favorites => "nav-favorites",
            Route::SmartAlbums => "nav-smart-albums",
            Route::Ultrawide => "nav-smart-ultrawide",
            Route::FourK => "nav-smart-4k",
            Route::NewSmartAlbum => "nav-smart-new",
            Route::Music => "nav-music",
            Route::Videos => "nav-videos",
            Route::Duplicates => "nav-duplicates",
            Route::Wallpapers => "nav-wallpapers",
            Route::Storage => "nav-storage",
            Route::Trash => "nav-trash",
            Route::Category(_) => "nav-smart-albums",
            Route::People | Route::Person(_) => "nav-people",
            Route::PeopleHidden => "nav-people-hidden",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Route::Timeline => Icon::Picture,
            Route::Folders => Icon::Folder,
            Route::Albums => Icon::Album,
            Route::Favorites => Icon::Heart,
            Route::SmartAlbums | Route::Ultrawide | Route::FourK | Route::Category(_) => {
                Icon::Sparkles
            }
            Route::NewSmartAlbum => Icon::Plus,
            Route::Music => Icon::Music,
            Route::Videos => Icon::Film,
            Route::Duplicates => Icon::Copy,
            Route::Wallpapers => Icon::Wallpaper,
            Route::Storage => Icon::HardDrive,
            Route::Trash => Icon::Trash,
            // ponytail: lucide "users" is not in the kit's font subset yet (D7 of the PR); the
            // face-like Eye stands in until the glyph is added.
            Route::People | Route::PeopleHidden | Route::Person(_) => Icon::Eye,
        }
    }

    pub fn title(self, s: &'static Strings) -> &'static str {
        match self {
            Route::Timeline => s.timeline,
            Route::Folders => s.folders,
            Route::Albums => s.albums,
            Route::Favorites => s.favorites,
            Route::SmartAlbums => s.smart_albums,
            Route::Ultrawide => s.ultrawide,
            Route::FourK => s.four_k,
            Route::NewSmartAlbum => s.new_smart_album,
            Route::Music => s.music,
            Route::Videos => s.videos,
            Route::Duplicates => s.duplicates,
            Route::Wallpapers => s.wallpapers,
            Route::Storage => s.storage,
            Route::Trash => s.trash,
            Route::Category(id) => lucidra_library::categories::by_id(id)
                .map_or(s.smart_albums, |c| c.name(s.app_name == "نيرا")),
            Route::People | Route::Person(_) => s.people,
            Route::PeopleHidden => s.people_hidden_t,
        }
    }

    /// What a page that is not built yet says it will be (its empty state's heading and line).
    pub fn soon(self) -> Soon {
        match self {
            Route::Albums => Soon::Albums,
            Route::Videos | Route::Music => Soon::Videos,
            Route::Duplicates => Soon::Duplicates,
            Route::Wallpapers => Soon::Wallpapers,
            Route::Storage => Soon::Storage,
            Route::Trash => Soon::Trash,
            _ => Soon::Smart,
        }
    }
}

/// The back / forward stack, as a browser's: going somewhere new drops what was ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct History {
    back: Vec<Route>,
    now: Route,
    forward: Vec<Route>,
}

impl History {
    /// How far back the stack reaches (old steps fall off the bottom).
    pub const DEPTH: usize = 100;

    pub fn new(now: Route) -> History {
        History {
            back: Vec::new(),
            now,
            forward: Vec::new(),
        }
    }

    pub fn now(&self) -> Route {
        self.now
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Shows `to`; the page shown before is one step back. Going where it already is does nothing.
    pub fn go(&mut self, to: Route) -> bool {
        if to == self.now {
            return false;
        }
        if self.back.len() == Self::DEPTH {
            self.back.remove(0);
        }
        self.back.push(std::mem::replace(&mut self.now, to));
        self.forward.clear();
        true
    }

    pub fn back(&mut self) -> bool {
        match self.back.pop() {
            Some(to) => {
                self.forward.push(std::mem::replace(&mut self.now, to));
                true
            }
            None => false,
        }
    }

    pub fn forward(&mut self) -> bool {
        match self.forward.pop() {
            Some(to) => {
                self.back.push(std::mem::replace(&mut self.now, to));
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
