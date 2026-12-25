// SPDX-License-Identifier: GPL-3.0-or-later
//! The People actions as the library state takes them (AC-PEOPLE-6..9, study item 4): what each
//! message sends and what each answer shows. The writer's side is `lucidra_library::people::cmd`.
use lucidra_library::people::PersonId;
use lucidra_library::people::cmd::{PeopleCmd, PeopleDone};
use lucidra_library::people::store::MergeUndo;

use super::people::{Banner, PeopleMsg};
use super::*;

fn undo() -> MergeUndo {
    MergeUndo {
        keep_id: PersonId(1),
        other_id: PersonId(2),
        adopted_other_name: false,
        moved_faces: vec![],
        removed_rejects: vec![],
    }
}

fn last(l: &Library) -> Cmd {
    l.sent.borrow().last().cloned().expect("a command was sent")
}

/// AC-PEOPLE-6: naming sends the typed name; Esc (NameCancel) sends nothing.
#[test]
fn ac_people_6_naming_sends_the_typed_name_and_cancel_sends_nothing() {
    let mut l = Library::default();
    l.people_msg(PeopleMsg::StartName(7));
    l.people_msg(PeopleMsg::NameInput("Sara".into()));
    l.people_msg(PeopleMsg::NameCancel);
    assert!(l.sent.borrow().is_empty() && l.people.naming.is_none());
    l.people_msg(PeopleMsg::StartName(7));
    l.people_msg(PeopleMsg::NameInput("Sara".into()));
    l.people_msg(PeopleMsg::NameSubmit);
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Rename {
            id: 7,
            name: "Sara".into(),
            same: None
        })
    );
}

/// Study item 4: a name that exists asks "Same person?"; Yes and No answer it.
#[test]
fn ac_people_6_same_person_asks_and_the_answer_goes_back() {
    let mut l = Library::default();
    l.people_done(PeopleDone::SameName {
        id: 7,
        name: "Sara".into(),
        other: 3,
    });
    assert_eq!(
        l.people.banner,
        Some(Banner::Same {
            id: 7,
            name: "Sara".into()
        })
    );
    l.people_msg(PeopleMsg::SameYes);
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Rename {
            id: 7,
            name: "Sara".into(),
            same: Some(true)
        })
    );
    assert!(l.people.banner.is_none());
    l.people_done(PeopleDone::SameName {
        id: 7,
        name: "Sara".into(),
        other: 3,
    });
    l.people_msg(PeopleMsg::SameNo);
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Rename {
            id: 7,
            name: "Sara".into(),
            same: Some(false)
        })
    );
}

/// AC-PEOPLE-7: the merge card picks, Merge sends keep and other, the answer offers one Undo.
#[test]
fn ac_people_7_merge_picks_merges_and_undoes() {
    let mut l = Library::default();
    l.people_msg(PeopleMsg::AskMerge(1));
    l.people_msg(PeopleMsg::MergeDo);
    assert!(
        l.sent.borrow().is_empty(),
        "nothing picked: nothing to merge"
    );
    l.people_msg(PeopleMsg::AskMerge(1));
    l.people_msg(PeopleMsg::MergePick(2));
    l.people_msg(PeopleMsg::MergeDo);
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Merge { keep: 1, other: 2 })
    );
    assert!(l.people.merging.is_none());
    l.people_done(PeopleDone::Merged {
        keep: 1,
        other_name: Some("Omar".into()),
        undo: undo(),
    });
    assert!(matches!(l.people.banner, Some(Banner::Merged { .. })));
    l.people_msg(PeopleMsg::Undo);
    assert!(matches!(last(&l), Cmd::People(PeopleCmd::UndoMerge(_))));
    assert!(l.people.banner.is_none());
}

/// AC-PEOPLE-8: Hide offers an Undo that shows the person again.
#[test]
fn ac_people_8_hide_offers_undo() {
    let mut l = Library::default();
    l.people_msg(PeopleMsg::Hide(4, true));
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Hide {
            id: 4,
            hidden: true
        })
    );
    l.people_done(PeopleDone::Hidden {
        id: 4,
        hidden: true,
    });
    l.people_msg(PeopleMsg::Undo);
    assert_eq!(
        last(&l),
        Cmd::People(PeopleCmd::Hide {
            id: 4,
            hidden: false
        })
    );
}
