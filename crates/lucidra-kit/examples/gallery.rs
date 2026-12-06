// SPDX-License-Identifier: GPL-3.0-or-later
//! The kit gallery in a real window, with theme and direction toggles:
//!
//! ```sh
//! cargo run -p lucidra-kit --example gallery --features testing
//! # no display: draw it headlessly instead (both themes x LTR/RTL at 1x)
//! cargo run -p lucidra-kit --example gallery --features testing -- --png <dir>
//! ```
//!
//! The golden sheets (`tests/fixtures/kit/`) show every state of every component; this window
//! shows a few of them live (hover, press, focus with Tab) on the GPU renderer (wgpu, falling
//! back to tiny-skia where no adapter exists).
use iced::widget::{column, container, text as iced_text};
use iced::{Element, Fill, Size};
use lucidra_kit::testing::{Direction, ThemeId};
use lucidra_kit::tokens::Role;
use lucidra_kit::{
    button, card, chip, dir, floating_card, focus, page_head, progress, scroll, section, segmented,
    setting_row, slider, text, themes, toast,
};

#[derive(Debug, Clone)]
enum Message {
    Theme(ThemeId),
    Direction(Direction),
    Volume(u8),
    Toggle(bool),
    Pressed,
}

struct Gallery {
    theme: ThemeId,
    direction: Direction,
    volume: u8,
    on: bool,
    presses: usize,
}

impl Gallery {
    fn new() -> Self {
        text::load();
        Gallery {
            theme: ThemeId::Sapphire,
            direction: Direction::Ltr,
            volume: 40,
            on: true,
            presses: 0,
        }
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Theme(t) => self.theme = t,
            Message::Direction(d) => self.direction = d,
            Message::Volume(v) => self.volume = v,
            Message::Toggle(on) => self.on = on,
            Message::Pressed => self.presses += 1,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        // The kit's parts read the theme and direction while they are built.
        themes::set(self.theme.theme());
        let _dir = dir::scope(self.direction.is_rtl());
        let ar = self.direction.is_rtl();
        let s = |latin: &'static str, arabic: &'static str| if ar { arabic } else { latin };

        const THEMES: [(ThemeId, &str); 2] = [
            (ThemeId::Sapphire, "Sapphire"),
            (ThemeId::Daylight, "Daylight"),
        ];
        const DIRS: [(Direction, &str); 2] = [(Direction::Ltr, "LTR"), (Direction::Rtl, "RTL")];

        let controls = section::section(Some(s("Gallery", "المعرض")), None, || {
            vec![
                setting_row::row(
                    setting_row::title(s("Theme", "السمة")),
                    s("Daylight or Sapphire", "نهاري أو ياقوتي"),
                    segmented::segmented(&THEMES, self.theme, self.theme, 1.0, Message::Theme),
                ),
                setting_row::row(
                    setting_row::title(s("Direction", "الاتجاه")),
                    s("Left to right or right to left", "من اليسار أو من اليمين"),
                    segmented::segmented(
                        &DIRS,
                        self.direction,
                        self.direction,
                        1.0,
                        Message::Direction,
                    ),
                ),
                setting_row::row(
                    setting_row::title(s("Volume", "الصوت")),
                    s("A slider", "منزلق"),
                    slider::slider(0..=100, self.volume, " %", Message::Volume),
                ),
                setting_row::row(
                    setting_row::title(s("Autoplay", "تشغيل تلقائي")),
                    s("A switch", "مفتاح"),
                    segmented::boolean(
                        s("Autoplay", "تشغيل تلقائي"),
                        [s("Off", "إيقاف"), s("On", "تشغيل")],
                        self.on,
                        Message::Toggle,
                    ),
                ),
            ]
        });

        let buttons = dir::row([
            button::button(
                button::label(s("Browse…", "استعراض…")),
                button::Kind::Elevated,
                Some(Message::Pressed),
            ),
            button::button(
                button::cta_label(s("Import", "استيراد"), Some(format!("{}", self.presses))),
                button::Kind::Accent,
                Some(Message::Pressed),
            ),
            button::button(
                button::label(s("Move to Trash", "نقل إلى المهملات")),
                button::Kind::Danger,
                Some(Message::Pressed),
            ),
        ])
        .spacing(8)
        .align_y(iced::Center);

        let chips = dir::row([
            chip::status(s("Indexed", "مفهرس"), chip::Tone::Ok),
            chip::status(s("Scanning", "جارٍ الفحص"), chip::Tone::Busy),
            chip::tag(s("Experimental", "تجريبي")),
            toast::toast(s("Saved", "تم الحفظ"), toast::Tone::Ok, 16.0),
        ])
        .spacing(8)
        .align_y(iced::Center);

        let info = card::card(
            column![
                text::text(Role::ROW_TITLE, s("Library", "المكتبة")),
                text::sub(
                    Role::ROW_DESC,
                    s("12,480 photos · 312 videos", "12,480 صورة · 312 فيديو")
                ),
                progress::bar(f32::from(self.volume) / 100.0),
            ]
            .spacing(8),
        );

        let page = column![
            page_head::page_head(
                '\u{e154}', // lucide "search"
                s("Lucidra kit", "عُدّة لوسيدرا"),
                s(
                    "Ported from OpenCircle; every state is in the golden sheets.",
                    "منقولة من OpenCircle؛ كل حالة في الصور المرجعية."
                ),
                None,
            ),
            controls,
            buttons,
            chips,
            info,
            iced_text(""),
        ]
        .spacing(16)
        .padding(24);

        let body = floating_card::floating_card(scroll::scroll(page))
            .width(Fill)
            .height(Fill);
        let window = container(focus::scope(body))
            .padding(12)
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style::default().background(themes::c().sidebar));
        window.into()
    }
}

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, out] = args.as_slice()
        && flag == "--png"
    {
        for theme in ThemeId::ALL {
            for direction in Direction::ALL {
                let mut g = Gallery::new();
                (g.theme, g.direction) = (theme, direction);
                let path = std::path::Path::new(out).join(format!(
                    "gallery-{}-{}@1x.png",
                    theme.id(),
                    direction.id()
                ));
                lucidra_kit::testing::render_png(
                    || g.view(),
                    Size::new(760.0, 720.0),
                    1.0,
                    theme,
                    direction,
                    &path,
                )
                .expect("the gallery renders");
                println!("{}", path.display());
            }
        }
        return Ok(());
    }
    iced::application(Gallery::new, Gallery::update, Gallery::view)
        .title("Lucidra kit gallery")
        .window_size(Size::new(760.0, 720.0))
        .default_font(text::ui_font())
        .run()
}
