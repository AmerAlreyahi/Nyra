// SPDX-License-Identifier: GPL-3.0-or-later
//! macOS (AC-WP-3): `NSWorkspace.setDesktopImageURL:forScreen:options:error:` per `NSScreen`,
//! filling the screen. A screen's id here is its index in `NSScreen.screens` (good for the seconds
//! between a set and its Undo).
use std::path::{Path, PathBuf};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey,
    NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use super::{Desktop, Failure, Previous, Resolved, Scope, Spot, Target};

#[derive(Debug)]
pub struct Mac;

/// `NSImageScaleProportionallyUpOrDown`: with clipping allowed, it fills the screen.
const SCALE_UP_OR_DOWN: usize = 3;

/// The screens, primary first.
fn screens() -> Vec<Retained<NSScreen>> {
    // SAFETY: ponytail: AppKit wants the main thread, and this runs on a worker (AC-WP-3: no OS
    // call on the UI thread). Reading the screen list and frames and setting the desktop image
    // are documented thread-safe in practice (NSWorkspace is; NSScreen's frames are plain
    // values) but unverified on a Mac: if an owner test shows a crash or a stale list, hop to the
    // main thread through iced's runtime instead.
    let mtm = unsafe { MainThreadMarker::new_unchecked() };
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
        let all = screens();
        match scope {
            Scope::AllScreens => Ok(Resolved {
                target: Target::All,
                room: all
                    .iter()
                    .map(|s| px(s))
                    .fold((0, 0), |m, s| (m.0.max(s.0), m.1.max(s.1))),
            }),
            Scope::ThisScreen => {
                // (the window's spot is in px from the desktop's top-left; Cocoa's frames are in
                // points from the primary screen's bottom-left)
                let primary = all
                    .first()
                    .map(|s| s.frame().size.height)
                    .ok_or(Failure::Missing)?;
                let (x, y) = (at.x / at.scale, primary - at.y / at.scale);
                let (i, s) = all
                    .iter()
                    .enumerate()
                    .find(|(_, s)| {
                        let f = s.frame();
                        x >= f.origin.x
                            && x < f.origin.x + f.size.width
                            && y >= f.origin.y
                            && y < f.origin.y + f.size.height
                    })
                    .or(all.first().map(|s| (0, s)))
                    .ok_or(Failure::Missing)?;
                Ok(Resolved {
                    target: Target::Screen(i.to_string()),
                    room: px(s),
                })
            }
        }
    }

    fn previous(&self, target: &Target) -> Option<Previous> {
        let all = screens();
        each(&all, target)
            .into_iter()
            .map(|(i, s)| Some((Target::Screen(i.to_string()), picture_of(s)?)))
            .collect()
    }

    fn set(&self, target: &Target, picture: &Path) -> Result<(), Failure> {
        let all = screens();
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
    }

    fn in_use(&self) -> Vec<PathBuf> {
        screens().iter().filter_map(|s| picture_of(s)).collect()
    }
}
