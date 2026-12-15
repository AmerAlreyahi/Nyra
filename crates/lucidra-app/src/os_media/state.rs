// SPDX-License-Identifier: GPL-3.0-or-later
//! App-side OS media controller: turns current media into `Metadata` / `Playback` and drives
//! `lucidra_platform::os_media::Backend` without blocking the UI thread (`AC-MK-1..5`).

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;

use iced::futures::channel::mpsc;
use iced::{Subscription, Task};
use lucidra_platform::os_media::metadata::secs;
use lucidra_platform::os_media::{Backend, Cover, Event, Metadata, OsMedia, Playback, Throttle};
use lucidra_player::tags::{self, Art};

use crate::current::Item;
use crate::player::Player;
use crate::video::Video;

use super::{Msg, clear_receiver, events, install_receiver};

/// Two identical media commands closer than this are one press.
const SAME_PRESS: std::time::Duration = std::time::Duration::from_millis(150);

/// Cheap, allocation-free key computed on every `sync` (including 60 fps ticks and mouse moves)
/// so unchanged updates short-circuit without building `Metadata` strings or cloning anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FastKey {
    item: Item,
    playing: bool,
    pos_sec: u64,
    track_idx: Option<usize>,
    meta_hash: u64,
    cover_ready: bool,
}

fn fast_key(item: Item, player: &Player, video: &Video, cover_ready: bool) -> FastKey {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match item {
        Item::Song => {
            let track = player.current().or_else(|| player.queue.get(0));
            if let Some(t) = track {
                t.path.hash(&mut h);
                t.title.hash(&mut h);
                t.artist().hash(&mut h);
                t.album().hash(&mut h);
                t.art_key().hash(&mut h);
            }
            player.duration.map(f64::to_bits).hash(&mut h);
            FastKey {
                item,
                playing: player.playing(),
                pos_sec: player.position.max(0.0) as u64,
                track_idx: player.queue.current(),
                meta_hash: h.finish(),
                cover_ready,
            }
        }
        Item::Video => {
            video.path.hash(&mut h);
            video.duration.map(f64::to_bits).hash(&mut h);
            FastKey {
                item,
                playing: video.playing(),
                pos_sec: video.position.max(0.0) as u64,
                track_idx: None,
                meta_hash: h.finish(),
                cover_ready: false,
            }
        }
    }
}

/// Owns the optional OS media backend, event subscription generation, and update throttle.
pub struct Controller {
    backend: Option<Box<dyn Backend>>,
    /// True when a test injected a fake backend (so `sync` never spawns real `OsMedia`).
    #[cfg(test)]
    custom_backend: bool,
    /// Optional factory for tests verifying restart after `is_alive() == false`.
    #[cfg(test)]
    backend_factory: Option<Box<dyn FnMut() -> Box<dyn Backend>>>,
    registered: bool,
    closing: bool,
    generation: u64,
    hwnd: Option<isize>,
    require_hwnd: bool,
    /// Media identity `(Item, meta_hash)` for which we already restarted a dead backend, capping
    /// restarts to at most once per media change (review2_mk_6).
    restarted_for: Option<(Item, u64)>,
    /// Monotonic play counter bumped on every new item or track restart (review3_mk_5).
    play_seq: u64,
    last_play_item: Option<(Item, Option<usize>, u64)>,
    last_play_pos: f64,
    throttle: Throttle,
    last_fast: Option<FastKey>,
    /// Embedded cover key last requested off-thread, and its loaded bytes (`Arc<[u8]>`).
    cover_asked: Option<String>,
    cover_bytes: Option<(String, Arc<[u8]>)>,
    /// The last discrete command and when it arrived (see [`Controller::accept`]).
    last_command: Option<(Event, Instant)>,
}

// `require_hwnd` is `true` on Windows (`cfg!(target_os = "windows")`), so `Default` cannot be derived.
#[allow(clippy::derivable_impls)]
impl Default for Controller {
    fn default() -> Self {
        Self {
            backend: None,
            #[cfg(test)]
            custom_backend: false,
            #[cfg(test)]
            backend_factory: None,
            registered: false,
            closing: false,
            generation: 0,
            hwnd: None,
            require_hwnd: cfg!(target_os = "windows"),
            restarted_for: None,
            play_seq: 0,
            last_play_item: None,
            last_play_pos: 0.0,
            throttle: Throttle::default(),
            last_fast: None,
            cover_asked: None,
            cover_bytes: None,
            last_command: None,
        }
    }
}

impl Controller {
    /// Records the Win32 `HWND` once the main window opens (Windows SMTC needs a window handle).
    pub fn set_hwnd(&mut self, hwnd: isize) {
        self.hwnd = Some(hwnd);
    }

    /// Overrides the Windows `HWND` requirement in tests.
    #[cfg(test)]
    pub fn set_require_hwnd(&mut self, require: bool) {
        self.require_hwnd = require;
    }

    /// Injects a fake backend for tests.
    #[cfg(test)]
    pub fn set_backend(&mut self, backend: Box<dyn Backend>) {
        self.backend = Some(backend);
        self.custom_backend = true;
    }

    /// Injects a fake backend factory for tests that exercise lifecycle (restart, drop,
    /// subscription) without touching the host's real OS media bus.
    #[cfg(test)]
    pub fn set_backend_factory(&mut self, factory: impl FnMut() -> Box<dyn Backend> + 'static) {
        self.backend_factory = Some(Box::new(factory));
        self.custom_backend = false;
    }

    /// Whether a command from the keyboard or the OS panel should act. One physical press can
    /// arrive twice (the key event and the shell's copy through SMTC): an identical discrete
    /// command within [`SAME_PRESS`] of the last one is dropped. Seeks always pass.
    pub fn accept(&mut self, ev: Event, now: Instant) -> bool {
        if matches!(ev, Event::SeekTo(_) | Event::SeekBy(_)) {
            return true;
        }
        if let Some((last, at)) = self.last_command
            && last == ev
            && now.saturating_duration_since(at) < SAME_PRESS
        {
            return false;
        }
        self.last_command = Some((ev, now));
        true
    }

    /// Whether an OS media session is currently registered.
    pub fn registered(&self) -> bool {
        self.registered
    }

    fn is_custom_backend(&self) -> bool {
        #[cfg(test)]
        {
            self.custom_backend
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    /// Subscription for OS media-key events: active ONLY while a live OS session exists (no
    /// polling, zero idle cost when nothing plays or the setting is off).
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.registered
            && self.backend.is_some()
            && !self.is_custom_backend()
            && self.generation > 0)
            .then(|| Subscription::run_with(self.generation, events))
    }

    /// Receives embedded cover bytes loaded on a worker thread and triggers a metadata refresh on
    /// the next [`sync`](Self::sync).
    pub fn cover_loaded(&mut self, key: String, bytes: Option<Arc<[u8]>>) {
        if self.cover_asked.as_deref() == Some(key.as_str()) {
            self.cover_bytes = bytes.map(|b| (key, b));
            // Force metadata resend now that cover bytes are ready.
            self.last_fast = None;
            self.throttle.reset();
        }
    }

    /// Unregisters and prevents any further re-registration while the window is closing, waiting
    /// up to a short deadline for clean OS teardown at app exit (review2_mk_8).
    pub fn shutdown(&mut self) {
        self.closing = true;
        if let Some(b) = &mut self.backend {
            b.shutdown_bounded(lucidra_platform::os_media::metadata::secs(0.25));
        }
        if !self.is_custom_backend() && self.backend.take().is_some() {
            clear_receiver(self.generation);
        }
        self.registered = false;
        self.restarted_for = None;
        self.last_fast = None;
        self.throttle.reset();
        self.cover_asked = None;
        self.cover_bytes = None;
    }

    /// Synchronizes the OS now-playing panel with the app's current media state.
    pub fn sync(
        &mut self,
        enabled: bool,
        item: Option<Item>,
        player: &Player,
        video: &Video,
        now: Instant,
    ) -> Task<Msg> {
        if self.closing {
            return Task::none();
        }
        let Some(item) = item.filter(|_| enabled) else {
            self.unregister();
            return Task::none();
        };

        // On Windows, SMTC requires a live HWND; wait for `OsMediaHwnd` before starting (review_mk_1).
        if self.require_hwnd && self.hwnd.is_none() {
            return Task::none();
        }

        // Fast path (review_mk_5): zero allocations when nothing observable changed since last sync.
        let key = fast_key(item, player, video, self.cover_bytes.is_some());
        let media_id = (item, key.meta_hash);

        // If a previous worker died (e.g. souvlaki failure/panic), drop it and allow at most one
        // restart per media change (review2_mk_6).
        if self.backend.as_ref().is_some_and(|b| !b.is_alive()) {
            self.backend = None;
            if !self.is_custom_backend() {
                clear_receiver(self.generation);
            }
            self.registered = false;
            self.last_fast = None;
            self.throttle.reset();
            if self.restarted_for == Some(media_id) {
                return Task::none();
            }
            self.restarted_for = Some(media_id);
        } else if self.backend.is_none() && self.restarted_for == Some(media_id) {
            return Task::none();
        }

        if self.registered && self.last_fast == Some(key) {
            return Task::none();
        }

        if self.backend.is_none() {
            #[cfg(test)]
            if let Some(factory) = &mut self.backend_factory {
                let (_to, from) = mpsc::unbounded();
                self.generation += 1;
                install_receiver(self.generation, from);
                self.backend = Some(factory());
            }
            if self.backend.is_none() && !self.is_custom_backend() {
                let (to, from) = mpsc::unbounded();
                self.generation += 1;
                let generation = self.generation;
                install_receiver(generation, from);
                if let Some(live) = OsMedia::start(self.hwnd, move |ev| {
                    let _ = to.unbounded_send(ev);
                }) {
                    self.backend = Some(Box::new(live));
                } else {
                    clear_receiver(generation);
                    return Task::none();
                }
            }
        }

        let pos_now = match item {
            Item::Song => player.position.max(0.0),
            Item::Video => video.position.max(0.0),
        };
        let play_item = (item, key.track_idx, key.meta_hash);
        let item_changed = self.last_play_item != Some(play_item);
        // ponytail: `last_play_pos > 5.0 && pos_now < 1.5` also fires when the user seeks back to
        // the start of the same track, minting a fresh `mpris:trackid` (harmless; upgrade: bump
        // from an explicit `Started`/loop event from the player/video engine).
        let restarted = !item_changed && self.last_play_pos > 5.0 && pos_now < 1.5;
        if self.play_seq == 0 || !self.registered || item_changed || restarted {
            self.play_seq = self.play_seq.saturating_add(1);
            self.last_play_item = Some(play_item);
        }
        self.last_play_pos = pos_now;

        let (meta, cover, playback, need_embedded) = snapshot(
            item,
            player,
            video,
            self.cover_bytes.as_ref(),
            self.play_seq,
        );

        let mut task = Task::none();
        if let Some((ckey, art)) = need_embedded
            && self.cover_asked.as_deref() != Some(ckey.as_str())
        {
            self.cover_asked = Some(ckey.clone());
            self.cover_bytes = None;
            task = Task::perform(
                crate::jobs::blocking("lucidra-os-cover", move || {
                    tags::cover(&art).map(Arc::<[u8]>::from)
                }),
                move |res| Msg::Cover(ckey, res.flatten()),
            );
        }

        self.last_fast = Some(key);
        let push = self.throttle.decide(&meta, playback, now);
        if (!self.registered || push.any())
            && let Some(b) = &mut self.backend
        {
            b.update(meta, cover, playback);
            self.registered = true;
        }
        task
    }

    /// Unregisters the OS media session, drops any live backend so its subscription ends, and
    /// clears cached state (AC-MK-1, AC-MK-4, AC-MK-5).
    pub fn unregister(&mut self) {
        if self.registered
            && let Some(b) = &mut self.backend
        {
            b.unregister();
        }
        if !self.is_custom_backend() && self.backend.take().is_some() {
            clear_receiver(self.generation);
        }
        self.registered = false;
        self.restarted_for = None;
        self.last_fast = None;
        self.throttle.reset();
        self.cover_asked = None;
        self.cover_bytes = None;
    }
}

/// Builds the OS panel snapshot for `item` from the app's single source of truth (`Player` /
/// `Video` and `covers::source_of`). Pure: performs zero disk IO.
fn snapshot(
    item: Item,
    player: &Player,
    video: &Video,
    cached_cover: Option<&(String, Arc<[u8]>)>,
    play_seq: u64,
) -> (Metadata, Option<Cover>, Playback, Option<(String, Art)>) {
    match item {
        Item::Song => {
            let track = player.current().or_else(|| player.queue.get(0));
            let title = track.map_or_else(String::new, |t| t.title.clone());
            let artist = track.and_then(|t| t.artist().map(str::to_string));
            let album = track.and_then(|t| t.album().map(str::to_string));
            let duration = player
                .duration
                .or_else(|| track.and_then(|t| t.seconds()))
                .filter(|d| d.is_finite() && *d > 0.0)
                .map(secs);
            let pos = secs(player.position);
            let playback = match player.playing() {
                true => Playback::Playing(pos),
                false => Playback::Paused(pos),
            };
            let (cover_key, cover, need_embedded) = match track.and_then(crate::covers::source_of) {
                Some((key, Art::Folder(path))) => {
                    (Some(key.to_string()), Some(Cover::Path(path.clone())), None)
                }
                Some((key, art @ Art::Embedded(_))) => {
                    let bytes = cached_cover
                        .filter(|(k, _)| k == key)
                        .map(|(_, b)| Cover::Bytes {
                            key: key.to_string(),
                            bytes: b.clone(),
                        });
                    let need = bytes.is_none().then(|| (key.to_string(), art.clone()));
                    (bytes.as_ref().map(|_| key.to_string()), bytes, need)
                }
                None => (None, None, None),
            };
            (
                Metadata {
                    title,
                    artist,
                    album,
                    duration,
                    cover_key,
                    play_seq,
                },
                cover,
                playback,
                need_embedded,
            )
        }
        Item::Video => {
            // ponytail: video frame thumbnail for OS now-playing panel when the thumbnail cache
            // exposes a local file path per video.
            let title = video.title();
            let duration = video
                .duration
                .filter(|d| d.is_finite() && *d > 0.0)
                .map(secs);
            let pos = secs(video.position);
            let playback = match video.playing() {
                true => Playback::Playing(pos),
                false => Playback::Paused(pos),
            };
            (
                Metadata {
                    title,
                    artist: None,
                    album: None,
                    duration,
                    cover_key: None,
                    play_seq,
                },
                None,
                playback,
                None,
            )
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
