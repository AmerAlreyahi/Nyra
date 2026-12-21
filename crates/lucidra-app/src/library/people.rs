// SPDX-License-Identifier: GPL-3.0-or-later
//! People in the app (docs/specs/people.md AC-PEOPLE-4, 5): the list of people and one person's
//! page. Both are read on a thread of their own (a reader connection, the cached thumbnails for
//! the round pictures) and told to the UI through the inbox; the UI thread never opens the
//! catalog. A person's page is the Timeline's own grid through the category page's state
//! (`category`, id `"person"`), so there is one grid and one set of chips, not a copy.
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
}

impl Library {
    fn people_thread(
        &self,
        make: impl FnOnce(&std::path::Path, &std::path::Path) -> Option<Inbox> + Send + 'static,
    ) {
        let (Some(data), Some(cache), Some(to)) =
            (self.data.clone(), self.cache.clone(), self.to_app.clone())
        else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("lucidra-people".into())
            .spawn(move || {
                if let Some(answer) = make(&data, &cache) {
                    let _ = to.unbounded_send(answer);
                }
            });
    }

    /// Reads the People page (`hidden`: the hidden people's) again.
    pub fn open_people(&mut self, hidden: bool) {
        self.people.generation += 1;
        self.people.hidden = hidden;
        let generation = self.people.generation;
        self.people_thread(move |data, cache| {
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
                    Handle::from_rgba(px.width, px.height, px.pixels.clone()),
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
        self.people_thread(move |data, _| {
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
