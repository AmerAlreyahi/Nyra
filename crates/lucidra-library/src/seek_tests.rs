// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_media::image::testing::solid_jpeg;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-seek-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ac_sp_1_slots_follow_the_length_from_half_a_second_to_10_s_or_20_s() {
    // a 5 s screen recording has ten slots, not one (the owner's bug: one picture for all of it)
    assert_eq!((step(5.0), count(5.0)), (0.5, 10));
    assert_eq!((step(600.0), count(600.0)), (1.0, 600));
    assert_eq!(step(3599.0), 3599.0 / 600.0);
    assert_eq!(step(7200.0), 12.0);
    assert_eq!(step(36_000.0), 20.0);
    assert_eq!(count(0.0), 1, "an unknown length still has a slot");
    // a position maps to the slot it is in, which is the nearest middle
    assert_eq!(slot_at(0.0, 5.0), 0);
    assert_eq!(slot_at(0.49, 5.0), 0);
    assert_eq!(slot_at(2.5, 5.0), 5);
    assert_eq!(slot_at(99999.0, 5.0), 9, "past the end is the last slot");
    assert_eq!(slot_at(-5.0, 5.0), 0);
    assert_eq!(time_of(5, 5.0), 2.75);
    assert!(
        (time_of(0, 0.2) - 0.1).abs() < 1e-9,
        "a middle stays in the film"
    );
}

#[test]
fn ac_sp_1_previews_are_160_px_wide_and_keep_their_aspect() {
    let (rgba, bytes) = make(solid_jpeg(1920, 1080, [90, 120, 200])).unwrap();
    assert_eq!((rgba.width, rgba.height), (160, 90));
    assert!(bytes.starts_with(&[0xFF, 0xD8]));
    assert!(make(b"not a picture".to_vec()).is_none());
}

#[test]
fn ac_sp_2_the_hovered_slot_first_then_five_each_side_nearest_first() {
    assert_eq!(wanted(10, 100), vec![10, 11, 9, 12, 8, 13, 7, 14, 6, 15, 5]);
    assert_eq!(
        wanted(0, 100),
        vec![0, 1, 2, 3, 4, 5],
        "nothing before the first"
    );
    assert_eq!(wanted(98, 100), vec![98, 99, 97, 96, 95, 94, 93]);
    assert_eq!(wanted(0, 1), vec![0]);
}

#[test]
fn ac_sp_4_stored_beside_then_renamed_private_and_read_back() {
    let c = temp("store");
    let id = [3u8; 32];
    let (_, bytes) = make(solid_jpeg(640, 360, [10, 200, 30])).unwrap();
    assert!(read(&c, &id, 4.0).is_none(), "nothing cached yet");
    store(&c, &id, 4.0, &bytes).unwrap();
    let got = read(&c, &id, 4.0).unwrap();
    assert_eq!((got.width, got.height), (160, 90));
    let p = file(&c, &id, 4.0);
    assert!(p.ends_with(format!("seek-thumbs/{}/4000ms.jpg", ident::hex(&id))));
    let stray: Vec<_> = fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "tmp"))
        .collect();
    assert!(stray.is_empty(), "no temp file is left");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&p), 0o600);
        assert_eq!(mode(p.parent().unwrap()), 0o700);
    }
}

#[test]
fn ac_sp_4_a_replaced_or_huge_cache_file_is_a_miss() {
    let c = temp("hostile");
    let id = [4u8; 32];
    fs::create_dir_all(file(&c, &id, 0.0).parent().unwrap()).unwrap();
    fs::write(file(&c, &id, 0.0), b"garbage").unwrap();
    fs::write(file(&c, &id, 1.0), vec![0u8; (MAX_BYTES + 10) as usize]).unwrap();
    // a real, but full-size, picture put where a preview goes
    fs::write(file(&c, &id, 2.0), solid_jpeg(2000, 1000, [1, 2, 3])).unwrap();
    for secs in [0.0, 1.0, 2.0] {
        assert!(read(&c, &id, secs).is_none(), "{secs} s");
    }
}

#[test]
fn ac_sp_4_the_thumbnail_trim_and_clear_take_the_previews_too() {
    let c = temp("trim");
    let (a, b) = ([5u8; 32], [6u8; 32]);
    let (_, bytes) = make(solid_jpeg(640, 360, [200, 20, 30])).unwrap();
    store(&c, &a, 0.0, &bytes).unwrap();
    store(&c, &b, 0.0, &bytes).unwrap();
    let one = bytes.len() as u64;
    assert_eq!(crate::thumbs::usage(&c), 2 * one);
    // the older film's file goes first, and its emptied folder with it
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(9000);
    fs::File::options()
        .write(true)
        .open(file(&c, &a, 0.0))
        .unwrap()
        .set_modified(old)
        .unwrap();
    crate::thumbs::trim(&c, one + one / 2);
    assert!(!file(&c, &a, 0.0).exists() && file(&c, &b, 0.0).exists());
    assert!(
        !file(&c, &a, 0.0).parent().unwrap().exists(),
        "the emptied film folder is removed"
    );
    assert_eq!(crate::thumbs::clear(&c), one);
    assert!(!root(&c).exists());
}

#[test]
fn ac_sp_4_a_film_has_one_id_for_its_bytes_and_time() {
    let d = temp("id");
    let (f, g) = (d.join("a.mp4"), d.join("b.mp4"));
    fs::write(&f, vec![7u8; 500_000]).unwrap();
    fs::copy(&f, &g).unwrap();
    let at = |p: &Path, secs| {
        let t = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_modified(t).unwrap();
    };
    at(&f, 1000);
    at(&g, 1000);
    assert_eq!(film_id(&f).unwrap(), film_id(&g).unwrap());
    assert!(film_id(&d.join("missing")).is_err());
    fs::write(&g, b"").unwrap();
    assert!(
        film_id(&g).is_ok(),
        "an empty file has an id (the grab refuses it later)"
    );
}

/// AC-SP-4: a film written again at the same path never shows the earlier one's previews, even
/// when the size and every sampled chunk are the same.
#[test]
fn ac_sp_4_two_films_written_at_one_path_have_two_ids() {
    let film = temp("same-path").join("a.mp4");
    let write = |bytes: &[u8], secs| {
        fs::write(&film, bytes).unwrap();
        let t = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let f = fs::File::options().write(true).open(&film).unwrap();
        f.set_modified(t).unwrap();
        film_id(&film).unwrap()
    };
    let mut bytes = vec![7u8; 500_000];
    let first = write(&bytes, 1000);
    bytes[100_000] = 8; // (between the first and the middle chunk: not sampled)
    assert_ne!(write(&bytes, 2000), first);
}
