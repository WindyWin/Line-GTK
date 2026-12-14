//! Independent background draft: Preview is temporary; only Apply writes settings.
use crate::config::AppConfig;
use crate::i18n;
use crate::theme::backgrounds::MAX_PANEL_BLUR;
use crate::theme::{Background, Backgrounds, Color, Fit};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct Draft {
    backgrounds: RefCell<Backgrounds>,
    dark: Cell<bool>,
    updating: Cell<bool>,
    closed: Cell<bool>,
    generation: Cell<u64>,
    busy: Cell<bool>,
    unavailable: RefCell<std::collections::HashSet<String>>,
}
struct Controls {
    kind: glib::WeakRef<libadwaita::ComboRow>,
    color: glib::WeakRef<libadwaita::EntryRow>,
    swatch: glib::WeakRef<gtk::ColorDialogButton>,
    image: glib::WeakRef<libadwaita::ActionRow>,
    fit: glib::WeakRef<libadwaita::ComboRow>,
    shadow: glib::WeakRef<libadwaita::SwitchRow>,
    dim: glib::WeakRef<libadwaita::SpinRow>,
    blur: glib::WeakRef<libadwaita::SpinRow>,
    error: glib::WeakRef<gtk::Label>,
    preview: glib::WeakRef<gtk::Button>,
    apply: glib::WeakRef<gtk::Button>,
}
impl Controls {
    fn error(&self, key: &str) {
        if let Some(label) = self.error.upgrade() {
            label.set_label(&if key.is_empty() {
                String::new()
            } else {
                i18n::t(key)
            });
        }
    }
    fn load(&self, draft: &Draft) {
        draft.updating.set(true);
        let backgrounds = draft.backgrounds.borrow();
        let background = backgrounds.variant(draft.dark.get());
        if let Some(kind) = self.kind.upgrade() {
            kind.set_selected(match background {
                Background::Default => 0,
                Background::Solid { .. } => 1,
                Background::Image { .. } => 2,
            });
        }
        if let Some(color) = self.color.upgrade() {
            color.set_visible(matches!(background, Background::Solid { .. }));
            if let Background::Solid { color: value } = background {
                color.set_text(&value.css());
                color.remove_css_class("error");
                if let Some(swatch) = self.swatch.upgrade() {
                    swatch.set_rgba(&gtk::gdk::RGBA::parse(value.css()).unwrap());
                }
            }
        }
        if let Some(row) = self.shadow.upgrade() {
            row.set_visible(!matches!(background, Background::Default));
            row.set_active(backgrounds.text_shadow(draft.dark.get()));
        }
        let image = matches!(background, Background::Image { .. });
        self.image_status(draft, background);
        if let Some(row) = self.fit.upgrade() {
            row.set_visible(image);
            if let Background::Image { fit, .. } = background {
                row.set_selected(match fit {
                    Fit::Cover => 0,
                    Fit::Contain => 1,
                    Fit::Tile => 2,
                });
            }
        }
        if let Some(row) = self.dim.upgrade() {
            row.set_visible(image);
            if let Background::Image { dim, .. } = background {
                row.set_value(f64::from(*dim));
            }
        }
        if let Some(row) = self.blur.upgrade() {
            row.set_visible(image);
            if let Background::Image { blur, .. } = background {
                row.set_value(f64::from(*blur));
            }
        }
        draft.updating.set(false);
        drop(backgrounds);
        self.validate(draft);
    }
    fn image_status(&self, draft: &Draft, background: &Background) {
        if let Some(row) = self.image.upgrade() {
            row.set_visible(matches!(background, Background::Image { .. }));
            row.set_activatable(!draft.busy.get());
            let key = if draft.busy.get() {
                "background_importing"
            } else if let Background::Image { asset, .. } = background {
                if asset.is_empty() {
                    "background_image_hint"
                } else if draft.unavailable.borrow().contains(asset) {
                    "background_unavailable"
                } else {
                    "background_image_ready"
                }
            } else {
                "background_image_hint"
            };
            row.set_subtitle(&i18n::t(key));
        }
    }
    fn validate(&self, draft: &Draft) {
        let complete = {
            let backgrounds = draft.backgrounds.borrow();
            [&backgrounds.light, &backgrounds.dark].iter().all(|background| !matches!(background, Background::Image {asset, ..} if asset.is_empty()))
        };
        let valid = complete
            && !draft.busy.get()
            && match draft.backgrounds.borrow().variant(draft.dark.get()) {
                Background::Solid { .. } => self
                    .color
                    .upgrade()
                    .is_some_and(|row| Color::parse(row.text().trim()).is_ok()),
                Background::Image { asset, .. } => !asset.is_empty(),
                Background::Default => true,
            };
        if !complete && !draft.busy.get() {
            self.error("background_incomplete");
        }
        if let Some(button) = self.preview.upgrade() {
            button.set_sensitive(valid);
        }
        if let Some(button) = self.apply.upgrade() {
            button.set_sensitive(valid);
        }
    }
}
fn invalidate(draft: &Draft) {
    draft.generation.set(draft.generation.get().wrapping_add(1));
    draft.busy.set(false);
}

pub fn open(parent: &impl IsA<gtk::Window>, config: Rc<RefCell<AppConfig>>, data_dir: PathBuf) {
    build(parent, config, data_dir).present();
}
pub(in crate::ui) fn build(
    parent: &impl IsA<gtk::Window>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
) -> gtk::Window {
    build_editor(parent, config, data_dir).0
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
        .title(i18n::t("chat_backgrounds"))
        .default_width(560)
        .default_height(780)
        .build();
    crate::ui::theme::scope(&window);
    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&libadwaita::HeaderBar::new());
    let page = libadwaita::PreferencesPage::new();
    toolbar.set_content(Some(&page));
    window.set_child(Some(&toolbar));
    let draft = Rc::new(Draft {
        backgrounds: RefCell::new(config.borrow().chat_backgrounds.clone()),
        dark: Cell::new(libadwaita::StyleManager::default().is_dark()),
        ..Draft::default()
    });
    let group = libadwaita::PreferencesGroup::builder()
        .description(i18n::t("background_description"))
        .build();
    let variant = combo(
        "background_edit_variant",
        &["theme_light", "theme_dark"],
        "background-variant",
    );
    variant.set_selected(u32::from(draft.dark.get()));
    group.add(&variant);
    page.add(&group);
    let sample_group = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("colors_sample"))
        .build();
    let sample = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_start(16)
        .margin_end(16)
        .margin_top(16)
        .margin_bottom(16)
        .build();
    let sender = gtk::Label::builder()
        .label("Mina")
        .halign(gtk::Align::Start)
        .css_classes(["line-message-sender"])
        .build();
    sample.append(&sender);
    let [incoming, outgoing] = [
        ("Hello! こんにちは 👋", "line-bubble-in", gtk::Align::Start),
        ("Xin chào / สวัสดี", "line-bubble-out", gtk::Align::End),
    ]
    .map(|(text, class, align)| {
        let bubble = gtk::Box::builder()
            .css_classes(["line-bubble", class])
            .halign(align)
            .build();
        let label = gtk::Label::new(Some(text));
        label.add_css_class("line-bubble-text");
        bubble.append(&label);
        sample.append(&bubble);
        bubble
    });
    let time = gtk::Label::builder()
        .label("12:30 ✓")
        .halign(gtk::Align::End)
        .css_classes(["line-msg-time"])
        .build();
    sample.append(&time);
    let composer = gtk::Label::builder()
        .label(i18n::t("type_message"))
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["line-composer", "line-secondary-text"])
        .build();
    sample.append(&composer);
    let preview = crate::ui::theme::backgrounds::backdrop(
        &sample,
        &[
            (incoming.upcast_ref(), 16.0),
            (outgoing.upcast_ref(), 16.0),
            (composer.upcast_ref(), 16.0),
        ],
    );
    preview.add_css_class("line-conversation");
    sample_group.add(&preview);
    page.add(&sample_group);
    let options = libadwaita::PreferencesGroup::builder()
        .description(format!(
            "{}\n{}",
            i18n::t("background_variant_hint"),
            i18n::t("background_image_hint")
        ))
        .build();
    let kind = combo(
        "background_kind",
        &["background_default", "background_solid", "background_image"],
        "background-kind",
    );
    options.add(&kind);
    let color = libadwaita::EntryRow::builder()
        .title(i18n::t("background_color"))
        .build();
    color.set_widget_name("background-color");
    color.set_tooltip_text(Some(&i18n::t("colors_hex_hint")));
    let swatch = gtk::ColorDialogButton::builder()
        .dialog(&gtk::ColorDialog::builder().with_alpha(false).build())
        .valign(gtk::Align::Center)
        .tooltip_text(i18n::t("colors_choose"))
        .build();
    swatch.set_widget_name("background-swatch");
    color.add_suffix(&swatch);
    options.add(&color);
    let image = libadwaita::ActionRow::builder()
        .title(i18n::t("background_choose_image"))
        .activatable(true)
        .build();
    image.set_widget_name("background-image");
    image.add_suffix(&gtk::Image::from_icon_name("document-open-symbolic"));
    options.add(&image);
    let fit = combo(
        "background_fit",
        &["background_cover", "background_contain", "background_tile"],
        "background-fit",
    );
    options.add(&fit);
    let dim = libadwaita::SpinRow::with_range(0.0, 100.0, 5.0);
    dim.set_title(&i18n::t("background_dim"));
    dim.set_widget_name("background-dim");
    options.add(&dim);
    let blur = libadwaita::SpinRow::with_range(0.0, f64::from(MAX_PANEL_BLUR), 1.0);
    blur.set_title(&i18n::t("background_panel_blur"));
    blur.set_subtitle(&i18n::t("background_panel_blur_hint"));
    blur.set_widget_name("background-blur");
    options.add(&blur);
    let shadow = libadwaita::SwitchRow::builder()
        .title(i18n::t("background_text_shadow"))
        .build();
    shadow.set_widget_name("background-text-shadow");
    options.add(&shadow);
    page.add(&options);
    let help = gtk::Label::builder()
        .label(i18n::t("background_preview_hint"))
        .wrap(true)
        .xalign(0.0)
        .build();
    let help_group = libadwaita::PreferencesGroup::new();
    help_group.add(&help);
    let contrast_notice = gtk::Label::builder()
        .label(i18n::t("background_high_contrast"))
        .wrap(true)
        .xalign(0.0)
        .build();
    contrast_notice.set_widget_name("background-high-contrast");
    let manager = libadwaita::StyleManager::default();
    contrast_notice.set_visible(manager.is_high_contrast());
    help_group.add(&contrast_notice);
    let contrast_notice = contrast_notice.downgrade();
    let subscription = Rc::new(RefCell::new(Some(manager.connect_high_contrast_notify(
        move |manager| {
            if let Some(label) = contrast_notice.upgrade() {
                label.set_visible(manager.is_high_contrast());
            }
        },
    ))));
    page.add(&help_group);
    let error = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .css_classes(["error"])
        .margin_start(18)
        .margin_end(18)
        .build();
    error.set_widget_name("background-error");
    let buttons = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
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
    for (button, name) in [
        (&reset, "reset"),
        (&cancel, "cancel"),
        (&preview, "preview"),
        (&apply, "apply"),
    ] {
        button.set_widget_name(&format!("background-{name}"));
    }
    apply.add_css_class("suggested-action");
    reset.set_halign(gtk::Align::Start);
    buttons.insert(&reset, -1);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    for button in [&cancel, &preview, &apply] {
        actions.append(button);
    }
    buttons.insert(&actions, -1);
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bottom.append(&error);
    bottom.append(&buttons);
    toolbar.add_bottom_bar(&bottom);
    let controls = Rc::new(Controls {
        kind: kind.downgrade(),
        color: color.downgrade(),
        swatch: swatch.downgrade(),
        image: image.downgrade(),
        fit: fit.downgrade(),
        dim: dim.downgrade(),
        blur: blur.downgrade(),
        shadow: shadow.downgrade(),
        error: error.downgrade(),
        preview: preview.downgrade(),
        apply: apply.downgrade(),
    });
    {
        let draft = draft.clone();
        shadow.connect_active_notify(move |row| {
            if draft.updating.get() {
                return;
            }
            let mut backgrounds = draft.backgrounds.borrow_mut();
            if draft.dark.get() {
                backgrounds.dark_text_shadow = row.is_active();
            } else {
                backgrounds.light_text_shadow = row.is_active();
            }
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        variant.connect_selected_notify(move |row| {
            invalidate(&draft);
            draft.dark.set(row.selected() == 1);
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        kind.connect_selected_notify(move |row| {
            if draft.updating.get() {
                return;
            }
            invalidate(&draft);
            *draft.backgrounds.borrow_mut().variant_mut(draft.dark.get()) = match row.selected() {
                1 => Background::Solid {
                    color: Color::parse("#dce8f0").unwrap(),
                },
                2 => Background::Image {
                    asset: String::new(),
                    fit: Fit::Cover,
                    dim: 0,
                    blur: 0,
                },
                _ => Background::Default,
            };
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        let swatch = swatch.downgrade();
        color.connect_changed(move |row| {
            if draft.updating.get() {
                return;
            }
            if let Ok(color) = Color::parse(row.text().trim()) {
                *draft.backgrounds.borrow_mut().variant_mut(draft.dark.get()) =
                    Background::Solid { color };
                row.remove_css_class("error");
                controls.error("");
                if let Some(swatch) = swatch.upgrade() {
                    draft.updating.set(true);
                    swatch.set_rgba(&gtk::gdk::RGBA::parse(color.css()).unwrap());
                    draft.updating.set(false);
                }
            } else {
                row.add_css_class("error");
                controls.error("colors_invalid");
            }
            controls.validate(&draft);
        });
    }
    {
        let draft = draft.clone();
        let color = color.downgrade();
        swatch.connect_rgba_notify(move |swatch| {
            if draft.updating.get() {
                return;
            }
            let rgba = swatch.rgba();
            if let Some(row) = color.upgrade() {
                row.set_text(&format!(
                    "#{:02x}{:02x}{:02x}",
                    (rgba.red() * 255.0).round() as u8,
                    (rgba.green() * 255.0).round() as u8,
                    (rgba.blue() * 255.0).round() as u8
                ));
            }
        });
    }
    {
        let draft = draft.clone();
        fit.connect_selected_notify(move |row| {
            if !draft.updating.get()
                && let Background::Image { fit, .. } =
                    draft.backgrounds.borrow_mut().variant_mut(draft.dark.get())
            {
                *fit = match row.selected() {
                    1 => Fit::Contain,
                    2 => Fit::Tile,
                    _ => Fit::Cover,
                };
            }
        });
    }
    {
        let draft = draft.clone();
        dim.connect_value_notify(move |row| {
            if !draft.updating.get()
                && let Background::Image { dim, .. } =
                    draft.backgrounds.borrow_mut().variant_mut(draft.dark.get())
            {
                *dim = row.value() as u8;
            }
        });
    }
    {
        let draft = draft.clone();
        blur.connect_value_notify(move |row| {
            if !draft.updating.get()
                && let Background::Image { blur, .. } =
                    draft.backgrounds.borrow_mut().variant_mut(draft.dark.get())
            {
                *blur = row.value() as u8;
            }
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        let parent = window.downgrade();
        let data_dir = data_dir.clone();
        image.connect_activated(move |_| {
            let Some(parent) = parent.upgrade() else {
                return;
            };
            let dialog = gtk::FileDialog::builder()
                .title(i18n::t("background_choose_image"))
                .modal(true)
                .build();
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("PNG / JPEG / WebP"));
            for mime in ["image/png", "image/jpeg", "image/webp"] {
                filter.add_mime_type(mime);
            }
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            // Picking a different variant or closing while the system picker is open invalidates it.
            let generation = draft.generation.get();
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
                            controls.error("background_import_failed");
                        }
                    }
                },
            );
        });
    }
    {
        let draft = draft.clone();
        let controls = controls.clone();
        reset.connect_clicked(move |_| {
            invalidate(&draft);
            *draft.backgrounds.borrow_mut() = Backgrounds::default();
            controls.error("");
            controls.load(&draft);
        });
    }
    {
        let draft = draft.clone();
        let config = config.clone();
        preview.connect_clicked(move |_| {
            crate::ui::theme::backgrounds::apply(&draft.backgrounds.borrow());
            crate::ui::theme::preview_variant(&config.borrow(), draft.dark.get());
        });
    }
    {
        let window = window.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
    }
    let data_dir_for_status = data_dir.clone();
    {
        let draft = draft.clone();
        let controls = controls.clone();
        let config = config.clone();
        let window = window.downgrade();
        apply.connect_clicked(move |_| {
            let result = config
                .borrow_mut()
                .set_chat_backgrounds(&data_dir, draft.backgrounds.borrow().clone());
            crate::ui::theme::backgrounds::apply(&config.borrow().chat_backgrounds);
            crate::ui::theme::apply_appearance(&config.borrow());
            match result {
                Ok(()) => {
                    if let Some(window) = window.upgrade() {
                        window.close();
                    }
                }
                Err(error) => {
                    tracing::error!(%error,"failed to save chat backgrounds");
                    controls.error("background_save_failed");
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
            if let Some(subscription) = subscription.borrow_mut().take() {
                manager.disconnect(subscription);
            }
            crate::ui::theme::backgrounds::apply(&config.borrow().chat_backgrounds);
            crate::ui::theme::apply_appearance(&config.borrow());
        })
    };
    {
        let restore = restore.clone();
        window.connect_close_request(move |_| {
            restore();
            glib::Propagation::Proceed
        });
    }
    {
        let restore = restore.clone();
        window.connect_hide(move |_| restore());
    }
    {
        let restore = restore.clone();
        window.connect_unrealize(move |_| restore());
    }
    window.connect_destroy(move |_| restore());
    let keys = gtk::EventControllerKey::new();
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    controls.load(&draft);
    check_saved_assets(&draft, &controls, data_dir_for_status);
    (window, draft, controls)
}
fn combo(title: &str, options: &[&str], name: &str) -> libadwaita::ComboRow {
    let labels: Vec<String> = options.iter().map(|key| i18n::t(key)).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let row = libadwaita::ComboRow::builder()
        .title(i18n::t(title))
        .model(&gtk::StringList::new(&labels))
        .build();
    row.set_widget_name(name);
    row
}
fn begin_import(draft: &Rc<Draft>, controls: &Rc<Controls>, data_dir: PathBuf, source: PathBuf) {
    invalidate(draft);
    let generation = draft.generation.get();
    let dark = draft.dark.get();
    draft.busy.set(true);
    controls.error("");
    controls.load(draft);
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = send.send_blocking(crate::theme::backgrounds::import(&data_dir, &source));
    });
    let draft = Rc::downgrade(draft);
    let controls = controls.clone();
    glib::spawn_future_local(async move {
        let Ok(result) = receive.recv().await else {
            return;
        };
        let Some(draft) = draft.upgrade() else {
            return;
        };
        if draft.closed.get() || draft.generation.get() != generation {
            return;
        }
        draft.busy.set(false);
        match result {
            Ok(asset) => {
                if let Background::Image { asset: current, .. } =
                    draft.backgrounds.borrow_mut().variant_mut(dark)
                {
                    *current = asset;
                }
                controls.load(&draft);
            }
            Err(error) => {
                tracing::warn!(%error,"wallpaper import failed");
                controls.load(&draft);
                controls.error("background_import_failed");
            }
        }
    });
}

#[cfg(test)]
#[path = "backgrounds_tests.rs"]
mod tests;

fn check_saved_assets(draft: &Rc<Draft>, controls: &Rc<Controls>, data_dir: PathBuf) {
    let assets: Vec<String> = {
        let backgrounds = draft.backgrounds.borrow();
        [&backgrounds.light, &backgrounds.dark]
            .iter()
            .filter_map(|background| match background {
                Background::Image { asset, .. } if !asset.is_empty() => Some(asset.clone()),
                _ => None,
            })
            .collect()
    };
    if assets.is_empty() {
        return;
    }
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let unavailable: Vec<String> = assets
            .into_iter()
            .filter(|asset| crate::theme::backgrounds::load(&data_dir, asset).is_err())
            .collect();
        let _ = send.send_blocking(unavailable);
    });
    let draft = Rc::downgrade(draft);
    let controls = controls.clone();
    glib::spawn_future_local(async move {
        let Ok(unavailable) = receive.recv().await else {
            return;
        };
        let Some(draft) = draft.upgrade() else {
            return;
        };
        if draft.closed.get() {
            return;
        }
        draft.unavailable.borrow_mut().extend(unavailable);
        controls.image_status(&draft, draft.backgrounds.borrow().variant(draft.dark.get()));
    });
}
