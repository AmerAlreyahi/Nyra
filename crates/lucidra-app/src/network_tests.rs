// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-SET-6: every network feature the page lists is off in a fresh settings file.
#[test]
fn ac_set_6_every_network_switch_is_off_by_default() {
    let fresh = Settings::default();
    for f in &FEATURES {
        assert!(!(f.on)(&fresh), "a network feature is on by default");
    }
}

/// AC-SET-6: the page's list is the truth: while it is empty no network library may be a direct
/// dependency of any Lucidra crate (a feature that talks to the network is added to `FEATURES`
/// in the same change).
#[test]
fn ac_set_6_the_list_is_empty_only_while_no_crate_talks_to_the_network() {
    const NETWORK: [&str; 10] = [
        "reqwest",
        "ureq",
        "hyper",
        "isahc",
        "curl",
        "attohttpc",
        "surf",
        "tungstenite",
        "native-tls",
        "rustls",
    ];
    let meta = cargo_metadata();
    let direct = direct_dependencies(&meta);
    let found: Vec<&str> = NETWORK
        .iter()
        .copied()
        .filter(|n| direct.contains(*n))
        .collect();
    assert!(
        found.is_empty() || !FEATURES.is_empty(),
        "{found:?} uses the network but crate::network::FEATURES is empty"
    );
}

/// `cargo metadata` of the workspace (the dependency-direction test's call).
pub(crate) fn cargo_metadata() -> serde_json::Value {
    let out = std::process::Command::new(env!("CARGO"))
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
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The names of the libraries the workspace's crates depend on directly (normal dependencies,
/// not the workspace's own crates).
pub(crate) fn direct_dependencies(meta: &serde_json::Value) -> std::collections::BTreeSet<String> {
    let packages = meta["packages"].as_array().unwrap();
    let members: Vec<&str> = meta["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    let own: std::collections::BTreeSet<&str> = packages
        .iter()
        .filter(|p| members.contains(&p["id"].as_str().unwrap()))
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    packages
        .iter()
        .filter(|p| own.contains(p["name"].as_str().unwrap()))
        .flat_map(|p| p["dependencies"].as_array().unwrap())
        .filter(|d| d["kind"].is_null())
        .map(|d| d["name"].as_str().unwrap().to_string())
        .filter(|n| !own.contains(n.as_str()))
        .collect()
}
