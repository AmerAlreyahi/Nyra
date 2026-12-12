// SPDX-License-Identifier: GPL-3.0-or-later
//! The running instance's side of single instance (ADR 0015): the endpoint's listener thread
//! hands each forwarded launch's paths to one channel the app subscribes to (it wakes only when
//! a launch arrives; no timer, no polling).
use std::sync::Mutex;

use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use lucidra_platform::instance::{Item, Primary};

/// The channel's receiving end, for the subscription to pick up (once).
static INBOX: Mutex<Option<mpsc::UnboundedReceiver<Vec<Item>>>> = Mutex::new(None);

/// Serves `primary`'s endpoint: forwarded paths go to [`inbox`]. Whether it serves (a thread
/// that could not start leaves later launches to time out and start on their own).
pub fn serve(primary: &Primary) -> bool {
    let (to, from) = mpsc::unbounded();
    *INBOX.lock().unwrap_or_else(|e| e.into_inner()) = Some(from);
    match primary.serve(move |items| {
        let _ = to.unbounded_send(items);
    }) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("lucidra: single instance off: {e}");
            false
        }
    }
}

/// The forwarded launches, as they come.
pub fn inbox() -> impl Stream<Item = Vec<Item>> {
    let from = INBOX.lock().unwrap_or_else(|e| e.into_inner()).take();
    iced::futures::stream::iter(from).flatten()
}
