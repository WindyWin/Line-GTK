//! Transactional icon draft. Only the icon preference is committed or restored.
use crate::{
    config::AppConfig,
    i18n,
    theme::icons::{Entry, Icons, Key, Rendering},
};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};
#[derive(Default)]
struct Draft {
    icons: RefCell<Icons>,
    selected: Cell<usize>,
    rendering: Cell<Rendering>,
    updating: Cell<bool>,
    busy: Cell<bool>,
    closed: Cell<bool>,
    generation: Cell<u64>,
    missing: RefCell<std::collections::HashSet<String>>,
}
struct Controls {
    status: glib::WeakRef<libadwaita::ActionRow>,
    rendering: glib::WeakRef<libadwaita::ComboRow>,
    error: glib::WeakRef<gtk::Label>,
    preview: glib::WeakRef<gtk::Button>,
    apply: glib::WeakRef<gtk::Button>,
    sample: glib::WeakRef<gtk::Image>,
}
impl Controls {
    fn error(&self, key: &str) {
        if let Some(error) = self.error.upgrade() {
            error.set_label(&if key.is_empty() {
                String::new()
            } else {
                i18n::t(key)
            });
        }
    }
    fn load(&self, draft: &Draft) {
        let (Some(status), Some(rendering), Some(preview), Some(apply), Some(sample)) = (
            self.status.upgrade(),
            self.rendering.upgrade(),
            self.preview.upgrade(),
            self.apply.upgrade(),
            self.sample.upgrade(),
        ) else {
            return;
        };
        draft.updating.set(true);
        let key = Key::ALL[draft.selected.get()];
        let icons = draft.icons.borrow();
        let entry = icons.0.get(&key);
        let mode = entry.map_or(draft.rendering.get(), |entry| entry.rendering);
        draft.rendering.set(mode);
        rendering.set_selected(u32::from(mode == Rendering::FullColor));
        status.set_subtitle(&i18n::t(if draft.busy.get() {
            "icons_importing"
        } else if entry.is_some_and(|entry| draft.missing.borrow().contains(&entry.asset)) {
            "icons_unavailable"
        } else if entry.is_some() {
            "icons_custom"
        } else {
            "icons_builtin"
        }));
        status.set_activatable(!draft.busy.get());
        preview.set_sensitive(!draft.busy.get());
        apply.set_sensitive(!draft.busy.get());
        crate::ui::theme_icons::image(&sample, key);
        draft.updating.set(false);
    }
}
fn invalidate(draft: &Draft) {
    draft.generation.set(draft.generation.get().wrapping_add(1));
    draft.busy.set(false);
}
pub fn open(parent: &impl IsA<gtk::Window>, config: Rc<RefCell<AppConfig>>, data_dir: PathBuf) {
    build_editor(parent, config, data_dir).0.present();
}
fn build_editor(
    parent: &impl IsA<gtk::Window>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
) -> (gtk::Window, Rc<Draft>, Rc<Controls>) {
    let window = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .title(i18n::t("custom_icons"))
        .default_width(560)
        .default_height(620)
        .build();
    crate::ui::theme::scope(&window);
    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&libadwaita::HeaderBar::new());
    window.set_child(Some(&toolbar));
    let page = libadwaita::PreferencesPage::new();
    toolbar.set_content(Some(&page));
    let draft = Rc::new(Draft {
        icons: RefCell::new(config.borrow().custom_icons.clone()),
        ..Draft::default()
    });
    let group = libadwaita::PreferencesGroup::builder()
        .description(i18n::t("icons_description"))
        .build();
    let labels: Vec<_> = Key::ALL
        .iter()
        .map(|key| i18n::t(&format!("icon_{}", key.name())))
        .collect();
    let labels: Vec<_> = labels.iter().map(String::as_str).collect();
    let key_row = libadwaita::ComboRow::builder()
        .title(i18n::t("icons_action"))
        .use_subtitle(true)
        .model(&gtk::StringList::new(&labels))
        .build();
    key_row.set_widget_name("icons-key");
    group.add(&key_row);
    let status = libadwaita::ActionRow::builder()
        .title(i18n::t("icons_choose"))
        .activatable(true)
        .build();
    status.set_widget_name("icons-file");
    status.add_suffix(&gtk::Image::from_icon_name("document-open-symbolic"));
    group.add(&status);
    let rendering = libadwaita::ComboRow::builder()
        .title(i18n::t("icons_rendering"))
        .use_subtitle(true)
        .model(&gtk::StringList::new(&[
            &i18n::t("icons_symbolic"),
            &i18n::t("icons_full_color"),
        ]))
        .build();
    rendering.set_widget_name("icons-rendering");
    group.add(&rendering);
    let reset_key = gtk::Button::with_label(&i18n::t("icons_reset_action"));
    reset_key.set_widget_name("icons-reset-key");
    group.add(&reset_key);
    page.add(&group);
    let sample_group = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("icons_sample"))
        .description(i18n::t("icons_preview_hint"))
        .build();
    let sample = gtk::Image::builder()
        .pixel_size(32)
        .margin_top(16)
        .margin_bottom(16)
        .build();
    sample.set_widget_name("icons-sample");
    sample_group.add(&sample);
    page.add(&sample_group);
    let help = libadwaita::PreferencesGroup::new();
    let hint = gtk::Label::builder()
        .label(i18n::t("icons_asset_hint"))
        .wrap(true)
        .xalign(0.)
        .build();
    help.add(&hint);
    page.add(&help);
    let error = gtk::Label::builder()
        .wrap(true)
        .xalign(0.)
        .css_classes(["error"])
        .margin_start(18)
        .margin_end(18)
        .build();
    error.set_widget_name("icons-error");
    let buttons = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(2)
        .max_children_per_line(2)
        .row_spacing(8)
        .column_spacing(8)
        .margin_start(12)
        .margin_end(12)
        .margin_top(12)
        .margin_bottom(12)
        .build();
    let reset = gtk::Button::with_label(&i18n::t("colors_reset_all"));
    let cancel = gtk::Button::with_label(&i18n::t("cancel"));
    let preview = gtk::Button::with_label(&i18n::t("colors_preview"));
    let apply = gtk::Button::with_label(&i18n::t("colors_apply"));
    apply.add_css_class("suggested-action");
    for (button, name) in [
        (&reset, "reset"),
        (&cancel, "cancel"),
        (&preview, "preview"),
        (&apply, "apply"),
    ] {
        button.set_widget_name(&format!("icons-{name}"));
        buttons.insert(button, -1);
    }
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bottom.append(&error);
    bottom.append(&buttons);
    toolbar.add_bottom_bar(&bottom);
    let controls = Rc::new(Controls {
        status: status.downgrade(),
        rendering: rendering.downgrade(),
        error: error.downgrade(),
        preview: preview.downgrade(),
        apply: apply.downgrade(),
        sample: sample.downgrade(),
    });
    {
        let draft = draft.clone();
        let controls = controls.clone();
        key_row.connect_selected_notify(move |row| {
            invalidate(&draft);
            draft.selected.set(row.selected() as usize);
            draft.rendering.set(Rendering::Symbolic);
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        rendering.connect_selected_notify(move |row| {
            if draft.updating.get() {
                return;
            }
            let rendering = if row.selected() == 1 {
                Rendering::FullColor
            } else {
                Rendering::Symbolic
            };
            draft.rendering.set(rendering);
            if let Some(entry) = draft
                .icons
                .borrow_mut()
                .0
                .get_mut(&Key::ALL[draft.selected.get()])
            {
                entry.rendering = rendering;
            }
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        reset_key.connect_clicked(move |_| {
            invalidate(&draft);
            draft
                .icons
                .borrow_mut()
                .0
                .remove(&Key::ALL[draft.selected.get()]);
            draft.rendering.set(Rendering::Symbolic);
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        reset.connect_clicked(move |_| {
            invalidate(&draft);
            *draft.icons.borrow_mut() = Icons::default();
            draft.rendering.set(Rendering::Symbolic);
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        preview.connect_clicked(move |_| crate::ui::theme_icons::apply(&draft.icons.borrow()));
    }
    {
        let window = window.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        let parent = window.downgrade();
        let data_dir = data_dir.clone();
        status.connect_activated(move |_| {
            let Some(parent) = parent.upgrade() else {
                return;
            };
            let generation = draft.generation.get();
            let dialog = gtk::FileDialog::builder()
                .title(i18n::t("icons_choose"))
                .modal(true)
                .build();
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("PNG / SVG"));
            filter.add_mime_type("image/png");
            filter.add_mime_type("image/svg+xml");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            let weak = Rc::downgrade(&draft);
            let controls = controls.clone();
            let data_dir = data_dir.clone();
            dialog.open(
                Some(&parent),
                None::<&gtk::gio::Cancellable>,
                move |result| {
                    let Some(draft) = weak.upgrade() else {
                        return;
                    };
                    if draft.closed.get() || draft.generation.get() != generation {
                        return;
                    }
                    if let Ok(file) = result {
                        if let Some(path) = file.path() {
                            begin_import(&draft, &controls, data_dir, path);
                        } else {
                            controls.error("icons_import_failed");
                        }
                    }
                },
            );
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        let config = config.clone();
        let data_dir = data_dir.clone();
        let window = window.downgrade();
        apply.connect_clicked(move |_| {
            let result = config
                .borrow_mut()
                .set_custom_icons(&data_dir, draft.icons.borrow().clone());
            crate::ui::theme_icons::apply(&config.borrow().custom_icons);
            match result {
                Ok(()) => {
                    if let Some(window) = window.upgrade() {
                        window.close();
                    }
                }
                Err(error) => {
                    tracing::error!(%error,"failed to save custom icons");
                    controls.error("icons_save_failed");
                }
            }
        });
    }
    let restore: Rc<dyn Fn()> = {
        let draft = draft.clone();
        Rc::new(move || {
            if draft.closed.replace(true) {
                return;
            }
            invalidate(&draft);
            crate::ui::theme_icons::apply(&config.borrow().custom_icons);
        })
    };
    {
        let restore = restore.clone();
        window.connect_close_request(move |_| {
            restore();
            glib::Propagation::Proceed
        });
    }
    window.connect_destroy(move |_| restore());
    controls.load(&draft);
    check_saved(&draft, &controls, data_dir);
    (window, draft, controls)
}
fn begin_import(draft: &Rc<Draft>, controls: &Rc<Controls>, data_dir: PathBuf, source: PathBuf) {
    invalidate(draft);
    let generation = draft.generation.get();
    let key = Key::ALL[draft.selected.get()];
    let rendering = draft.rendering.get();
    draft.busy.set(true);
    controls.error("");
    controls.load(draft);
    draft.rendering.set(rendering);
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = send.send_blocking(crate::theme::icons::import(&data_dir, &source));
    });
    let weak = Rc::downgrade(draft);
    let controls = controls.clone();
    glib::spawn_future_local(async move {
        let Ok(result) = receive.recv().await else {
            return;
        };
        let Some(draft) = weak.upgrade() else {
            return;
        };
        if draft.closed.get() || draft.generation.get() != generation {
            return;
        }
        draft.busy.set(false);
        match result {
            Ok(asset) => {
                draft.icons.borrow_mut().0.insert(
                    key,
                    Entry {
                        asset,
                        rendering: draft.rendering.get(),
                    },
                );
                controls.load(&draft);
            }
            Err(error) => {
                tracing::warn!(%error,"icon import failed");
                controls.load(&draft);
                controls.error("icons_import_failed");
            }
        }
    });
}
fn check_saved(draft: &Rc<Draft>, controls: &Rc<Controls>, data_dir: PathBuf) {
    let assets: Vec<_> = draft
        .icons
        .borrow()
        .0
        .values()
        .map(|entry| entry.asset.clone())
        .collect();
    if assets.is_empty() {
        return;
    }
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let missing: Vec<_> = assets
            .into_iter()
            .filter(|asset| crate::theme::icons::load(&data_dir, asset).is_err())
            .collect();
        let _ = send.send_blocking(missing);
    });
    let weak = Rc::downgrade(draft);
    let controls = controls.clone();
    glib::spawn_future_local(async move {
        let Ok(missing) = receive.recv().await else {
            return;
        };
        if let Some(draft) = weak.upgrade()
            && !draft.closed.get()
        {
            draft.missing.borrow_mut().extend(missing);
            if !draft.busy.get() {
                controls.load(&draft);
            }
        }
    });
}
#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;
