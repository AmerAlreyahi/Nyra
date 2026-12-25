// SPDX-License-Identifier: GPL-3.0-or-later
//! What a sync asks of Immich (docs/specs/service-pages.md): what it has already, a file up, a file down,
//! albums, the trash. A sync alone calls these (ADR 0033).
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use lucidra_core::remote::{self, ItemId};
use ring::digest;
use serde::Deserialize;

use crate::immich::{Fault, Immich, stamp, uuid};
use crate::pieces::PIECE;

/// A file's SHA-1: Immich's own checksum.
pub type Sum = [u8; 20];

/// The checksum of the file at `path`; `Interrupted`: asked to stop.
pub fn sum(path: &Path, stop: &dyn Fn() -> bool) -> io::Result<Sum> {
    // (not for secrecy: it is what the server compares files by)
    let mut all = digest::Context::new(&digest::SHA1_FOR_LEGACY_USE_ONLY);
    let (mut file, mut chunk) = (File::open(path)?, vec![0; 1 << 20]);
    loop {
        if stop() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match file.read(&mut chunk)? {
            0 => break,
            n => all.update(&chunk[..n]),
        }
    }
    Ok(all.finish().as_ref().try_into().unwrap_or_default())
}

/// What the server says of a checksum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum There {
    No,
    /// It has the file; `trashed`: in its trash.
    Yes {
        item: ItemId,
        trashed: bool,
    },
    /// It takes no such file.
    Unwanted,
}

/// A file to send.
#[derive(Debug, Clone)]
pub struct Sent<'a> {
    pub path: &'a Path,
    pub sum: Sum,
    /// When it was made and changed (ms).
    pub made: i64,
    pub changed: i64,
    pub favorite: bool,
}

/// An album of the user's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub album_name: String,
    #[serde(default)]
    pub asset_count: u64,
}

impl Immich {
    /// Which of these files the server has, in their order.
    pub fn has(&self, sums: &[Sum]) -> Result<Vec<There>, Fault> {
        #[derive(Deserialize)]
        struct Answer {
            results: Vec<One>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct One {
            id: String,
            action: String,
            asset_id: Option<String>,
            #[serde(default)]
            is_trashed: bool,
        }
        let ask: Vec<_> = (sums.iter().enumerate())
            .map(|(i, s)| serde_json::json!({ "id": i.to_string(), "checksum": hex(s) }))
            .collect();
        let ask = serde_json::json!({ "assets": ask });
        let a: Answer = self.send("POST", "/assets/bulk-upload-check", &ask)?;
        let mut out = vec![There::Unwanted; sums.len()];
        for one in a.results {
            let at = one.id.parse().ok().and_then(|i: usize| out.get_mut(i));
            let item = one.asset_id.and_then(|i| remote::unhex(&i));
            if let Some(at) = at {
                *at = match (one.action.as_str(), item) {
                    ("accept", _) => There::No,
                    (_, Some(item)) => There::Yes {
                        item,
                        trashed: one.is_trashed,
                    },
                    _ => There::Unwanted,
                };
            }
        }
        Ok(out)
    }

    /// Sends a file; its number there (the one it had, when the server has the file already).
    pub fn put(&self, f: &Sent, stop: &(dyn Fn() -> bool + Sync)) -> Result<ItemId, Fault> {
        #[derive(Deserialize)]
        struct Made {
            id: String,
        }
        let bad = |e: io::Error| Fault::Unreachable(e.to_string());
        let mut file = File::open(f.path).map_err(bad)?;
        let long = file.metadata().map_err(bad)?.len();
        let name = f.path.file_name().unwrap_or_default().to_string_lossy();
        let line = format!("nyra{}{:x}", hex(&f.sum), f.changed);
        let mut head = Vec::new();
        let (made, changed) = (stamp(f.made), stamp(f.changed));
        // (the last two: Immich 2 wants them, a later one passes them over)
        let unique = format!("{}-{long}", hex(&f.sum));
        for (k, v) in [
            ("fileCreatedAt", &*made),
            ("fileModifiedAt", &changed),
            ("filename", &name),
            ("isFavorite", if f.favorite { "true" } else { "false" }),
            ("deviceAssetId", &unique),
            ("deviceId", "Nyra"),
        ] {
            // (a file's name may have a line's end in it: no line of its own from that)
            let v = v.replace(['\r', '\n'], " ");
            let _ = write!(
                head,
                "--{line}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
            );
        }
        let quoted: String = (name.chars())
            .map(|c| match c {
                '"' | '\\' | '\r' | '\n' => '_',
                c => c,
            })
            .collect();
        let _ = write!(
            head,
            "--{line}\r\nContent-Disposition: form-data; name=\"assetData\"; filename=\"{quoted}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        );
        let tail = format!("\r\n--{line}--\r\n");
        let whole = head.len() as u64 + long + tail.len() as u64;
        let mut body = Watched(
            head.chain((&mut file).take(long)).chain(tail.as_bytes()),
            stop,
        );
        let request = ureq::http::Request::builder()
            .method("POST")
            .uri(format!("{}/api/assets", self.base()))
            .header(self.auth.0, &self.auth.1)
            .header("Accept", "application/json")
            .header("x-immich-checksum", hex(&f.sum))
            .header("Content-Type", format!("multipart/form-data; boundary={line}"))
            .header("Content-Length", whole)
            .body(ureq::SendBody::from_reader(&mut body))
            .map_err(|e| Fault::Unreachable(e.to_string()))?;
        let request = (self.agent.configure_request(request))
            .timeout_send_body(Some(crate::web::patience(long)))
            // (it reads a large film whole before it answers)
            .timeout_recv_response(Some(crate::web::patience(long)))
            .build();
        let made: Made = crate::immich::read(self.passed(self.agent.run(request))?)?;
        remote::unhex(&made.id).ok_or(Fault::OtherServer)
    }

    /// Writes the item's own file to `to`, whole or not at all.
    pub fn original(
        &self,
        item: &ItemId,
        size: u64,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        let at = format!("/assets/{}/original", uuid(item));
        let body: Box<dyn Read> = match size > PIECE {
            true => Box::new(self.file(at)?.read_from(0)),
            false => Box::new(self.ask("GET", &at, None)?.into_body().into_reader()),
        };
        crate::web::save(body, to, u64::MAX, stop).map_err(|e| Fault::Unreachable(e.to_string()))
    }

    /// The film of the Live Photo `item`, and what its file is called.
    pub fn moving(&self, item: &ItemId) -> Result<Option<(ItemId, String, u64)>, Fault> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct One {
            live_photo_video_id: Option<String>,
            #[serde(default)]
            original_file_name: String,
            exif_info: Option<Exif>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Exif {
            file_size_in_byte: Option<u64>,
        }
        let of = |item: &ItemId| self.get::<One>(&format!("/assets/{}", uuid(item)));
        let Some(film) = of(item)?.live_photo_video_id else {
            return Ok(None);
        };
        let film = remote::unhex(&film).ok_or(Fault::OtherServer)?;
        let one = of(&film)?;
        let size = one.exif_info.and_then(|e| e.file_size_in_byte);
        // (unknown: read as a large one is)
        Ok(Some((film, one.original_file_name, size.unwrap_or(u64::MAX))))
    }

    /// Moves items to the server's trash.
    pub fn trash(&self, items: &[ItemId]) -> Result<(), Fault> {
        let ids: Vec<String> = items.iter().map(uuid).collect();
        let body = serde_json::json!({ "ids": ids, "force": false });
        self.ask("DELETE", "/assets", Some(&body)).map(drop)
    }

    pub fn albums(&self) -> Result<Vec<Album>, Fault> {
        self.get("/albums")
    }

    /// The items of album `id`.
    pub fn album(&self, id: &str) -> Result<Vec<ItemId>, Fault> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            assets: Assets,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Assets {
            items: Vec<One>,
            next_page: Option<String>,
        }
        #[derive(Deserialize)]
        struct One {
            id: String,
        }
        let (mut out, mut page) = (Vec::new(), 1);
        loop {
            let ask =
                serde_json::json!({ "albumIds": [id], "page": page, "size": crate::immich::PAGE });
            let f: Found = self.send("POST", "/search/metadata", &ask)?;
            let some = !f.assets.items.is_empty();
            out.extend(f.assets.items.iter().filter_map(|o| remote::unhex(&o.id)));
            match f.assets.next_page.and_then(|n| n.parse::<u32>().ok()) {
                Some(next) if some && next > page => page = next,
                _ => return Ok(out),
            }
        }
    }

    /// The album called `name`, made if there is none.
    pub fn album_named(&self, name: &str) -> Result<String, Fault> {
        if let Some(a) = self.albums()?.into_iter().find(|a| a.album_name == name) {
            return Ok(a.id);
        }
        let made: Album = self.send(
            "POST",
            "/albums",
            &serde_json::json!({ "albumName": name }),
        )?;
        Ok(made.id)
    }

    pub fn into_album(&self, id: &str, items: &[ItemId]) -> Result<(), Fault> {
        let ids: Vec<String> = items.iter().map(uuid).collect();
        let at = format!("/albums/{id}/assets");
        self.ask("PUT", &at, Some(&serde_json::json!({ "ids": ids })))
            .map(drop)
    }
}

/// A body that ends the request when asked to stop.
struct Watched<'a, R>(R, &'a (dyn Fn() -> bool + Sync));

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        match (self.1)() {
            // (not `Interrupted`: that is read again)
            true => Err(io::ErrorKind::ConnectionAborted.into()),
            false => self.0.read(to),
        }
    }
}

pub fn hex(s: &Sum) -> String {
    s.iter().map(|b| format!("{b:02x}")).collect()
}

/// A checksum as the server writes it in its lists (base64).
pub fn of_base64(text: &str) -> Option<Sum> {
    let (mut bits, mut n, mut out) = (0u32, 0, Vec::with_capacity(20));
    for b in text.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, n) = (bits << 6 | u32::from(v), n + 6);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    out.try_into().ok()
}

#[cfg(test)]
#[path = "send_tests.rs"]
mod tests;
