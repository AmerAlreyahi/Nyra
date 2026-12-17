// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ACT-1b: the priority, as one table over every combination.
use std::time::Instant;

use super::*;
use crate::activity::model::{Indexing, Run};
use crate::activity::notices::{New, Severity, What};

fn indexing(run: Run) -> Option<Indexing> {
    let mut i = Indexing::new(Instant::now());
    i.share = 0.59;
    i.run = run;
    Some(i)
}

fn with(run: Option<Run>, errors: usize) -> Activity {
    let now = Instant::now();
    let mut a = Activity {
        indexing: run.and_then(indexing),
        ..Activity::default()
    };
    for n in 0..errors {
        a.notices.notify(
            New {
                what: What::IndexingStopped { done: n as u64 },
                severity: Severity::Error,
                key: None,
                action: None,
                paths: Vec::new(),
            },
            now,
        );
    }
    a
}

/// Every pair of {indexing: none / running / paused / Saver-paused / failed / done} x {0, 1
/// error notice}: the headline the table says.
#[test]
fn ac_act_1b_priority_table() {
    let at = Instant::now();
    let table: [(Option<Run>, usize, Headline); 12] = [
        (None, 0, Headline::Idle),
        (None, 1, Headline::Error(1)),
        (Some(Run::Running), 0, Headline::Indexing(0.59)),
        (Some(Run::Running), 1, Headline::Error(1)),
        (Some(Run::Paused), 0, Headline::Paused(0.59)),
        (Some(Run::Paused), 1, Headline::Error(1)),
        (Some(Run::SaverPaused), 0, Headline::SaverPaused(0.59)),
        (Some(Run::SaverPaused), 1, Headline::Error(1)),
        (Some(Run::Failed { problems: 2 }), 0, Headline::Error(2)),
        (Some(Run::Failed { problems: 2 }), 1, Headline::Error(1)),
        (Some(Run::Done { at }), 0, Headline::Done),
        (Some(Run::Done { at }), 1, Headline::Error(1)),
    ];
    for (run, errors, want) in table {
        assert_eq!(
            headline(&with(run, errors)),
            want,
            "{run:?} + {errors} errors"
        );
    }
}

/// AC-ACT-1b: a warning or an info notice never outranks the run.
#[test]
fn ac_act_1b_only_errors_count() {
    let now = Instant::now();
    let mut a = with(Some(Run::Running), 0);
    a.notices.notify(New::info(What::SaverOn), now);
    a.notices.notify(
        New {
            what: What::Unreadable { count: 3 },
            severity: Severity::Warning,
            key: None,
            action: None,
            paths: Vec::new(),
        },
        now,
    );
    assert_eq!(headline(&a), Headline::Indexing(0.59));
}
