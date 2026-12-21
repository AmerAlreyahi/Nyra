// SPDX-License-Identifier: GPL-3.0-or-later
//! XMP sidecars integration tests (`docs/specs/tagging.md` AC-TAG-14..17).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lucidra_library::{Catalog, Cmd, Event, Library, Options, db, ident, search, xmp};
use lucidra_media::image::testing::{ExifEntry, encode, jpeg_with_exif, solid_jpeg};
use rusqlite::Connection;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-xmp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let rgba = vec![128u8; (w * h * 4) as usize];
    encode(&rgba, w, h, image::ImageFormat::Png)
}

struct Harness {
    lib: Library,
    rx: Receiver<Event>,
    catalog: Option<Arc<Catalog>>,
    idle: bool,
    sidecar_idle: bool,
    sidecar_progress: Vec<(u64, u64)>,
    sidecar_failed: Vec<(i64, u64, Vec<String>)>,
}

impl Harness {
    fn start(data: &Path, xmp_on: bool) -> Harness {
        let (tx, rx) = mpsc::channel();
        let lib = Library::start(
            data.to_path_buf(),
            Options {
                scan_on_start: true,
                xmp: xmp_on,
                ..Options::default()
            },
            move |e| {
                let _ = tx.send(e);
            },
        );
        Harness {
            lib,
            rx,
            catalog: None,
            idle: false,
            sidecar_idle: false,
            sidecar_progress: Vec::new(),
            sidecar_failed: Vec::new(),
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Harness) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Event::Catalog(c)) => self.catalog = Some(c),
                Ok(Event::Idle) => self.idle = true,
                Ok(Event::Progress(_)) => self.idle = false,
                Ok(Event::SidecarProgress { done, total }) => {
                    self.sidecar_idle = false;
                    self.sidecar_progress.push((done, total));
                }
                Ok(Event::SidecarIdle) => self.sidecar_idle = true,
                Ok(Event::SidecarFailed {
                    root,
                    count,
                    details,
                }) => self.sidecar_failed.push((root, count, details)),
                Ok(Event::Opened(r)) => assert!(r.is_ok(), "opened: {r:?}"),
                Ok(Event::InUse) => panic!("catalog in use"),
                Ok(_) => {}
                Err(_) => panic!("timed out waiting for {what}"),
            }
        }
    }

    fn settle(&mut self, n: usize) {
        self.until(&format!("{n} items"), |h| {
            h.idle && h.catalog.as_ref().is_some_and(|c| c.items.len() == n)
        });
    }

    fn settle_sidecars(&mut self) {
        self.until("sidecar idle", |h| h.sidecar_idle);
    }
}

#[test]
fn ac_tag_14_a_never_writes_media_and_handles_arabic_and_non_utf8_names() {
    let base = temp("hostile");
    let pics = base.join("صور_المكتبة");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();

    // 1. Arabic filename with ultrawide ratio (rule-tagged "Ultrawide")
    let ar_photo = pics.join("بانوراما_وادي_رم.png");
    let ar_bytes = png(344, 100);
    std::fs::write(&ar_photo, &ar_bytes).unwrap();
    let ar_mtime = std::fs::metadata(&ar_photo).unwrap().modified().unwrap();

    // 2. Non-UTF-8 filename on Linux (also ultrawide)
    #[cfg(target_os = "linux")]
    let raw_photo = {
        use std::os::unix::ffi::OsStrExt;
        let p = pics.join(std::ffi::OsStr::from_bytes(b"shot_\xff_\xfe.png"));
        std::fs::write(&p, &ar_bytes).unwrap();
        p
    };
    #[cfg(target_os = "linux")]
    let raw_mtime = std::fs::metadata(&raw_photo).unwrap().modified().unwrap();

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    // (macOS and Windows file systems refuse a name that is not valid text)
    let expected = if cfg!(target_os = "linux") { 2 } else { 1 };
    h.settle(expected);
    assert!(!xmp::sidecar_path(&ar_photo).exists(), "off by default");

    // Turn XMP on -> runs sidecar pass
    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    h.settle_sidecars();

    let ar_xmp = xmp::sidecar_path(&ar_photo);
    assert!(ar_xmp.exists(), "Arabic sidecar must be written");
    assert_eq!(std::fs::read(&ar_photo).unwrap(), ar_bytes);
    assert_eq!(
        std::fs::metadata(&ar_photo).unwrap().modified().unwrap(),
        ar_mtime
    );
    let parsed = xmp::read::parse(&std::fs::read(&ar_xmp).unwrap()).unwrap();
    assert!(parsed.asset_id.is_some());
    assert!(
        parsed
            .dc_subject
            .unwrap()
            .contains(&"Ultrawide".to_string())
    );

    #[cfg(target_os = "linux")]
    {
        let raw_xmp = xmp::sidecar_path(&raw_photo);
        assert!(raw_xmp.exists(), "non-UTF-8 sidecar must be written");
        assert_eq!(std::fs::read(&raw_photo).unwrap(), ar_bytes);
        assert_eq!(
            std::fs::metadata(&raw_photo).unwrap().modified().unwrap(),
            raw_mtime
        );
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn ac_tag_14_d_read_only_folder_skipped_and_counted_one_notice_per_root() {
    use std::os::unix::fs::PermissionsExt;
    let base = temp("readonly");
    let pics = base.join("pics");
    let locked_dir = pics.join("locked");
    let data = base.join("data");
    std::fs::create_dir_all(&locked_dir).unwrap();

    // Two tagged photos inside locked_dir
    std::fs::write(locked_dir.join("a.png"), png(344, 100)).unwrap();
    std::fs::write(locked_dir.join("b.png"), png(344, 100)).unwrap();

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(2);

    // Make folder read-only (skip if running as root)
    let mut perms = std::fs::metadata(&locked_dir).unwrap().permissions();
    perms.set_mode(0o555);
    std::fs::set_permissions(&locked_dir, perms).unwrap();
    let is_ro = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(locked_dir.join("probe.tmp"))
        .is_err();

    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    h.settle_sidecars();

    let mut restore = std::fs::metadata(&locked_dir).unwrap().permissions();
    restore.set_mode(0o755);
    let _ = std::fs::set_permissions(&locked_dir, restore);

    if is_ro {
        assert_eq!(h.sidecar_failed.len(), 1, "one notice per root");
        assert_eq!(h.sidecar_failed[0].1, 2, "2 sidecars couldn't be written");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// AC-TAG-14d (unreadable is not empty): a folder that cannot be listed (unplugged, no access) is
/// skipped and reported once; no write is attempted into it (before: one failed write per photo).
#[cfg(unix)]
#[test]
fn ac_tag_14_d_unreadable_folder_is_skipped_not_treated_as_empty() {
    use std::os::unix::fs::PermissionsExt;
    let base = temp("unreadable");
    let pics = base.join("pics");
    let hidden = pics.join("hidden");
    let data = base.join("data");
    std::fs::create_dir_all(&hidden).unwrap();
    std::fs::write(hidden.join("a.png"), png(344, 100)).unwrap();
    std::fs::write(hidden.join("b.png"), png(344, 100)).unwrap();

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(2);

    let set = |m| std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(m)).unwrap();
    set(0o000);
    let listable = std::fs::read_dir(&hidden).is_ok(); // running as root
    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    h.settle_sidecars();
    set(0o755);

    if !listable {
        assert_eq!(h.sidecar_failed.len(), 1, "one notice per root");
        assert_eq!(h.sidecar_failed[0].1, 1, "the folder, once, not each photo");
        assert!(h.sidecar_failed[0].2[0].contains("hidden"));
    }
    assert!(!xmp::sidecar_path(&hidden.join("a.png")).exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_14_e_moved_photo_gets_new_sidecar_and_old_is_never_deleted() {
    let base = temp("move");
    let pics = base.join("pics");
    let sub_a = pics.join("a");
    let sub_b = pics.join("b");
    let data = base.join("data");
    std::fs::create_dir_all(&sub_a).unwrap();
    std::fs::create_dir_all(&sub_b).unwrap();

    let photo_a = sub_a.join("shot.png");
    std::fs::write(&photo_a, png(344, 100)).unwrap();

    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(1);
    h.settle_sidecars();

    let xmp_a = xmp::sidecar_path(&photo_a);
    assert!(xmp_a.exists());

    // Move photo without its sidecar
    let photo_b = sub_b.join("shot.png");
    std::fs::rename(&photo_a, &photo_b).unwrap();
    h.idle = false;
    h.sidecar_idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.settle(1);
    h.settle_sidecars();

    assert!(xmp_a.exists(), "old sidecar must never be deleted");
    assert!(xmp::sidecar_path(&photo_b).exists(), "new sidecar created");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_15_a_edited_elsewhere_imports_keywords_rejects_removed_and_updates_search() {
    let base = temp("edited");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();

    let photo = pics.join("shot.png");
    std::fs::write(&photo, png(344, 100)).unwrap();

    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(1);
    h.settle_sidecars();

    let sidecar = xmp::sidecar_path(&photo);
    let orig = std::fs::read_to_string(&sidecar).unwrap();
    assert!(orig.contains("Ultrawide"));

    // Simulate editing in darktable/Lightroom: remove Ultrawide, add "Wadi Rum"
    let edited = orig
        .replace("<rdf:li>Ultrawide</rdf:li>", "<rdf:li>Wadi Rum</rdf:li>")
        .replace(
            "<rdf:li>Nyra|Categories|Ultrawide</rdf:li>",
            "<rdf:li>Places|Wadi Rum</rdf:li>",
        )
        .replace("<rdf:li>Nyra/Categories/Ultrawide</rdf:li>", "");
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&sidecar, edited.as_bytes()).unwrap();

    h.idle = false;
    h.sidecar_idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("idle after edit", |h| h.idle && h.sidecar_idle);

    // Search for "Wadi Rum" -> found; search for `tag:ultrawide` -> excluded because rejected!
    let conn = db::open_reader(&data).unwrap();
    let hits_kw = search::run::ids(&conn, &search::parse::parse("Wadi"), None).unwrap();
    assert_eq!(hits_kw.len(), 1, "imported keyword must be searchable");
    let hits_uw = search::run::ids(&conn, &search::parse::parse("tag:ultrawide"), None).unwrap();
    assert!(
        hits_uw.is_empty(),
        "rejected category must not be shown or searched"
    );

    // Sidecar was rewritten without Ultrawide and still keeps Wadi Rum
    let rewritten = xmp::read::parse(&std::fs::read(&sidecar).unwrap()).unwrap();
    assert!(
        !rewritten
            .dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Ultrawide".to_string())
    );
    assert!(
        rewritten
            .dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Wadi Rum".to_string())
    );

    // Now delete "Wadi Rum" externally and rescan -> deleted from tags & search
    let after_del = std::fs::read_to_string(&sidecar)
        .unwrap()
        .replace("<rdf:li>Wadi Rum</rdf:li>", "")
        .replace("<rdf:li>Places|Wadi Rum</rdf:li>", "");
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&sidecar, after_del.as_bytes()).unwrap();

    h.idle = false;
    h.sidecar_idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("idle after keyword removal", |h| h.idle && h.sidecar_idle);

    let hits_kw_after = search::run::ids(&conn, &search::parse::parse("Wadi"), None).unwrap();
    assert!(
        hits_kw_after.is_empty(),
        "keyword deleted in sidecar must be deleted in Nyra"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_15_b_preexisting_sidecars_stem_ambiguity_and_malformed() {
    let base = temp("preexisting");
    let pics = base.join("pics");
    let f1 = pics.join("unique");
    let f2 = pics.join("ambig");
    let f3 = pics.join("corrupt");
    let data = base.join("data");
    for d in [&f1, &f2, &f3] {
        std::fs::create_dir_all(d).unwrap();
    }

    // Folder 1: unique stem a.jpg + a.xmp (Lightroom style with Rating)
    std::fs::write(f1.join("a.jpg"), solid_jpeg(32, 24, [1, 2, 3])).unwrap();
    let lr = include_str!("fixtures/xmp/lightroom_classic.cr3.xmp");
    std::fs::write(f1.join("a.xmp"), lr).unwrap();

    // Folder 2: ambiguous stem b.jpg + b.png + b.xmp -> b.xmp ignored
    std::fs::write(f2.join("b.jpg"), solid_jpeg(32, 24, [4, 5, 6])).unwrap();
    std::fs::write(f2.join("b.png"), png(32, 24)).unwrap();
    std::fs::write(f2.join("b.xmp"), lr).unwrap();

    // Folder 3: malformed c.jpg.xmp -> untouched and counted
    std::fs::write(f3.join("c.jpg"), solid_jpeg(32, 24, [7, 8, 9])).unwrap();
    let bad_bytes = b"<broken><xml";
    std::fs::write(f3.join("c.jpg.xmp"), bad_bytes).unwrap();

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(4);

    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    h.settle_sidecars();

    // a.jpg got "Amman" from a.xmp; b.jpg/b.png did NOT; c.jpg.xmp untouched and counted
    let conn = db::open_reader(&data).unwrap();
    let hits = search::run::ids(&conn, &search::parse::parse("Amman"), None).unwrap();
    assert_eq!(hits.len(), 1, "only unique-stem a.jpg imports a.xmp");

    assert_eq!(std::fs::read(f3.join("c.jpg.xmp")).unwrap(), bad_bytes);
    assert_eq!(h.sidecar_failed.len(), 1);
    assert_eq!(h.sidecar_failed[0].1, 1);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_16_asset_id_rejoins_edited_and_moved_photo() {
    let base = temp("rejoin");
    let drive1 = base.join("drive1");
    let drive2 = base.join("drive2");
    let data = base.join("data");
    std::fs::create_dir_all(&drive1).unwrap();
    std::fs::create_dir_all(&drive2).unwrap();

    // Photo on drive 1: ultrawide so it gets a sidecar
    let p1 = drive1.join("editme.jpg");
    let orig_jpg = jpeg_with_exif(
        &solid_jpeg(344, 100, [10, 20, 30]),
        &[ExifEntry::Ascii(0x0110, "CameraX")],
        &[],
        &[],
        None,
        None,
    );
    std::fs::write(&p1, &orig_jpg).unwrap();

    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(drive1.clone()));
    h.settle(1);
    let item1_id = h.catalog.as_ref().unwrap().items[0].id;
    h.lib.send(Cmd::Favorite(item1_id, true));
    h.settle_sidecars();

    let xmp1 = xmp::sidecar_path(&p1);
    assert!(xmp1.exists());
    let parsed = xmp::read::parse(&std::fs::read(&xmp1).unwrap()).unwrap();
    assert_eq!(
        parsed.asset_id.as_deref(),
        Some(ident::hex(&item1_id).as_str())
    );

    // Edit photo pixels in another app (changes quick_id) and move both photo & sidecar to drive 2
    // (drive1 goes offline / unmounted, leaving item1_id missing in catalog)
    let edited_jpg = solid_jpeg(344, 100, [200, 100, 50]);
    let p2 = drive2.join("editme_v2.jpg");
    std::fs::write(&p2, &edited_jpg).unwrap();
    std::fs::rename(&xmp1, xmp::sidecar_path(&p2)).unwrap();
    std::fs::remove_dir_all(&drive1).unwrap();

    // Simulate missing item on drive1 (PR #72 leaves assets with missing_since; here detach path)
    // and ensure XMP rejoin attaches drive2/editme_v2.jpg to item1_id
    drop(h);
    {
        let conn = Connection::open(data.join(db::FILE)).unwrap();
        conn.execute("DELETE FROM asset_paths", []).unwrap();
    }

    let mut h2 = Harness::start(&data, true);
    h2.lib.send(Cmd::AddRoot(drive2.clone()));
    h2.settle(1);
    h2.settle_sidecars();

    let cat2 = h2.catalog.as_ref().unwrap();
    assert_eq!(cat2.items.len(), 1);
    // (the item's permanent id: its content id is the edited file's now, ADR 0024)
    assert_eq!(
        cat2.item_id(0),
        item1_id,
        "rejoined same item via nyra:AssetId"
    );
    assert!(cat2.items[0].favorite, "favourite preserved");

    // With XMP off, rule 3b is skipped: an edited+moved photo with a sidecar is treated as new
    let drive3 = base.join("drive3");
    std::fs::create_dir_all(&drive3).unwrap();
    let p3 = drive3.join("editme_v3.jpg");
    std::fs::write(&p3, solid_jpeg(344, 100, [11, 22, 33])).unwrap();
    std::fs::copy(xmp::sidecar_path(&p2), xmp::sidecar_path(&p3)).unwrap();
    std::fs::remove_dir_all(&drive2).unwrap();
    drop(h2);
    {
        let conn = Connection::open(data.join(db::FILE)).unwrap();
        conn.execute("DELETE FROM asset_paths", []).unwrap();
    }
    let mut h3 = Harness::start(&data, false);
    h3.lib.send(Cmd::AddRoot(drive3.clone()));
    h3.until("drive3 scanned with xmp off", |h| {
        h.idle
            && h.catalog
                .as_ref()
                .is_some_and(|c| c.items.iter().any(|it| &*it.name == "editme_v3.jpg"))
    });
    let it3 = h3
        .catalog
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|it| &*it.name == "editme_v3.jpg")
        .unwrap();
    assert_ne!(it3.id, item1_id, "sidecars off skips rule 3b");
    assert!(!it3.favorite);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_14_d_shared_gate_pauses_and_resumes_sidecar_pass() {
    let base = temp("gate");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();
    let img = png(344, 100);
    for i in 0..8 {
        std::fs::write(pics.join(format!("p_{i}.png")), &img).unwrap();
    }

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(8);

    // Hold the shared gate (Saver bit) before turning XMP on
    h.lib.gate().set(lucidra_library::gate::SAVER);
    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    std::thread::sleep(Duration::from_millis(80));
    assert!(!h.sidecar_idle, "pass must pause on shared gate");
    assert!(
        !xmp::sidecar_path(&pics.join("p_7.png")).exists(),
        "items wait behind gate"
    );

    // Release gate -> pass finishes
    h.lib.gate().set(0);
    h.settle_sidecars();
    for i in 0..8 {
        assert!(xmp::sidecar_path(&pics.join(format!("p_{i}.png"))).exists());
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_17_sidecar_write_median_under_2ms() {
    let dir = temp("perf1k");
    let id = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let bytes = xmp::write::render_new(id, &["Landscape", "Mountain", "Sunset"]);
    let mut times = Vec::with_capacity(1000);
    for i in 0..1000 {
        let p = xmp::sidecar_path(&dir.join(format!("IMG_{i:04}.jpg")));
        let t0 = Instant::now();
        xmp::write::write_atomic_sidecar(&p, &bytes, xmp::write::Expect::Absent).unwrap();
        times.push(t0.elapsed());
    }
    times.sort();
    let median = times[500];
    eprintln!("ac_tag_17: 1000 sidecar writes median = {median:?}");
    assert!(
        median <= Duration::from_millis(2),
        "median write took {median:?} (> 2 ms)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "10k measurement: run with --release --ignored --nocapture"]
fn ac_tag_17_10k_pass_and_walk_overhead() {
    let base = temp("perf10k");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();
    let img = png(344, 100);
    for folder in 0..50 {
        let sub = pics.join(format!("f_{folder:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        for i in 0..200 {
            std::fs::write(sub.join(format!("IMG_{i:04}.png")), &img).unwrap();
        }
    }

    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(10_000);

    // Measure incremental walk with XMP off
    let t_off = Instant::now();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("rescan xmp off", |h| h.idle);
    let walk_off = t_off.elapsed();

    // Measure 10k sidecar pass at idle priority
    let t_pass = Instant::now();
    h.sidecar_idle = false;
    h.lib.send(Cmd::SetXmp(true));
    h.settle_sidecars();
    let pass_10k = t_pass.elapsed();

    // Measure incremental walk with XMP on (re-scan without pass timing)
    let t_on = Instant::now();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("rescan xmp on", |h| h.idle);
    let walk_on = t_on.elapsed();
    h.settle_sidecars();

    eprintln!("ac_tag_17: 10k pass={pass_10k:?}, walk_off={walk_off:?}, walk_on={walk_on:?}");
    assert!(
        pass_10k <= Duration::from_secs(60),
        "10k pass took {pass_10k:?} (> 60 s)"
    );
    let _ = std::fs::remove_dir_all(&base);
}
