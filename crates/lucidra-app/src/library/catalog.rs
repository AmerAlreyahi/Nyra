// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog the library shows: layout, sections, offline state and the messages it sends.

use super::*;

impl Library {
    /// Starts the library: the catalog in `data`, thumbnails in `cache` (both off the UI thread
    /// from here on). Called once, from `State::start`.
    pub fn start(
        &mut self,
        data: PathBuf,
        cache: Option<PathBuf>,
        s: &settings::Library,
        hold: u8,
        xmp: bool,
        smart: &settings::Smart,
    ) {
        let (to, from) = mpsc::unbounded();
        self.channel = NEXT_CHANNEL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        *INBOX.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.channel, from));
        let events = to.clone();
        self.data = Some(data.clone());
        let data_for_smart = data.clone();
        self.data = Some(data.clone());
        let handle = lucidra_library::Library::start(
            data,
            lucidra_library::Options {
                skip_hidden: s.skip_hidden,
                xmp,
                // the start's rescan waits for the first catalog to be shown (`event`): it never
                // competes with the first frame and the catalog load
                scan_on_start: false,
                hold,
                measure: [s.timeline_sort, s.folders_sort]
                    .iter()
                    .any(|s| s.key == SortKey::Quality),
                ..lucidra_library::Options::default()
            },
            move |e| {
                let _ = events.unbounded_send(Inbox::Event(e));
            },
        );
        self.smart.start(
            data_for_smart,
            cache.clone(),
            to.clone(),
            handle.tag_sink(),
            smart,
        );
        self.handle = Some(handle);
        if let Some(dir) = &cache {
            trim_later(dir.clone(), s.cache_bytes(), to.clone());
        }
        self.cache = cache;
        self.to_app = Some(to);
    }

    /// The library's channel, while it runs (no timer: it wakes only when something is sent).
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.channel != 0).then(|| Subscription::run_with(self.channel, inbox).map(Msg::In))
    }

    /// Thumbnails into `cache` without a library thread (measurements and tests: the requests and
    /// the pool run as in the app; their results go to a channel nobody reads).
    /// How many items of the server are in the catalog.
    pub fn server_items(&self, source: &lucidra_core::remote::Source) -> u64 {
        let Some(cat) = &self.catalog else { return 0 };
        let at = cat
            .roots
            .iter()
            .position(|r| lucidra_core::remote::source_of(&r.path).as_ref() == Some(source));
        at.map_or(0, |i| u64::from(cat.dirs[cat.root_dirs[i] as usize].total))
    }

    /// Where a server's sync writes (`None`: there is no library yet).
    pub fn shelf(&self) -> Option<lucidra_library::remote::Shelf> {
        self.handle.as_ref().map(lucidra_library::Library::shelf)
    }

    pub fn cache_dir(&self) -> Option<PathBuf> {
        self.cache.clone()
    }

    pub fn attach_cache(&mut self, cache: PathBuf) {
        let (to, _from) = mpsc::unbounded();
        self.cache = Some(cache);
        self.to_app = Some(to);
    }

    /// Shows `catalog` (tests and goldens; the app gets it from the library).
    pub fn show(&mut self, catalog: Catalog) {
        self.set_catalog(Arc::new(catalog));
    }

    pub(super) fn set_catalog(&mut self, cat: Arc<Catalog>) {
        self.generation += 1;
        // (its server is let go, or hidden: everywhere again)
        let known = |o: Origin| !matches!(o.keep(&cat), crate::origin::Keep::None);
        if !known(self.origin) {
            self.origin = Origin::All;
        }
        if !known(self.music.filter.origin) {
            self.music.filter.origin = Origin::All;
        }
        self.today = today().max(self.today);
        // the chosen folder, the open ones and the folder's scroll follow their folders by path:
        // a new catalog (every second while indexing) numbers folders anew (a folder found
        // before them shifts them); a folder that is gone is no longer chosen
        if let Some(old) = self.catalog.clone() {
            let moved = |d: u32| dir_key(&old, d).and_then(|k| find_dir(&cat, &k));
            let was = self.folder;
            self.folder = was.and_then(moved);
            if let (Some(a), Some(b)) = (was, self.folder)
                && let Some(at) = self.scroll.remove(&Which::Folder(a))
            {
                self.scroll.insert(Which::Folder(b), at);
            }
            self.open_dirs = self.open_dirs.iter().filter_map(|&d| moved(d)).collect();
        }
        if self.folder.is_none() {
            self.folder = cat.root_dirs.first().copied();
        }
        if self.open_dirs.is_empty() || self.catalog.is_none() {
            self.open_dirs = cat.root_dirs.iter().copied().collect();
        }
        let g = |n: usize| crate::view::library::group(n as u64);
        self.counts = [
            g(cat.timeline.len()),
            g(cat.roots.len()),
            g(cat.audio as usize),
            g(cat
                .timeline
                .iter()
                .filter(|&&i| cat.items[i as usize].kind == Kind::Video)
                .count()),
            g(cat
                .timeline
                .iter()
                .copied()
                .chain(cat.films.iter().map(|f| f.item))
                .filter(|&i| cat.items[i as usize].favorite)
                .count()),
            g(films_page::entries(&cat.films).len()),
        ];
        self.make_lists(&cat);
        self.sort_folder(&cat);
        self.carry_hits(&cat);
        self.carry_category(&cat);
        self.catalog = Some(cat.clone());
        self.make_music(&cat);
        self.make_films(&cat);
        self.reorder();
        self.search_again();
        if !self.category.id.is_empty() {
            self.send_category();
        }
        self.music_stale = true;
    }

    /// The Videos and Favorites pages' lists.
    fn make_lists(&mut self, cat: &Catalog) {
        self.videos = Ordered::of(cat, self.origin, |it| it.kind == Kind::Video).sorted(
            cat,
            self.sorts.videos,
            true,
        );
        // (a film is a favourite like another, though the Timeline leaves it out)
        let from = self.origin.keep(cat);
        let items = cat
            .timeline
            .iter()
            .copied()
            .chain(cat.films.iter().map(|f| f.item));
        let hearts = items.filter(|&i| cat.items[i as usize].favorite && from.has(cat, i));
        let mut hearts: Vec<u32> = hearts.collect();
        if !cat.films.is_empty() {
            hearts.sort_by_key(|&i| std::cmp::Reverse(cat.items[i as usize].date));
        }
        self.favorites = Ordered::sectioned(cat, hearts);
    }

    /// Where what `shelf`'s pages show comes from.
    pub fn origin(&self, shelf: Shelf) -> Origin {
        match shelf {
            Shelf::Media => self.origin,
            Shelf::Music => self.music.filter.origin,
        }
    }

    /// The photo and film pages show what comes from `origin`; whether that is a change.
    pub(super) fn set_origin(&mut self, origin: Origin) -> bool {
        if self.origin == origin {
            return false;
        }
        self.origin = origin;
        if let Some(cat) = self.catalog.clone() {
            self.make_lists(&cat);
        }
        self.reorder();
        for which in [Which::Timeline, Which::Videos, Which::Favorites] {
            self.scroll.remove(&which);
        }
        true
    }

    /// What the photo and film pages are cut down to, and how they are sorted.
    pub fn cut(&self) -> Cut {
        (self.filter, self.origin, self.sorts)
    }

    /// How `page` is sorted.
    pub fn sort(&self, page: SortPage) -> Sort {
        match page {
            SortPage::Timeline => self.sorts.timeline,
            SortPage::Videos => self.sorts.videos,
            SortPage::Folders => self.sorts.folders,
        }
    }

    /// The sorts the settings remember.
    pub fn recall_sorts(&mut self, s: &settings::Library) {
        self.sorts = Sorts {
            timeline: s.timeline_sort,
            videos: s.videos_sort,
            folders: s.folders_sort,
        };
    }

    /// `page` sorted by `sort`; whether that is a change.
    pub(super) fn set_sort(&mut self, page: SortPage, sort: Sort) -> bool {
        if self.sort(page) == sort {
            return false;
        }
        match page {
            SortPage::Timeline => self.sorts.timeline = sort,
            SortPage::Videos => self.sorts.videos = sort,
            SortPage::Folders => self.sorts.folders = sort,
        }
        // (videos go by what the library knows already: their pictures are not measured)
        if sort.key == SortKey::Quality && page != SortPage::Videos {
            self.send(Cmd::Measure);
        }
        let Some(cat) = self.catalog.clone() else {
            return true;
        };
        match page {
            SortPage::Timeline => self.reorder(),
            SortPage::Videos => self.make_lists(&cat),
            SortPage::Folders => self.sort_folder(&cat),
        }
        self.scroll.retain(|which, _| match page {
            SortPage::Timeline => *which != Which::Timeline,
            SortPage::Videos => *which != Which::Videos,
            SortPage::Folders => !matches!(which, Which::Folder(_)),
        });
        true
    }

    /// The chosen folder's items in the folders' order.
    pub(super) fn sort_folder(&mut self, cat: &Catalog) {
        self.sorted_folder = self
            .folder
            .and_then(|d| Some((d, super::sort::folder(cat, d, self.sorts.folders)?)));
    }

    /// What the headings of `which` say where its days do not (empty: its days).
    pub fn heads_of(&self, which: Which) -> &[super::sort::Head] {
        match which {
            Which::Timeline => &self.heads,
            Which::Videos => &self.videos.heads,
            _ => &[],
        }
    }

    /// The Timeline's order and sections for the filter.
    pub(super) fn reorder(&mut self) {
        let Some(cat) = &self.catalog else {
            (self.order, self.sections, self.days, self.years) = Default::default();
            self.heads = Vec::new();
            return;
        };
        let filter = self.filter;
        let o = Ordered::of(cat, self.origin, |it| match filter {
            Filter::All => it.kind != Kind::Audio,
            Filter::Photos => it.kind == Kind::Image,
            Filter::Videos => it.kind == Kind::Video,
        })
        .sorted(cat, self.sorts.timeline, false);
        (self.order, self.sections, self.days, self.years) = (o.order, o.sections, o.days, o.years);
        self.heads = o.heads;
    }

    /// The day sections and days of grid `which` (a folder has none).
    pub fn sections_of(&self, which: Which) -> (&[Section], &[i64]) {
        match which {
            Which::Timeline => (&self.sections, &self.days),
            Which::Videos => (&self.videos.sections, &self.videos.days),
            Which::Search => (&self.hits.ord.sections, &self.hits.ord.days),
            Which::Favorites => (&self.favorites.sections, &self.favorites.days),
            Which::Category => (&self.category.ord.sections, &self.category.ord.days),
            Which::Folder(_) => (&[], &[]),
        }
    }

    /// Whether the library has no root (the empty state shows only once the catalog says so, or
    /// when the library is off: `--no-settings`, no data folder).
    pub fn empty(&self) -> bool {
        match &self.catalog {
            Some(c) => c.roots.is_empty(),
            None => self.handle.is_none() && !self.expected,
        }
    }

    /// The catalog is on its way (started or about to, not loaded yet): the page waits, empty, no
    /// spinner.
    pub fn loading(&self) -> bool {
        self.catalog.is_none() && (self.handle.is_some() || self.expected)
    }

    /// The library will start (once the window is open).
    pub fn expect(&mut self) {
        self.expected = true;
    }

    /// The window changed size, so every grid's area did too. iced reports a scroll area's
    /// viewport only while its content overflows it (`scrollable::notify_viewport`): a grid that
    /// fits the new size never reports again and kept the viewport it last reported — after a
    /// tiny window, a height of ~0 that put no row in the visible range (a blank grid, its
    /// thumbnails never asked). Each grid's viewport size becomes `area` (no smaller than the
    /// real one: then a grid that fits is drawn and asked whole); its offset is kept. A grid that
    /// overflows reports its exact viewport on the next frame.
    pub fn resized(&mut self, area: iced::Size) {
        for v in self.scroll.values_mut() {
            (v.1, v.2) = (area.height, area.width);
        }
    }

    /// Grid `which`'s scroll offset and viewport height as the view draws it, in an area `area`
    /// high around content `content` high: the offset it last reported, kept inside the content
    /// (a grid that fits has none), and the area's own height — iced's report is stale once the
    /// content fits (see [`Library::resized`]); the area (`responsive`'s) is always current.
    pub fn viewport(&self, which: Which, content: f32, area: f32) -> (f32, f32) {
        let y = self.scroll.get(&which).map_or(0.0, |v| v.0);
        let area = area.max(0.0);
        (y.clamp(0.0, (content - area).max(0.0)), area)
    }

    /// The items of grid `which`, in order.
    pub fn items_of(&self, which: Which) -> &[u32] {
        match which {
            Which::Timeline => &self.order,
            Which::Videos => &self.videos.order,
            Which::Search => &self.hits.ord.order,
            Which::Favorites => &self.favorites.order,
            Which::Category => &self.category.ord.order,
            Which::Folder(d) => match &self.sorted_folder {
                Some((of, items)) if *of == d => items,
                _ => self.folder_items(d),
            },
        }
    }

    /// The items of folder `d`, newest first.
    fn folder_items(&self, d: u32) -> &[u32] {
        self.catalog
            .as_ref()
            .and_then(|c| c.dirs.get(d as usize))
            .map_or(&[][..], |d| &d.items[..])
    }

    /// The sections of grid `which` cut by `by` (the zoom levels: day, month, year), cached per
    /// catalog, filter and cut. A folder has none.
    pub fn ordered(&self, which: Which, by: Grouping) -> Rc<Ordered> {
        let key = (which, self.generation, self.cut(), by);
        let mut cache = self.groups.borrow_mut();
        if let Some(c) = cache.iter().find(|c| c.0 == key) {
            return c.1.clone();
        }
        let day = match which {
            Which::Timeline => Ordered {
                order: self.order.clone(),
                sections: self.sections.clone(),
                days: self.days.clone(),
                years: self.years.clone(),
                heads: self.heads.clone(),
                ..Ordered::default()
            }
            .regrouped(by),
            Which::Videos => self.videos.regrouped(by),
            Which::Search => self.hits.ord.regrouped(by),
            Which::Favorites => self.favorites.regrouped(by),
            Which::Category => self.category.ord.regrouped(by),
            Which::Folder(_) => Ordered::default(),
        };
        // ponytail: the day cut is a copy of the Timeline's fields (some hundred KB at 100k);
        // hold the Timeline as one `Ordered` when more of the app reads it that way.
        let made = Rc::new(day);
        cache.retain(|c| c.0.0 != which);
        cache.push((key, made.clone()));
        made
    }

    /// What the discs and the links take of the top of `which`, `width` wide: none on another page, or while the page shows
    /// one server's or this computer's.
    pub fn links_room(&self, which: Which, width: f32) -> f32 {
        match which == Which::Videos && self.origin == Origin::All {
            true => {
                crate::view::drive::height(self.discs)
                    + crate::view::opened::height(width, self.links, self.all_links)
            }
            false => 0.0,
        }
    }

    /// The layout of grid `which` at `width` (cached: a relayout only when the catalog, the
    /// filter, the shape or the width changes). `shape`: the layout setting and the zoom level
    /// (a bare layout is the Medium level).
    pub fn layout(&self, which: Which, width: f32, shape: impl Into<Shape>) -> Rc<Grid> {
        let shape = shape.into();
        let width = width.max(1.0).floor();
        let room = self.links_room(which, width);
        let key = (
            which,
            self.generation,
            self.cut(),
            shape,
            width as u32,
            room as u32,
        );
        let mut cache = self.layouts.borrow_mut();
        if let Some(c) = cache.iter().find(|c| c.key == key) {
            return c.grid.clone();
        }
        let grid = match (&self.catalog, which) {
            (
                Some(cat),
                Which::Timeline
                | Which::Videos
                | Which::Search
                | Which::Favorites
                | Which::Category,
            ) => {
                let ord = self.ordered(which, shape.grouping());
                Grid::build(
                    ord.order.len(),
                    |i| cat.items[ord.order[i] as usize].aspect(),
                    &ord.sections,
                    width,
                    shape.metrics(),
                )
                .under(room)
            }
            (Some(_), Which::Folder(_)) => {
                let items = self.items_of(which);
                Grid::build(items.len(), |_| 1.0, &[], width, FOLDER)
            }
            (None, _) => Grid::default(),
        };
        let grid = Rc::new(grid);
        // (one grid is on screen at a time; the Timeline, a folder and Videos stay cached)
        cache.retain(|c| c.key.0 != which);
        cache.push(Cached {
            key,
            grid: grid.clone(),
        });
        if cache.len() > 4 {
            cache.remove(0);
        }
        grid
    }

    /// The width of the layout cached for grid `which` (what the view last laid out).
    pub fn laid_width(&self, which: Which) -> Option<u32> {
        let cache = self.layouts.borrow();
        cache.iter().find(|c| c.key.0 == which).map(|c| c.key.4)
    }

    /// Whether the item's root is offline (its tile is dimmed).
    pub fn offline(&self, item: u32) -> bool {
        let Some(cat) = &self.catalog else {
            return false;
        };
        let Some(it) = cat.items.get(item as usize) else {
            return false;
        };
        let root = cat.dirs[it.dir as usize].root as usize;
        cat.roots
            .get(root)
            .is_some_and(|r| self.states.get(&r.id) == Some(&RootState::Offline))
    }

    /// What a selection's contents depend on besides the catalog: the filter and the search's
    /// revision, as one number (`Selection::day_counts`, `State::follow_select`).
    pub fn select_stamp(&self) -> u64 {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        BuildHasherDefault::<DefaultHasher>::default().hash_one((self.cut(), self.hits.rev))
    }

    /// How many commands were sent (the app's unit tests).
    #[cfg(test)]
    pub(crate) fn sent_count(&self) -> usize {
        self.sent.borrow().len()
    }

    /// What was sent to the library, in order (the shell's unit tests).
    #[cfg(test)]
    pub(crate) fn sent_cmds(&self) -> Vec<Cmd> {
        self.sent.borrow().clone()
    }

    pub fn send(&self, cmd: Cmd) {
        #[cfg(test)]
        self.sent.borrow_mut().push(cmd.clone());
        if let Some(h) = &self.handle {
            h.send(cmd);
        }
    }
}
