// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn cmd(program: &str, args: &[&str]) -> Cmd {
    Cmd {
        program: program.into(),
        args: args.iter().map(|a| (*a).into()).collect(),
        optional: false,
    }
}

/// Review 7: a tool that does not answer in time is killed and reported, not waited for.
#[test]
fn review_wp_7_a_tool_that_hangs_is_killed_at_the_deadline() {
    let t = Instant::now();
    let r = run_within(&cmd("sleep", &["30"]), Duration::from_millis(200));
    assert!(
        matches!(r, Err(Failure::Failed(ref m)) if m.contains("timed out")),
        "{r:?}"
    );
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

#[test]
fn review_wp_7_a_tool_that_answers_gives_its_output_and_a_failing_one_an_error() {
    let ok = run_within(&cmd("echo", &["hello"]), Duration::from_secs(5)).unwrap();
    assert_eq!(ok.trim(), "hello");
    let bad = run_within(&cmd("false", &[]), Duration::from_secs(5));
    assert!(matches!(bad, Err(Failure::Failed(_))), "{bad:?}");
    let missing = run_within(&cmd("lucidra-no-such-tool", &[]), Duration::from_secs(5));
    assert_eq!(missing, Err(Failure::Unsupported));
}

/// Review 9: hyprctl exits 0 and says why it did not work; only "ok" is a success.
#[test]
fn review_wp_9_hyprctl_must_say_ok() {
    assert!(!refused("hyprctl", "ok\n"));
    assert!(refused("hyprctl", "wallpaper failed (not preloaded)"));
    assert!(refused("hyprctl", ""));
    assert!(!refused("gsettings", ""));
}

/// WP-2 item 5: a grandchild that keeps the pipe open after the tool is killed must not hold the
/// caller (the reader is detached, not joined).
#[test]
fn review_wp2_5_a_killed_tool_whose_child_holds_the_pipe_does_not_hold_us() {
    let t = Instant::now();
    let r = run_within(
        &cmd("sh", &["-c", "sleep 20 & sleep 20"]),
        Duration::from_millis(200),
    );
    assert!(matches!(r, Err(Failure::Failed(_))), "{r:?}");
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}
