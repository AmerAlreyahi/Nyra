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
    /// The user pressed Start (AC-SVC-5): before that nothing of it shows and nothing is copied.
    pub started: bool,
    /// What it said it is ("4.0.1", "navidrome 0.66").
    pub version: String,
    /// Its key may upload.
    pub upload: bool,
    /// Hearts pressed here are saved there.
    pub hearts: bool,
    /// Its own certificate's SHA-256, once the user trusted it; empty: the web's authorities know it.
    pub certificate: String,
    /// What goes between it and this computer. (The last: a table of its own.)
    pub files: Files,
}

/// What a sync does with files (docs/specs/service-pages.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Nothing is copied.
    #[default]
    Look,
    /// The server's files come here.
    Copies,
    /// The files here go to the server.
    Backup,
    Both,
}

impl Mode {
    pub fn is_down(self) -> bool {
        matches!(self, Mode::Copies | Mode::Both)
    }

    pub fn is_up(self) -> bool {
        matches!(self, Mode::Backup | Mode::Both)
    }
}

/// Which album what is uploaded goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Album {
    None,
    /// One, named after this computer.
    #[default]
    Computer,
    /// One for each folder.
    Folders,
}

/// What is downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    #[default]
    Everything,
    Chosen,
    Favorites,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Files {
    pub mode: Mode,
    /// The folders to upload.
    pub folders: Vec<String>,
    pub album: Album,
    /// Where the copies go.
    pub copies: String,
    pub what: What,
    /// The chosen albums or playlists, by the server's ids.
    pub chosen: Vec<String>,
    /// A delete on one side goes to the other's trash.
    pub deletes: bool,
    /// It syncs by itself while Nyra is open; else only when asked.
    pub by_itself: bool,
    /// It waits on a metered connection and in Saver mode.
    pub careful: bool,
}

impl Default for Files {
    fn default() -> Files {
        Files {
            mode: Mode::Look,
            folders: Vec::new(),
            album: Album::Computer,
            copies: String::new(),
            what: What::Everything,
            chosen: Vec::new(),
            deletes: false,
            by_itself: true,
            careful: true,
        }
    }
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
            // (a server of a settings file from before this was asked is one that runs)
            started: true,
            version: String::new(),
            upload: false,
            hearts: true,
            certificate: String::new(),
            files: Files::default(),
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
            files: Files {
                mode: Mode::Both,
                folders: vec!["C:\\Photos".into()],
                deletes: true,
                ..Files::default()
            },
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
