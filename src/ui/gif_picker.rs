//! GIF/meme search with the user's own provider key. Choosing a result only
//! stages it as an attachment; the normal Send action delivers it. The profile
//! editor uses the same search to pick a picture.

mod gallery;

use super::*;
use crate::credentials::{self, KeyAction};
use crate::gif_catalog::{self, Error, Item, Kind, Page, Provider};
use crate::i18n::{t, tf};
use std::cell::Cell;
use std::io::Write;

const PREVIEW_PX: i32 = 140;

/// Widgets own this through their callbacks, so it only holds weak widget
/// references.
struct Picker {
    state: AppState,
    scope: composer_drafts::Scope,
    dialog: glib::WeakRef<libadwaita::Dialog>,
    body: glib::WeakRef<gtk::Box>,
    provider: Cell<Provider>,
    kind: Cell<Kind>,
    query: RefCell<String>,
    /// Bumped whenever the visible results are replaced; late replies for an
    /// older value are dropped.
    generation: Cell<u64>,
    downloading: Cell<bool>,
    /// Takes the downloaded file in place of the composer.
    chosen: Option<Rc<dyn Fn(PathBuf)>>,
}

impl Picker {
    fn next_generation(&self) -> u64 {
        self.generation.set(self.generation.get() + 1);
        self.generation.get()
    }

    /// Empties the dialog body for a new view.
    fn clear(&self) -> Option<gtk::Box> {
        self.next_generation();
        let body = self.body.upgrade()?;
        while let Some(child) = body.first_child() {
            body.remove(&child);
        }
        Some(body)
    }
}

fn background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(work());
    });
    glib::spawn_future_local(async move {
        if let Ok(value) = rx.recv().await {
            done(value);
        }
    });
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .xalign(0.0)
        .build()
}

fn error_text(error: Error) -> String {
    t(match error {
        Error::Key => "gif_error_key",
        Error::RateLimited => "gif_error_rate",
        Error::Network => "gif_error_network",
        Error::TooLarge => "gif_error_too_large",
        Error::Invalid => "gif_error_other",
    })
}

pub(super) fn open(state: &AppState) {
    if state.current_chat.borrow().is_none() {
        toast(state, &t("select_chat_first"));
        return;
    }
    present(state, None);
}

/// The same search, handing the downloaded file to `chosen`.
pub(super) fn pick(state: &AppState, chosen: Rc<dyn Fn(PathBuf)>) {
    present(state, Some(chosen));
}

fn present(state: &AppState, chosen: Option<Rc<dyn Fn(PathBuf)>>) {
    if !*state.session_ready.borrow() {
        toast(state, &t("still_restoring"));
        return;
    }
    let dialog = libadwaita::Dialog::builder()
        .title(t("gif_title"))
        .content_width(520)
        .content_height(600)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(6);
    content.set_margin_bottom(12);

    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.add_css_class("linked");
    let klipy = gtk::ToggleButton::with_label(Provider::Klipy.name());
    let giphy = gtk::ToggleButton::with_label(Provider::Giphy.name());
    giphy.set_group(Some(&klipy));
    klipy.set_active(true);
    tabs.append(&klipy);
    tabs.append(&giphy);
    let google = gtk::Button::with_label(&t("gif_google_images"));
    google.set_tooltip_text(Some(&t("gif_google_images_hint")));
    google.set_halign(gtk::Align::End);
    google.set_hexpand(true);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.append(&tabs);
    header.append(&google);
    content.append(&header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_vexpand(true);
    content.append(&body);

    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&libadwaita::HeaderBar::new());
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let picker = Rc::new(Picker {
        state: state.clone(),
        scope: composer_drafts::scope(state),
        dialog: dialog.downgrade(),
        body: body.downgrade(),
        provider: Cell::new(Provider::Klipy),
        kind: Cell::new(Kind::Gif),
        query: RefCell::new(String::new()),
        generation: Cell::new(0),
        downloading: Cell::new(false),
        chosen,
    });
    for (button, provider) in [(&klipy, Provider::Klipy), (&giphy, Provider::Giphy)] {
        let picker = picker.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                picker.provider.set(provider);
                show_provider(&picker);
            }
        });
    }
    {
        let picker = picker.clone();
        google.connect_clicked(move |_| open_uri(&google_images_url(&picker.query.borrow())));
    }
    {
        let picker = picker.clone();
        dialog.connect_closed(move |_| {
            picker.next_generation();
            picker.dialog.set(None);
        });
    }
    sticker_library::track_dialog(state, &dialog);
    dialog.present(Some(&state.window));
    show_provider(&picker);
}

fn google_images_url(query: &str) -> String {
    let query = query.trim();
    if query.is_empty() {
        return "https://images.google.com/".to_string();
    }
    reqwest::Url::parse_with_params(
        "https://www.google.com/search",
        [("tbm", "isch"), ("q", query)],
    )
    .map_or_else(|_| "https://images.google.com/".to_string(), String::from)
}

/// Results when a key is stored, otherwise the form that asks for one.
fn show_provider(picker: &Rc<Picker>) {
    let Some(body) = picker.clear() else { return };
    body.append(&label(&t("gif_loading")));
    let provider = picker.provider.get();
    let generation = picker.generation.get();
    let picker = picker.clone();
    background(
        move || credentials::api_key(provider.id(), KeyAction::Load),
        move |key| {
            if picker.generation.get() != generation {
                return;
            }
            match key {
                Ok(Some(key)) => show_results(&picker, key),
                Ok(None) => show_key_form(&picker, false, None),
                Err(_) => show_key_form(&picker, false, Some(t("gif_key_store_failed"))),
            }
        },
    );
}

fn show_key_form(picker: &Rc<Picker>, has_key: bool, error: Option<String>) {
    let Some(body) = picker.clear() else { return };
    let provider = picker.provider.get();
    let name = [("provider", provider.name())];
    body.append(&label(&tf("gif_key_intro", &name)));
    let privacy = label(&tf("gif_privacy_note", &name));
    privacy.add_css_class("dim-label");
    body.append(&privacy);

    let get_key = gtk::Button::with_label(&t("gif_get_key"));
    get_key.set_halign(gtk::Align::Start);
    get_key.connect_clicked(move |_| open_uri(provider.key_page()));
    body.append(&get_key);

    let entry = gtk::PasswordEntry::builder()
        .show_peek_icon(true)
        .placeholder_text(t("gif_key_placeholder"))
        .build();
    body.append(&entry);

    let status = label(error.as_deref().unwrap_or(""));
    status.add_css_class("error");

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let save = gtk::Button::with_label(&t("gif_save_key"));
    save.add_css_class("suggested-action");
    save.set_sensitive(false);
    actions.append(&save);
    {
        let save = save.clone();
        entry.connect_changed(move |entry| save.set_sensitive(!entry.text().trim().is_empty()));
    }
    {
        let save = save.clone();
        entry.connect_activate(move |_| save.emit_clicked());
    }
    {
        let picker = picker.clone();
        let entry = entry.downgrade();
        let status = status.clone();
        save.connect_clicked(move |button| {
            let Some(entry) = entry.upgrade() else { return };
            let key = entry.text().trim().to_string();
            if !credentials::valid_api_key(&key) {
                status.set_text(&t("gif_key_invalid_format"));
                return;
            }
            store_key(&picker, KeyAction::Save(key), button, &status);
        });
    }
    if has_key {
        let remove = gtk::Button::with_label(&t("gif_remove_key"));
        remove.add_css_class("destructive-action");
        {
            let picker = picker.clone();
            let status = status.clone();
            remove.connect_clicked(move |button| {
                store_key(&picker, KeyAction::Clear, button, &status);
            });
        }
        actions.append(&remove);
        let cancel = gtk::Button::with_label(&t("gif_cancel"));
        let picker = picker.clone();
        cancel.connect_clicked(move |_| show_provider(&picker));
        actions.append(&cancel);
    }
    body.append(&actions);
    body.append(&status);
}

fn store_key(picker: &Rc<Picker>, action: KeyAction, button: &gtk::Button, status: &gtk::Label) {
    button.set_sensitive(false);
    let provider = picker.provider.get();
    let generation = picker.generation.get();
    let picker = picker.clone();
    let button = button.clone();
    let status = status.clone();
    background(
        move || credentials::api_key(provider.id(), action),
        move |result| {
            if picker.generation.get() != generation {
                return;
            }
            match result {
                Ok(_) => show_provider(&picker),
                Err(_) => {
                    button.set_sensitive(true);
                    status.set_text(&t("gif_key_store_failed"));
                }
            }
        },
    );
}

fn show_results(picker: &Rc<Picker>, key: String) {
    let Some(body) = picker.clear() else { return };
    let provider = picker.provider.get();
    // KLIPY has memes, GIPHY has stickers.
    let other = match provider {
        Provider::Klipy => (Kind::Meme, "gif_kind_meme"),
        Provider::Giphy => (Kind::Sticker, "gif_kind_sticker"),
    };
    if picker.kind.get() != other.0 {
        picker.kind.set(Kind::Gif);
    }
    let (gallery, results) = gallery::Gallery::new(picker.clone(), key);

    // "Search KLIPY" is the placeholder KLIPY requires; it is a brand string.
    let search = gtk::SearchEntry::builder()
        .placeholder_text(format!("Search {}", provider.name()))
        .search_delay(350)
        .hexpand(true)
        .build();
    search.set_text(&picker.query.borrow());
    let kinds = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    kinds.add_css_class("linked");
    let gif = gtk::ToggleButton::with_label("GIF");
    let alternative = gtk::ToggleButton::with_label(&t(other.1));
    alternative.set_group(Some(&gif));
    if picker.kind.get() == Kind::Gif {
        gif.set_active(true);
    } else {
        alternative.set_active(true);
    }
    for (button, kind) in [(&gif, Kind::Gif), (&alternative, other.0)] {
        let picker = picker.clone();
        let gallery = gallery.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                picker.kind.set(kind);
                gallery.restart();
            }
        });
        kinds.append(button);
    }
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    controls.append(&search);
    controls.append(&kinds);
    body.append(&controls);
    body.append(&results);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let attribution = label(&format!("Powered by {}", provider.name()));
    attribution.add_css_class("dim-label");
    attribution.set_hexpand(true);
    footer.append(&attribution);
    let change = gtk::Button::with_label(&t("gif_change_key"));
    change.add_css_class("flat");
    {
        let picker = picker.clone();
        change.connect_clicked(move |_| show_key_form(&picker, true, None));
    }
    footer.append(&change);
    body.append(&footer);

    {
        let picker = picker.clone();
        let gallery = gallery.clone();
        search.connect_search_changed(move |entry| {
            let query = entry.text().to_string();
            if *picker.query.borrow() != query {
                picker.query.replace(query);
                gallery.restart();
            }
        });
    }
    gallery.restart();
    search.grab_focus();
}

fn save_media(directory: &std::path::Path, url: &str) -> Result<PathBuf, Error> {
    let (bytes, extension) = gif_catalog::download(url)?;
    std::fs::create_dir_all(directory).map_err(|_| Error::Invalid)?;
    let mut file = tempfile::Builder::new()
        .prefix("gif-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(directory)
        .map_err(|_| Error::Invalid)?;
    file.write_all(&bytes).map_err(|_| Error::Invalid)?;
    let (_, path) = file.keep().map_err(|_| Error::Invalid)?;
    Ok(path)
}

/// Downloads `url` and hands it to `chosen`, or to the picker's own target.
fn choose(
    picker: &Rc<Picker>,
    url: String,
    status: &gtk::Label,
    chosen: Option<Rc<dyn Fn(PathBuf)>>,
) {
    if picker.downloading.replace(true) {
        return;
    }
    status.set_text(&t("gif_downloading"));
    status.set_visible(true);
    let directory = picker.state.data_dir.join("cache/media");
    let picker = picker.clone();
    let status = status.clone();
    background(
        move || save_media(&directory, &url),
        move |saved| {
            picker.downloading.set(false);
            // Closing the dialog cancels the choice.
            let Some(dialog) = picker.dialog.upgrade() else {
                if let Ok(path) = saved {
                    let _ = std::fs::remove_file(path);
                }
                return;
            };
            match saved {
                Ok(path) => match chosen.as_ref().or(picker.chosen.as_ref()) {
                    Some(chosen) => {
                        dialog.close();
                        chosen(path);
                    }
                    None => {
                        composer_drafts::stage(&picker.state, &picker.scope, path);
                        dialog.close();
                        picker.state.composer.grab_focus();
                    }
                },
                Err(error) => status.set_text(&error_text(error)),
            }
        },
    );
}
