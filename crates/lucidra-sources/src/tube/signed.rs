// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether yt-dlp's project signed a release's list: its OpenPGP signature (RFC 4880: version 4, RSA with
//! SHA-512, over a file as it is), the one kind it makes. Anything else is not one.
use ring::signature::{RSA_PKCS1_2048_8192_SHA512, RsaPublicKeyComponents};

/// The modulus of "yt-dlp signing key", AC0C BBE6 848D 6A87 3464 AF4E 57CF 6593 3B5A 7581 (`public.key` in its
/// repository, the same since 2023).
const KEY: &[u8; 512] = include_bytes!("yt-dlp.key");
const EXPONENT: [u8; 3] = [1, 0, 1];

/// When (seconds since 1970) the project signed `list`, by `signature`.
pub(super) fn when(list: &[u8], signature: &[u8]) -> Option<u64> {
    // one packet of kind 2, its length in two bytes, and nothing after it
    let [0x89, a, b, body @ ..] = signature else {
        return None;
    };
    if body.len() != usize::from(u16::from_be_bytes([*a, *b])) {
        return None;
    }
    // version 4, a file as it is, RSA, SHA-512; the parts that are signed too
    let rest = body.strip_prefix(&[4, 0, 1, 10])?;
    let (signed, rest) = part(rest)?;
    let (_, rest) = part(rest)?;
    let (_, rest) = rest.split_at_checked(2)?;
    let (bits, number) = rest.split_at_checked(2)?;
    let bits = usize::from(u16::from_be_bytes([bits[0], bits[1]]));
    if number.len() != bits.div_ceil(8) || number.len() > KEY.len() {
        return None;
    }
    let mut whole = [0; KEY.len()];
    whole[KEY.len() - number.len()..].copy_from_slice(number);

    let head = &body[..6 + signed.len()];
    let mut message = list.to_vec();
    message.extend_from_slice(head);
    message.extend_from_slice(&[4, 0xff]);
    message.extend_from_slice(&u32::try_from(head.len()).ok()?.to_be_bytes());
    RsaPublicKeyComponents {
        n: &KEY[..],
        e: &EXPONENT[..],
    }
    .verify(&RSA_PKCS1_2048_8192_SHA512, &message, &whole)
    .ok()?;
    made(signed)
}

/// What a two-byte length leads, and what follows.
fn part(from: &[u8]) -> Option<(&[u8], &[u8])> {
    let (n, rest) = from.split_at_checked(2)?;
    rest.split_at_checked(usize::from(u16::from_be_bytes([n[0], n[1]])))
}

/// The time among the signed notes.
fn made(mut notes: &[u8]) -> Option<u64> {
    while let [n @ 1..192, rest @ ..] = notes {
        let (note, after) = rest.split_at_checked(usize::from(*n))?;
        // (the high bit only says that a reader must know the kind)
        if let [kind, time @ ..] = note
            && kind & 0x7f == 2
        {
            return Some(u32::from_be_bytes(time.try_into().ok()?).into());
        }
        notes = after;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &[u8] = include_bytes!("../../tests/fixtures/yt-dlp-2026.12.12-SHA2-256SUMS");
    const BY: &[u8] = include_bytes!("../../tests/fixtures/yt-dlp-2026.12.12-SHA2-256SUMS.sig");

    /// AC-YT-7: a real release's list passes; one byte changed anywhere, in it or in its signature, does not.
    #[test]
    fn ac_yt_7_only_the_projects_own_list() {
        assert_eq!(when(LIST, BY), Some(1_797_120_954));
        let changed = |of: &[u8], i: usize| {
            let mut c = of.to_vec();
            c[i] ^= 1;
            c
        };
        for i in [0, LIST.len() / 2, LIST.len() - 1] {
            assert_eq!(when(&changed(LIST, i), BY), None, "list, byte {i}");
        }
        // (the notes that are not signed, and the two bytes of the digest, prove nothing and are not read)
        let hashed = 9 + usize::from(BY[8]);
        let unsigned = hashed..hashed + 2 + usize::from(BY[hashed + 1]) + 2;
        for i in (0..BY.len()).filter(|i| !unsigned.contains(i)) {
            assert_eq!(when(LIST, &changed(BY, i)), None, "signature, byte {i}");
        }
        for n in 0..BY.len() {
            assert_eq!(when(LIST, &BY[..n]), None, "cut at {n}");
        }
        assert_eq!(when(LIST, b""), None);
    }
}
