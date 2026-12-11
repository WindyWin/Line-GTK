//! Theme set gallery: save the current appearance, reuse or manage saved sets,
//! and move them between machines as single files.
use super::sets_preview;
use crate::config::AppConfig;
use crate::i18n;
use crate::theme::presets::{self, Selection};
use crate::theme::sets::{self, Font, Look, Mode, ThemeSet};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

/// Widgets are held weakly so closing the window releases everything.
struct Gallery {
    window: glib::WeakRef<libadwaita::Window>,
    page: glib::WeakRef<libadwaita::PreferencesPage>,
    status: glib::WeakRef<gtk::Label>,
    import: glib::WeakRef<gtk::Button>,
    groups: RefCell<Vec<libadwaita::PreferencesGroup>>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
    /// Lets Settings refresh rows that show the applied appearance.
    changed: Box<dyn Fn()>,
    busy: Cell<bool>,
}

pub(super) fn open(
    parent: &impl IsA<gtk::Window>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
    changed: impl Fn() + 'static,
) {
    build(parent, config, data_dir, changed).0.present();
}

fn build(
    parent: &impl IsA<gtk::Window>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
    changed: impl Fn() + 'static,
) -> (libadwaita::Window, Weak<Gallery>) {
    let window = libadwaita::Window::builder()
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .title(i18n::t("theme_sets"))
        .default_width(560)
        .default_height(700)
        .build();
    crate::ui::theme::scope(&window);
    let toolbar = libadwaita::ToolbarView::new();
    let header = libadwaita::HeaderBar::new();
    let import = gtk::Button::with_label(&i18n::t("sets_import"));
    import.set_widget_name("sets-import");
    header.pack_start(&import);
    toolbar.add_top_bar(&header);
    let status = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .visible(false)
        .build();
    status.set_widget_name("sets-status");
    // Feedback stays in view however far the list is scrolled.
    toolbar.add_bottom_bar(&status);
    let page = libadwaita::PreferencesPage::new();
    toolbar.set_content(Some(&page));
    window.set_content(Some(&toolbar));
    let gallery = Rc::new(Gallery {
        window: window.downgrade(),
        page: page.downgrade(),
        status: status.downgrade(),
        import: import.downgrade(),
        groups: RefCell::default(),
        config,
        data_dir,
        changed: Box::new(changed),
        busy: Cell::new(false),
    });
    on_click(&import, &gallery, |gallery| gallery.choose_package());
    gallery.rebuild();
    let weak = Rc::downgrade(&gallery);
    // The window owns the gallery; every other callback holds it weakly.
    window.connect_destroy(move |_| {
        let _ = &gallery;
    });
    (window, weak)
}

fn on_click(button: &gtk::Button, gallery: &Rc<Gallery>, action: impl Fn(&Rc<Gallery>) + 'static) {
    let weak = Rc::downgrade(gallery);
    button.connect_clicked(move |button| {
        // Close the overflow menu the button may be in.
        if let Some(popover) = button
            .ancestor(gtk::Popover::static_type())
            .and_downcast::<gtk::Popover>()
        {
            popover.popdown();
        }
        if let Some(gallery) = Weak::upgrade(&weak) {
            action(&gallery);
        }
    });
}
fn button(label: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(
            &gtk::Label::builder()
                .label(label)
                .wrap(true)
                .justify(gtk::Justification::Center)
                .build(),
        )
        .build();
    button.set_widget_name(name);
    button
}
fn text(value: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(value)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .css_classes(classes.to_vec())
        .build()
}

/// What the set actually changes; everything else stays built-in.
fn summary(look: &Look) -> String {
    let mut parts = Vec::new();
    let (light, dark) = (!look.colors.light.is_empty(), !look.colors.dark.is_empty());
    if light || dark {
        let variants: Vec<_> = [(light, "theme_light"), (dark, "theme_dark")]
            .into_iter()
            .filter(|(present, _)| *present)
            .map(|(_, key)| i18n::t(key))
            .collect();
        parts.push(i18n::tf(
            "sets_has_colors",
            &[("variants", &variants.join(", "))],
        ));
    }
    if look.backgrounds != Default::default() {
        parts.push(i18n::t("sets_has_background"));
    }
    if !look.icons.0.is_empty() {
        parts.push(i18n::tf(
            "sets_has_icons",
            &[("count", &look.icons.0.len().to_string())],
        ));
    }
    match &look.font {
        Font::Automatic => {}
        Font::System => parts.push(i18n::t("font_system")),
        Font::Installed { family } => {
            parts.push(i18n::tf("sets_has_font", &[("name", family)]));
        }
    }
    if parts.is_empty() {
        i18n::t("sets_builtin_look")
    } else {
        parts.join(" · ")
    }
}

/// The immutable themes, as sets that can be previewed, used and duplicated.
fn builtins() -> Vec<(Selection, ThemeSet)> {
    [
        Selection::System,
        Selection::Latte,
        Selection::Mocha,
        Selection::Frappe,
    ]
    .into_iter()
    .map(|selection| {
        let mut look = Look::default();
        let mut mode = None;
        if let (Some(palette), Some(dark)) = (
            presets::palette(selection.id()),
            presets::is_dark(selection.id()),
        ) {
            *look.colors.variant_mut(dark) = palette.clone();
            mode = Mode::from_setting(selection.mode());
        }
        let name = i18n::t(if selection == Selection::System {
            "sets_default"
        } else {
            selection.label_key()
        });
        let id = selection.id().into();
        (
            selection,
            ThemeSet {
                id,
                name,
                mode,
                look,
            },
        )
    })
    .collect()
}

impl Gallery {
    fn report(&self, message: &str, failed: bool) {
        if let Some(status) = self.status.upgrade() {
            status.set_label(message);
            status.set_visible(!message.is_empty());
            if failed {
                status.add_css_class("error");
            } else {
                status.remove_css_class("error");
            }
        }
    }
    fn failed(&self, key: &str, error: impl std::fmt::Display) {
        tracing::warn!(%error, key, "theme set operation failed");
        self.report(&i18n::t(key), true);
    }

    fn rebuild(self: &Rc<Self>) {
        let Some(page) = self.page.upgrade() else {
            return;
        };
        for group in self.groups.borrow_mut().drain(..) {
            page.remove(&group);
        }
        let saved = sets::list(&self.data_dir);
        let groups = [
            self.current_group(&saved),
            self.saved_group(&saved),
            self.builtin_group(),
        ];
        for group in &groups {
            page.add(group);
        }
        self.groups.borrow_mut().extend(groups);
    }

    fn current_group(self: &Rc<Self>, saved: &[ThemeSet]) -> libadwaita::PreferencesGroup {
        let group = libadwaita::PreferencesGroup::builder()
            .title(i18n::t("sets_current"))
            .description(i18n::t("sets_current_hint"))
            .build();
        let name = libadwaita::EntryRow::builder()
            .title(i18n::t("sets_name"))
            .build();
        name.set_widget_name("sets-name");
        group.add(&name);
        let actions = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(8)
            .build();
        let save = button(&i18n::t("sets_save"), "sets-save");
        save.add_css_class("suggested-action");
        {
            let name = name.downgrade();
            on_click(&save, self, move |gallery| {
                let typed = name.upgrade().map(|row| row.text().to_string());
                gallery.save_current(typed.as_deref().unwrap_or_default());
            });
        }
        actions.append(&save);
        let id = self.config.borrow().theme_set_id.clone();
        if let Some(set) = saved.iter().find(|set| set.id == id) {
            let (mode, look) = self.config.borrow().visible_look();
            let update = button(
                &i18n::tf("sets_update", &[("name", &set.name)]),
                "sets-update",
            );
            // A set without a mode of its own follows whichever is current.
            update.set_sensitive(look != set.look || set.mode.is_some_and(|own| mode != Some(own)));
            let id = set.id.clone();
            on_click(&update, self, move |gallery| gallery.update_set(&id));
            actions.append(&update);
        }
        group.add(&actions);
        group
    }

    fn card(&self, set: &ThemeSet, in_use: bool, actions: &gtk::Box) -> gtk::Box {
        let card = gtk::Box::builder()
            .css_classes(["card"])
            .margin_bottom(12)
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .hexpand(true)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&sets_preview::new(&self.data_dir, set));
        content.append(&text(&set.name, &["heading"]));
        content.append(&text(&summary(&set.look), &["caption", "dim-label"]));
        if let Font::Installed { family } = &set.look.font {
            let families = crate::ui::theme::typography::installed_families(&content);
            if !crate::ui::theme::typography::available(family, &families) {
                content.append(&text(
                    &i18n::tf("font_missing", &[("name", family)]),
                    &["caption", "warning"],
                ));
            }
        }
        if in_use {
            let marker = text(&i18n::t("sets_in_use"), &["caption", "accent"]);
            marker.set_widget_name(&format!("sets-in-use-{}", set.id));
            content.append(&marker);
        }
        content.append(actions);
        card.append(&content);
        card
    }

    fn saved_group(self: &Rc<Self>, saved: &[ThemeSet]) -> libadwaita::PreferencesGroup {
        let group = libadwaita::PreferencesGroup::builder()
            .title(i18n::t("sets_yours"))
            .build();
        if saved.is_empty() {
            group.set_description(Some(&i18n::t("sets_none")));
        }
        let current = self.config.borrow().theme_set_id.clone();
        for set in saved {
            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let apply = button(&i18n::t("sets_use"), &format!("sets-use-{}", set.id));
            apply.set_hexpand(true);
            {
                let set = set.clone();
                on_click(&apply, self, move |gallery| gallery.request_use(&set));
            }
            actions.append(&apply);
            let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let popover = gtk::Popover::builder().child(&menu).build();
            type Action = fn(&Rc<Gallery>, &ThemeSet);
            let entries: [(&str, &str, Action); 4] = [
                ("sets_rename", "rename", Gallery::request_rename),
                ("sets_duplicate", "duplicate", Gallery::duplicate),
                ("sets_export", "export", Gallery::choose_destination),
                ("sets_delete", "delete", Gallery::request_delete),
            ];
            for (key, name, action) in entries {
                let item = button(&i18n::t(key), &format!("sets-{name}-{}", set.id));
                item.add_css_class("flat");
                let set = set.clone();
                on_click(&item, self, move |gallery| action(gallery, &set));
                menu.append(&item);
            }
            let more = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text(i18n::t("sets_more"))
                .popover(&popover)
                .build();
            more.set_widget_name(&format!("sets-more-{}", set.id));
            more.update_property(&[gtk::accessible::Property::Label(&i18n::t("sets_more"))]);
            actions.append(&more);
            group.add(&self.card(set, set.id == current, &actions));
        }
        group
    }

    fn builtin_group(self: &Rc<Self>) -> libadwaita::PreferencesGroup {
        let group = libadwaita::PreferencesGroup::builder()
            .title(i18n::t("sets_builtin"))
            .build();
        for (selection, set) in builtins() {
            let in_use = {
                let config = self.config.borrow();
                config.theme_set_id == selection.id()
                    && (selection != Selection::System || config.personal_look() == set.look)
            };
            let actions = gtk::Box::builder().spacing(6).homogeneous(true).build();
            let apply = button(&i18n::t("sets_use"), &format!("sets-use-{}", set.id));
            on_click(&apply, self, move |gallery| gallery.use_builtin(selection));
            actions.append(&apply);
            let copy = button(
                &i18n::t("sets_duplicate"),
                &format!("sets-duplicate-{}", set.id),
            );
            {
                let set = set.clone();
                on_click(&copy, self, move |gallery| gallery.duplicate(&set));
            }
            actions.append(&copy);
            group.add(&self.card(&set, in_use, &actions));
        }
        group
    }

    fn save_current(self: &Rc<Self>, typed: &str) {
        let name = sets::clean_name(typed).unwrap_or_else(|| {
            let number = sets::list(&self.data_dir).len() + 1;
            i18n::tf("sets_default_name", &[("number", &number.to_string())])
        });
        let (mode, look) = self.config.borrow().visible_look();
        let set = match sets::create(&self.data_dir, &name, mode, look) {
            Ok(set) => set,
            Err(error) => return self.failed("sets_save_failed", error),
        };
        // With a preset selected, switching to the new set would overwrite the
        // personal colors hidden behind it, so only save.
        let on_preset = presets::palette(&self.config.borrow().theme_set_id).is_some();
        if !on_preset {
            let result = self
                .config
                .borrow_mut()
                .set_theme_set_id(&self.data_dir, &set.id);
            if let Err(error) = result {
                let _ = sets::delete(&self.data_dir, &set.id);
                return self.failed("sets_save_failed", error);
            }
        }
        self.report(&i18n::tf("sets_saved", &[("name", &set.name)]), false);
        self.rebuild();
    }

    fn update_set(self: &Rc<Self>, id: &str) {
        let (mode, look) = self.config.borrow().visible_look();
        let result = sets::load(&self.data_dir, id).and_then(|mut set| {
            set.mode = set.mode.and(mode);
            set.look = look;
            sets::save(&self.data_dir, &set)?;
            Ok(set)
        });
        match result {
            Ok(set) => {
                self.report(&i18n::tf("sets_saved", &[("name", &set.name)]), false);
                self.rebuild();
            }
            Err(error) => self.failed("sets_save_failed", error),
        }
    }

    /// Run `replace` directly, or after confirming if it would discard an
    /// appearance that no saved set holds.
    fn replacing_appearance(self: &Rc<Self>, next: &Look, replace: impl Fn(&Rc<Self>) + 'static) {
        let current = self.config.borrow().personal_look();
        if current == Look::default()
            || current == *next
            || sets::list(&self.data_dir)
                .iter()
                .any(|set| set.look == current)
        {
            return replace(self);
        }
        let dialog = libadwaita::AlertDialog::new(
            Some(&i18n::t("sets_unsaved_title")),
            Some(&i18n::t("sets_unsaved_body")),
        );
        dialog.add_response("cancel", &i18n::t("cancel"));
        dialog.add_response("replace", &i18n::t("sets_unsaved_replace"));
        dialog.set_response_appearance("replace", libadwaita::ResponseAppearance::Destructive);
        self.ask(dialog, move |gallery, response| {
            if response == "replace" {
                replace(gallery);
            }
        });
    }

    fn ask(
        self: &Rc<Self>,
        dialog: libadwaita::AlertDialog,
        answer: impl Fn(&Rc<Self>, &str) + 'static,
    ) {
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if let Some(gallery) = weak.upgrade() {
                answer(&gallery, response);
            }
        });
        dialog.present(self.window.upgrade().as_ref());
    }

    fn applied(self: &Rc<Self>, result: std::io::Result<()>, name: &str) {
        match result {
            Ok(()) => {
                crate::ui::theme::apply(&self.config.borrow());
                (self.changed)();
                self.report(&i18n::tf("sets_applied", &[("name", name)]), false);
                self.rebuild();
            }
            Err(error) => self.failed("theme_save_failed", error),
        }
    }

    fn request_use(self: &Rc<Self>, set: &ThemeSet) {
        let set = set.clone();
        self.replacing_appearance(&set.look.clone(), move |gallery| {
            let result = gallery
                .config
                .borrow_mut()
                .use_theme_set(&gallery.data_dir, &set);
            gallery.applied(result, &set.name);
        });
    }

    fn use_builtin(self: &Rc<Self>, selection: Selection) {
        // Presets keep the personal appearance; only the default replaces it.
        if selection != Selection::System {
            let result = self
                .config
                .borrow_mut()
                .set_theme_selection(&self.data_dir, selection);
            return self.applied(result, &i18n::t(selection.label_key()));
        }
        self.replacing_appearance(&Look::default(), |gallery| {
            let result = gallery
                .config
                .borrow_mut()
                .reset_appearance(&gallery.data_dir);
            gallery.applied(result, &i18n::t("sets_default"));
        });
    }

    fn duplicate(self: &Rc<Self>, set: &ThemeSet) {
        let name = i18n::tf("sets_copy_name", &[("name", &set.name)]);
        match sets::create(&self.data_dir, &name, set.mode, set.look.clone()) {
            Ok(copy) => {
                self.report(&i18n::tf("sets_saved", &[("name", &copy.name)]), false);
                self.rebuild();
            }
            Err(error) => self.failed("sets_save_failed", error),
        }
    }

    fn request_rename(self: &Rc<Self>, set: &ThemeSet) {
        let dialog = libadwaita::AlertDialog::new(Some(&i18n::t("sets_rename")), None);
        let entry = gtk::Entry::builder()
            .text(&set.name)
            .max_length(sets::MAX_NAME_CHARS as i32)
            .activates_default(true)
            .build();
        entry.set_widget_name("sets-rename-entry");
        entry.update_property(&[gtk::accessible::Property::Label(&i18n::t("sets_name"))]);
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", &i18n::t("cancel"));
        dialog.add_response("rename", &i18n::t("sets_rename"));
        dialog.set_response_appearance("rename", libadwaita::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        let id = set.id.clone();
        self.ask(dialog, move |gallery, response| {
            if response != "rename" {
                return;
            }
            match sets::rename(&gallery.data_dir, &id, &entry.text()) {
                Ok(_) => {
                    gallery.report("", false);
                    gallery.rebuild();
                }
                Err(error) => gallery.failed("sets_save_failed", error),
            }
        });
    }

    fn request_delete(self: &Rc<Self>, set: &ThemeSet) {
        let dialog = libadwaita::AlertDialog::new(
            Some(&i18n::tf("sets_delete_title", &[("name", &set.name)])),
            Some(&i18n::t("sets_delete_body")),
        );
        dialog.add_response("cancel", &i18n::t("cancel"));
        dialog.add_response("delete", &i18n::t("sets_delete"));
        dialog.set_response_appearance("delete", libadwaita::ResponseAppearance::Destructive);
        let set = set.clone();
        self.ask(dialog, move |gallery, response| {
            if response != "delete" {
                return;
            }
            if let Err(error) = sets::delete(&gallery.data_dir, &set.id) {
                return gallery.failed("sets_delete_failed", error);
            }
            if gallery.config.borrow().theme_set_id == set.id {
                // The appearance on screen stays; it just belongs to no set now.
                let result = gallery
                    .config
                    .borrow_mut()
                    .set_theme_set_id(&gallery.data_dir, crate::theme::DEFAULT_THEME_ID);
                if let Err(error) = result {
                    tracing::warn!(%error, "failed to forget deleted theme set");
                }
            }
            gallery.report(&i18n::tf("sets_deleted", &[("name", &set.name)]), false);
            gallery.rebuild();
        });
    }

    fn file_dialog(&self, title: &str) -> gtk::FileDialog {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&i18n::t("sets_file_type")));
        filter.add_suffix(sets::EXTENSION);
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        gtk::FileDialog::builder()
            .title(title)
            .filters(&filters)
            .modal(true)
            .build()
    }

    fn choose_package(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.file_dialog(&i18n::t("sets_import")).open(
            self.window.upgrade().as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                let (Ok(file), Some(gallery)) = (result, weak.upgrade()) else {
                    return;
                };
                match file.path() {
                    Some(path) => gallery.import_from(path),
                    None => gallery.report(&i18n::t("sets_import_failed"), true),
                }
            },
        );
    }

    fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        if let Some(import) = self.import.upgrade() {
            import.set_sensitive(!busy);
        }
    }

    /// Decode on a worker. Closing the window meanwhile discards the staging.
    fn import_from(self: &Rc<Self>, path: PathBuf) {
        if self.busy.get() {
            return;
        }
        self.set_busy(true);
        self.report(&i18n::t("sets_importing"), false);
        let data_dir = self.data_dir.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || sets::stage(&data_dir, &path)).await;
            let (Ok(result), Some(gallery)) = (result, weak.upgrade()) else {
                return;
            };
            gallery.set_busy(false);
            match result {
                Ok(staged) => gallery.resolve_import(staged),
                Err(error) if error.is::<sets::NewerVersion>() => {
                    gallery.failed("sets_import_newer", error);
                }
                Err(error) => gallery.failed("sets_import_failed", error),
            }
        });
    }

    fn resolve_import(self: &Rc<Self>, staged: sets::Staged) {
        let Ok(existing) = sets::load(&self.data_dir, &staged.set.id) else {
            return self.install(staged, None);
        };
        self.report("", false);
        let dialog = libadwaita::AlertDialog::new(
            Some(&i18n::t("sets_conflict_title")),
            Some(&i18n::tf("sets_conflict_body", &[("name", &existing.name)])),
        );
        dialog.add_response("cancel", &i18n::t("cancel"));
        dialog.add_response("copy", &i18n::t("sets_conflict_copy"));
        dialog.add_response("replace", &i18n::t("sets_conflict_replace"));
        dialog.set_response_appearance("replace", libadwaita::ResponseAppearance::Destructive);
        let staged = RefCell::new(Some(staged));
        self.ask(dialog, move |gallery, response| {
            let Some(staged) = staged.borrow_mut().take() else {
                return;
            };
            match response {
                "replace" => gallery.install(staged, None),
                "copy" => {
                    let name = i18n::tf("sets_copy_name", &[("name", &staged.set.name)]);
                    gallery.install(staged, Some(name));
                }
                _ => {}
            }
        });
    }

    fn install(self: &Rc<Self>, staged: sets::Staged, copy_name: Option<String>) {
        match sets::install(&self.data_dir, staged, copy_name.as_deref()) {
            Ok(set) => {
                self.report(&i18n::tf("sets_imported", &[("name", &set.name)]), false);
                self.rebuild();
            }
            Err(error) => self.failed("sets_import_failed", error),
        }
    }

    fn choose_destination(self: &Rc<Self>, set: &ThemeSet) {
        let dialog = self.file_dialog(&i18n::t("sets_export"));
        let stem: String = set
            .name
            .chars()
            .map(|c| if matches!(c, '/' | '\\') { '-' } else { c })
            .collect();
        dialog.set_initial_name(Some(&format!("{stem}.{}", sets::EXTENSION)));
        let weak = Rc::downgrade(self);
        let set = set.clone();
        dialog.save(
            self.window.upgrade().as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                let (Ok(file), Some(gallery)) = (result, weak.upgrade()) else {
                    return;
                };
                match file.path() {
                    Some(path) => gallery.export_to(set.clone(), path),
                    None => gallery.report(&i18n::t("sets_export_failed"), true),
                }
            },
        );
    }

    fn export_to(self: &Rc<Self>, set: ThemeSet, path: PathBuf) {
        let data_dir = self.data_dir.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let name = set.name.clone();
            let result =
                gtk::gio::spawn_blocking(move || sets::export(&data_dir, &set, &path)).await;
            let (Ok(result), Some(gallery)) = (result, weak.upgrade()) else {
                return;
            };
            match result {
                Ok(()) => gallery.report(&i18n::tf("sets_exported", &[("name", &name)]), false),
                Err(error) => gallery.failed("sets_export_failed", error),
            }
        });
    }
}

#[cfg(test)]
#[path = "sets_tests.rs"]
mod tests;
