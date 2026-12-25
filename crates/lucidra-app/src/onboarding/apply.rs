// SPDX-License-Identifier: GPL-3.0-or-later
//! Turns the draft into settings (AC-ONBOARD-2..7): what Next writes for the step it leaves, and
//! what Start or Skip writes when the guide closes. Pure: `app/guide.rs` queues the save and sends
//! the folders to the library.
use std::path::PathBuf;

use lucidra_core::settings::Settings;

use super::model::Guide;
use super::steps::Step;

/// Takes the choices of `step` into `settings` (Next and Skip do; the file still keeps what it had
/// until the guide closes, `Kept`). Steps with nothing to take: Welcome, Folders (Start adds
/// them), Look (the previews are in `settings.appearance` already), Ready.
pub fn commit(guide: &Guide, step: Step, settings: &mut Settings) {
    match step {
        Step::Smart => {
            settings.smart.categories = guide.draft.categories;
            settings.smart.background = guide.draft.background;
            settings.smart.faces = guide.draft.faces;
        }
        Step::Updates => settings.general.update_check = guide.draft.update_check,
        Step::Welcome | Step::Folders | Step::Look | Step::Ready => {}
    }
}

/// The guide closes (Start, or Skip at any step): marks it done and returns the folders to add.
/// Never folders the user did not see (step 2 not shown: none); a detected folder they unticked is
/// remembered as declined.
pub fn finish(guide: &Guide, settings: &mut Settings, running: &str) -> Vec<PathBuf> {
    let o = &mut settings.onboarding;
    o.done = true;
    o.last_seen_version = running.to_string();
    if !guide.saw_folders {
        return Vec::new();
    }
    for p in guide.declined() {
        let p = p.to_string_lossy().into_owned();
        if !o.declined.contains(&p) {
            o.declined.push(p);
        }
    }
    // (a folder ticked again is offered again)
    let ticked = guide.to_add();
    o.declined
        .retain(|d| !ticked.iter().any(|t| t.to_string_lossy() == d.as_str()));
    ticked
}
