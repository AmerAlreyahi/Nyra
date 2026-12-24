// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_media::image::testing::solid_jpeg;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-thumbs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ac_lib_6_made_once_then_read_from_the_cache_and_safe_to_delete() {
    let d = temp("cache");
    let photo = d.join("p.jpg");
    fs::write(&photo, solid_jpeg(800, 600, [200, 100, 50])).unwrap();
    let id = [7u8; 32];
    let cache = d.join("cache");
    let Made::Picture(a) = load_or_make(
        &cache,
        &id,
        &photo,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    ) else {
        panic!("no thumbnail")
    };
    assert_eq!((a.width, a.height), (320, 240));
    assert!(file(&cache, &id).exists());
    // the source gone: the cache still answers
    fs::remove_file(&photo).unwrap();
    assert!(matches!(
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none
        ),
        Made::Picture(_)
    ));
    // a damaged cache file is a miss, never a crash
    fs::write(file(&cache, &id), b"garbage").unwrap();
    assert!(matches!(
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none
        ),
        Made::None
    ));
    assert!(clear(&cache) > 0);
    assert_eq!(usage(&cache), 0);
    // videos: a placeholder
    assert!(matches!(
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Video,
            &Ticket::new(),
            |_| {},
            &frames::none
        ),
        Made::None
    ));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn review_a_cancelled_decode_is_not_a_final_none() {
    let d = temp("cancelled");
    let photo = d.join("p.jpg");
    fs::write(&photo, solid_jpeg(800, 600, [1, 2, 3])).unwrap();
    let t = Ticket::new();
    t.cancel();
    let got = load_or_make(
        &d.join("cache"),
        &[3u8; 32],
        &photo,
        Kind::Image,
        &t,
        |_| {},
        &frames::none,
    );
    assert!(matches!(got, Made::Cancelled), "{got:?}");
    assert!(!file(&d.join("cache"), &[3u8; 32]).exists());
    let _ = fs::remove_dir_all(&d);
}

/// Re-review 5: a read failure (here: the "photo" is a folder) says nothing about the file,
/// so it is asked again later, not remembered as "no picture" for good.
#[test]
fn rereview_5_an_io_failure_is_not_a_final_none() {
    let d = temp("io-failure");
    let not_a_file = d.join("p.jpg");
    fs::create_dir_all(&not_a_file).unwrap();
    let got = load_or_make(
        &d.join("cache"),
        &[4u8; 32],
        &not_a_file,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    );
    assert!(matches!(got, Made::Cancelled), "{got:?}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn review_a_cache_hit_writes_the_clock_at_most_hourly() {
    let d = temp("touch");
    let photo = d.join("p.jpg");
    fs::write(&photo, solid_jpeg(64, 48, [9, 9, 9])).unwrap();
    let cache = d.join("cache");
    let id = [5u8; 32];
    load_or_make(
        &cache,
        &id,
        &photo,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    );
    let at = file(&cache, &id);
    let set = |age: u64| {
        let f = fs::OpenOptions::new().write(true).open(&at).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age))
            .unwrap();
    };
    let mtime = || fs::metadata(&at).unwrap().modified().unwrap();
    // used a minute ago: a hit leaves the file alone
    set(60);
    let before = mtime();
    load_or_make(
        &cache,
        &id,
        &photo,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    );
    assert_eq!(
        mtime(),
        before,
        "a hit wrote the clock again within the hour"
    );
    // used two days ago: moved to now (the trim keeps it)
    set(2 * 86_400);
    let before = mtime();
    load_or_make(
        &cache,
        &id,
        &photo,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    );
    assert!(mtime() > before);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn review_temp_names_differ_per_write() {
    let d = temp("tmpnames");
    let p = file(&d, &[1u8; 32]);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..20 {
                    write_atomic(&p, &[7u8; 4096]).unwrap();
                }
            });
        }
    });
    assert_eq!(fs::read(&p).unwrap(), vec![7u8; 4096]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_lib_6_trim_keeps_the_newest_under_the_cap() {
    let d = temp("trim");
    let base = SystemTime::now() - std::time::Duration::from_secs(1000);
    for i in 0..10u8 {
        let p = file(&d, &[i; 32]);
        write_atomic(&p, &[0u8; 1000]).unwrap();
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(base + std::time::Duration::from_secs(u64::from(i)))
            .unwrap();
    }
    fs::write(folder(&d).join("00").join("x.tmp"), b"half").unwrap();
    assert_eq!(
        trim(&d, 20_000),
        10_000,
        "under the cap: only temp files go"
    );
    let left = trim(&d, 5000);
    assert!(left <= 4500, "trimmed to 90 % of the cap: {left}");
    // the newest stay
    assert!(file(&d, &[9; 32]).exists() && !file(&d, &[0; 32]).exists());
    let _ = fs::remove_dir_all(&d);
}

/// AC-CM-1: thumbnails made before colour management (folder `320`) are not shown again, and the
/// next trim removes them.
#[test]
fn ac_cm_1_old_unconverted_thumbnails_are_not_read_and_are_swept() {
    let d = temp("pipeline");
    let cache = d.join("cache");
    let id = [9u8; 32];
    let old = cache.join("thumbs").join("320").join("09");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join(ident::hex(&id)), b"an old unconverted thumbnail").unwrap();
    assert!(!file(&cache, &id).starts_with(cache.join("thumbs").join("320")));
    assert!(!file(&cache, &id).exists());
    trim(&cache, u64::MAX);
    assert!(!cache.join("thumbs").join("320").exists());
    // the current folder is left alone
    let now = file(&cache, &id);
    fs::create_dir_all(now.parent().unwrap()).unwrap();
    fs::write(&now, b"x").unwrap();
    trim(&cache, u64::MAX);
    assert!(now.exists());
}

/// Whatever folder the app adds to the cache is under the cap and goes with Clear: the film
/// engine's shaders were neither (2026-12-24).
#[test]
fn ac_lib_6_the_trim_and_clear_take_the_film_shaders_too() {
    let cache = temp("shaders");
    let dir = film_shaders(&cache);
    fs::create_dir_all(&dir).unwrap();
    for n in 0..10 {
        fs::write(dir.join(format!("shader_{n}")), [0u8; 100]).unwrap();
    }
    assert_eq!(usage(&cache), 1000);
    assert_eq!(trim(&cache, 500), 400);
    assert_eq!(clear(&cache), 400);
    assert!(!dir.exists());
}
