// SPDX-License-Identifier: GPL-3.0-or-later
//! Presses and keys, play / pause.

use super::*;

impl Player {
    pub(super) fn press(
        &mut self,
        press: Press,
        p: &mut settings::Player,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match press {
            Press::PlayPause => return self.play_pause(p, fx),
            Press::Previous => return self.key(Key::Previous, p, fx),
            Press::Next => return self.key(Key::Next, p, fx),
            Press::Shuffle => return self.key(Key::Shuffle, p, fx),
            Press::Repeat => return self.key(Key::Repeat, p, fx),
            Press::Mute => return self.key(Key::Mute, p, fx),
            Press::Volume(v) => return self.step(Msg::Volume(v), p, fx),
            Press::Favourite => {
                if let Some(i) = self.queue.current()
                    && let Some(t) = self.queue.get_mut(i)
                {
                    t.favourite ^= true;
                }
            }
            Press::Queue => {
                self.queue_open ^= true;
                fx.go_music = true;
            }
            Press::Open => fx.go_music = true,
            Press::Clear => return self.step(Msg::Clear, p, fx),
            // (no ⋯ menu in the design: play next is Shift+Enter, remove is Del)
            Press::More => {}
            // (the app opens the row's menu before it comes here)
            Press::RowMenu(..) => {}
            Press::Scrolled(y) => {
                self.queue_scroll = y as f32;
                return self.ask_art();
            }
            Press::Row(row) => {
                // (a row, not a list index: with shuffle on the rows are the play order)
                let Some(i) = self.queue.item_at_row(row) else {
                    return Task::none();
                };
                fx.save = true;
                self.queue.play(i);
                self.focus = self.queue.current_row();
                return self.play_index(i, 0.0, false, p);
            }
        }
        Task::none()
    }

    pub(super) fn key(
        &mut self,
        key: Key,
        p: &mut settings::Player,
        fx: &mut Effects,
    ) -> Task<Msg> {
        let skip = f64::from(p.skip());
        match key {
            Key::PlayPause => return self.play_pause(p, fx),
            Key::Next => {
                fx.save = true;
                return match self.next_playable(Advance::User) {
                    Some(i) => self.play_index(i, 0.0, false, p),
                    // the end (repeat off): stop on the last track, which stays current
                    None => {
                        self.finish(true);
                        Task::none()
                    }
                };
            }
            Key::Previous => {
                if self.position > RESTART_AFTER {
                    self.seek(0.0);
                    return Task::none();
                }
                if let Some(i) = self.queue.peek_previous() {
                    fx.save = true;
                    return self.play_index(i, 0.0, false, p);
                }
            }
            Key::SeekBack => self.seek((self.position - skip).max(0.0)),
            Key::SeekForward => {
                let to = self.position + skip;
                match self.duration {
                    Some(d) if to >= d => return self.key(Key::Next, p, fx),
                    _ => self.seek(to),
                }
            }
            Key::Up | Key::Down => {
                let down = key == Key::Down;
                match self.focus {
                    Some(f) if !self.queue.is_empty() => {
                        let last = self.queue.rows() - 1;
                        self.focus = Some(match down {
                            true => (f + 1).min(last),
                            false => f.saturating_sub(1),
                        });
                    }
                    _ => {
                        let v = match down {
                            true => p.volume().saturating_sub(VOLUME_STEP),
                            false => (p.volume() + VOLUME_STEP).min(100),
                        };
                        return self.step(Msg::Volume(v), p, fx);
                    }
                }
            }
            Key::Mute => {
                p.muted ^= true;
                if let Some(e) = &self.engine {
                    e.set_muted(p.muted);
                }
                fx.save = true;
            }
            Key::Shuffle => {
                // (the rows turn into the play order or back: the keyboard stays on its song)
                let song = self.focus.and_then(|f| self.queue.item_at_row(f));
                let on = !self.queue.shuffle();
                self.queue.set_shuffle(on);
                self.focus = song.and_then(|i| self.queue.row_of(i));
                self.list.reset();
                self.relink();
                fx.save = true;
            }
            Key::Repeat => {
                self.queue.set_repeat(self.queue.repeat().cycled());
                self.relink();
                fx.save = true;
            }
            Key::FocusQueue => {
                if !self.queue.is_empty() {
                    self.focus = Some(self.queue.current_row().unwrap_or(0));
                    self.queue_open = true;
                    fx.go_music = true;
                }
            }
            Key::MoveUp | Key::MoveDown => {
                if let Some(f) = self.focus {
                    let by = if key == Key::MoveUp { -1 } else { 1 };
                    self.focus = self.queue.move_row(f, by);
                    if let Some(to) = self.focus.filter(|to| *to != f) {
                        let change = lucidra_kit::now_playing::Change::Moved { from: f, to };
                        self.list.start(change, None, std::time::Instant::now());
                    }
                    self.queue_dirty = true;
                    self.relink();
                    fx.save = true;
                }
            }
            Key::Remove => {
                if let Some(f) = self.focus
                    && let Some(item) = self.queue.item_at_row(f)
                    && let Some((gone, was_current)) = self.queue.remove(item)
                {
                    let gone = Gone {
                        art: (gone.art_key())
                            .and_then(|k| self.row_art(k))
                            .map(|a| a.row.clone()),
                        title: gone.title.clone(),
                        artist: gone.artist().unwrap_or("").to_string(),
                        seconds: gone.seconds().unwrap_or(0.0).round() as u32,
                        failed: gone.failed,
                    };
                    let change = lucidra_kit::now_playing::Change::Removed { at: f };
                    self.list
                        .start(change, Some((f, gone)), std::time::Instant::now());
                    self.queue_dirty = true;
                    self.focus = match self.queue.rows() {
                        0 => None,
                        n => Some(f.min(n - 1)),
                    };
                    fx.save = true;
                    if was_current {
                        return match self.queue.current() {
                            Some(i) => self.play_index(i, 0.0, self.paused, p),
                            None => {
                                self.stop_engine();
                                self.position = 0.0;
                                self.duration = None;
                                Task::none()
                            }
                        };
                    }
                    self.relink();
                }
            }
            Key::Enter => {
                if let Some(f) = self.focus
                    && let Some(i) = self.queue.item_at_row(f)
                {
                    fx.save = true;
                    self.queue.play(i);
                    self.focus = self.queue.current_row();
                    return self.play_index(i, 0.0, false, p);
                }
            }
            Key::PlayNext => {
                if let Some(f) = self.focus
                    && let Some(item) = self.queue.item_at_row(f)
                    && let Some(at) = self.queue.play_next(item)
                {
                    let to = self.queue.row_of(at).unwrap_or(f);
                    if to != f {
                        let change = lucidra_kit::now_playing::Change::Moved { from: f, to };
                        self.list.start(change, None, std::time::Instant::now());
                    }
                    self.queue_dirty = true;
                    self.focus = Some(to);
                    self.relink();
                    fx.save = true;
                }
            }
        }
        // (an edit moves rows into the asked window: their covers are asked now, not at the
        // next scroll or song)
        self.ask_art()
    }

    /// Play / pause; from nothing (or the end) the queue starts; without an engine it is made.
    pub(super) fn play_pause(&mut self, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        if self.queue.is_empty() {
            return Task::none();
        }
        if self.ended || self.queue.current().is_none() {
            let first = self.queue.play_order().first().copied().unwrap_or(0);
            fx.save = true;
            return self.play_index(first, 0.0, false, p);
        }
        match (&self.engine, self.loaded) {
            (Some(e), true) => {
                self.paused = !self.paused;
                e.set_paused(self.paused);
                if self.paused {
                    fx.save = true;
                }
                Task::none()
            }
            _ => {
                let i = self.queue.current().unwrap_or(0);
                self.play_index(i, self.position, false, p)
            }
        }
    }
}
