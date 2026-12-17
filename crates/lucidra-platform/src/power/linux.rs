// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux: power-profiles-daemon's `ActiveProfile` on the system bus, read once and then pushed by
//! `PropertiesChanged` (zbus's blocking iterator: one thread, `nyra-power`, parked in the socket
//! read, zero wake-ups). The service is `org.freedesktop.UPower.PowerProfiles` (0.20+), else
//! `net.hadess.PowerProfiles` (Ubuntu 22.04). No bus, no daemon (TLP only): the thread ends and
//! the OS saver stays unknown.
// ponytail: `watch` returns `Some` even when there is no bus (the thread finds out after it
// returned and just ends); a restarted daemon is not followed (no NameOwnerChanged); upgrade to
// both if the manual test shows either.
use std::thread;

use zbus::blocking::{Connection, Proxy};

use super::Report;

/// (bus name = interface, object path), newest first.
const SERVICES: [(&str, &str); 2] = [
    (
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    ),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];

pub struct Registration;

/// Whether `ActiveProfile` is the saver profile.
pub(super) fn is_saver(profile: &str) -> bool {
    profile == "power-saver"
}

pub fn register(report: Report) -> Option<Registration> {
    thread::Builder::new()
        .name("nyra-power".into())
        .spawn(move || follow(&report))
        .ok()?;
    Some(Registration)
}

/// Linux has no cheap local read: the watcher thread's first report is the first value.
pub fn now() -> Option<bool> {
    None
}

fn follow(report: &Report) {
    let Ok(conn) = Connection::system() else {
        return;
    };
    for (name, path) in SERVICES {
        let Ok(proxy) = Proxy::new(&conn, name, path, name) else {
            continue;
        };
        // (subscribe first: a change between the read and the subscription is not lost)
        let changes = proxy.receive_property_changed::<String>("ActiveProfile");
        let Ok(profile) = proxy.get_property::<String>("ActiveProfile") else {
            continue;
        };
        report.push(is_saver(&profile));
        for change in changes {
            if let Ok(profile) = change.get() {
                report.push(is_saver(&profile));
            }
        }
        return;
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
