// SPDX-License-Identifier: GPL-3.0-or-later
//! The stand-in for the OS's wallpaper that tests use (AC-WP-5): two screens side by side, what
//! each shows, and every call recorded. No test ever changes a real machine's wallpaper.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{Desktop, Failure, Previous, Resolved, Scope, Spot, Target};

/// One fake monitor: id, left edge in px, size, and what it shows.
#[derive(Debug, Clone)]
pub struct Screen {
    pub id: String,
    pub left: f64,
    pub size: (u32, u32),
    pub shows: Option<PathBuf>,
}

/// The fake desktop.
#[derive(Debug)]
pub struct Fake {
    pub screens: Mutex<Vec<Screen>>,
    /// Every `set` that reached it, in order.
    pub calls: Mutex<Vec<(Target, PathBuf)>>,
    /// `set` fails with this.
    pub fail: Mutex<Option<Failure>>,
    /// The OS cannot say what a screen shows (no Undo).
    pub blind: bool,
    /// The OS cannot say what is in use (the clean-up must delete nothing).
    pub blind_in_use: bool,
}

impl Fake {
    /// Two screens, `a` (1920 × 1080) and `b` (2560 × 1440, to its right), showing `a.jpg` and
    /// `b.jpg` in `dir`.
    pub fn two(dir: &Path) -> Fake {
        let screen = |id: &str, left, size, shows: &str| Screen {
            id: id.into(),
            left,
            size,
            shows: Some(dir.join(shows)),
        };
        Fake {
            screens: Mutex::new(vec![
                screen("a", 0.0, (1920, 1080), "a.jpg"),
                screen("b", 1920.0, (2560, 1440), "b.jpg"),
            ]),
            calls: Mutex::default(),
            fail: Mutex::default(),
            blind: false,
            blind_in_use: false,
        }
    }

    /// What screen `id` shows now.
    pub fn shows(&self, id: &str) -> Option<PathBuf> {
        let screens = self.screens.lock().unwrap();
        screens.iter().find(|s| s.id == id)?.shows.clone()
    }
}

impl Desktop for Fake {
    fn resolve(&self, scope: Scope, at: Spot) -> Result<Resolved, Failure> {
        let screens: Vec<super::Screen> = (self.screens.lock().unwrap().iter())
            .map(|s| super::Screen {
                id: s.id.clone(),
                rect: (
                    s.left,
                    0.0,
                    s.left + f64::from(s.size.0),
                    f64::from(s.size.1),
                ),
                px: s.size,
            })
            .collect();
        super::pick(&screens, at, scope)
    }

    fn previous(&self, target: &Target) -> Option<Previous> {
        if self.blind {
            return None;
        }
        let screens = self.screens.lock().unwrap();
        screens
            .iter()
            .filter(|s| match target {
                Target::All => true,
                Target::Screen(id) => *id == s.id,
            })
            .map(|s| Some((Target::Screen(s.id.clone()), s.shows.clone()?)))
            .collect()
    }

    fn set(&self, target: &Target, picture: &Path) -> Result<(), Failure> {
        if let Some(why) = self.fail.lock().unwrap().clone() {
            return Err(why);
        }
        self.calls
            .lock()
            .unwrap()
            .push((target.clone(), picture.to_path_buf()));
        for s in self.screens.lock().unwrap().iter_mut() {
            if match target {
                Target::All => true,
                Target::Screen(id) => *id == s.id,
            } {
                s.shows = Some(picture.to_path_buf());
            }
        }
        Ok(())
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        if self.blind_in_use {
            return None;
        }
        let screens = self.screens.lock().unwrap();
        Some(screens.iter().filter_map(|s| s.shows.clone()).collect())
    }
}
