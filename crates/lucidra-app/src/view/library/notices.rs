// SPDX-License-Identifier: GPL-3.0-or-later
//! The refusal and the notice.

use super::*;

/// Why a folder was not added, in words (AC-LIB-1).
pub fn refusal(r: &lucidra_library::Refusal, s: &'static Strings) -> String {
    use lucidra_library::Refusal as R;
    let p = |p: &std::path::Path| p.to_string_lossy().into_owned();
    match r {
        R::NotAFolder(x) => i18n::fmt(s.r_not_folder, &[&p(x)]),
        R::Duplicate(x) => i18n::fmt(s.r_duplicate, &[&p(x)]),
        R::Nested { path, other } => i18n::fmt(s.r_nested, &[&p(path), &p(other)]),
        R::Failed(why) => i18n::fmt(s.r_failed, &[why]),
    }
}

/// The page's notice line (a folder that was not added, a catalog that was replaced or did not
/// open), at the card's bottom in the warning colour; none when all is well.
pub fn notice<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let lib = &state.library;
    let words = match (&lib.refusal, &lib.notice) {
        (Some(r), _) => refusal(r, s),
        (None, Some(n)) => n.clone(),
        (None, None) => return None,
    };
    Some(
        container(
            dir::row([
                icon::icon(Icon::TriangleAlert, 13.0)
                    .color(fixed::WARN)
                    .into(),
                text::text(Role::NOTE, words).color(c().text_sub).into(),
            ])
            .spacing(8)
            .align_y(Center),
        )
        .width(Fill)
        .align_x(dir::start())
        .padding([10.0, PAD_X])
        .into(),
    )
}
