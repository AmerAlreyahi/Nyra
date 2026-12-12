// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-2: motion has one source of truth. In `lucidra-app/src` and the kit's widgets, outside
//! `motion.rs` and the motion widgets (`lucidra-kit/src/anim/`), no raw duration, easing curve,
//! frame-progress call, motion distance/scale token arithmetic or visual lerp. Behaviour timers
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

const RULES: [Rule; 5] = [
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
    }),
    ("curve / frame progress", |l| {
        l.contains("Curve::")
            || l.contains(".ease(")
            || l.contains("motion::progress(")
            || l.contains("motion::done(")
    }),
    ("lerp of a visual value", |l| {
        // (`a + (b - a) * k`: an animation's progress as the factor; static drawing maths such
        // as colour mixes and the scrollbar thumb are not motion)
        (l.contains(" + (")
            && l.contains(" - ")
            && [") * k", ") * glide", ") * progress", ") * eased"]
                .iter()
                .any(|f| l.contains(f)))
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
        l.contains("motion::frames()") && !l.contains("Message::Tick")
    }),
];

/// The code of `src` before its test module, without comment lines.
fn code(src: &str) -> impl Iterator<Item = (usize, &str)> {
    src.lines()
        .enumerate()
        .take_while(|(_, l)| !l.trim_start().starts_with("#[cfg(test)]"))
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
    ];
    for (rule, example) in RULES.iter().zip(examples) {
        assert!((rule.1)(example), "{}: {example}", rule.0);
    }
    assert!(!(RULES[0].1)("pub const IDLE: Duration = motion::IDLE;"));
}
