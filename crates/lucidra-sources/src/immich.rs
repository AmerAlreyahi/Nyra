// SPDX-License-Identifier: GPL-3.0-or-later
//! Immich's API, as far as Nyra needs it (docs/specs/immich.md; checked against 4.0.1). Blocking: every
//! call belongs on a worker thread. The key goes in a header, never in an address.
use std::io::Read;
use std::path::Path;

use lucidra_core::remote::{self, Asset, ItemId, Page, Source, civil};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::cert::Print;
use crate::pieces::File;

/// Why the server did not do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// No answer (its words, for the details).
    Unreachable(String),
    /// Something answered, but not a server of this kind.
    OtherServer,
    /// Older than [`OLDEST`].
    TooOld(String),
    WrongKey,
    /// The key may not do this.
    NotAllowed,
    /// The item is not there (any more).
    Gone,
    /// Any other refusal (the HTTP status).
    Refused(u16),
    /// It shows a certificate nobody vouches for; `changed`: another than the one the user trusted.
    Certificate {
        print: Print,
        changed: bool,
    },
    /// It takes a name and password on its web page alone.
    WebLogin,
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
    pub songs: u64,
    /// What the user's files take there (0: it does not say).
    pub bytes: u64,
    /// What the user has left there; `None`: no limit it tells of.
    pub room: Option<u64>,
    pub rights: Rights,
}

/// What a key may do there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    pub download: bool,
    pub upload: bool,
    pub trash: bool,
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
    /// The header it is let in by: a key of the user's, or a sign-in just made.
    pub(crate) auth: (&'static str, String),
    trusted: Option<Print>,
    pub(crate) agent: ureq::Agent,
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
    pub fn new(base: &str, key: &str) -> Immich {
        Immich {
            base: base.to_string(),
            auth: ("x-api-key", key.trim().to_string()),
            trusted: None,
            agent: crate::web::agent(),
        }
    }

    /// Takes the certificate the user trusted, and no other.
    pub fn trusting(self, print: Option<Print>) -> Immich {
        Immich {
            trusted: print,
            agent: crate::web::agent_for(print),
            ..self
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// The film as the engine reads it: through this client, so that the key goes to no other program, and to
    /// this server alone (mpv looks at no certificate and follows a redirect).
    pub fn film(&self, item: &ItemId) -> Result<File, Fault> {
        self.file(format!("/assets/{}/video/playback", uuid(item)))
    }

    /// The file at `at`, read piece by piece.
    pub(crate) fn file(&self, at: String) -> Result<File, Fault> {
        let first = self.ask_for("GET", &at, None, Some("bytes=0-0"))?;
        let size = first.headers().get("content-range");
        let size = size.and_then(|r| r.to_str().ok()?.rsplit_once('/')?.1.parse().ok());
        let size = size.ok_or(Fault::OtherServer)?;
        let (url, agent, auth) = (
            format!("{}/api{at}", self.base),
            self.agent.clone(),
            self.auth.clone(),
        );
        Ok(File::of(&url.clone(), size, move |from, to| {
            let r = (agent.get(&url).header(auth.0, &auth.1))
                .header("Range", format!("bytes={from}-{to}"))
                .call();
            crate::pieces::answered(r.map_err(std::io::Error::other)?)
        }))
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
            #[serde(rename = "quotaUsageInBytes")]
            used: Option<u64>,
            #[serde(rename = "quotaSizeInBytes")]
            most: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Count {
            images: u64,
            videos: u64,
        }
        let v: Version = match self.get("/server/version") {
            Err(f @ (Fault::Unreachable(_) | Fault::Certificate { .. })) => return Err(f),
            Err(_) => return Err(Fault::OtherServer),
            Ok(v) => v,
        };
        let version = format!("{}.{}.{}", v.major, v.minor, v.patch);
        if v.major < OLDEST {
            return Err(Fault::TooOld(version));
        }
        let user: User = self.get("/users/me")?;
        let user_id = remote::unhex(&user.id).ok_or(Fault::OtherServer)?;
        let n: Count = self.get("/assets/statistics?visibility=timeline")?;
        Ok(Server {
            version,
            source: source(&self.base, &user_id),
            user: user.name,
            photos: n.images,
            videos: n.videos,
            songs: 0,
            bytes: user.used.unwrap_or(0),
            room: user.most.map(|m| m.saturating_sub(user.used.unwrap_or(0))),
            rights: self.rights(),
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
        let body = self.ask("GET", &at, None)?.into_body().into_reader();
        crate::web::save(body, to, most, stop).map_err(|e| Fault::Unreachable(e.to_string()))
    }

    pub(crate) fn get<T: DeserializeOwned>(&self, at: &str) -> Result<T, Fault> {
        read(self.ask("GET", at, None)?)
    }

    pub(crate) fn send<T: DeserializeOwned>(
        &self,
        method: &str,
        at: &str,
        body: &serde_json::Value,
    ) -> Result<T, Fault> {
        read(self.ask(method, at, Some(body))?)
    }

    pub(crate) fn ask(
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
            .header(self.auth.0, &self.auth.1)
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
        self.passed(answer)
    }

    pub(crate) fn passed(&self, answer: Result<Answer, ureq::Error>) -> Result<Answer, Fault> {
        let lost = |e| crate::web::lost(&e, &self.base, self.trusted.is_some());
        let answer = answer.map_err(lost)?;
        match answer.status().as_u16() {
            200..=299 => Ok(answer),
            401 => Err(Fault::WrongKey),
            403 => Err(Fault::NotAllowed),
            404 => Err(Fault::Gone),
            n => Err(Fault::Refused(n)),
        }
    }
}

pub(crate) type Answer = ureq::http::Response<ureq::Body>;

pub(crate) fn read<T: DeserializeOwned>(
    answer: ureq::http::Response<ureq::Body>,
) -> Result<T, Fault> {
    let mut text = Vec::new();
    let mut body = answer.into_body().into_reader().take(LONGEST);
    (body.read_to_end(&mut text)).map_err(|e| Fault::Unreachable(e.to_string()))?;
    serde_json::from_slice(&text).map_err(|_| Fault::OtherServer)
}

/// The server and one of its users, in 16 bytes (ADR 0031 §2).
pub(crate) fn source(base: &str, user: &[u8]) -> Source {
    let mut h = blake3::Hasher::new();
    h.update(crate::address::short(base).as_bytes());
    h.update(&[0]);
    h.update(user);
    let mut out = [0; 16];
    out.copy_from_slice(&h.finalize().as_bytes()[..16]);
    out
}

pub(crate) fn uuid(item: &ItemId) -> String {
    let h = remote::hex(item);
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

/// `ms` since 1970 as the server writes it.
pub(crate) fn stamp(ms: i64) -> String {
    let (day, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(day);
    let (h, min, s) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60);
    format!(
        "{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.{:03}Z",
        rest % 1000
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
pub(crate) fn instant(text: &str) -> Option<i64> {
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
        live_photo_video_id: Option<String>,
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
                live: self.live_photo_video_id.is_some(),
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
