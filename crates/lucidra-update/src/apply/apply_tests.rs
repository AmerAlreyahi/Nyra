// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::test_support::scratch;

/// AC-UPD-1 (a): Setup runs silently over the current folder, with the fixed switches; the folder
/// is quoted for Inno's own parser, and `/relaunch=1` only for "Restart now".
#[test]
fn ac_upd_1_setup_command_line_keeps_the_install_folder() {
    let a = setup::args(
        Path::new(r"C:\Temp\Nyra custom"),
        Path::new(r"C:\c\update.log"),
        false,
    );
    assert_eq!(
        a,
        [
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/CURRENTUSER",
            "/NORESTART",
            "/FORCECLOSEAPPLICATIONS",
            r#"/DIR="C:\Temp\Nyra custom""#,
            r#"/LOG="C:\c\update.log""#,
        ]
    );
    assert_eq!(
        setup::args(Path::new("x"), Path::new("y"), true)
            .last()
            .unwrap(),
        "/relaunch=1"
    );
}

/// AC-UPD-1 (b): the MSIX update defers registration while Nyra runs; a quote in the path is doubled.
#[test]
fn ac_upd_1_msix_update_defers_registration() {
    let c = msix::command(Path::new(r"C:\Users\o'neil\Nyra-x64.msix"));
    assert_eq!(
        c,
        r"Add-AppxPackage -Path 'C:\Users\o''neil\Nyra-x64.msix' -DeferRegistrationWhenPackagesAreInUse"
    );
}

#[cfg(not(windows))]
#[test]
fn ac_upd_1_windows_installers_are_refused_elsewhere() {
    let d = scratch("apply-os");
    let live = Live {
        exe: d.join("nyra"),
        appimage: None,
    };
    for ch in [
        Channel::Setup,
        Channel::Msix,
        Channel::Store,
        Channel::Unmanaged,
    ] {
        let r = run(ch, &d.join("f"), "9.9.9", &live, &d, false, &mut || Ok(()));
        assert!(matches!(r, Err(Error::Unsupported(_))), "{ch:?}");
    }
}

/// AC-UPD-1 (f): the macOS payload is one `Nyra.app`, swapped over the live bundle (whatever it is
/// called), and a translocated or mounted copy is "notify only".
#[test]
fn ac_upd_1_macos_bundle_is_swapped_and_translocated_copies_are_refused() {
    let d = scratch("apply-mac");
    let apps = d.join("Applications");
    let exe = apps.join("Nyra.app/Contents/MacOS/nyra");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::write(&exe, "exe old").unwrap();
    let archive = d.join("Nyra.app.tar.gz");
    std::fs::write(
        &archive,
        crate::updater::tests_targz(&[("Nyra.app/Contents/MacOS/nyra", "exe new")]),
    )
    .unwrap();
    let live = Live {
        exe: exe.clone(),
        appimage: None,
    };
    let updates = d.join("updates");
    assert_eq!(
        run(
            Channel::Dmg,
            &archive,
            "0.3.0",
            &live,
            &updates,
            false,
            &mut || Ok(())
        )
        .unwrap(),
        Applied::Swapped
    );
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe new");
    assert!(apps.join("Nyra.app.old").exists() && !apps.join(".update-0.3.0").exists());
    for bad in [
        "/private/var/folders/x/AppTranslocation/ABC/d/Nyra.app",
        "/Volumes/Nyra/Nyra.app",
    ] {
        let live = Live {
            exe: Path::new(bad).join("Contents/MacOS/nyra"),
            appimage: None,
        };
        let r = run(
            Channel::Dmg,
            &archive,
            "0.3.0",
            &live,
            &updates,
            false,
            &mut || Ok(()),
        );
        assert!(matches!(r, Err(Error::NotWritable)), "{bad}");
    }
}

/// A read-only install folder is "notify only" and nothing is left behind.
#[cfg(unix)]
#[test]
fn ac_upd_6_read_only_install_is_not_writable() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("apply-ro");
    let app = d.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("nyra"), "x").unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
    let archive = d.join("a.tar.gz");
    std::fs::write(&archive, crate::updater::tests_targz(&[("nyra", "y")])).unwrap();
    let live = Live {
        exe: app.join("nyra"),
        appimage: None,
    };
    let r = run(
        Channel::Tar,
        &archive,
        "0.3.0",
        &live,
        &d.join("u"),
        false,
        &mut || Ok(()),
    );
    let _ = std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755));
    // (root ignores directory modes: the probe only means something for a normal user)
    if !std::fs::metadata("/proc/self").is_ok_and(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
    {
        assert!(matches!(r, Err(Error::NotWritable)));
    }
}

/// AC-UPD-2: an archive entry that climbs out of the folder is not extracted.
#[test]
fn ac_upd_2_archive_entries_cannot_escape_the_folder() {
    let d = scratch("apply-slip");
    let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    let mut h = tar::Header::new_gnu();
    h.set_size(4);
    h.set_mode(0o644);
    // (the builder refuses `..`: write the name into the header bytes, as an attacker would)
    h.as_old_mut().name[..11].copy_from_slice(b"../escaped\0");
    h.set_cksum();
    b.append(&h, &b"evil"[..]).unwrap();
    let mut ok = tar::Header::new_gnu();
    ok.set_size(2);
    ok.set_mode(0o644);
    b.append_data(&mut ok, "nyra", &b"ok"[..]).unwrap();
    let gz = b.into_inner().unwrap().finish().unwrap();
    let archive = d.join("a.tar.gz");
    std::fs::write(&archive, gz).unwrap();
    let root = archive::unpack(&archive, &d.join("out"), true).unwrap();
    assert!(root.join("nyra").exists());
    assert!(!d.join("escaped").exists() && !d.join("out/escaped").exists());
}
