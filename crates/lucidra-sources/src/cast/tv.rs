// SPDX-License-Identifier: GPL-3.0-or-later
//! The line to one TV: it opens the TV's own player there, hands it an address to play and works it. One thread
//! holds the line; [`Tv::ask`] never waits, and what the TV says comes back through `tell`.
//!
//! The line is encrypted but the TV is not checked: Chromecasts have a certificate of their own making, and nothing
//! secret is said on it (what plays, and where on this computer to fetch it for as long as it plays).
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use serde_json::{Value, json};

use super::wire::{self, Message};

/// The player every Chromecast has (Google's own, for anyone).
const PLAYER: &str = "CC1AD845";
const TO_ALL: &str = "receiver-0";
const LINE: &str = "urn:x-cast:com.google.cast.tp.connection";
const BEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const DEVICE: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";

const CONNECT: Duration = Duration::from_secs(5);
/// A read waits this long at most, so an ask goes out as soon.
const SLICE: Duration = Duration::from_millis(50);
const BEAT_EVERY: Duration = Duration::from_secs(5);
/// Silent this long: switched off, or off the network.
const SILENT: Duration = Duration::from_secs(12);
/// The TV's player opens within this, or it never will.
const OPENS: Duration = Duration::from_secs(25);
/// The place is asked for this often.
const LOOK: Duration = Duration::from_secs(1);
/// Rates the TV's player takes.
pub const SPEEDS: (f64, f64) = (0.5, 2.0);

/// What to play.
#[derive(Debug, Clone, PartialEq)]
pub struct Load {
    /// Where the TV fetches it, and its kind ("video/mp4").
    pub url: String,
    pub kind: String,
    pub title: String,
    pub at: f64,
    pub paused: bool,
    /// A subtitle file in WebVTT.
    pub subtitles: Option<String>,
    /// How long it is, when the file itself doesn't say so at once.
    pub length: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Load(Load),
    Play,
    Pause,
    Seek(f64),
    Speed(f64),
    /// The TV's own volume, 0 to 1.
    Volume(f64),
    Mute(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Plays,
    Paused,
    /// Fetching: it starts by itself.
    Waits,
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tell {
    /// Its player is open.
    Ready,
    /// The TV's volume, when it has one that can be set.
    Volume {
        level: f64,
        muted: bool,
        fixed: bool,
    },
    /// What the film last loaded does, where it is and how long it is.
    Now {
        does: Does,
        at: f64,
        length: Option<f64>,
    },
    /// The TV can't play what it was given.
    Refused,
    /// Somebody stopped it on the TV, or opened something else there.
    Taken,
    /// It doesn't answer (any more).
    Gone,
}

/// A TV in use. Dropped, it stops playing there.
pub struct Tv {
    asks: Option<Sender<Ask>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Tv {
    /// Calls the TV. `tell` runs on the line's thread; after `Gone` or `Taken` nothing more comes.
    pub fn open(at: SocketAddr, tell: impl FnMut(Tell) + Send + 'static) -> Tv {
        let (asks, from) = channel();
        let thread = std::thread::Builder::new()
            .name("cast-line".into())
            .spawn(move || run(at, &from, Box::new(tell)))
            .ok();
        Tv {
            asks: Some(asks),
            thread,
        }
    }

    pub fn ask(&self, ask: Ask) {
        if let Some(asks) = &self.asks {
            let _ = asks.send(ask);
        }
    }

    /// Stops it there and waits until that is said, a second at most (the app at exit).
    pub fn close(mut self) {
        self.asks.take();
        let Some(thread) = self.thread.take() else {
            return;
        };
        let end = Instant::now() + Duration::from_secs(1);
        while !thread.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The address of this computer that faces `tv`.
pub fn facing(tv: SocketAddr) -> Option<IpAddr> {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    // (nothing is sent: the system only picks the way)
    probe.connect(tv).ok()?;
    Some(probe.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

/// Any certificate will do (see the module's words).
#[derive(Debug)]
struct Any(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for Any {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

type Secure = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

fn connect(at: SocketAddr) -> std::io::Result<Secure> {
    let socket = TcpStream::connect_timeout(&at, CONNECT)?;
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(CONNECT))?;
    socket.set_write_timeout(Some(CONNECT))?;
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(ring.clone())
        .with_safe_default_protocol_versions()
        .map_err(std::io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Any(ring)))
        .with_no_client_auth();
    let name = ServerName::IpAddress(at.ip().into());
    let line =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(std::io::Error::other)?;
    let mut secure = rustls::StreamOwned::new(line, socket);
    while secure.conn.is_handshaking() {
        secure.conn.complete_io(&mut secure.sock)?;
    }
    secure.sock.set_read_timeout(Some(SLICE))?;
    Ok(secure)
}

/// Why the line ends.
enum End {
    Gone,
    Taken,
    /// We hung up.
    Done,
}

fn run(at: SocketAddr, asks: &Receiver<Ask>, mut tell: Box<dyn FnMut(Tell) + Send>) {
    let end = match connect(at) {
        Ok(secure) => Line::new(secure).stay(asks, &mut *tell),
        Err(_) => End::Gone,
    };
    match end {
        End::Gone => tell(Tell::Gone),
        End::Taken => tell(Tell::Taken),
        End::Done => {}
    }
}

struct Line {
    secure: Secure,
    me: String,
    got: Vec<u8>,
    number: u64,
    /// Our player there: where it is reached, and its session.
    player: Option<(String, String)>,
    /// The number of the last load, and the film's own once the TV took it.
    loading: Option<u64>,
    film: Option<i64>,
    /// Asked before the player was open, or the film in it.
    later: Vec<Ask>,
    speed: f64,
}

impl Line {
    fn new(secure: Secure) -> Line {
        Line {
            secure,
            me: format!("sender-nyra-{}", std::process::id()),
            got: Vec::new(),
            number: 0,
            player: None,
            loading: None,
            film: None,
            later: Vec::new(),
            speed: 1.0,
        }
    }

    fn say(&mut self, to: &str, about: &str, mut what: Value) -> std::io::Result<u64> {
        self.number += 1;
        if about == DEVICE || about == MEDIA {
            what["requestId"] = self.number.into();
        }
        let bytes = wire::write(&Message {
            from: self.me.clone(),
            to: to.into(),
            about: about.into(),
            text: what.to_string(),
        });
        self.secure.write_all(&bytes)?;
        self.secure.flush()?;
        Ok(self.number)
    }

    fn stay(mut self, asks: &Receiver<Ask>, tell: &mut dyn FnMut(Tell)) -> End {
        match self.talk(asks, tell) {
            Ok(End::Done) => {
                if let Some((_, session)) = self.player.clone() {
                    let _ = self.say(
                        TO_ALL,
                        DEVICE,
                        json!({"type": "STOP", "sessionId": session}),
                    );
                }
                let _ = self.say(TO_ALL, LINE, json!({"type": "CLOSE"}));
                self.secure.conn.send_close_notify();
                let _ = self.secure.flush();
                End::Done
            }
            Ok(end) => end,
            Err(_) => End::Gone,
        }
    }

    fn talk(&mut self, asks: &Receiver<Ask>, tell: &mut dyn FnMut(Tell)) -> std::io::Result<End> {
        self.say(TO_ALL, LINE, json!({"type": "CONNECT"}))?;
        self.say(TO_ALL, DEVICE, json!({"type": "GET_STATUS"}))?;
        self.say(TO_ALL, DEVICE, json!({"type": "LAUNCH", "appId": PLAYER}))?;
        let began = Instant::now();
        let (mut heard, mut beat, mut looked) = (began, began, began);
        let mut buf = [0; 16 * 1024];
        loop {
            loop {
                match asks.try_recv() {
                    Ok(ask) => self.ask(ask)?,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(End::Done),
                }
            }
            match self.secure.read(&mut buf) {
                Ok(0) => return Ok(End::Gone),
                Ok(n) => {
                    heard = Instant::now();
                    self.got.extend(&buf[..n]);
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
            while let Some(m) = wire::take(&mut self.got)
                .map_err(|wire::NoTv| std::io::Error::other("this is no Chromecast"))?
            {
                if let Some(end) = self.hear(&m, tell)? {
                    return Ok(end);
                }
            }
            if heard.elapsed() > SILENT || (self.player.is_none() && began.elapsed() > OPENS) {
                return Ok(End::Gone);
            }
            if beat.elapsed() > BEAT_EVERY {
                beat = Instant::now();
                self.say(TO_ALL, BEAT, json!({"type": "PING"}))?;
            }
            if self.film.is_some() && looked.elapsed() > LOOK {
                looked = Instant::now();
                self.media(json!({"type": "GET_STATUS"}))?;
            }
        }
    }

    /// Something for the player there.
    fn media(&mut self, mut what: Value) -> std::io::Result<u64> {
        let Some((to, _)) = self.player.clone() else {
            return Ok(0);
        };
        if let Some(film) = self.film {
            what["mediaSessionId"] = film.into();
        }
        self.say(&to, MEDIA, what)
    }

    fn ask(&mut self, ask: Ask) -> std::io::Result<()> {
        let early = match ask {
            Ask::Load(_) => self.player.is_none(),
            Ask::Play | Ask::Pause | Ask::Seek(_) | Ask::Speed(_) => self.film.is_none(),
            Ask::Volume(_) | Ask::Mute(_) => false,
        };
        if early {
            // (a new film forgets what was asked of the one before)
            if matches!(ask, Ask::Load(_)) {
                self.later.clear();
            }
            self.later.push(ask);
            return Ok(());
        }
        match ask {
            Ask::Load(load) => {
                self.film = None;
                self.later.clear();
                self.loading = Some(self.media(told(&load))?);
            }
            Ask::Play => {
                self.media(json!({"type": "PLAY"}))?;
            }
            Ask::Pause => {
                self.media(json!({"type": "PAUSE"}))?;
            }
            Ask::Seek(at) => {
                self.media(json!({"type": "SEEK", "currentTime": at.max(0.0)}))?;
            }
            Ask::Speed(speed) => {
                self.speed = speed.clamp(SPEEDS.0, SPEEDS.1);
                self.media(json!({"type": "SET_PLAYBACK_RATE", "playbackRate": self.speed}))?;
            }
            Ask::Volume(level) => {
                let volume = json!({"level": level.clamp(0.0, 1.0)});
                self.say(
                    TO_ALL,
                    DEVICE,
                    json!({"type": "SET_VOLUME", "volume": volume}),
                )?;
            }
            Ask::Mute(muted) => {
                let volume = json!({"muted": muted});
                self.say(
                    TO_ALL,
                    DEVICE,
                    json!({"type": "SET_VOLUME", "volume": volume}),
                )?;
            }
        }
        Ok(())
    }

    fn asked_earlier(&mut self) -> std::io::Result<()> {
        for ask in std::mem::take(&mut self.later) {
            self.ask(ask)?;
        }
        Ok(())
    }

    fn hear(&mut self, m: &Message, tell: &mut dyn FnMut(Tell)) -> std::io::Result<Option<End>> {
        let Ok(says) = serde_json::from_str::<Value>(&m.text) else {
            return Ok(None);
        };
        let kind = says["type"].as_str().unwrap_or_default();
        match (m.about.as_str(), kind) {
            (BEAT, "PING") => {
                self.say(&m.from, BEAT, json!({"type": "PONG"}))?;
            }
            // (its player shut, or the TV hung up)
            (LINE, "CLOSE") => {
                let ours = self.player.as_ref().is_some_and(|(at, _)| *at == m.from);
                if ours || m.from == TO_ALL {
                    return Ok(Some(End::Taken));
                }
            }
            (DEVICE, "RECEIVER_STATUS") => return self.device(&says["status"], tell),
            (DEVICE, "LAUNCH_ERROR") => return Ok(Some(End::Gone)),
            (MEDIA, "MEDIA_STATUS") => self.status(&says, tell)?,
            (MEDIA, "LOAD_FAILED" | "INVALID_REQUEST" | "LOAD_CANCELLED") => {
                let ours = self.loading.is_some() && says["requestId"].as_u64() == self.loading;
                if ours && kind != "LOAD_CANCELLED" {
                    self.loading = None;
                    self.film = None;
                    tell(Tell::Refused);
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn device(
        &mut self,
        status: &Value,
        tell: &mut dyn FnMut(Tell),
    ) -> std::io::Result<Option<End>> {
        let volume = &status["volume"];
        if let Some(level) = volume["level"].as_f64() {
            tell(Tell::Volume {
                level: level.clamp(0.0, 1.0),
                muted: volume["muted"].as_bool().unwrap_or(false),
                fixed: volume["controlType"].as_str() == Some("fixed"),
            });
        }
        let none = Vec::new();
        let apps = status["applications"].as_array().unwrap_or(&none);
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let ours = (apps.iter())
            .filter(|a| a["appId"].as_str() == Some(PLAYER))
            .map(|a| (text(&a["transportId"]), text(&a["sessionId"])))
            .find(|(to, session)| !to.is_empty() && !session.is_empty());
        match (&self.player, ours) {
            (None, Some(new)) => {
                self.say(&new.0, LINE, json!({"type": "CONNECT"}))?;
                self.player = Some(new);
                tell(Tell::Ready);
                self.asked_earlier()?;
            }
            // (the launch we asked for can take the place of one that was open)
            (Some(was), Some(new)) if *was != new && self.film.is_none() => {
                self.say(&new.0, LINE, json!({"type": "CONNECT"}))?;
                self.player = Some(new);
            }
            (Some(was), now) if now.as_ref() != Some(was) => return Ok(Some(End::Taken)),
            _ => {}
        }
        Ok(None)
    }

    fn status(&mut self, says: &Value, tell: &mut dyn FnMut(Tell)) -> std::io::Result<()> {
        let none = Vec::new();
        let answers = says["requestId"].as_u64().unwrap_or(0);
        for s in says["status"].as_array().unwrap_or(&none) {
            let Some(film) = s["mediaSessionId"].as_i64() else {
                continue;
            };
            let fresh = self.film.is_none() && self.loading == Some(answers);
            if fresh {
                self.film = Some(film);
                self.loading = None;
                if self.speed != 1.0 {
                    self.ask(Ask::Speed(self.speed))?;
                }
                self.asked_earlier()?;
            } else if self.film != Some(film) {
                // (the film before it, saying goodbye)
                continue;
            }
            let does = match (s["playerState"].as_str(), s["idleReason"].as_str()) {
                (Some("PLAYING"), _) => Does::Plays,
                (Some("PAUSED"), _) => Does::Paused,
                (Some("BUFFERING" | "LOADING"), _) => Does::Waits,
                (Some("IDLE"), Some("FINISHED")) => {
                    self.film = None;
                    Does::Ended
                }
                (Some("IDLE"), Some("ERROR")) => {
                    self.film = None;
                    tell(Tell::Refused);
                    continue;
                }
                // (stopped there: with the TV's remote, or from a phone)
                (Some("IDLE"), Some("CANCELLED")) => {
                    self.film = None;
                    tell(Tell::Taken);
                    continue;
                }
                _ => continue,
            };
            tell(Tell::Now {
                does,
                at: s["currentTime"].as_f64().unwrap_or(0.0).max(0.0),
                length: s["media"]["duration"].as_f64().filter(|l| *l > 0.0),
            });
        }
        Ok(())
    }
}

fn told(load: &Load) -> Value {
    let mut media = json!({
        "contentId": load.url,
        "contentUrl": load.url,
        "contentType": load.kind,
        "streamType": "BUFFERED",
        "metadata": {"metadataType": 0, "title": load.title},
    });
    if load.kind == super::serve::HLS {
        media["hlsSegmentFormat"] = "ts".into();
        media["hlsVideoSegmentFormat"] = "mpeg2_ts".into();
    }
    if let Some(length) = load.length {
        media["duration"] = length.into();
    }
    let mut ask = json!({
        "type": "LOAD",
        "autoplay": !load.paused,
        "currentTime": load.at,
    });
    if let Some(url) = &load.subtitles {
        media["tracks"] = json!([{
            "trackId": 1,
            "type": "TEXT",
            "subtype": "SUBTITLES",
            "trackContentId": url,
            "trackContentType": "text/vtt",
            "name": "Nyra",
            "language": "en",
        }]);
        // (as Nyra draws them: white with a dark edge, no box)
        media["textTrackStyle"] = json!({
            "foregroundColor": "#FFFFFFFF",
            "backgroundColor": "#00000000",
            "edgeType": "OUTLINE",
            "edgeColor": "#000000FF",
        });
        ask["activeTrackIds"] = json!([1]);
    }
    ask["media"] = media;
    ask
}

#[cfg(test)]
#[path = "tv_tests.rs"]
mod tests;
