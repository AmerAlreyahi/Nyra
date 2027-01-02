// SPDX-License-Identifier: GPL-3.0-or-later
//! The TV's messages as bytes: a length, then a protobuf message of a sender, a receiver, a subject and a text (the
//! Cast protocol's `CastMessage`, version 2.1.0).

/// Longer than any message a TV sends.
pub const LONGEST: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    pub from: String,
    pub to: String,
    pub about: String,
    pub text: String,
}

fn number(b: &mut Vec<u8>, mut n: u64) {
    while n > 0x7f {
        b.push(n as u8 | 0x80);
        n >>= 7;
    }
    b.push(n as u8);
}

/// With its length in front.
pub fn write(m: &Message) -> Vec<u8> {
    // (field 1: the version, 0; field 5: the kind, 0 = text)
    let mut b = vec![1 << 3, 0];
    for (field, text) in [(2, &m.from), (3, &m.to), (4, &m.about)] {
        b.push(field << 3 | 2);
        number(&mut b, text.len() as u64);
        b.extend(text.as_bytes());
    }
    b.extend([5 << 3, 0, 6 << 3 | 2]);
    number(&mut b, m.text.len() as u64);
    b.extend(m.text.as_bytes());
    let mut whole = (b.len() as u32).to_be_bytes().to_vec();
    whole.extend(b);
    whole
}

/// What came is no message: this is no TV.
#[derive(Debug, PartialEq, Eq)]
pub struct NoTv;

/// Takes the first whole message off `buf`. `Ok(None)`: more is to come.
pub fn take(buf: &mut Vec<u8>) -> Result<Option<Message>, NoTv> {
    let Some(long) = buf.get(..4).and_then(|b| b.try_into().ok()) else {
        return Ok(None);
    };
    let long = u32::from_be_bytes(long) as usize;
    if long > LONGEST {
        return Err(NoTv);
    }
    let Some(body) = buf.get(4..4 + long) else {
        return Ok(None);
    };
    let message = read(body).ok_or(NoTv)?;
    buf.drain(..4 + long);
    Ok(Some(message))
}

fn read(mut b: &[u8]) -> Option<Message> {
    let mut m = Message::default();
    while !b.is_empty() {
        let key = varint(&mut b)?;
        match key & 7 {
            0 => {
                varint(&mut b)?;
            }
            1 => b = b.get(8..)?,
            5 => b = b.get(4..)?,
            2 => {
                let long = usize::try_from(varint(&mut b)?).ok()?;
                let (data, rest) = b.split_at_checked(long)?;
                b = rest;
                let text = || String::from_utf8_lossy(data).into_owned();
                match key >> 3 {
                    2 => m.from = text(),
                    3 => m.to = text(),
                    4 => m.about = text(),
                    6 => m.text = text(),
                    _ => {}
                }
            }
            _ => return None,
        }
    }
    Some(m)
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut n = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = b.split_first()?;
        *b = rest;
        n |= u64::from(first & 0x7f) << shift;
        if first & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-CAST-3: a message crosses whole, in pieces too, and rubbish is told apart from "not all here yet".
    #[test]
    fn ac_cast_3_messages_cross_whole() {
        let m = Message {
            from: "sender-0".into(),
            to: "receiver-0".into(),
            about: "urn:x-cast:com.google.cast.tp.heartbeat".into(),
            text: format!("{{\"type\":\"PING\",\"pad\":\"{}\"}}", "ط".repeat(200)),
        };
        let bytes = write(&m);
        let mut buf = Vec::new();
        for (i, b) in bytes.iter().enumerate() {
            assert_eq!(take(&mut buf), Ok(None), "{i}");
            buf.push(*b);
        }
        buf.extend(&bytes[..9]);
        assert_eq!(take(&mut buf), Ok(Some(m.clone())));
        assert_eq!(buf, bytes[..9]);
        // (the shortest one written out by hand, as the protocol has it)
        let small = Message {
            from: "a".into(),
            to: "b".into(),
            about: "c".into(),
            text: "{}".into(),
        };
        let hand = [
            0, 0, 0, 17, 8, 0, 18, 1, b'a', 26, 1, b'b', 34, 1, b'c', 40, 0, 50, 2, b'{', b'}',
        ];
        assert_eq!(write(&small), hand);
        assert_eq!(take(&mut b"HTTP/1.1 400 Bad".to_vec()), Err(NoTv));
        for at in 0..bytes.len() {
            for value in [0, 0x7f, 0xff] {
                let mut bad = bytes.clone();
                bad[at] = value;
                let _ = take(&mut bad);
            }
        }
    }
}
