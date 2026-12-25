// SPDX-License-Identifier: GPL-3.0-or-later
//! Against the server of `scripts/servers/immich` (by hand, `--ignored`): NYRA_IMMICH its address,
//! NYRA_IMMICH_KEY the key `seed.py` wrote.
use lucidra_sources::immich::{Immich, Size};

#[test]
#[ignore = "needs the test server"]
fn ac_imm_a_real_server_is_read_whole() {
    let var = |n| std::env::var(n).expect(n);
    let c = Immich::new(&var("NYRA_IMMICH"), &var("NYRA_IMMICH_KEY"));
    let found = c.check().unwrap();
    eprintln!("{found:?}");
    let (mut all, mut page) = (Vec::new(), Some(1));
    while let Some(n) = page {
        let p = c.page(n, None).unwrap();
        all.extend(p.assets);
        page = p.next;
    }
    assert_eq!(all.len() as u64, found.photos + found.videos);
    assert!(
        all.windows(2).all(|w| w[0].taken >= w[1].taken),
        "newest first"
    );
    assert!(
        all.iter()
            .all(|a| a.width > 0 && a.height > 0 && a.size > 0)
    );
    let months = c.months().unwrap();
    assert_eq!(months.iter().map(|m| m.1).sum::<u64>(), all.len() as u64);
    assert_eq!(c.month(&months[0].0).unwrap().len() as u64, months[0].1);
    let newest = all.iter().map(|a| a.changed).max().unwrap();
    assert!(
        c.page(1, Some(newest + 1000)).unwrap().assets.is_empty(),
        "nothing changed since"
    );
    let photo = all.iter().find(|a| !a.video).unwrap();
    let to = std::env::temp_dir().join("nyra-real");
    for (size, least) in [
        (Size::Thumb, 500),
        (Size::Preview, 2000),
        (Size::Original, photo.size),
    ] {
        c.fetch(&photo.item, size, &to, &|| false).unwrap();
        assert!(std::fs::metadata(&to).unwrap().len() >= least, "{size:?}");
    }
    let was = photo.favorite;
    c.favorite(&[photo.item], !was).unwrap();
    let now = |c: &Immich| {
        c.page(1, Some(newest))
            .unwrap()
            .assets
            .iter()
            .find(|a| a.item == photo.item)
            .unwrap()
            .favorite
    };
    assert_eq!(now(&c), !was);
    c.favorite(&[photo.item], was).unwrap();
    assert_eq!(now(&c), was);
    let _ = std::fs::remove_file(&to);
}

/// The same for a music server: `NYRA_SUBSONIC`, `NYRA_SUBSONIC_USER` and `NYRA_SUBSONIC_PASSWORD`, the one in
/// `scripts/servers/navidrome`.
#[test]
#[ignore = "needs a server"]
fn ac_sub_a_real_music_server_is_read_whole() {
    use lucidra_sources::{immich::Fault, subsonic::Subsonic};
    let of = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let (base, user) = (of("NYRA_SUBSONIC"), of("NYRA_SUBSONIC_USER"));
    let c = Subsonic::new(&base, &user, &of("NYRA_SUBSONIC_PASSWORD"));
    println!("{:?}", c.check().unwrap());
    let wrong = Subsonic::new(&base, &user, "wrong");
    assert_eq!(wrong.check(), Err(Fault::WrongKey));
    let songs = c.songs(0).unwrap();
    assert_eq!(songs.len() as u64, c.scan().unwrap().unwrap().songs);
    assert_eq!(c.songs(songs.len() as u32).unwrap(), []);
    let one = &songs[0];
    println!("{one:?}");
    let to = std::env::temp_dir().join("nyra-real-cover");
    let go = || false;
    c.cover(one.cover.as_ref().unwrap(), 300, &to, &go).unwrap();
    assert!(std::fs::metadata(&to).unwrap().len() > 100);
    std::fs::remove_file(&to).unwrap();
    // (Navidrome gives a picture of its own for what it does not know: only that nothing breaks)
    let _ = c.cover("nope", 300, &to, &go);
    let _ = std::fs::remove_file(&to);
    let mut song = Vec::new();
    let read = std::io::Read::read_to_end(&mut c.song(&one.id).unwrap().read_from(0), &mut song);
    assert_eq!(read.unwrap() as u64, one.size);
    assert_eq!(c.song("nope"), Err(Fault::Gone));
    c.favorite(&[&one.id], true).unwrap();
    assert!(c.favorites().unwrap().iter().any(|s| s.id == one.id));
    c.favorite(&[&one.id], false).unwrap();
    assert!(c.favorites().unwrap().iter().all(|s| s.id != one.id));
    for p in c.playlists().unwrap() {
        let list = c.playlist(&p.id).unwrap();
        println!("{p:?}: {} songs", list.len());
        assert!(p.stamp().is_some());
        assert!(!list.is_empty());
        for item in list {
            assert!(songs.iter().any(|s| s.item == item));
        }
    }
    assert_eq!(c.playlist("nope"), Err(Fault::Gone));
    c.played(&one.id, false).unwrap();
    c.played(&one.id, true).unwrap();
}

/// docs/specs/youtube.md with YouTube itself: NYRA_TUBE a folder `packaging/tube/fetch.sh` made. The film's own
/// speed is what says the pieces work.
#[test]
#[ignore = "goes online"]
fn ac_yt_a_real_video_and_list() {
    use lucidra_sources::tube::{self, Tool};
    use std::io::Read;
    let dir = std::path::PathBuf::from(std::env::var("NYRA_TUBE").expect("NYRA_TUBE"));
    let exe = dir.parent().unwrap().join("nyra");
    let tool = Tool::find(&exe, &std::env::temp_dir().join("nyra-no-data")).expect("the helpers");
    let go = std::sync::atomic::AtomicBool::new(false);
    let at = std::time::Instant::now();
    let film = tube::film(&tool, "aqz-KE-bpKQ", &go).unwrap();
    eprintln!("{:?} after {:?}", film.title, at.elapsed());
    let file = film.file(&film.url).expect("a file with its size");
    let (at, mut got) = (std::time::Instant::now(), 0);
    let mut read = file.read_from(file.size / 2).take(20 << 20);
    let mut buf = vec![0; 128 << 10];
    loop {
        match read.read(&mut buf).expect("the film's bytes") {
            0 => break,
            n => got += n,
        }
    }
    let speed = got as f64 / at.elapsed().as_secs_f64() / 1e6;
    eprintln!("{got} bytes at {speed:.1} MB/s");
    assert_eq!(got, 20 << 20);
    let rows = tube::list(&tool, "RDfOT0BUpITw8", Some("fOT0BUpITw8"), &go).unwrap();
    eprintln!("{} in the mix", rows.len());
    assert!(rows.len() >= 20 && rows[0].id == "fOT0BUpITw8");
    // (asked for twice, the second time with the script engine)
    let at = std::time::Instant::now();
    let gone = tube::film(&tool, "aaaaaaaaaaa", &go).unwrap_err();
    eprintln!("{gone:?} after {:?}", at.elapsed());
    assert!(matches!(gone, tube::Trouble::Gone(_)));
}

/// AC-YT-7 with the project's real release: an old copy gets the newest, signed and checked, and it starts.
#[test]
#[ignore = "goes online, 40 MB"]
fn ac_yt_7_a_real_newer_helper() {
    use lucidra_sources::tube::{Tool, update};
    let from = std::path::PathBuf::from(std::env::var("NYRA_TUBE").expect("NYRA_TUBE"));
    let d = std::env::temp_dir().join(format!("nyra-newer-{}", std::process::id()));
    let (packed, data) = (d.join("app/tube"), d.join("data"));
    std::fs::create_dir_all(&packed).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
        if f.path().is_file() {
            std::fs::copy(f.path(), packed.join(f.file_name())).unwrap();
        }
    }
    std::fs::write(packed.join("version"), "2020.1.1").unwrap();
    let find = || Tool::find(&d.join("app/nyra"), &data).unwrap();
    assert!(find().program.starts_with(&packed));
    let go = std::sync::atomic::AtomicBool::new(false);
    assert!(update::fetch(&find(), &data, &go));
    let new = find().program;
    assert!(new.starts_with(&data));
    let said = std::process::Command::new(&new)
        .arg("--version")
        .output()
        .unwrap();
    let version = std::fs::read_to_string(data.join("tube/version")).unwrap();
    assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), version);
    let _ = std::fs::remove_dir_all(d);
}

/// Signs in with a name and password, and sends, finds, fetches and trashes a file (`NYRA_IMMICH_USER`,
/// `NYRA_IMMICH_PASSWORD`: the test account of `scripts/servers/immich`).
#[test]
#[ignore = "needs the test server"]
fn ac_svc_2_a_real_server_gives_a_key_and_takes_a_file() {
    use lucidra_sources::immich::Fault;
    use lucidra_sources::send::{Sent, There, sum};
    let var = |n| std::env::var(n).expect(n);
    let (base, user) = (var("NYRA_IMMICH"), var("NYRA_IMMICH_USER"));
    let wrong = Immich::sign_in(&base, &user, "wrong", None).err();
    assert_eq!(wrong, Some(Fault::WrongKey));
    let signed = Immich::sign_in(&base, &user, &var("NYRA_IMMICH_PASSWORD"), None).unwrap();
    signed.check().unwrap();
    let spare = signed.make_key("Nyra spare").unwrap();
    assert!(Immich::new(&base, &spare.secret).check().is_ok());
    signed.drop_key(&spare);
    let gone = Immich::new(&base, &spare.secret).check();
    assert_eq!(gone, Err(Fault::WrongKey), "a key taken back");
    let key = signed.make_key("Nyra test").unwrap().secret;
    signed.sign_out();
    assert_eq!(signed.check(), Err(Fault::WrongKey), "the sign-in is over");
    let c = Immich::new(&base, &key);
    let found = c.check().unwrap();
    assert!(found.rights.download && found.rights.upload && found.rights.trash);
    let dir = std::env::temp_dir().join(format!("nyra-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.join("a b – صورة.png");
    // (a picture no other run has sent: its size and colour are this moment's)
    let n = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let mut png = include_bytes!("own/dot.png").to_vec();
    png.extend(n.to_le_bytes());
    std::fs::write(&at, &png).unwrap();
    let go = || false;
    let s = sum(&at, &go).unwrap();
    assert_eq!(c.has(&[s]).unwrap(), [There::No]);
    let sent = Sent {
        path: &at,
        sum: s,
        made: 1_700_000_000_000,
        changed: 1_700_000_000_000,
        favorite: false,
    };
    let item = c.put(&sent, &go).unwrap();
    let there = |trashed| [There::Yes { item, trashed }];
    assert_eq!(c.has(&[s]).unwrap(), there(false));
    assert_eq!(c.put(&sent, &go).unwrap(), item, "once more: the same one");
    let back = dir.join("back");
    c.original(&item, png.len() as u64, 1 << 20, &back, &go)
        .unwrap();
    assert_eq!(std::fs::read(&back).unwrap(), png);
    // (as a large file comes, piece by piece)
    c.original(&item, u64::MAX, 1 << 20, &back, &go).unwrap();
    assert_eq!(std::fs::read(&back).unwrap(), png);
    assert_eq!(c.original(&item, 9, 9, &back, &go), Err(Fault::Gone));
    assert_eq!(c.moving(&item).unwrap(), None);
    let album = c.album_named("Nyra test").unwrap();
    assert_eq!(c.album_named("Nyra test").unwrap(), album);
    c.into_album(&album, &[item]).unwrap();
    assert!(c.album(&album).unwrap().contains(&item));
    c.trash(&[item]).unwrap();
    assert_eq!(c.has(&[s]).unwrap(), there(true));
    let _ = std::fs::remove_dir_all(&dir);
}
