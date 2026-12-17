// SPDX-License-Identifier: GPL-3.0-or-later
//! Small tasks: scrolling, trimming, the inbox channel, the folder dialog.

use super::*;

/// Scrolls the Timeline's, the Videos page's and the Search page's grid to `y` (one dated grid is on screen at a time:
/// the other id finds no scroll area).
pub(super) fn scroll_both(y: f32) -> Task<Msg> {
    let to = |id| {
        iced::widget::operation::scroll_to(
            id,
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
        )
    };
    Task::batch([
        to(TIMELINE_ID),
        to(VIDEOS_ID),
        to(RESULTS_ID),
        to(FAVORITES_ID),
        to(CATEGORY_ID),
    ])
}

pub(super) fn to_top() -> Task<Msg> {
    iced::widget::operation::scroll_to(
        TIMELINE_ID,
        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
    )
}

/// Trims the cache to `cap` on a thread of its own, then reports its size.
pub(super) fn trim_later(dir: PathBuf, cap: u64, to: mpsc::UnboundedSender<Inbox>) {
    let _ = std::thread::Builder::new()
        .name("lucidra-cache-trim".into())
        .spawn(move || {
            let used = thumbs::trim(&dir, cap);
            let _ = to.unbounded_send(Inbox::CacheUsed(used));
        });
}

/// The library's events for the subscription keyed `channel` (an empty stream once taken).
pub(super) fn inbox(channel: &u64) -> impl Stream<Item = Inbox> + use<> {
    let mut slot = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((c, rx)) if c == *channel => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}

/// The system's folder dialog (rfd, as Ctrl+O's): the picked folder becomes a root.
// ponytail: the dialog has no parent window (not modal to Lucidra's), as Ctrl+O's.
pub(super) fn pick_folder() -> Task<Msg> {
    pick_folder_with(Msg::Picked)
}

/// [`pick_folder`] for another page (the welcome guide's Add folder): the answer as `to` makes it.
pub fn pick_folder_with<M: Send + 'static>(
    to: impl Fn(Option<PathBuf>) -> M + Send + 'static,
) -> Task<M> {
    let dialog = rfd::AsyncFileDialog::new().set_title(crate::i18n::s().dialog_add_folder);
    Task::perform(
        async move { dialog.pick_folder().await.map(|h| h.path().to_path_buf()) },
        to,
    )
}

/// `a` and `b` are the same folder, or one is inside the other (the library's `add` refuses
/// those as `Duplicate` and `Nested`; Windows' file systems ignore case).
pub fn overlaps(a: &std::path::Path, b: &std::path::Path) -> bool {
    let fold = |p: &std::path::Path| match cfg!(windows) {
        true => PathBuf::from(p.to_string_lossy().to_lowercase()),
        false => p.to_path_buf(),
    };
    let (a, b) = (fold(a), fold(b));
    a.starts_with(&b) || b.starts_with(&a)
}
