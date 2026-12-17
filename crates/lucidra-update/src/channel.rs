// SPDX-License-Identifier: GPL-3.0-or-later
//! The channel is a file, not a guess (ADR 0026 §2): each installer writes one word in a file
//! named `channel` beside the binary (macOS: `Contents/Resources/channel`).
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Inno Setup installer (Windows).
    Setup,
    /// MSIX package (Windows).
    Msix,
    /// Portable zip (Windows).
    Zip,
    /// tar.gz (Linux).
    Tar,
    /// AppImage (Linux).
    AppImage,
    /// Nyra.app from the dmg (macOS).
    Dmg,
    /// The Microsoft Store (1.0): the Store updates it.
    Store,
    /// No channel file (cargo run, a distro package): check and notify only.
    Unmanaged,
}

impl Channel {
    /// The word in the channel file.
    pub fn word(self) -> &'static str {
        match self {
            Channel::Setup => "setup",
            Channel::Msix => "msix",
            Channel::Zip => "zip",
            Channel::Tar => "tar",
            Channel::AppImage => "appimage",
            Channel::Dmg => "dmg",
            Channel::Store => "store",
            Channel::Unmanaged => "unmanaged",
        }
    }

    pub fn parse(word: &str) -> Channel {
        const ALL: [Channel; 7] = [
            Channel::Setup,
            Channel::Msix,
            Channel::Zip,
            Channel::Tar,
            Channel::AppImage,
            Channel::Dmg,
            Channel::Store,
        ];
        ALL.into_iter()
            .find(|c| c.word() == word.trim())
            .unwrap_or(Channel::Unmanaged)
    }

    /// The manifest's key for this channel's asset on this OS and CPU.
    pub fn asset_key(self) -> String {
        format!(
            "{}-{}-{}",
            self.word(),
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    }

    /// Whether Nyra downloads and applies updates itself on this channel.
    pub fn self_updates(self) -> bool {
        !matches!(self, Channel::Store | Channel::Unmanaged)
    }
}

/// The channel of the binary at `exe`: its `channel` file, else [`Channel::Unmanaged`].
pub fn detect(exe: &Path) -> Channel {
    let Some(dir) = exe.parent() else {
        return Channel::Unmanaged;
    };
    [dir.join("channel"), dir.join("../Resources/channel")]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .map_or(Channel::Unmanaged, |w| Channel::parse(&w))
}

#[cfg(test)]
#[path = "channel_tests.rs"]
mod tests;
