// SPDX-License-Identifier: GPL-3.0-or-later
//! How a page of photos and videos is sorted (docs/specs/sorting.md): by what, and which way.
//! The Timeline, the Videos page and the folders each remember their own.
use serde::{Deserialize, Serialize};

/// What a page sorts by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    /// When it was taken (the file's date where the file does not say).
    #[default]
    Taken,
    Modified,
    Name,
    /// How long a video plays.
    Length,
    /// Bytes on the disk.
    Size,
    /// Pixels.
    Dimensions,
    Quality,
    /// JPEG, PNG, MP4…
    Type,
    Folder,
}

/// The pages that sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortPage {
    Timeline,
    Videos,
    Folders,
}

impl SortPage {
    /// What the page's menu offers, in its order.
    pub fn keys(self) -> &'static [SortKey] {
        use SortKey::*;
        match self {
            SortPage::Timeline => &[
                Taken, Modified, Name, Size, Dimensions, Quality, Type, Folder,
            ],
            SortPage::Videos => &[
                Taken, Modified, Name, Length, Size, Dimensions, Quality, Type, Folder,
            ],
            SortPage::Folders => &[
                Taken, Modified, Name, Length, Size, Dimensions, Quality, Type,
            ],
        }
    }
}

impl SortKey {
    /// The way a first choice of it goes: words from A, all else from the newest, the largest
    /// and the best.
    pub fn starts_desc(self) -> bool {
        !matches!(self, SortKey::Name | SortKey::Type | SortKey::Folder)
    }

    /// Whether it puts the days in order (the headings are days and the year rail stays).
    pub fn is_date(self) -> bool {
        matches!(self, SortKey::Taken | SortKey::Modified)
    }
}

/// A page's sort. The default is the newest taken first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Sort {
    #[serde(rename = "by", deserialize_with = "crate::settings::lenient")]
    pub key: SortKey,
    #[serde(deserialize_with = "crate::settings::lenient_true")]
    pub desc: bool,
}

impl Default for Sort {
    fn default() -> Sort {
        Sort::by(SortKey::default())
    }
}

impl Sort {
    /// `key`, the way a first choice of it goes.
    pub fn by(key: SortKey) -> Sort {
        Sort {
            key,
            desc: key.starts_desc(),
        }
    }

    /// The menu's choice of `key`: the one it is sorted by keeps its way.
    pub fn chosen(self, key: SortKey) -> Sort {
        if self.key == key { self } else { Sort::by(key) }
    }
}

#[cfg(test)]
#[path = "sorting_tests.rs"]
mod tests;
