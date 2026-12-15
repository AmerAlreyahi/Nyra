// SPDX-License-Identifier: GPL-3.0-or-later
//! macOS (AC-WP-3): `NSWorkspace.setDesktopImageURL:forScreen:options:error:` per `NSScreen`,
//! filling the screen. A screen's id here is its index in `NSScreen.screens` (good for the seconds
//! between a set and its Undo).
use std::path::{Path, PathBuf};

use dispatch2::run_on_main;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey,
    NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use super::{Desktop, Failure, Previous, Resolved, Scope, Screen, Spot, Target, cocoa_top, pick};

#[derive(Debug)]
pub struct Mac;

/// `NSImageScaleProportionallyUpOrDown`: with clipping allowed, it fills the screen.
const SCALE_UP_OR_DOWN: usize = 3;

/// The screens, primary first. NSScreen is main-thread-only: every method below runs its body in
/// `run_on_main` (a worker blocks until the main thread has run it; the UI thread never waits on
/// the files job, so the two cannot wait on each other).
fn screens(mtm: MainThreadMarker) -> Vec<Retained<NSScreen>> {
    NSScreen::screens(mtm).to_vec()
}

/// A screen's size in px.
fn px(s: &NSScreen) -> (u32, u32) {
    let (f, k) = (s.frame(), s.backingScaleFactor());
    (
        (f.size.width * k).round() as u32,
        (f.size.height * k).round() as u32,
    )
}

fn url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

fn picture_of(s: &NSScreen) -> Option<PathBuf> {
    let u = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(s)?;
    Some(PathBuf::from(u.path()?.to_string()))
}

fn each<'a>(all: &'a [Retained<NSScreen>], target: &Target) -> Vec<(usize, &'a NSScreen)> {
    all.iter()
        .enumerate()
        .filter(|(i, _)| match target {
            Target::All => true,
            Target::Screen(id) => *id == i.to_string(),
        })
        .map(|(i, s)| (i, &**s))
        .collect()
}

impl Desktop for Mac {
    fn resolve(&self, scope: Scope, at: Spot) -> Result<Resolved, Failure> {
        run_on_main(|mtm| {
            let all = screens(mtm);
            let primary = all
                .first()
                .map(|s| s.frame().size.height)
                .ok_or(Failure::Missing)?;
            let list: Vec<Screen> = all
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let f = s.frame();
                    let top = cocoa_top(primary, f.origin.y, f.size.height);
                    Screen {
                        id: i.to_string(),
                        rect: (
                            f.origin.x,
                            top,
                            f.origin.x + f.size.width,
                            top + f.size.height,
                        ),
                        px: px(s),
                    }
                })
                .collect();
            // (the window's spot is in px; Cocoa's frames are in points)
            let at = Spot {
                x: at.x / at.scale,
                y: at.y / at.scale,
                ..at
            };
            pick(&list, at, scope)
        })
    }

    fn previous(&self, target: &Target) -> Option<Previous> {
        run_on_main(|mtm| {
            let all = screens(mtm);
            each(&all, target)
                .into_iter()
                .map(|(i, s)| Some((Target::Screen(i.to_string()), picture_of(s)?)))
                .collect()
        })
    }

    fn set(&self, target: &Target, picture: &Path) -> Result<(), Failure> {
        run_on_main(|mtm| {
            let all = screens(mtm);
            let (scaling, clip) = (
                NSNumber::new_usize(SCALE_UP_OR_DOWN),
                NSNumber::new_bool(true),
            );
            // SAFETY: the two keys are AppKit's own statics.
            let keys = unsafe {
                [
                    NSWorkspaceDesktopImageScalingKey,
                    NSWorkspaceDesktopImageAllowClippingKey,
                ]
            };
            let values: [&AnyObject; 2] = [&scaling, &clip];
            let options: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&keys, &values);
            let file = url(picture);
            let ws = NSWorkspace::sharedWorkspace();
            for (_, s) in each(&all, target) {
                // SAFETY: `options` holds NSNumbers under AppKit's option keys, as documented.
                unsafe { ws.setDesktopImageURL_forScreen_options_error(&file, s, &options) }
                    .map_err(|e| Failure::Failed(e.localizedDescription().to_string()))?;
            }
            Ok(())
        })
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        // ponytail: only the current Space's pictures are visible here; the newest copies the
        // clean-up always keeps cover the others for a while.
        run_on_main(|mtm| Some(screens(mtm).iter().filter_map(|s| picture_of(s)).collect()))
    }
}
