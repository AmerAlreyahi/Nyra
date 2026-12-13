// SPDX-License-Identifier: GPL-3.0-or-later
//! Blocking work off iced's executor: one helper for the viewer, the video Player, the music
//! player and the menus (it was copied four times, one per feature; ADR 0019).
use iced::futures::channel::oneshot;

/// Runs `f` on a thread of its own, named `name`, once awaited, and resolves to its result (the
/// folder listing, the engine's start-up, the file manager: blocking work stays off iced's
/// executor threads). `None` when the thread could not start or died before answering.
pub async fn blocking<T: Send + 'static>(
    name: &'static str,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (to, from) = oneshot::channel();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let _ = to.send(f());
        })
        .ok()?;
    from.await.ok()
}
