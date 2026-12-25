// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's own servers (docs/specs/immich.md, docs/specs/music-servers.md, docs/specs/service-pages.md, ADR 0031,
//! ADR 0033): connecting one, its syncs, letting it go. The address is in the settings, the key in the system's
//! keyring; all the talking is done on worker threads.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use lucidra_core::remote::{self, Source};
use lucidra_core::settings_servers::{Server as Saved, ServerKind};
use lucidra_library::remote::{self as library, Step, Synced};
use lucidra_sources::immich::{Fault, Server};
use lucidra_sources::open::Client;
use lucidra_sources::{address, keys, open};

use crate::app::{Message, State};
use crate::jobs::{Bus, blocking};

mod clients;
mod far;
mod files;
mod form;
mod job;
mod told;
use clients::account;
pub use clients::{DOWN, cover, film, heart, song, start, tags};
pub use files::{Draft, Pick, Preview, Shelfful};
pub use form::{Form, Given, Trouble};
pub use job::Moved;

use lucidra_library::mirror::{Did, Halt, Plan, Step as FileStep};

type Stopped = library::Stopped<Fault>;

/// What a sync tells while it runs.
static STEPS: Bus<Msg> = Bus::new();

#[derive(Debug, Clone)]
pub enum Msg {
    /// A service's own page, or the list of them.
    Page(Option<ServerKind>),
    /// Sign in again to a connected one, or for the first time.
    Ask(ServerKind, Option<Source>),
    Cancel,
    Address(String),
    User(String),
    Key(String),
    /// With an API key, not a name and password.
    ByKey(bool),
    /// The certificate it showed is the user's own server's.
    Trust,
    Test,
    Tested(u64, Result<Server, Trouble>),
    Connect,
    Connected(u64, Result<(Server, Link), Trouble>),
    /// The servers of the last run, with their keys (`None`: the keyring did not give it).
    Opened(Vec<(Source, Option<Link>)>),
    /// "Change…": what it should do.
    Choose(Source),
    Pick(Pick),
    PickCopies,
    PickedCopies(Option<std::path::PathBuf>),
    Room(Option<u64>),
    Albums(Source, Result<Vec<Shelfful>, Fault>),
    /// Start, or see first what will change.
    Start,
    Planning(Source),
    Planned(u64, Result<Arc<Plan>, Halt<Fault>>),
    List(bool),
    NotYet,
    /// Start what was shown.
    Go,
    /// Deletes that waited are shown.
    Review(Source),
    Show(Source, bool),
    Hearts(Source, bool),
    /// "Tell the server what I play".
    Tell(Source, bool),
    /// Half of the song may have been heard now.
    Heard,
    /// The server was told, or did not listen: nothing follows.
    Told,
    Sync(Source),
    /// Also on a metered connection, or in Saver mode.
    SyncAnyway(Source),
    Pause(Source),
    /// How far its list is, and its files.
    Step(Source, Step),
    File(Source, FileStep),
    /// Files it moved to the trash here, and the ones it left out.
    Left(Source, Did),
    Synced(Source, Result<Synced, Stopped>, Result<Moved, Halt<Fault>>),
    /// So many items of each are here too.
    Twins(Vec<(Source, u64)>),
    /// "See the 2": the files that were left out.
    Bad(bool),
    AskDisconnect(Source),
    /// What it has brought here: files and bytes.
    Copies(Source, u64, u64),
    /// Its copies go to the trash with it.
    TrashCopies(bool),
    KeepConnected,
    Disconnect,
    /// It is gone from this computer, and these copies went to the trash; `false`: not all of it went (its key, or
    /// pictures of it).
    Gone(Source, bool, Vec<std::path::PathBuf>),
}

/// The kinds there are, in the order of their names ([`crate::settings_search::SERVERS`]).
pub const KINDS: [ServerKind; 2] = [ServerKind::Immich, ServerKind::Music];

/// What to call a server where there is little room: a music server says what it is ("navidrome 0.66").
pub fn short_name(s: &Saved) -> String {
    let said = s.version.split(' ').next().unwrap_or_default();
    match s.kind == ServerKind::Music && said.starts_with(|c: char| c.is_ascii_alphabetic()) {
        true => said[..1].to_uppercase() + &said[1..],
        false => kind_name(s.kind).into(),
    }
}

pub fn kind_name(kind: ServerKind) -> &'static str {
    let i = KINDS.iter().position(|k| *k == kind).unwrap_or(0);
    crate::settings_search::SERVERS[i]
}

/// A connection (its key inside, never shown).
#[derive(Debug, Clone)]
pub struct Link(Arc<Client>);

/// What a connected server is doing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Doing {
    #[default]
    Nothing,
    /// Reading its list: so many items so far.
    Syncing(u64),
    /// Finding what goes where.
    Planning,
    Files(FileStep),
    /// The user paused it.
    Paused,
    /// It waits for a connection that is not metered, or for Saver mode to end.
    Held,
    /// So many deletes wait for a yes.
    Waiting(usize),
    /// The last sync did not end well: the server, or this computer.
    Failed(Fault),
    Halted(Halt<Fault>),
    /// The keyring has no key for it (or did not give it).
    NoKey,
}

impl Doing {
    pub fn is_busy(&self) -> bool {
        matches!(self, Doing::Syncing(_) | Doing::Planning | Doing::Files(_))
    }
}

/// A server that is connected now.
struct Live {
    id: Source,
    doing: Doing,
    stop: Arc<AtomicBool>,
    /// The user's Pause ends the sync that runs.
    paused: bool,
    /// What the last sync that moved files did.
    did: Option<Did>,
    /// Items whose file is here too.
    twins: u64,
}

/// "Disconnect?" waits for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leaving {
    pub source: Source,
    /// Files it brought here, and their bytes.
    pub copies: (u64, u64),
    pub trash: bool,
}

#[derive(Default)]
pub struct Servers {
    /// The service whose page is open.
    pub page: Option<ServerKind>,
    pub form: Option<Form>,
    pub draft: Option<Draft>,
    pub preview: Option<Preview>,
    pub leaving: Option<Leaving>,
    /// The files that were left out are listed.
    pub bad: bool,
    /// How many items a server said it has as it was connected.
    pub found: Option<(Source, u64)>,
    /// Items read so far for a plan.
    pub found_so_far: u64,
    live: Vec<Live>,
    told: told::Told,
    /// The form's (or the plan's) last press; an older answer is dropped.
    press: u64,
    /// Tells the last press that nobody waits for it any more.
    dropped: Arc<AtomicBool>,
    planning: Option<Arc<AtomicBool>>,
    /// The library's own files at its last rest.
    own: u64,
    /// When what waits was last tried again.
    tried: Option<std::time::Instant>,
}

impl Servers {
    pub fn doing(&self, s: &Source) -> Doing {
        let of = self.live.iter().find(|l| l.id == *s);
        of.map_or(Doing::NoKey, |l| l.doing.clone())
    }

    /// What `s` is doing now (public for the pictures of the page).
    pub fn set(&mut self, s: Source, d: Doing) {
        match self.live(&s) {
            Some(l) => l.doing = d,
            None => self.live.push(Live {
                id: s,
                doing: d,
                stop: Arc::default(),
                paused: false,
                did: None,
                twins: 0,
            }),
        }
    }

    fn live(&mut self, s: &Source) -> Option<&mut Live> {
        self.live.iter_mut().find(|l| l.id == *s)
    }

    fn is_paused(&self, s: &Source) -> bool {
        self.live.iter().any(|l| l.id == *s && l.paused)
    }

    /// What the last sync that moved files did.
    pub fn did(&self, s: &Source) -> Option<&Did> {
        self.live.iter().find(|l| l.id == *s)?.did.as_ref()
    }

    /// (for the pictures of the page)
    pub fn set_did(&mut self, s: &Source, did: Did) {
        if let Some(l) = self.live(s) {
            l.did = Some(did);
        }
    }

    /// Its items whose file is here too, and so shows in their place.
    pub fn twins(&self, s: &Source) -> u64 {
        (self.live.iter().find(|l| l.id == *s)).map_or(0, |l| l.twins)
    }

    pub fn syncing(&self) -> Option<u64> {
        let n = |d: &Doing| match d {
            Doing::Syncing(n) => Some(*n),
            _ => None,
        };
        self.live.iter().find_map(|l| n(&l.doing))
    }

    /// What was pressed before counts no more; the flag that will say so of this one.
    fn next_press(&mut self) -> Arc<AtomicBool> {
        self.press += 1;
        self.dropped.store(true, Ordering::Relaxed);
        self.dropped = Arc::default();
        self.dropped.clone()
    }

    /// No service's page is open, nor what was on it.
    pub(crate) fn close(&mut self) {
        if let Some(stop) = self.planning.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.next_press();
        (self.page, self.form, self.draft) = (None, None, None);
        (self.preview, self.leaving, self.bad) = (None, None, false);
        self.found_so_far = 0;
    }

    /// What Esc undoes on the service's page, the last thing opened first; `None`: nothing of it is open.
    pub fn escape(&self) -> Option<Msg> {
        if self.leaving.is_some() {
            return Some(Msg::KeepConnected);
        }
        if self.preview.is_some() {
            return Some(Msg::NotYet);
        }
        if self.bad {
            return Some(Msg::Bad(false));
        }
        if self.form.is_some() || self.draft.is_some() {
            return Some(Msg::Cancel);
        }
        self.page.map(|_| Msg::Page(None))
    }
}

pub fn steps() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::StreamExt;
    STEPS.stream().map(Message::Servers)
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
        self.hearts_kept_here();
        let saved: Vec<(Source, Given)> = (self.settings.servers.iter())
            .filter_map(|s| {
                let given = Given {
                    kind: s.kind,
                    at: s.address.clone(),
                    user: s.user.clone(),
                    key: String::new(),
                    signs_in: false,
                    trusted: lucidra_sources::cert::parse(&s.certificate),
                    dropped: Arc::default(),
                };
                Some((s.id()?, given))
            })
            .collect();
        if saved.is_empty() {
            return Task::none();
        }
        let load = move || {
            let link = |(id, given): (Source, Given)| {
                let key = keys::load(&account(given.kind, &id)).ok();
                let link = key.map(|key| Link(Arc::new(clients::client(&Given { key, ..given }))));
                (id, link)
            };
            saved.into_iter().map(link).collect()
        };
        Task::perform(blocking("nyra-servers", load), |all: Option<Vec<_>>| {
            Message::Servers(Msg::Opened(all.unwrap_or_default()))
        })
    }

    pub(crate) fn servers_msg(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Page(page) => {
                self.servers.close();
                self.servers.page = page;
                let opened = match page.map(|kind| (kind, self.server_of(kind))) {
                    None => Task::none(),
                    Some((kind, None)) => self.ask_form(kind, None),
                    // (connected, and never started: it waits for what it should do)
                    Some((_, Some((id, false)))) => self.choose(id),
                    Some(_) => Task::none(),
                };
                return Task::batch([opened, crate::app::settings_to_top()]);
            }
            Msg::Ask(kind, which) => {
                self.servers.page = Some(kind);
                return self.ask_form(kind, which);
            }
            Msg::Cancel => {
                self.halt_plan();
                self.servers.next_press();
                self.servers.form = None;
                self.servers.draft = None;
                // (nothing else is on the page of one that does nothing yet)
                let runs = self.servers.page.and_then(|kind| self.server_of(kind));
                if !runs.is_some_and(|(_, started)| started) {
                    self.servers.page = None;
                }
                return crate::app::settings_to_top();
            }
            Msg::Address(text) => self.edit(|f| (f.address, f.trusted) = (text, None)),
            Msg::User(text) => self.edit(|f| f.user = text),
            Msg::Key(text) => self.edit(|f| f.key = text),
            Msg::ByKey(on) => self.edit(|f| (f.by_key, f.key) = (on, String::new())),
            Msg::Trust => {
                let print = self.servers.form.as_ref().and_then(Form::untrusted);
                if let Some((print, _)) = print {
                    self.edit(|f| f.trusted = Some(print));
                    return self.ask_server(form::check, Msg::Tested);
                }
            }
            Msg::Test => return self.ask_server(form::check, Msg::Tested),
            Msg::Connect => return self.ask_server(form::connect, Msg::Connected),
            Msg::Tested(press, answer) => {
                if let (true, Some(f)) = (press == self.servers.press, &mut self.servers.form) {
                    f.busy = false;
                    f.answer = Some(answer);
                }
            }
            Msg::Connected(press, answer) => return self.signed_in(press, answer),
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
            Msg::Choose(source) => {
                return Task::batch([self.choose(source), crate::app::settings_to_top()]);
            }
            Msg::Pick(p) => return self.pick(p),
            Msg::PickCopies => {
                return crate::library::pick_folder_with(|p| {
                    Message::Servers(Msg::PickedCopies(p))
                });
            }
            Msg::PickedCopies(at) => return self.picked_copies(at),
            Msg::Room(room) => {
                if let Some(d) = &mut self.servers.draft {
                    d.room = room;
                }
            }
            Msg::Albums(source, all) => {
                if let Some(d) = (self.servers.draft.as_mut()).filter(|d| d.source == source) {
                    d.albums = Some(all);
                }
            }
            Msg::Start => return self.start_or_show(),
            Msg::Planning(source) => {
                if self.servers.doing(&source).is_busy() {
                    self.servers.set(source, Doing::Planning);
                }
            }
            Msg::Planned(press, plan) => self.planned(press, plan),
            Msg::List(on) => {
                if let Some(p) = &mut self.servers.preview {
                    p.list = on;
                }
            }
            Msg::NotYet => self.servers.preview = None,
            Msg::Go => {
                let plan = self.servers.preview.as_ref().map(|p| p.plan.clone());
                return Task::batch([self.start_sync(plan), crate::app::settings_to_top()]);
            }
            Msg::Review(source) => return self.review(source),
            Msg::Show(source, on) => {
                self.change(&source, |s| s.shown = on);
                if let Some(shelf) = self.library.shelf() {
                    let show = blocking("nyra-servers", move || shelf.show(source, on));
                    return Task::perform(show, |_| Message::Servers(Msg::Told));
                }
            }
            Msg::Hearts(source, on) => {
                self.change(&source, |s| s.hearts = on);
                self.hearts_kept_here();
            }
            Msg::Tell(source, on) => {
                self.change(&source, |s| s.tell = on);
                if !on {
                    self.tell_no_more();
                }
            }
            Msg::Heard => return self.heard(std::time::Instant::now()),
            Msg::Told => {}
            Msg::Sync(source) => {
                open::wake(&source);
                self.library.look_again(&source);
                return self.run_sync(source, None, false);
            }
            Msg::SyncAnyway(source) => return self.run_sync(source, None, true),
            Msg::Pause(source) => {
                if let Some(l) = self.servers.live(&source) {
                    l.paused = true;
                }
                self.stop_sync(&source);
            }
            Msg::Step(source, step) => match self.servers.doing(&source) {
                Doing::Syncing(_) => {
                    self.servers.set(source, Doing::Syncing(step.done));
                    if step.of > 0 {
                        self.feed_sync(Some(step));
                    }
                }
                _ if self.servers.planning.is_some() => self.servers.found_so_far = step.done,
                _ => {}
            },
            Msg::File(source, step) => self.file_step(source, step),
            Msg::Left(source, did) => return self.left(source, did),
            Msg::Synced(source, listed, moved) => return self.synced(source, listed, moved),
            Msg::Twins(all) => {
                for (source, n) in all {
                    if let Some(l) = self.servers.live(&source) {
                        l.twins = n;
                    }
                }
            }
            Msg::Bad(on) => self.servers.bad = on,
            Msg::AskDisconnect(source) => {
                self.servers.leaving = Some(Leaving {
                    source,
                    copies: (0, 0),
                    trash: false,
                });
                if let Some(data) = self.library.data.clone() {
                    let count = move || {
                        let all = lucidra_library::mirror::copies(&data, &source);
                        (all.len() as u64, all.iter().map(|c| c.1).sum())
                    };
                    return Task::perform(blocking("nyra-servers", count), move |n| {
                        let (n, bytes) = n.unwrap_or_default();
                        Message::Servers(Msg::Copies(source, n, bytes))
                    });
                }
            }
            Msg::Copies(source, n, bytes) => {
                if let Some(l) = (self.servers.leaving.as_mut()).filter(|l| l.source == source) {
                    l.copies = (n, bytes);
                }
            }
            Msg::TrashCopies(on) => {
                if let Some(l) = &mut self.servers.leaving {
                    l.trash = on;
                }
            }
            Msg::KeepConnected => self.servers.leaving = None,
            Msg::Disconnect => {
                if let Some(leaving) = self.servers.leaving.take() {
                    return self.disconnect_server(leaving);
                }
            }
            Msg::Gone(source, whole, trashed_here) => {
                let trashed = !trashed_here.is_empty();
                let left = self.left(
                    source,
                    Did {
                        trashed_here,
                        ..Did::default()
                    },
                );
                if !whole {
                    self.notify(crate::activity::New::info(
                        crate::activity::What::ServerLeft,
                    ));
                }
                if trashed {
                    self.library.send(lucidra_library::Cmd::Rescan(None));
                }
                return left;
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

    /// The connected server of a kind, and whether it was started.
    // ponytail: one server of a kind on its page (the rest works with several); a list when somebody has two.
    pub fn server_of(&self, kind: ServerKind) -> Option<(Source, bool)> {
        let of = (self.settings.servers.iter()).filter(|s| s.kind == kind);
        of.filter_map(|s| Some((s.id()?, s.started))).next()
    }

    /// What people call the server whose folder is `root` (its address without the scheme).
    pub fn server_name(&self, root: &Path) -> Option<&str> {
        let source = remote::source_of(root)?;
        self.server(&source).map(|s| address::short(&s.address))
    }

    fn change(&mut self, source: &Source, f: impl Fn(&mut Saved)) {
        let of = |s: &&mut Saved| s.id() == Some(*source);
        self.settings.servers.iter_mut().filter(of).for_each(f);
        self.remember();
    }

    /// Hearts of these servers' items are not told to them (AC-SYNC-12).
    fn hearts_kept_here(&self) {
        let own = (self.settings.servers.iter()).filter(|s| !s.hearts);
        clients::keep_hearts(own.filter_map(Saved::id).collect());
    }

    fn connected(&mut self, source: Source, link: Link) -> Task<Message> {
        open::connect(source, link.0);
        self.servers.set(source, Doing::Nothing);
        match self.server(&source).is_some_and(|s| s.files.by_itself) {
            true => self.run_sync(source, None, false),
            false => Task::none(),
        }
    }

    /// Every sync that runs ends after what it has in hand (the Activity card's Stop).
    pub(crate) fn stop_syncs(&mut self) {
        for l in &mut self.servers.live {
            if l.doing.is_busy() {
                l.paused = true;
            }
            l.stop.store(true, Ordering::Relaxed);
        }
    }

    fn stop_sync(&mut self, source: &Source) {
        if let Some(l) = self.servers.live(source) {
            l.stop.store(true, Ordering::Relaxed);
        }
    }

    fn disconnect_server(&mut self, leaving: Leaving) -> Task<Message> {
        let source = leaving.source;
        self.stop_sync(&source);
        let of = |s: &Saved| (s.kind, s.files.copies.clone());
        let Some((kind, copies)) = self.server(&source).map(of) else {
            return Task::none();
        };
        // (its film goes with it, and its songs)
        let of_it = |p: &Path| remote::source_of(p) == Some(source);
        let film = match self.video.path.as_deref().is_some_and(of_it) {
            true => self.video_msg(crate::video::Msg::Close),
            false => Task::none(),
        };
        let songs = self.player.forget(&of_it, &mut self.settings.player);
        self.settings.servers.retain(|s| s.id() != Some(source));
        self.servers.live.retain(|l| l.id != source);
        (self.servers.page, self.servers.draft) = (None, None);
        self.remember();
        let (shelf, cache) = (self.library.shelf(), self.library.cache_dir());
        let data = self.library.data.clone();
        let copies = std::path::PathBuf::from(copies);
        let leave = move || {
            // (first: from here on nothing of it is written)
            open::disconnect(&source);
            let mut trashed = Vec::new();
            if let Some(data) = data {
                if leaving.trash {
                    let all = lucidra_library::mirror::copies(&data, &source);
                    let all: Vec<_> = all.into_iter().map(|c| c.0).collect();
                    let went = crate::files::trash_many(all).into_iter();
                    // (told with the answer: nothing hears a sync's steps once no server is left)
                    trashed.extend(went.filter_map(|(p, r)| r.ok().map(|()| p)));
                    tidy(&lucidra_core::paths::real_path(&copies), &trashed);
                }
                lucidra_library::mirror::forget(&data, &source);
            }
            // (each is tried whatever became of the others)
            let key = keys::forget(&account(kind, &source)).is_ok();
            let rest = match shelf.zip(cache) {
                Some((shelf, cache)) => shelf.close(source, &cache),
                None => false,
            };
            let copies = open::clear(&source).is_ok();
            (key && rest && copies, trashed)
        };
        let gone = Task::perform(blocking("nyra-servers", leave), move |r| {
            let (whole, trashed) = r.unwrap_or_default();
            Message::Servers(Msg::Gone(source, whole, trashed))
        });
        Task::batch([film, songs.map(Message::Player), gone])
    }
}

/// The folders under `copies` that `files` left empty go, with the covers Nyra put in them; one that has anything else in
/// it stays, and `copies` itself: it is one of the library's folders.
fn tidy(copies: &Path, files: &[std::path::PathBuf]) {
    let mut folders: Vec<&Path> = files.iter().filter_map(|f| f.parent()).collect();
    folders.sort_unstable();
    folders.dedup();
    for folder in folders {
        let own = lucidra_core::folder_art::OWN;
        let inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
        if inside.into_iter().all(|f| f.file_name() == own) {
            let _ = std::fs::remove_file(folder.join(own));
        }
        let inner = |p: &&Path| p.starts_with(copies) && *p != copies;
        for up in folder.ancestors().take_while(inner) {
            // (it does nothing to a folder that is not empty)
            if std::fs::remove_dir(up).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
#[path = "servers_tests.rs"]
mod tests;
