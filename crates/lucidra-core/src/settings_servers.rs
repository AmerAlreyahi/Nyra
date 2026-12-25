// SPDX-License-Identifier: GPL-3.0-or-later
//! The connected servers in the settings file (`[[servers]]`, docs/specs/immich.md): where each is and what
//! it was last. Its key is in the system's keyring, never here.
use serde::{Deserialize, Serialize};

use crate::remote::{self, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerKind {
    #[default]
    Immich,
    /// Navidrome, or another that speaks OpenSubsonic.
    Music,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub kind: ServerKind,
    /// `https://photos.example.com`: no slash at its end, no name or password in it.
    pub address: String,
    /// Its number and user's in the library (32 hex digits).
    pub source: String,
    /// Who is signed in (a music server is asked with it).
    pub user: String,
    /// Its items show in the library.
    pub shown: bool,
    /// It is told what is played of it (a music server; off until the user turns it on).
    pub tell: bool,
}

impl Default for Server {
    fn default() -> Server {
        Server {
            kind: ServerKind::Immich,
            address: String::new(),
            source: String::new(),
            user: String::new(),
            shown: true,
            tell: false,
        }
    }
}

impl Server {
    /// `None`: this line of the file is not a server's.
    pub fn id(&self) -> Option<Source> {
        remote::unhex(&self.source).filter(|_| self.address.contains("://"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn ac_imm_3_servers_are_kept_without_their_key_and_junk_is_left_out() {
        let s = Server {
            address: "https://a.org".into(),
            source: "ab".repeat(16),
            user: "Amal".into(),
            ..Server::default()
        };
        let settings = Settings {
            servers: vec![s.clone()],
            ..Settings::default()
        };
        let text = toml::to_string(&settings).unwrap();
        assert!(
            text.contains("[[servers]]") && !text.to_lowercase().contains("key ="),
            "{text}"
        );
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
        assert_eq!(s.id(), Some([0xab; 16]));
        assert_eq!(
            Server {
                source: "x".into(),
                ..s
            }
            .id(),
            None
        );
        let junk: Settings = toml::from_str("servers = 5\nlast_route = \"music\"").unwrap();
        assert!(junk.servers.is_empty() && junk.last_route == "music");
        // a reset keeps them, as it keeps the library's folders
        let mut settings = settings;
        settings.reset();
        assert_eq!(settings.servers.len(), 1);
    }
}
