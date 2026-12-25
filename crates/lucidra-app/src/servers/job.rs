// SPDX-License-Identifier: GPL-3.0-or-later
//! A whole sync, on a thread of its own: the server's list, then (when files are to go somewhere) the plan and its
//! files, then what is on both sides.
use std::path::PathBuf;

use lucidra_core::settings_servers::{Album as Into_, Files, Mode, What};
use lucidra_library::mirror::{Choice, Did, Halt, Into, Mirror, Near, Plan, Take};
use lucidra_library::remote::Shelf;

use super::far::{Album, Records};
use super::*;

/// Deletes that go across without a question, at most (AC-SYNC-5).
pub const DELETES: usize = 20;

/// Where the library is.
#[derive(Clone)]
pub(super) struct Home {
    pub data: PathBuf,
    pub cache: PathBuf,
    pub shelf: Shelf,
}

/// What a sync is to do.
#[derive(Clone)]
pub(super) struct Ask {
    pub source: Source,
    pub files: Files,
    /// Its items show in the views.
    pub shown: bool,
    pub hearts: bool,
    /// What was shown and agreed to: its deletes, and no others.
    pub agreed: Option<Arc<Plan>>,
    /// Metered or not, Saver or not.
    pub anyway: bool,
    pub stop: Arc<AtomicBool>,
}

/// What became of the files.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Moved {
    pub did: Did,
    /// So many deletes wait for a yes; nothing else was held up by them.
    pub waiting: usize,
    /// It waits for a connection that is not metered, or for Saver mode to end.
    pub held: bool,
}

pub(super) type Listed = Result<Synced, Stopped>;
pub type Ended = Result<Moved, Halt<Fault>>;

/// What the library's sync is asked for by these choices. `computer`: this one's name.
pub(super) fn choice(f: &Files, computer: &str) -> Choice {
    let up = f.mode.is_up();
    Choice {
        up: match up {
            true => f.folders.iter().map(PathBuf::from).collect(),
            false => Vec::new(),
        },
        album: match f.album {
            Into_::None => Into::None,
            Into_::Computer => Into::One(computer.into()),
            Into_::Folders => Into::Folders,
        },
        down: (f.mode.is_down() && !f.copies.is_empty()).then(|| PathBuf::from(&f.copies)),
        take: match f.what {
            What::Everything => Take::Everything,
            What::Favorites => Take::Favorites,
            What::Chosen => Take::Chosen(f.chosen.clone()),
        },
        deletes: f.deletes && f.mode == Mode::Both,
    }
}

fn computer() -> String {
    lucidra_platform::this_pc::name().unwrap_or_else(|| "Nyra".into())
}

/// Runs `f` with what the library's sync needs of this server.
fn mirror<T>(
    server: &Client,
    ask: &Ask,
    home: &Home,
    stop: &(dyn Fn() -> bool + Sync),
    f: impl Fn(&dyn Do) -> T,
) -> T {
    let choice = choice(&ask.files, &computer());
    let trash = |all: Vec<PathBuf>| {
        let went = crate::files::trash_many(all).into_iter();
        went.filter_map(|(p, r)| r.ok().map(|()| p)).collect()
    };
    let room = |at: &Path| {
        // (a folder that is still to be made is where the first one there is)
        let there = at.ancestors().find(|p| p.is_dir())?;
        lucidra_platform::disk::space(there).map(|s| s.free)
    };
    let near = || Near {
        trash: &trash,
        room: &room,
    };
    let (source, data, choice) = (ask.source, home.data.as_path(), &choice);
    match server {
        Client::Photos(c) => f(&Mirror {
            far: &Album(c),
            near: near(),
            source,
            data,
            choice,
            stop,
        }),
        Client::Music(c) => f(&Mirror {
            far: &Records(c, source, data),
            near: near(),
            source,
            data,
            choice,
            stop,
        }),
    }
}

/// [`Mirror`], whichever server it is of.
trait Do {
    fn plan(&self) -> Result<Plan, Halt<Fault>>;
    fn run(&self, p: Plan, source: Source) -> (Did, Result<(), Halt<Fault>>);
}

impl<F: lucidra_library::mirror::Far<Fault = Fault>> Do for Mirror<'_, F> {
    fn plan(&self) -> Result<Plan, Halt<Fault>> {
        Mirror::plan(self)
    }

    fn run(&self, p: Plan, source: Source) -> (Did, Result<(), Halt<Fault>>) {
        Mirror::run(self, p, &|step| STEPS.send(Msg::File(source, step)))
    }
}

/// The server's list, then what would go where; nothing goes.
pub(super) fn plan(server: &Client, ask: &Ask, home: &Home) -> Result<Plan, Halt<Fault>> {
    list(server, ask, home).map_err(|s| match s {
        Stopped::Server(f) => Halt::Server(f),
        Stopped::Catalog => Halt::Catalog,
        Stopped::Asked => Halt::Asked,
    })?;
    STEPS.send(Msg::Planning(ask.source));
    let stop = || ask.stop.load(Ordering::Relaxed);
    mirror(server, ask, home, &stop, |m| m.plan())
}

fn list(server: &Client, ask: &Ask, home: &Home) -> Listed {
    clients::sync(server, ask, home)
}

/// All of it.
pub(super) fn whole(server: &Client, ask: &Ask, home: &Home) -> (Listed, Ended) {
    let nothing = Ok(Moved::default());
    let listed = list(server, ask, home);
    if listed.is_err() {
        return (listed, nothing);
    }
    let moved = match ask.files.mode {
        Mode::Look => nothing,
        _ => files(server, ask, home),
    };
    let changed = matches!(&moved, Ok(m) if m.did.step.up > 0 || m.did.trashed_there > 0);
    let listed = match changed {
        // (what went up is among its items now)
        true => list(server, ask, home),
        false => listed,
    };
    twins(ask.source, home);
    (listed, moved)
}

fn files(server: &Client, ask: &Ask, home: &Home) -> Ended {
    let careful = ask.files.careful && !ask.anyway;
    let mut moved = Moved::default();
    let metered = || lucidra_platform::this_pc::is_metered() == Some(true);
    if careful && (crate::saver::active() || metered()) {
        moved.held = true;
        return Ok(moved);
    }
    let asked = || ask.stop.load(Ordering::Relaxed);
    let stop = || asked() || (careful && crate::saver::active());
    STEPS.send(Msg::Planning(ask.source));
    let ended = mirror(server, ask, home, &stop, |m| {
        let mut plan = m.plan()?;
        let waiting = hold(&mut plan, ask.agreed.as_deref());
        let (did, end) = m.run(plan, ask.source);
        Ok((did, end, waiting))
    });
    match ended {
        Ok((did, end, waiting)) => {
            (moved.did, moved.waiting) = (did, waiting);
            if !moved.did.trashed_here.is_empty() || moved.did.step.bad > 0 || end.is_err() {
                STEPS.send(Msg::Left(ask.source, moved.did.clone()));
            }
            match end {
                Err(Halt::Asked) if !asked() => moved.held = true,
                Err(h) => return Err(h),
                Ok(()) => {}
            }
            Ok(moved)
        }
        Err(Halt::Asked) if !asked() => {
            moved.held = true;
            Ok(moved)
        }
        Err(h) => Err(h),
    }
}

/// Leaves in `plan` the deletes that were agreed to, and the others when they are few; how many it took out, to wait for
/// a yes (AC-SYNC-5).
fn hold(plan: &mut Plan, agreed: Option<&Plan>) -> usize {
    let here = |p: &PathBuf| agreed.is_some_and(|a| a.drop_here.contains(p));
    let there = |d: &(PathBuf, _)| agreed.is_some_and(|a| a.drop_there.contains(d));
    let new = plan.drop_here.iter().filter(|p| !here(p)).count()
        + plan.drop_there.iter().filter(|d| !there(d)).count();
    if new <= DELETES {
        return 0;
    }
    plan.drop_here.retain(here);
    plan.drop_there.retain(there);
    new
}

/// The views show once what is on both sides.
pub(super) fn twins(source: Source, home: &Home) {
    if let Some(all) = lucidra_library::mirror::twins_changed(&home.data, &source) {
        home.shelf.twins(source, all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole sync, both ways, with the server of `scripts/servers/immich` (by hand, `--ignored`; NYRA_IMMICH,
    /// NYRA_IMMICH_USER, NYRA_IMMICH_PASSWORD): this system's own files, trash, disk and names. Made-up pictures in a
    /// folder of its own, taken away again on both sides.
    #[test]
    #[ignore = "needs the test server"]
    fn ac_sync_a_whole_sync_with_a_real_server() {
        use lucidra_library::{Cmd, Library, Options};
        let var = |n| std::env::var(n).expect(n);
        let dir = std::env::temp_dir().join(format!("nyra-whole-{}", std::process::id()));
        let (pics, copies) = (dir.join("Bilder ä صور"), dir.join("Copies"));
        std::fs::create_dir_all(&pics).unwrap();
        let picture = |n: u8| {
            let mut bytes = include_bytes!("../../../lucidra-sources/tests/own/dot.png").to_vec();
            bytes.extend(
                std::time::UNIX_EPOCH
                    .elapsed()
                    .unwrap()
                    .as_nanos()
                    .to_le_bytes(),
            );
            bytes.push(n);
            bytes
        };
        for n in 0..3 {
            std::fs::write(pics.join(format!("a {n}.png")), picture(n)).unwrap();
        }
        let base = var("NYRA_IMMICH");
        let (user, word) = (var("NYRA_IMMICH_USER"), var("NYRA_IMMICH_PASSWORD"));
        use lucidra_sources::immich::Immich;
        let door = Immich::sign_in(&base, &user, &word, None).unwrap();
        let made = door.make_key("Nyra whole").unwrap();
        let api = Immich::new(&base, &made.secret);
        let source = api.check().unwrap().source;
        let mut albums = api.albums().unwrap();
        albums.retain(|a| (5..100).contains(&a.asset_count));
        let album = albums.first().expect("an album with a few pictures");
        let (to, events) = std::sync::mpsc::channel();
        let to = std::sync::Mutex::new(to);
        let lib = Library::start(dir.join("data"), Options::default(), move |e| {
            let _ = to.lock().unwrap().send(e);
        });
        let home = Home {
            data: dir.join("data"),
            cache: dir.join("cache"),
            shelf: lib.shelf(),
        };
        let scan = |c: Cmd| {
            lib.send(c);
            let mut busy = false;
            let long = std::time::Duration::from_secs(30);
            while let Ok(e) = events.recv_timeout(long) {
                busy |= matches!(e, lucidra_library::Event::Progress(_));
                if busy && matches!(e, lucidra_library::Event::Idle) {
                    return;
                }
            }
            panic!("the scan did not end");
        };
        scan(Cmd::AddRoot(pics.clone()));
        let word = |p: &PathBuf| p.to_str().unwrap().to_string();
        let ask = Ask {
            source,
            files: Files {
                mode: Mode::Both,
                folders: vec![word(&pics)],
                copies: word(&copies),
                what: What::Chosen,
                chosen: vec![album.id.clone()],
                album: Into_::None,
                deletes: true,
                careful: false,
                ..Files::default()
            },
            shown: true,
            hearts: true,
            agreed: None,
            anyway: false,
            stop: Arc::default(),
        };
        let client = Client::Photos(Immich::new(&base, &made.secret));
        let (listed, moved) = whole(&client, &ask, &home);
        assert!(listed.is_ok(), "{listed:?}");
        let did = moved.unwrap().did;
        assert_eq!((did.step.up, did.step.bad), (3, 0), "{:?}", did.bad);
        assert_eq!(did.step.down, album.asset_count, "{did:?}");
        scan(Cmd::AddRoot(copies.clone()));
        // once more: nothing to do
        let again = whole(&client, &ask, &home).1.unwrap().did;
        assert_eq!((again.step.up, again.step.down), (0, 0), "{again:?}");
        // one goes here, one there: each goes on the other side, through the trash
        let sums = [1, 2].map(|n| {
            lucidra_sources::send::sum(&pics.join(format!("a {n}.png")), &|| false).unwrap()
        });
        std::fs::remove_file(pics.join("a 1.png")).unwrap();
        let there = |n: usize| match api.has(&sums).unwrap()[n] {
            lucidra_sources::send::There::Yes { item, trashed } => (item, trashed),
            t => panic!("{t:?}"),
        };
        assert!(!there(0).1);
        api.trash(&[there(1).0]).unwrap();
        scan(Cmd::Rescan(None));
        let did = whole(&client, &ask, &home).1.unwrap().did;
        assert_eq!(did.trashed_there, 1, "{did:?}");
        assert_eq!(did.trashed_here, [pics.join("a 2.png")]);
        assert!(there(0).1 && !pics.join("a 2.png").exists());
        assert!(pics.join("a 0.png").exists());
        // (out of the system's trash again: it was a test's)
        let back = crate::files::restore_many(vec![pics.join("a 2.png")]);
        assert!(back.iter().all(|(_, r)| r.is_ok()), "{back:?}");
        let last = lucidra_sources::send::sum(&pics.join("a 0.png"), &|| false).unwrap();
        if let lucidra_sources::send::There::Yes { item, .. } = api.has(&[last]).unwrap()[0] {
            api.trash(&[item]).unwrap();
        }
        door.drop_key(&made);
        door.sign_out();
        drop(lib);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_sync_5_a_yes_is_for_the_deletes_that_were_shown() {
        let of = |here: std::ops::Range<u32>, there: std::ops::Range<u32>| Plan {
            drop_here: here.map(|n| format!("/h/{n}").into()).collect(),
            drop_there: there
                .map(|n| (format!("/t/{n}").into(), [n as u8; 16]))
                .collect(),
            ..Plan::default()
        };
        let mut few = of(0..10, 0..10);
        assert_eq!((hold(&mut few, None), few.deletes()), (0, 20));
        let mut many = of(0..11, 0..10);
        assert_eq!((hold(&mut many, None), many.deletes()), (21, 0));
        // as many as were agreed to, on the other side: not those
        let mut other = of(0..0, 0..30);
        assert_eq!(hold(&mut other, Some(&of(0..30, 0..0))), 30);
        // the agreed ones go; new ones wait when they are many
        let mut more = of(0..60, 0..5);
        assert_eq!(hold(&mut more, Some(&of(0..30, 0..5))), 30);
        assert_eq!((more.drop_here.len(), more.drop_there.len()), (30, 5));
    }
}
