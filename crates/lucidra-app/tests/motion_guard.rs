// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-2: motion has one source of truth. In `lucidra-app/src` and the kit's widgets, outside
//! `motion.rs` and the motion widgets (`lucidra-kit/src/anim/`), no raw duration, easing curve,
//! progress call, motion distance/scale token arithmetic or visual lerp. Behaviour timers
//! live in `motion.rs` too (named, once). The few non-UI timers are in `motion_guard_allow.txt`,
//! one line each with its reason: `path-suffix | needle | reason`.
use std::path::{Path, PathBuf};

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The rules: (name, does this code line break it).
type Rule = (&'static str, fn(&str) -> bool);

const RULES: [Rule; 9] = [
    ("raw duration", |l| {
        [
            "from_millis(",
            "from_secs(",
            "from_micros(",
            "from_nanos(",
            "from_secs_f",
        ]
        .iter()
        .any(|n| l.contains(&format!("Duration::{n}")) || l.contains(&format!("::{n}")))
            || l.contains("Duration::new(")
    }),
    ("curve / frame progress", |l| {
        l.contains("Curve::") || l.contains(".ease(") || l.contains("motion::progress(")
    }),
    ("lerp of a visual value", |l| {
        // (`a + (b - a) * k`, any factor, and `a * (1 - t) + b * t`; static drawing maths such
        // as colour mixes and the scrollbar thumb are allow-listed one by one)
        lerp_by_ident(l)
            || (l.contains("(1.0 - ") && l.contains(" + ") && l.contains(" * "))
            || l.contains("fn lerp")
    }),
    ("motion distance/scale token arithmetic", |l| {
        [
            "OPEN_SCALE",
            "PANEL_SHIFT",
            "TOAST_RISE",
            "DRAG_SCALE",
            "RISE",
        ]
        .iter()
        .any(|t| l.contains(&format!("motion::{t}")))
            || l.contains(".rest(")
    }),
    ("hand-made frame subscription", |l| {
        (l.contains("motion::frames()") && !l.contains("Message::Tick"))
            || l.contains("window::frames")
            || l.contains("time::every(")
    }),
    ("hand-computed progress", |l| {
        l.contains("as_secs_f32() /") || l.contains("as_secs_f64() /")
    }),
    ("millisecond literal", |l| {
        let low = l.to_lowercase();
        let named = low.contains("_ms") || low.contains("millis");
        named
            && (low.contains(": f32 = ")
                || low.contains(": f64 = ")
                || low.contains("_ms = ")
                || low.contains("const "))
            && l.chars().any(|c| c.is_ascii_digit())
    }),
    ("eased value by hand", |l| {
        l.contains("powi(3)") && l.contains("1.0 - ")
    }),
    ("sine easing by hand", |l| {
        l.contains("sin()") && l.contains("PI") && l.contains("progress")
    }),
];

/// `x + (b - a) * ident` with a name (not a number) as the factor.
fn lerp_by_ident(l: &str) -> bool {
    let Some(open) = l.find(" + (") else {
        return false;
    };
    let rest = &l[open + 4..];
    let Some(close) = rest.find(") * ") else {
        return false;
    };
    rest[..close].contains(" - ")
        && rest[close + 4..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
}

/// The code of `src` before its `mod tests`, without comment lines. (A `#[cfg(test)]` helper
/// or import earlier in the file is scanned: stopping at the first one skipped whole files.)
fn code(src: &str) -> impl Iterator<Item = (usize, &str)> {
    src.lines()
        .enumerate()
        .take_while(|(_, l)| {
            let l = l.trim_start();
            let l = match l.strip_prefix("pub") {
                Some(r) => r.trim_start_matches(|c: char| c != ' ').trim_start(),
                None => l,
            };
            !(l.starts_with("mod tests") || l.starts_with("mod test "))
        })
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
        .map(|(i, l)| (i + 1, l))
}

fn findings() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let allow: Vec<(String, String)> = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/motion_guard_allow.txt"),
    )
    .unwrap()
    .lines()
    .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    .map(|l| {
        let p: Vec<&str> = l.splitn(3, '|').map(str::trim).collect();
        assert!(
            p.len() == 3 && !p[2].is_empty(),
            "allow-list line needs a reason: {l}"
        );
        (p[0].to_string(), p[1].to_string())
    })
    .collect();
    let mut files = Vec::new();
    rs_files(&root.join("lucidra-app/src"), &mut files);
    rs_files(&root.join("lucidra-kit/src"), &mut files);
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // the sources of truth, the test helpers and the allowed kinds of files
        if rel.ends_with("lucidra-kit/src/motion.rs")
            || rel.contains("lucidra-kit/src/anim/")
            || rel.contains("lucidra-kit/src/testing/")
            // test code lives in `*_tests.rs` / `tests.rs` files, which `code()` used to cut
            // off the tail of the code file
            || rel.ends_with("_tests.rs")
            || rel.ends_with("/tests.rs")
        {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        for (n, line) in code(&src) {
            for (name, broken) in RULES {
                if broken(line)
                    && !allow
                        .iter()
                        .any(|(p, needle)| rel.ends_with(p) && line.contains(needle))
                {
                    out.push(format!("{rel}:{n}: {name}: {}", line.trim()));
                }
            }
        }
    }
    out
}

#[test]
fn ac_ml_2_no_raw_motion_outside_motion_rs_and_the_widgets() {
    let found = findings();
    assert!(
        found.is_empty(),
        "{} finding(s):\n{}",
        found.len(),
        found.join("\n")
    );
}

/// The guard really looks: each rule catches its own example, and an allow-list line needs a
/// reason (a guard that matches nothing would pass forever).
#[test]
fn ac_ml_2_the_rules_catch_what_they_name() {
    let examples = [
        "const X: Duration = Duration::from_millis(5);",
        "let k = motion::progress(a, b, c, Curve::Soft);",
        "let x = a + (b - a) * k;",
        "let g = 1.0 - f.rest(1.0 - motion::OPEN_SCALE);",
        "subs.push(lucidra_kit::motion::frames().map(Foo));",
        "let p = now.duration_since(start).as_secs_f32() / 0.2;",
        "const FADE_MS: f32 = 180.0;",
        "let e = 1.0 - (1.0 - t).powi(3);",
        "let e = (t * std::f32::consts::PI / 2.0).sin() * progress;",
    ];
    for (rule, example) in RULES.iter().zip(examples) {
        assert!((rule.1)(example), "{}: {example}", rule.0);
    }
    // the variants a rule must also catch
    for (rule, example) in [
        (0, "let d = std::time::Duration::new(0, 5_000_000);"),
        (2, "let x = a + (b - a) * eased_value;"),
        (2, "let x = a * (1.0 - t) + b * t;"),
        (4, "iced::window::frames().map(Tick)"),
        (4, "iced::time::every(Duration::ZERO).map(Tick)"),
        (5, "let p = elapsed.as_secs_f64() / total;"),
    ] {
        assert!((RULES[rule].1)(example), "{}: {example}", RULES[rule].0);
    }
    // and not what is not motion
    assert!(!(RULES[2].1)("let x = a + (b - a) * 0.5;"));
    assert!(!(RULES[6].1)("let timeout_ms = settings.timeout_ms;"));
    assert!(!(RULES[0].1)("pub const IDLE: Duration = motion::IDLE;"));
}

/// The scan reaches code after an earlier `#[cfg(test)]` item and stops only at `mod tests`
/// (it used to stop at the first `#[cfg(test)]`, skipping whole files).
#[test]
fn ac_ml_2_the_scan_stops_at_mod_tests_not_at_the_first_cfg_test() {
    let src = "fn a() {}\n#[cfg(test)]\nuse std::time::Duration;\nfn b() { Duration::from_millis(5) }\n#[cfg(test)]\nmod tests {\n    fn t() { Duration::from_millis(7) }\n}\n";
    let src = format!("{src}pub(crate) mod tests {{ fn t() {{ Duration::from_millis(9) }} }}");
    let lines: Vec<_> = code(&src).map(|(_, l)| l.trim().to_string()).collect();
    assert!(
        lines.iter().any(|l| l.contains("from_millis(5)")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.contains("from_millis(7)")));
    assert!(
        !lines.iter().any(|l| l.contains("from_millis(9)")),
        "pub(crate) mod tests too"
    );
}
