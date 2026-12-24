// SPDX-License-Identifier: GPL-3.0-or-later
//! Immich's API, as far as Nyra needs it (docs/specs/immich.md; checked against 4.0.1). Blocking: every
//! call belongs on a worker thread. The key goes in a header, never in an address.
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use lucidra_core::remote::{self, ItemId, Source};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Why the server did not do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// No answer (its words, for the details).
    Unreachable(String),
    /// Something answered, but not an Immich server.
    NotImmich,
    /// Older than [`OLDEST`].
    TooOld(String),
    WrongKey,
    /// The key may not do this.
    NotAllowed,
    /// The item is not there (any more).
    Gone,
    /// Any other refusal (the HTTP status).
    Refused(u16),
}

/// The oldest server Nyra talks to.
pub const OLDEST: u32 = 2;
/// Items asked for at once.
pub const PAGE: u32 = 1000;
/// The longest answer read: a page of items is ~1.5 MB, a preview ~1 MB.
const LONGEST: u64 = 64 << 20;
/// The largest photo file fetched (a film is streamed).
const LARGEST: u64 = 2 << 30;

/// What "Test connection" found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub version: String,
    /// The server and the key's user, as Nyra numbers them.
    pub source: Source,
    pub user: String,
    pub photos: u64,
    pub videos: u64,
}

/// A photo or a film on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub item: ItemId,
    pub video: bool,
    pub name: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    /// When it was taken, by the clock on the wall there (seconds).
    pub taken: i64,
    /// When it changed on the server (ms).
    pub changed: i64,
    pub duration_ms: Option<u64>,
    pub favorite: bool,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// Its bytes' checksum: a new one is a new picture.
    pub checksum: String,
}

/// One answer of [`Immich::page`].
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub assets: Vec<Asset>,
    pub next: Option<u32>,
}

/// What a photo's own data says of it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub width: u32,
    pub height: u32,
    pub size: u64,
    /// By the clock on the wall there: `YYYY-MM-DD HH:MM`.
    pub taken: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    /// Seconds.
    pub exposure: Option<f64>,
    pub iso: Option<u32>,
    pub focal_mm: Option<f64>,
    /// Latitude, longitude.
    pub gps: Option<(f64, f64)>,
}

/// How big a picture is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    /// ~250 px (WebP).
    Thumb,
    /// ~1440 px (JPEG).
    Preview,
    /// The file itself.
    Original,
}

pub struct Immich {
    base: String,
    key: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Immich {
    /// (never the key)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Immich")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Immich {
    /// `base` as [`crate::address::base`] gives it.
    // ponytail: ring has no post-quantum key exchange (rustls marks its provider deprecated for that), as in
    // lucidra-update. A server with a certificate of its own making is refused: offer to trust it when asked.
    #[allow(deprecated)]
    pub fn new(base: &str, key: &str) -> Immich {
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent("Nyra")
            .http_status_as_error(false)
            // (a redirect could take the key's header to another host)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .max_idle_connections_per_host(8)
            .build()
            .into();
        Immich {
            base: base.to_string(),
            key: key.trim().to_string(),
            agent,
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// The address and header mpv plays the film at, once the server has shown it answers there itself: mpv
    /// follows a redirect and would take the key along (its options forbid it too, where it knows them).
    pub fn film(&self, item: &ItemId) -> Result<(String, String), Fault> {
        let at = format!("/assets/{}/video/playback", uuid(item));
        self.ask_for("GET", &at, None, Some("bytes=0-0"))?;
        let url = format!("{}/api{at}", self.base);
        Ok((url, format!("x-api-key: {}", self.key)))
    }

    /// Asks the server who it is and what the key may see (one press of "Test connection").
    pub fn check(&self) -> Result<Server, Fault> {
        #[derive(Deserialize)]
        struct Version {
            major: u32,
            minor: u32,
            patch: u32,
        }
        #[derive(Deserialize)]
        struct User {
            id: String,
            #[serde(default)]
            name: String,
        }
        #[derive(Deserialize)]
        struct Count {
            images: u64,
            videos: u64,
        }
        let v: Version = match self.get("/server/version") {
            Err(Fault::Unreachable(e)) => return Err(Fault::Unreachable(e)),
            Err(_) => return Err(Fault::NotImmich),
            Ok(v) => v,
        };
        let version = format!("{}.{}.{}", v.major, v.minor, v.patch);
        if v.major < OLDEST {
            return Err(Fault::TooOld(version));
        }
        let user: User = self.get("/users/me")?;
        let user_id = remote::unhex(&user.id).ok_or(Fault::NotImmich)?;
        let n: Count = self.get("/assets/statistics?visibility=timeline")?;
        Ok(Server {
            version,
            source: source(&self.base, &user_id),
            user: user.name,
            photos: n.images,
            videos: n.videos,
        })
    }

    /// Page `page` (from 1) of the timeline's items, newest first; `since` (ms): only what changed after it.
    pub fn page(&self, page: u32, since: Option<i64>) -> Result<Page, Fault> {
        let mut ask = serde_json::json!({
            "page": page, "size": PAGE, "withExif": true, "visibility": "timeline", "order": "desc",
        });
        if let Some(ms) = since {
            ask["updatedAfter"] = stamp(ms).into();
        }
        let a: raw::Found = self.send("POST", "/search/metadata", &ask)?;
        Ok(Page {
            next: a.assets.next_page.and_then(|n| n.parse().ok()),
            assets: a
                .assets
                .items
                .into_iter()
                .filter_map(raw::Item::read)
                .collect(),
        })
    }

    /// The months of the timeline and how many items each has.
    pub fn months(&self) -> Result<Vec<(String, u64)>, Fault> {
        let b: Vec<raw::Bucket> = self.get("/timeline/buckets?visibility=timeline")?;
        Ok(b.into_iter().map(|b| (b.time_bucket, b.count)).collect())
    }

    /// Every item of the month `month` (as [`Self::months`] names it).
    pub fn month(&self, month: &str) -> Result<Vec<ItemId>, Fault> {
        #[derive(Deserialize)]
        struct Ids {
            id: Vec<String>,
        }
        // (the server's own word, but nothing in it may change the address)
        let month: String = (month.chars())
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '.'))
            .collect();
        let ids: Ids = self.get(&format!(
            "/timeline/bucket?visibility=timeline&timeBucket={month}"
        ))?;
        Ok(ids.id.iter().filter_map(|i| remote::unhex(i)).collect())
    }

    /// The facts of one photo (the info panel's, and its true size).
    pub fn facts(&self, item: &ItemId) -> Result<Facts, Fault> {
        let one: raw::One = self.get(&format!("/assets/{}", uuid(item)))?;
        Ok(one.facts())
    }

    /// Marks items as favourites, or not.
    pub fn favorite(&self, items: &[ItemId], on: bool) -> Result<(), Fault> {
        let ids: Vec<String> = items.iter().map(uuid).collect();
        let body = serde_json::json!({ "ids": ids, "isFavorite": on });
        // (PUT until 3, both in 4, PATCH after)
        match self.ask("PATCH", "/assets", Some(&body)) {
            Err(Fault::Gone | Fault::Refused(405)) => self.ask("PUT", "/assets", Some(&body)),
            r => r,
        }
        .map(drop)
    }

    /// Writes the picture (or file) to `to`, whole or not at all; `stop` ends it between two chunks.
    pub fn fetch(
        &self,
        item: &ItemId,
        size: Size,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        let id = uuid(item);
        let at = match size {
            Size::Thumb => format!("/assets/{id}/thumbnail?size=thumbnail"),
            Size::Preview => format!("/assets/{id}/thumbnail?size=preview"),
            Size::Original => format!("/assets/{id}/original"),
        };
        let most = if size == Size::Original {
            LARGEST
        } else {
            LONGEST
        };
        let mut body = self.ask("GET", &at, None)?.into_body().into_reader();
        let words = |e: io::Error| Fault::Unreachable(e.to_string());
        let part = to.with_extension(format!("part{:?}", std::thread::current().id()));
        let done = (|| {
            let mut file = own_file(&part)?;
            let (mut chunk, mut got) = (vec![0; 128 << 10], 0);
            loop {
                if stop() {
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                let n = body.read(&mut chunk)?;
                got += n as u64;
                match n {
                    0 => break,
                    _ if got > most => return Err(io::ErrorKind::FileTooLarge.into()),
                    n => file.write_all(&chunk[..n])?,
                }
            }
            drop(file);
            std::fs::rename(&part, to)
        })();
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done.map_err(words)
    }

    fn get<T: DeserializeOwned>(&self, at: &str) -> Result<T, Fault> {
        read(self.ask("GET", at, None)?)
    }

    fn send<T: DeserializeOwned>(
        &self,
        method: &str,
        at: &str,
        body: &serde_json::Value,
    ) -> Result<T, Fault> {
        read(self.ask(method, at, Some(body))?)
    }

    fn ask(
        &self,
        method: &str,
        at: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<ureq::http::Response<ureq::Body>, Fault> {
        self.ask_for(method, at, body, None)
    }

    /// The one place that talks to the server.
    fn ask_for(
        &self,
        method: &str,
        at: &str,
        body: Option<&serde_json::Value>,
        range: Option<&str>,
    ) -> Result<ureq::http::Response<ureq::Body>, Fault> {
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}/api{at}", self.base))
            .header("x-api-key", &self.key)
            .header("Accept", "application/json, */*");
        let request = match range {
            Some(r) => request.header("Range", r),
            None => request,
        };
        let bad = |e: ureq::http::Error| Fault::Unreachable(e.to_string());
        let answer = match body {
            Some(b) => {
                let request = request.header("Content-Type", "application/json");
                self.agent.run(request.body(b.to_string()).map_err(bad)?)
            }
            None => self.agent.run(request.body(()).map_err(bad)?),
        };
        let answer = answer.map_err(|e| Fault::Unreachable(e.to_string()))?;
        match answer.status().as_u16() {
            200..=299 => Ok(answer),
            401 => Err(Fault::WrongKey),
            403 => Err(Fault::NotAllowed),
            404 => Err(Fault::Gone),
            n => Err(Fault::Refused(n)),
        }
    }
}

/// A new file only this user can read.
fn own_file(at: &Path) -> io::Result<std::fs::File> {
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(at)
}

fn read<T: DeserializeOwned>(answer: ureq::http::Response<ureq::Body>) -> Result<T, Fault> {
    let mut text = Vec::new();
    let mut body = answer.into_body().into_reader().take(LONGEST);
    (body.read_to_end(&mut text)).map_err(|e| Fault::Unreachable(e.to_string()))?;
    serde_json::from_slice(&text).map_err(|_| Fault::NotImmich)
}

/// The server and one of its users, in 16 bytes (ADR 0031 §2).
fn source(base: &str, user: &ItemId) -> Source {
    let mut h = blake3::Hasher::new();
    h.update(crate::address::short(base).as_bytes());
    h.update(&[0]);
    h.update(user);
    let mut out = [0; 16];
    out.copy_from_slice(&h.finalize().as_bytes()[..16]);
    out
}

fn uuid(item: &ItemId) -> String {
    let h = remote::hex(item);
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

/// `ms` since 1970 as the server writes it.
fn stamp(ms: i64) -> String {
    let (day, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(day);
    let (h, min, s) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60);
    format!(
        "{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.{:03}Z",
        rest % 1000
    )
}

/// Days since 1970 as a date (Howard Hinnant's `civil_from_days`).
pub fn civil(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m as u32,
        (doy - (153 * mp + 2) / 5 + 1) as u32,
    )
}

/// The other way round (`days_from_civil`).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// "2026-12-05T04:48:00.000Z" (or with "+02:00") in ms.
fn instant(text: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let day = days(n(0..4)?, n(5..7)?, n(8..10)?);
    let secs = n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?;
    let rest = text.get(19..)?;
    let part: String = rest.strip_prefix('.').map_or(String::new(), |r| {
        r.chars().take_while(char::is_ascii_digit).take(3).collect()
    });
    let ms = format!("{part:0<3}").parse::<i64>().ok()?;
    let zone = match rest.rfind(['+', '-']) {
        Some(i) => {
            let z = &rest[i + 1..];
            let mins = z.get(..2)?.parse::<i64>().ok()? * 60
                + z.get(3..5).map_or(Some(0), |m| m.parse().ok())?;
            if rest[i..].starts_with('-') {
                -mins
            } else {
                mins
            }
        }
        None => 0,
    };
    Some((day * 86_400 + secs - zone * 60) * 1000 + ms)
}

/// The answers, as they come.
mod raw {
    use super::*;

    #[derive(Deserialize)]
    pub struct Found {
        pub assets: Assets,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Assets {
        pub items: Vec<Item>,
        pub next_page: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Bucket {
        pub time_bucket: String,
        pub count: u64,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Item {
        id: String,
        #[serde(rename = "type")]
        kind: String,
        original_file_name: String,
        local_date_time: String,
        updated_at: String,
        #[serde(default)]
        is_favorite: bool,
        #[serde(default)]
        is_trashed: bool,
        #[serde(default)]
        checksum: String,
        width: Option<f64>,
        height: Option<f64>,
        duration: Option<Length>,
        exif_info: Option<Exif>,
    }

    /// Milliseconds (4), or "0:00:04.00000" (before).
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Length {
        Ms(u64),
        Text(String),
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Exif {
        make: Option<String>,
        model: Option<String>,
        lens_model: Option<String>,
        exif_image_width: Option<f64>,
        exif_image_height: Option<f64>,
        file_size_in_byte: Option<u64>,
        orientation: Option<String>,
        f_number: Option<f64>,
        focal_length: Option<f64>,
        iso: Option<f64>,
        exposure_time: Option<String>,
        latitude: Option<f64>,
        longitude: Option<f64>,
    }

    #[derive(Deserialize)]
    pub struct One(Item);

    impl One {
        pub fn facts(self) -> Facts {
            let taken = self
                .0
                .local_date_time
                .get(..16)
                .map(|t| t.replace('T', " "));
            let e = self.0.exif_info.as_ref();
            let real = |v: Option<f64>| v.filter(|v| v.is_finite() && *v > 0.0);
            let mut f = Facts {
                taken: taken.filter(|t| t.is_ascii()),
                f_number: e.and_then(|e| real(e.f_number)),
                focal_mm: e.and_then(|e| real(e.focal_length)),
                iso: e.and_then(|e| real(e.iso)).map(|n| n as u32),
                exposure: e.and_then(|e| e.exposure_time.as_deref()).and_then(seconds),
                gps: e.and_then(|e| e.latitude.zip(e.longitude)),
                ..Facts::default()
            };
            if let Some(a) = self.0.read() {
                (f.width, f.height, f.size) = (a.width, a.height, a.size);
                (f.camera, f.lens) = (a.camera, a.lens);
            }
            f
        }
    }

    /// "1/250" or "0.5".
    fn seconds(text: &str) -> Option<f64> {
        let v = match text.split_once('/') {
            Some((a, b)) => a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?,
            None => text.trim().parse().ok()?,
        };
        (v.is_finite() && v > 0.0).then_some(v)
    }

    impl Length {
        fn ms(&self) -> Option<u64> {
            match self {
                Length::Ms(ms) => Some(*ms),
                Length::Text(t) => {
                    let mut secs = 0.0;
                    for part in t.split(':') {
                        secs = secs * 60.0 + part.parse::<f64>().ok()?;
                    }
                    Some((secs * 1000.0) as u64)
                }
            }
            .filter(|ms| *ms > 0)
        }
    }

    impl Item {
        /// `None`: not a photo or film for the timeline (or one this version of Nyra can't read).
        pub fn read(self) -> Option<Asset> {
            let video = match self.kind.as_str() {
                "IMAGE" => false,
                "VIDEO" => true,
                _ => return None,
            };
            if self.is_trashed {
                return None;
            }
            let e = self.exif_info;
            let e = e.as_ref();
            // (before 3 only the file's own numbers are there, a turned photo's unturned)
            let turned = e
                .and_then(|e| e.orientation.as_deref())
                .is_some_and(|o| matches!(o, "5" | "6" | "7" | "8" | "-90" | "90"));
            let of_file = e.and_then(|e| e.exif_image_width.zip(e.exif_image_height));
            let of_file = of_file.map(|(w, h)| if turned { (h, w) } else { (w, h) });
            let (width, height) = self.width.zip(self.height).or(of_file).unwrap_or_default();
            let words = |w: &Option<String>| {
                w.as_deref()
                    .map(str::trim)
                    .filter(|w| !w.is_empty())
                    .map(String::from)
            };
            let (make, model) = (
                e.and_then(|e| words(&e.make)),
                e.and_then(|e| words(&e.model)),
            );
            Some(Asset {
                item: remote::unhex(&self.id)?,
                video,
                name: self.original_file_name,
                size: e.and_then(|e| e.file_size_in_byte).unwrap_or(0),
                width: width as u32,
                height: height as u32,
                taken: instant(&self.local_date_time)?.div_euclid(1000),
                changed: instant(&self.updated_at)?,
                duration_ms: self.duration.and_then(|d| d.ms()).filter(|_| video),
                favorite: self.is_favorite,
                camera: match (make, model) {
                    (Some(a), Some(b)) if !b.starts_with(&a) => Some(format!("{a} {b}")),
                    (a, b) => b.or(a),
                },
                lens: e.and_then(|e| words(&e.lens_model)),
                checksum: self.checksum,
            })
        }
    }
}

#[cfg(test)]
#[path = "immich_tests.rs"]
mod tests;
