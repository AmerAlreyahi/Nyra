// SPDX-License-Identifier: GPL-3.0-or-later
//! The reasons the background work waits, as bits of the one [`Gate`] (ADR 0025 §3: no second
//! pause flag). Each reason sets and clears only its own bit, so the user's Pause and Saver mode
//! never overwrite each other.
use std::sync::{Arc, Mutex};

use crate::gate::Gate;

/// The user pressed Pause on the status row or the Activity card (Saver mode's bit is
/// [`crate::gate::SAVER`]).
pub const USER: u8 = 2;

/// The bits set now, applied to a [`Gate`].
pub struct Holds {
    gate: Arc<Gate>,
    bits: Mutex<u8>,
}

impl Holds {
    pub fn new(gate: Arc<Gate>) -> Holds {
        Holds {
            gate,
            bits: Mutex::new(0),
        }
    }

    /// The gate the work waits at.
    pub fn gate(&self) -> &Arc<Gate> {
        &self.gate
    }

    /// Sets or clears `bit`; the others stay as they are.
    pub fn set(&self, bit: u8, on: bool) {
        let mut bits = self.bits.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            *bits |= bit;
        } else {
            *bits &= !bit;
        }
        self.gate.set(*bits);
    }

    /// Whether `bit` is set.
    pub fn has(&self, bit: u8) -> bool {
        *self.bits.lock().unwrap_or_else(|e| e.into_inner()) & bit != 0
    }
}
