// SPDX-License-Identifier: GPL-3.0-or-later
//! Looks for TVs for as long as the [`Search`] is kept: a question on every network the computer is on, again every
//! few seconds, and the list so far whenever it changes.
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Tv, dns};

const EVERYONE: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    Ipv4Addr::new(224, 0, 0, 251),
    5353,
));
const AGAIN: Duration = Duration::from_secs(2);
/// A TV that was silent this long is gone (a few questions can be lost on a wireless network).
const FORGET: Duration = Duration::from_secs(9);
const SLICE: Duration = Duration::from_millis(50);
/// This many questions with no answer: the empty list is told too.
const NOBODY: u32 = 3;

/// Stops when it is dropped.
pub struct Search(Arc<AtomicBool>);

impl Drop for Search {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// `tell` gets the list, by name, each time it changes, and the empty one when nobody has answered for a while
/// (from a thread of its own).
pub fn search(tell: impl FnMut(Vec<Tv>) + Send + 'static) -> Search {
    search_at(EVERYONE, AGAIN, FORGET, tell)
}

/// The same, asking at one place (the tests' fake TV).
pub fn search_at(
    to: SocketAddr,
    again: Duration,
    forget: Duration,
    mut tell: impl FnMut(Vec<Tv>) + Send + 'static,
) -> Search {
    let over = Arc::new(AtomicBool::new(false));
    let stop = over.clone();
    let _ = std::thread::Builder::new()
        .name("cast-find".into())
        .spawn(move || look(to, again, forget, &stop, &mut tell));
    Search(over)
}

fn sockets(to: SocketAddr) -> Vec<UdpSocket> {
    let mut from = vec![Ipv4Addr::UNSPECIFIED];
    if to == EVERYONE {
        from.extend(super::addresses());
    }
    (from.into_iter())
        .filter_map(|a| {
            let s = UdpSocket::bind((a, 0)).ok()?;
            s.set_nonblocking(true).ok()?;
            let _ = s.set_multicast_ttl_v4(1);
            Some(s)
        })
        .collect()
}

fn look(
    to: SocketAddr,
    again: Duration,
    forget: Duration,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(Vec<Tv>),
) {
    let question = dns::question();
    let mut seen: Vec<(Tv, Instant)> = Vec::new();
    let mut told: Option<Vec<Tv>> = None;
    let mut rounds = 0;
    let mut packet = [0; 9000];
    while !stop.load(Ordering::Relaxed) {
        // (made anew each round: the computer may have joined another network meanwhile)
        let sockets = sockets(to);
        for s in &sockets {
            let _ = s.send_to(&question, to);
        }
        let round = Instant::now();
        while round.elapsed() < again && !stop.load(Ordering::Relaxed) {
            for s in &sockets {
                while let Ok((n, from)) = s.recv_from(&mut packet) {
                    for tv in dns::answers(&packet[..n], from.ip()) {
                        seen.retain(|(t, _)| t.id != tv.id);
                        seen.push((tv, Instant::now()));
                    }
                }
            }
            seen.retain(|(_, at)| at.elapsed() < forget);
            let mut now: Vec<Tv> = seen.iter().map(|(t, _)| t.clone()).collect();
            now.sort_by_key(|t| (t.name.to_lowercase(), t.id.clone()));
            let news = match &told {
                Some(told) => now != *told,
                None => !now.is_empty(),
            };
            if news {
                told = Some(now.clone());
                tell(now);
            }
            std::thread::sleep(SLICE);
        }
        rounds += 1;
        if rounds == NOBODY && told.is_none() {
            told = Some(Vec::new());
            tell(Vec::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// AC-CAST-2: a network with no TV is said to have none, once, and a TV that answers later still shows.
    #[test]
    fn ac_cast_2_no_tv() {
        let tv = UdpSocket::bind("127.0.0.1:0").unwrap();
        tv.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let (send, lists) = mpsc::channel();
        let quick = Duration::from_millis(60);
        let _search = search_at(tv.local_addr().unwrap(), quick, quick * 9, move |l| {
            let _ = send.send(l);
        });
        let wait = Duration::from_secs(5);
        assert_eq!(lists.recv_timeout(wait).unwrap(), []);
        assert!(lists.recv_timeout(quick * 5).is_err(), "said twice");
        let says = ["id=1", "fn=Bedroom", "md=Chromecast"];
        let answer = dns::answer("x", 8009, &says, None);
        // (the questions that waited here meanwhile come from doors that are shut by now)
        let found = (0..100).find_map(|_| {
            let (_, from) = tv.recv_from(&mut [0; 512]).unwrap();
            let _ = tv.send_to(&answer, from);
            lists.recv_timeout(quick / 4).ok()
        });
        assert_eq!(found.unwrap().len(), 1);
    }

    /// AC-CAST-2: a TV shows once it answers, goes when it stops, and nobody is asked after the search is over.
    #[test]
    fn ac_cast_2_tvs_come_and_go() {
        let tv = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = tv.local_addr().unwrap();
        let (send, lists) = mpsc::channel();
        let quick = Duration::from_millis(100);
        let search = search_at(at, quick, quick * 4, move |l| {
            let _ = send.send(l);
        });
        let mut buf = [0; 512];
        tv.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let says = ["id=1", "fn=Bedroom", "md=Chromecast"];
        let answer = dns::answer("x", 8009, &says, None);
        // (a slow machine may answer a door that is shut by now: it answers the next question too)
        let list = (0..100).find_map(|_| {
            let (n, from) = tv.recv_from(&mut buf).unwrap();
            assert_eq!(buf[..n], dns::question());
            let _ = tv.send_to(&answer, from);
            let list = lists.recv_timeout(quick / 2).ok()?;
            (!list.is_empty()).then_some(list)
        });
        let list = list.unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(list[0].name, "Bedroom");
        assert_eq!(list[0].at, "127.0.0.1:8009".parse().unwrap());
        // (it does not answer again)
        assert_eq!(lists.recv_timeout(wait).unwrap(), []);
        drop(search);
        std::thread::sleep(quick * 3);
        tv.set_nonblocking(true).unwrap();
        while tv.recv_from(&mut buf).is_ok() {}
        std::thread::sleep(quick * 3);
        assert!(tv.recv_from(&mut buf).is_err(), "still asking");
    }
}
