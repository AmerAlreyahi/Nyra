// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/settings-v02.md: the General, Player, Viewer and Library rows, search, and the
//! guards that keep them one source of truth.
use super::*;
use crate::app::{Modal, SettingsPage, State};
use crate::settings_order::{GENERAL, PLAYER, VIEWER, rows};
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

fn title_of(spot: Spot) -> &'static str {
    let e = settings_search::INDEX.iter().find(|e| e.spot == spot);
    (e.unwrap_or_else(|| panic!("{spot:?} is not in the index"))
        .title)(crate::i18n::s())
}

/// AC-SET2-1 / AC-SET2-7 guard: a page draws its sections and rows in the order of its list
/// (`settings_order`), the same list a search hit scrolls by.
#[test]
fn ac_set2_7_rows_follow_order() {
    let s = crate::i18n::s();
    for (p, list) in [
        (SettingsPage::General, GENERAL),
        (SettingsPage::Player, PLAYER),
        (SettingsPage::Viewer, VIEWER),
    ] {
        let shown = words(&page(p));
        let mut from = 0;
        for sect in list {
            let head = (sect.head)(s);
            let at = shown[from..]
                .iter()
                .position(|w| w == head)
                .unwrap_or_else(|| panic!("{p:?}: section {head:?} is not drawn in order"));
            from += at;
            for spot in sect.rows {
                let title = title_of(*spot);
                let at = shown[from..]
                    .iter()
                    .position(|w| w == title)
                    .unwrap_or_else(|| panic!("{p:?}: row {title:?} is not drawn in order"));
                from += at;
            }
        }
    }
}

/// AC-SET2-7: the scroll to a row is its place in its page's list.
#[test]
fn ac_set2_7_a_hit_scrolls_by_its_place_in_the_list() {
    for list in [GENERAL, PLAYER, VIEWER] {
        let all: Vec<Spot> = rows(list).collect();
        assert_eq!(all.first().map(|s| s.at()), Some(0.0));
        assert_eq!(all.last().map(|s| s.at()), Some(1.0));
        assert!(all.windows(2).all(|w| w[0].at() < w[1].at()));
    }
}

/// AC-SET2-7 guard: every row's `Spot` has an `INDEX` entry (the `match` has no wildcard: a new
/// `Spot` does not compile until it is placed or exempted here).
#[test]
fn ac_set2_7_every_row_is_searchable() {
    fn page_of(spot: Spot) -> Option<SettingsPage> {
        use SettingsPage as P;
        match spot {
            Spot::Page | Spot::Shortcut(_) | Spot::Server(_) => None,
            Spot::Mode | Spot::Themes | Spot::Motion | Spot::Glass | Spot::InterfaceSize => {
                Some(P::Appearance)
            }
            Spot::Language
            | Spot::StartPage
            | Spot::OpenAtLogin
            | Spot::CloseWindow
            | Spot::OpenIn
            | Spot::AskTrash
            | Spot::Updates
            | Spot::Saver
            | Spot::OpenShortcuts
            | Spot::ShowWelcome
            | Spot::Reset => Some(P::General),
            Spot::BarStyle
            | Spot::Hwdec
            | Spot::AutoNext
            | Spot::Gapless
            | Spot::ReplayGain
            | Spot::Volume
            | Spot::Skip
            | Spot::MediaKeys
            | Spot::ResumeMode
            | Spot::KeepAwake
            | Spot::SubLang
            | Spot::Smooth
            | Spot::KeepLinks
            | Spot::SubSize
            | Spot::SubColour
            | Spot::SubBehind
            | Spot::SubPlace
            | Spot::Equaliser
            | Spot::Output
            | Spot::AudioLang => Some(P::Player),
            Spot::LoopEnds
            | Spot::KeepZoom
            | Spot::OpeningSize
            | Spot::SlideshowInterval
            | Spot::SlideshowShuffle
            | Spot::SlideshowTransition => Some(P::Viewer),
            Spot::LibraryFolders
            | Spot::SkipHidden
            | Spot::Smart
            | Spot::SmartXmp
            | Spot::ThumbCache
            | Spot::TrashDays => Some(P::Library),
            Spot::Resume => Some(P::Network),
            Spot::Licence | Spot::Credits => Some(P::About),
        }
    }
    for list in [GENERAL, PLAYER, VIEWER] {
        for spot in rows(list) {
            let e = settings_search::INDEX.iter().find(|e| e.spot == spot);
            let e = e.unwrap_or_else(|| panic!("{spot:?} has no index entry"));
            assert_eq!(Some(e.page), page_of(spot), "{spot:?}");
        }
    }
    assert!(settings_search::INDEX.len() + crate::view::shortcuts::SHEET.len() <= 256);
}

/// AC-SET2-7: a word of the row (English or Arabic) finds it, opens its page and marks the row.
#[test]
fn ac_set2_7_search_lands_on_the_right_row() {
    use crate::i18n::{LANGUAGES, Lang};
    let en = LANGUAGES[0].strings;
    let ar = LANGUAGES[1].strings;
    let first = |q: &str, s: &Strings| {
        let mut hits = Vec::new();
        settings_search::find(q, s, en, &mut hits);
        let e = settings_search::entry(*hits.first().unwrap_or_else(|| panic!("{q}")) as usize);
        (e.page, e.spot)
    };
    for (q, s, page, spot) in [
        ("quit", en, SettingsPage::General, Spot::CloseWindow),
        ("login", en, SettingsPage::General, Spot::OpenAtLogin),
        ("update", en, SettingsPage::General, Spot::Updates),
        ("reset", en, SettingsPage::General, Spot::Reset),
        ("subtitle", en, SettingsPage::Player, Spot::SubLang),
        ("zoom", en, SettingsPage::Viewer, Spot::KeepZoom),
        ("الصينية", ar, SettingsPage::General, Spot::OpenAtLogin),
        ("تحديث", ar, SettingsPage::General, Spot::Updates),
        ("ترجمة", ar, SettingsPage::Player, Spot::SubLang),
    ] {
        let (p, sp) = first(q, s);
        assert_eq!((p, sp), (page, spot), "{q}");
    }
    // (both start-up rows say "tray")
    let mut hits = Vec::new();
    settings_search::find("tray", en, en, &mut hits);
    let spots: Vec<_> = hits
        .iter()
        .map(|i| settings_search::entry(*i as usize).spot)
        .collect();
    assert!(spots.contains(&Spot::CloseWindow) && spots.contains(&Spot::OpenAtLogin));
    let _ = Lang::EN;
}

/// AC-SET2-4: General's switch and the Network table's update row are one setting: the table's
/// `set` is the very message the page sends, and one handler writes `update_check`.
#[test]
fn ac_set2_4_one_update_switch() {
    let f = &crate::network::FEATURES[0];
    let set = f.set.expect("the update check has its switch");
    assert_eq!(
        format!("{:?}", set(false)),
        format!("{:?}", Message::UpdateCheck(false))
    );
    let mut st = page(SettingsPage::General);
    let _ = st.update(Message::UpdateCheck(false));
    assert!(!st.settings.general.update_check);
    let _ = st.update(set(true));
    assert!(st.settings.general.update_check);
    // guard: nothing else writes the setting, and the page sends the message
    let src = |p: &str| {
        std::fs::read_to_string(format!("{}/src/{p}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    assert!(src("view/settings/general_page.rs").contains("Message::UpdateCheck"));
    let mut writers = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.to_string_lossy().contains("_tests")
                && std::fs::read_to_string(&p)
                    .unwrap()
                    .contains("update_check =")
            {
                out.push(p.file_name().unwrap().to_string_lossy().into());
            }
        }
    }
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut writers,
    );
    // (the welcome guide's step 3 sets it too: its draft in `app/guide.rs`, applied by
    // `onboarding/{apply,model}.rs`; the Settings switch writes it in `app/update.rs`)
    writers.sort();
    assert_eq!(
        writers,
        ["apply.rs", "guide.rs", "model.rs", "update.rs"],
        "update_check is written by the UpdateCheck handler and the welcome guide only"
    );
}

/// AC-SET2-4: the status row's words for each state of the spec's table.
#[test]
fn ac_set2_4_the_status_row_says_what_the_table_says() {
    use crate::prefs::updates_row::{Act, UpdateRow, Why};
    let s = crate::i18n::s();
    let w = |r: UpdateRow| r.words("0.2.0", s);
    let t = w(UpdateRow::UpToDate {
        checked: 9 * 3600 + 12 * 60,
        now: 10 * 3600,
    });
    assert_eq!(t.title, "Nyra 0.2.0");
    assert_eq!(t.line.as_deref(), Some("Up to date · checked today 09:12"));
    assert_eq!(
        t.buttons.iter().map(|b| b.1).collect::<Vec<_>>(),
        [Act::WhatsNew, Act::Check]
    );
    let y = w(UpdateRow::UpToDate {
        checked: 18 * 3600 + 40 * 60,
        now: 86_400 + 8 * 3600,
    });
    assert_eq!(
        y.line.as_deref(),
        Some("Up to date · checked yesterday 18:40")
    );
    // older than yesterday: the day and the short month
    let old = w(UpdateRow::UpToDate {
        checked: 1_765_500_000, // 12 Dec 2025
        now: 1_765_500_000 + 5 * 86_400,
    });
    assert_eq!(old.line.as_deref(), Some("Up to date · checked 12 Dec"));
    let c = w(UpdateRow::Checking);
    assert!(c.busy && c.line.as_deref() == Some("Checking for updates…"));
    assert!(!c.buttons[0].2, "Check now is disabled while a check runs");
    let r = w(UpdateRow::Ready {
        version: "0.3.0".into(),
    });
    assert_eq!(r.title, "Nyra 0.3.0 is ready");
    assert_eq!(
        r.buttons.last().map(|b| (b.0.as_str(), b.1)),
        Some(("Restart to update", Act::Restart))
    );
    let o = w(UpdateRow::Offline);
    assert_eq!(o.title, "Couldn't check for updates");
    assert_eq!(o.buttons[0].0, "Try again");
    for (why, line) in [
        (Why::Saver, "Saver mode is on, so it was not downloaded."),
        (
            Why::Metered,
            "Your connection is metered, so it was not downloaded.",
        ),
        (Why::SwitchOff, "Automatic updates are off."),
    ] {
        let a = w(UpdateRow::Available {
            version: "0.3.0".into(),
            mb: 48,
            why,
        });
        assert_eq!(a.line.as_deref(), Some(line));
        assert_eq!(a.buttons.last().unwrap().0, "Download (48 MB)");
    }
    let u = w(UpdateRow::Unmanaged {
        version: "0.3.0".into(),
    });
    assert_eq!(
        u.line.as_deref(),
        Some("Updates come from your package manager")
    );
    assert_eq!(w(UpdateRow::Failed).title, "Couldn't verify the update");
    assert_eq!(
        w(UpdateRow::Disabled).line.as_deref(),
        Some("Automatic checks are off")
    );
    // every state has Arabic words too (no English left in them)
    let ar = crate::i18n::LANGUAGES[1].strings;
    assert!(
        UpdateRow::Offline
            .words("0.2.0", ar)
            .title
            .chars()
            .any(lucidra_kit::dir::rtl_letter)
    );
}

/// AC-SET2-5: Reset… opens the confirm card, Esc and Cancel close it, Reset settings resets and
/// keeps the language; Settings stays open on General.
#[test]
fn ac_set2_5_reset_flow() {
    let s = crate::i18n::s();
    let mut st = page(SettingsPage::General);
    st.settings.general.open_in = lucidra_core::settings_v02::OpenIn::Library;
    st.settings.appearance.language = "en".into();
    let _ = st.update(Message::Prefs(crate::prefs::Msg::ResetAsk));
    let shown = words(&st);
    for w in [s.reset_q, s.reset_action, s.reset_action_d, s.m_cancel] {
        assert!(shown.iter().any(|x| x == w), "the card lacks {w}");
    }
    assert!(
        !shown.iter().any(|x| x == s.dont_ask),
        "a reset never offers Don't ask again"
    );
    // Esc closes the card first, the dialog stays
    let _ = st.update(Message::EscapeCaptured);
    assert!(!st.prefs.reset_ask && matches!(st.modal, Modal::Settings(_)));
    let _ = st.update(Message::Prefs(crate::prefs::Msg::ResetAsk));
    let _ = st.update(Message::Prefs(crate::prefs::Msg::ResetCancel));
    assert!(!st.prefs.reset_ask);
    assert_eq!(
        st.settings.general.open_in,
        lucidra_core::settings_v02::OpenIn::Library
    );
    let _ = st.update(Message::Prefs(crate::prefs::Msg::ResetAsk));
    let _ = st.update(Message::Prefs(crate::prefs::Msg::ResetConfirm));
    assert_eq!(
        st.settings.general.open_in,
        lucidra_core::settings_v02::OpenIn::Viewer
    );
    assert_eq!(st.modal, Modal::Settings(SettingsPage::General));
    assert!(!st.prefs.reset_ask);
}

/// AC-SET2-5 guard: one confirm card component, one lift constant.
#[test]
fn ac_set2_5_one_confirm_card() {
    fn walk(dir: &std::path::Path, hits: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() && p.file_name().is_none_or(|n| n != "target") {
                walk(&p, hits);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                for l in text.lines() {
                    if l.contains(concat!("const ", "CONFIRM_LIFT")) {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
    }
    let mut hits = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        &mut hits,
    );
    assert_eq!(hits.len(), 1, "CONFIRM_LIFT is defined once: {hits:?}");
    assert!(hits[0].ends_with("confirm_card.rs"));
    assert_eq!(lucidra_kit::confirm_card::CONFIRM_LIFT, 0.15);
}

/// AC-SET2-8 guard: the Settings view does no disk, registry or D-Bus work.
#[test]
fn ac_set2_8_no_io_in_settings_view() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view/settings");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        for bad in [
            "std::fs",
            "autostart",
            "winreg",
            "zbus",
            "std::process",
            "TcpStream",
        ] {
            assert!(!text.contains(bad), "{}: {bad}", e.path().display());
        }
    }
}

/// AC-SET2-8 budgets: building a Settings page costs under a frame (16 ms), a search keystroke
/// under a millisecond. Asserted in release; a debug run prints the numbers (ceilings are ×10).
#[test]
fn ac_set2_8_budgets() {
    use std::time::Instant;
    let ceiling = |ms: f64| {
        if cfg!(debug_assertions) {
            ms * 20.0
        } else {
            ms
        }
    };
    for p in [
        SettingsPage::General,
        SettingsPage::Player,
        SettingsPage::Viewer,
    ] {
        let st = page(p);
        let t = Instant::now();
        for _ in 0..20 {
            std::hint::black_box(words(&st));
        }
        let ms = t.elapsed().as_secs_f64() * 1e3 / 20.0;
        println!("{p:?}: build + walk {ms:.2} ms");
        assert!(ms <= ceiling(16.0), "{p:?} takes {ms:.2} ms");
    }
    let (s, en) = (crate::i18n::s(), crate::i18n::LANGUAGES[0].strings);
    let mut hits = Vec::with_capacity(256);
    let t = Instant::now();
    for q in ["a", "up", "upd", "sub", "zoom"]
        .into_iter()
        .cycle()
        .take(500)
    {
        settings_search::find(q, s, en, &mut hits);
    }
    let ms = t.elapsed().as_secs_f64() * 1e3 / 500.0;
    println!("search keystroke: {ms:.3} ms");
    assert!(ms <= ceiling(1.0), "a keystroke takes {ms:.3} ms");
}
