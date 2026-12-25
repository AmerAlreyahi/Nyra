// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-RENAME-A-4: the installers say Nyra, the Inno AppId is the one Lucidra used (so Nyra
//! upgrades it in place), and the upgrade removes the old program folder and shortcuts.
use std::path::Path;

fn read(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn ac_rename_a_4_inno_upgrades_lucidra_in_place_as_nyra() {
    let iss = read("packaging/windows/nyra.iss");
    let line = |key: &str| {
        iss.lines()
            .find(|l| l.starts_with(key))
            .unwrap_or("")
            .to_string()
    };
    // (the id Lucidra's installer used: changing it would leave two apps installed)
    assert_eq!(
        line("AppId="),
        "AppId={{3EB7365D-601B-4B45-AAB0-8370E50DE287}"
    );
    assert_eq!(line("AppName="), "AppName=Nyra");
    assert!(line("AppVerName=").starts_with("AppVerName=Nyra "));
    assert_eq!(line("DefaultDirName="), r"DefaultDirName={autopf}\Nyra");
    assert_eq!(
        line("OutputBaseFilename="),
        "OutputBaseFilename=Nyra-Setup-x64"
    );
    assert_eq!(line("UninstallDisplayName="), "UninstallDisplayName=Nyra");
    // an upgrade stays in the folder the user installed to (the default); only the old Lucidra
    // folder is replaced by the Nyra one (InitializeWizard)
    assert_eq!(
        line("UsePreviousAppDir="),
        "",
        "the default (yes) must stay"
    );
    assert!(iss.contains("SameText(ExtractFileName(RemoveBackslash(WizardDirValue)), 'Lucidra')"));
    assert!(iss.contains(r#"Name: "{autoprograms}\Nyra"; Filename: "{app}\nyra.exe""#));
    // the old program folder and the old shortcuts go; never anything under %APPDATA% / %LOCALAPPDATA%\lucidra
    let delete: Vec<&str> = iss
        .split("\n[InstallDelete]\n")
        .nth(1)
        .and_then(|s| s.split("\n[").next())
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("Type:"))
        .collect();
    assert_eq!(delete.len(), 4, "{delete:?}");
    // (and the YouTube helpers of the version before, inside the program's own folder)
    assert!(delete.iter().any(|l| l.ends_with(r#"Name: "{app}\tube""#)));
    assert!(delete.iter().any(|l| l.contains(r#"{autopf}\Lucidra""#)));
    assert!(
        delete
            .iter()
            .any(|l| l.contains(r#"{autoprograms}\Lucidra.lnk"#))
    );
    assert!(
        delete
            .iter()
            .any(|l| l.contains(r#"{autodesktop}\Lucidra.lnk"#))
    );
    assert!(
        !delete
            .iter()
            .any(|l| l.contains("appdata") || l.contains("{userappdata}"))
    );
}

#[test]
fn ac_rename_a_4_every_package_names_nyra() {
    let desktop = read("packaging/linux/nyra.desktop");
    assert!(desktop.contains("\nName=Nyra\n") && desktop.contains("\nIcon=nyra\n"));
    assert!(desktop.contains("StartupWMClass=nyra"));
    let plist = read("packaging/macos/Info.plist");
    for key in ["CFBundleName", "CFBundleDisplayName"] {
        assert!(
            plist.contains(&format!("<key>{key}</key><string>Nyra</string>")),
            "{key}"
        );
    }
    assert!(read("packaging/macos/build-dmg.sh").contains("Nyra.app"));
    let msix = read("packaging/msix/AppxManifest.xml");
    assert!(
        msix.contains("<DisplayName>Nyra</DisplayName>")
            && msix.contains(r#"Executable="nyra.exe""#)
    );
    // the binary and the CI artifacts
    assert!(read("crates/lucidra-app/Cargo.toml").contains("[[bin]]\nname = \"nyra\""));
    let ci = read(".github/workflows/ci.yml");
    assert!(ci.contains("name: nyra-${{ matrix.name }}") && ci.contains("Nyra-Setup-x64.exe"));
    assert!(!ci.contains("lucidra-${{ matrix.name }}") && !ci.contains("Lucidra-Setup"));
}
