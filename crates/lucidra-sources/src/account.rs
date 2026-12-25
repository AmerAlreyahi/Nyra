// SPDX-License-Identifier: GPL-3.0-or-later
//! Signing in to Immich with a name and password, once, for a key of Nyra's own (AC-SVC-2, AC-SVC-3).
use serde::Deserialize;

use crate::cert::Print;
use crate::immich::{Fault, Immich, Rights};

/// What Nyra's key may do, no more than the page offers: look, download, upload, hearts, albums, the trash.
const MAY: [&str; 13] = [
    "user.read",
    "asset.read",
    "asset.view",
    "asset.statistics",
    "timeline.read",
    "asset.update",
    "asset.download",
    "asset.upload",
    "asset.delete",
    "album.read",
    "album.create",
    "albumAsset.create",
    "server.about",
];

/// A key just made.
#[derive(Deserialize)]
pub struct Made {
    id: String,
    pub secret: String,
}

impl Immich {
    /// Signed in for a moment: [`Self::make_key`] or [`Self::check`], then [`Self::sign_out`].
    pub fn sign_in(
        base: &str,
        email: &str,
        password: &str,
        trusted: Option<Print>,
    ) -> Result<Immich, Fault> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct In {
            access_token: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Features {
            password_login: bool,
        }
        let mut c = Immich::new(base, "").trusting(trusted);
        let who = serde_json::json!({ "email": email.trim(), "password": password });
        let answer: Result<In, Fault> = c.send("POST", "/auth/login", &who);
        match answer {
            Ok(a) => {
                c.auth = ("Authorization", format!("Bearer {}", a.access_token));
                Ok(c)
            }
            // (the server's one answer for both)
            Err(Fault::WrongKey) => match c.get::<Features>("/server/features") {
                Ok(f) if !f.password_login => Err(Fault::WebLogin),
                _ => Err(Fault::WrongKey),
            },
            // (400: not an email address; 404: no Immich there)
            Err(Fault::Refused(400)) => Err(Fault::WrongKey),
            Err(Fault::Gone) => Err(Fault::OtherServer),
            Err(f) => Err(f),
        }
    }

    /// A key named `name` on the server, for what Nyra does and nothing else.
    pub fn make_key(&self, name: &str) -> Result<Made, Fault> {
        let ask = serde_json::json!({ "name": name, "permissions": MAY });
        self.send("POST", "/api-keys", &ask)
    }

    /// Takes a key back that came to no use (only the sign-in that made it may: a key of Nyra's cannot, or it could
    /// take the user's other keys too).
    pub fn drop_key(&self, made: &Made) {
        let id: String = (made.id.chars())
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let _ = self.ask("DELETE", &format!("/api-keys/{id}"), None);
    }

    /// The moment's sign-in is over (a server that did not hear it ends it by itself).
    pub fn sign_out(&self) {
        let _ = self.ask("POST", "/auth/logout", None);
    }

    /// What this key may do; one that cannot say is taken to do all, and each refusal is told.
    pub(crate) fn rights(&self) -> Rights {
        #[derive(Deserialize)]
        struct Key {
            permissions: Vec<String>,
        }
        let all = Rights {
            download: true,
            upload: true,
            trash: true,
        };
        // (a sign-in is no key: it may do all its user may)
        if self.auth.0 != "x-api-key" {
            return all;
        }
        self.get::<Key>("/api-keys/me").map_or(all, |k| {
            let may = |what: &str| k.permissions.iter().any(|p| p == "all" || p == what);
            Rights {
                download: may("asset.download"),
                upload: may("asset.upload"),
                trash: may("asset.delete"),
            }
        })
    }
}

#[cfg(test)]
#[path = "account_tests.rs"]
mod tests;
