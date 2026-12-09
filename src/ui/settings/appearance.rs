//! Palette-only draft transaction. Other appearance settings remain independently editable.
use crate::config::AppConfig;
use crate::i18n;
use crate::theme::{Color, CustomColors, Role};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
#[path = "appearance_contrast.rs"]
mod contrast;
#[path = "appearance_preview.rs"]
mod preview;

#[derive(Default)]
struct Draft {
    colors: RefCell<CustomColors>,
    dark: Cell<bool>,
    updating: Cell<bool>,
}

pub fn open(parent: &impl IsA<gtk::Window>, config: Rc<RefCell<AppConfig>>, data_dir: PathBuf) {
    build(parent, config, data_dir).present();
}

pub(in crate::ui) fn build(
    parent: &impl IsA<gtk::Window>,
    config: Rc<RefCell<AppConfig>>,
    data_dir: PathBuf,
) -> gtk::Window {
    let window = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .title(i18n::t("custom_colors"))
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
        colors: RefCell::new(config.borrow().custom_colors.clone()),
        dark: Cell::new(libadwaita::StyleManager::default().is_dark()),
        ..Draft::default()
    });
    let controls = libadwaita::PreferencesGroup::builder()
        .description(format!(
            "{}\n{}",
            i18n::t("colors_live_description"),
            i18n::t("colors_variant_hint")
        ))
        .build();
    let variant = libadwaita::ComboRow::builder()
        .title(i18n::t("colors_edit_variant"))
        .model(&gtk::StringList::new(&[
            &i18n::t("theme_light"),
            &i18n::t("theme_dark"),
        ]))
        .selected(u32::from(draft.dark.get()))
        .build();
    variant.set_widget_name("colors-variant");
    controls.add(&variant);
    page.add(&controls);
    let sample = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("colors_sample"))
        .build();
    sample.add(&preview::sample());
    page.add(&sample);
    let main = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("colors_palette"))
        .description(i18n::t("colors_hex_hint"))
        .build();
    let advanced_group = libadwaita::PreferencesGroup::new();
    let advanced = libadwaita::ExpanderRow::builder()
        .title(i18n::t("colors_advanced"))
        .build();
    advanced.set_widget_name("colors-advanced");
    advanced_group.add(&advanced);
    let mut fields = Vec::new();
    for role in Role::ALL {
        let row = libadwaita::EntryRow::builder()
            .title(i18n::t(&format!("color_{}", role.key())))
            .build();
        row.set_tooltip_text(Some(&i18n::t("colors_hex_hint")));
        row.set_widget_name(&format!("colors-field-{}", role.key()));
        let reset = gtk::Button::builder()
            .icon_name("edit-undo-symbolic")
            .tooltip_text(i18n::t("colors_reset_field"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        reset.set_widget_name(&format!("colors-reset-{}", role.key()));
        let swatch = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::builder().with_alpha(false).build())
            .valign(gtk::Align::Center)
            .tooltip_text(i18n::t("colors_choose"))
            .build();
        swatch.set_widget_name(&format!("colors-swatch-{}", role.key()));
        row.add_suffix(&swatch);
        row.add_suffix(&reset);
        let entry = row.downgrade();
        reset.connect_clicked(move |_| {
            if let Some(entry) = entry.upgrade() {
                entry.set_text("");
            }
        });
        if matches!(
            role,
            Role::Secondary
                | Role::Border
                | Role::Selection
                | Role::OnSelection
                | Role::Focus
                | Role::Link
                | Role::Error
                | Role::Success
        ) {
            advanced.add_row(&row);
        } else {
            main.add(&row);
        }
        fields.push((*role, row, swatch));
    }
    page.add(&main);
    page.add(&advanced_group);
    let feedback = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .build();
    feedback.set_widget_name("colors-contrast");
    let feedback_group = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("colors_contrast"))
        .description(i18n::t("colors_contrast_hint"))
        .build();
    feedback_group.add(&feedback);
    page.add(&feedback_group);
    let error = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .css_classes(["error"])
        .margin_start(18)
        .margin_end(18)
        .build();
    error.set_widget_name("colors-error");
    let buttons = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .row_spacing(8)
        .column_spacing(8)
        .halign(gtk::Align::Fill)
        .margin_start(12)
        .margin_end(12)
        .margin_top(12)
        .margin_bottom(12)
        .build();
    let reset = gtk::Button::with_label(&i18n::t("colors_reset_all"));
    let cancel = gtk::Button::with_label(&i18n::t("cancel"));
    let preview = gtk::Button::with_label(&i18n::t("colors_preview"));
    let apply = gtk::Button::with_label(&i18n::t("colors_apply"));
    reset.set_widget_name("colors-reset");
    cancel.set_widget_name("colors-cancel");
    preview.set_widget_name("colors-preview");
    apply.set_widget_name("colors-apply");
    apply.add_css_class("suggested-action");
    reset.set_halign(gtk::Align::Start);
    buttons.insert(&reset, -1);
    let commit_actions = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .halign(gtk::Align::End)
        .build();
    for button in [&cancel, &preview, &apply] {
        commit_actions.append(button);
    }
    buttons.insert(&commit_actions, -1);
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bottom.append(&error);
    bottom.append(&buttons);
    toolbar.add_bottom_bar(&bottom);
    let references = Rc::new(
        fields
            .iter()
            .map(|(role, row, swatch)| (*role, row.downgrade(), swatch.downgrade()))
            .collect::<Vec<_>>(),
    );
    let validate: Rc<dyn Fn()> = {
        let fields = references.clone();
        let draft = draft.clone();
        let window = window.downgrade();
        let feedback = feedback.downgrade();
        let preview = preview.downgrade();
        let apply = apply.downgrade();
        let error = error.downgrade();
        Rc::new(move || {
            let mut valid = true;
            for (_, row, _) in fields.iter() {
                let Some(row) = row.upgrade() else {
                    continue;
                };
                let text = row.text();
                let good = text.trim().is_empty() || Color::parse(text.trim()).is_ok();
                if good {
                    row.remove_css_class("error");
                } else {
                    row.add_css_class("error");
                }
                valid &= good;
            }
            if let Some(preview) = preview.upgrade() {
                preview.set_sensitive(valid);
            }
            if let Some(apply) = apply.upgrade() {
                apply.set_sensitive(valid);
            }
            if let Some(error) = error.upgrade() {
                error.set_label(&if valid {
                    String::new()
                } else {
                    i18n::t("colors_invalid")
                });
            }
            if let (Some(window), Some(feedback)) = (window.upgrade(), feedback.upgrade()) {
                feedback.set_label(&contrast::feedback(
                    &window,
                    &draft.colors.borrow(),
                    draft.dark.get(),
                ));
            }
        })
    };
    for (role, row, swatch) in &fields {
        let role = *role;
        let swatch_draft = draft.clone();
        let draft = draft.clone();
        let validate = validate.clone();
        let swatch_ref = swatch.downgrade();
        let weak_window = window.downgrade();
        row.connect_changed(move |row| {
            if draft.updating.get() {
                return;
            }
            let text = row.text();
            let parsed = if text.trim().is_empty() {
                Some(None)
            } else {
                Color::parse(text.trim()).ok().map(Some)
            };
            if let Some(value) = parsed {
                draft
                    .colors
                    .borrow_mut()
                    .variant_mut(draft.dark.get())
                    .set(role, value);
                if let (Some(swatch), Some(window)) = (swatch_ref.upgrade(), weak_window.upgrade())
                {
                    let color = contrast::resolved(
                        &window,
                        draft.colors.borrow().variant(draft.dark.get()),
                        role,
                    );
                    draft.updating.set(true);
                    swatch.set_rgba(&gtk::gdk::RGBA::parse(color.css()).unwrap());
                    draft.updating.set(false);
                }
            }
            validate();
        });
        let row = row.downgrade();
        let draft = swatch_draft;
        swatch.connect_rgba_notify(move |swatch| {
            if draft.updating.get() {
                return;
            }
            if let Some(row) = row.upgrade() {
                row.set_text(&contrast::from_rgba(swatch.rgba()).css());
            }
        });
    }
    let load: Rc<dyn Fn()> = {
        let draft = draft.clone();
        let fields = references;
        let window = window.downgrade();
        let validate = validate.clone();
        Rc::new(move || {
            draft.updating.set(true);
            {
                let colors = draft.colors.borrow();
                let palette = colors.variant(draft.dark.get());
                for (role, row, swatch) in fields.iter() {
                    let (Some(row), Some(swatch), Some(window)) =
                        (row.upgrade(), swatch.upgrade(), window.upgrade())
                    else {
                        continue;
                    };
                    row.set_text(&palette.get(*role).map(Color::css).unwrap_or_default());
                    swatch.set_rgba(
                        &gtk::gdk::RGBA::parse(contrast::resolved(&window, palette, *role).css())
                            .unwrap(),
                    );
                }
            }
            draft.updating.set(false);
            validate();
        })
    };
    {
        let load = load.clone();
        let draft = draft.clone();
        variant.connect_selected_notify(move |variant| {
            draft.dark.set(variant.selected() == 1);
            load();
        });
    }
    {
        let load = load.clone();
        let draft = draft.clone();
        reset.connect_clicked(move |_| {
            *draft.colors.borrow_mut() = CustomColors::default();
            load();
        });
    }
    {
        let load = load.clone();
        let draft = draft.clone();
        preview.connect_clicked(move |_| {
            crate::ui::theme::apply_colors(&draft.colors.borrow());
            crate::ui::theme::apply_theme(if draft.dark.get() { "dark" } else { "light" });
            load();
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
    {
        let config = config.clone();
        let draft = draft.clone();
        let window = window.downgrade();
        let error = error.downgrade();
        apply.connect_clicked(move |_| {
            let result = config
                .borrow_mut()
                .set_custom_colors(&data_dir, draft.colors.borrow().clone());
            crate::ui::theme::apply_colors(&config.borrow().custom_colors);
            crate::ui::theme::apply_theme(&config.borrow().theme);
            match result {
                Ok(()) => {
                    if let Some(window) = window.upgrade() {
                        window.close();
                    }
                }
                Err(failure) => {
                    tracing::error!(%failure, "failed to save custom colors");
                    if let Some(error) = error.upgrade() {
                        error.set_label(&i18n::t("colors_save_failed"));
                    }
                }
            }
        });
    }
    let manager = libadwaita::StyleManager::default();
    let subscription = Rc::new(RefCell::new(Some(manager.connect_notify_local(
        None,
        move |_, property| {
            if matches!(property.name(), "dark" | "high-contrast") {
                validate();
            }
        },
    ))));
    let restored = Cell::new(false);
    let restore: Rc<dyn Fn()> = Rc::new(move || {
        if restored.replace(true) {
            return;
        }
        if let Some(subscription) = subscription.borrow_mut().take() {
            manager.disconnect(subscription);
        }
        crate::ui::theme::apply_colors(&config.borrow().custom_colors);
        crate::ui::theme::apply_theme(&config.borrow().theme);
    });
    // GtkWindow::destroy can hide/unrealize before GtkWidget::destroy is emitted.
    {
        let restore = restore.clone();
        window.connect_close_request(move |_| {
            restore();
            gtk::glib::Propagation::Proceed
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
    let weak_window = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(window) = weak_window.upgrade() {
                window.close();
            }
            gtk::glib::Propagation::Stop
        } else {
            gtk::glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    load();
    window
}
