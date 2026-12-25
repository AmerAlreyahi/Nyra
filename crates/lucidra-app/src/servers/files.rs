// SPDX-License-Identifier: GPL-3.0-or-later
//! What a server and this computer give each other: choosing it, seeing it before it starts, and how it goes
//! (AC-SVC-5..7, AC-SYNC-*).
use std::path::PathBuf;

use lucidra_core::settings_servers::{Album, Files, Mode, What};
use lucidra_library::mirror::{Did, Halt, Plan, Step as FileStep};

use super::job::{self, Ask, Home};
use super::*;

/// An album (or playlist) to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelfful {
    pub id: String,
    pub name: String,
    pub items: u64,
}

/// What the user is choosing; nothing of it holds before Start.
#[derive(Debug, Clone)]
pub struct Draft {
    pub source: Source,
    pub files: Files,
    /// The list of folders is open.
    pub folders: bool,
    /// The server's albums, once asked for.
    pub albums: Option<Result<Vec<Shelfful>, Fault>>,
    /// Finding out what would change; how it ended when it did not work.
    pub busy: bool,
    pub halt: Option<Halt<Fault>>,
    /// Bytes free where the copies go.
    pub room: Option<u64>,
}

/// What would change, shown before it does.
#[derive(Debug, Clone)]
pub struct Preview {
    pub source: Source,
    pub plan: Arc<Plan>,
    pub files: Files,
    /// The files themselves are listed.
    pub list: bool,
}

/// One change to the choices.
#[derive(Debug, Clone)]
pub enum Pick {
    Mode(Mode),
    Folders,
    Folder(String, bool),
    Album(Album),
    What(What),
    Chosen(String, bool),
    Deletes(bool),
    ByItself(bool),
    Careful(bool),
}

/// The folder a server's copies go to until the user says another.
fn copies_folder(kind: ServerKind) -> String {
    let at = match kind {
        ServerKind::Immich => lucidra_core::paths::pictures_dir().map(|d| d.join("Immich")),
        ServerKind::Music => lucidra_core::paths::music_dir().map(|d| d.join("Navidrome")),
    };
    at.and_then(|p| p.to_str().map(String::from))
        .unwrap_or_default()
}

fn room_at(folder: &str) -> Option<u64> {
    let there = Path::new(folder).ancestors().find(|p| p.is_dir())?;
    lucidra_platform::disk::space(there).map(|s| s.free)
}

impl State {
    /// The library's own folders, to choose from.
    pub fn own_folders(&self) -> Vec<PathBuf> {
        let roots = self.library.catalog.iter().flat_map(|c| &c.roots);
        let here = roots.map(|r| r.path.clone());
        here.filter(|p| !remote::is_remote(p)).collect()
    }

    /// Opens the choices of `source` as they are (a new server's: as they would be).
    pub(super) fn choose(&mut self, source: Source) -> Task<Message> {
        let Some(saved) = self.server(&source).cloned() else {
            return Task::none();
        };
        let mut files = saved.files;
        if files.copies.is_empty() {
            files.copies = copies_folder(saved.kind);
        }
        if files.folders.is_empty() {
            let own = self.own_folders().into_iter();
            files.folders = own.filter_map(|p| p.to_str().map(String::from)).collect();
        }
        let at = files.copies.clone();
        let wants = files.what == What::Chosen;
        self.servers.draft = Some(Draft {
            source,
            files,
            folders: false,
            albums: None,
            busy: false,
            halt: None,
            room: None,
        });
        let room = Task::perform(blocking("nyra-servers", move || room_at(&at)), |r| {
            Message::Servers(Msg::Room(r.flatten()))
        });
        match wants {
            true => Task::batch([room, self.ask_albums()]),
            false => room,
        }
    }

    fn ask_albums(&mut self) -> Task<Message> {
        let Some(d) = &mut self.servers.draft else {
            return Task::none();
        };
        let source = d.source;
        d.albums = None;
        let Some(server) = open::server(&source) else {
            return Task::none();
        };
        let ask = move || match &*server {
            Client::Photos(c) => c.albums().map(|all| {
                let one = |a: lucidra_sources::send::Album| Shelfful {
                    id: a.id,
                    name: a.album_name,
                    items: a.asset_count,
                };
                all.into_iter().map(one).collect::<Vec<_>>()
            }),
            Client::Music(c) => c.playlists().map(|all| {
                let one = |p: lucidra_sources::subsonic::Playlist| Shelfful {
                    items: p.songs(),
                    id: p.id,
                    name: p.name,
                };
                all.into_iter().map(one).collect()
            }),
        };
        Task::perform(blocking("nyra-servers", ask), move |r| {
            let lost = || Err(Fault::Unreachable(String::new()));
            Message::Servers(Msg::Albums(source, r.unwrap_or_else(lost)))
        })
    }

    pub(super) fn pick(&mut self, p: Pick) -> Task<Message> {
        // (a plan on its way was for the choices before)
        self.halt_plan();
        let upload = (self.servers.draft.as_ref()).and_then(|d| self.server(&d.source));
        let upload = upload.is_some_and(|s| s.upload);
        let Some(d) = &mut self.servers.draft else {
            return Task::none();
        };
        d.halt = None;
        let f = &mut d.files;
        let put = |list: &mut Vec<String>, one: String, on: bool| {
            list.retain(|x| *x != one);
            if on {
                list.push(one);
            }
        };
        match p {
            Pick::Mode(m) if m.is_up() && !upload => {}
            Pick::Mode(m) => f.mode = m,
            Pick::Folders => d.folders = !d.folders,
            Pick::Folder(at, on) => put(&mut f.folders, at, on),
            Pick::Album(a) => f.album = a,
            Pick::What(w) => {
                f.what = w;
                if w == What::Chosen && !matches!(d.albums, Some(Ok(_))) {
                    return self.ask_albums();
                }
            }
            Pick::Chosen(id, on) => put(&mut f.chosen, id, on),
            Pick::Deletes(on) => f.deletes = on,
            Pick::ByItself(on) => f.by_itself = on,
            Pick::Careful(on) => f.careful = on,
        }
        Task::none()
    }

    pub(super) fn picked_copies(&mut self, at: Option<PathBuf>) -> Task<Message> {
        let Some((d, at)) = self.servers.draft.as_mut().zip(at) else {
            return Task::none();
        };
        // ponytail: a folder whose name is no text (Unix alone has them) cannot be kept in the settings file
        let Some(at) = at.to_str().map(String::from) else {
            return Task::none();
        };
        (d.files.copies, d.room, d.halt) = (at.clone(), None, None);
        Task::perform(blocking("nyra-servers", move || room_at(&at)), |r| {
            Message::Servers(Msg::Room(r.flatten()))
        })
    }

    /// What a choice still lacks to be started.
    pub fn is_ready(d: &Draft) -> bool {
        let f = &d.files;
        let up = !f.mode.is_up() || !f.folders.is_empty();
        let down = !f.mode.is_down() || !f.copies.is_empty();
        let some = !f.mode.is_down() || f.what != What::Chosen || !f.chosen.is_empty();
        up && down && some
    }

    fn home(&self) -> Option<Home> {
        Some(Home {
            data: self.library.data.clone()?,
            cache: self.library.cache_dir()?,
            shelf: self.library.shelf()?,
        })
    }

    fn asks(&self, source: Source, files: Files, stop: Arc<AtomicBool>) -> Option<Ask> {
        let s = self.server(&source)?;
        Some(Ask {
            source,
            files,
            shown: s.started && s.shown,
            hearts: s.hearts,
            agreed: None,
            anyway: false,
            stop,
        })
    }

    /// Start: looking only starts at once; anything that copies is shown first.
    pub(super) fn start_or_show(&mut self) -> Task<Message> {
        let Some(d) = self.servers.draft.as_mut().filter(|d| !d.busy) else {
            return Task::none();
        };
        if !State::is_ready(d) {
            return Task::none();
        }
        if d.files.mode == Mode::Look {
            return self.start_sync(None);
        }
        (d.busy, d.halt) = (true, None);
        let (source, files) = (d.source, d.files.clone());
        self.stop_sync(&source);
        self.servers.next_press();
        let press = self.servers.press;
        let stop = Arc::new(AtomicBool::new(false));
        self.servers.planning = Some(stop.clone());
        let all = (self.home()).zip(open::server(&source));
        let Some(((home, server), ask)) = all.zip(self.asks(source, files, stop)) else {
            self.planned(press, Err(Halt::Catalog));
            return Task::none();
        };
        let run = move || job::plan(&server, &ask, &home).map(Arc::new);
        Task::perform(blocking("nyra-plan", run), move |r| {
            Message::Servers(Msg::Planned(press, r.unwrap_or(Err(Halt::Catalog))))
        })
    }

    pub(super) fn halt_plan(&mut self) {
        if let Some(stop) = self.servers.planning.take() {
            stop.store(true, Ordering::Relaxed);
            self.servers.next_press();
        }
        if let Some(d) = &mut self.servers.draft {
            d.busy = false;
            self.servers.found_so_far = 0;
        }
    }

    pub(super) fn planned(&mut self, press: u64, r: Result<Arc<Plan>, Halt<Fault>>) {
        if press != self.servers.press {
            return;
        }
        self.servers.planning = None;
        self.servers.found_so_far = 0;
        let Some(d) = &mut self.servers.draft else {
            return;
        };
        d.busy = false;
        match r {
            Ok(plan) => {
                self.servers.preview = Some(Preview {
                    source: d.source,
                    plan,
                    files: d.files.clone(),
                    list: false,
                });
            }
            Err(Halt::Asked) => {}
            Err(h) => d.halt = Some(h),
        }
    }

    /// Start: the choices hold from now on. `agreed`: what was shown and agreed to.
    pub(super) fn start_sync(&mut self, agreed: Option<Arc<Plan>>) -> Task<Message> {
        self.servers.preview = None;
        let Some(d) = self.servers.draft.take() else {
            return Task::none();
        };
        for s in &mut self.settings.servers {
            if s.id() == Some(d.source) {
                (s.files, s.started) = (d.files.clone(), true);
            }
        }
        self.remember();
        self.run_sync(d.source, agreed, false)
    }

    /// Deletes that waited are shown (AC-SYNC-5).
    pub(super) fn review(&mut self, source: Source) -> Task<Message> {
        let choose = self.choose(source);
        Task::batch([choose, self.start_or_show()])
    }

    /// A whole sync of `source`, unless one runs.
    pub(super) fn run_sync(
        &mut self,
        source: Source,
        agreed: Option<Arc<Plan>>,
        anyway: bool,
    ) -> Task<Message> {
        let ready = (self.server(&source)).is_some_and(|s| s.started);
        let idle = !self.servers.doing(&source).is_busy();
        let (Some(home), Some(server), true, true) =
            (self.home(), open::server(&source), ready, idle)
        else {
            return Task::none();
        };
        let files = self.server(&source).map(|s| s.files.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let Some(ask) = self.asks(source, files.unwrap_or_default(), stop.clone()) else {
            return Task::none();
        };
        let ask = Ask {
            agreed,
            anyway,
            ..ask
        };
        self.servers.set(source, Doing::Syncing(0));
        if let Some(l) = self.servers.live(&source) {
            (l.stop, l.paused) = (stop, false);
        }
        let run = move || {
            home.shelf.show(source, ask.shown);
            job::whole(&server, &ask, &home)
        };
        Task::perform(blocking("nyra-sync", run), move |r| {
            let (listed, moved) = r.unwrap_or((Err(Stopped::Catalog), Err(Halt::Catalog)));
            Message::Servers(Msg::Synced(source, listed, moved))
        })
    }

    pub(super) fn synced(
        &mut self,
        source: Source,
        listed: job::Listed,
        moved: job::Ended,
    ) -> Task<Message> {
        self.feed_sync(None);
        if listed.is_ok() {
            self.player.ask_covers_again();
        }
        let copies = (self.server(&source))
            .filter(|s| s.files.mode.is_down())
            .map(|s| PathBuf::from(&s.files.copies));
        let Some(live) = self.servers.live(&source) else {
            return Task::none();
        };
        // (one that came to its end before the pause did is no paused one)
        let ended = !matches!(listed, Err(Stopped::Asked)) && !matches!(moved, Err(Halt::Asked));
        live.paused &= !ended;
        let paused = live.paused;
        let mut now = match listed {
            Err(Stopped::Server(f)) => Doing::Failed(f),
            Err(Stopped::Catalog) => Doing::Halted(Halt::Catalog),
            _ => Doing::Nothing,
        };
        match moved {
            Ok(m) => {
                if m.held {
                    now = Doing::Held;
                } else if m.waiting > 0 {
                    now = Doing::Waiting(m.waiting);
                }
                if m.did != Did::default() {
                    live.did = Some(m.did);
                }
            }
            Err(Halt::Server(f)) => now = Doing::Failed(f),
            Err(Halt::Asked) => {}
            Err(h) => now = Doing::Halted(h),
        }
        let did = live.did.as_ref();
        let came = did.is_some_and(|d| d.step.down > 0);
        if paused {
            now = Doing::Paused;
        }
        self.servers.set(source, now);
        // (what came down is in the library: its folder is, or is in one that is)
        if let Some(at) = copies.filter(|_| came) {
            let roots = self.library.catalog.iter().flat_map(|c| &c.roots);
            let mut in_one = roots.filter(|r| at.starts_with(&r.path)).map(|r| r.id);
            self.library.send(match in_one.next() {
                Some(id) => lucidra_library::Cmd::Rescan(Some(id)),
                None => lucidra_library::Cmd::AddRoot(at),
            });
        }
        self.count_twins()
    }

    /// Files the sync moved to the trash are in Nyra's Trash as any other.
    pub(super) fn left(&mut self, source: Source, did: Did) -> Task<Message> {
        let gone = did.trashed_here.clone();
        if let Some(l) = self.servers.live(&source) {
            l.did = Some(did);
        }
        if gone.is_empty() {
            return Task::none();
        }
        let target = |path: &PathBuf| {
            let item = self.library.catalog.as_ref().and_then(|c| {
                let i = c.find(path)?;
                Some((
                    c.items[i as usize].id,
                    c.item_id(i),
                    c.items[i as usize].size,
                ))
            });
            crate::select::Target {
                path: path.clone(),
                asset: item.map(|i| i.0),
                item: item.map(|i| i.1),
                size: item.map_or(0, |i| i.2),
                name: (path.file_name().unwrap_or_default().to_string_lossy()).into_owned(),
                ..Default::default()
            }
        };
        let targets: Vec<_> = gone.iter().map(target).collect();
        let changes: Vec<_> = gone
            .into_iter()
            .map(crate::files::Change::Removed)
            .collect();
        let shown = self.library.changed_many(&changes).map(Message::Library);
        Task::batch([shown, self.record_trashed(targets)])
    }

    pub(super) fn file_step(&mut self, source: Source, step: FileStep) {
        if self.servers.doing(&source).is_busy() {
            self.servers.set(source, Doing::Files(step));
            self.feed_sync(Some(Step {
                done: step.up + step.down,
                of: step.up_of + step.down_of,
            }));
        }
    }

    /// The library came to rest (a scan ended, files went): what is on both sides shows once, and what is new here
    /// goes up when the user wants that by itself (AC-SYNC-3, -8).
    pub(crate) fn servers_look(&mut self) -> Task<Message> {
        let own = self.library.catalog.as_ref().map_or(0, |c| {
            let here = |i: &u32| !c.is_remote(*i);
            (0..c.items.len() as u32).filter(here).count() as u64
        });
        let new = std::mem::replace(&mut self.servers.own, own) != own;
        if self.servers.live.is_empty() || !new {
            return Task::none();
        }
        let up: Vec<Source> = (self.settings.servers.iter())
            .filter(|s| s.started && s.files.by_itself && s.files.mode.is_up())
            .filter_map(Saved::id)
            .filter(|s| !self.servers.is_paused(s))
            .collect();
        let mut tasks: Vec<_> = (up.into_iter())
            .map(|s| self.run_sync(s, None, false))
            .collect();
        tasks.push(self.count_twins());
        Task::batch(tasks)
    }

    /// Syncs that wait for a connection that is not metered, or for Saver mode to end, are tried again: when it ended
    /// (`now`), or when the user comes back to the window, now and then (nothing says that the connection changed, and
    /// nothing polls for it).
    pub(crate) fn resume_held(&mut self, now: bool) -> Task<Message> {
        const AGAIN: std::time::Duration = std::time::Duration::from_secs(120);
        let held = self.servers.live.iter().filter(|l| l.doing == Doing::Held);
        let held: Vec<Source> = held.map(|l| l.id).collect();
        let soon = self.servers.tried.is_some_and(|t| t.elapsed() < AGAIN);
        if held.is_empty() || (soon && !now) || crate::saver::active() {
            return Task::none();
        }
        self.servers.tried = Some(std::time::Instant::now());
        let again = held.into_iter().map(|s| self.run_sync(s, None, false));
        Task::batch(again.collect::<Vec<_>>())
    }

    /// Finds what is on both sides of each server that runs, for the views and the pages' numbers.
    fn count_twins(&self) -> Task<Message> {
        let all: Vec<Source> = (self.settings.servers.iter())
            .filter(|s| s.started)
            .filter_map(Saved::id)
            .collect();
        let Some(home) = self.home().filter(|_| !all.is_empty()) else {
            return Task::none();
        };
        let count = move || {
            let of = |s: Source| {
                job::twins(s, &home);
                let twins = lucidra_library::mirror::twins(&home.data, &s);
                (s, twins.map_or(0, |t| t.len() as u64))
            };
            all.into_iter().map(of).collect::<Vec<_>>()
        };
        Task::perform(blocking("nyra-twins", count), |r| {
            Message::Servers(Msg::Twins(r.unwrap_or_default()))
        })
    }
}
