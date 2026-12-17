// SPDX-License-Identifier: GPL-3.0-or-later
use sha2::{Digest, Sha256};

use super::*;
use crate::test_support::{TestKey, scratch};

fn sha(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

/// AC-UPD-2: a manifest signed with an unknown key, or altered after signing, is refused.
#[test]
fn ac_upd_2_bytes_refuse_unknown_key_and_changed_bytes() {
    let (ours, other) = (TestKey::new(), TestKey::new());
    let keys = [ours.public()];
    let sig = ours.sign(b"manifest");
    assert!(bytes(&keys, b"manifest", &sig).is_ok());
    assert_eq!(
        bytes(&keys, b"manifesT", &sig).unwrap_err().check(),
        "signature"
    );
    assert_eq!(
        bytes(&keys, b"manifest", &other.sign(b"manifest"))
            .unwrap_err()
            .check(),
        "signature"
    );
    assert_eq!(
        bytes(&keys, b"manifest", "junk").unwrap_err().check(),
        "signature-format"
    );
}

/// AC-UPD-1 / AC-UPD-2: either of the two built-in keys may sign (active + spare).
#[test]
fn ac_upd_1_spare_key_also_verifies() {
    let (a, b) = (TestKey::new(), TestKey::new());
    let keys = [a.public(), b.public()];
    assert!(bytes(&keys, b"x", &b.sign(b"x")).is_ok());
    assert!(bytes(&keys, b"x", &a.sign(b"x")).is_ok());
}

/// AC-UPD-2: a file whose `.minisig` is another file's, or that changed by one byte, is refused;
/// a wrong digest too.
#[test]
fn ac_upd_2_file_refuses_foreign_signature_changed_byte_and_wrong_digest() {
    let k = TestKey::new();
    let keys = [k.public()];
    let d = scratch("verify-file");
    let f = d.join("asset");
    std::fs::write(&f, b"payload one").unwrap();
    let sig = k.sign(b"payload one");
    assert!(file(&keys, &f, &sha(b"payload one"), &sig).is_ok());
    // another file's signature
    let foreign = k.sign(b"payload two");
    assert_eq!(
        file(&keys, &f, &sha(b"payload one"), &foreign)
            .unwrap_err()
            .check(),
        "signature"
    );
    // one byte changed after signing (the digest in the manifest is the new file's: still refused)
    std::fs::write(&f, b"payload onE").unwrap();
    assert_eq!(
        file(&keys, &f, &sha(b"payload onE"), &sig)
            .unwrap_err()
            .check(),
        "signature"
    );
    // a digest that is not the file's
    std::fs::write(&f, b"payload one").unwrap();
    assert_eq!(
        file(&keys, &f, &sha(b"other"), &sig).unwrap_err().check(),
        "sha256"
    );
}
