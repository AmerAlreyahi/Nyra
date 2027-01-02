// SPDX-License-Identifier: GPL-3.0-or-later
//! A TV for tests: it speaks the protocol, really fetches what it is told to play, and its clock runs.
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::wire::{self, Message};

/// (self-signed, made for the tests and nothing else)
const CERT: &[u8] = include_bytes!("../../tests/own/one.crt.der");
const KEY: &[u8] = include_bytes!("../../tests/own/one.key.der");

/// What the test makes it do, and what it saw.
#[derive(Debug, Default)]
pub struct State {
    /// The kinds of message it got, in order, without the small talk.
    pub asked: Vec<Value>,
    /// The kinds it can't play ("video/x-matroska").
    pub refuses: Vec<String>,
    /// How long what it plays is.
    pub length: f64,
    /// The bytes of each thing it fetched, by its kind.
    pub fetched: Vec<(String, Vec<u8>)>,
    pub volume: f64,
    /// Hang up without a word.
    pub vanish: bool,
    /// Somebody opens another app on it.
    pub other: bool,
    /// Somebody presses pause (`true`) or play on its remote.
    pub remote: Option<bool>,
    /// Somebody seeks with its remote.
    pub jump: Option<f64>,
}

pub struct Tv {
    pub at: SocketAddr,
    pub state: Arc<Mutex<State>>,
}

impl Default for Tv {
    fn default() -> Tv {
        Tv::new()
    }
}

impl Tv {
    pub fn new() -> Tv {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap();
        let state = Arc::new(Mutex::new(State {
            length: 60.0,
            volume: 0.4,
            ..State::default()
        }));
        let inner = state.clone();
        std::thread::spawn(move || {
            for line in door.incoming().flatten() {
                let state = inner.clone();
                std::thread::spawn(move || {
                    let _ = serve(line, &state);
                });
            }
        });
        Tv { at, state }
    }

    /// The kinds of message it got so far.
    pub fn asked(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        (state.asked.iter())
            .map(|a| a["type"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    /// The last message of a kind.
    pub fn last(&self, kind: &str) -> Option<Value> {
        let state = self.state.lock().unwrap();
        (state.asked.iter().rev())
            .find(|a| a["type"] == kind)
            .cloned()
    }
}

/// What it plays.
struct Film {
    id: i64,
    url: String,
    hls: bool,
    since: Instant,
    from: f64,
    rate: f64,
    paused: bool,
    piece: Option<u32>,
}

impl Film {
    fn at(&self) -> f64 {
        match self.paused {
            true => self.from,
            false => self.from + self.since.elapsed().as_secs_f64() * self.rate,
        }
    }

    fn set(&mut self, at: f64) {
        (self.from, self.since) = (at, Instant::now());
    }
}

/// A plain GET; the kind it came with and the bytes (at most `most`).
pub fn get(url: &str, range: Option<&str>) -> Option<(u16, String, Vec<u8>)> {
    let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
    let mut line = TcpStream::connect(host).ok()?;
    line.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
    let range = range.map_or(String::new(), |r| format!("Range: {r}\r\n"));
    write!(
        line,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{range}\r\n"
    )
    .ok()?;
    let mut all = Vec::new();
    line.read_to_end(&mut all).ok()?;
    let cut = all.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&all[..cut]).into_owned();
    let status = head.split(' ').nth(1)?.parse().ok()?;
    let kind = (head.lines())
        .find_map(|l| l.strip_prefix("Content-Type: "))
        .unwrap_or_default();
    Some((status, kind.to_string(), all[cut + 4..].to_vec()))
}

const SESSION: &str = "session-1";
const HERE: &str = "transport-1";

fn serve(socket: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    use rustls::pki_types::PrivatePkcs8KeyDer;
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![CERT.into()], PrivatePkcs8KeyDer::from(KEY).into())
        .unwrap();
    socket.set_read_timeout(Some(Duration::from_millis(20)))?;
    let conn = rustls::ServerConnection::new(Arc::new(config)).unwrap();
    let mut line = rustls::StreamOwned::new(conn, socket);
    let (mut got, mut buf) = (Vec::new(), [0; 8192]);
    let (mut open, mut film, mut films) = (false, None::<Film>, 0);
    let say = |line: &mut rustls::StreamOwned<_, TcpStream>,
               from: &str,
               to: &str,
               about: &str,
               what: Value| {
        let bytes = wire::write(&Message {
            from: from.into(),
            to: to.into(),
            about: about.into(),
            text: what.to_string(),
        });
        line.write_all(&bytes)?;
        line.flush()
    };
    const DEVICE: &str = "urn:x-cast:com.google.cast.receiver";
    const MEDIA: &str = "urn:x-cast:com.google.cast.media";
    loop {
        match line.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => got.extend(&buf[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        let device = |open: bool, other: bool, id: u64| {
            let volume = state.lock().unwrap().volume;
            let app = |id: &str| json!([{"appId": id, "transportId": HERE, "sessionId": SESSION}]);
            let apps = match (other, open) {
                (true, _) => app("233637DE"),
                (_, true) => app("CC1AD845"),
                _ => json!([]),
            };
            json!({
                "type": "RECEIVER_STATUS", "requestId": id,
                "status": {"applications": apps, "volume": {
                    "level": volume, "muted": false, "controlType": "attenuation"}},
            })
        };
        let length = state.lock().unwrap().length;
        let now = |film: &Film, id: u64, idle: Option<&str>| {
            let does = match (idle, film.paused) {
                (Some(_), _) => "IDLE",
                (_, true) => "PAUSED",
                _ => "PLAYING",
            };
            json!({"type": "MEDIA_STATUS", "requestId": id, "status": [{
                "mediaSessionId": film.id, "playerState": does, "idleReason": idle,
                "currentTime": film.at().min(length), "playbackRate": film.rate,
                "media": {"duration": length},
            }]})
        };
        // what the test, as somebody at the TV, does
        let (vanish, other, remote, jump) = {
            let mut s = state.lock().unwrap();
            (s.vanish, s.other, s.remote.take(), s.jump.take())
        };
        if vanish {
            return Ok(());
        }
        if other && open {
            (open, film) = (false, None);
            say(&mut line, "receiver-0", "*", DEVICE, device(false, true, 0))?;
        }
        if let Some(f) = &mut film {
            if let Some(paused) = remote {
                f.set(f.at());
                f.paused = paused;
                say(&mut line, HERE, "*", MEDIA, now(f, 0, None))?;
            }
            if let Some(at) = jump {
                f.set(at);
                say(&mut line, HERE, "*", MEDIA, now(f, 0, None))?;
            }
            // it fetches the piece it is at, and the next
            if f.hls {
                let piece = (f.at() / 4.0) as u32 + 1;
                if f.piece != Some(piece) && f.at() + 4.0 < length {
                    f.piece = Some(piece);
                    let url = f.url.rsplit_once('/').unwrap().0;
                    if let Some((_, kind, bytes)) = get(&format!("{url}/s{piece}.ts"), None) {
                        state.lock().unwrap().fetched.push((kind, bytes));
                    }
                }
            }
            if f.at() >= length {
                say(&mut line, HERE, "*", MEDIA, now(f, 0, Some("FINISHED")))?;
                film = None;
            }
        }
        while let Ok(Some(m)) = wire::take(&mut got) {
            let says: Value = serde_json::from_str(&m.text).unwrap();
            let id = says["requestId"].as_u64().unwrap_or(0);
            let kind = says["type"].as_str().unwrap().to_string();
            if !matches!(kind.as_str(), "PING" | "PONG" | "CONNECT" | "GET_STATUS") {
                state.lock().unwrap().asked.push(says.clone());
            }
            let me = m.from.as_str();
            match (m.to.as_str(), kind.as_str()) {
                (_, "PING") => say(&mut line, &m.to, me, &m.about, json!({"type": "PONG"}))?,
                ("receiver-0", "LAUNCH" | "GET_STATUS") => {
                    open |= kind == "LAUNCH";
                    say(
                        &mut line,
                        "receiver-0",
                        "*",
                        DEVICE,
                        device(open, false, id),
                    )?;
                }
                ("receiver-0", "STOP") => {
                    (open, film) = (false, None);
                    say(
                        &mut line,
                        "receiver-0",
                        "*",
                        DEVICE,
                        device(open, false, id),
                    )?;
                }
                ("receiver-0", "SET_VOLUME") => {
                    if let Some(level) = says["volume"]["level"].as_f64() {
                        state.lock().unwrap().volume = level;
                    }
                    say(
                        &mut line,
                        "receiver-0",
                        "*",
                        DEVICE,
                        device(open, false, id),
                    )?;
                }
                (HERE, "LOAD") => {
                    let media = &says["media"];
                    let url = media["contentUrl"].as_str().unwrap().to_string();
                    let refuses = state.lock().unwrap().refuses.clone();
                    // (the start of a large file, the whole of a list)
                    let first = get(&url, Some("bytes=0-65535"));
                    let fine = first.filter(|(status, kind, _)| {
                        *status < 300 && media["contentType"] == **kind && !refuses.contains(kind)
                    });
                    let Some((_, came, bytes)) = fine else {
                        let no = json!({"type": "LOAD_FAILED", "requestId": id});
                        say(&mut line, HERE, me, MEDIA, no)?;
                        continue;
                    };
                    state.lock().unwrap().fetched.push((came, bytes));
                    if let Some(words) = media["tracks"][0]["trackContentId"].as_str()
                        && let Some((_, kind, bytes)) = get(words, None)
                    {
                        state.lock().unwrap().fetched.push((kind, bytes));
                    }
                    if let Some(was) = film.take() {
                        say(
                            &mut line,
                            HERE,
                            "*",
                            MEDIA,
                            now(&was, 0, Some("INTERRUPTED")),
                        )?;
                    }
                    films += 1;
                    let new = Film {
                        id: films,
                        hls: media["contentType"] == super::serve::HLS,
                        url,
                        since: Instant::now(),
                        from: says["currentTime"].as_f64().unwrap_or(0.0),
                        rate: 1.0,
                        paused: says["autoplay"] == false,
                        piece: None,
                    };
                    say(&mut line, HERE, "*", MEDIA, now(&new, id, None))?;
                    film = Some(new);
                }
                (HERE, _) => {
                    let Some(f) = film.as_mut() else { continue };
                    if kind != "GET_STATUS" && says["mediaSessionId"] != f.id {
                        let no = json!({"type": "INVALID_REQUEST", "requestId": id});
                        say(&mut line, HERE, me, MEDIA, no)?;
                        continue;
                    }
                    let at = f.at();
                    match kind.as_str() {
                        "PLAY" | "PAUSE" => {
                            f.set(at);
                            f.paused = kind == "PAUSE";
                        }
                        "SEEK" => f.set(says["currentTime"].as_f64().unwrap()),
                        "SET_PLAYBACK_RATE" => {
                            f.set(at);
                            f.rate = says["playbackRate"].as_f64().unwrap();
                        }
                        _ => {}
                    }
                    say(&mut line, HERE, "*", MEDIA, now(f, id, None))?;
                }
                _ => {}
            }
        }
    }
}
