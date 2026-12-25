// SPDX-License-Identifier: GPL-3.0-or-later
//! Guards for the end-of-release break pass (docs/research/2026-12-22-rc-break.md).
mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use common::*;
use lucidra_library::xmp::pass::{self, DbBatch, Hooks};

/// One XMP pass over the catalog; `cancel_at_end`: the user stops it as it reports the last photo
/// (a scan ending, Stop, quit). Every batch the pass sent is applied, as the library does.
fn pass_once(rig: &mut Rig, cancel_at_end: bool) {
    let (cancel, gate) = (AtomicBool::new(false), lucidra_library::gate::Gate::new(0));
    let sent: Mutex<Vec<DbBatch>> = Mutex::new(Vec::new());
    let hooks = Hooks {
        gate: &gate,
        cancel: &cancel,
        on_progress: &|done, total| {
            if cancel_at_end && done == total {
                cancel.store(true, Ordering::Relaxed);
            }
        },
        on_batch: &|b| {
            sent.lock().unwrap().push(b);
            true
        },
        on_failed: &|_, _, _| {},
    };
    pass::run(rig.data.clone(), &hooks);
    for b in sent.into_inner().unwrap() {
        rig.w.apply_xmp(&b).unwrap();
    }
}

fn model_tag(rig: &mut Rig, item: &str, tag: &str) {
    rig.exec(&format!(
        "INSERT INTO tags(asset_id, tag, source, model) VALUES('{item}', '{tag}', 1, 'm')"
    ));
    rig.w.mark_tags_changed(&[item.to_string()]).unwrap();
}

// H1: a pass cancelled after it wrote a sidecar still records that write, so the next pass does
// not read Nyra's own file as another app's edit and reject a category the user never touched.
#[test]
fn rc_h1_a_sidecar_written_by_a_cancelled_pass_is_recorded() {
    let mut rig = Rig::new("rc-h1");
    let (id, dir) = rig.root("lib");
    write(&dir.join("a.jpg"), &jpeg(8, 6, 1), 10);
    rig.scan(id, &dir);
    let item = rig.item(id, "a.jpg").unwrap();
    model_tag(&mut rig, &item, "people");
    pass_once(&mut rig, false);
    model_tag(&mut rig, &item, "portrait");
    pass_once(&mut rig, true); // writes, then is cancelled before its last batch
    model_tag(&mut rig, &item, "child");
    pass_once(&mut rig, false);
    assert_eq!(
        rig.sql::<i64>("SELECT count(*) FROM tags WHERE rejected = 1"),
        0
    );
    let xmp = std::fs::read_to_string(dir.join("a.jpg.xmp")).unwrap();
    assert!(xmp.contains("Child"), "{xmp}");
}

// M4: a photo that becomes a burst gets its existing sidecar rewritten (marked stale).
#[test]
fn rc_m4_a_new_burst_marks_the_sidecars_of_its_photos_stale() {
    let mut rig = Rig::new("rc-m4");
    let (id, dir) = rig.root("lib");
    write(&dir.join("x_BURST001.jpg"), &jpeg(8, 6, 1), 10);
    rig.scan(id, &dir);
    rig.exec(&format!(
        "INSERT INTO sidecars(root_id, rel_path, name, size, mtime) \
         VALUES({id}, (SELECT rel_path FROM asset_paths LIMIT 1), 0, 100, 100)"
    ));
    write(&dir.join("x_BURST002.jpg"), &jpeg(8, 6, 2), 10);
    rig.scan(id, &dir);
    assert_eq!(
        rig.sql::<i64>("SELECT count(*) FROM assets WHERE burst_id IS NOT NULL"),
        2
    );
    assert_eq!(rig.sql::<i64>("SELECT size FROM sidecars"), -1);
}
