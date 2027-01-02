// SPDX-License-Identifier: GPL-3.0-or-later
//! The question "which TVs are here?" and its answers, as bytes (multicast DNS: RFC 6762 and 6763). What comes in
//! is from anyone on the network: every length is checked and nothing is followed twice.
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use super::Tv;

pub const SERVICE: &str = "_googlecast._tcp.local";

const A: u16 = 1;
const PTR: u16 = 12;
const TXT: u16 = 16;
const SRV: u16 = 33;
/// Class "internet"; the top bit asks for the answer to come straight back.
const IN: u16 = 1;
const STRAIGHT: u16 = 0x8000;

/// "Who here offers casting?"
pub fn question() -> Vec<u8> {
    let mut b = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    name(&mut b, SERVICE);
    b.extend(PTR.to_be_bytes());
    b.extend((IN | STRAIGHT).to_be_bytes());
    b
}

fn name(b: &mut Vec<u8>, dotted: &str) {
    for label in dotted.split('.') {
        b.push(label.len() as u8);
        b.extend(label.as_bytes());
    }
    b.push(0);
}

/// The answer a TV gives (the fake one of the tests). `called`: its name on the network.
#[cfg(any(test, feature = "testing"))]
pub fn answer(called: &str, port: u16, txt: &[&str], at: Option<Ipv4Addr>) -> Vec<u8> {
    let records = 3 + u8::from(at.is_some());
    let mut b = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, records - 1];
    name(&mut b, SERVICE);
    let record = |b: &mut Vec<u8>, kind: u16, data: Vec<u8>| {
        b.extend(kind.to_be_bytes());
        b.extend(IN.to_be_bytes());
        b.extend(120u32.to_be_bytes());
        b.extend((data.len() as u16).to_be_bytes());
        b.extend(data);
    };
    // (the service's name again is a pointer to the first one, as real ones write it)
    let mut whole = vec![called.len() as u8];
    whole.extend(called.as_bytes());
    whole.extend([0xc0, 12]);
    record(&mut b, PTR, whole.clone());
    b.extend(&whole);
    let data = (txt.iter()).flat_map(|t| std::iter::once(t.len() as u8).chain(t.bytes()));
    record(&mut b, TXT, data.collect());
    b.extend(&whole);
    let mut data = vec![0, 0, 0, 0];
    data.extend(port.to_be_bytes());
    name(&mut data, "tv-host.local");
    record(&mut b, SRV, data);
    if let Some(at) = at {
        name(&mut b, "tv-host.local");
        record(&mut b, A, at.octets().to_vec());
    }
    b
}

/// A cursor over the packet.
struct Read<'a> {
    all: &'a [u8],
    at: usize,
}

impl<'a> Read<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let part = self.all.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(part)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    /// A name's labels. A pointer may only go back, so there is no going round in circles.
    fn name(&mut self) -> Option<Vec<String>> {
        let (mut labels, mut at, mut back) = (Vec::new(), self.at, None);
        loop {
            let long = *self.all.get(at)?;
            match long {
                0 => {
                    self.at = back.unwrap_or(at + 1);
                    return Some(labels);
                }
                1..=63 => {
                    let label = self.all.get(at + 1..at + 1 + usize::from(long))?;
                    labels.push(String::from_utf8_lossy(label).into_owned());
                    at += 1 + usize::from(long);
                }
                0xc0.. => {
                    let to = usize::from(long & 0x3f) << 8 | usize::from(*self.all.get(at + 1)?);
                    back.get_or_insert(at + 2);
                    at = Some(to).filter(|to| *to < at)?;
                }
                _ => return None,
            }
            if labels.len() > 32 {
                return None;
            }
        }
    }
}

/// The TVs an answer names; `from` is where it came from, and the TV's address when the answer leaves that out.
pub fn answers(packet: &[u8], from: IpAddr) -> Vec<Tv> {
    read(packet, from).unwrap_or_default()
}

fn read(packet: &[u8], from: IpAddr) -> Option<Vec<Tv>> {
    let mut r = Read { all: packet, at: 0 };
    r.take(2)?;
    // (a question, our own included, answers nothing)
    if r.u16()? & 0x8000 == 0 {
        return None;
    }
    let questions = r.u16()?;
    let records = usize::from(r.u16()?) + usize::from(r.u16()?) + usize::from(r.u16()?);
    for _ in 0..questions {
        r.name()?;
        r.take(4)?;
    }
    let service: Vec<String> = SERVICE.split('.').map(String::from).collect();
    let ours = |name: &[String]| {
        name.len() > service.len()
            && (name[name.len() - service.len()..].iter().zip(&service))
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    let mut ports = BTreeMap::new();
    let mut says = BTreeMap::new();
    let mut places = BTreeMap::new();
    for _ in 0..records.min(256) {
        // (what was read up to a broken record still counts)
        let Some(name) = r.name() else { break };
        let Some(head) = r.take(8) else { break };
        let Some(long) = r.u16() else { break };
        let (kind, data_at) = (u16::from_be_bytes([head[0], head[1]]), r.at);
        let Some(data) = r.take(long.into()) else {
            break;
        };
        match kind {
            SRV if ours(&name) && data.len() > 6 => {
                let port = u16::from_be_bytes([data[4], data[5]]);
                let mut host = Read {
                    all: packet,
                    at: data_at + 6,
                };
                ports.insert(name, (port, host.name().unwrap_or_default()));
            }
            TXT if ours(&name) => {
                says.insert(name, texts(data));
            }
            A => {
                if let Ok(four) = <[u8; 4]>::try_from(data) {
                    places.insert(name, IpAddr::from(Ipv4Addr::from(four)));
                }
            }
            _ => {}
        }
    }
    let tvs = ports.into_iter().filter_map(|(name, (port, host))| {
        let says = says.get(&name)?;
        let says = |key: &str| says.get(key).cloned().unwrap_or_default();
        // (bit 0: it has a picture; a speaker has none)
        let can: u32 = says("ca").parse().unwrap_or(1);
        let id = match says("id") {
            id if id.is_empty() => name[0].clone(),
            id => id,
        };
        let called = match says("fn") {
            called if called.trim().is_empty() => says("md"),
            called => called,
        };
        (can & 1 == 1 && port != 0 && !called.trim().is_empty()).then(|| Tv {
            id,
            name: shown(&called),
            model: shown(&says("md")),
            at: SocketAddr::new(*places.get(&host).unwrap_or(&from), port),
        })
    });
    Some(tvs.collect())
}

/// Somebody else's words on our page: one line, not endless.
fn shown(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    clean.trim().chars().take(64).collect()
}

fn texts(mut data: &[u8]) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    while let Some((long, rest)) = data.split_first() {
        let Some((one, rest)) = rest.split_at_checked(usize::from(*long)) else {
            break;
        };
        if let Some((key, value)) = String::from_utf8_lossy(one).split_once('=') {
            all.insert(key.to_ascii_lowercase(), value.to_string());
        }
        data = rest;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 7));
    const SAYS: [&str; 4] = [
        "id=aa11",
        "fn=Living room TV",
        "md=Chromecast with Google TV",
        "ca=201221",
    ];

    /// AC-CAST-2: a TV's answer gives its name, its model and where it is; a speaker is left out.
    #[test]
    fn ac_cast_2_an_answer_names_the_tv() {
        let here = Ipv4Addr::new(192, 168, 1, 23);
        let tv = Tv {
            id: "aa11".into(),
            name: "Living room TV".into(),
            model: "Chromecast with Google TV".into(),
            at: SocketAddr::from((here, 8009)),
        };
        let told = answer("Chromecast-aa11", 8009, &SAYS, Some(here));
        assert_eq!(answers(&told, FROM), std::slice::from_ref(&tv));
        // (with no address in it, the one it came from)
        let told = answer("Chromecast-aa11", 8009, &SAYS, None);
        let at = SocketAddr::new(FROM, 8009);
        assert_eq!(answers(&told, FROM), [Tv { at, ..tv }]);
        let speaker = ["id=b", "fn=Kitchen", "md=Nest Mini", "ca=199172"];
        assert_eq!(answers(&answer("b", 8009, &speaker, None), FROM), []);
        let nameless = ["id=c", "md=Chromecast"];
        let told = answers(&answer("c", 8009, &nameless, None), FROM);
        assert_eq!(told[0].name, "Chromecast");
    }

    /// AC-CAST-2: nothing anyone on the network sends breaks it.
    #[test]
    fn ac_cast_2_broken_answers_are_nothing() {
        let whole = answer("tv", 8009, &SAYS, Some(Ipv4Addr::LOCALHOST));
        for cut in 0..whole.len() {
            answers(&whole[..cut], FROM);
            let mut bad = whole.clone();
            for value in [0, 0x3f, 0x7f, 0xc0, 0xff] {
                bad[cut] = value;
                answers(&bad, FROM);
            }
        }
        // (a name that points at itself)
        let mut round = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        round.extend([0xc0, 12, 0, 12, 0, 1]);
        assert_eq!(answers(&round, FROM), []);
        assert_eq!(answers(&question(), FROM), []);
    }
}
