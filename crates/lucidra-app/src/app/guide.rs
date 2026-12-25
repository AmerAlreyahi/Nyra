// SPDX-License-Identifier: GPL-3.0-or-later
//! The welcome guide, What's new and the tour inside the shell (docs/specs/onboarding.md): opening
//! them, answering their messages, applying what they decide. The logic and state are in
//! `onboarding/`; this is the part that touches `State`.
use iced::Rectangle;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use lucidra_core::folders;

use super::boot::VERSION;
use super::*;
use crate::onboarding::count::{self, Count};
use crate::onboarding::model::{Guide, Row};
use crate::onboarding::whats_new::{self, News};
use crate::onboarding::{Anchor, Msg as G, Show, Step, Tour, anchor, apply};

/// The Next button's focus id (the guide focuses it when it opens).
pub const NEXT_ID: &str = "guide-next";

/// How long after a page change the tour waits before it looks for its targets: the page's slide
/// is over.
const SETTLE: Duration = lucidra_kit::motion::PAGE_OPEN.saturating_mul(2);

impl State {
    /// The guide or What's new shows now (a dialog over the page).
    pub fn onboarding_open(&self) -> bool {
        matches!(self.modal, Modal::Welcome | Modal::WhatsNew)
    }

    /// Opens what start-up decided, once the window is up (`Message::Opened`).
    pub(super) fn show_pending(&mut self) -> Task<Message> {
        match std::mem::replace(&mut self.pending_show, Show::Nothing) {
            Show::Nothing => Task::none(),
            Show::Guide { prefilled } => self.open_guide(!prefilled, prefilled),
            Show::WhatsNew { from } => Task::done(Message::ShowWhatsNew(Some(from))),
        }
    }

    /// Opens the guide at step 1. `first_run`: the defaults (on / on / off); else the current
    /// settings. `reopened`: from Settings (or a pre-filled start): no coach mark at the end.
    pub fn open_guide(&mut self, first_run: bool, reopened: bool) -> Task<Message> {
        let remember = self.remember_focus();
        self.modal = Modal::Welcome;
        self.guide = Some(Box::new(Guide::new(&self.settings, first_run, reopened)));
        Task::batch([
            remember,
            iced::widget::operation::focus(NEXT_ID),
            // (a few stats on a thread of its own; the counts follow)
            Task::perform(
                crate::jobs::blocking("lucidra-guide-folders", folders::detect),
                |found| Message::Guide(G::Detected(found.unwrap_or_default())),
            ),
        ])
    }

    pub(super) fn open_news(&mut self, from: Option<String>) -> Task<Message> {
        let remember = self.remember_focus();
        self.modal = Modal::WhatsNew;
        self.news = Some(News { from });
        Task::batch([remember, iced::widget::operation::focus(NEXT_ID)])
    }

    /// The guide's, the tour's and What's new's messages.
    pub(super) fn guide_update(&mut self, msg: G) -> Task<Message> {
        match msg {
            G::Noop => {}
            G::Detected(found) => return self.detected(found),
            G::Counted(walk, path, count) => return self.counted(walk, path, count),
            G::Next | G::Enter if self.guide.as_ref().is_some_and(|g| g.confirm_faces) => {}
            G::Next => return self.step_to(true),
            G::Back => return self.step_to(false),
            G::Enter if self.tour.is_some() => return self.tour_next(),
            G::Enter if self.modal == Modal::WhatsNew => return self.news_close(),
            G::Enter => {
                let ready = self.guide.as_ref().is_some_and(|g| g.step == Step::Ready);
                return match ready {
                    true => self.close_guide(false),
                    false => self.step_to(true),
                };
            }
            G::Skip | G::Start => return self.close_guide(false),
            G::TakeTour => return self.close_guide(true),
            G::Toggle(path) => {
                if let Some(row) = self
                    .guide_mut()
                    .and_then(|g| g.rows.iter_mut().find(|r| r.path == path))
                    && !row.locked
                {
                    row.ticked = !row.ticked;
                }
            }
            G::AddFolder => {
                return crate::library::pick_folder_with(|p| Message::Guide(G::Added(p)));
            }
            G::Added(Some(path)) => self.add_row(path),
            G::Added(None) => {}
            G::Categories(on) => self.draft(|d| d.categories = on),
            G::Background(on) => self.draft(|d| d.background = on),
            G::Faces(true) => {
                if let Some(g) = self.guide_mut() {
                    g.confirm_faces = true;
                }
                return iced::widget::operation::focus(lucidra_kit::focus::CANCEL);
            }
            G::Faces(false) => {
                self.draft(|d| d.faces = false);
                return iced::widget::operation::focus(NEXT_ID);
            }
            G::FacesCancelled => {
                if let Some(g) = self.guide_mut() {
                    g.confirm_faces = false;
                }
                return iced::widget::operation::focus(NEXT_ID);
            }
            G::FacesConfirmed => {
                if let Some(g) = self.guide_mut() {
                    g.confirm_faces = false;
                    g.draft.faces = true;
                }
                return iced::widget::operation::focus(NEXT_ID);
            }
            G::UpdateCheck(on) => self.draft(|d| d.update_check = on),
            G::NetworkLink => {
                let task = self.close_guide(false);
                self.modal = Modal::Settings(SettingsPage::Network);
                return task;
            }
            G::Theme(id) => return self.pick_theme(id),
            G::Glass(style) => return self.step(Message::Glass(style)),
            G::Arrow(by) => return self.arrow(by),
            G::Query => return anchor::find(|found| Message::Guide(G::Anchors(found))),
            G::Anchors(found) => return self.anchors(found),
            G::TourNext => return self.tour_next(),
            G::TourBack => {
                if let Some(t) = self.tour.as_mut() {
                    t.at = t.at.saturating_sub(1);
                }
            }
            G::TourEnd => return self.tour_end(),
            G::Continue => return self.news_close(),
            G::Changelog => return self.step(Message::OpenLink(whats_new::CHANGELOG_URL)),
        }
        Task::none()
    }

    fn guide_mut(&mut self) -> Option<&mut Guide> {
        self.guide.as_deref_mut()
    }

    fn draft(&mut self, set: impl FnOnce(&mut crate::onboarding::model::Draft)) {
        if let Some(g) = self.guide_mut() {
            set(&mut g.draft);
        }
    }

    /// Esc while the guide, What's new or the tour shows (AC-ONBOARD-12): the faces confirm
    /// cancels, the tour's Skip tour, What's new closes, else Skip.
    pub(super) fn guide_escape(&mut self) -> Task<Message> {
        match () {
            _ if self.guide.as_ref().is_some_and(|g| g.confirm_faces) => {
                self.guide_update(G::FacesCancelled)
            }
            _ if self.tour.is_some() => self.tour_end(),
            _ if self.modal == Modal::WhatsNew => self.news_close(),
            _ => self.close_guide(false),
        }
    }

    // ---- steps ----

    /// Next (`forward`) or Back: Next writes the step's choices; the folder walk follows the step.
    fn step_to(&mut self, forward: bool) -> Task<Message> {
        let Some(mut g) = self.guide.take() else {
            return Task::none();
        };
        let here = g.step;
        let to = match forward {
            true => here.next(),
            false => here.back(),
        };
        let Some(to) = to else {
            self.guide = Some(g);
            return Task::none();
        };
        if forward {
            apply::commit(&g, here, &mut self.settings);
        }
        g.step = to;
        let mut tasks = vec![iced::widget::operation::focus(NEXT_ID)];
        if here == Step::Folders {
            g.stop_counting();
        }
        if to == Step::Folders {
            g.saw_folders = true;
        }
        let counting = matches!(to, Step::Folders) && !g.detecting;
        self.guide = Some(g);
        if counting {
            tasks.push(self.count_next());
        }
        Task::batch(tasks)
    }

    /// Start, Skip or Take the tour: the choices of this step are kept, the folders added (when
    /// step 2 was shown), the guide marked done; then the tour or the coach mark.
    fn close_guide(&mut self, tour: bool) -> Task<Message> {
        let Some(mut g) = self.guide.take() else {
            return Task::none();
        };
        g.stop_counting();
        let here = g.step;
        apply::commit(&g, here, &mut self.settings);
        let roots = apply::finish(&g, &mut self.settings, VERSION);
        for path in roots {
            self.library.found.retain(|f| f.path != path);
            self.library.send(lucidra_library::Cmd::AddRoot(path));
        }
        self.library.declined = self.declined();
        // (the guide is gone: `remember` now saves the look as it was last shown)
        self.remember();
        let close = self.close_modal();
        let coach = !g.reopened && !self.settings.onboarding.coach_seen;
        match (tour, coach) {
            (true, _) => Task::batch([close, self.begin_tour(false)]),
            (false, true) => Task::batch([close, self.begin_tour(true)]),
            _ => close,
        }
    }

    pub(crate) fn declined(&self) -> Vec<PathBuf> {
        (self.settings.onboarding.declined.iter())
            .map(PathBuf::from)
            .collect()
    }

    // ---- folders ----

    fn detected(&mut self, found: Vec<folders::Found>) -> Task<Message> {
        let declined = self.declined();
        let roots: Vec<PathBuf> = (self.library.catalog.as_ref())
            .map(|c| c.roots.iter().map(|r| r.path.clone()).collect())
            .unwrap_or_default();
        let Some(g) = self.guide_mut() else {
            return Task::none();
        };
        g.detecting = false;
        if g.reopened {
            g.rows = roots.iter().cloned().map(Row::in_library).collect();
        }
        for f in &found {
            if roots.iter().any(|r| crate::library::overlaps(r, &f.path)) {
                continue;
            }
            let mut row = Row::detected(f);
            row.ticked = f.ticked && !declined.contains(&f.path);
            g.rows.push(row);
        }
        match matches!(g.step, Step::Welcome | Step::Folders) {
            true => self.count_next(),
            false => Task::none(),
        }
    }

    /// The next folder still to count, one walk at a time (at most one thread).
    fn count_next(&mut self) -> Task<Message> {
        let Some(g) = self.guide_mut() else {
            return Task::none();
        };
        let Some(row) = g.rows.iter().find(|r| r.count == Count::Pending) else {
            return Task::none();
        };
        let (path, kind) = (row.path.clone(), row.kind);
        let stop = g
            .stop
            .get_or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone();
        let walk = g.walk;
        let answer = path.clone();
        Task::perform(
            crate::jobs::blocking("lucidra-guide-count", move || {
                count::walk(&path, kind, &stop)
            }),
            move |c| {
                Message::Guide(G::Counted(
                    walk,
                    answer.clone(),
                    c.unwrap_or(Count::Unknown),
                ))
            },
        )
    }

    fn counted(&mut self, walk: u64, path: PathBuf, count: Count) -> Task<Message> {
        let Some(g) = self.guide_mut() else {
            return Task::none();
        };
        if g.walk != walk {
            return Task::none();
        }
        if let Some(row) = g.rows.iter_mut().find(|r| r.path == path) {
            row.count = count;
            // (a folder that cannot be read shows unticked)
            if count == Count::Unreadable {
                row.ticked = false;
            }
        }
        self.count_next()
    }

    fn add_row(&mut self, path: PathBuf) {
        let Some(g) = self.guide_mut() else { return };
        // (a folder already listed, or one holding or inside another listed one, is not listed twice)
        if g.rows
            .iter()
            .any(|r| crate::library::overlaps(&r.path, &path))
        {
            return;
        }
        g.rows.push(Row::added(path));
    }

    // ---- look ----

    /// A theme preview was picked: it applies live (a light one sets mode Light, a dark one Dark).
    fn pick_theme(&mut self, id: &'static str) -> Task<Message> {
        let light = themes::THEMES.iter().find(|t| t.id == id).map(|t| t.light);
        let (mode, pick) = match light {
            Some(true) => (ThemeMode::Light, Message::LightTheme(id)),
            Some(false) => (ThemeMode::Dark, Message::DarkTheme(id)),
            None => return Task::none(),
        };
        Task::batch([self.step(pick), self.step(Message::Mode(mode))])
    }

    /// ← / → across the eight previews, light group first (mirrored in RTL).
    fn arrow(&mut self, by: i32) -> Task<Message> {
        if self
            .guide
            .as_ref()
            .is_none_or(|g| g.step != Step::Look || g.confirm_faces)
        {
            return Task::none();
        }
        let order = crate::view::onboarding::theme_order();
        let at = order
            .iter()
            .position(|t| t.id == self.theme().id)
            .unwrap_or(0) as i32;
        let by = if self.rtl() { -by } else { by };
        let to = (at + by).clamp(0, order.len() as i32 - 1) as usize;
        self.pick_theme(order[to].id)
    }

    // ---- the tour ----

    /// Starts the tour (or the coach mark): on the Timeline at its top, then the targets are found
    /// once the page has settled.
    fn begin_tour(&mut self, coach: bool) -> Task<Message> {
        self.tour = Some(Tour::new(coach));
        self.go(Route::Timeline);
        Task::batch([
            iced::widget::operation::snap_to(
                crate::library::TIMELINE_ID,
                iced::widget::operation::RelativeOffset::START,
            ),
            Task::perform(
                crate::jobs::blocking("lucidra-guide-wait", || std::thread::sleep(SETTLE)),
                |_| Message::Guide(G::Query),
            ),
        ])
    }

    fn anchors(&mut self, found: Vec<(Anchor, Rectangle)>) -> Task<Message> {
        let Some(t) = self.tour.as_mut() else {
            return Task::none();
        };
        t.found(found);
        // (nothing to point at: nothing shows, and nothing is marked seen)
        if t.current().is_none() {
            self.tour = None;
        }
        Task::none()
    }

    fn tour_next(&mut self) -> Task<Message> {
        match self.tour.as_mut() {
            Some(t) if t.at + 1 < t.marks.len() => {
                t.at += 1;
                Task::none()
            }
            _ => self.tour_end(),
        }
    }

    fn tour_end(&mut self) -> Task<Message> {
        self.tour = None;
        self.settings.onboarding.coach_seen = true;
        self.remember();
        Task::none()
    }

    /// The window changed size: the tour's targets moved.
    pub(super) fn tour_resized(&self) -> Task<Message> {
        match self.tour.as_ref().is_some_and(|t| !t.marks.is_empty()) {
            true => anchor::find(|found| Message::Guide(G::Anchors(found))),
            false => Task::none(),
        }
    }

    // ---- What's new ----

    fn news_close(&mut self) -> Task<Message> {
        self.news = None;
        self.settings.onboarding.last_seen_version = VERSION.to_string();
        self.remember();
        self.close_modal()
    }
}
