// SPDX-License-Identifier: GPL-3.0-or-later
use super::detect::{self, Adapter};
use super::fake::Fake;
use super::store::{self, Source};
use super::*;
use crate::testing::Scratch;

/// A fake environment: these variables, these programs installed.
fn found(vars: &[(&str, &str)], programs: &[&str]) -> Option<Adapter> {
    let var = |k: &str| {
        vars.iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| v.to_string())
    };
    let has = |p: &str| programs.contains(&p);
    detect::detect(&var, &has)
}

/// AC-WP-5, AC-WP-3: each desktop is told from `XDG_CURRENT_DESKTOP` and its tool being installed.
#[test]
fn ac_wp_5_detects_each_desktop() {
    let gs = ["gsettings"];
    for (desktop, programs, want) in [
        ("GNOME", &gs[..], Some(Adapter::Gnome)),
        ("ubuntu:GNOME", &gs[..], Some(Adapter::Gnome)),
        ("Budgie:GNOME", &gs[..], Some(Adapter::Gnome)),
        ("X-Cinnamon", &gs[..], Some(Adapter::Cinnamon)),
        ("MATE", &gs[..], Some(Adapter::Mate)),
        (
            "KDE",
            &["plasma-apply-wallpaperimage"][..],
            Some(Adapter::Kde),
        ),
        ("KDE", &["qdbus6"][..], Some(Adapter::Kde)),
        ("XFCE", &["xfconf-query"][..], Some(Adapter::Xfce)),
        ("sway", &["swaymsg"][..], Some(Adapter::Sway)),
        ("Hyprland", &["swww"][..], Some(Adapter::Hyprland)),
        ("Hyprland", &["hyprctl"][..], Some(Adapter::Hyprland)),
        // the tool is not there: not supported, said so
        ("GNOME", &[][..], None),
        ("KDE", &["gsettings"][..], None),
        // a desktop we do not know
        ("LXQt", &["gsettings", "xfconf-query"][..], None),
        ("", &["gsettings"][..], None),
    ] {
        let vars = [("XDG_CURRENT_DESKTOP", desktop)];
        assert_eq!(found(&vars, programs), want, "{desktop} {programs:?}");
    }
    // a compositor that names itself only by its own variable
    let hypr = [("HYPRLAND_INSTANCE_SIGNATURE", "x")];
    assert_eq!(found(&hypr, &["swww"]), Some(Adapter::Hyprland));
    let sway = [("SWAYSOCK", "/run/sway.sock")];
    assert_eq!(found(&sway, &["swaymsg"]), Some(Adapter::Sway));
}

fn args(c: &detect::Cmd) -> Vec<&str> {
    c.args.iter().map(String::as_str).collect()
}

/// AC-WP-3: GNOME sets the light and the dark picture and the fit, with a file URI that names
/// the path exactly (spaces, quotes, Arabic).
#[test]
fn ac_wp_3_gnome_commands() {
    let cmds = detect::set_cmds(
        Adapter::Gnome,
        Path::new("/home/a/it's a صورة.jpg"),
        &|_| false,
    );
    let sets: Vec<Vec<&str>> = cmds.iter().map(args).collect();
    assert_eq!(cmds.len(), 3);
    assert!(cmds.iter().all(|c| c.program == "gsettings"));
    let uri = "'file:///home/a/it%27s%20a%20%D8%B5%D9%88%D8%B1%D8%A9.jpg'";
    assert_eq!(
        sets[0],
        ["set", "org.gnome.desktop.background", "picture-uri", uri]
    );
    assert_eq!(
        sets[1],
        [
            "set",
            "org.gnome.desktop.background",
            "picture-uri-dark",
            uri
        ]
    );
    assert_eq!(sets[2][2..], ["picture-options", "'zoom'"]);
}

/// AC-WP-3: each desktop's command is its own tool, the path one argument.
#[test]
fn ac_wp_3_other_desktops_commands() {
    let p = Path::new("/d/w x.jpg");
    let none = |_: &str| false;
    let c = detect::set_cmds(Adapter::Mate, p, &none);
    assert_eq!(
        args(&c[0]),
        [
            "set",
            "org.mate.background",
            "picture-filename",
            "'/d/w x.jpg'"
        ]
    );
    let c = detect::set_cmds(Adapter::Kde, p, &|n| n == "plasma-apply-wallpaperimage");
    assert_eq!(
        (c[0].program.as_str(), args(&c[0])),
        ("plasma-apply-wallpaperimage", vec!["/d/w x.jpg"])
    );
    let c = detect::set_cmds(Adapter::Kde, p, &|n| n == "qdbus6");
    assert_eq!(c[0].program, "qdbus6");
    assert!(args(&c[0])[3].contains("file:///d/w%20x.jpg"));
    let c = detect::set_cmds(Adapter::Sway, p, &none);
    assert_eq!(args(&c[0]), ["output", "*", "bg", "/d/w x.jpg", "fill"]);
    let c = detect::set_cmds(Adapter::Hyprland, p, &|n| n == "swww");
    assert_eq!(
        (c[0].program.as_str(), args(&c[0])),
        ("swww", vec!["img", "/d/w x.jpg"])
    );
    let c = detect::set_cmds(Adapter::Hyprland, p, &|n| n == "hyprctl");
    assert_eq!(c.len(), 2);
    let x = detect::xfce_set("/backdrop/screen0/monitor0/workspace0/last-image", p);
    assert_eq!(x.program, "xfconf-query");
    assert_eq!(*x.args.last().unwrap(), "/d/w x.jpg");
    let props = detect::xfce_props(
        "/backdrop/screen0/monitor0/workspace0/last-image\n/backdrop/screen0/monitor0/workspace0/image-style\n/backdrop/screen0/monitorHDMI-1/workspace0/last-image\n",
    );
    assert_eq!(props.len(), 2);
}

/// AC-WP-4: what gsettings says it shows is read back as a path (Undo), `None` when it says nothing.
#[test]
fn ac_wp_4_reads_what_gsettings_shows() {
    assert_eq!(
        detect::parse_got("'file:///home/a/it%27s%20a.jpg'\n"),
        Some(PathBuf::from("/home/a/it's a.jpg"))
    );
    assert_eq!(
        detect::parse_got("'/usr/share/bg.png'"),
        Some(PathBuf::from("/usr/share/bg.png"))
    );
    assert_eq!(detect::parse_got("''"), None);
    assert_eq!(detect::parse_got("@ms nothing"), None);
    // a path round-trips through a file URI
    let p = Path::new("/h/صورة 1 (2).jpg");
    let uri = detect::file_uri(p);
    assert_eq!(
        detect::parse_got(&format!("'{uri}'")),
        Some(p.to_path_buf())
    );
}

fn source(photo: &str) -> Source<'_> {
    Source {
        photo: Path::new(photo),
        len: 10,
        modified_secs: 5,
        room: (1920, 1080),
    }
}

/// AC-WP-2: a copy's name follows the photo, its edit and the screen's size; it lives in the folder
/// it is given, as `<16 hex>.jpg`.
#[test]
fn ac_wp_2_copy_names() {
    let dir = Path::new("/data/wallpapers");
    let a = store::copy_path(dir, &source("/p/a.jpg"));
    assert_eq!(a.parent(), Some(dir));
    let name = a.file_name().unwrap().to_str().unwrap();
    assert!(name.ends_with(".jpg") && name.len() == 20, "{name}");
    assert_eq!(a, store::copy_path(dir, &source("/p/a.jpg")));
    assert_ne!(a, store::copy_path(dir, &source("/p/b.jpg")));
    let edited = Source {
        modified_secs: 6,
        ..source("/p/a.jpg")
    };
    assert_ne!(a, store::copy_path(dir, &edited));
    let other_screen = Source {
        room: (2560, 1440),
        ..source("/p/a.jpg")
    };
    assert_ne!(a, store::copy_path(dir, &other_screen));
}

/// AC-WP-2: the clean-up keeps what a screen shows and the new copy, deletes the other copies and
/// nothing else (never a file that is not Lucidra's copy).
#[test]
fn ac_wp_2_cleanup_keeps_the_current_copies() {
    let s = Scratch::new("wp-prune");
    let dir = s.0.join("wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    let mk = |n: &str| {
        let p = dir.join(n);
        std::fs::write(&p, "x").unwrap();
        p
    };
    let (new, shown, old) = (
        mk("00000000000000aa.jpg"),
        mk("00000000000000bb.jpg"),
        mk("00000000000000cc.jpg"),
    );
    let (note, upper) = (mk("notes.txt"), mk("00000000000000DD.jpg"));
    std::fs::create_dir(dir.join("00000000000000ee.jpg")).unwrap();
    // the OS spells the path its own way: only the file name is compared
    let gone = store::prune(
        &dir,
        &[
            new.clone(),
            PathBuf::from("/elsewhere").join("00000000000000bb.jpg"),
        ],
    );
    assert_eq!(gone, 1);
    assert!(new.exists() && shown.exists() && note.exists() && upper.exists());
    assert!(!old.exists());
    assert!(dir.join("00000000000000ee.jpg").is_dir());
    assert_eq!(store::prune(&s.0.join("missing"), &[]), 0);
}

/// AC-WP-5: the fake desktop picks the screen the window is on, and "all screens" the largest size.
#[test]
fn ac_wp_5_fake_resolves_screens() {
    let d = Fake::two(Path::new("/w"));
    let at = |x| Spot {
        x,
        y: 10.0,
        scale: 1.0,
    };
    let r = d.resolve(Scope::ThisScreen, at(100.0)).unwrap();
    assert_eq!(
        (r.target, r.room),
        (Target::Screen("a".into()), (1920, 1080))
    );
    let r = d.resolve(Scope::ThisScreen, at(2000.0)).unwrap();
    assert_eq!(
        (r.target, r.room),
        (Target::Screen("b".into()), (2560, 1440))
    );
    let r = d.resolve(Scope::AllScreens, at(0.0)).unwrap();
    assert_eq!((r.target, r.room), (Target::All, (2560, 1440)));
    d.set(&Target::Screen("b".into()), Path::new("/c/new.jpg"))
        .unwrap();
    assert_eq!(d.shows("b"), Some(PathBuf::from("/c/new.jpg")));
    assert_eq!(d.shows("a"), Some(PathBuf::from("/w/a.jpg")));
}
