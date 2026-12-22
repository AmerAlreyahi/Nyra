// SPDX-License-Identifier: GPL-3.0-or-later
//! People in the app (docs/specs/people.md AC-PEOPLE-4, 5): the list of people and one person's
//! page. Both are read on a thread of their own (a reader connection, the cached thumbnails for
//! the round pictures) and told to the UI through the inbox; the UI thread never opens the
//! catalog. A person's page is the Timeline's own grid through the category page's state
//! (`category`, id `"person"`), so there is one grid and one set of chips, not a copy.
use lucidra_library::people::cmd::{PeopleCmd, PeopleDone};
use lucidra_library::people::store::{MergeUndo, RejectUndo};
use lucidra_library::people::view::{self, PeopleList, PersonPage};

use super::*;

/// The id the category page's state has while it shows a person.
pub const PERSON: &str = "person";

/// The People page's state.
#[derive(Debug, Default)]
pub struct PeopleView {
    /// The people shown, as read (`None` until the first answer).
    pub list: Option<PeopleList>,
    pub covers: HashMap<i64, Handle>,
    /// The hidden people's page, not the main one.
    pub hidden: bool,
    /// The grid's scroll offset and viewport height.
    pub scroll: (f32, f32),
    /// The answer in flight is for this request.
    pub generation: u64,
    /// The open person's header (`None` until read).
    pub person: Option<PersonPage>,
    /// The name being typed (person, text): the person page's name is a field meanwhile.
    pub naming: Option<(i64, String)>,
    /// The merge card is open for this person, with the one picked in its row.
    pub merging: Option<(i64, Option<i64>)>,
    /// What the last action did, with its undo or its question, until answered or dismissed.
    pub banner: Option<Banner>,
}

/// The line over the People pages after an action.
#[derive(Debug, Clone, PartialEq)]
pub enum Banner {
    /// "Merged with Omar · Undo".
    Merged {
        other: Option<String>,
        undo: MergeUndo,
    },
    /// "Hidden from People · Undo".
    Hidden { id: i64 },
    /// "Removed from Sara · Undo".
    Rejected {
        person: Option<String>,
        undo: Vec<RejectUndo>,
    },
    /// "Same person?": `id` was given `name`, which `other` already has.
    Same { id: i64, name: String },
}

/// What the People pages and their menus say to the library.
#[derive(Debug, Clone, PartialEq)]
pub enum PeopleMsg {
    StartName(i64),
    NameInput(String),
    NameSubmit,
    NameCancel,
    AskMerge(i64),
    MergePick(i64),
    MergeDo,
    MergeCancel,
    Hide(i64, bool),
    /// The photo at this catalog item on the open person's page.
    /// The photos (permanent item ids): one rejection batch, one Undo.
    NotThisPerson(Vec<Id>),
    UseAsPhoto(Id),
    Undo,
    Dismiss,
    SameYes,
    SameNo,
}

impl Library {
    /// Runs a read on a thread of its own and sends its answer to the app (the catalog's folder
    /// and the thumbnail cache given). `false`: the library is not open, nothing runs.
    pub(super) fn read_thread(
        &self,
        make: impl FnOnce(&std::path::Path, &std::path::Path) -> Option<Inbox> + Send + 'static,
    ) -> bool {
        let (Some(data), Some(cache), Some(to)) =
            (self.data.clone(), self.cache.clone(), self.to_app.clone())
        else {
            return false;
        };
        std::thread::Builder::new()
            .name("lucidra-read".into())
            .spawn(move || {
                if let Some(answer) = make(&data, &cache) {
                    let _ = to.unbounded_send(answer);
                }
            })
            .is_ok()
    }

    /// Reads the People page (`hidden`: the hidden people's) again.
    pub fn open_people(&mut self, hidden: bool) {
        self.people.generation += 1;
        self.people.hidden = hidden;
        let generation = self.people.generation;
        self.read_thread(move |data, cache| {
            let conn = lucidra_library::db::open_reader(data).ok()?;
            let list = view::load_list(&conn, cache, hidden).ok()?;
            Some(Inbox::People(generation, Arc::new(list)))
        });
    }

    /// The People answer: the list and a picture handle per person.
    pub(super) fn people_loaded(&mut self, generation: u64, list: Arc<PeopleList>) {
        if generation != self.people.generation {
            return;
        }
        self.people.covers = list
            .covers
            .iter()
            .map(|(id, px)| {
                (
                    *id,
                    lucidra_kit::upload::handle(px.width, px.height, px.pixels.clone()),
                )
            })
            .collect();
        self.people.list = Arc::try_unwrap(list).ok();
    }

    /// Opens person `id`'s page: the grid shows their photos, newest first, by day.
    pub fn open_person(&mut self, id: i64) {
        self.category.id = PERSON;
        self.category.all.clear();
        self.category.ord = Ordered::default();
        self.category.filter = Filter::All;
        self.category.failed = false;
        self.category.loading = true;
        self.category.generation += 1;
        self.scroll.remove(&Which::Category);
        self.people.person = None;
        let generation = self.category.generation;
        self.read_thread(move |data, _| {
            let conn = lucidra_library::db::open_reader(data).ok()?;
            let page = view::load_person(&conn, id).ok()?;
            Some(Inbox::Person(generation, id, page.map(Arc::new)))
        });
    }

    /// The person's answer: their items mapped to the catalog's and shown.
    pub(super) fn person_loaded(&mut self, generation: u64, page: Option<Arc<PersonPage>>) {
        if generation != self.category.generation || self.category.id != PERSON {
            return;
        }
        let Some(cat) = self.catalog.clone() else {
            return;
        };
        let wanted: HashSet<Id> = page
            .as_ref()
            .map(|p| p.items.iter().copied().collect())
            .unwrap_or_default();
        let mut items: Vec<u32> = (0..cat.items.len() as u32)
            .filter(|&i| wanted.contains(&cat.item_id(i)))
            .collect();
        items.sort_by_key(|&i| std::cmp::Reverse(cat.items[i as usize].date));
        self.people.person = page.map(|p| (*p).clone());
        self.category_found(generation, PERSON, items, true, false);
    }
}

impl Library {
    fn people_cmd(&mut self, c: PeopleCmd) {
        self.send(Cmd::People(c));
    }

    /// The open person (their page is shown).
    fn open_person_id(&self) -> Option<i64> {
        (self.category.id == PERSON).then(|| self.people.person.as_ref().map(|p| p.id))?
    }

    /// A People message, nothing else (the app follows it with its own task).
    pub fn update_people_only(&mut self, msg: Msg) {
        if let Msg::People(m) = msg {
            self.people_msg(m);
        }
    }

    pub(super) fn people_msg(&mut self, m: PeopleMsg) {
        match m {
            PeopleMsg::StartName(id) => {
                let now = self
                    .people
                    .person
                    .as_ref()
                    .filter(|p| p.id == id)
                    .and_then(|p| p.name.clone())
                    .or_else(|| {
                        self.people
                            .list
                            .as_ref()?
                            .people
                            .iter()
                            .find(|p| p.id == id)?
                            .name
                            .clone()
                    });
                self.people.naming = Some((id, now.unwrap_or_default()));
            }
            PeopleMsg::NameInput(t) => {
                if let Some((_, text)) = self.people.naming.as_mut() {
                    *text = t;
                }
            }
            PeopleMsg::NameCancel => self.people.naming = None,
            PeopleMsg::NameSubmit => {
                if let Some((id, name)) = self.people.naming.take() {
                    self.people_cmd(PeopleCmd::Rename {
                        id,
                        name,
                        same: None,
                    });
                }
            }
            PeopleMsg::AskMerge(id) => self.people.merging = Some((id, None)),
            PeopleMsg::MergePick(other) => {
                if let Some((_, picked)) = self.people.merging.as_mut() {
                    *picked = Some(other);
                }
            }
            PeopleMsg::MergeCancel => self.people.merging = None,
            PeopleMsg::MergeDo => {
                if let Some((keep, Some(other))) = self.people.merging.take() {
                    self.people_cmd(PeopleCmd::Merge { keep, other });
                }
            }
            PeopleMsg::Hide(id, hidden) => self.people_cmd(PeopleCmd::Hide { id, hidden }),
            PeopleMsg::NotThisPerson(items) => {
                let Some(person) = self.open_person_id() else {
                    return;
                };
                let assets = items.iter().map(lucidra_library::ident::hex).collect();
                self.people_cmd(PeopleCmd::NotThisPerson { person, assets });
            }
            PeopleMsg::UseAsPhoto(item) => {
                let Some(person) = self.open_person_id() else {
                    return;
                };
                let asset = lucidra_library::ident::hex(&item);
                self.people_cmd(PeopleCmd::UseAsPhoto { person, asset });
            }
            PeopleMsg::Undo => match self.people.banner.take() {
                Some(Banner::Merged { undo, .. }) => self.people_cmd(PeopleCmd::UndoMerge(undo)),
                Some(Banner::Rejected { undo, .. }) => self.people_cmd(PeopleCmd::UndoReject(undo)),
                Some(Banner::Hidden { id }) => {
                    self.people_cmd(PeopleCmd::Hide { id, hidden: false })
                }
                other => self.people.banner = other,
            },
            PeopleMsg::Dismiss => self.people.banner = None,
            PeopleMsg::SameYes | PeopleMsg::SameNo => {
                if let Some(Banner::Same { id, name }) = self.people.banner.take() {
                    let same = Some(m == PeopleMsg::SameYes);
                    self.people_cmd(PeopleCmd::Rename { id, name, same });
                }
            }
        }
    }

    /// What an action did: the line over the page, and the page read again.
    pub(super) fn people_done(&mut self, d: PeopleDone) {
        self.people.banner = match d {
            PeopleDone::SameName { id, name, .. } => Some(Banner::Same { id, name }),
            PeopleDone::Merged {
                other_name, undo, ..
            } => Some(Banner::Merged {
                other: other_name,
                undo,
            }),
            PeopleDone::Hidden { id, hidden: true } => Some(Banner::Hidden { id }),
            PeopleDone::Rejected { undo, .. } => {
                let person = self.people.person.as_ref().and_then(|p| p.name.clone());
                Some(Banner::Rejected { person, undo })
            }
            _ => None,
        };
        // (the page shows the new state: the open person's photos, and the list, are read again)
        if self.category.id == PERSON
            && let Some(id) = self.people.person.as_ref().map(|p| p.id)
        {
            self.open_person(id);
        }
    }
}

#[cfg(test)]
#[path = "people_tests.rs"]
mod tests;
