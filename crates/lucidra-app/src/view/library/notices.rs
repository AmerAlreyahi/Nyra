// SPDX-License-Identifier: GPL-3.0-or-later
//! The refusal, the notice and the progress line.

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

/// The title bar's line while indexing (`Indexing 2 of 3 folders · 84%` and a 100 px bar)
/// or syncing XMP sidecars (`Sidecars · 42/100`).
pub fn progress<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    // (`Appear`: the line fades in with the first scan event and out after the last, as a copy;
    // its bar glides to each share)
    if let Some(el) = state.indexing.view(state.now, None, |p| {
        let n = (p.done_roots + 1).min(p.of.max(1));
        let share = state.index_share.get(0, state.now).clamp(0.0, 1.0);
        let pct = (share * 100.0).round() as u32;
        let line = i18n::fmt(s.l_indexing, &[&n, &p.of.max(1), &pct]);
        let bar = container(lucidra_kit::progress::bar(share)).width(100);
        dir::row([text::sub(Role::META, line).into(), bar.into()])
            .spacing(10)
            .align_y(Center)
            .into()
    }) {
        return Some(el);
    }
    // ponytail: when feat/act-updates lands, feed Event::SidecarProgress into activity::feed Stage::Sidecars.
    let (done, total) = state.library.sidecars?;
    let share = match total {
        0 => 0.0,
        t => (done as f32 / t as f32).clamp(0.0, 1.0),
    };
    let line = format!("{} · {done}/{total}", s.act_stage_sidecars);
    let bar = container(lucidra_kit::progress::bar(share)).width(100);
    Some(
        dir::row([text::sub(Role::META, line).into(), bar.into()])
            .spacing(10)
            .align_y(Center)
            .into(),
    )
}
