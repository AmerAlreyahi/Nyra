// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Settings v0.2 messages do (docs/specs/settings-v02.md): set the choice, apply its
//! effect, queue a save.
use iced::Task;

use super::{Msg, updates_row::Act};
use crate::app::{Message, State};

impl State {
    /// Every Move to Trash comes through here first (AC-SET2-3): with "Ask before moving to Trash"
    /// on, the confirm card opens and the move waits for its answer. `true`: asked, do not go on.
    pub(crate) fn trash_asked(&mut self, msg: &crate::viewer::Msg) -> bool {
        use crate::viewer::{Key, Msg as V, files::Act};
        let trash = matches!(msg, V::Files(Act::Trash) | V::Key(Key::Trash));
        if !trash || self.prefs.trash_go || !self.settings.general.ask_trash {
            return false;
        }
        // (nothing to move, or the card is already open: the press does nothing)
        if self.viewer.can_trash() && self.prefs.trash.is_none() {
            self.prefs.trash = Some(super::TrashAsk {
                msg: msg.clone(),
                dont_ask: false,
            });
        }
        true
    }

    pub(crate) fn prefs_msg(&mut self, msg: Msg) -> Task<Message> {
        let s = &mut self.settings;
        match msg {
            Msg::OpenAtLogin(on) => {
                s.general.open_at_login = on;
                self.remember();
                return self.login_entry(on);
            }
            // (the entry could not be written: the switch says what is true)
            Msg::LoginDone(on, false) => {
                if self.settings.general.open_at_login == on {
                    self.settings.general.open_at_login = !on;
                    self.remember();
                }
            }
            Msg::LoginDone(_, true) => {}
            Msg::Close(c) => s.general.close = c,
            Msg::OpenIn(o) => s.general.open_in = o,
            Msg::AskTrash(on) => s.general.ask_trash = on,
            Msg::ResumeMode(m) => s.video.resume_mode = m,
            Msg::KeepAwake(on) => {
                s.video.keep_awake = on;
                self.video.set_keep_awake(on);
            }
            Msg::SubLang(code) => s.video.sub_lang = code,
            Msg::AudioLang(code) => s.video.audio_lang = code,
            Msg::KeepZoom(on) => s.viewer.lock_zoom = on,
            Msg::OpeningSize(z) => {
                s.viewer.zoom_mode = z;
                self.viewer.default_mode = z.into();
            }
            Msg::ResetAsk => {
                self.prefs.reset_ask = true;
                return Task::none();
            }
            Msg::ResetCancel => {
                self.prefs.reset_ask = false;
                return Task::none();
            }
            Msg::ResetConfirm => return self.reset_settings(),
            // ponytail: the updater (PR #73) answers these four; nothing runs until it merges
            // (the row shows them only once it fills `Prefs::update_row`).
            Msg::TrashTick(on) => {
                if let Some(t) = &mut self.prefs.trash {
                    t.dont_ask = on;
                }
                return Task::none();
            }
            Msg::TrashCancel => {
                self.prefs.trash = None;
                return Task::none();
            }
            Msg::TrashConfirm => {
                let Some(ask) = self.prefs.trash.take() else {
                    return Task::none();
                };
                // (ticked: the next Trash goes straight through; Settings turns it back on)
                if ask.dont_ask {
                    self.settings.general.ask_trash = false;
                    self.remember();
                }
                self.prefs.trash_go = true;
                let task = self.viewer_msg(ask.msg);
                self.prefs.trash_go = false;
                return task;
            }
            Msg::Update(Act::WhatsNew) => return self.whats_new(),
            Msg::Update(Act::Check | Act::Download | Act::Restart) => return Task::none(),
        }
        self.remember();
        Task::none()
    }

    /// The OS entry follows the switch, on a worker; its answer is `Msg::LoginDone`.
    fn login_entry(&self, on: bool) -> Task<Message> {
        let Some(set) = self.prefs.autostart else {
            return Task::none();
        };
        Task::perform(
            crate::jobs::blocking("nyra-login", move || set(on).is_ok()),
            move |ok| Message::Prefs(Msg::LoginDone(on, ok.unwrap_or(false))),
        )
    }

    /// The start-up entry points at this exe again after a move or an update (AC-SET2-2): a worker
    /// after the first frame, only while the switch is on.
    pub(crate) fn refresh_login_entry(&self) -> Task<Message> {
        let (true, Some(_)) = (self.settings.general.open_at_login, self.prefs.autostart) else {
            return Task::none();
        };
        Task::perform(
            crate::jobs::blocking("nyra-login", || {
                std::thread::sleep(lucidra_kit::motion::WARM_AFTER);
                lucidra_platform::autostart::refresh()
            }),
            |_| Message::Prefs(Msg::LoginDone(true, true)),
        )
    }

    /// "What's new": the release page of this version (opens the browser: a click, never
    /// automatic). ponytail: ONBOARD's What's new card replaces it once that exists.
    fn whats_new(&self) -> Task<Message> {
        let url = format!(
            "{}/releases/tag/v{}",
            env!("CARGO_PKG_REPOSITORY"),
            env!("CARGO_PKG_VERSION")
        );
        let _ = std::thread::Builder::new()
            .name("lucidra-open-link".into())
            .spawn(move || {
                let _ = lucidra_platform::reveal::open_url(&url);
            });
        Task::none()
    }

    /// Reset all settings (AC-SET2-5): the pure reset, then every effect that follows the new
    /// values, then one save. Settings stays open on General.
    fn reset_settings(&mut self) -> Task<Message> {
        self.prefs.reset_ask = false;
        let before = self.ui_percent();
        let had_login = self.settings.general.open_at_login;
        self.settings.reset();
        self.apply();
        self.video.set_hwdec(self.settings.player.hwdec);
        self.video.set_keep_awake(self.settings.video.keep_awake);
        self.viewer.default_mode = self.settings.viewer.zoom_mode.into();
        let l = self.settings.library.clone();
        self.remember();
        Task::batch([
            match had_login {
                true => self.login_entry(false),
                false => Task::none(),
            },
            self.interface_changed(before),
            self.step(Message::Library(crate::library::Msg::SkipHidden(
                l.skip_hidden,
            ))),
            self.step(Message::Library(crate::library::Msg::CacheSize(
                l.thumb_cache_gb,
            ))),
        ])
    }
}
