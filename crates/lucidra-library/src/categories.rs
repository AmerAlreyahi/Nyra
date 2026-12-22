// SPDX-License-Identifier: GPL-3.0-or-later
//! Smart category registry and index-time rule evaluators (`docs/specs/tagging.md` TAG-RULES).
//!
//! One source of truth for all 92 categories (12 rule-only, 2 shared rule+model, 78 model-only),
//! their English and Arabic names, and their search query expressions.
pub mod bursts;
pub mod screens;
pub mod summary;

use crate::kind::Kind;
use crate::search::ast::{CLASSES, Cmp, Expr, Filter, Flag, Op, Orient, Type};

/// How a category is populated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Computed purely from catalog facts / rules at index time.
    Rule,
    /// Computed by a rule AND/OR by the on-device tagging model.
    Both,
    /// Computed by the on-device tagging model.
    Model,
    /// A question about catalog facts, answered when asked (sizes and shapes): never stored, and
    /// never a sidecar keyword (a user's own "Square" must not be taken for Nyra's).
    Query,
}

/// One smart category in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub source: Source,
}

impl Category {
    /// Localized display name (`rtl` = Arabic, else English).
    pub const fn name(self, arabic: bool) -> &'static str {
        if arabic { self.ar } else { self.en }
    }

    /// Search query `Expr` for this category (`OR` of its rule and/or model filters).
    pub fn expr(self) -> Expr {
        match self.id {
            // (3.4 and wider is a panorama)
            "ultrawide" => Expr::And(vec![ratio(Op::Ge, 2.2), ratio(Op::Lt, PANORAMA)]),
            "panorama" => Expr::Filter(Filter::Is(Flag::Panorama)),
            // the long side's bands, photos and videos, none overlapping
            "res_8k" => band("8k", None),
            "res_4k" => band("4k", Some("8k")),
            "res_2k" => band("2k", Some("4k")),
            "res_fhd" => band("1080p", Some("2k")),
            "vertical" => image(vec![Expr::Filter(Filter::Orient(Orient::Portrait))]),
            "horizontal" => image(vec![Expr::Filter(Filter::Orient(Orient::Landscape))]),
            "square" => image(vec![ratio(Op::Ge, 0.97), ratio(Op::Le, 1.03)]),
            "wallpaper_desktop" => image(vec![
                not_screenshot(),
                Expr::Filter(Filter::Orient(Orient::Landscape)),
                Expr::Filter(Filter::Width(cmp(Op::Ge, 1920.0))),
                ratio(Op::Ge, 1.55),
                ratio(Op::Le, 2.4),
            ]),
            "wallpaper_phone" => image(vec![
                not_screenshot(),
                Expr::Filter(Filter::Orient(Orient::Portrait)),
                Expr::Filter(Filter::Width(cmp(Op::Ge, 1080.0))),
                Expr::Filter(Filter::Height(cmp(Op::Ge, 1920.0))),
                ratio(Op::Ge, 0.42),
                ratio(Op::Le, 0.62),
            ]),
            "screenshot" => Expr::Or(vec![
                Expr::Filter(Filter::Is(Flag::Screenshot)),
                Expr::Filter(Filter::Tag("screenshot".into())),
            ]),
            "selfie" => Expr::Or(vec![
                Expr::Filter(Filter::Is(Flag::Selfie)),
                Expr::Filter(Filter::Tag("selfie".into())),
            ]),
            "burst" => Expr::Filter(Filter::Is(Flag::Burst)),
            id => Expr::Filter(Filter::Tag(id.into())),
        }
    }
}

/// Width over height at which a picture is a panorama, not an ultrawide.
const PANORAMA: f64 = 3.4;

fn cmp(op: Op, value: f64) -> Cmp {
    Cmp { op, value }
}

fn ratio(op: Op, value: f64) -> Expr {
    Expr::Filter(Filter::Ratio(cmp(op, value)))
}

/// `list`, of images only.
fn image(mut list: Vec<Expr>) -> Expr {
    list.insert(0, Expr::Filter(Filter::Type(vec![Type::Image])));
    Expr::And(list)
}

fn not_screenshot() -> Expr {
    Expr::Not(Box::new(Expr::Or(vec![
        Expr::Filter(Filter::Is(Flag::Screenshot)),
        Expr::Filter(Filter::Tag("screenshot".into())),
    ])))
}

/// The long side of a class (`res:`'s names).
fn class(name: &str) -> u32 {
    CLASSES.iter().find(|c| c.0 == name).map_or(0, |c| c.1)
}

/// Photos and videos whose long side is in `from` (inclusive) up to `to` (exclusive).
fn band(from: &str, to: Option<&str>) -> Expr {
    let res = |op, px: u32| Expr::Filter(Filter::Res(cmp(op, f64::from(px))));
    let mut list = vec![
        Expr::Filter(Filter::Type(vec![Type::Image, Type::Video])),
        res(Op::Ge, class(from)),
    ];
    list.extend(to.map(|t| res(Op::Lt, class(t))));
    Expr::And(list)
}

/// All 92 categories (14 rule/shared + 78 model-only from `pe-core-categories-v1.json`).
pub const ALL: &[Category] = &[
    // Rule and shared categories
    Category {
        id: "ultrawide",
        en: "Ultrawide",
        ar: "واسعة جدًا",
        source: Source::Rule,
    },
    Category {
        id: "panorama",
        en: "Panorama",
        ar: "بانوراما",
        source: Source::Rule,
    },
    Category {
        id: "res_4k",
        en: "4K",
        ar: "4K",
        source: Source::Query,
    },
    Category {
        id: "screenshot",
        en: "Screenshots",
        ar: "لقطات الشاشة",
        source: Source::Both,
    },
    Category {
        id: "selfie",
        en: "Selfies",
        ar: "صور سيلفي",
        source: Source::Both,
    },
    Category {
        id: "burst",
        en: "Bursts",
        ar: "صور متتابعة",
        source: Source::Rule,
    },
    Category {
        id: "res_8k",
        en: "8K",
        ar: "8K",
        source: Source::Query,
    },
    Category {
        id: "res_2k",
        en: "2K",
        ar: "2K",
        source: Source::Query,
    },
    Category {
        id: "res_fhd",
        en: "Full HD",
        ar: "دقة كاملة",
        source: Source::Query,
    },
    Category {
        id: "vertical",
        en: "Vertical",
        ar: "عمودية",
        source: Source::Query,
    },
    Category {
        id: "horizontal",
        en: "Horizontal",
        ar: "أفقية",
        source: Source::Query,
    },
    Category {
        id: "square",
        en: "Square",
        ar: "مربعة",
        source: Source::Query,
    },
    Category {
        id: "wallpaper_desktop",
        en: "Desktop wallpapers",
        ar: "خلفيات سطح المكتب",
        source: Source::Query,
    },
    Category {
        id: "wallpaper_phone",
        en: "Phone wallpapers",
        ar: "خلفيات الهاتف",
        source: Source::Query,
    },
    // Model categories (from pe-core-categories-v1.json)
    Category {
        id: "people",
        en: "People",
        ar: "أشخاص",
        source: Source::Model,
    },
    Category {
        id: "portrait",
        en: "Portrait",
        ar: "صورة شخصية",
        source: Source::Model,
    },
    Category {
        id: "group_photo",
        en: "Group photo",
        ar: "صورة جماعية",
        source: Source::Model,
    },
    Category {
        id: "baby",
        en: "Baby",
        ar: "رضيع",
        source: Source::Model,
    },
    Category {
        id: "child",
        en: "Child",
        ar: "طفل",
        source: Source::Model,
    },
    Category {
        id: "family",
        en: "Family",
        ar: "عائلة",
        source: Source::Model,
    },
    Category {
        id: "couple",
        en: "Couple",
        ar: "ثنائي",
        source: Source::Model,
    },
    Category {
        id: "crowd",
        en: "Crowd",
        ar: "حشد",
        source: Source::Model,
    },
    Category {
        id: "animal",
        en: "Animal",
        ar: "حيوان",
        source: Source::Model,
    },
    Category {
        id: "pet",
        en: "Pet",
        ar: "حيوان أليف",
        source: Source::Model,
    },
    Category {
        id: "cat",
        en: "Cat",
        ar: "قطة",
        source: Source::Model,
    },
    Category {
        id: "dog",
        en: "Dog",
        ar: "كلب",
        source: Source::Model,
    },
    Category {
        id: "bird",
        en: "Bird",
        ar: "طائر",
        source: Source::Model,
    },
    Category {
        id: "horse",
        en: "Horse",
        ar: "حصان",
        source: Source::Model,
    },
    Category {
        id: "fish",
        en: "Fish",
        ar: "سمك",
        source: Source::Model,
    },
    Category {
        id: "butterfly",
        en: "Butterfly & Insect",
        ar: "فراشة وحشرة",
        source: Source::Model,
    },
    Category {
        id: "landscape",
        en: "Landscape",
        ar: "منظر طبيعي",
        source: Source::Model,
    },
    Category {
        id: "mountain",
        en: "Mountain",
        ar: "جبل",
        source: Source::Model,
    },
    Category {
        id: "beach",
        en: "Beach",
        ar: "شاطئ",
        source: Source::Model,
    },
    Category {
        id: "sea",
        en: "Sea & Ocean",
        ar: "بحر ومحيط",
        source: Source::Model,
    },
    Category {
        id: "lake",
        en: "Lake & River",
        ar: "بحيرة ونهر",
        source: Source::Model,
    },
    Category {
        id: "waterfall",
        en: "Waterfall",
        ar: "شلال",
        source: Source::Model,
    },
    Category {
        id: "sky",
        en: "Sky & Clouds",
        ar: "سماء وغيوم",
        source: Source::Model,
    },
    Category {
        id: "sunset",
        en: "Sunset",
        ar: "غروب الشمس",
        source: Source::Model,
    },
    Category {
        id: "night",
        en: "Night",
        ar: "ليل",
        source: Source::Model,
    },
    Category {
        id: "stars",
        en: "Stars & Moon",
        ar: "نجوم وقمر",
        source: Source::Model,
    },
    Category {
        id: "snow",
        en: "Snow & Winter",
        ar: "ثلج وشتاء",
        source: Source::Model,
    },
    Category {
        id: "desert",
        en: "Desert",
        ar: "صحراء",
        source: Source::Model,
    },
    Category {
        id: "forest",
        en: "Forest",
        ar: "غابة",
        source: Source::Model,
    },
    Category {
        id: "tree",
        en: "Tree",
        ar: "شجرة",
        source: Source::Model,
    },
    Category {
        id: "flower",
        en: "Flower",
        ar: "زهرة",
        source: Source::Model,
    },
    Category {
        id: "plant",
        en: "Plant",
        ar: "نبات",
        source: Source::Model,
    },
    Category {
        id: "garden",
        en: "Garden & Park",
        ar: "حديقة ومتنزه",
        source: Source::Model,
    },
    Category {
        id: "rain",
        en: "Rain",
        ar: "مطر",
        source: Source::Model,
    },
    Category {
        id: "city",
        en: "City",
        ar: "مدينة",
        source: Source::Model,
    },
    Category {
        id: "street",
        en: "Street",
        ar: "شارع",
        source: Source::Model,
    },
    Category {
        id: "building",
        en: "Building",
        ar: "مبنى",
        source: Source::Model,
    },
    Category {
        id: "architecture",
        en: "Architecture",
        ar: "عمارة",
        source: Source::Model,
    },
    Category {
        id: "bridge",
        en: "Bridge",
        ar: "جسر",
        source: Source::Model,
    },
    Category {
        id: "mosque",
        en: "Mosque",
        ar: "مسجد",
        source: Source::Model,
    },
    Category {
        id: "church",
        en: "Church",
        ar: "كنيسة",
        source: Source::Model,
    },
    Category {
        id: "castle",
        en: "Castle & Historic site",
        ar: "قلعة ومعلم تاريخي",
        source: Source::Model,
    },
    Category {
        id: "interior",
        en: "Interior",
        ar: "تصميم داخلي",
        source: Source::Model,
    },
    Category {
        id: "kitchen",
        en: "Kitchen",
        ar: "مطبخ",
        source: Source::Model,
    },
    Category {
        id: "bedroom",
        en: "Bedroom",
        ar: "غرفة نوم",
        source: Source::Model,
    },
    Category {
        id: "office",
        en: "Office & Workspace",
        ar: "مكتب ومكان عمل",
        source: Source::Model,
    },
    Category {
        id: "food",
        en: "Food",
        ar: "طعام",
        source: Source::Model,
    },
    Category {
        id: "drink",
        en: "Drink",
        ar: "مشروب",
        source: Source::Model,
    },
    Category {
        id: "coffee",
        en: "Coffee & Tea",
        ar: "قهوة وشاي",
        source: Source::Model,
    },
    Category {
        id: "dessert",
        en: "Dessert & Pastry",
        ar: "حلويات",
        source: Source::Model,
    },
    Category {
        id: "fruit",
        en: "Fruit",
        ar: "فاكهة",
        source: Source::Model,
    },
    Category {
        id: "restaurant",
        en: "Restaurant & Cafe",
        ar: "مطعم ومقهى",
        source: Source::Model,
    },
    Category {
        id: "cooking",
        en: "Cooking",
        ar: "طبخ",
        source: Source::Model,
    },
    Category {
        id: "car",
        en: "Car",
        ar: "سيارة",
        source: Source::Model,
    },
    Category {
        id: "bike",
        en: "Bicycle",
        ar: "دراجة",
        source: Source::Model,
    },
    Category {
        id: "motorcycle",
        en: "Motorcycle",
        ar: "دراجة نارية",
        source: Source::Model,
    },
    Category {
        id: "bus",
        en: "Bus",
        ar: "حافلة",
        source: Source::Model,
    },
    Category {
        id: "train",
        en: "Train",
        ar: "قطار",
        source: Source::Model,
    },
    Category {
        id: "plane",
        en: "Airplane",
        ar: "طائرة",
        source: Source::Model,
    },
    Category {
        id: "boat",
        en: "Boat & Ship",
        ar: "قارب وسفينة",
        source: Source::Model,
    },
    Category {
        id: "camping",
        en: "Camping & Hiking",
        ar: "تخييم وتنزه",
        source: Source::Model,
    },
    Category {
        id: "art",
        en: "Art & Painting",
        ar: "فن ولوحة",
        source: Source::Model,
    },
    Category {
        id: "sculpture",
        en: "Sculpture & Statue",
        ar: "تمثال ونحت",
        source: Source::Model,
    },
    Category {
        id: "museum",
        en: "Museum",
        ar: "متحف",
        source: Source::Model,
    },
    Category {
        id: "sport",
        en: "Sport & Fitness",
        ar: "رياضة ولياقة",
        source: Source::Model,
    },
    Category {
        id: "swimming",
        en: "Pool & Swimming",
        ar: "سباحة ومسبح",
        source: Source::Model,
    },
    Category {
        id: "music",
        en: "Music & Concert",
        ar: "موسيقى وحفل",
        source: Source::Model,
    },
    Category {
        id: "party",
        en: "Party & Celebration",
        ar: "حفلة واحتفال",
        source: Source::Model,
    },
    Category {
        id: "wedding",
        en: "Wedding",
        ar: "زفاف",
        source: Source::Model,
    },
    Category {
        id: "fireworks",
        en: "Fireworks",
        ar: "ألعاب نارية",
        source: Source::Model,
    },
    Category {
        id: "document",
        en: "Document & Text",
        ar: "مستند ونص",
        source: Source::Model,
    },
    Category {
        id: "receipt",
        en: "Receipt & Invoice",
        ar: "إيصال وفاتورة",
        source: Source::Model,
    },
    Category {
        id: "whiteboard",
        en: "Whiteboard & Notes",
        ar: "سبورة وملاحظات",
        source: Source::Model,
    },
    Category {
        id: "book",
        en: "Book",
        ar: "كتاب",
        source: Source::Model,
    },
    Category {
        id: "laptop",
        en: "Computer & Laptop",
        ar: "حاسوب",
        source: Source::Model,
    },
    Category {
        id: "phone",
        en: "Phone",
        ar: "هاتف",
        source: Source::Model,
    },
    Category {
        id: "camera",
        en: "Camera",
        ar: "كاميرا",
        source: Source::Model,
    },
    Category {
        id: "shopping",
        en: "Shop & Market",
        ar: "متجر وسوق",
        source: Source::Model,
    },
];

/// Looks up a category by exact id (`"cat"`).
pub fn by_id(id: &str) -> Option<&'static Category> {
    ALL.iter().find(|c| c.id == id)
}

/// Resolves a user-typed tag name (id, EN name, or AR name, case-insensitive and Arabic
/// diacritic-insensitive) to a category in [`ALL`].
pub fn resolve(name: &str) -> Option<&'static Category> {
    let q = name.trim();
    if q.is_empty() {
        return None;
    }
    let q_low = q.to_lowercase();
    let q_ar = strip_diacritics(&q_low);
    if let Some(c) = ALL.iter().find(|c| {
        c.id.eq_ignore_ascii_case(q)
            || c.en.eq_ignore_ascii_case(q)
            || c.ar == q
            || strip_diacritics(c.ar) == q_ar
    }) {
        return Some(c);
    }
    // Aliases for the two shared categories (JSON vs rule-table wording)
    match q_ar.as_str() {
        "screenshot & ui" | "لقطة شاشة" => by_id("screenshot"),
        "سيلفي" => by_id("selfie"),
        _ => None,
    }
}

fn strip_diacritics(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}'))
        .collect()
}

/// If `query` is a single `tag:<name>` search term that resolves to a category, returns it.
pub fn from_search(query: &str) -> Option<&'static Category> {
    let trimmed = query.trim();
    let rest = trimmed.strip_prefix("tag:")?;
    let inner = rest
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(rest);
    if inner.contains('"') || (!rest.starts_with('"') && rest.split_whitespace().count() > 1) {
        return None;
    }
    resolve(inner)
}

const SCREENSHOT_NAMES: &[&str] = &[
    "screenshot",
    "screen shot",
    "screen_shot",
    "scrnshot",
    "bildschirmfoto",
    "captura de pantalla",
    "снимок экрана",
    "لقطة شاشة",
    "لقطة_شاشة",
];

/// Screenshot rule (`docs/specs/tagging.md`): photo, no `Make`/`Model`/`LensModel`, AND name /
/// EXIF `UserComment = "Screenshot"` / PNG with known screen size.
pub fn is_screenshot(
    is_image: bool,
    is_png: bool,
    size: Option<(u32, u32)>,
    has_camera_or_lens: bool,
    file_name: &str,
    user_comment: Option<&str>,
) -> bool {
    if !is_image || has_camera_or_lens {
        return false;
    }
    if user_comment.is_some_and(|u| u.trim().eq_ignore_ascii_case("screenshot")) {
        return true;
    }
    if is_png
        && let Some((w, h)) = size
        && screens::is_screen_size(w, h)
    {
        return true;
    }
    let low = file_name.to_lowercase();
    if SCREENSHOT_NAMES.iter().any(|p| low.contains(p)) {
        return true;
    }
    // `capture d.écran` (any single separator character between `d` and `écran`)
    let mut start = 0;
    while let Some(rel) = low[start..].find("capture d") {
        let after = &low[start + rel + "capture d".len()..];
        let mut chars = after.chars();
        if chars.next().is_some() && chars.as_str().starts_with("écran") {
            return true;
        }
        start += rel + 1;
    }
    false
}

const RECORDING_NAMES: &[&str] = &[
    "screen recording",
    "screen_recording",
    "screen-recording",
    "screenrecording",
    "screenrecorder",
    "screen_record",
    "screencast",
    "تسجيل الشاشة",
];

/// Whether a video's file name says it records a screen (there is no other fact to go by).
pub fn is_screen_recording(file_name: &str) -> bool {
    let low = file_name.to_lowercase();
    RECORDING_NAMES.iter().any(|p| low.contains(p))
}

/// Selfie rule (`docs/specs/tagging.md`): photo whose EXIF `LensModel` contains "front" (any case)
/// or whose file name contains "selfie" (any case).
pub fn is_selfie(is_image: bool, lens: Option<&str>, file_name: &str) -> bool {
    if !is_image {
        return false;
    }
    lens.is_some_and(|l| l.to_ascii_lowercase().contains("front"))
        || file_name.to_lowercase().contains("selfie")
}

/// All rule categories an asset belongs to given its catalog facts.
pub fn rule_categories_for(
    kind: Kind,
    size: Option<(u32, u32)>,
    is_screenshot_flag: bool,
    is_selfie_flag: bool,
    is_burst_flag: bool,
) -> Vec<&'static Category> {
    let mut out = Vec::new();
    if let Some((w, h)) = size
        && w > 0
        && h > 0
    {
        let (wf, hf) = (f64::from(w), f64::from(h));
        if matches!(kind, Kind::Image | Kind::Video) && wf / hf >= 2.2 && wf / hf < PANORAMA {
            out.push(&ALL[0]); // ultrawide
        }
        if kind == Kind::Image && (wf >= PANORAMA * hf || hf >= PANORAMA * wf) {
            out.push(&ALL[1]); // panorama
        }
        // (a film's size is a search word too: `4K`, `8K`; photos are asked, not stored)
        if kind == Kind::Video && w.max(h) >= class("4k") {
            out.extend(by_id(if w.max(h) >= class("8k") {
                "res_8k"
            } else {
                "res_4k"
            }));
        }
    }
    if kind == Kind::Image && is_screenshot_flag {
        out.push(&ALL[3]); // screenshot
    }
    if kind == Kind::Image && is_selfie_flag {
        out.push(&ALL[4]); // selfie
    }
    if kind == Kind::Image && is_burst_flag {
        out.push(&ALL[5]); // burst
    }
    out
}

#[cfg(test)]
#[path = "categories_tests.rs"]
mod tests;
