// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared mock data for the design screens (`docs/design/screens.md`, "Mock data rules"):
//! generated photos, realistic file names, EXIF, video and music metadata, with Arabic
//! counterparts for RTL renders. Numbers use Western digits in both languages (spec §6.3).
//!
//! Strings: the kit has no translation module yet (PLAN.md §5.3 asks for one in the app), so
//! screens pick a language by the render's direction: [`t`]`("Info", "معلومات")`.
use iced::Size;
use iced::widget::image::Handle;
use lucidra_kit::dir;
pub use lucidra_kit::testing::mock::Scene;

/// English in an LTR render, Arabic in an RTL one.
pub fn t(en: &'static str, ar: &'static str) -> &'static str {
    if dir::rtl() { ar } else { en }
}

/// A generated photo for a view of `logical` size, painted at 2x so the 2x renders stay sharp
/// (cached: every variant of a screen shares it).
pub fn photo(scene: Scene, seed: u64, logical: Size) -> Handle {
    let px = |v: f32| (v * 2.0).round().max(1.0) as u32;
    lucidra_kit::testing::mock::handle(scene, px(logical.width), px(logical.height), seed)
}

/// A generated photo of `aspect` (width / height) at most `long` logical px on its long side.
pub fn photo_aspect(scene: Scene, seed: u64, aspect: f32, long: f32) -> Handle {
    let size = if aspect >= 1.0 {
        Size::new(long, long / aspect)
    } else {
        Size::new(long * aspect, long)
    };
    photo(scene, seed, size)
}

// --- M: photos (Viewer) ---

/// M1: the landscape photo with a high-key sky (checks the card edge over white).
pub const M1: (Scene, u64) = (Scene::Mountains, 1);
/// M3: a low-key portrait.
pub const M3: (Scene, u64) = (Scene::Portrait, 3);
/// M1's file name and place in its folder (M2: 128 siblings).
pub const M1_FILE: &str = "IMG_2041.HEIC";
pub const M1_FILE_AR: &str = "رحلة العقبة.jpg";
pub const M2_INDEX: (usize, usize) = (3, 128);

/// One EXIF line: (label EN, label AR, value). Values never translate (spec §6.2).
pub type Exif = (&'static str, &'static str, &'static str);

/// M4: the info panel's EXIF set.
pub const M4_EXIF: [Exif; 10] = [
    ("Camera", "الكاميرا", "Google Pixel 8 Pro"),
    ("Lens", "العدسة", "6.9 mm f/1.7"),
    ("Aperture", "فتحة العدسة", "f/1.7"),
    ("Shutter", "سرعة الغالق", "1/120 s"),
    ("ISO", "ISO", "64"),
    ("Dimensions", "الأبعاد", "4080 × 3072"),
    ("Size", "الحجم", "3.1 MB"),
    ("Taken", "تاريخ الالتقاط", "14 Jun 2025, 18:42"),
    ("Location", "الموقع", "31.9539, 35.9106"),
    ("Path", "المسار", "D:/Photos/2025/Aqaba/IMG_2041.HEIC"),
];
/// M4's place and date as the Arabic UI shows them (spec §6.3: Western digits).
pub const M4_PLACE: (&str, &str) = ("Amman, Jordan", "عمّان، الأردن");
pub const M4_TAKEN_AR: &str = "14 يونيو 2025، 18:42";
pub const M4_TAGS: [(&str, &str); 2] = [("sunset", "غروب"), ("family", "العائلة")];
pub const M4_ALBUM: (&str, &str) = ("Aqaba 2025", "العقبة 2025");

/// M5: a 24 MP photo for the 100 % zoom state.
pub const M5: (Scene, u64) = (Scene::CityNight, 5);
/// M7: a corrupt file.
pub const M7_FILE: &str = "DSC_0193.NEF";
/// M8: a duplicate pair (name, dimensions, size).
pub const M8: [(&str, &str, &str); 2] = [
    ("IMG_1187.JPG", "4032 × 3024", "3.1 MB"),
    ("IMG_1187 (1).JPG", "4032 × 3024", "2.9 MB"),
];

/// File names for grids and lists, Latin and Arabic mixed (bidi in both directions).
pub const FILES: [&str; 16] = [
    "IMG_2041.HEIC",
    "IMG_2042.HEIC",
    "رحلة العقبة.jpg",
    "PXL_20250614_184233.jpg",
    "DSC_0192.NEF",
    "Screenshot 2025-05-02 091544.png",
    "البتراء عند الغروب.jpg",
    "VID_20250615_201010.mp4",
    "wallpaper-ultrawide-5120x1440.png",
    "IMG_1187.JPG",
    "family_dinner.jpg",
    "وادي رم.heic",
    "GOPR0412.MP4",
    "IMG_0007.DNG",
    "panorama_dead_sea.jpg",
    "عيد الفطر 2024.jpg",
];

/// Places (EN, AR).
pub const PLACES: [(&str, &str); 5] = [
    ("Amman", "عمّان"),
    ("Aqaba", "العقبة"),
    ("Petra", "البتراء"),
    ("Wadi Rum", "وادي رم"),
    ("Dead Sea", "البحر الميت"),
];

/// Months for date headers (EN, AR; Gregorian, spec §6.3).
pub const MONTHS: [(&str, &str); 12] = [
    ("January", "يناير"),
    ("February", "فبراير"),
    ("March", "مارس"),
    ("April", "أبريل"),
    ("May", "مايو"),
    ("June", "يونيو"),
    ("July", "يوليو"),
    ("August", "أغسطس"),
    ("September", "سبتمبر"),
    ("October", "أكتوبر"),
    ("November", "نوفمبر"),
    ("December", "ديسمبر"),
];

// --- V: video (Player) ---

/// V1: the film frame (a bright daylight scene: scrims and edges over light content).
pub const V1: (Scene, u64) = (Scene::Beach, 11);

/// V2: the video's metadata.
pub struct Video {
    pub title: (&'static str, &'static str),
    pub file: &'static str,
    /// seconds
    pub duration: u32,
    pub position: u32,
    pub buffered: u32,
    /// (start s, title EN, title AR)
    pub chapters: [(u32, &'static str, &'static str); 6],
}

pub const V2: Video = Video {
    title: ("Episode 3 · The Pass", "الحلقة 3 · الممر"),
    file: "The.Pass.S01E03.1080p.mkv",
    duration: 6482,
    position: 761,
    buffered: 1200,
    chapters: [
        (0, "Cold open", "البداية"),
        (412, "The road north", "الطريق شمالاً"),
        (1530, "Base camp", "المخيّم"),
        (2467, "The storm", "العاصفة"),
        (4105, "The pass", "الممر"),
        (5820, "Credits", "شارة النهاية"),
    ],
};
/// V2's saved position (resume) and A-B loop (seconds).
pub const V2_RESUME: u32 = 2467;
pub const V2_AB: (u32, u32) = (600, 690);
/// player/scrub-hover: the hovered time.
pub const V3_HOVER: u32 = 2467;

/// V4: subtitle and audio tracks (EN label, AR label).
pub const V4_SUBTITLES: [(&str, &str); 3] = [
    ("English (SDH)", "الإنجليزية (للصم وضعاف السمع)"),
    ("العربية", "العربية"),
    ("Français", "Français"),
];
pub const V4_AUDIO: [(&str, &str); 2] = [
    ("English 5.1", "الإنجليزية 5.1"),
    ("Commentary 2.0", "تعليق المخرج 2.0"),
];
/// A subtitle line (player/hidden).
pub const SUBTITLE: (&str, &str) = (
    "We cross before the snow closes the road.",
    "سنعبر قبل أن يُغلق الثلج الطريق.",
);
/// V5: a file whose codec is not supported.
pub const V5_FILE: &str = "camera_raw_prores_4444xq.mov";

/// `h:mm:ss` (or `m:ss` under an hour): never translated, Western digits.
pub fn timecode(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match h {
        0 => format!("{m}:{s:02}"),
        _ => format!("{h}:{m:02}:{s:02}"),
    }
}

// --- A: music (now playing, mini player) ---

/// A track: (title, artist, album, seconds).
pub type Track = (&'static str, &'static str, &'static str, u32);

/// A1: the current track's cover art.
pub const A1: (Scene, u64) = (Scene::Abstract, 21);

/// A2: the queue (mixed EN / AR titles).
pub const A2: [Track; 12] = [
    ("Low Tide", "Nadia Haddad", "Coastlines", 214),
    ("سهر الليالي", "فرقة الطريق", "مدن", 247),
    ("Glass Harbour", "Nadia Haddad", "Coastlines", 198),
    ("Night Market", "The Northern Line", "Lanterns", 263),
    ("على البال", "ليلى منصور", "رسائل", 231),
    ("Paper Planes", "Ola & the Tides", "Small Hours", 189),
    ("Desert Bloom", "Karim Aziz", "Wadi", 305),
    ("Saltwater", "Nadia Haddad", "Coastlines", 222),
    ("يا بحر", "ليلى منصور", "رسائل", 276),
    ("Afterglow", "The Northern Line", "Lanterns", 241),
    ("Static Bloom", "Ola & the Tides", "Small Hours", 207),
    ("Long Way Home", "Karim Aziz", "Wadi", 318),
];
