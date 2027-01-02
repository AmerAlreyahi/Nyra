// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_core::cd::Track;
use std::ops::Range;

/// A disc of two songs whose every sector says its number, with a scratch.
struct Made {
    scratch: Range<u32>,
}

fn table() -> Toc {
    let track = |number, start| Track {
        number,
        start,
        audio: true,
    };
    Toc::of(vec![track(1, 0), track(2, 400)], 1400).unwrap()
}

fn sector(n: u32) -> Vec<u8> {
    n.to_le_bytes().repeat(SECTOR / 4)
}

impl Reads for Made {
    fn toc(&self) -> io::Result<Option<Toc>> {
        Ok(Some(table()))
    }

    fn sectors(&self, at: u32, to: &mut [u8]) -> io::Result<()> {
        assert!(to.len() <= MOST * SECTOR && to.len().is_multiple_of(SECTOR));
        for (i, one) in to.chunks_mut(SECTOR).enumerate() {
            let n = at + i as u32;
            if self.scratch.contains(&n) {
                return Err(io::ErrorKind::Other.into());
            }
            one.copy_from_slice(&sector(n));
        }
        Ok(())
    }
}

fn song(scratch: Range<u32>, number: u8) -> io::Result<Wav> {
    Wav::new(Arc::new(Made { scratch }), table().song(number).unwrap())
}

/// AC-CD-3: a song is the WAV file it would be, from any place on.
#[test]
fn ac_cd_3_a_song_as_a_wav_file() {
    let wav = song(0..0, 2).unwrap();
    let mut all = Vec::new();
    wav.read_from(0).read_to_end(&mut all).unwrap();
    assert_eq!(all.len() as u64, wav.size());
    assert_eq!(all.len(), 44 + 1000 * SECTOR);
    assert_eq!((&all[..4], &all[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
    let number = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
    assert_eq!(number(4) as usize, all.len() - 8);
    assert_eq!((number(24), number(28)), (44_100, 176_400));
    assert_eq!(number(40) as usize, all.len() - 44);
    assert!((0..1000).all(|n| all[44 + n * SECTOR..][..SECTOR] == sector(400 + n as u32)));
    for at in [
        1,
        43,
        44,
        45,
        44 + SECTOR,
        100_001,
        all.len() - 1,
        all.len(),
    ] {
        let mut rest = Vec::new();
        wav.read_from(at as u64).read_to_end(&mut rest).unwrap();
        assert!(rest == all[at..], "from {at}");
    }
}

/// AC-CD-4: a scratch is a moment of silence; a song whose start can't be read is refused, and one that can't be
/// read any more ends.
#[test]
fn ac_cd_4_a_scratched_disc() {
    let mut all = Vec::new();
    let wav = song(600..610, 2).unwrap();
    wav.read_from(0).read_to_end(&mut all).unwrap();
    let at = |n: usize| &all[44 + (n - 400) * SECTOR..][..SECTOR];
    assert!((600..610).all(|n| at(n).iter().all(|b| *b == 0)));
    assert!(at(599) == sector(599) && at(610) == sector(610));

    assert!(song(380..401, 2).is_err());

    let mut some = Vec::new();
    let gone = song(700..1400, 2).unwrap();
    assert!(gone.read_from(0).read_to_end(&mut some).is_err());
    let read = (some.len() - 44) / SECTOR;
    assert!((300..=300 + SILENCE as usize).contains(&read), "{read}");
}

/// AC-CD-5: the answer's head says how long the text is.
#[test]
fn ac_cd_5_text_as_the_drive_gives_it() {
    let mut raw = vec![0, 2 + 36, 0, 0];
    raw.extend([7; 36]);
    raw.extend([9; 100]);
    assert_eq!(packs(&raw), Some(vec![7; 36]));
    for none in [&[][..], &[0, 2, 0, 0, 1, 1], &[0, 255, 0, 0, 1]] {
        assert_eq!(packs(none), None);
    }
}

/// AC-CD-1: a CD as macOS shows it, its samples in either order.
#[cfg(unix)]
#[test]
fn ac_cd_1_a_disc_as_macos_shows_it() {
    let dir = std::env::temp_dir().join(format!("nyra-cddafs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let track = |n: u32, start: u32, data: &str| {
        format!(
            "<dict><key>Adr</key><integer>1</integer><key>Control</key><integer>0</integer>\
             <key>Data</key>\n\t<{data}/>\n<key>Point</key>\n<integer>{n}</integer>\
             <key>Session Number</key><integer>1</integer>\
             <key>Start Block</key><integer>{start}</integer></dict>"
        )
    };
    let plist = |first: u32| {
        format!(
            "<plist><dict><key>Sessions</key><array><dict><key>First Track</key><integer>1</integer>\
             <key>Leadout Block</key><integer>{}</integer><key>Track Array</key><array>\
             <dict><key>Point</key><integer>160</integer></dict>{}{}</array></dict></array></dict></plist>",
            first + 50,
            track(1, first, "false"),
            track(2, first + 20, "false"),
        )
    };
    let aiff = |kind: &[u8; 4], first: u32, n: u32| {
        let mut out = [&b"FORM"[..], &[0; 4], kind].concat();
        let comm: &[u8] = match kind {
            b"AIFC" => b"\0\x02....\0\x10..........sowt\0\0",
            _ => b"\0\x02....\0\x10..........",
        };
        out.extend([&b"COMM"[..], &(comm.len() as u32).to_be_bytes(), comm].concat());
        out.extend(b"SSND\0\0\0\0\0\0\0\x02\0\0\0\0??");
        for s in first..first + n {
            let mut bytes = sector(s);
            if kind == b"AIFF" {
                bytes.chunks_mut(2).for_each(|b| b.reverse());
            }
            out.extend(bytes);
        }
        out
    };
    std::fs::write(dir.join("1 Track 1.aiff"), aiff(b"AIFF", 0, 20)).unwrap();
    std::fs::write(dir.join("2 Track 2.aiff"), aiff(b"AIFC", 20, 30)).unwrap();
    for first in [0, 150] {
        std::fs::write(dir.join(".TOC.plist"), plist(first)).unwrap();
        let disc = files::Folder::open(&dir).unwrap();
        let toc = disc.toc().unwrap().unwrap();
        let songs: Vec<_> = toc.songs().map(|s| (s.start, s.sectors)).collect();
        assert_eq!(songs, [(0, 20), (20, 30)]);
        let mut to = vec![0; 2 * SECTOR];
        for at in [0, 5, 18, 20, 48] {
            disc.sectors(at, &mut to).unwrap();
            assert!(to == [sector(at), sector(at + 1)].concat(), "{at}");
        }
        assert!(disc.sectors(50, &mut to).is_err());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
