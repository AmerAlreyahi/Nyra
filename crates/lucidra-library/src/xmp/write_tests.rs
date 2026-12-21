use super::*;
use crate::xmp::read::parse;

#[test]
fn ac_tag_14_b_new_packet_contains_required_fields_and_escapes_xml() {
    let id = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let bytes = render_new(id, &["Cat", "Sea & Ocean"]);
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains(crate::xmp::NS_NYRA));
    assert!(text.contains("nyra:AssetId"));
    assert!(text.contains("Sea &amp; Ocean"));
    assert!(!text.contains("xmpMM:DocumentID"));
    assert!(!text.contains("xmpMM:InstanceID"));
    assert!(!text.contains("mwg-rs:"));

    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.asset_id.as_deref(), Some(id));
    assert_eq!(
        parsed.dc_subject.as_deref(),
        Some(&["Cat".to_string(), "Sea & Ocean".to_string()][..])
    );
    assert_eq!(
        parsed.lr_hierarchical.as_deref(),
        Some(
            &[
                "Nyra|Categories|Cat".to_string(),
                "Nyra|Categories|Sea & Ocean".to_string(),
            ][..]
        )
    );
    assert_eq!(
        parsed.digikam_tags.as_deref(),
        Some(
            &[
                "Nyra/Categories/Cat".to_string(),
                "Nyra/Categories/Sea & Ocean".to_string(),
            ][..]
        )
    );
}

#[test]
fn ac_tag_14_c_round_trips_digikam8_darktable4_and_lightroom_classic() {
    let id = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    // 1. digiKam 8
    let dk = include_bytes!("../../tests/fixtures/xmp/digikam8.jpg.xmp");
    let dk_out = rewrite_existing(dk, id, &["Cat", "Landscape"], &[]).unwrap();
    let dk_s = std::str::from_utf8(&dk_out).unwrap();
    assert!(dk_s.contains("digiKam:PickLabel=\"3\""));
    assert!(dk_s.contains("digiKam:ColorLabel=\"5\""));
    assert!(dk_s.contains("photoshop:Urgency=\"1\""));
    let dk_p = parse(&dk_out).unwrap();
    assert_eq!(dk_p.asset_id.as_deref(), Some(id));
    assert_eq!(dk_p.rating, Some(4));
    assert!(
        dk_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Jordan".to_string())
    );
    assert!(
        dk_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Cat".to_string())
    );
    assert!(
        dk_p.digikam_tags
            .as_ref()
            .unwrap()
            .contains(&"Travel/Jordan".to_string())
    );
    assert!(
        dk_p.digikam_tags
            .as_ref()
            .unwrap()
            .contains(&"Nyra/Categories/Cat".to_string())
    );

    // 2. darktable 4
    let dt = include_bytes!("../../tests/fixtures/xmp/darktable4.nef.xmp");
    let dt_out = rewrite_existing(dt, id, &["Mountain"], &[]).unwrap();
    let dt_s = std::str::from_utf8(&dt_out).unwrap();
    assert!(dt_s.contains("darktable:operation=\"filmicrgb\""));
    assert!(dt_s.contains("darktable:history"));
    assert!(dt_s.contains("xmpMM:DerivedFrom=\"IMG_1234.NEF\""));
    let dt_p = parse(&dt_out).unwrap();
    assert_eq!(dt_p.asset_id.as_deref(), Some(id));
    assert_eq!(dt_p.rating, Some(3));
    assert!(
        dt_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Desert".to_string())
    );
    assert!(
        dt_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Mountain".to_string())
    );
    assert!(
        dt_p.lr_hierarchical
            .as_ref()
            .unwrap()
            .contains(&"Nature|Desert".to_string())
    );
    assert!(
        dt_p.lr_hierarchical
            .as_ref()
            .unwrap()
            .contains(&"Nyra|Categories|Mountain".to_string())
    );

    // 3. Lightroom Classic
    let lr = include_bytes!("../../tests/fixtures/xmp/lightroom_classic.cr3.xmp");
    let lr_out = rewrite_existing(lr, id, &["Sunset"], &[]).unwrap();
    let lr_s = std::str::from_utf8(&lr_out).unwrap();
    assert!(lr_s.contains("crs:Exposure2012=\"+0.35\""));
    assert!(lr_s.contains("crs:ToneCurvePV2012"));
    assert!(lr_s.contains("xmp:Label=\"Blue\""));
    assert!(lr_s.contains("aux:Lens=\"RF50mm F1.2 L USM\""));
    let lr_p = parse(&lr_out).unwrap();
    assert_eq!(lr_p.asset_id.as_deref(), Some(id));
    assert_eq!(lr_p.rating, Some(5));
    assert!(
        lr_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Amman".to_string())
    );
    assert!(
        lr_p.dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Sunset".to_string())
    );

    // Re-updating removes stale Nyra categories while keeping external ones
    let lr_out2 = rewrite_existing(&lr_out, id, &["Landscape"], &["Sunset"]).unwrap();
    let lr_p2 = parse(&lr_out2).unwrap();
    assert!(
        lr_p2
            .dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Amman".to_string())
    );
    assert!(
        !lr_p2
            .dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Sunset".to_string())
    );
    assert!(
        lr_p2
            .dc_subject
            .as_ref()
            .unwrap()
            .contains(&"Landscape".to_string())
    );
}

#[test]
fn ac_tag_14_a_atomic_write_leaves_no_temp_files() {
    let dir = std::env::temp_dir().join(format!("lucidra-xmp-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let photo = dir.join("IMG_1.jpg");
    let sidecar = crate::xmp::sidecar_path(&photo);
    let data = render_new(&"a".repeat(64), &["Cat"]);
    write_atomic_sidecar(&sidecar, &data, Expect::Absent).unwrap();
    assert_eq!(std::fs::read(&sidecar).unwrap(), data);
    let entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["IMG_1.jpg.xmp"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lucidra-xmp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// AC-TAG-14 (concurrent edit): a sidecar another app changed after Nyra read it is not replaced,
/// and no temp file is left; one that still matches is replaced.
#[test]
fn ac_tag_14_a_changed_sidecar_is_not_overwritten() {
    let dir = scratch("changed");
    let sidecar = crate::xmp::sidecar_path(&dir.join("IMG_1.jpg"));
    let read = render_new(&"a".repeat(64), &["Cat"]);
    std::fs::write(&sidecar, &read).unwrap();
    let hash = crate::xmp::content_hash(&read);
    let theirs = render_new(&"a".repeat(64), &["Dog"]);
    std::fs::write(&sidecar, &theirs).unwrap(); // the other app, after Nyra read it
    let ours = render_new(&"a".repeat(64), &["Cat", "Sky"]);
    let err = write_atomic_sidecar(&sidecar, &ours, Expect::Hash(hash)).unwrap_err();
    assert!(is_changed(&err), "{err}");
    assert_eq!(std::fs::read(&sidecar).unwrap(), theirs);
    // a new sidecar must not replace a file that appeared meanwhile either
    let err = write_atomic_sidecar(&sidecar, &ours, Expect::Absent).unwrap_err();
    assert!(is_changed(&err));
    assert_eq!(std::fs::read(&sidecar).unwrap(), theirs);
    // unchanged since read: replaced
    write_atomic_sidecar(
        &sidecar,
        &ours,
        Expect::Hash(crate::xmp::content_hash(&theirs)),
    )
    .unwrap();
    assert_eq!(std::fs::read(&sidecar).unwrap(), ours);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp files");
    let _ = std::fs::remove_dir_all(&dir);
}
