// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window (`design/canvas/LibraryTimeline.dc.html`, design spec §10.1): the calm pane,
//! a 48 px bar of rounded controls (back, forward, search), the sidebar card and the content
//! card; Settings and the shortcut sheet float over it as dialogs.
//!
//! A pure function of `State`: no IO, no clock. The 48 px bar is the window's title bar (ADR 0009):
//! Lucidra draws it (logo, name, back / forward, the search field centred, the window buttons),
//! drags the window from its free space and resizes it from invisible edges.
pub mod activity;
pub mod context;
pub mod current;
mod film_list;

/// Films round the playing one whose frames Up next asks for.
pub(crate) fn film_list_near() -> usize {
    film_list::NEAR
}
mod categories;
mod category;
pub(crate) mod cd;
pub(crate) mod drive;
mod drop;
mod favorites;
mod films;
mod found;
pub mod library;
mod link;
mod music;
pub mod onboarding;
pub mod opened;
pub mod origin;
pub mod people;
pub(crate) mod photo;
pub mod pill;
#[cfg(test)]
mod pill_tests;
mod player;
pub mod search;
pub mod search_window;
pub mod settings;
mod settings_mode;
pub mod shortcuts;
pub mod song;
pub mod sort;
pub mod storage;
pub(crate) mod surface;
pub mod video;
mod video_bar;
mod video_cast;
pub(crate) mod video_cut;
mod video_marks;
mod video_menus;
mod video_record;
pub mod video_zoom;
mod videos;
pub mod viewer;

use iced::widget::{Space, column, container, mouse_area, stack};
use iced::{Border, Center, Element, Fill, Padding, Point};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::fade::Shift;
use lucidra_kit::icon::Icon;
use lucidra_kit::icon_button;
use lucidra_kit::motion::Moving;
use lucidra_kit::sidebar::{self, Group as SideGroup, Item, Sidebar};
use lucidra_kit::text;
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::{Role, settings::CARD_RADIUS, settings::GUTTER, settings::HEADER};
use lucidra_kit::tooltip::{Why, hint};
use lucidra_kit::{dir, field, floating_card, focus, header, logo, modal};

use crate::app::{Group, Message, Modal, SEARCH_ID, State};
use crate::i18n::{self, Strings};
use crate::route::{Route, Soon};

/// The search field at its widest: 480 (polish 2026-12-07, proposal §3.3; was 560).
pub const SEARCH_W: f32 = 480.0;

/// A viewer or player coming up grows in from 0.94, fully opaque from the first frame (`HERO`,
/// AC-ML-5; PLAN §2 "show something immediately": a fade from 0 drew an empty window first);
/// at rest it is `build()` as it is.
fn hero_look(state: &State) -> (f32, Shift) {
    let centre = Point::new(
        state.window_size.width / 2.0,
        state.window_size.height / 2.0,
    );
    (
        1.0,
        state
            .fades
            .hero
            .shift(lucidra_kit::motion::HERO_ENTER, centre),
    )
}

fn hero<'a>(
    state: &'a State,
    build: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let (alpha, shift) = hero_look(state);
    crate::fades::layer(alpha, shift, build).unwrap_or_else(|| Space::new().into())
}

/// The song stage leaving (`HERO` exit): a copy of it, fading, over the library; it takes no
/// press. An empty space at rest.
fn stage_out<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let f = &state.fades.stage_out;
    match f.visible() {
        // (the words go first over the stage's own opaque backdrop, which then fades over the
        // library: no frame shows the library through the words, owner 2026-12-15)
        true => {
            let a = crate::fades::Fades::alpha(f, false);
            let backdrop = crate::fades::faded((a * 2.0).min(1.0), || {
                lucidra_kit::media::stage(
                    lucidra_kit::media::Stage::Theme,
                    Space::new().width(Fill).height(Fill),
                )
            });
            let words = crate::fades::faded((a * 2.0 - 1.0).max(0.0), || {
                song::view_as(state, s, state.stage_fold.as_ref())
            });
            lucidra_kit::context_menu::inert(
                stack![backdrop, words].width(Fill).height(Fill).into(),
            )
        }
        false => Space::new().into(),
    }
}

/// The whole window.
pub fn view(state: &State) -> Element<'_, Message> {
    state.apply();
    let _dir = dir::scope(state.rtl());
    let s = i18n::s();
    // an open image covers the library (the Viewer is its own full-window page)
    let base = match (state.video.covers(), state.viewer.shown) {
        (true, _) => hero(state, || video::view(state, s)),
        (false, true) => hero(state, || viewer::view(state, s)),
        // the song's expanded view takes the whole window like the Viewer (AC-FP-7)
        (false, false) if state.song_expanded() => hero(state, || song::view(state, s)),
        // (the library, and over it the song stage folding into the pill as a drawn copy: the
        // slot is always there, empty at rest, so the library's widgets keep their state)
        (false, false) => stack![
            pane(
                column![top_bar(state, s), activity::cards(state, s, body(state, s))]
                    .width(Fill)
                    .height(Fill),
            ),
            stage_out(state, s),
            // (the glass pipeline made while idle, AC-FO-2: draws nothing; an empty space after)
            match state.warm.drawing() {
                true => lucidra_kit::glass::warm(),
                false => iced::widget::Space::new().into(),
            }
        ]
        .width(Fill)
        .height(Fill)
        .into(),
    };
    // a dialog traps the keyboard focus: only its own content is a focus scope then; the window
    // buttons stay over its dim. It fades in with its dim (`motion::DIALOG`, growing 0.9 -> 1
    // and rising 12 px: `DIALOG_ENTER`) and out (a drawn copy while `state.modal` is already `None`); the focus moves at once.
    let centre = Point::new(
        state.window_size.width / 2.0,
        state.window_size.height / 2.0,
    );
    let (modal_now, alpha, shift) =
        state
            .fades
            .dialog_look(state.modal, centre)
            .unwrap_or((Modal::None, 1.0, Shift::NONE));
    // (closed already, only fading out: it takes no click, key or focus)
    let open = crate::fades::base_of(state.modal);
    let ghost = open == Modal::None && modal_now != Modal::None;
    // (the search window: its own fade; the page under it takes no focus while it shows)
    let search = state
        .fades
        .search_look(state.modal, search_window::centre(state.window_size));
    // (leaving: the page under it is live again)
    let live = search.is_none() && (modal_now == Modal::None || open == Modal::None);
    // THE PAGE KEEPS ITS PLACE IN THE WIDGET TREE: it is always the first layer here, in the same
    // wrapper, and a dialog is only ever the layer after it. A dialog that wrapped the page made
    // it a new widget, so it lost its scroll and jumped to its top (owner 2026-12-23).
    let base = focus::scope_if(live, base);
    let clear = || -> Element<'_, Message> { Space::new().width(Fill).height(Fill).into() };
    // the Remove confirm asked from Settings, over it, with a fade of its own (Settings stays);
    // when the whole stack closes it fades with Settings, as a closed copy
    let with_confirm = |under| confirm_over(state, s, centre, under);
    let dialog: Element<'_, Message> = match modal_now {
        Modal::None | Modal::Search => match search {
            Some((alpha, ghost, shift)) => {
                search_window::over(state, s, clear(), alpha, shift, ghost)
            }
            None => Space::new().into(),
        },
        Modal::Settings(page) => stack![
            with_confirm(modal::layered_blurred(
                clear(),
                || focus::scope(settings::view(state, page, s)),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            )),
            caption_layer(state, s)
        ]
        .into(),
        Modal::Shortcuts if state.video.covers() => stack![
            video::shortcuts(clear(), s, (alpha, shift), ghost),
            caption_layer(state, s)
        ]
        .into(),
        Modal::Shortcuts => stack![
            modal::over_fading(
                clear(),
                || focus::scope(shortcuts::view(state, s)),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
        Modal::FindNames => stack![
            modal::over_fading(
                clear(),
                || modal::card(cd::find_names(s), REMOVE_W),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
        Modal::ClearCache => stack![
            modal::over_fading(
                clear(),
                || modal::card(clear_cache(s), REMOVE_W),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
        // the welcome guide and What's new: one card over the blurred page (AC-ONBOARD-2); a press
        // on the dim does nothing, only the card's own buttons and keys close it
        Modal::Welcome | Modal::WhatsNew => stack![
            modal::layered_blurred(
                clear(),
                || focus::scope(match modal_now {
                    Modal::Welcome => onboarding::guide(state, s),
                    _ => onboarding::news(state, s),
                }),
                Message::Guide(crate::onboarding::Msg::Noop),
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
        // (a confirm asked from the tree; from Settings it is `with_confirm`'s)
        // (the delete card: low over the grid, centred left to right, the page dimmed)
        Modal::EmptyTrash => stack![
            modal::over_fading_low(
                clear(),
                || crate::trash::view::empty_card(state, s),
                Message::Trash(crate::trash::Msg::Cancel),
                alpha,
                shift,
                ghost,
                lucidra_kit::confirm_card::CONFIRM_LIFT * state.window_size.height,
            ),
            caption_layer(state, s)
        ]
        .into(),
        Modal::RemoveFolder(id, _) => stack![
            modal::over_fading(
                clear(),
                || modal::card(remove_folder(state, id, s), REMOVE_W),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
        // (over a film in the player's dark, as its shortcuts)
        Modal::OpenLink => stack![
            link::over(clear(), state, s, (alpha, shift), ghost),
            caption_layer(state, s)
        ]
        .into(),
        Modal::ConfirmXmp(_) => stack![
            modal::over_fading(
                clear(),
                || modal::card(confirm_xmp(state, s), REMOVE_W),
                Message::CloseModal,
                alpha,
                shift,
                ghost,
            ),
            caption_layer(state, s)
        ]
        .into(),
    };
    let window: Element<'_, Message> = stack![base, dialog].into();
    // The layers over the window are always there, empty and inert at rest: a layer that came and
    // went would change the root of the widget tree and reset every widget's state (a scrolled
    // Settings, the focus) on each theme change and file drag.
    // the open right-click menu over the app's own surfaces (over media it is drawn inside the
    // media view, on the chrome's glass)
    let menu = context::layer(state, lucidra_kit::context_menu::Face::Flat, s);
    // a menu's launch that failed, in words, until dismissed (no timer)
    let failure = context::failure(state, s);
    // the drop target while files are held over the window (it takes no press of its own)
    let target = (state.drop_over).view(state.now, None, |held| drop::target(state, held, s));
    // a CD that can't be read
    let disc = cd::trouble(state, s);
    // the tour's notes (always a slot, empty at rest)
    let tour = onboarding::tour_layer(state, s);
    let none = || Space::new().into();
    let copied = context::copied(state, s);
    let trash = state.prefs.trash.as_ref().map(|t| trash_card(state, t, s));
    // the selection's action bar and the Undo toast stand over the page, empty at rest
    let bar = crate::select::view::action_bar(state, s);
    let toasts = crate::undo::view::layer(state, s);
    let pill = crate::trash::view::pill(state, s);
    let tnote = crate::trash::view::note(state);
    // (as big as the window whichever of them is there: a stack is as big as its first layer, and
    // the selection's bar is an empty space at rest)
    let bars = current::frosted_foot(
        state,
        stack![bar, pill, tnote, toasts]
            .width(Fill)
            .height(Fill)
            .into(),
    );
    let window: Element<'_, Message> = stack![
        window,
        bars,
        menu.unwrap_or_else(none),
        failure.unwrap_or_else(none),
        trash.unwrap_or_else(none),
        copied.unwrap_or_else(none),
        target.unwrap_or_else(none),
        disc.unwrap_or_else(none),
        tour.unwrap_or_else(none),
    ]
    .into();
    // a new theme, mode or language: the old frame over the whole window, its rim too (outside
    // `frame`), fading away (AC-TCF-1). Its slot is always there, empty at rest, like the layers
    // above.
    let old = (state.look_fade.show(state.now)).map(|(shot, alpha)| old_frame(shot, alpha));
    stack![
        frame(state, lucidra_kit::context_menu::root(window)),
        old.unwrap_or_else(none)
    ]
    .into()
}

/// The old frame over the window at `alpha`, fading away (it takes no press, AC-TCF-4): its
/// strips one under the other, each the height it was taken at.
fn old_frame<'a>(shot: &crate::look_fade::Shot, alpha: f32) -> Element<'a, Message> {
    let alpha = alpha.clamp(0.0, 1.0);
    let strips = shot.strips().map(|(picture, height)| {
        iced::widget::image(picture.clone())
            .width(Fill)
            .height(height)
            .content_fit(iced::ContentFit::Fill)
            .opacity(alpha)
            .into()
    });
    lucidra_kit::context_menu::inert(iced::widget::Column::with_children(strips).into())
}

/// The Move to Trash confirm card (the shared card, with its "Don't ask again" tick).
fn trash_card<'a>(
    state: &'a State,
    ask: &'a crate::prefs::TrashAsk,
    s: &'static Strings,
) -> Element<'a, Message> {
    use crate::prefs::Msg as P;
    lucidra_kit::confirm_card::layer(
        s.trash_q,
        lucidra_kit::confirm_card::Action {
            glyph: lucidra_kit::icon::Icon::Trash,
            danger: true,
            name: ask.name.as_str().into(),
            line: s.trash_action_d.into(),
            on_press: Message::Prefs(P::TrashConfirm),
        },
        Some(lucidra_kit::confirm_card::Check {
            label: s.dont_ask,
            on: ask.dont_ask,
            on_press: Message::Prefs(P::TrashTick(!ask.dont_ask)),
        }),
        s.m_cancel,
        state.window_size.height,
        Message::Prefs(P::TrashCancel),
    )
}

/// `under` with the Remove confirm over it, when one is asked from Settings (or fading out).
fn confirm_over<'a>(
    state: &'a State,
    s: &'static Strings,
    centre: Point,
    under: Element<'a, Message>,
) -> Element<'a, Message> {
    // Reset all settings: the shared confirm card over Settings (AC-SET2-5)
    if state.prefs.reset_ask && matches!(state.modal, Modal::Settings(_)) {
        return lucidra_kit::confirm_card::over(
            under,
            s.reset_q,
            lucidra_kit::confirm_card::Action {
                glyph: lucidra_kit::icon::Icon::Refresh,
                danger: true,
                name: s.reset_action.into(),
                line: s.reset_action_d.into(),
                on_press: Message::Prefs(crate::prefs::Msg::ResetConfirm),
            },
            None,
            s.m_cancel,
            state.window_size.height,
            Message::Prefs(crate::prefs::Msg::ResetCancel),
        );
    }
    // People's opt-in and Delete all face data: the same card (AC-PEOPLE-1b, 10)
    if matches!(state.modal, Modal::Settings(_))
        && let Some(card) = settings::people_confirm(state, s)
    {
        return stack![under, card].into();
    }
    if matches!(state.modal, Modal::Settings(_)) {
        return settings::service_dialogs::over(state, s, under);
    }
    match state.fades.confirm_look(state.modal, centre) {
        Some((Modal::RemoveFolder(id, _), a, shift, inert)) => modal::over_fading(
            under,
            || modal::card(remove_folder(state, id, s), REMOVE_W),
            Message::CloseModal,
            a,
            shift,
            inert,
        ),
        Some((Modal::ConfirmXmp(_), a, shift, inert)) => modal::over_fading(
            under,
            || modal::card(confirm_xmp(state, s), REMOVE_W),
            Message::CloseModal,
            a,
            shift,
            inert,
        ),
        _ => under,
    }
}

/// The confirm's width.
const REMOVE_W: f32 = 420.0;

/// "Remove folder from library…" asks first, naming the folder (its path): its files stay on
/// disk (flow 7 §3.6, AC-LIB-1).
fn remove_folder<'a>(state: &'a State, id: i64, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::button::{self, Kind};
    let path = (state.library.catalog.as_ref())
        .and_then(|c| c.roots.iter().find(|r| r.id == id))
        .map(|r| r.path.to_string_lossy().into_owned())
        .unwrap_or_default();
    modal::pad(vec![
        modal::header(s.m_remove_title, None, Message::CloseModal),
        // (at the reading start, as the dialog's other words)
        container(text::own(Role::NOTE, path))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        container(text::sub(Role::ROW_DESC, s.m_remove_body))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        modal::buttons(vec![
            button::cancel(
                button::label(s.m_cancel),
                Kind::Elevated,
                Message::CloseModal,
            ),
            button::button(
                button::label(s.m_remove),
                Kind::Elevated,
                Some(Message::RemoveFolderConfirmed(id)),
            ),
        ]),
    ])
}

/// "Clear the thumbnail cache?" asks first (the Storage card's Clear cache…): the thumbnails are
/// made again as you browse, the photos are never touched.
fn clear_cache<'a>(s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::button::{self, Kind};
    modal::pad(vec![
        modal::header(s.sto_confirm_title, None, Message::CloseModal),
        container(text::sub(Role::ROW_DESC, s.sto_confirm_body))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        modal::buttons(vec![
            button::cancel(
                button::label(s.m_cancel),
                Kind::Elevated,
                Message::CloseModal,
            ),
            button::button(
                button::label(s.sto_confirm_action),
                Kind::Elevated,
                Some(Message::ClearCacheConfirmed),
            ),
        ]),
    ])
}

/// "Write tags to sidecar files?" confirm card (AC-TAG-13).
fn confirm_xmp<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::button::{self, Kind};
    let body = i18n::fmt(s.xmp_confirm_d, &[&state.library.tagged_photos]);
    modal::pad(vec![
        modal::header(s.xmp_confirm_t, None, Message::CloseModal),
        container(text::sub(Role::ROW_DESC, body))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        modal::buttons(vec![
            button::cancel(
                button::label(s.m_cancel),
                Kind::Elevated,
                Message::CloseModal,
            ),
            button::button(
                button::label(s.xmp_confirm_a),
                Kind::Elevated,
                Some(Message::ConfirmXmp),
            ),
        ]),
    ])
}

/// Lucidra draws the window buttons (Windows, Linux); macOS keeps its native traffic lights,
/// which float over the bar's start (`titlebar_transparent`, ADR 0009).
const NATIVE_BUTTONS: bool = cfg!(target_os = "macos");
/// What macOS's traffic lights take at the bar's left.
const TRAFFIC_LIGHTS_W: f32 = 72.0;
/// The bar's two sides are this wide, so the search field is centred on the window: the end side
/// holds the widest pill state and the window buttons (the same width at every state).
const BAR_SIDE: f32 = 232.0;
/// Windows 11 rounds a window's corners by 8 px: the rim follows them.
pub const WINDOW_RADIUS: f32 = 8.0;

/// The window's 1 px rim (not while maximised) and the resize edges over everything (macOS:
/// the OS resizes and draws the edge).
fn frame<'a>(state: &'a State, window: Element<'a, Message>) -> Element<'a, Message> {
    if NATIVE_BUTTONS {
        return window;
    }
    // (fullscreen: no rim, no resize edges, as maximised)
    let maximised =
        state.settings.window.maximized || state.viewer.fullscreen || state.video.fullscreen;
    // (the rim and the corners glide to nothing and back: maximise, restore, full screen)
    let [rim, round] = state.rim.all(state.now);
    let rim = rim.max(0.0);
    let rimmed = container(window)
        .width(Fill)
        .height(Fill)
        .padding(rim)
        .style(move |_| container::Style {
            background: Some(themes::window().into()),
            border: Border::default()
                .rounded(round.max(0.0))
                .width(rim.min(1.0))
                .color(c().rim),
            ..container::Style::default()
        });
    header::with_edges(
        rimmed,
        header::Mode {
            resizable: true,
            maximised,
        },
        Message::Chrome,
    )
}

/// The window buttons in the UI language, acting on the window.
fn window_buttons<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    header::window_buttons(
        state.settings.window.maximized,
        state.maximise_hot,
        header::WindowButtonNames {
            minimise: s.minimise,
            maximise: s.maximise,
            restore: s.restore,
            close: s.close_window,
        },
        |c| Message::Chrome(c.into()),
    )
}

/// Whether the dialog layer draws the window buttons now (every dialog but Search, its fade
/// out included): the page under it then draws none of its own.
fn dialog_captions(state: &State) -> bool {
    let shown = state.fades.dialog_look(state.modal, Point::ORIGIN);
    let modal = shown.map_or(Modal::None, |look| look.0);
    !matches!(modal, Modal::None | Modal::Search)
}

/// Over a dialog's dim: the window buttons, still working (the window can be minimised,
/// maximised or closed while a dialog is open). No drag space: a press on the dim closes the
/// dialog, as everywhere else on it.
fn caption_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let buttons: Element<'a, Message> = match NATIVE_BUTTONS {
        true => Space::new().into(),
        // (over a film they stay light in a light theme too, as the Player's own)
        false if state.video.covers() => {
            lucidra_kit::media::chrome_dark(|| window_buttons(state, s))
        }
        false => window_buttons(state, s),
    };
    dir::row([Space::new().width(Fill).into(), buttons])
        .height(HEADER)
        .padding([0.0, BAR_PAD])
        .align_y(Center)
        .into()
}

/// `bar`, its free space dragging the window (a press its controls do not take).
fn drag_space<'a>(bar: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    mouse_area(bar)
        .on_press(Message::Chrome(header::Caption::Drag.into())) // mouse only: moves the window
        .into()
}

/// The dim behind a dialog: black 55 % in every theme, the same token as the kit's dialogs
/// (`fixed::MODAL_DIM`; polish 2026-12-07, it was the pane's colour at 93-94 %: light themes hid
/// the app, dark ones showed it).
pub fn scrim() -> iced::Color {
    lucidra_kit::tokens::fixed::MODAL_DIM
}

/// The window's own tone (`themes::window`: `track` dark, `sidebar` light), the cards float on it.
fn pane<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style::default().background(themes::window()))
        .into()
}

/// The title bar (ADR 0009, `LibraryTimeline.dc.html`): the Lucidra mark and name, back and
/// forward at the start, the search field centred, the window buttons at the end. Rounded
/// controls on the pane, no band of its own; its free space drags the window.
fn top_bar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let rtl = state.rtl();
    // the keys as seen: in RTL the back button is at the right, so Alt+→ goes back
    let (back_keys, forward_keys) = match rtl {
        false => ("Alt+←", "Alt+→"),
        true => ("Alt+→", "Alt+←"),
    };
    let back = nav_button(
        Icon::ChevronLeft.directed(),
        s.back,
        back_keys,
        state.history.can_back().then_some(Message::Back),
    );
    let forward = nav_button(
        Icon::ChevronRight.directed(),
        s.forward,
        forward_keys,
        state.history.can_forward().then_some(Message::Forward),
    );
    let search = match state.search_layer() {
        // (the window is up: the live field is in its layer, over the dim; this is its place)
        true => Space::new().width(Fill).into(),
        false => search_field(state, s, true),
    };
    let mark = lucidra_kit::fade::picture(logo::logo(LOGO))
        .width(LOGO)
        .height(LOGO);
    let name = text::text(Role::CARD_HEADING, s.app_name);
    let start = dir::row([
        mark.into(),
        name.into(),
        Space::new().width(4).into(),
        back,
        forward,
    ])
    .spacing(8)
    .align_y(Center);
    // macOS: the traffic lights sit at the left (in either language), Lucidra's buttons nowhere.
    // Elsewhere the mark lines up with the sidebar rows' icons (owner 2026-12-16).
    let start: Element<'a, Message> = match NATIVE_BUTTONS {
        true => iced::widget::row![Space::new().width(TRAFFIC_LIGHTS_W), start]
            .align_y(Center)
            .into(),
        false => container(start)
            .padding(dir::pad(Padding::ZERO.left(MARK_INSET)))
            .into(),
    };
    // (the status pill sits before the window buttons; both sides are one fixed width, so no
    // pill state moves the field: it is centred on the window, AC-ACT-1c)
    let buttons: Element<'a, Message> = match NATIVE_BUTTONS {
        true => Space::new().into(),
        false => window_buttons(state, s),
    };
    let end: Element<'a, Message> = dir::row([
        // (the tour's last mark points at it)
        crate::onboarding::anchor::anchor(
            crate::onboarding::Anchor::Pill,
            activity::pill::pill(state, s),
        ),
        Space::new().width(8).into(),
        buttons,
    ])
    .align_y(Center)
    .into();
    drag_space(bar_row(BAR_SIDE, start, search, end))
}

/// The bar's row: the two sides as wide, so the field is centred on the window.
fn bar_row<'a>(
    side: f32,
    start: Element<'a, Message>,
    middle: Element<'a, Message>,
    end: Element<'a, Message>,
) -> Element<'a, Message> {
    dir::row([
        container(start).width(side).align_x(dir::start()).into(),
        // (the field is centred between the window's top and the cards' top: `BODY_TOP`
        // extra room under the bar, half of it moved above the field)
        container(container(middle).max_width(SEARCH_W))
            .center_x(Fill)
            .padding(Padding {
                top: BODY_TOP,
                right: 16.0,
                bottom: 0.0,
                left: 16.0,
            })
            .into(),
        container(end).width(side).align_x(dir::end()).into(),
    ])
    .height(HEADER)
    .padding([0.0, BAR_PAD])
    .align_y(Center)
    .into()
}

/// The title bar's search field. `in_bar`: in the bar, where a press on it opens the search
/// window and it has its tooltip; in the window's layer it is the same field (the one id).
fn search_field<'a>(state: &'a State, s: &'static Strings, in_bar: bool) -> Element<'a, Message> {
    // (a library with nothing in it has nothing to search: the field says so)
    let hint_text = match state.library.empty() {
        true => s.search_nothing,
        false => s.search_placeholder,
    };
    let search = field::search_pill(hint_text, &state.search)
        .id(SEARCH_ID)
        .on_input(Message::Search)
        .on_submit(Message::SearchSubmit)
        .width(Fill);
    let search = match in_bar {
        true => search,
        false => search.style(|_, _| {
            field::pill_style(iced::widget::text_input::Status::Focused { is_hovered: false })
        }),
    };
    // (flow 7 §3.13: the edit menu)
    let search = lucidra_kit::context_menu::text_area(search, |at, sel, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::Text(crate::context::Field::Search, sel),
            at,
            key,
        ))
    });
    match in_bar {
        true => {
            let search = lucidra_kit::press::pressed(search, Message::OpenSearch);
            hint(search, s.search_label, Why::Keys("Ctrl+K"), tooltip_below())
        }
        // (in the window it is always the one that has the keyboard: lit at once, not when the
        // focus gets there)
        false => search,
    }
}

/// Over the search window's dim: the field where the bar has it, sharp and lit (the bar's own
/// place for it is empty then).
fn bar_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    bar_row(
        BAR_SIDE,
        Space::new().into(),
        search_field(state, s, false),
        Space::new().into(),
    )
}

/// The mark in the bar (the design's 22 px).
const LOGO: u32 = 22;
/// How far the start group moves in so the mark's left edge is over the sidebar rows' icons
/// (the body's gutter plus the icon's inset in its row, less the bar's own side padding).
pub const MARK_INSET: f32 = GUTTER + lucidra_kit::sidebar::ICON_INSET - BAR_PAD;
/// The bar's side padding: the window buttons sit 8 px from the window's edge (inside the rim).
pub const BAR_PAD: f32 = 8.0;
/// The window's rim while it is not maximised.
pub const RIM: f32 = 1.0;
/// The rim the window frame really draws (none where the OS draws the frame: macOS), so widths the
/// app computes ahead of layout equal the laid-out ones.
pub const FRAME_RIM: f32 = if NATIVE_BUTTONS { 0.0 } else { RIM };

fn tooltip_below() -> iced::widget::tooltip::Position {
    iced::widget::tooltip::Position::Bottom
}

fn nav_button<'a>(
    glyph: Icon,
    label: &'a str,
    keys: &'a str,
    on: Option<Message>,
) -> Element<'a, Message> {
    let b = icon_button::icon_button(glyph.glyph(), icon_button::State::default(), on);
    // (back and forward: familiar, no tooltip; Alt+arrows still work)
    lucidra_kit::tooltip::hint_for(glyph, b, label, Why::Keys(keys), tooltip_below())
}

/// The room between the title bar and the two cards. The search field (36 high) is centred
/// between the window's top and the cards' top (48 + this = 58 px): 11 px above and below
/// (owner 2026-12-15; it sat 6 above and 16 below).
pub const BODY_TOP: f32 = 10.0;

/// The sidebar and the content card, side by side (the sidebar at the start: right in RTL).
fn body<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    dir::row([nav(state, s), content(state, s)])
        .spacing(GUTTER)
        .padding(Padding {
            top: BODY_TOP,
            right: GUTTER,
            bottom: GUTTER,
            left: GUTTER,
        })
        .width(Fill)
        .height(Fill)
        .into()
}

fn item(route: Route, now: Route, s: &'static Strings) -> Item<'static, Message> {
    Item {
        icon: route.icon(),
        label: route.title(s),
        count: None,
        active: route == now,
        lit: None,
        on_press: Message::Go(route),
        id: Some(route.focus_id()),
        // (flow 7 §3.11: Collapse sidebar on every entry, Add folder… on the library's)
        on_menu: Some(Box::new(move |at, key| {
            Message::Ctx(crate::context::Msg::Open(
                crate::context::Place::Sidebar(route),
                at,
                key,
            ))
        })),
    }
}

/// The sidebar's data: groups, their rows and what is open.
fn nav<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use Route::*;
    let now = state.route();
    // (the open page's mark is handed from row to row: each row's `lit` follows its glide)
    let item = |r: Route, now: Route, s: &'static Strings| Item {
        lit: Some(state.lit(r)),
        ..item(r, now, s)
    };
    // (counts from the catalog snapshot, formatted once per catalog; none until it is there)
    let counted = |route: Route, it: Item<'a, Message>| -> Item<'a, Message> {
        let lib = &state.library;
        let at = match route {
            Timeline => 0,
            Folders => 1,
            Music => 2,
            Videos => 3,
            Favorites => 4,
            Films => 5,
            Trash => {
                let n = state.trash.summary.count;
                return Item {
                    count: (n > 0).then_some(state.trash.count_label.as_str()),
                    ..it
                };
            }
            People => {
                return Item {
                    count: lib
                        .people
                        .list
                        .as_ref()
                        .filter(|l| !l.hidden)
                        .map(|l| l.count.as_str()),
                    ..it
                };
            }
            Categories => {
                let n = lib.categories.tiles.len();
                return Item {
                    count: (n > 0).then_some(lib.categories.count.as_str()),
                    ..it
                };
            }
            _ => return it,
        };
        Item {
            count: lib.catalog.is_some().then(|| lib.counts[at].as_str()),
            ..it
        }
    };
    // a group's rows: the routes on the list that are not hidden (a group with none is not drawn)
    let group = |g: Group, label: &'static str, routes: &[Route]| SideGroup {
        label,
        open: state.group_open(g),
        on_toggle: Message::ToggleGroup(g),
        items: routes
            .iter()
            .filter(|r| !HIDDEN.contains(r) && (**r != People || state.settings.smart.faces))
            // (a library without films has no page of them)
            .filter(|r| {
                let some = |c: &std::sync::Arc<lucidra_library::Catalog>| !c.films.is_empty();
                **r != Films || now == Films || state.library.catalog.as_ref().is_some_and(some)
            })
            .map(|r| counted(*r, item(*r, now, s)))
            .collect(),
    };
    // ponytail: the Smart albums group (Ultrawide, 4K and above, Smart album) is hidden until smart
    // albums exist (owner 2026-12-15: after v0.1.0); its routes stay so saved settings still parse.
    // Take them off `HIDDEN` when the feature lands.
    // ponytail: Albums is hidden until albums exist (owner 2026-12-15: Favorites first, Albums wait); its
    // route stays so saved settings still parse. Take it off `HIDDEN`.
    // ponytail: the Tidy up group (Duplicates, Wallpapers) is hidden too (owner 2026-12-15: the
    // Organise page moves to v0.2); same routes kept, same way back.
    // (a group whose rows are all hidden is not drawn, title and all)
    const HIDDEN: [Route; 7] = [
        Albums,
        SmartAlbums,
        Ultrawide,
        FourK,
        NewSmartAlbum,
        Duplicates,
        Wallpapers,
    ];
    let collapsed = state.settings.sidebar.collapsed;
    // (every group's open/close motion goes with it by position, drawn or not)
    let groups = Group::ALL.map(|g| Some((state.group_x[g.index()], state.now)));
    sidebar::sidebar_with(
        Sidebar {
            groups: vec![
                group(
                    Group::YourMedia,
                    s.g_your_media,
                    &[Timeline, Music, Videos, Films],
                ),
                group(
                    Group::Collections,
                    s.g_collections,
                    &[Favorites, Albums, Folders, People, Categories],
                ),
                group(Group::Smart, s.g_smart, &[Ultrawide, FourK, NewSmartAlbum]),
                group(Group::Tidy, s.g_tidy, &[Duplicates, Wallpapers]),
            ],
            trash: counted(Trash, item(Trash, now, s)),
            meter: storage::row::meter(state, s),
            settings: Item {
                icon: Icon::Settings,
                label: s.settings,
                count: None,
                active: matches!(state.modal, Modal::Settings(_)),
                lit: None,
                on_press: Message::OpenSettings,
                id: Some("nav-settings"),
                // (flow 7 §3.11: Settings has no menu)
                on_menu: None,
            },
            collapsed,
            // (while it moves the row keeps the card's word as it fades: "Expand" is the rail's)
            toggle_label: match collapsed && !state.side.moving(state.now) {
                false => s.side_collapse,
                true => s.side_expand,
            },
            toggle_keys: "Ctrl+B",
            on_toggle: Message::ToggleSidebar,
        },
        Some((state.side, state.now)),
        &groups,
    )
}

/// The content card: the page's title and, until its feature lands, an honest placeholder.
fn content<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // the page switch (`PAGE`): the page on screen and, for 280 ms, the one leaving it, which
    // keeps its widget state (a scrolled grid slides out where it was scrolled)
    let pages = state.pages.view(state.now, |route| page(state, s, *route));
    // (the floating player stays where it is while the pages slide under it)
    // (the layer is always there, an empty space when nothing floats: a floating player that
    // came and went would change the pages' place in the tree and reset their scroll)
    let layer = current::layer(state, s).unwrap_or_else(|| Space::new().into());
    // (the notice banner over the card's top; always there, empty at rest, so the pages keep their place)
    stack![pages, layer, activity::banner::layer(state, s)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The page of `route` in its card.
fn page<'a>(state: &'a State, s: &'static Strings, route: Route) -> Element<'a, Message> {
    // the Music page is Recently played until the music library arrives (owner 2026-12-12);
    // the floating player shows over it as over every page (what plays is always on screen)
    // (the search window shows the results itself: the page under it stays the page)
    let results_here = state.searching() && state.modal != Modal::Search;
    if route == Route::Music && !results_here {
        return card(state, route, music::page(state, s));
    }
    // a search shows its results in the card of the page it was typed on
    if results_here && route == state.route() {
        let page = search::page(state, s);
        let page = match library::notice(state, s) {
            Some(line) => column![page, line].into(),
            None => page,
        };
        return card(state, route, page);
    }
    if route == Route::Trash {
        return card(state, route, crate::trash::view::page_view(state, s));
    }
    if route == Route::Favorites {
        let page = favorites::page(state, s);
        let page = match library::notice(state, s) {
            Some(line) => column![page, line].into(),
            None => page,
        };
        return card(state, route, page);
    }
    if route == Route::Films {
        return card(state, route, films::page(state, s));
    }
    if route == Route::Videos {
        let page = videos::page(state, s);
        let page = match library::notice(state, s) {
            Some(line) => column![page, line].into(),
            None => page,
        };
        return card(state, route, page);
    }
    // People, the hidden people and one person (docs/specs/people.md)
    if matches!(
        route,
        Route::People | Route::PeopleHidden | Route::Person(_)
    ) {
        let page = match route {
            Route::Person(id) => people::person_page(state, s, id),
            r => people::page(state, s, r == Route::PeopleHidden),
        };
        return card(state, route, page);
    }
    if route == Route::Categories {
        return card(state, route, categories::page(state, s));
    }
    if let Route::Category(id) = route {
        let page = category::page(state, s, id);
        let page = match library::notice(state, s) {
            Some(line) => column![page, line].into(),
            None => page,
        };
        return card(state, route, page);
    }
    if matches!(route, Route::Timeline | Route::Folders) {
        let body = match route {
            Route::Timeline => library::timeline(state, s),
            _ => library::folders(state, s),
        };
        let body = match library::notice(state, s) {
            Some(line) => column![body, line].into(),
            None => body,
        };
        return card(state, route, column![body]);
    }
    // (honest copy for a page not built yet: what it will do, never "app shell" talk)
    let (headline, body) = match route.soon() {
        Soon::Albums => (s.soon_albums, s.soon_albums_d),
        Soon::Smart => (s.soon_smart, s.soon_smart_d),
        Soon::Videos => (s.soon_videos, s.soon_videos_d),
        Soon::Duplicates => (s.soon_duplicates, s.soon_duplicates_d),
        Soon::Wallpapers => (s.soon_wallpapers, s.soon_wallpapers_d),
    };
    let title = container(text::line(Role::PAGE, route.title(s), c().text))
        .width(Fill)
        .padding(library::head_pad());
    let empty = empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: route.icon(),
        headline,
        body,
        primary: None,
        secondary: None,
        keys: &[],
    }));
    card(state, route, column![title, empty])
}

/// The content card of a page (the floating player's layer is over all pages, in `content`:
/// AC-FP-2, it replaces the docked bar).
fn card<'a>(
    state: &'a State,
    route: Route,
    page: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    // (a page that does not scroll — an empty state, a placeholder — keeps the floating player's
    // room below it, so it never covers the page's words; grids pad their own scroll content)
    let lib = &state.library;
    let scrolls = match route {
        _ if state.searching() => state.results_grid().is_some(),
        Route::Timeline | Route::Folders => {
            lib.catalog.as_ref().is_some_and(|c| !c.roots.is_empty())
        }
        Route::Videos => !lib.videos.order.is_empty() || lib.links + lib.discs > 0,
        Route::Films => lib.catalog.as_ref().is_some_and(|c| !c.films.is_empty()),
        Route::Favorites => !lib.favorites.order.is_empty(),
        Route::Category(_) | Route::Person(_) => !lib.category.ord.order.is_empty(),
        Route::Categories => !lib.categories.tiles.is_empty(),
        Route::People | Route::PeopleHidden => lib
            .people
            .list
            .as_ref()
            .is_some_and(|l| !l.people.is_empty()),
        Route::Music => lib.catalog.as_ref().is_some_and(|c| !c.songs.is_empty()),
        _ => false,
    };
    let room = match scrolls {
        true => 0.0,
        false => state.clearance(),
    };
    let page = column![page.into(), Space::new().height(room)];
    framed(page)
}

/// The content card: `widget`, as the sidebar card (polish 2026-12-07: it was the window's own
/// `bg`, parted only by a rim), its edge only where the tones are too close (OLED).
fn framed<'a>(page: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(page)
        .width(Fill)
        .height(Fill)
        .style(|_| floating_card::card_style(CARD_RADIUS))
        .into()
}

#[cfg(test)]
mod tests;
