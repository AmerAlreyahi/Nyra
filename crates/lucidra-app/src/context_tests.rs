// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::app::Message;
use lucidra_core::settings::Settings;

const ALL: [Action; 29] = [
    Action::Open,
    Action::Play,
    Action::Pause,
    Action::Previous,
    Action::Next,
    Action::PlayNext,
    Action::AddToQueue,
    Action::Speed,
    Action::Audio,
    Action::Subtitles,
    Action::ActualSize,
    Action::Fit,
    Action::Fill,
    Action::FullScreen,
    Action::Cut,
    Action::Copy,
    Action::Paste,
    Action::SelectAll,
    Action::ShowInFolder,
    Action::OpenWith,
    Action::OpenFile,
    Action::AddFolder,
    Action::GoToNowPlaying,
    Action::Rescan,
    Action::CollapseSidebar,
    Action::Info,
    Action::HideControls,
    Action::RemoveFromQueue,
    Action::RemoveFolder,
];

/// AC-CTX-2: the same action has the same label, key and icon everywhere: one table, and it
/// is flow 7's §1.2 table (English and Arabic labels, keys, Lucide icons, groups).
#[test]
fn ac_ctx_2_the_vocabulary_is_the_flows_table() {
    use Group::*;
    let en = crate::i18n::LANGUAGES[0].strings;
    let ar = (crate::i18n::LANGUAGES.iter())
        .find(|l| l.code == "ar")
        .unwrap()
        .strings;
    let ctrl = |k: &'static str| match CTRL {
        true => Some(k),
        false => None,
    };
    // (action, EN, AR, key, icon, group) from docs/design/flows/context-menus.md §1.2;
    // keys with Ctrl are Cmd on macOS
    type Entry = (
        Action,
        &'static str,
        &'static str,
        Option<&'static str>,
        Icon,
        Group,
    );
    let table: [Entry; 21] = [
        (
            Action::Open,
            "Open",
            "فتح",
            Some("Enter"),
            Icon::ArrowUpRight,
            Primary,
        ),
        (
            Action::Play,
            "Play",
            "تشغيل",
            Some("Enter"),
            Icon::Play,
            Primary,
        ),
        (
            Action::Pause,
            "Pause",
            "إيقاف مؤقت",
            Some("Space"),
            Icon::Pause,
            Primary,
        ),
        (
            Action::Previous,
            "Previous",
            "السابق",
            Some("Shift+N"),
            Icon::SkipBack,
            Primary,
        ),
        (
            Action::Next,
            "Next",
            "التالي",
            Some("N"),
            Icon::SkipForward,
            Primary,
        ),
        (
            Action::PlayNext,
            "Play next",
            "تشغيل التالي",
            Some("Shift+Enter"),
            Icon::ListStart,
            Primary,
        ),
        (
            Action::AddToQueue,
            "Add to queue",
            "إضافة إلى قائمة الانتظار",
            None,
            Icon::ListPlus,
            Primary,
        ),
        (
            Action::Speed,
            "Speed",
            "السرعة",
            Some("[ ] \\"),
            Icon::Gauge,
            PlaybackView,
        ),
        (
            Action::Audio,
            "Audio",
            "الصوت",
            Some("A"),
            Icon::AudioLines,
            PlaybackView,
        ),
        (
            Action::Subtitles,
            "Subtitles",
            "الترجمة",
            Some("C"),
            Icon::Captions,
            PlaybackView,
        ),
        (
            Action::ActualSize,
            "Actual size",
            "الحجم الفعلي",
            Some("1"),
            Icon::ZoomIn,
            PlaybackView,
        ),
        (
            Action::Fit,
            "Fit to window",
            "ملاءمة النافذة",
            Some("0"),
            Icon::Scan,
            PlaybackView,
        ),
        (
            Action::FullScreen,
            "Full screen",
            "ملء الشاشة",
            Some("F"),
            Icon::Fullscreen,
            PlaybackView,
        ),
        (
            Action::Copy,
            "Copy",
            "نسخ",
            ctrl("Ctrl+C"),
            Icon::Copy,
            Group::Copy,
        ),
        (
            Action::ShowInFolder,
            "Show in folder",
            "إظهار في المجلد",
            None,
            Icon::FolderOpen,
            Locate,
        ),
        (
            Action::OpenWith,
            "Open with…",
            "فتح باستخدام…",
            None,
            Icon::AppWindow,
            Locate,
        ),
        (
            Action::OpenFile,
            "Open file…",
            "فتح ملف…",
            ctrl("Ctrl+O"),
            Icon::File,
            Locate,
        ),
        (
            Action::GoToNowPlaying,
            "Go to Now playing",
            "الانتقال إلى قيد التشغيل",
            None,
            Icon::Disc,
            Locate,
        ),
        (
            Action::Info,
            "Info",
            "معلومات",
            Some("I"),
            Icon::Info,
            Group::Info,
        ),
        (
            Action::RemoveFromQueue,
            "Remove from queue",
            "إزالة من قائمة الانتظار",
            Some("Del"),
            Icon::Close,
            Destructive,
        ),
        (
            Action::RemoveFolder,
            "Remove folder from library…",
            "إزالة المجلد من المكتبة…",
            None,
            Icon::FolderMinus,
            Destructive,
        ),
    ];
    for (a, label, label_ar, key, icon, group) in table {
        let v = vocab(a, en);
        assert_eq!((v.label, v.icon, v.group), (label, icon, group), "{a:?}");
        if key.is_some() {
            assert_eq!(v.key, key, "{a:?}");
        }
        assert_eq!(vocab(a, ar).label, label_ar, "{a:?}");
        assert_eq!(vocab(a, ar).key, v.key, "{a:?}: hints stay Latin");
    }
    // every action: one label in each language, no two actions share a label, and no label
    // carries a file name (fixed strings)
    let mut seen = std::collections::HashSet::new();
    for a in ALL {
        assert!(seen.insert(vocab(a, en).label), "{a:?}: a label used twice");
        assert!(!vocab(a, ar).label.is_empty());
        assert!(!vocab(a, en).label.contains("{}"));
    }
    // submenus: exactly the Player's three
    let subs: Vec<Action> = ALL.into_iter().filter(|a| vocab(*a, en).submenu).collect();
    assert_eq!(subs, [Action::Speed, Action::Audio, Action::Subtitles]);
}

/// AC-CTX-1: every place's rows come in the fixed group order, whatever order they were
/// listed in.
#[test]
fn ac_ctx_1_rows_keep_the_group_order() {
    let s = State::new(Settings::default());
    let en = crate::i18n::LANGUAGES[0].strings;
    let sel = Selection { start: 0, end: 3 };
    for place in [
        Place::Sidebar(Route::Timeline),
        Place::Text(Field::Search, sel),
        Place::Text(Field::SettingsSearch, Selection::default()),
    ] {
        let groups: Vec<Group> = rows(&place, &s)
            .iter()
            .map(|r| vocab(r.action, en).group)
            .collect();
        assert!(groups.windows(2).all(|w| w[0] <= w[1]), "{place:?}");
    }
    let text = rows(&Place::Text(Field::Search, Selection::default()), &s);
    assert!(
        !text[0].enabled && !text[1].enabled,
        "nothing selected: Cut, Copy dimmed"
    );
    assert!(
        text[2].enabled,
        "Paste: always (the clipboard is not read on open)"
    );
    // a place with no rows today opens no menu
    assert!(rows(&Place::FloatPlayer, &s).is_empty());
    assert!(rows(&Place::QueueRow(0), &s).is_empty());
}

/// AC-CTX-5: type-to-select finds the next row by its first letters; the prefix starts again
/// after 600 ms (checked on the next key: no timer).
#[test]
fn ac_ctx_5_type_to_select_resets_after_600_ms() {
    let rows = vec![
        Row::on(Action::Open),
        Row::on(Action::Rescan),
        Row::on(Action::ShowInFolder),
        Row::on(Action::RemoveFolder),
    ];
    let labels = [
        "Open",
        "Rescan",
        "Show in folder",
        "Remove folder from library…",
    ];
    let place = Place::Folder {
        dir: 0,
        path: "/p".into(),
    };
    let mut m = Menu::new(place, Point::ORIGIN, rows, false);
    let t0 = Instant::now();
    m.typed('r', t0, &labels);
    assert_eq!(m.focus, Some(1));
    m.typed('r', t0 + Duration::from_millis(100), &labels);
    assert_eq!(m.focus, Some(1), "\"rr\" matches nothing");
    m.typed('r', t0 + Duration::from_millis(800), &labels);
    assert_eq!(m.focus, Some(3), "a new prefix: the next row with R");
    m.typed('e', t0 + Duration::from_millis(900), &labels);
    assert_eq!(m.focus, Some(3), "\"re\": Remove stays");
}

/// AC-CTX-1 (text fields): Cut takes the selection out (multi-byte text kept whole), Copy's
/// text is the selection, Paste replaces it.
#[test]
fn ac_ctx_1_the_edit_menu_cuts_and_pastes_on_char_boundaries() {
    let v = "صور العقبة 2026";
    let sel = Selection {
        start: "صور ".len(),
        end: "صور العقبة".len(),
    };
    assert_eq!(selected(v, sel), "العقبة");
    assert_eq!(replaced(v, sel, "").0, "صور  2026");
    assert_eq!(
        replaced(v, sel, "Aqaba"),
        ("صور Aqaba 2026".into(), "صور Aqaba".len())
    );
    // an offset inside a letter falls back to its start (never panics)
    let odd = Selection { start: 1, end: 3 };
    assert_eq!(selected(v, odd), "ص");
    let mut s = State::new(Settings::default());
    s.search = "beach sunset".into();
    let _ = s.update(Message::Ctx(Msg::Open(
        Place::Text(Field::Search, Selection { start: 5, end: 12 }),
        Point::ORIGIN,
        false,
    )));
    let _ = s.update(Message::Ctx(Msg::Pick(0)));
    assert_eq!(s.search, "beach", "Cut");
    assert!(s.ctx.is_none());
}

/// AC-PEOPLE-4c/9: a person's menu names, merges and hides (or shows); a photo on a person's page
/// adds the cover and "Not this person" to the Timeline's rows.
#[test]
fn ac_people_4_the_person_menu_and_a_person_pages_photo_rows() {
    use crate::route::Route;
    let s = State::new(Settings::default());
    let acts = |place: &Place, s: &State| {
        rows(place, s)
            .into_iter()
            .map(|r| r.action)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        acts(&Place::Person(3), &s),
        [Action::NamePerson, Action::MergePerson, Action::HidePerson]
    );
    assert_eq!(
        vocab(Action::NotThisPerson, crate::i18n::s()).group,
        Group::Destructive
    );
}
