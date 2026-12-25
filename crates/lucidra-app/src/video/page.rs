// SPDX-License-Identifier: GPL-3.0-or-later
//! YouTube's links in the Player (docs/specs/youtube.md): the video's addresses are found before the engine is
//! asked for it, by a job that ends when its [`Looking`] is dropped.
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lucidra_core::tube;
use lucidra_player::video::{Page, Pieces, Source};
use lucidra_sources::tube::{self as source, Film, Row, Tool, Trouble};

use super::playlist::Playlist;
use super::*;

/// What is known of the videos met since Nyra started, by their address. Kept nowhere else (AC-YT-8).
static KNOWN: Mutex<Option<HashMap<PathBuf, Known>>> = Mutex::new(None);

#[derive(Default)]
struct Known {
    title: String,
    film: Option<(Instant, Film)>,
}

/// YouTube's addresses live about six hours.
const FRESH: Duration = Duration::from_secs(4 * 60 * 60);

fn known<T>(f: impl FnOnce(&mut HashMap<PathBuf, Known>) -> T) -> T {
    let mut all = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}

/// The video's name, once known.
pub fn title(path: &Path) -> Option<String> {
    known(|k| k.get(path).map(|k| k.title.clone())).filter(|t| !t.is_empty())
}

fn film<T>(path: &Path, pick: impl FnOnce(&Film) -> T) -> Option<T> {
    known(|k| {
        let (at, film) = k.get(path)?.film.as_ref()?;
        (at.elapsed() < FRESH).then(|| pick(film))
    })
}

/// What the engine opens for `path` (it asks as the film opens).
pub fn addresses(path: &Path) -> Option<Page> {
    let source = |f: &Film, url: &String| match f.file(url) {
        Some(file) => Source::Pieces(Arc::new(Whole(file)), url.clone()),
        None => Source::Address(url.clone()),
    };
    film(path, |f| Page {
        picture: source(f, &f.url),
        sound: f.sound.as_ref().map(|s| source(f, s)),
        agent: f.agent.clone(),
    })
}

/// A file of YouTube's or of a server's, for the engines.
#[derive(Debug)]
pub struct Whole(pub source::File);

impl Pieces for Whole {
    fn size(&self) -> u64 {
        self.0.size
    }
    fn read_from(&self, at: u64) -> Box<dyn std::io::Read + Send> {
        Box::new(self.0.read_from(at))
    }
}

fn is_ready(path: &Path) -> bool {
    film(path, |_| ()).is_some()
}

pub(super) fn chapters(path: &Path) -> Vec<(f32, Option<String>)> {
    film(path, |f| f.chapters.clone()).unwrap_or_default()
}

/// Its addresses did not work (or not any more): the next try finds new ones.
pub(super) fn forget(path: &Path) {
    known(|k| k.get_mut(path).map(|k| k.film = None));
}

pub(super) fn keep(path: &Path, film: Film) {
    known(|k| {
        let k = k.entry(path.into()).or_default();
        k.title.clone_from(&film.title);
        k.film = Some((Instant::now(), film));
    });
}

/// A search under way; dropping it ends its helper (AC-YT-5).
#[derive(Debug)]
pub(super) struct Looking {
    pub path: PathBuf,
    stop: Arc<AtomicBool>,
}

impl Drop for Looking {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Runs `ask` with the helper, on a thread of its own. When YouTube changed, once more with a newer helper, if
/// there is one and Nyra may look for it (AC-YT-7).
fn job<T: Send + 'static>(
    path: &Path,
    updates: bool,
    ask: impl Fn(&Tool, &AtomicBool) -> Result<T, Trouble> + Send + 'static,
    then: impl FnOnce(PathBuf, Result<T, Trouble>) -> Msg + Send + 'static,
) -> (Looking, Task<Msg>) {
    let stop = Arc::new(AtomicBool::new(false));
    let looking = Looking {
        path: path.into(),
        stop: stop.clone(),
    };
    let work = move || {
        let exe = std::env::current_exe().map_err(|_| Trouble::Missing)?;
        let data = lucidra_core::paths::data_dir().unwrap_or_default();
        let tool = || Tool::find(&exe, &data).ok_or(Trouble::Missing);
        let first = tool()?;
        match ask(&first, &stop) {
            Err(Trouble::Broken(_)) if updates && source::update::fetch(&first, &data, &stop) => {
                ask(&tool()?, &stop)
            }
            answer => answer,
        }
    };
    let path = looking.path.clone();
    let answer = crate::jobs::blocking("lucidra-video-job", work);
    let task = Task::perform(answer, move |r| {
        then(path, r.unwrap_or(Err(Trouble::Stopped)))
    });
    (looking, task)
}

fn find(path: &Path, id: String, updates: bool) -> (Looking, Task<Msg>) {
    let at = path.to_path_buf();
    let ask = move |t: &Tool, stop: &AtomicBool| source::film(t, &id, stop).map(|f| keep(&at, f));
    job(path, updates, ask, Msg::Found)
}

fn find_list(
    path: &Path,
    list: String,
    video: Option<String>,
    updates: bool,
) -> (Looking, Task<Msg>) {
    let ask = move |t: &Tool, stop: &AtomicBool| source::list(t, &list, video.as_deref(), stop);
    job(path, updates, ask, Msg::Listed)
}

/// The failure's words: which kind (for [`hint`]), then the helper's own.
fn why(t: &Trouble) -> String {
    match t {
        Trouble::Gone(w) => format!("youtube gone: {w}"),
        Trouble::SignIn(w) => format!("youtube sign-in: {w}"),
        Trouble::Offline(w) => format!("youtube offline: {w}"),
        Trouble::Broken(w) => format!("youtube: {w}"),
        Trouble::Missing => "youtube-missing: yt-dlp is not beside this build of Nyra".into(),
        Trouble::Stopped => String::new(),
    }
}

/// What the error card says of a failure that began here.
pub fn hint(why: &str, s: &'static crate::i18n::Strings) -> Option<&'static str> {
    Some(match why.split_once(": ")?.0 {
        "youtube gone" => s.yt_gone,
        "youtube sign-in" => s.yt_sign_in,
        "youtube offline" => s.yt_offline,
        "youtube-missing" => s.yt_missing,
        "youtube" => s.yt_changed,
        _ => return None,
    })
}

impl Video {
    /// `path` is a page whose video is not found yet: looks for it, and the film waits. `None`: nothing to
    /// look for.
    pub(super) fn look_for(
        &mut self,
        start: f64,
        paused: bool,
        settings: &Settings,
    ) -> Option<Task<Msg>> {
        self.finding = None;
        let path = self.path.clone()?;
        let page = tube::of(&path)?;
        if is_ready(&path) {
            return None;
        }
        // (the film before would play on meanwhile)
        if let Some(e) = &self.engine {
            e.stop();
        }
        self.pending = Some((start, paused));
        let updates = settings.general.update_check;
        let ahead = self.ahead.take().filter(|a| a.path == path);
        let (looking, found) = match (ahead, page) {
            (Some(ahead), _) => (ahead, Task::none()),
            (
                None,
                tube::Page {
                    video: Some(id), ..
                },
            ) => find(&path, id, updates),
            (None, p) => find_list(&path, p.list.unwrap_or_default(), None, updates),
        };
        self.finding = Some(looking);
        let engine = match self.engine {
            Some(_) => Task::none(),
            None => self.start_engine(settings),
        };
        Some(Task::batch([found, engine]))
    }

    /// The playlist the playing video was opened from (AC-YT-3): it fills Up next when it comes.
    pub fn list_with(&mut self, page: tube::Page, settings: &Settings) -> Task<Msg> {
        let (Some(path), Some(list), Some(_)) = (&self.path, page.list, &page.video) else {
            return Task::none();
        };
        let (looking, task) = find_list(path, list, page.video, settings.general.update_check);
        self.listing = Some(looking);
        task
    }

    /// The next video of the list is made ready while this one plays (AC-YT-4).
    pub(super) fn look_ahead(&mut self, settings: &Settings) -> Task<Msg> {
        let next = self.list.next().filter(|_| self.loaded && self.online());
        let Some(path) = next.map(|n| n.path.clone()) else {
            return Task::none();
        };
        let id = tube::of(&path).and_then(|p| p.video);
        let under_way = self.ahead.as_ref().is_some_and(|a| a.path == path);
        match id {
            Some(id) if !under_way && !is_ready(&path) => {
                let (looking, task) = find(&path, id, settings.general.update_check);
                self.ahead = Some(looking);
                task
            }
            _ => Task::none(),
        }
    }

    /// A video's addresses came, or why not.
    pub(super) fn found(&mut self, path: &Path, r: Result<(), Trouble>) {
        if self.ahead.as_ref().is_some_and(|a| a.path == path) {
            self.ahead = None; // (its trouble is told when its turn comes)
            return;
        }
        if r == Err(Trouble::Stopped) || self.finding.as_ref().is_none_or(|f| f.path != path) {
            return;
        }
        self.finding = None;
        match r {
            // (no engine yet: it takes what waits when it comes)
            Ok(()) => {
                if let Some(e) = &self.engine
                    && let Some((start, paused)) = self.pending.take()
                {
                    e.load(path, start, paused);
                }
            }
            Err(t) => self.not_found(&t),
        }
    }

    fn not_found(&mut self, t: &Trouble) {
        self.finding = None;
        self.pending = None;
        self.waiting = None;
        self.failure = Some(Failure::Unplayable(why(t)));
        self.resume = None;
        self.menu = None;
        self.show_chrome();
    }

    /// A playlist came: it is opened, or it stands round the video that plays.
    pub(super) fn listed(
        &mut self,
        path: &Path,
        r: Result<Vec<Row>, Trouble>,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        // (the video beside its list may still be looked for: the link says which of the two this is)
        let beside = tube::of(path).is_some_and(|p| p.video.is_some());
        let alone = !beside;
        let looking = if beside { &self.listing } else { &self.finding };
        let asked = looking.as_ref().is_some_and(|l| l.path == path);
        if self.path.as_deref() != Some(path) || !asked {
            return Task::none();
        }
        self.listing = None;
        let rows = match r {
            Ok(rows) => rows,
            Err(Trouble::Stopped) => return Task::none(),
            Err(t) if alone => {
                self.not_found(&t);
                return Task::none();
            }
            // (the video plays; it only has no list)
            Err(_) => return Task::none(),
        };
        let mut paths: Vec<PathBuf> = Vec::with_capacity(rows.len() + 1);
        let mut lengths = HashMap::new();
        for row in rows {
            let at = PathBuf::from(tube::video(&row.id));
            known(|k| k.entry(at.clone()).or_default().title = row.title);
            lengths.insert(at.clone(), row.length);
            paths.push(at);
        }
        if beside && !paths.iter().any(|p| p == path) {
            paths.insert(0, path.into());
        }
        let mut list = Playlist::listed(None, paths);
        for e in &mut list.entries {
            e.length = lengths.get(&e.path).copied().flatten();
        }
        list.follow(if alone { Path::new("") } else { path });
        self.list = list;
        if beside {
            return self.look_ahead(settings);
        }
        self.step_to(self.list.entries.first().cloned(), settings, fx)
    }
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
