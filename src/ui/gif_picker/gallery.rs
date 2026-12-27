//! The result grid. The next page loads when the bottom comes near, and decoded
//! frames exist only for tiles on or near the screen; the others are empty
//! placeholders, so a long scroll does not keep growing in memory.

use super::*;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_PAGES: u32 = 20;
const MAX_LOADING: usize = 4;
/// Downloaded previews kept in memory, so scrolling back does not refetch them.
const CACHE_BYTES: usize = 32 * 1024 * 1024;

struct PreviewCache {
    entries: HashMap<String, Arc<Vec<u8>>>,
    oldest: VecDeque<String>,
    bytes: usize,
    limit: usize,
}

impl PreviewCache {
    fn new(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            oldest: VecDeque::new(),
            bytes: 0,
            limit,
        }
    }

    fn get(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        self.entries.get(url).cloned()
    }

    fn insert(&mut self, url: &str, data: Arc<Vec<u8>>) {
        if data.len() > self.limit || self.entries.contains_key(url) {
            return;
        }
        self.bytes += data.len();
        self.entries.insert(url.to_string(), data);
        self.oldest.push_back(url.to_string());
        while self.bytes > self.limit {
            let Some(url) = self.oldest.pop_front() else {
                break;
            };
            if let Some(data) = self.entries.remove(&url) {
                self.bytes -= data.len();
            }
        }
    }
}

/// How far a tile is from the visible area: 0 when visible, `None` when it is
/// more than half a screen away and should not hold frames.
fn distance(top: f32, bottom: f32, viewport: f32) -> Option<u32> {
    let gap = (top - viewport).max(-bottom).max(0.0);
    (gap <= viewport / 2.0).then_some(gap as u32)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    Idle,
    Busy,
    Shown,
    Failed,
}

struct Tile {
    button: glib::WeakRef<gtk::Button>,
    url: String,
    load: Cell<Load>,
}

/// Everything belonging to one search; a new search replaces it.
#[derive(Default)]
struct Listing {
    generation: u64,
    tiles: RefCell<Vec<Rc<Tile>>>,
    page: Cell<u32>,
    has_next: Cell<bool>,
    fetching: Cell<bool>,
    /// A failed page waits for Retry, so scrolling cannot burn the quota.
    failed: Cell<bool>,
    loading: Cell<usize>,
}

/// Held by widget callbacks, so it only holds weak widget references.
pub(super) struct Gallery {
    picker: Rc<Picker>,
    key: String,
    grid: glib::WeakRef<gtk::FlowBox>,
    scroll: glib::WeakRef<gtk::ScrolledWindow>,
    status: glib::WeakRef<gtk::Label>,
    footnote: glib::WeakRef<gtk::Label>,
    retry: glib::WeakRef<gtk::Button>,
    listing: RefCell<Rc<Listing>>,
    cache: RefCell<PreviewCache>,
    update_pending: Cell<bool>,
}

/// Right-click (or the Menu key) on a result offers to keep it in a sticker set.
fn wire_save_menu(
    button: &gtk::Button,
    picker: &Rc<Picker>,
    media: String,
    status: glib::WeakRef<gtk::Label>,
) {
    let action = gio::SimpleAction::new("save", None);
    let picker = picker.clone();
    action.connect_activate(move |_, _| {
        if let Some(status) = status.upgrade() {
            let state = picker.state.clone();
            let save: Rc<dyn Fn(PathBuf)> =
                Rc::new(move |path| sticker_library::save_to_set(&state, path, None));
            choose(&picker, media.clone(), &status, Some(save));
        }
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&action);
    button.insert_action_group("gif-result", Some(&actions));
    let menu = gio::Menu::new();
    menu.append(
        Some(&t("sticker_library_save_to_set")),
        Some("gif-result.save"),
    );
    sticker_library::wire_context_menu(button, menu);
}

fn empty_picture() -> gtk::Picture {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .build();
    picture.set_size_request(PREVIEW_PX, PREVIEW_PX * 3 / 4);
    picture
}

/// The preview file exists only while it is being decoded.
fn decode(bytes: &[u8], animate: bool) -> Option<crate::sticker_anim::AnimFrames> {
    let mut file = tempfile::NamedTempFile::new().ok()?;
    file.write_all(bytes).ok()?;
    crate::sticker_anim::load_scaled(file.path().to_str()?, PREVIEW_PX, animate)
}

impl Gallery {
    /// Returns the gallery and the widget to put in the dialog.
    pub(super) fn new(picker: Rc<Picker>, key: String) -> (Rc<Self>, gtk::Box) {
        let status = label("");
        let grid = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(2)
            .max_children_per_line(3)
            .row_spacing(6)
            .column_spacing(6)
            .valign(gtk::Align::Start)
            .build();
        let footnote = label("");
        footnote.add_css_class("dim-label");
        footnote.set_halign(gtk::Align::Center);
        footnote.set_visible(false);
        let retry = gtk::Button::with_label(&t("gif_retry"));
        retry.set_halign(gtk::Align::Center);
        retry.set_visible(false);

        let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
        list.append(&grid);
        list.append(&footnote);
        list.append(&retry);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
        container.append(&status);
        container.append(&scroll);

        let gallery = Rc::new(Self {
            picker,
            key,
            grid: grid.downgrade(),
            scroll: scroll.downgrade(),
            status: status.downgrade(),
            footnote: footnote.downgrade(),
            retry: retry.downgrade(),
            listing: RefCell::default(),
            cache: RefCell::new(PreviewCache::new(CACHE_BYTES)),
            update_pending: Cell::new(false),
        });
        let adjustment = scroll.vadjustment();
        {
            let gallery = gallery.clone();
            adjustment.connect_value_changed(move |_| gallery.schedule());
        }
        {
            let gallery = gallery.clone();
            adjustment.connect_changed(move |_| gallery.schedule());
        }
        {
            let gallery = gallery.clone();
            retry.connect_clicked(move |_| {
                let page = gallery.listing.borrow().page.get() + 1;
                gallery.fetch(page);
            });
        }
        (gallery, container)
    }

    /// Replaces the results with the first page for the current search.
    pub(super) fn restart(self: &Rc<Self>) {
        let generation = self.picker.next_generation();
        self.listing.replace(Rc::new(Listing {
            generation,
            ..Listing::default()
        }));
        if let Some(grid) = self.grid.upgrade() {
            grid.remove_all();
        }
        if let Some(scroll) = self.scroll.upgrade() {
            scroll.vadjustment().set_value(0.0);
        }
        self.fetch(1);
    }

    fn current(&self, listing: &Listing) -> bool {
        listing.generation == self.picker.generation.get()
    }

    /// The first page reports above the grid, later ones below it.
    fn report(&self, page: u32, text: Option<&str>) {
        let (shown, hidden) = if page == 1 {
            (self.status.upgrade(), self.footnote.upgrade())
        } else {
            (self.footnote.upgrade(), self.status.upgrade())
        };
        if let Some(label) = hidden {
            label.set_visible(false);
        }
        if let Some(label) = shown {
            label.set_text(text.unwrap_or(""));
            label.set_visible(text.is_some());
        }
    }

    fn fetch(self: &Rc<Self>, page: u32) {
        let listing = self.listing.borrow().clone();
        listing.fetching.set(true);
        listing.failed.set(false);
        if let Some(retry) = self.retry.upgrade() {
            retry.set_visible(false);
        }
        self.report(page, Some(&t("gif_loading")));

        let provider = self.picker.provider.get();
        let kind = self.picker.kind.get();
        let query = self.picker.query.borrow().clone();
        let key = self.key.clone();
        let gallery = self.clone();
        background(
            move || gif_catalog::browse(provider, kind, &key, &query, page),
            move |reply| {
                if !gallery.current(&listing) {
                    return;
                }
                listing.fetching.set(false);
                match reply {
                    Ok(reply) => gallery.append(page, reply),
                    Err(error) => {
                        listing.failed.set(true);
                        gallery.report(page, Some(&error_text(error)));
                        if let Some(retry) = gallery.retry.upgrade() {
                            retry.set_visible(true);
                        }
                    }
                }
            },
        );
    }

    fn append(self: &Rc<Self>, number: u32, page: Page) {
        let (Some(grid), Some(status)) = (self.grid.upgrade(), self.status.upgrade()) else {
            return;
        };
        let listing = self.listing.borrow().clone();
        listing.page.set(number);
        listing.has_next.set(page.has_next);

        for item in page.items {
            let Item {
                title,
                preview,
                media,
            } = item;
            let button = gtk::Button::builder()
                .child(&empty_picture())
                .css_classes(["flat"])
                .build();
            if !title.is_empty() {
                button.set_tooltip_text(Some(&title));
                button.update_property(&[gtk::accessible::Property::Label(&title)]);
            }
            {
                let picker = self.picker.clone();
                let status = status.downgrade();
                let url = media.clone();
                button.connect_clicked(move |_| {
                    if let Some(status) = status.upgrade() {
                        choose(&picker, url.clone(), &status, None);
                    }
                });
            }
            // A picker that already feeds another target has nothing to add.
            if self.picker.chosen.is_none() {
                wire_save_menu(&button, &self.picker, media, status.downgrade());
            }
            grid.insert(&button, -1);
            listing.tiles.borrow_mut().push(Rc::new(Tile {
                button: button.downgrade(),
                url: preview,
                load: Cell::new(Load::Idle),
            }));
        }

        if listing.tiles.borrow().is_empty() && !page.has_next {
            self.report(1, Some(&t("gif_no_results")));
        } else if page.has_next && number >= MAX_PAGES {
            self.report(2, Some(&t("gif_more_limit")));
        } else {
            self.report(number, None);
        }
        self.schedule();
    }

    /// Coalesces scroll and layout changes into one pass.
    fn schedule(self: &Rc<Self>) {
        if self.update_pending.replace(true) {
            return;
        }
        let gallery = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            gallery.update_pending.set(false);
            gallery.update();
        });
    }

    fn update(self: &Rc<Self>) {
        let listing = self.listing.borrow().clone();
        let (Some(scroll), Some(grid)) = (self.scroll.upgrade(), self.grid.upgrade()) else {
            return;
        };
        if !self.current(&listing) {
            return;
        }
        let adjustment = scroll.vadjustment();
        let viewport = adjustment.page_size() as f32;

        let mut wanted = Vec::new();
        let mut waiting_for_layout = viewport <= 0.0;
        for tile in listing.tiles.borrow().iter() {
            let Some(button) = tile.button.upgrade() else {
                continue;
            };
            // Measured inside the grid, which does not move when scrolling, so
            // the result does not depend on a redraw having happened since.
            let Some(bounds) = button
                .compute_bounds(&grid)
                .filter(|bounds| bounds.height() > 0.0)
            else {
                waiting_for_layout = true;
                continue;
            };
            let top = bounds.y() - adjustment.value() as f32;
            let near = distance(top, top + bounds.height(), viewport);
            match (near, tile.load.get()) {
                (Some(near), Load::Idle) => wanted.push((near, tile.clone())),
                (None, Load::Shown) => {
                    // Unparenting the old picture also ends its animation timer.
                    button.set_child(Some(&empty_picture()));
                    tile.load.set(Load::Idle);
                }
                _ => {}
            }
        }
        // Visible tiles first, in the provider's order.
        wanted.sort_by_key(|(near, _)| *near);
        let free = MAX_LOADING.saturating_sub(listing.loading.get());
        for (_, tile) in wanted.into_iter().take(free) {
            self.load_preview(&listing, tile);
        }

        if waiting_for_layout {
            self.schedule();
            return;
        }
        let below = adjustment.upper() - adjustment.value() - adjustment.page_size();
        if below < adjustment.page_size()
            && listing.has_next.get()
            && !listing.fetching.get()
            && !listing.failed.get()
            && listing.page.get() < MAX_PAGES
        {
            self.fetch(listing.page.get() + 1);
        }
    }

    fn load_preview(self: &Rc<Self>, listing: &Rc<Listing>, tile: Rc<Tile>) {
        tile.load.set(Load::Busy);
        listing.loading.set(listing.loading.get() + 1);
        let animate = self.picker.state.config.borrow().animations;
        let cached = self.cache.borrow().get(&tile.url);
        let url = tile.url.clone();
        let gallery = self.clone();
        let listing = listing.clone();
        background(
            move || {
                let data = match cached {
                    Some(data) => data,
                    None => Arc::new(gif_catalog::download(&url).ok()?.0),
                };
                let frames = decode(&data, animate)?;
                Some((data, frames))
            },
            move |loaded| {
                listing.loading.set(listing.loading.get() - 1);
                if !gallery.current(&listing) {
                    return;
                }
                match (loaded, tile.button.upgrade()) {
                    (Some((data, frames)), Some(button)) => {
                        gallery.cache.borrow_mut().insert(&tile.url, data);
                        let picture = empty_picture();
                        button.set_child(Some(&picture));
                        apply_frames_to_picture(&picture, frames, animate);
                        tile.load.set(Load::Shown);
                    }
                    _ => tile.load.set(Load::Failed),
                }
                gallery.schedule();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tiles_on_or_near_the_screen_hold_frames() {
        assert_eq!(distance(0.0, 100.0, 400.0), Some(0));
        assert_eq!(distance(-50.0, 50.0, 400.0), Some(0));
        assert_eq!(distance(500.0, 600.0, 400.0), Some(100));
        assert_eq!(distance(-300.0, -200.0, 400.0), Some(200));
        assert_eq!(distance(601.0, 700.0, 400.0), None);
        assert_eq!(distance(-400.0, -201.0, 400.0), None);
    }

    #[test]
    fn preview_cache_drops_the_oldest_beyond_its_limit() {
        let mut cache = PreviewCache::new(10);
        cache.insert("a", Arc::new(vec![0; 4]));
        cache.insert("b", Arc::new(vec![0; 4]));
        cache.insert("b", Arc::new(vec![0; 4]));
        cache.insert("huge", Arc::new(vec![0; 11]));
        assert_eq!(cache.bytes, 8);
        cache.insert("c", Arc::new(vec![0; 4]));
        assert!(cache.get("a").is_none());
        assert!(cache.get("b").is_some() && cache.get("c").is_some());
        assert_eq!(cache.bytes, 8);
    }
}
