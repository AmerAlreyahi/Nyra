// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/audio-cds.md, on a drive made of memory. Each test has a disc of its own: what was seen is kept for all.
use std::sync::atomic::Ordering;

use super::fake::{LOUD, drive, shoreline};
use super::*;

fn named(secs: &[u32], names: Option<Names>) -> (Arc<fake::Drive>, Arc<CdIn>) {
    let d = drive(secs);
    let mut found = Found::default();
    if let Some(n) = names {
        found.set(&cd_names::id(&d.toc), n);
    }
    let disc = Arc::new(CdIn::new(d.clone(), d.toc.clone(), &found));
    keep(&disc);
    (d, disc)
}

/// AC-CD-2: a disc no one has named is "Audio CD" with numbered songs, and has Nyra's own cover.
#[test]
fn ac_cd_2_without_names() {
    let (_, d) = named(&[5, 6, 7], None);
    let s = i18n::s();
    assert_eq!((d.title(s), d.artist()), (s.cd_kind, None));
    assert_eq!(d.song_title(2, s), i18n::fmt(s.cd_track, &[&2]));
    let paths = d.paths(2);
    assert_eq!(paths.len(), 2, "from the second on");
    let t = tags(&paths[0]);
    assert_eq!(t.title.as_deref(), Some(d.song_title(2, s).as_str()));
    assert_eq!((t.artist, t.album.as_deref()), (None, Some(s.cd_kind)));
    assert_eq!((t.track, t.seconds), (Some(2), Some(6.0)));
    assert!(image_of(COVER));
}

fn image_of(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xff, 0xd8, 0xff])
}

/// AC-CD-6: names found before are there again; a guest's song says whose it is.
#[test]
fn ac_cd_6_with_names() {
    let mut names = shoreline();
    names.songs.get_mut(&2).unwrap().artist = "Adam Reyes".into();
    let (_, d) = named(&[8, 9, 10, 11, 12, 13, 14], Some(names));
    let s = i18n::s();
    assert_eq!((d.title(s), d.artist()), ("Shoreline", Some("Mira Sol")));
    let t = |n| tags(&cd::path(&d.id, n));
    assert_eq!(t(1).title.as_deref(), Some("First Light"));
    assert_eq!(t(1).artist.as_deref(), Some("Mira Sol"));
    assert_eq!(t(2).artist.as_deref(), Some("Adam Reyes"));
}

/// AC-CD-3: a song opens the drive while it is read, and lets go of it after.
#[test]
fn ac_cd_3_a_waiting_song_keeps_no_drive_open() {
    let (d, disc) = named(&[3, 4], None);
    let song = song(&cd::path(&disc.id, 1)).unwrap();
    assert_eq!(*d.open.lock().unwrap(), 0, "it only waits");
    let mut head = [0; 48];
    let mut read = song.read_from(0);
    read.read_exact(&mut head).unwrap();
    assert_eq!((&head[..4], &head[44..]), (&b"RIFF"[..], &[LOUD; 4][..]));
    assert_eq!(*d.open.lock().unwrap(), 1);
    drop(read);
    assert_eq!(*d.open.lock().unwrap(), 0);
}

/// AC-CD-8: what went wrong is told apart: a disc that is out, one never seen, a song it doesn't have.
#[test]
fn ac_cd_8_why_a_song_does_not_play() {
    let (d, disc) = named(&[15, 16], None);
    let why = |p: &Path| song(p).err().unwrap();
    assert!(why(&cd::path("nobody", 1)).starts_with(GONE));
    assert!(why(&cd::path(&disc.id, 9)).starts_with(UNREAD));
    let song = song(&cd::path(&disc.id, 1)).unwrap();
    d.out.store(true, Ordering::SeqCst);
    assert!(why(&cd::path(&disc.id, 1)).starts_with(GONE));
    assert!(song.read_from(0).read(&mut [0; 9]).is_err());
}

/// Another disc in the same drive is not taken for this one.
#[test]
fn ac_cd_8_another_disc_in_the_drive() {
    struct Swapped(Arc<fake::Drive>);
    impl Cd for Swapped {
        fn open(&self) -> io::Result<Arc<dyn Reads>> {
            self.0.open()
        }
        fn eject(&self) -> io::Result<()> {
            self.0.eject()
        }
    }
    let was = drive(&[17, 18]);
    let now = Arc::new(Swapped(drive(&[19, 20])));
    let disc = Arc::new(CdIn::new(now, was.toc.clone(), &Found::default()));
    keep(&disc);
    assert!(
        song(&cd::path(&disc.id, 1))
            .err()
            .unwrap()
            .starts_with(GONE)
    );
}
