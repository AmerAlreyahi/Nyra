// SPDX-License-Identifier: GPL-3.0-or-later
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::test_support::scratch;

/// `path -> contents` of every file under `dir` (what "byte-identical" compares).
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            match p.is_dir() {
                true => walk(base, &p, out),
                false => {
                    let rel = p
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.insert(rel, std::fs::read(&p).unwrap());
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn app(dir: &Path, tag: &str) {
    std::fs::create_dir_all(dir.join("LICENSES")).unwrap();
    std::fs::write(dir.join("nyra"), format!("exe {tag}")).unwrap();
    // (the tagging helper is its own executable beside the app: it is swapped with it)
    std::fs::write(dir.join("nyra-tag"), format!("helper {tag}")).unwrap();
    std::fs::write(dir.join("LICENSE.txt"), format!("licence {tag}")).unwrap();
    std::fs::write(dir.join("LICENSES/a"), format!("a {tag}")).unwrap();
}

/// AC-UPD-6: with step k failing, for every k, the old install is complete and nothing is left.
#[test]
fn ac_upd_6_failing_step_rolls_back_for_every_step() {
    let mut k = 1;
    loop {
        let d = scratch("swap-k");
        let (live, stage) = (d.join("live"), d.join("live/.update-9"));
        app(&live, "old");
        std::fs::write(live.join("channel"), "zip").unwrap();
        app(&stage, "new"); // (the new tree has no `channel`: the old one's stays)
        let before = snapshot(&live.join("."));
        let before: BTreeMap<_, _> = before
            .into_iter()
            .filter(|(p, _)| !p.starts_with(".update-"))
            .collect();
        let n = Cell::new(0);
        let mut gate = || {
            n.set(n.get() + 1);
            match n.get() == k {
                true => Err(std::io::Error::other("injected")),
                false => Ok(()),
            }
        };
        let r = swap_tree(&live, &stage, &mut gate);
        match r {
            Ok(done) => {
                assert!(k >= 7, "failed at {} steps only", k - 1);
                assert_eq!(
                    std::fs::read_to_string(live.join("nyra")).unwrap(),
                    "exe new"
                );
                assert!(
                    live.join("nyra.old").exists(),
                    "the old exe is kept until confirmed"
                );
                confirm(&done);
                assert!(!live.join("nyra.old").exists() && !live.join("LICENSES.old").exists());
                break;
            }
            Err(e) => {
                assert_eq!(e.check(), "apply");
                let _ = std::fs::remove_dir_all(&stage);
                assert_eq!(
                    snapshot(&live),
                    before,
                    "step {k}: the old install is whole"
                );
                assert!(!live.join("nyra.old").exists(), "step {k}: no .old left");
            }
        }
        k += 1;
        assert!(k < 50);
    }
}

/// AC-UPD-6 (AppImage): the file is replaced by one rename; a failure at either step keeps the old.
#[test]
fn ac_upd_6_file_swap_is_all_or_nothing_for_every_step() {
    for k in 1..=3 {
        let d = scratch("swap-file");
        let (live, new) = (d.join("nyra.AppImage"), d.join("new"));
        std::fs::write(&live, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        let n = Cell::new(0);
        let mut gate = || {
            n.set(n.get() + 1);
            match n.get() == k {
                true => Err(std::io::Error::other("injected")),
                false => Ok(()),
            }
        };
        match swap_file(&live, &new, &mut gate) {
            Ok(done) => {
                assert_eq!(k, 3, "only the third try has no failing step");
                assert_eq!(std::fs::read_to_string(&live).unwrap(), "new");
                assert_eq!(std::fs::read_to_string(dot_old(&live)).unwrap(), "old");
                rollback(&done);
                assert_eq!(std::fs::read_to_string(&live).unwrap(), "old");
            }
            Err(_) => {
                assert_eq!(std::fs::read_to_string(&live).unwrap(), "old", "step {k}");
                assert!(!dot_old(&live).exists(), "step {k}");
            }
        }
    }
}

/// AC-UPD-6 (nyra-tag): the helper beside the app is swapped with it: after an update both are the
/// new version's, and the old helper is kept as `.old` until the new one has started well.
#[test]
fn ac_upd_6_the_helper_beside_the_app_is_swapped_with_it() {
    let d = scratch("swap-helper");
    let (live, stage) = (d.join("live"), d.join("live/.update-9"));
    app(&live, "old");
    app(&stage, "new");
    let mut gate = || Ok(());
    let done = swap_tree(&live, &stage, &mut gate).unwrap();
    assert_eq!(std::fs::read(live.join("nyra-tag")).unwrap(), b"helper new");
    assert_eq!(std::fs::read(live.join("nyra")).unwrap(), b"exe new");
    assert!(
        done.iter()
            .any(|e| e.live.ends_with("nyra-tag") && e.old.is_some()),
        "{done:?}"
    );
}
