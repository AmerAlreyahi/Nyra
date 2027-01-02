// SPDX-License-Identifier: GPL-3.0-or-later
//! The look of the window: language, theme, scale and the fades that follow a change.

use super::*;

impl State {
    /// The language drawn: the old one while a crossfade waits for the old frame.
    pub fn lang(&self) -> Lang {
        self.look_fade
            .held()
            .map_or_else(|| self.live_lang(), |l| l.lang)
    }

    pub(super) fn live_lang(&self) -> Lang {
        Lang::of(&self.settings.appearance.language)
    }

    pub fn rtl(&self) -> bool {
        self.lang().rtl()
    }

    /// The kit theme shown: the mode's pick (System: the OS's; dark while it has not said).
    pub fn theme(&self) -> &'static Theme {
        self.look_fade
            .held()
            .map_or_else(|| self.live_theme(), |l| l.theme)
    }

    pub(super) fn live_theme(&self) -> &'static Theme {
        let a = &self.settings.appearance;
        let mode = match a.mode {
            ThemeMode::Auto => themes::Mode::Auto,
            ThemeMode::Light => themes::Mode::Light,
            ThemeMode::Dark => themes::Mode::Dark,
            ThemeMode::Oled => themes::Mode::Oled,
        };
        themes::resolve(
            mode,
            &a.dark_theme,
            &a.light_theme,
            self.os_dark.unwrap_or(true),
        )
    }

    /// The theme of the always-dark Player chrome (`media::set_chrome`): OLED in the OLED mode,
    /// else the dark pick (a light window's Player keeps the dark theme the user chose).
    pub fn chrome_theme(&self) -> &'static Theme {
        self.look_fade
            .held()
            .map_or_else(|| self.live_chrome(), |l| l.chrome)
    }

    pub(super) fn live_chrome(&self) -> &'static Theme {
        let a = &self.settings.appearance;
        let mode = match a.mode {
            ThemeMode::Oled => themes::Mode::Oled,
            _ => themes::Mode::Dark,
        };
        themes::resolve(mode, &a.dark_theme, &a.light_theme, true)
    }

    /// The glass look in use: the user's choice, else the theme's own (the OLED mode: Smoked).
    pub fn glass_style(&self) -> GlassStyle {
        self.settings.appearance.glass_style(self.theme().id)
    }

    /// The kit's glass look for [`State::glass_style`] (what `apply` hands the kit).
    pub fn kit_glass(&self) -> lucidra_kit::glass::Style {
        match self.glass_style() {
            GlassStyle::Tinted => lucidra_kit::glass::Style::Tinted,
            GlassStyle::Liquid => lucidra_kit::glass::Style::Liquid,
            GlassStyle::Smoked => lucidra_kit::glass::Style::Smoked,
        }
    }

    pub fn route(&self) -> Route {
        self.history.now()
    }

    pub fn group_open(&self, g: Group) -> bool {
        !self
            .settings
            .sidebar
            .closed_groups
            .iter()
            .any(|c| c == g.id())
    }

    /// The UI thread's theme, direction, language and motion follow the state (the kit reads
    /// them while it builds and draws).
    pub fn apply(&self) {
        // (Saver mode takes the same flat path as Reduce transparency, and stills the loops; the
        // user's own Reduce transparency value is not written)
        let saver = crate::saver::active();
        lucidra_kit::glass::set_enabled(!self.settings.appearance.reduce_transparency && !saver);
        lucidra_kit::motion::set_loops(!saver);
        lucidra_kit::glass::set_style(self.kit_glass());
        themes::set(self.theme());
        lucidra_kit::media::set_chrome(self.chrome_theme());
        lucidra_kit::dir::set_default(self.rtl());
        i18n::set(self.lang());
        lucidra_kit::motion::prefer_reduced(self.settings.appearance.reduce_motion);
        lucidra_platform::snap::set_rtl(self.rtl());
    }

    /// The interface size in percent: the manual choice, or Auto's for the window's monitor (the
    /// last monitor's until iced reports this one).
    pub fn ui_percent(&self) -> u32 {
        let a = &self.settings.appearance;
        a.interface_size.percent(self.screen, a.auto_percent)
    }

    /// The factor iced applies on top of the OS's (`application::scale_factor`).
    pub fn scale_factor(&self) -> f32 {
        self.ui_percent() as f32 / 100.0
    }

    /// The scale the window's device pixels have per UI px (the OS's times the interface size).
    pub fn device_scale(&self) -> f32 {
        self.os_scale * self.scale_factor()
    }

    /// The device scale changed: the Viewer decodes for it, the Player draws for it.
    pub(super) fn rescaled(&mut self) -> Task<Message> {
        let d = self.device_scale();
        self.player.scale = d;
        Task::done(Message::Viewer(viewer::Msg::Scale(d)))
    }

    /// Asks iced for the window's monitor size (Auto only: a manual size needs no screen).
    pub(super) fn ask_monitor(&self) -> Task<Message> {
        match (self.window, self.settings.appearance.interface_size) {
            (Some(id), lucidra_core::scale::InterfaceSize::Auto) => {
                window::monitor_size(id).map(Message::MonitorSize)
            }
            _ => Task::none(),
        }
    }

    /// The interface size may have changed from `before` percent: the layout's logical window
    /// follows it at once (iced sends no resize for it), Auto's percent is remembered (the next
    /// start opens at it), and the device scale goes to the Viewer and the Player.
    pub(crate) fn interface_changed(&mut self, before: u32) -> Task<Message> {
        let now = self.ui_percent();
        if let (lucidra_core::scale::InterfaceSize::Auto, Some(_)) =
            (self.settings.appearance.interface_size, self.screen)
            && self.settings.appearance.auto_percent != now
        {
            self.settings.appearance.auto_percent = now;
            self.remember();
        }
        if now == before {
            return Task::none();
        }
        let k = before as f32 / now as f32;
        self.window_size = Size::new(self.window_size.width * k, self.window_size.height * k);
        let size = self.window_size;
        let _ = self
            .video
            .update(video::Msg::Viewport(size), &mut self.settings);
        self.rescaled()
    }

    /// Something remembered changed: queue a save (the saver's thread writes it, debounced).
    pub(crate) fn remember(&mut self) {
        let Some(saver) = &self.saver else { return };
        match &self.guide {
            // (nothing of the welcome guide is saved until it closes: the file keeps what it had,
            // whatever else is saved meanwhile, AC-ONBOARD-5, guard 1)
            Some(guide) => {
                let mut kept = self.settings.clone();
                guide.keep.put(&mut kept);
                saver.save(&kept);
            }
            None => saver.save(&self.settings),
        }
    }

    pub(super) fn go(&mut self, to: Route) {
        if self.history.go(to) {
            self.arrived();
        }
    }

    /// (rim width px, corner radius px) the window frame wants now: none while it fills the screen.
    pub fn rim_target(&self) -> [f32; 2] {
        match self.settings.window.maximized || self.viewer.fullscreen || self.video.fullscreen {
            true => [0.0, 0.0],
            false => [crate::view::RIM, crate::view::WINDOW_RADIUS],
        }
    }

    /// Which sidebar row is lit now (1) and which not (0), by `Route::ALL`.
    pub(super) fn lit_target(&self) -> [f32; Route::ALL.len()] {
        // (a person's page keeps the People row lit)
        let now = match self.route() {
            Route::Person(_) => Route::People,
            Route::Category(_) => Route::Categories,
            r => r,
        };
        Route::ALL.map(|r| f32::from(u8::from(r == now)))
    }

    /// How lit `route`'s sidebar mark is at the app's `now`.
    pub fn lit(&self, route: Route) -> f32 {
        let i = Route::ALL.iter().position(|r| *r == route).unwrap_or(0);
        self.lit_x.get(i, self.now).clamp(0.0, 1.0)
    }

    /// The look the settings ask for now.
    pub(super) fn live_look(&self) -> crate::look_fade::Look {
        crate::look_fade::Look {
            theme: self.live_theme(),
            chrome: self.live_chrome(),
            lang: self.live_lang(),
        }
    }

    /// The live look is what the window draws, at once: no picture, none awaited.
    pub(super) fn look_now(&mut self) {
        self.look_fade.instant();
        self.look_fade.settle(self.live_look());
    }

    /// A new theme, mode or language: the last presented frame is asked for now (the renderer
    /// still holds the old one), the window keeps drawing the old look until it arrives, and the
    /// new look then comes in under it, fading it out (AC-TCF-1..3). Instant where no true old
    /// frame can be had: a window with no area, a changed size or scale (iced synchronises the new
    /// viewport before it runs the screenshot, so the old layers would be stretched), a fade that
    /// is still running (it simply goes on over the newer look: one read-back per fade).
    // ponytail: the interface size changes without a fade; a capture at the old scale needs the
    // renderer's own viewport.
    pub(super) fn follow_look(&mut self, now: Instant) -> Task<Message> {
        let geom = (self.device_scale(), self.window_size);
        if self.look_geom.replace(geom).is_some_and(|g| g != geom) {
            self.look_now();
            return Task::none();
        }
        if self.look_fade.pending().is_some() {
            return Task::none();
        }
        let live = self.live_look();
        match self.look_fade.shown() {
            Some(shown) if shown.same(&live) => return Task::none(),
            Some(_) => {}
            None => {
                self.look_fade.settle(live);
                return Task::none();
            }
        }
        let size = self.window_size;
        let window = self
            .window
            .filter(|_| size.width >= 1.0 && size.height >= 1.0);
        let (Some(window), false) = (window, self.look_fade.busy(now)) else {
            // (a running fade is not dropped: it goes on over the newer look)
            self.look_fade.settle(live);
            if window.is_none() {
                self.look_fade.instant();
            }
            return Task::none();
        };
        match self.look_fade.ask(now) {
            Some(ticket) => iced::window::screenshot(window).map(move |s| {
                let shot = crate::look_fade::Shot::new(
                    s.size.width,
                    s.size.height,
                    s.rgba,
                    s.scale_factor,
                );
                Message::LookShot(ticket, shot, Instant::now())
            }),
            None => {
                self.look_now();
                Task::none()
            }
        }
    }

    /// Settings' page and its nav's list slide to what the state shows now (a dialog that has just
    /// opened is simply there).
    pub(super) fn follow_settings(&mut self, before: Modal, now: Instant) {
        use lucidra_kit::anim::Switch;
        let Modal::Settings(page) = self.modal else {
            return;
        };
        let was_open = matches!(before, Modal::Settings(_));
        let find = self.find.open();
        if *self.settings_pages.key() != page {
            let at = |p: SettingsPage| SettingsPage::ALL.iter().position(|x| *x == p);
            match was_open {
                true => {
                    let forward = at(page) >= at(*self.settings_pages.key());
                    self.settings_pages.go(page, forward, now);
                }
                false => self.settings_pages = Switch::slide(page, now),
            }
        }
        if *self.settings_find.key() != find {
            match was_open {
                true => {
                    self.settings_find.go(find, find, now);
                }
                false => self.settings_find = Switch::slide(find, now),
            }
        }
    }

    /// Ends the search: the field is empty, the page of the route shows again (the Timeline put
    /// back where it was, by `update`'s grid follow-up).
    pub(super) fn end_search(&mut self) {
        self.library.clear_search();
        self.search.clear();
    }

    pub(super) fn arrived(&mut self) {
        self.thaw_recent();
        self.end_search();
        // the page slides in from the side the navigation came from (`nav_back`: Back)
        let forward = !std::mem::take(&mut self.nav_back);
        match self.route() {
            Route::Category(id) => self.library.open_category(id),
            Route::Categories => self.library.load_categories(),
            Route::People => self.library.open_people(false),
            Route::PeopleHidden => self.library.open_people(true),
            Route::Person(id) => {
                // (the person's picture is on the People page's list: read it too)
                self.library.open_person(id);
                self.library.open_people(false);
            }
            _ => {}
        }
        self.pages.go(self.route(), forward, self.now);
        // (only a page with a grid has tiles to bring in: no clock for the others)
        if self.shown_grid().is_some() {
            self.library.stagger.restart(self.now);
        }
        self.settings.last_route = self.route().setting_id();
        self.remember();
    }

    /// The song stage's cover and words follow the track (AC-ML-5): a new one fades over the old;
    /// the stage opening shows them as they are (its own grow-in is the motion); closed, nothing
    /// is kept.
    pub(super) fn follow_stage(&mut self, now: Instant) {
        let key = match self.song_expanded() {
            true => crate::view::song::words_key(self, crate::i18n::s()),
            false => None,
        };
        // (the folded copy is let go once it is gone)
        if self.stage_fold.is_some() && !self.fades.stage_out.visible() {
            self.stage_fold = None;
        }
        if key == self.stage_key {
            return;
        }
        self.stage_key = key;
        // the stage closing: its words are kept for the copy that folds away, as it was (the
        // queue may be cleared by then)
        if key.is_none() {
            self.stage_fold = self.stage.value().clone();
        }
        let words = key.and_then(|_| crate::view::song::words(self, crate::i18n::s()));
        match (self.stage.value().is_some(), words) {
            (false, Some(w)) => self.stage = lucidra_kit::anim::Crossfade::pages(Some(w), now),
            (true, Some(w)) => {
                self.stage.show(Some(w), now);
            }
            (true, None) => self.stage = lucidra_kit::anim::Crossfade::pages(None, now),
            (false, None) => {}
        }
    }

    /// The notes over the media turn toward what the state asks (AC-ML-5).
    pub(super) fn follow_notes(&mut self, now: Instant) {
        let volume = crate::notes::Volume::of(self);
        let asked = crate::notes::Asked {
            wrap: self
                .viewer
                .note
                .filter(|_| self.viewer.shown)
                .map(|(_, w)| w),
            copied: self.toast_wanted(),
            volume: self.video.volume_note.map(|_| volume),
            zoom_menu: self.viewer.menu && self.viewer.shown,
            minimap: self.viewer.shown && self.viewer.minimap_shown(),
            video_menu: self.video.menu.filter(|_| self.video.covers()),
            video_card: crate::notes::Card::of(&self.video),
            files: self
                .viewer
                .shown
                .then(|| self.viewer.edits.line())
                .flatten(),
            tv: self.video.tv_note(),
            cast: (self.video.cast.active()).then(|| self.video.cast.back().cloned()),
        };
        self.notes.follow(asked, now);
    }
}
