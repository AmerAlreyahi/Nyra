// SPDX-License-Identifier: GPL-3.0-or-later
//! PLAN.md §3: the crate dependency direction, checked from `cargo metadata`.
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// Which Lucidra crates each Lucidra crate may depend on (normal deps).
fn allowed() -> BTreeMap<&'static str, &'static [&'static str]> {
    BTreeMap::from([
        (
            "lucidra-app",
            &[
                "lucidra-kit",
                "lucidra-core",
                "lucidra-media",
                "lucidra-player",
                "lucidra-library",
                "lucidra-platform",
                "lucidra-sources",
                "lucidra-ext",
                "lucidra-update",
                "lucidra-build-id",
                "lucidra-tag",
            ][..],
        ),
        ("lucidra-kit", &[][..]),
        ("lucidra-core", &[][..]),
        ("lucidra-build-id", &[][..]),
        // Windows: `compat\\vulkan-1.dll` in the package, for the PCs without one. Nothing links it.
        ("lucidra-vulkan-stub", &[][..]),
        ("lucidra-media", &["lucidra-core", "lucidra-build-id"][..]),
        ("lucidra-player", &["lucidra-core", "lucidra-build-id"][..]),
        (
            "lucidra-library",
            &["lucidra-core", "lucidra-media", "lucidra-tag"][..],
        ),
        // The tagging helper's own executable (`nyra-tag`): the inference runtime lives only here.
        ("lucidra-tag-helper", &["lucidra-tag"][..]),
        // The tagging helper's wire, client and (with `infer`) its own code: no network, no UI.
        (
            "lucidra-tag",
            &["lucidra-core", "lucidra-build-id", "lucidra-media"][..],
        ),
        ("lucidra-platform", &["lucidra-core"][..]),
        ("lucidra-sources", &["lucidra-core"][..]),
        ("lucidra-ext", &["lucidra-core"][..]),
        // The updater: feed, signatures, download, apply. A leaf (no Lucidra crate, no iced).
        ("lucidra-update", &[][..]),
        // Static design mocks only (PLAN.md §16): never shipped, nothing depends on it.
    ])
}

/// Only these crates may depend on iced (PLAN.md §3).
const MAY_USE_ICED: &[&str] = &["lucidra-app", "lucidra-kit"];

#[test]
fn crates_depend_only_downwards() {
    let out = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let allowed = allowed();
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    for pkg in meta["packages"].as_array().unwrap() {
        let name = pkg["name"].as_str().unwrap();
        let Some(ok) = allowed.get(name) else {
            wrong.push(format!(
                "{name}: not in the allowed map (add it to PLAN.md §3 first)"
            ));
            continue;
        };
        seen.insert(name);
        for dep in pkg["dependencies"].as_array().unwrap() {
            let dep_name = dep["name"].as_str().unwrap();
            let normal = dep["kind"].is_null();
            if dep_name.starts_with("lucidra-") && normal && !ok.contains(&dep_name) {
                wrong.push(format!("{name} -> {dep_name}"));
            }
            if dep_name.starts_with("iced") && !MAY_USE_ICED.contains(&name) {
                wrong.push(format!(
                    "{name} -> {dep_name} (only app and kit may use iced)"
                ));
            }
        }
    }
    assert_eq!(seen.len(), allowed.len(), "every crate in the map exists");
    assert!(
        wrong.is_empty(),
        "dependency direction broken:\n{}",
        wrong.join("\n")
    );
}

/// Performance rule (binary size budget): the app links no inference runtime. The tagging helper is
/// its own executable (`nyra-tag`, crate `lucidra-tag-helper`); `tract` in `nyra` would add ~17 MB.
#[test]
fn ac_tag_guard_the_app_binary_links_no_inference_runtime() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "lucidra-app",
            "-e",
            "normal",
            "--offline",
            "--prefix",
            "none",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8_lossy(&out.stdout);
    for big in ["tract-onnx", "tract-core", "tract-linalg"] {
        assert!(
            !tree.contains(&format!("{big} v")),
            "lucidra-app reaches {big}"
        );
    }
    assert!(tree.contains("lucidra-tag v"), "the client is linked");
}
