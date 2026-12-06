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
}

/// The release that fills a placeholder page (its honest line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrives {
    Library,
    Player,
    Organise,
}

impl Route {
    pub const ALL: [Route; 14] = [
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
        }
    }

    /// The route of an id (`None`: an id this version does not know).
    pub fn of(id: &str) -> Option<Route> {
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
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Route::Timeline => Icon::Picture,
            Route::Folders => Icon::Folder,
            Route::Albums => Icon::Album,
            Route::Favorites => Icon::Heart,
            Route::SmartAlbums | Route::Ultrawide | Route::FourK => Icon::Sparkles,
            Route::NewSmartAlbum => Icon::Plus,
            Route::Music => Icon::Music,
            Route::Videos => Icon::Film,
            Route::Duplicates => Icon::Copy,
            Route::Wallpapers => Icon::Wallpaper,
            Route::Storage => Icon::HardDrive,
            Route::Trash => Icon::Trash,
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
        }
    }

    pub fn arrives(self) -> Arrives {
        match self {
            Route::Music | Route::Videos => Arrives::Player,
            Route::Duplicates | Route::Wallpapers | Route::Storage => Arrives::Organise,
            _ => Arrives::Library,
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
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_round_trip() {
        for (i, r) in Route::ALL.iter().enumerate() {
            assert_eq!(Route::of(r.id()), Some(*r));
            assert!(Route::ALL[..i].iter().all(|o| o.id() != r.id()));
            assert!(Route::ALL[..i].iter().all(|o| o.focus_id() != r.focus_id()));
        }
        assert_eq!(
            Route::of("settings"),
            None,
            "Settings is a dialog, not a page"
        );
        assert_eq!(Route::of(""), None);
    }

    #[test]
    fn back_and_forward_restore_the_previous_routes() {
        let mut h = History::new(Route::Timeline);
        assert!(!h.can_back() && !h.can_forward());
        assert!(h.go(Route::Music));
        assert!(h.go(Route::Videos));
        assert!(!h.go(Route::Videos), "same page: no step");
        assert!(h.back());
        assert_eq!(h.now(), Route::Music);
        assert!(h.back());
        assert_eq!(h.now(), Route::Timeline);
        assert!(!h.back());
        assert!(h.forward());
        assert_eq!(h.now(), Route::Music);
        // a new place drops what was ahead
        assert!(h.go(Route::Trash));
        assert!(!h.can_forward());
        assert!(h.back());
        assert_eq!(h.now(), Route::Music);
    }

    #[test]
    fn the_stack_is_bounded() {
        let mut h = History::new(Route::Timeline);
        for i in 0..(History::DEPTH * 3) {
            h.go(Route::ALL[i % 2 + 1]);
        }
        let mut steps = 0;
        while h.back() {
            steps += 1;
        }
        assert_eq!(steps, History::DEPTH);
    }
}
