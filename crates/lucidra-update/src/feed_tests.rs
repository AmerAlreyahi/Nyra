// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::net::Http;
use crate::test_support::{Server, TestKey, publish};

fn run(s: &Server, k: &TestKey, running: &str, ch: Channel) -> Result<Found, Error> {
    check(&Http::insecure(), &s.releases(), running, ch, &[k.public()])
}

/// AC-UPD-1: a newer signed release is found, with the asset for the channel.
#[test]
fn ac_upd_1_a_newer_release_is_offered_for_the_channel() {
    let (s, k) = (Server::start(), TestKey::new());
    let name = publish(&s, &k, "0.3.0", Channel::Tar, b"x");
    let Found::Newer(o) = run(&s, &k, "0.2.0", Channel::Tar).unwrap() else {
        panic!()
    };
    assert_eq!(
        (o.version.as_str(), o.asset.name.as_str()),
        ("0.3.0", name.as_str())
    );
    assert!(o.url.ends_with(&format!("/download/v0.3.0/{name}")));
    assert_eq!(
        s.requests(),
        2,
        "the manifest and its signature: one check, two small requests"
    );
}

/// AC-UPD-2: replay of an old release (equal or lower) is "nothing newer", never an update.
#[test]
fn ac_upd_2_equal_or_lower_version_is_not_an_update() {
    let (s, k) = (Server::start(), TestKey::new());
    publish(&s, &k, "0.2.0", Channel::Tar, b"x");
    assert_eq!(run(&s, &k, "0.2.0", Channel::Tar).unwrap(), Found::UpToDate);
    assert_eq!(run(&s, &k, "0.9.0", Channel::Tar).unwrap(), Found::UpToDate);
}

/// AC-UPD-2: a pre-release, an unsigned manifest, another key and a missing asset are refused.
#[test]
fn ac_upd_2_pre_release_unknown_key_and_missing_asset_are_refused() {
    let (s, k) = (Server::start(), TestKey::new());
    publish(&s, &k, "0.3.0-rc1", Channel::Tar, b"x");
    assert_eq!(
        run(&s, &k, "0.2.0", Channel::Tar).unwrap_err().check(),
        "version-format"
    );

    let s = Server::start();
    publish(&s, &TestKey::new(), "0.3.0", Channel::Tar, b"x");
    assert_eq!(
        run(&s, &k, "0.2.0", Channel::Tar).unwrap_err().check(),
        "signature"
    );

    let s = Server::start();
    publish(&s, &k, "0.3.0", Channel::Tar, b"x");
    assert_eq!(
        run(&s, &k, "0.2.0", Channel::Dmg).unwrap_err().check(),
        "no-asset"
    );
}

/// AC-UPD-2: a manifest whose asset name is a path is refused (it is joined to a folder).
#[test]
fn ac_upd_2_asset_names_with_path_parts_are_refused() {
    let (s, k) = (Server::start(), TestKey::new());
    let m = format!(
        r#"{{"version":"0.3.0","assets":{{"{}":{{"name":"../evil","size":1,"sha256":"{}"}}}}}}"#,
        Channel::Tar.asset_key(),
        "0".repeat(64)
    );
    s.put_body("/latest/download/nyra-update.json", m.as_bytes());
    s.put_body(
        "/latest/download/nyra-update.json.minisig",
        k.sign(m.as_bytes()).as_bytes(),
    );
    assert_eq!(
        run(&s, &k, "0.2.0", Channel::Tar).unwrap_err().check(),
        "asset-name"
    );
}

/// AC-UPD-5: offline is one failed request, reported as offline.
#[test]
fn ac_upd_5_offline_is_an_offline_error() {
    let k = TestKey::new();
    // (a port nobody listens on: bound once, then released)
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let e = check(
        &Http::insecure(),
        &format!("http://127.0.0.1:{port}/releases"),
        "0.2.0",
        Channel::Tar,
        &[k.public()],
    );
    assert_eq!(e.unwrap_err().check(), "offline");
}
