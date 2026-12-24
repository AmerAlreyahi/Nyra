// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's own servers (docs/specs/immich.md, ADR 0031): connecting one, its syncs, letting it go. The
//! address is in the settings, the key in the system's keyring; all the talking is done on worker threads.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use lucidra_core::remote::{self, ItemId, Page, Remote, Source};
use lucidra_core::settings_servers::{Server as Saved, ServerKind};
use lucidra_library::remote::{self as library, Fetched, Pictures, Shelf, Step, Sync, Synced};
use lucidra_sources::immich::{Fault, Immich, Server, Size};
use lucidra_sources::{address, keys, open};

use crate::app::{Message, State};
use crate::jobs::{Bus, blocking};

type Stopped = library::Stopped<Fault>;

/// What a sync tells while it runs.
static STEPS: Bus<Msg> = Bus::new();

#[derive(Debug, Clone)]
pub enum Msg {
    /// "Connect…", or "Change key" of a connected one.
    Ask(Option<Source>),
    Cancel,
    Address(String),
    Key(String),
    Shown(bool),
    Test,
    Tested(u64, Result<Server, Trouble>),
    Connect,
    Connected(u64, Result<(Server, Link), Trouble>),
    /// The servers of the last run, with their keys (`None`: the keyring did not give it).
    Opened(Vec<(Source, Option<Link>)>),
    Show(Source, bool),
    Sync(Source),
    Stop(Source),
    /// How far it is.
    Step(Source, Step),
    Synced(Source, Result<Synced, Stopped>),
    AskDisconnect(Source),
    KeepConnected,
    Disconnect,
    /// It is gone from this computer; `false`: not all of it (its key, or pictures of it).
    Gone(Source, bool),
}

/// A connection (its key inside, never shown).
#[derive(Debug, Clone)]
pub struct Link(Arc<Immich>);

/// Why connecting did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    BadAddress,
    NoKey,
    Server(Fault),
    /// The system's keyring did not take the key.
    Keyring,
}

/// The connect form.
#[derive(Debug, Clone)]
pub struct Form {
    pub address: String,
    pub key: String,
    pub shown: bool,
    /// Asking the server now.
    pub busy: bool,
    pub answer: Option<Result<Server, Trouble>>,
}

/// What a connected server is doing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Doing {
    #[default]
    Nothing,
    /// So many items so far.
    Syncing(u64),
    /// The last sync did not end well.
    Failed(Fault),
    /// The keyring has no key for it (or did not give it).
    NoKey,
}

#[derive(Default)]
pub struct Servers {
    pub form: Option<Form>,
    /// "Disconnect?" waits for its answer.
    pub leaving: Option<Source>,
    live: Vec<(Source, Doing, Arc<AtomicBool>)>,
    /// The form's last press; an older answer is dropped.
    press: u64,
}

impl Servers {
    pub fn doing(&self, s: &Source) -> Doing {
        let of = self.live.iter().find(|(id, ..)| id == s);
        of.map_or(Doing::NoKey, |(_, d, _)| d.clone())
    }

    /// What `s` is doing now (public for the pictures of the page).
    pub fn set(&mut self, s: Source, d: Doing) {
        match self.live.iter_mut().find(|(id, ..)| *id == s) {
            Some(l) => l.1 = d,
            None => self.live.push((s, d, Arc::default())),
        }
    }

    pub fn syncing(&self) -> Option<u64> {
        let n = |d: &Doing| match d {
            Doing::Syncing(n) => Some(*n),
            _ => None,
        };
        self.live.iter().find_map(|(_, d, _)| n(d))
    }
}

pub fn steps() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::StreamExt;
    STEPS.stream().map(Message::Servers)
}

/// Immich as the library's sync knows a server (the library itself has no way to the network).
struct Theirs<'a>(&'a Immich, Source);

impl library::Server for Theirs<'_> {
    type Fault = Fault;

    fn page(&self, page: u32, since: Option<i64>) -> Result<Page, Fault> {
        self.0.page(page, since)
    }

    fn months(&self) -> Result<Vec<(String, u64)>, Fault> {
        self.0.months()
    }

    fn month(&self, month: &str) -> Result<Vec<ItemId>, Fault> {
        self.0.month(month)
    }

    fn stale(&self, items: &[ItemId]) {
        for &item in items {
            open::stale(&Remote {
                source: self.1,
                item,
            });
        }
    }
}

/// Once, as the app starts: where copies are kept, and how the library gets a server's pictures.
pub fn start(cache: &Path) {
    open::keep_in(cache);
    let _ = library::PICTURES.set(Pictures {
        fetch: |at, large, to, stop| {
            let size = if large { Size::Preview } else { Size::Thumb };
            match open::fetch(at, size, to, stop) {
                Ok(()) => Fetched::Here,
                Err(Fault::Gone) => Fetched::None,
                Err(_) => Fetched::Later,
            }
        },
        keep: |source, put| open::keep(source, put).is_some(),
    });
}

/// Where the film at `path` plays from (the film engine asks, on its own thread).
pub fn film(path: &Path) -> Result<lucidra_player::Address, String> {
    let at = remote::parse(path).ok_or("server: no such item")?;
    let server = open::server(&at.source).ok_or("server: not connected")?;
    let (url, header) = (server.film(&at.item)).map_err(|f| format!("server: {f:?}"))?;
    Ok(lucidra_player::Address { url, header })
}

/// Whether the Viewer's `msg` is about the photo's file (written, moved, or shown in the file manager): what
/// a server's photo does not have (ADR 0031 §6).
pub fn changes_file(msg: &crate::viewer::Msg) -> bool {
    use crate::viewer::files::Act;
    use crate::viewer::{Key, Msg as V};
    match msg {
        V::Rotate(_) | V::ShowInFolder | V::Key(Key::RotateCw | Key::RotateCcw) => true,
        V::Files(act) => matches!(
            act,
            Act::Ask | Act::Trash | Act::Rename | Act::Wallpaper(..)
        ),
        _ => false,
    }
}

impl State {
    /// The servers of the last run are there again, and brought up to date.
    pub(crate) fn open_servers(&mut self) -> Task<Message> {
        let saved: Vec<(Source, String)> = (self.settings.servers.iter())
            .filter_map(|s| Some((s.id()?, s.address.clone())))
            .collect();
        if saved.is_empty() {
            return Task::none();
        }
        let load = move || {
            let link = |id: &Source, at: &str| {
                let key = keys::load(&account(id)).ok()?;
                Some(Link(Arc::new(Immich::new(at, &key))))
            };
            saved.iter().map(|(id, at)| (*id, link(id, at))).collect()
        };
        Task::perform(blocking("nyra-servers", load), |all: Option<Vec<_>>| {
            Message::Servers(Msg::Opened(all.unwrap_or_default()))
        })
    }

    pub(crate) fn servers_msg(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Ask(which) => {
                self.servers.press += 1;
                let known = which.and_then(|s| self.server(&s)).cloned();
                let known = known.as_ref();
                self.servers.form = Some(Form {
                    address: known.map_or(String::new(), |s| s.address.clone()),
                    key: String::new(),
                    shown: known.is_none_or(|s| s.shown),
                    busy: false,
                    answer: None,
                });
                use crate::view::settings::sources_page::{ADDRESS, KEY};
                return iced::widget::operation::focus(if known.is_some() { KEY } else { ADDRESS });
            }
            Msg::Cancel => {
                self.servers.press += 1;
                self.servers.form = None;
            }
            Msg::Address(text) => self.edit(|f| f.address = text),
            Msg::Key(text) => self.edit(|f| f.key = text),
            Msg::Shown(on) => {
                if let Some(f) = &mut self.servers.form {
                    f.shown = on;
                }
            }
            Msg::Test => {
                return self.ask_server(
                    |at, key| Immich::new(&at, &key).check().map_err(Trouble::Server),
                    Msg::Tested,
                );
            }
            Msg::Connect => return self.ask_server(connect, Msg::Connected),
            Msg::Tested(press, answer) => {
                if let (true, Some(f)) = (press == self.servers.press, &mut self.servers.form) {
                    f.busy = false;
                    f.answer = Some(answer);
                }
            }
            Msg::Connected(press, answer) => {
                let form = self
                    .servers
                    .form
                    .as_mut()
                    .filter(|_| press == self.servers.press);
                let Some(f) = form else {
                    // (cancelled meanwhile: what the press had saved goes again, unless it was there before)
                    if let Ok((server, _)) = answer
                        && self.server(&server.source).is_none()
                    {
                        let at = account(&server.source);
                        let forget = blocking("nyra-servers", move || keys::forget(&at).is_ok());
                        return Task::perform(forget, |_| Message::Servers(Msg::KeepConnected));
                    }
                    return Task::none();
                };
                match answer {
                    Ok((server, link)) => {
                        let saved = Saved {
                            kind: ServerKind::Immich,
                            address: link.0.base().to_string(),
                            source: remote::hex(&server.source),
                            user: server.user,
                            shown: f.shown,
                        };
                        self.servers.form = None;
                        self.settings.servers.retain(|s| s.source != saved.source);
                        self.settings.servers.push(saved);
                        self.remember();
                        return self.connected(server.source, link);
                    }
                    Err(t) => {
                        f.busy = false;
                        f.answer = Some(Err(t));
                    }
                }
            }
            Msg::Opened(all) => {
                let mut tasks = Vec::new();
                for (source, link) in all {
                    match link {
                        Some(link) => tasks.push(self.connected(source, link)),
                        None => self.servers.set(source, Doing::NoKey),
                    }
                }
                return Task::batch(tasks);
            }
            Msg::Show(source, on) => {
                for s in &mut self.settings.servers {
                    if s.id() == Some(source) {
                        s.shown = on;
                    }
                }
                self.remember();
                if on {
                    return self.sync_server(source);
                }
                self.stop_sync(&source);
                if let Some(shelf) = self.library.shelf() {
                    let hide = blocking("nyra-servers", move || shelf.show(source, false));
                    return Task::perform(hide, |_| Message::Servers(Msg::KeepConnected));
                }
            }
            Msg::Sync(source) => {
                open::wake(&source);
                return self.sync_server(source);
            }
            Msg::Stop(source) => self.stop_sync(&source),
            Msg::Step(source, step) => {
                if matches!(self.servers.doing(&source), Doing::Syncing(_)) {
                    self.servers.set(source, Doing::Syncing(step.done));
                    // (a first sync is a long run: the title bar shows it as it shows a folder's, unless a
                    // folder is being read, which has the place)
                    if step.of > 0 && self.library.progress.is_none() {
                        self.activity.on_progress(&progress(step), self.now);
                    }
                }
            }
            Msg::Synced(source, how) => {
                if self.library.progress.is_none() {
                    self.activity.on_idle(self.now);
                }
                if self.servers.live.iter().any(|(s, ..)| *s == source) {
                    let now = match how {
                        Err(Stopped::Server(f)) => Doing::Failed(f),
                        _ => Doing::Nothing,
                    };
                    self.servers.set(source, now);
                }
            }
            Msg::AskDisconnect(source) => self.servers.leaving = Some(source),
            Msg::KeepConnected => self.servers.leaving = None,
            Msg::Disconnect => {
                if let Some(source) = self.servers.leaving.take() {
                    return self.disconnect_server(source);
                }
            }
            Msg::Gone(source, whole) => {
                let _ = source;
                if !whole {
                    self.notify(crate::activity::New::info(
                        crate::activity::What::ServerLeft,
                    ));
                }
            }
        }
        Task::none()
    }

    /// The connected server `source`, as saved.
    pub fn server(&self, source: &Source) -> Option<&Saved> {
        self.settings
            .servers
            .iter()
            .find(|s| s.id() == Some(*source))
    }

    /// What people call the server whose folder is `root` (its address without the scheme).
    pub fn server_name(&self, root: &Path) -> Option<&str> {
        let source = remote::source_of(root)?;
        self.server(&source).map(|s| address::short(&s.address))
    }

    fn edit(&mut self, change: impl FnOnce(&mut Form)) {
        if let Some(f) = &mut self.servers.form {
            change(f);
            // (what was found belongs to the words it was asked with)
            f.answer = None;
            f.busy = false;
            self.servers.press += 1;
        }
    }

    /// Asks the server in the form, once per press.
    fn ask_server<T: Send + 'static>(
        &mut self,
        ask: impl FnOnce(String, String) -> Result<T, Trouble> + Send + 'static,
        then: fn(u64, Result<T, Trouble>) -> Msg,
    ) -> Task<Message> {
        self.servers.press += 1;
        let press = self.servers.press;
        let Some(f) = self.servers.form.as_mut().filter(|f| !f.busy) else {
            return Task::none();
        };
        let key = f.key.trim().to_string();
        let at = match address::base(&f.address) {
            None => Err(Trouble::BadAddress),
            Some(_) if key.is_empty() => Err(Trouble::NoKey),
            Some(at) => Ok(at),
        };
        match at {
            Err(t) => {
                f.answer = Some(Err(t));
                Task::none()
            }
            Ok(at) => {
                f.busy = true;
                f.answer = None;
                Task::perform(blocking("nyra-servers", move || ask(at, key)), move |r| {
                    let lost = || Err(Trouble::Server(Fault::Unreachable(String::new())));
                    Message::Servers(then(press, r.unwrap_or_else(lost)))
                })
            }
        }
    }

    fn connected(&mut self, source: Source, link: Link) -> Task<Message> {
        open::connect(source, link.0);
        self.servers.set(source, Doing::Nothing);
        self.sync_server(source)
    }

    fn sync_server(&mut self, source: Source) -> Task<Message> {
        let shown = self.server(&source).is_some_and(|s| s.shown);
        let idle = !matches!(self.servers.doing(&source), Doing::Syncing(_));
        let (Some(shelf), Some(server), true, true) =
            (self.library.shelf(), open::server(&source), shown, idle)
        else {
            return Task::none();
        };
        let (Some(data), Some(cache)) = (self.library.data.clone(), self.library.cache_dir())
        else {
            return Task::none();
        };
        self.servers.set(source, Doing::Syncing(0));
        let stop = Arc::new(AtomicBool::new(false));
        if let Some(l) = self.servers.live.iter_mut().find(|(s, ..)| *s == source) {
            l.2 = stop.clone();
        }
        let run = move || {
            shelf.show(source, true);
            sync(&server, source, &data, &cache, &shelf, &stop)
        };
        Task::perform(blocking("nyra-sync", run), move |r| {
            Message::Servers(Msg::Synced(source, r.unwrap_or(Err(Stopped::Catalog))))
        })
    }

    /// Every sync that runs ends after the page in hand (the Activity card's Stop).
    pub(crate) fn stop_syncs(&mut self) {
        for (_, _, stop) in &self.servers.live {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn stop_sync(&mut self, source: &Source) {
        if let Some((_, _, stop)) = self.servers.live.iter().find(|(s, ..)| s == source) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn disconnect_server(&mut self, source: Source) -> Task<Message> {
        self.stop_sync(&source);
        if self.server(&source).is_none() {
            return Task::none();
        }
        // (its film goes with it)
        let of_it = |p: &Path| remote::source_of(p) == Some(source);
        let film = match self.video.path.as_deref().is_some_and(of_it) {
            true => self.video_msg(crate::video::Msg::Close),
            false => Task::none(),
        };
        self.settings.servers.retain(|s| s.id() != Some(source));
        self.servers.live.retain(|(s, ..)| *s != source);
        self.remember();
        let (shelf, cache) = (self.library.shelf(), self.library.cache_dir());
        let leave = move || {
            // (first: from here on nothing of it is written)
            open::disconnect(&source);
            // (each is tried whatever became of the others)
            let key = keys::forget(&account(&source)).is_ok();
            let rest = match shelf.zip(cache) {
                Some((shelf, cache)) => shelf.close(source, &cache),
                None => false,
            };
            let copies = open::clear(&source).is_ok();
            key && rest && copies
        };
        let gone = Task::perform(blocking("nyra-servers", leave), move |whole| {
            Message::Servers(Msg::Gone(source, whole == Some(true)))
        });
        Task::batch([film, gone])
    }
}

/// A sync as the title bar's pill reads a scan.
fn progress(step: Step) -> lucidra_library::Progress {
    lucidra_library::Progress {
        root: 0,
        of: 1,
        done_roots: 0,
        found: step.of,
        done: step.done.min(step.of),
        changed: step.done,
        walked: true,
        paused: false,
    }
}

/// What the keyring lists the key under: the server and its user, by Nyra's number for them alone. One of them
/// has one key there, however its address was written, so replacing it or letting it go leaves none behind.
fn account(source: &Source) -> String {
    format!("Immich {}", remote::hex(source))
}

/// Asks who the server is, then keeps its key.
fn connect(at: String, key: String) -> Result<(Server, Link), Trouble> {
    let link = Immich::new(&at, &key);
    let server = link.check().map_err(Trouble::Server)?;
    keys::save(&account(&server.source), &key).map_err(|_| Trouble::Keyring)?;
    Ok((server, Link(Arc::new(link))))
}

fn sync(
    server: &Immich,
    source: Source,
    data: &Path,
    cache: &Path,
    shelf: &Shelf,
    stop: &AtomicBool,
) -> Result<Synced, Stopped> {
    Sync {
        server: &Theirs(server, source),
        source,
        data,
        cache,
        shelf,
    }
    .run(&mut |step| {
        STEPS.send(Msg::Step(source, step));
        !stop.load(Ordering::Relaxed)
    })
}

#[cfg(test)]
#[path = "servers_tests.rs"]
mod tests;
