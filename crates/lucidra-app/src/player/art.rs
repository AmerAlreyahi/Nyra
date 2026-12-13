// SPDX-License-Identifier: GPL-3.0-or-later
//! Cover art asked for and fetched.

use super::*;

impl Player {
    /// Asks for the covers not yet decoded: the current track's (stage size too), the rows
    /// around it and the rows the queue is scrolled to.
    pub(super) fn ask_art(&mut self) -> Task<Msg> {
        let current = self.queue.current().unwrap_or(0);
        let n = self.queue.len();
        let (shown, count) = lucidra_kit::now_playing::visible_rows(self.queue_scroll, 1200.0, n);
        let near = current.saturating_sub(4)..(current + 24).min(n);
        let rows = near.chain(
            (shown..shown + count)
                .filter(|i| !(current.saturating_sub(4)..current + 24).contains(i)),
        );
        let mut wanted: Vec<(String, Art, bool)> = Vec::new();
        for i in rows {
            let Some(t) = self.queue.get(i) else { continue };
            let Some(tags) = &t.tags else { continue };
            let (Some(key), Some(art)) = (art_key(tags), tags.art.clone()) else {
                continue;
            };
            let is_current = i == current;
            let have_row = self.row_art(&key).is_some();
            let have_stage = self.stage_art.as_ref().is_some_and(|(k, _)| *k == key);
            if (have_row && (!is_current || have_stage))
                || self.art_asked.contains(&key)
                || self.art_failed.contains(&key)
                || wanted.iter().any(|(k, ..)| *k == key)
            {
                continue;
            }
            wanted.push((key, art, is_current));
        }
        self.fetch_art(wanted)
    }

    /// Decodes the covers `wanted` (key, where, for the stage too) on a worker thread.
    pub(super) fn fetch_art(&mut self, wanted: Vec<(String, Art, bool)>) -> Task<Msg> {
        if wanted.is_empty() {
            return Task::none();
        }
        self.art_asked
            .extend(wanted.iter().map(|(k, ..)| k.clone()));
        let (to, from) = mpsc::unbounded();
        let scale = self.scale;
        let _ = std::thread::Builder::new()
            .name("lucidra-cover".into())
            .spawn(move || {
                for (key, art, _) in wanted {
                    let images = tags::cover(&art)
                        .and_then(|bytes| lucidra_media::cover::decode(&bytes, scale))
                        .map(|c| {
                            let handle = |r: lucidra_media::cover::Rgba| {
                                image::Handle::from_rgba(r.width, r.height, r.pixels)
                            };
                            let [r, g, b] = c.mean;
                            (
                                RowArt {
                                    row: handle(c.row),
                                    tint: Color::from_rgb8(r, g, b),
                                },
                                handle(c.stage),
                            )
                        });
                    if to.unbounded_send((key, images)).is_err() {
                        return;
                    }
                }
            });
        Task::run(from, |(key, images)| Msg::Cover(key, images))
    }
}
