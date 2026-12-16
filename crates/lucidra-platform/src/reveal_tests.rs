// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// Review: "Open with" hands the launcher ONE argument, never through a shell, and a name
/// starting with `-` cannot be read as an option.
#[cfg(unix)]
#[test]
fn open_default_passes_one_argument_that_is_never_an_option() {
    for name in [
        "/home/a/--help.png",
        "-x.png",
        "/m/$(touch pwned).png",
        "/m/a,b.png",
        "/m/a\nb.png",
    ] {
        let c = imp::default_app(Path::new(name));
        let program = c.get_program().to_string_lossy().into_owned();
        assert!(program == "xdg-open" || program == "open", "{program}");
        let args: Vec<_> = c.get_args().collect();
        assert_eq!(args.len(), 1, "{name}");
        let arg = args[0].to_string_lossy();
        assert!(!arg.starts_with('-'), "{arg}");
        assert!(arg.ends_with(name.trim_start_matches('/')), "{arg}");
    }
    let f = imp::folder(Path::new("-dir/-x.png"));
    assert!(
        f.get_args()
            .all(|a| a == "-R" || !a.to_string_lossy().starts_with('-'))
    );
}

/// Review: a launcher's failure is told apart (no opener, no app, other), never dropped.
#[test]
fn exit_codes_become_failures() {
    assert_eq!(exited(Some(0), false), None);
    assert_eq!(exited(Some(3), false), Some(Failure::NoLauncher));
    assert_eq!(exited(Some(4), false), Some(Failure::NoApp));
    assert_eq!(exited(Some(2), false), Some(Failure::Failed));
    assert_eq!(exited(Some(1), true), Some(Failure::NoApp));
    assert_eq!(
        exited(None, false),
        Some(Failure::Failed),
        "killed by a signal"
    );
}

#[test]
fn ac_hc_5_only_web_and_store_links_start_a_launcher() {
    for bad in [
        "",
        "-x",
        "file:///etc/passwd",
        "/bin/sh",
        "http://insecure",
        "javascript:alert(1)",
        "https://ok\n--flag",
        "ms-windows-store:\\\\x",
    ] {
        assert_eq!(open_url(bad), Err(Failure::Failed), "{bad:?}");
    }
}
