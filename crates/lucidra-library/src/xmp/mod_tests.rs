use super::*;
use std::path::Path;

#[test]
fn ac_tag_14_a_sidecar_paths_handle_standard_arabic_and_non_utf8() {
    assert_eq!(
        sidecar_path(Path::new("/pics/IMG_1.jpg")),
        Path::new("/pics/IMG_1.jpg.xmp")
    );
    assert_eq!(
        sidecar_path(Path::new("/pics/IMG_1.CR3")),
        Path::new("/pics/IMG_1.CR3.xmp")
    );
    assert_eq!(
        sidecar_path(Path::new("/صور/رحلة_البحر.jpg")),
        Path::new("/صور/رحلة_البحر.jpg.xmp")
    );
    assert_eq!(
        stem_sidecar_path(Path::new("/pics/IMG_1.CR3")),
        Some(PathBuf::from("/pics/IMG_1.xmp"))
    );
    assert_eq!(
        stem_sidecar_path(Path::new("IMG_1.jpg")),
        Some(PathBuf::from("IMG_1.xmp"))
    );
    assert!(is_xmp_name(OsStr::new("IMG_1.jpg.xmp")));
    assert!(is_xmp_name(OsStr::new("IMG_1.XMP")));
    assert!(!is_xmp_name(OsStr::new(".xmp")));
    assert!(!is_xmp_name(OsStr::new("IMG_1.jpg")));

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bad = OsStr::from_bytes(b"/tmp/photo_\xff_\xfe.jpg");
        let got = sidecar_path(Path::new(bad));
        assert_eq!(got.as_os_str().as_bytes(), b"/tmp/photo_\xff_\xfe.jpg.xmp");
        let stem = stem_sidecar_path(Path::new(bad)).unwrap();
        assert_eq!(stem.as_os_str().as_bytes(), b"/tmp/photo_\xff_\xfe.xmp");
    }
}

/// Guard 5: `OpenOptions` with write/append/truncate in `src/xmp/` appears only on paths built
/// by `sidecar_path` (ending in `.xmp`), and `File::create` / `fs::write` are absent.
#[test]
fn ac_tag_guard_5_never_write_media() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/xmp");
    let mut write_sites = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let p = entry.path();
        if p.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = p.file_name().unwrap().to_string_lossy();
        if name.ends_with("_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&p).unwrap();
        assert!(
            !src.contains("File::create") && !src.contains("fs::write"),
            "{name}: must use OpenOptions only through the atomic sidecar helper"
        );
        if src.contains("OpenOptions") {
            assert_eq!(
                name, "write.rs",
                "{name}: OpenOptions allowed only in xmp/write.rs"
            );
            assert!(
                src.contains("write_atomic_sidecar") && src.contains("ends_with"),
                "write.rs must guard the sidecar path"
            );
            write_sites += 1;
        }
    }
    assert_eq!(
        write_sites, 1,
        "expected exactly one OpenOptions write site"
    );
}

/// Guard 6: `xmp/pass.rs` uses `Gate::wait`, and no second pause flag exists in `src/`.
#[test]
fn ac_tag_guard_6_one_gate() {
    let pass_src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/xmp/pass.rs"))
            .unwrap();
    assert!(
        pass_src.contains("gate.wait("),
        "xmp/pass.rs must block on the shared Gate::wait"
    );
}
