// SPDX-License-Identifier: GPL-3.0-or-later
//! Native event-driven Linux MPRIS 2 backend over `zbus` (`docs/specs/media-keys.md`, AC-MK-1..6).
//!
//! Serves `org.mpris.MediaPlayer2` and `org.mpris.MediaPlayer2.Player` on `/org/mpris/MediaPlayer2`
//! using `zbus::blocking::Connection`. Incoming D-Bus method calls invoke `on_event` directly;
//! outgoing metadata/playback updates emit `PropertiesChanged` only when state changes. Zero timer
//! polling: while paused, `zbus`'s `async-io` reactor sleeps in `epoll_wait` (0 wake-ups/s).

use std::collections::HashMap;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Event, Metadata, Playback};

const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const BASE_NAME: &str = "org.mpris.MediaPlayer2.lucidra";
/// Maximum byte length of each metadata string sent over D-Bus (cut on a UTF-8 char boundary).
const MAX_FIELD_BYTES: usize = 1024;

#[derive(Default)]
struct Shared {
    status: &'static str,
    position_us: i64,
    track_id: String,
    meta: HashMap<String, OwnedValue>,
}

struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}
    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Lucidra"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "lucidra"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct PlayerIface {
    shared: Arc<Mutex<Shared>>,
    on_event: Arc<dyn Fn(Event) + Send + Sync>,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerIface {
    fn play(&self) {
        (self.on_event)(Event::Play);
    }

    fn pause(&self) {
        (self.on_event)(Event::Pause);
    }

    fn play_pause(&self) {
        (self.on_event)(Event::Toggle);
    }

    fn stop(&self) {
        (self.on_event)(Event::Stop);
    }

    fn next(&self) {
        (self.on_event)(Event::Next);
    }

    fn previous(&self) {
        (self.on_event)(Event::Previous);
    }

    fn seek(&self, offset_us: i64) {
        (self.on_event)(Event::SeekBy(offset_us as f64 / 1_000_000.0));
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position_us: i64) {
        let current = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .track_id
            .clone();
        if track_id.as_str() != current {
            return;
        }
        (self.on_event)(Event::SeekTo((position_us.max(0) as f64) / 1_000_000.0));
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .to_string()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .meta
            .clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .position_us
    }

    #[zbus(signal)]
    async fn seeked(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        position: i64,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Track identity fields that distinguish one track from another (cover arrival alone does not
/// mint a new `mpris:trackid`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackIdentity {
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<std::time::Duration>,
}

impl From<&Metadata> for TrackIdentity {
    fn from(m: &Metadata) -> Self {
        Self {
            title: m.title.clone(),
            artist: m.artist.clone(),
            album: m.album.clone(),
            duration: m.duration,
        }
    }
}

/// Live MPRIS 2 session on the user's D-Bus session bus. Dropping it releases the bus name.
pub(super) struct Session {
    conn: Connection,
    shared: Arc<Mutex<Shared>>,
    bus_name: String,
    last_pos: Option<(i64, Instant, bool)>,
    track_seq: u64,
    last_track: Option<TrackIdentity>,
}

/// Percent-decodes a D-Bus address parameter value (`%XX`).
fn percent_decode(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Connects directly to the user's D-Bus session bus with `std::os::unix::net::UnixStream` so
/// `zbus` never spawns a `blocking` crate thread-pool worker (which wakes 2x/s forever).
pub(super) fn connect_session_stream() -> Result<UnixStream, String> {
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        && !addr.is_empty()
    {
        let mut last_err = String::from("no unix: address in DBUS_SESSION_BUS_ADDRESS");
        for part in addr.split(';') {
            let Some(rest) = part.strip_prefix("unix:") else {
                continue;
            };
            for kv in rest.split(',') {
                if let Some(raw) = kv.strip_prefix("path=") {
                    let decoded = percent_decode(raw);
                    let path = String::from_utf8(decoded)
                        .map_err(|_| "non-UTF-8 D-Bus socket path".to_string())?;
                    match UnixStream::connect(&path) {
                        Ok(s) => return Ok(s),
                        Err(e) => last_err = format!("connect {path}: {e}"),
                    }
                } else if let Some(raw) = kv.strip_prefix("abstract=") {
                    let decoded = percent_decode(raw);
                    match SocketAddr::from_abstract_name(&decoded)
                        .and_then(|sa| UnixStream::connect_addr(&sa))
                    {
                        Ok(s) => return Ok(s),
                        Err(e) => last_err = format!("connect abstract D-Bus socket: {e}"),
                    }
                }
            }
        }
        return Err(last_err);
    }
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| "no DBUS_SESSION_BUS_ADDRESS or XDG_RUNTIME_DIR".to_string())?;
    let path = PathBuf::from(runtime_dir).join("bus");
    UnixStream::connect(&path).map_err(|e| format!("connect {}: {e}", path.display()))
}

impl Session {
    pub(super) fn connect(on_event: Arc<dyn Fn(Event) + Send + Sync>) -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(Shared {
            status: "Stopped",
            position_us: 0,
            track_id: String::new(),
            meta: HashMap::new(),
        }));
        let make = |name: &str| -> Result<Connection, String> {
            let stream = connect_session_stream()?;
            Builder::async_io_unix_stream(stream)
                .allow_name_replacements(false)
                .replace_existing_names(false)
                .name(name)
                .map_err(|e| format!("D-Bus name failed: {e}"))?
                .serve_at(OBJECT_PATH, Root)
                .map_err(|e| format!("D-Bus serve Root failed: {e}"))?
                .serve_at(
                    OBJECT_PATH,
                    PlayerIface {
                        shared: shared.clone(),
                        on_event: on_event.clone(),
                    },
                )
                .map_err(|e| format!("D-Bus serve Player failed: {e}"))?
                .build()
                .map_err(|e| format!("D-Bus build failed: {e}"))
        };
        let (conn, bus_name) = match make(BASE_NAME) {
            Ok(c) => (c, BASE_NAME.to_string()),
            Err(first_err) => {
                // Only fall back to an instance name if the bus itself is reachable.
                if connect_session_stream().is_err() {
                    return Err(first_err);
                }
                static INSTANCE_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let seq = INSTANCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let unique = match seq {
                    0 => format!("{BASE_NAME}.instance{}", std::process::id()),
                    n => format!("{BASE_NAME}.instance{}_{n}", std::process::id()),
                };
                let c = make(&unique)?;
                (c, unique)
            }
        };
        Ok(Self {
            conn,
            shared,
            bus_name,
            last_pos: None,
            track_seq: 0,
            last_track: None,
        })
    }

    pub(super) fn bus_name(&self) -> &str {
        &self.bus_name
    }

    pub(super) fn update(
        &mut self,
        meta: &Metadata,
        cover_url: Option<&str>,
        playback: Playback,
    ) -> Result<(), String> {
        let status = match playback {
            Playback::Playing(_) => "Playing",
            Playback::Paused(_) => "Paused",
            Playback::Stopped => "Stopped",
        };
        let position_us = playback
            .position()
            .map_or(0, |d| d.as_micros().min(i64::MAX as u128) as i64);
        let identity = TrackIdentity::from(meta);
        if self.last_track.as_ref() != Some(&identity) || self.track_seq == 0 {
            self.track_seq = self.track_seq.saturating_add(1);
            self.last_track = Some(identity);
        }
        let track_id = format!("/org/lucidra/track/{}", self.track_seq);
        let map = build_metadata_map(meta, cover_url, &track_id);
        let (status_changed, meta_changed) = {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let sc = s.status != status;
            let mc = s.meta != map;
            s.status = status;
            s.position_us = position_us;
            s.track_id = track_id;
            s.meta = map;
            (sc, mc)
        };
        let now = Instant::now();
        let seeked = match (meta_changed, self.last_pos) {
            (false, Some((prev_us, prev_at, was_playing))) => {
                if was_playing && playback.is_playing() {
                    let elapsed_us = now.saturating_duration_since(prev_at).as_micros() as i64;
                    let expected = prev_us.saturating_add(elapsed_us);
                    position_us < prev_us.saturating_sub(50_000)
                        || position_us.abs_diff(expected) > 1_500_000
                } else {
                    position_us.abs_diff(prev_us) > 50_000
                }
            }
            _ => false,
        };
        self.last_pos = Some((position_us, now, playback.is_playing()));

        let iface = self
            .conn
            .object_server()
            .interface::<_, PlayerIface>(OBJECT_PATH)
            .map_err(|e| format!("MPRIS interface lookup failed: {e}"))?;
        let emitter = iface.signal_emitter();
        let guard = iface.get();
        if status_changed {
            zbus::block_on(guard.playback_status_changed(emitter))
                .map_err(|e| format!("MPRIS PlaybackStatus emit failed: {e}"))?;
        }
        if meta_changed {
            zbus::block_on(guard.metadata_changed(emitter))
                .map_err(|e| format!("MPRIS Metadata emit failed: {e}"))?;
        }
        if seeked {
            zbus::block_on(PlayerIface::seeked(emitter, position_us))
                .map_err(|e| format!("MPRIS Seeked emit failed: {e}"))?;
        }
        Ok(())
    }
}

/// Replaces NUL and control characters with spaces and caps the UTF-8 byte length to
/// `MAX_FIELD_BYTES` on a character boundary so D-Bus never rejects or drops the connection.
fn sanitize_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_FIELD_BYTES));
    for ch in raw.chars() {
        let mapped = if ch.is_control() { ' ' } else { ch };
        if out.len() + mapped.len_utf8() > MAX_FIELD_BYTES {
            break;
        }
        out.push(mapped);
    }
    out
}

fn build_metadata_map(
    meta: &Metadata,
    cover_url: Option<&str>,
    track_id: &str,
) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    if let Ok(path) = OwnedObjectPath::try_from(track_id)
        && let Ok(v) = OwnedValue::try_from(Value::from(path))
    {
        map.insert("mpris:trackid".to_string(), v);
    }
    let title = sanitize_field(&meta.title);
    if let Ok(v) = OwnedValue::try_from(Value::from(title.as_str())) {
        map.insert("xesam:title".to_string(), v);
    }
    if let Some(artist) = &meta.artist {
        let clean = sanitize_field(artist);
        let artists: Vec<&str> = vec![clean.as_str()];
        if let Ok(v) = OwnedValue::try_from(Value::from(artists)) {
            map.insert("xesam:artist".to_string(), v);
        }
    }
    if let Some(album) = &meta.album {
        let clean = sanitize_field(album);
        if let Ok(v) = OwnedValue::try_from(Value::from(clean.as_str())) {
            map.insert("xesam:album".to_string(), v);
        }
    }
    if let Some(dur) = meta.duration {
        let us = dur.as_micros().min(i64::MAX as u128) as i64;
        map.insert("mpris:length".to_string(), OwnedValue::from(us));
    }
    if let Some(url) = cover_url {
        let clean = sanitize_field(url);
        if let Ok(v) = OwnedValue::try_from(Value::from(clean.as_str())) {
            map.insert("mpris:artUrl".to_string(), v);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn require_dbus() -> bool {
        std::env::var_os("LUCIDRA_REQUIRE_DBUS").is_some_and(|v| v == "1")
    }

    #[test]
    fn review2_mk_2_nul_and_long_metadata_stay_registered_and_readable() {
        let mut session = match Session::connect(Arc::new(|_| {})) {
            Ok(s) => s,
            Err(why) => {
                if require_dbus() {
                    panic!("LUCIDRA_REQUIRE_DBUS=1 but connect failed: {why}");
                }
                eprintln!("SKIP (no D-Bus): {why}");
                return;
            }
        };
        let huge = "é".repeat(2000);
        session
            .update(
                &Metadata {
                    title: "Bad\0Title\nLine".into(),
                    artist: Some("Art\0ist\x07".into()),
                    album: Some(huge),
                    duration: Some(Duration::from_secs(60)),
                    cover_key: None,
                },
                None,
                Playback::Playing(Duration::from_secs(1)),
            )
            .expect("sanitized metadata update must succeed");

        // Verify the connection is still alive and Metadata is readable over the real bus.
        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy: zbus::blocking::Proxy<'_> = zbus::blocking::proxy::Builder::new(&client)
            .destination(name.as_str())
            .expect("dest")
            .path(OBJECT_PATH)
            .expect("path")
            .interface("org.mpris.MediaPlayer2.Player")
            .expect("iface")
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .expect("proxy");
        let meta: HashMap<String, OwnedValue> = proxy
            .get_property("Metadata")
            .expect("Metadata property must remain readable after NUL input");
        let title: String = meta
            .get("xesam:title")
            .and_then(|v| String::try_from(v.clone()).ok())
            .expect("xesam:title");
        assert!(!title.contains('\0') && !title.contains('\n'));
        let album: String = meta
            .get("xesam:album")
            .and_then(|v| String::try_from(v.clone()).ok())
            .expect("xesam:album");
        assert!(
            album.len() <= 1024,
            "album must be capped to <= 1024 bytes, got {}",
            album.len()
        );
    }

    #[test]
    fn review2_mk_3_two_sessions_get_distinct_bus_names_both_alive() {
        let s1 = match Session::connect(Arc::new(|_| {})) {
            Ok(s) => s,
            Err(why) => {
                if require_dbus() {
                    panic!("LUCIDRA_REQUIRE_DBUS=1 but s1 connect failed: {why}");
                }
                eprintln!("SKIP (no D-Bus): {why}");
                return;
            }
        };
        let s2 = Session::connect(Arc::new(|_| {})).expect("second session connects");
        assert_ne!(
            s1.bus_name(),
            s2.bus_name(),
            "second session must not steal the first session's bus name"
        );
        let client = Connection::session().expect("client bus");
        for name in [s1.bus_name(), s2.bus_name()] {
            let proxy =
                zbus::blocking::Proxy::new(&client, name, OBJECT_PATH, "org.mpris.MediaPlayer2")
                    .expect("proxy");
            let id: String = proxy
                .get_property("Identity")
                .expect("both sessions must remain reachable on the bus");
            assert_eq!(id, "Lucidra");
        }
    }

    #[test]
    fn review2_mk_4_seek_jump_emits_mpris_seeked_signal() {
        let mut session = match Session::connect(Arc::new(|_| {})) {
            Ok(s) => s,
            Err(why) => {
                if require_dbus() {
                    panic!("LUCIDRA_REQUIRE_DBUS=1 but connect failed: {why}");
                }
                eprintln!("SKIP (no D-Bus): {why}");
                return;
            }
        };
        let meta = Metadata {
            title: "Seek Test".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(180)),
            cover_key: None,
        };
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(10)))
            .expect("initial update");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy: zbus::blocking::Proxy<'_> = zbus::blocking::proxy::Builder::new(&client)
            .destination(name.as_str())
            .expect("dest")
            .path(OBJECT_PATH)
            .expect("path")
            .interface("org.mpris.MediaPlayer2.Player")
            .expect("iface")
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .expect("proxy");
        let mut signals = proxy.receive_signal("Seeked").expect("subscribe to Seeked");

        // Jump from 10 s to 90 s: must emit Seeked(90_000_000).
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(90)))
            .expect("seek update");

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Some(sig) = signals.next() {
                let _ = tx.send(sig.body().deserialize::<i64>().ok());
            }
        });
        let pos = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("Seeked signal did not arrive within 2 s")
            .expect("Seeked body i64");
        assert_eq!(pos, 90_000_000);
    }

    #[test]
    fn review2_mk_9_track_id_increments_and_set_position_ignores_stale_track_id() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut session = match Session::connect(Arc::new(move |ev| {
            let _ = tx.send(ev);
        })) {
            Ok(s) => s,
            Err(why) => {
                if require_dbus() {
                    panic!("LUCIDRA_REQUIRE_DBUS=1 but connect failed: {why}");
                }
                eprintln!("SKIP (no D-Bus): {why}");
                return;
            }
        };
        let t1 = Metadata {
            title: "Track One".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(120)),
            cover_key: None,
        };
        session
            .update(&t1, None, Playback::Playing(Duration::from_secs(5)))
            .expect("track 1 update");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy: zbus::blocking::Proxy<'_> = zbus::blocking::proxy::Builder::new(&client)
            .destination(name.as_str())
            .expect("dest")
            .path(OBJECT_PATH)
            .expect("path")
            .interface("org.mpris.MediaPlayer2.Player")
            .expect("iface")
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .expect("proxy");
        let meta1: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("meta1");
        let id1: OwnedObjectPath = meta1
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("trackid 1");

        // Switch to Track 2 -> mpris:trackid must increment.
        let t2 = Metadata {
            title: "Track Two".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(200)),
            cover_key: None,
        };
        session
            .update(&t2, None, Playback::Playing(Duration::from_secs(0)))
            .expect("track 2 update");
        let meta2: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("meta2");
        let id2: OwnedObjectPath = meta2
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("trackid 2");
        assert_ne!(id1.as_str(), id2.as_str(), "new track must get new trackid");

        // SetPosition with stale id1 must be ignored.
        proxy
            .call_method("SetPosition", &(id1.as_ref(), 30_000_000i64))
            .expect("SetPosition stale");
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "stale trackid SetPosition must be ignored"
        );

        // SetPosition with current id2 must fire Event::SeekTo(42.0).
        proxy
            .call_method("SetPosition", &(id2.as_ref(), 42_000_000i64))
            .expect("SetPosition current");
        let ev = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("current trackid SetPosition must fire");
        assert_eq!(ev, Event::SeekTo(42.0));
    }
}
