// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Arc;

use super::*;
use crate::channel::Channel;
use crate::feed::{Found, check};
use crate::net::Http;
use crate::test_support::{Route, Server, TestKey, publish, scratch};

fn payload() -> Vec<u8> {
    (0..200_000u32)
        .map(|i| (i.wrapping_mul(31) >> 3) as u8)
        .collect()
}

fn offer(s: &Server, k: &TestKey) -> Offer {
    match check(
        &Http::insecure(),
        &s.releases(),
        "0.1.0",
        Channel::Tar,
        &[k.public()],
    )
    .unwrap()
    {
        Found::Newer(o) => o,
        Found::UpToDate => panic!("up to date"),
    }
}

/// AC-UPD-5: a download cut at 40 % resumes with `Range` and a `206`, and the file verifies.
#[test]
fn ac_upd_5_cut_download_resumes_with_a_range_request() {
    let (s, k) = (Server::start(), TestKey::new());
    let data = payload();
    let name = publish(&s, &k, "0.2.0", Channel::Tar, &data);
    let path = format!("/download/v0.2.0/{name}");
    s.put(
        &path,
        Route {
            body: data.clone(),
            cut_once_at: Some(data.len() * 2 / 5),
            ..Route::default()
        },
    );
    let (o, dir) = (offer(&s, &k), scratch("dl-resume"));
    let net = Http::insecure();
    let first = fetch(&net, &dir, &o, &[k.public()]);
    assert_eq!(first.unwrap_err().check(), "truncated");
    let part = staged_path(&dir, &o).with_file_name(format!("{name}.part"));
    let kept = std::fs::metadata(&part).unwrap().len();
    assert!(
        kept > 0 && (kept as usize) < data.len(),
        "{kept} bytes kept"
    );
    let done = fetch(&net, &dir, &o, &[k.public()]).unwrap();
    assert_eq!(std::fs::read(done).unwrap(), data);
    assert_eq!(
        s.ranges.lock().unwrap().as_slice(),
        [format!("bytes={kept}-")]
    );
    assert!(!part.exists());
}

/// AC-UPD-5: a server that ignores `Range` (200) or answers 416 restarts from 0; the file verifies.
#[test]
fn ac_upd_5_server_without_range_support_restarts_from_zero() {
    for (ignore_range, range_416) in [(true, false), (false, true)] {
        let (s, k) = (Server::start(), TestKey::new());
        let data = payload();
        let name = publish(&s, &k, "0.2.0", Channel::Tar, &data);
        let path = format!("/download/v0.2.0/{name}");
        s.put(
            &path,
            Route {
                body: data.clone(),
                ignore_range,
                range_416,
                cut_once_at: None,
            },
        );
        let (o, dir) = (offer(&s, &k), scratch("dl-restart"));
        let part = staged_path(&dir, &o).with_file_name(format!("{name}.part"));
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, &data[..1000]).unwrap();
        let done = fetch(&Http::insecure(), &dir, &o, &[k.public()]).unwrap();
        assert_eq!(
            std::fs::read(done).unwrap(),
            data,
            "ignore={ignore_range} 416={range_416}"
        );
    }
}

/// AC-UPD-2: an asset changed by one byte after signing is deleted, nothing is staged.
#[test]
fn ac_upd_2_a_changed_asset_is_deleted_not_staged() {
    let (s, k) = (Server::start(), TestKey::new());
    let mut data = payload();
    let name = publish(&s, &k, "0.2.0", Channel::Tar, &data);
    let o = offer(&s, &k);
    data[7] ^= 1;
    s.put_body(&format!("/download/v0.2.0/{name}"), &data);
    let dir = scratch("dl-bad");
    let e = fetch(&Http::insecure(), &dir, &o, &[k.public()]).unwrap_err();
    assert_eq!(e.check(), "sha256");
    assert!(!staged_path(&dir, &o).exists());
    assert!(
        !staged_path(&dir, &o)
            .with_file_name(format!("{name}.part"))
            .exists()
    );
}

/// AC-UPD-2: an asset signed by another file's signature fails the signature check.
#[test]
fn ac_upd_2_an_assets_signature_of_another_file_is_refused() {
    let (s, k) = (Server::start(), TestKey::new());
    let data = payload();
    let name = publish(&s, &k, "0.2.0", Channel::Tar, &data);
    s.put_body(
        &format!("/download/v0.2.0/{name}.minisig"),
        k.sign(b"something else").as_bytes(),
    );
    let (o, dir) = (offer(&s, &k), scratch("dl-sig"));
    let e = fetch(&Http::insecure(), &dir, &o, &[k.public()]).unwrap_err();
    assert_eq!(e.check(), "signature");
    assert!(
        std::fs::read_dir(dir.join("0.2.0"))
            .unwrap()
            .next()
            .is_none(),
        "nothing left staged"
    );
}

/// AC-UPD-5: only one staged version is kept.
#[test]
fn ac_upd_5_older_staged_versions_are_deleted() {
    let (s, k) = (Server::start(), TestKey::new());
    publish(&s, &k, "0.2.0", Channel::Tar, &payload());
    let (o, dir) = (offer(&s, &k), scratch("dl-prune"));
    std::fs::create_dir_all(dir.join("0.1.5")).unwrap();
    std::fs::write(dir.join("0.1.5/old.bin"), "x").unwrap();
    fetch(&Http::insecure(), &dir, &o, &[k.public()]).unwrap();
    assert!(!dir.join("0.1.5").exists());
    let _ = Arc::new(0); // (keeps the import list honest for the shared helpers)
}
