// SPDX-License-Identifier: GPL-3.0-or-later
//! A server's photo the server itself could not read, and one that moves.
use std::sync::Arc;

use lucidra_sources::fake::Fake;
use lucidra_sources::immich::Immich;
use lucidra_sources::open::Client;

use super::*;

/// AC-IMM-8: the server has no preview: the original is opened. An animation is read from its copy here,
/// also when it is gone back to. Not there at all: that is said.
#[test]
fn ac_imm_8_no_preview_opens_the_original_and_an_animation_its_copy() {
    let dir = std::env::temp_dir().join(format!("nyra-hard-{}", std::process::id()));
    open::keep_in(&dir);
    let server = Fake::new(
        |a| match a.at.contains("/original") && !a.at.contains("0909") {
            true => (200, b"the file".to_vec()),
            false => (404, vec![]),
        },
    );
    let source = [77; 16];
    let client = Client::Photos(Immich::new(&server.base, "k"));
    open::connect(source, Arc::new(client));
    let path = |n: u8, name: &str| remote::root(&source).join(remote::rel(2026, 1, &[n; 16], name));
    let ask = |p: &Path| of(p, (800, 600), &Ticket::new(), &mut |_| ()).unwrap();
    let Ok((copy, _)) = ask(&path(2, "a.dng")) else {
        panic!("the original is there");
    };
    assert_eq!(std::fs::read(&copy).unwrap(), b"the file");
    assert_eq!(copy.extension().unwrap(), "dng");
    assert!(matches!(ask(&path(9, "gone.jpg")), Err(Error::Missing)));
    let gif = moving(&path(3, "a.gif")).unwrap();
    assert_eq!(std::fs::read(gif).unwrap(), b"the file");
    let here = Path::new("/home/a.gif");
    assert_eq!(moving(here).unwrap(), here);
    open::disconnect(&source);
    let _ = std::fs::remove_dir_all(&dir);
}
