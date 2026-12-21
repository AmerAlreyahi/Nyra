// SPDX-License-Identifier: GPL-3.0-or-later
//! The model files (ADR 0022 §9, spec "Model files"): what is downloaded, how big it is and the
//! SHA-256 it must have. One table; the downloader and the helper read nothing else (guard
//! `ac_tag_guard_pinned_models`).
use std::path::{Path, PathBuf};

/// One downloadable file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    /// The name on disk and in the release.
    pub file: &'static str,
    pub bytes: u64,
    /// Lowercase hex, 64 digits.
    pub sha256: &'static str,
}

/// The categories pack: the PE-Core image tower (Apache-2.0, Meta), our own ONNX export
/// (`scripts/models/export_pe_core.py`).
pub const CATEGORIES: Model = Model {
    file: "pe-core-t16-384-v1.onnx",
    bytes: 31_829_333,
    sha256: "9999c2d25f250e56b8843dda7d74d8ac969200d8cee33dbf1291d2823288e08e",
};

/// The faces pack, file 1: YuNet 2023mar with a static 320 x 320 input (OpenCV Zoo, MIT; the
/// graph's hard-coded 640 shapes cleared, research 2026-12-17-faces-tract.md).
pub const YUNET: Model = Model {
    file: "yunet_2023mar_320.onnx",
    bytes: 232_557,
    sha256: "beb05bf2378aee45cd7c41056da07265b7bb91041ed1b06f923819a9c744ec36",
};

/// The faces pack, file 2: SFace 2021dec fp32 (OpenCV Zoo, Apache-2.0), unmodified.
pub const SFACE: Model = Model {
    file: "face_recognition_sface_2021dec.onnx",
    bytes: 38_696_353,
    sha256: "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
};

/// The faces pack.
pub const FACES: &[Model] = &[YUNET, SFACE];

/// Every file of every pack.
pub const ALL: &[Model] = &[CATEGORIES, YUNET, SFACE];

/// The id stored with every face result (`faces.model`, `ml_done.model`): the two models.
pub const FACES_ID: &str = "yunet-320.1/sface-2021dec.1";

/// The id stored with every category result (`tags.model`, `ml_done.model`): the model and the
/// category table. A new one makes every item pending again (AC-TAG-6e).
pub const CATEGORIES_ID: &str = "pe-core-t16-384.1/cats.1";

/// The release the files are downloaded from: ours, pinned by name, never `latest` (the updater's
/// "latest" must not point at it).
pub const RELEASE_URL: &str = "https://github.com/AmerAlreyahi/Nyra/releases/download/models-v1/";

/// A file's download URL.
pub fn url(m: &Model) -> String {
    format!("{RELEASE_URL}{}", m.file)
}

/// Where a model lives under the models folder.
pub fn path(models: &Path, m: &Model) -> PathBuf {
    models.join(m.file)
}

/// The categories pack's size in MB, as the screens say it ("32 MB": rounded to the nearest).
pub fn categories_mb() -> u64 {
    CATEGORIES.bytes.div_ceil(1_000_000)
}

/// Whether the categories pack is on disk, whole (size only: the hash was checked when it was
/// downloaded; the helper checks the size again at load, AC-TAG-7d).
pub fn categories_present(models: &Path) -> bool {
    std::fs::metadata(path(models, &CATEGORIES)).is_ok_and(|m| m.len() == CATEGORIES.bytes)
}

/// The faces pack's size in MB, as the screens say it ("39 MB").
pub fn faces_mb() -> u64 {
    FACES
        .iter()
        .map(|m| m.bytes)
        .sum::<u64>()
        .div_ceil(1_000_000)
}

/// Whether the faces pack is on disk, whole (sizes only, as [`categories_present`]).
pub fn faces_present(models: &Path) -> bool {
    FACES
        .iter()
        .all(|m| std::fs::metadata(path(models, m)).is_ok_and(|f| f.len() == m.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ac_tag_guard_pinned_models`: every entry has a 64-hex SHA-256 and a size.
    #[test]
    fn ac_tag_guard_pinned_models_every_entry_is_pinned() {
        for m in ALL {
            assert_eq!(m.sha256.len(), 64, "{}", m.file);
            assert!(
                m.sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            );
            assert!(m.bytes > 0);
            assert!(
                url(m).starts_with(
                    "https://github.com/AmerAlreyahi/Nyra/releases/download/models-v1/"
                )
            );
            assert!(!url(m).contains("latest"));
        }
        assert_eq!(categories_mb(), 32);
        assert_eq!(faces_mb(), 39);
    }
}
