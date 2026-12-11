//! Installed fonts and a live multilingual sample. Font scale is an independent
//! user preference; selecting a family never resets it.
use super::SettingsDeps;
use crate::config::FontSelection;
use crate::i18n;
use crate::ui::theme::{apply_font, typography};
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub(super) fn group(
    deps: &SettingsDeps,
    language: &libadwaita::ComboRow,
) -> (libadwaita::PreferencesGroup, Rc<dyn Fn()>) {
    let group = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("features_font"))
        .description(i18n::t("features_font_desc"))
        .build();
    group.set_widget_name("font-settings");
    let families = typography::installed_families(&group);
    let mut choices = vec![String::new(), String::new()];
    choices.extend(families.iter().cloned());
    let configured = deps.config.borrow().font_family.clone();
    if !configured.is_empty() && !typography::available(&configured, &families) {
        // Preserve a missing selection and explain its fallback. Opening Settings
        // must never silently replace the user's saved family.
        choices.push(configured);
    }
    let choices = Rc::new(choices);
    let mut labels = choices.as_ref().clone();
    labels[0] = i18n::t("font_automatic");
    labels[1] = i18n::t("font_system");
    let model = gtk::StringList::new(&labels.iter().map(String::as_str).collect::<Vec<_>>());
    let row = libadwaita::ComboRow::builder()
        .title(i18n::t("font_family"))
        .model(&model)
        .use_subtitle(true)
        .enable_search(true)
        .build();
    row.set_widget_name("font-family");
    row.set_subtitle_lines(0);
    let status = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["caption", "dim-label"])
        .build();
    status.set_widget_name("font-status");
    let syncing = Rc::new(Cell::new(false));
    let refresh: Rc<dyn Fn()> = {
        let (config, row, status, choices, syncing) = (
            deps.config.clone(),
            row.downgrade(),
            status.clone(),
            choices.clone(),
            syncing.clone(),
        );
        Rc::new(move || {
            let Some(row) = row.upgrade() else {
                return;
            };
            let config = config.borrow();
            let selected = match config.font_selection() {
                FontSelection::Automatic => 0,
                FontSelection::System => 1,
                FontSelection::Installed => choices
                    .iter()
                    .skip(2)
                    .position(|name| name.eq_ignore_ascii_case(&config.font_family))
                    .map_or(gtk::INVALID_LIST_POSITION, |index| index as u32 + 2),
            };
            syncing.set(true);
            row.set_selected(selected);
            syncing.set(false);
            let family = config.effective_font_family();
            let text = if !typography::available(family, &families) {
                i18n::tf("font_missing", &[("name", family)])
            } else if config.font_selection() == FontSelection::Automatic {
                i18n::tf("font_automatic_family", &[("name", family)])
            } else {
                i18n::t("font_fallback_hint")
            };
            status.set_label(&text);
        })
    };
    refresh();
    {
        let (config, data_dir, toast, refresh) = (
            deps.config.clone(),
            deps.data_dir.clone(),
            deps.toast.clone(),
            refresh.clone(),
        );
        row.connect_selected_notify(move |row| {
            if syncing.get() || row.selected() == gtk::INVALID_LIST_POSITION {
                return;
            }
            let selected = row.selected() as usize;
            let mode = match selected {
                0 => FontSelection::Automatic,
                1 => FontSelection::System,
                _ => FontSelection::Installed,
            };
            // GObject can defer a notify emitted by rollback until the current
            // handler returns. Ignore that already-restored selection as well.
            {
                let config = config.borrow();
                if config.font_selection() == mode
                    && (mode != FontSelection::Installed
                        || config.font_family.eq_ignore_ascii_case(&choices[selected]))
                {
                    return;
                }
            }
            if config
                .borrow_mut()
                .set_font(&data_dir, mode, &choices[selected])
                .is_err()
            {
                toast(&i18n::t("font_save_failed"));
            } else {
                let config = config.borrow();
                apply_font(config.effective_font_family(), config.font_scale);
            }
            refresh();
        });
    }
    let external = refresh.clone();
    language.connect_selected_notify(move |_| refresh());
    group.add(&row);
    group.add(&status);
    let sample = gtk::Label::builder()
        .label(typography::SAMPLE)
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    sample.set_widget_name("font-sample");
    sample.update_property(&[gtk::accessible::Property::Description(&i18n::t(
        "font_sample",
    ))]);
    group.add(&sample);
    // Keep the label and slider in one custom box: PreferencesGroup places
    // ActionRows before all non-row children, which would separate this label
    // from its control and the family chooser from its explanation/sample.
    let scale_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(8)
        .build();
    let scale_title = gtk::Label::builder()
        .label(i18n::t("text_scale"))
        .xalign(0.0)
        .wrap(true)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["heading"])
        .build();
    let scale_hint = gtk::Label::builder()
        .label(i18n::t("text_scale_subtitle"))
        .xalign(0.0)
        .wrap(true)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["caption", "dim-label"])
        .build();
    scale_box.append(&scale_title);
    scale_box.append(&scale_hint);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 60.0, 140.0, 5.0);
    scale.set_widget_name("text-scale");
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Right);
    scale.set_digits(0);
    scale.set_hexpand(true);
    scale.set_margin_start(12);
    scale.set_margin_end(12);
    scale.set_margin_bottom(12);
    scale.add_mark(100.0, gtk::PositionType::Bottom, Some("100%"));
    scale.set_value((deps.config.borrow().font_scale * 100.0).clamp(60.0, 140.0));
    scale.set_format_value_func(|_, value| format!("{value:.0}%"));
    scale.update_property(&[gtk::accessible::Property::Label(&i18n::t("text_scale"))]);
    {
        let (config, data_dir, toast) = (
            deps.config.clone(),
            deps.data_dir.clone(),
            deps.toast.clone(),
        );
        let reverting = Cell::new(false);
        scale.connect_value_changed(move |scale| {
            if reverting.get() {
                return;
            }
            let previous = config.borrow().font_scale;
            if (scale.value() / 100.0 - previous).abs() < f64::EPSILON {
                return;
            }
            if config
                .borrow_mut()
                .set_text_scale(&data_dir, scale.value() / 100.0)
                .is_err()
            {
                reverting.set(true);
                scale.set_value(previous * 100.0);
                reverting.set(false);
                toast(&i18n::t("font_save_failed"));
                return;
            }
            let config = config.borrow();
            apply_font(config.effective_font_family(), config.font_scale);
        });
    }
    scale_box.append(&scale);
    group.add(&scale_box);
    (group, external)
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;
