// SPDX-License-Identifier: GPL-3.0-or-later
//! macOS 12+: `NSProcessInfo.isLowPowerModeEnabled` for the value (a local call) and an
//! `NSProcessInfoPowerStateDidChangeNotification` observer for the changes. The block runs on
//! the posting thread (`queue: nil`), so nothing is dispatched to the main thread and nothing of
//! ours runs while idle. Older macOS never posts: the saver stays what it was at the start.
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSProcessInfo,
    NSProcessInfoPowerStateDidChangeNotification,
};

use super::Report;

/// The observer token; dropping removes the observer.
pub struct Registration(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// SAFETY: the token is only handed back to the (thread-safe) notification centre in `Drop`.
unsafe impl Send for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the token `addObserverForName...` returned.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(self.0.as_ref()) };
    }
}

pub fn now() -> Option<bool> {
    Some(NSProcessInfo::processInfo().isLowPowerModeEnabled())
}

/// macOS chooses the GPU itself (automatic graphics switching): nothing to decide here.
pub fn has_battery() -> Option<bool> {
    None
}

pub fn register(report: Report) -> Option<Registration> {
    if let Some(on) = now() {
        report.push(on);
    }
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Some(on) = now() {
            report.push(on);
        }
    });
    // SAFETY: the block is `Send`-safe (it holds a `Sync` report and reads a thread-safe
    // property); `queue: None` runs it on the posting thread.
    let token = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSProcessInfoPowerStateDidChangeNotification),
            None,
            None,
            &block,
        )
    };
    Some(Registration(token))
}
