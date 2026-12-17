// SPDX-License-Identifier: GPL-3.0-or-later
//! The guide's six steps, in order (docs/specs/onboarding.md, "The steps").
use crate::i18n::Strings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Folders,
    Smart,
    Look,
    Updates,
    Ready,
}

impl Step {
    pub const ALL: [Step; 6] = [
        Step::Welcome,
        Step::Folders,
        Step::Smart,
        Step::Look,
        Step::Updates,
        Step::Ready,
    ];

    pub fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn next(self) -> Option<Step> {
        Step::ALL.get(self.index() + 1).copied()
    }

    pub fn back(self) -> Option<Step> {
        self.index().checked_sub(1).map(|i| Step::ALL[i])
    }

    pub fn name(self, s: &'static Strings) -> &'static str {
        [s.ob_s1, s.ob_s2, s.ob_s3, s.ob_s4, s.ob_s5, s.ob_s6][self.index()]
    }
}
