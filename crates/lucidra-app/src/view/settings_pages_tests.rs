// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/settings-pages.md: General, Shortcuts, Network & privacy, About.
use super::*;
use crate::app::{Modal, SettingsPage, State};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;

fn page(p: SettingsPage) -> State {
    let mut st = State::new(Settings::default());
    let _ = st.update(Message::OpenSettings);
    let _ = st.update(Message::SettingsPage(p));
    st
}

fn words(st: &State) -> Vec<String> {
    shot::texts(crate::view::view(st))
}

fn has(words: &[String], what: &str) -> bool {
    words.iter().any(|w| w.contains(what))
}

/// AC-SET-1: the start page is the last page by default; off, a launch starts on the Timeline.
#[test]
fn ac_set_1_start_page_follows_the_switch() {
    let mut settings = Settings::default();
    assert!(settings.general.start_last, "the last page is the default");
    settings.last_route = crate::route::Route::Videos.id().to_string();
    let last = State::new(settings.clone());
    assert_eq!(last.route(), crate::route::Route::Videos);
    settings.general.start_last = false;
    let timeline = State::new(settings);
    assert_eq!(timeline.route(), crate::route::Route::Timeline);
    // the page's control sets it
    let mut st = page(SettingsPage::General);
    let _ = st.update(Message::StartLast(false));
    assert!(!st.settings.general.start_last);
    assert!(has(&words(&st), crate::i18n::s().start_page));
}

/// AC-SET-2: General's Help row opens the shortcut sheet.
#[test]
fn ac_set_2_general_opens_the_shortcut_sheet() {
    let mut st = page(SettingsPage::General);
    assert!(has(&words(&st), crate::i18n::s().open_shortcuts));
    let _ = st.update(Message::ToggleShortcuts);
    assert_eq!(st.modal, Modal::Shortcuts);
}

/// AC-SET-3: the Shortcuts page shows every row of the sheet's own data, in both directions.
#[test]
fn ac_set_3_shortcuts_page_reads_the_shared_sheet() {
    let s = crate::i18n::s();
    let st = page(SettingsPage::Shortcuts);
    let shown = words(&st);
    for r in crate::view::shortcuts::SHEET.iter() {
        assert!(has(&shown, (r.label)(s)), "missing {}", (r.label)(s));
        for k in r.keys(false) {
            assert!(has(&shown, k), "missing key {k}");
        }
    }
    // (the groups' heads)
    for head in [s.settings_general, s.settings_viewer, s.settings_player] {
        assert!(has(&shown, head));
    }
}

/// AC-SET-4: the Settings search finds a shortcut by its label, opens the page and marks the row.
#[test]
fn ac_set_4_search_finds_a_shortcut() {
    use crate::settings_search::{Spot, find};
    let s = crate::i18n::s();
    let en = crate::i18n::LANGUAGES[0].strings;
    let mut hits = Vec::new();
    let label = s.k_v_zen;
    find(label, s, en, &mut hits);
    let found: Vec<_> = hits
        .iter()
        .map(|i| crate::settings_search::entry(*i as usize))
        .collect();
    let at = found
        .iter()
        .find(|e| matches!(e.spot, Spot::Shortcut(_)) && (e.title)(s) == label)
        .expect("the shortcut is a search hit");
    assert_eq!(at.page, SettingsPage::Shortcuts);
    // every sheet row is in the index, once
    assert_eq!(
        crate::settings_search::SHORTCUTS.len(),
        crate::view::shortcuts::SHEET.len()
    );
}

/// AC-SET-5: the page says there is no account and no telemetry, lists what runs here, and Clear
/// forgets the resume positions.
#[test]
fn ac_set_5_network_page_says_what_is_kept() {
    let s = crate::i18n::s();
    let mut st = page(SettingsPage::Network);
    st.settings.video.remember("/a/b.mkv", Some(12.0));
    let shown = words(&st);
    for w in [
        s.net_banner_t,
        s.net_banner_d,
        s.net_local,
        s.sec_kept,
        // (the model download is the one network feature: its row, not the "none" line)
        s.net_model_name,
    ] {
        assert!(has(&shown, w), "missing {w}");
    }
    let _ = st.update(Message::ClearResume);
    assert!(st.settings.video.resume.is_empty());
}

/// AC-SET-6: the page lists exactly the network features, and each is off by default (the
/// dependency check is in `network_tests`).
#[test]
fn ac_set_6_network_page_lists_every_feature() {
    let s = crate::i18n::s();
    let st = page(SettingsPage::Network);
    let shown = words(&st);
    for f in &crate::network::FEATURES {
        assert!(has(&shown, (f.name)(s)));
        assert_eq!((f.on)(&st.settings), f.default_on);
    }
}

/// AC-SET-7 / AC-ABOUT-1 / AC-ABOUT-3: About shows the card (name, tagline, version, build, licence
/// id, the three links, the creator) and no text of its own: Licence and Credits are links that open
/// `LICENSE` and `CREDITS.md` on GitHub in the browser (both files are in the repo); nothing is
/// fetched by drawing the page.
#[test]
fn ac_about_1_card_and_ac_about_3_links_open_the_browser() {
    let s = crate::i18n::s();
    let mut st = page(SettingsPage::About);
    st.build_id = "abc1234";
    let shown = words(&st);
    for w in [
        s.app_name,
        s.about_tagline,
        &format!("Version {}", env!("CARGO_PKG_VERSION")),
        "Build abc1234",
        "GPL-3.0",
        s.about_source,
        s.about_licence_link,
        s.about_credits,
        "Amer Alreyahi",
        "Solution Architect",
        "GitHub",
    ] {
        assert!(has(&shown, w), "missing {w}: {shown:?}");
    }
    assert_eq!(
        s.about_tagline,
        "A fast, private home for your photos, videos and music."
    );
    assert!(!has(&shown, "GPL-3.0-or-later"), "the pill says GPL-3.0");
    assert!(!has(&shown, "Report an issue") && !has(&shown, "Privacy"));
    assert!(
        !has(&shown, "GNU GENERAL PUBLIC LICENSE"),
        "no in-page text"
    );
    assert!(!has(&shown, "libjpeg-turbo"), "no in-page credits list");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (url, file) in [
        (about_page::LICENCE_URL, "LICENSE"),
        (about_page::CREDITS_URL, "CREDITS.md"),
    ] {
        assert_eq!(url, format!("{}/blob/main/{file}", about_page::REPO));
        assert!(root.join(file).is_file(), "{file} is in the repo");
    }
}

/// AC-ABOUT-3: a search hit on the licence or the credits just opens the About page.
#[test]
fn ac_about_3_a_search_hit_opens_the_page() {
    for query in ["gpl copyright", "third party libraries"] {
        let mut st = page(SettingsPage::Network);
        let _ = st.update(Message::SettingsSearch(query.into()));
        let _ = st.update(Message::SettingsSearchPick(0));
        assert!(
            matches!(st.modal, crate::app::Modal::Settings(SettingsPage::About)),
            "{query}"
        );
    }
}

/// AC-ABOUT-4: the links are the repository and the owner's profile (opened by a click only).
#[test]
fn ac_about_4_links() {
    assert!(about_page::REPO.starts_with("https://github.com/"));
    assert_eq!(about_page::PROFILE, "https://github.com/AmerAlreyahi");
}

/// AC-ABOUT-5: the photo is bundled round at 96 and 192 px, small, and picked by the screen's scale.
#[test]
fn ac_about_5_avatar_is_bundled_round_and_small() {
    for (side, png) in [
        (96, &include_bytes!("../../assets/avatar-96.png")[..]),
        (192, &include_bytes!("../../assets/avatar-192.png")[..]),
    ] {
        assert!(png.len() < 80_000, "{side}: {} bytes", png.len());
        let (w, h, px) = lucidra_kit::logo::try_decode(png).expect("a plain RGBA PNG");
        assert_eq!((w, h), (side, side));
        assert_eq!(px[3], 0, "{side}: the corner is clear (round)");
        let mid = ((side / 2 * side + side / 2) * 4) as usize;
        assert_eq!(px[mid + 3], 255, "{side}: the middle is the photo");
    }
    let id = |scale| about_page::avatar(scale).id();
    assert_eq!(id(1.0), id(2.0), "36 px at 2x is 72 px: the 96 px one");
    assert_ne!(id(2.0), id(3.0), "108 px wanted: the 192 px one");
}

/// AC-SET-8: `CREDITS.md` lists every direct dependency of the workspace's crates, with the
/// licence Cargo has for it (run `python3 scripts/third-party.py` when this fails).
#[test]
fn ac_set_8_credits_file_is_current() {
    let meta = crate::network::tests::cargo_metadata();
    let want = crate::network::tests::direct_dependencies(&meta);
    let credits = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../CREDITS.md"));
    let libs: Vec<(&str, &str)> = credits
        .lines()
        .filter_map(|l| l.strip_prefix("| `")?.split_once("` | "))
        .map(|(n, l)| (n, l.trim_end_matches(" |")))
        .collect();
    let have: std::collections::BTreeSet<String> =
        libs.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(have, want, "CREDITS.md is out of date");
    assert!(libs.iter().any(|&(n, l)| n == "iced" && l == "MIT"));
    assert!(libs.iter().all(|(_, l)| !l.trim().is_empty()));
}
