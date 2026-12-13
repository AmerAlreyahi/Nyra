use super::*;

/// A long title takes two lines at most, then "…"; a short one is drawn as it is (no copy).
#[test]
fn a_hit_title_takes_two_lines_at_most() {
    let short = "App language";
    assert!(matches!(clamp_lines(short, HIT_TEXT_W), Cow::Borrowed(t) if t == short));
    let long = "Use the hardware decoder for every video stream when the graphics card offers one";
    let cut = clamp_lines(long, HIT_TEXT_W);
    assert!(cut.ends_with('…') && long.starts_with(cut.trim_end_matches('…')));
    let bold = text::weight(Weight::Bold);
    let lines = |t: &str| text::lines(t, text::size(FIELD), bold, HIT_TEXT_W);
    assert_eq!(lines(&cut), HIT_LINES);
    let arabic =
        "استخدم مفكك الترميز في بطاقة الرسوميات لكل مقطع فيديو حين تتيحه البطاقة ويعمل بلا أخطاء";
    assert!(lines(&clamp_lines(arabic, HIT_TEXT_W)) <= HIT_LINES);
    // one word wider than the room: still cut, never past the two lines
    let word = "Supercalifragilisticexpialidocious".repeat(4);
    assert!(lines(&clamp_lines(&word, HIT_TEXT_W)) <= HIT_LINES);
}

/// Owner 2026-12-12: Settings › Library's Remove asks first (the same confirm as the menu
/// row, naming the folder); Cancel goes back to Settings › Library and removes nothing;
/// Remove removes and goes back there too.
#[test]
fn owner_2026_12_12_settings_library_remove_asks_first() {
    use crate::app::{Modal, SettingsPage, State};
    let mut st = State::new(lucidra_core::settings::Settings::default());
    let _ = st.update(Message::OpenSettings);
    let _ = st.update(Message::SettingsPage(SettingsPage::Library));
    let _ = st.update(remove_root(7));
    assert_eq!(
        st.modal,
        Modal::RemoveFolder(7, Some(SettingsPage::Library)),
        "it asks first"
    );
    let _ = st.update(Message::CloseModal);
    assert_eq!(st.modal, Modal::Settings(SettingsPage::Library));
    let _ = st.update(remove_root(7));
    let _ = st.update(Message::Escape);
    assert_eq!(
        st.modal,
        Modal::Settings(SettingsPage::Library),
        "Esc cancels"
    );
    let _ = st.update(remove_root(7));
    let _ = st.update(Message::RemoveFolderConfirmed(7));
    assert_eq!(st.modal, Modal::Settings(SettingsPage::Library));
    // (the menu row's confirm, asked from the page, closes to the page)
    let _ = st.update(Message::CloseModal);
    let _ = st.update(Message::AskRemoveFolder(7));
    assert_eq!(st.modal, Modal::RemoveFolder(7, None));
    let _ = st.update(Message::CloseModal);
    assert_eq!(st.modal, Modal::None);
}
