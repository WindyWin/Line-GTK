use super::SettingsDeps;
use crate::i18n;
use crate::theme::presets::Selection;
use gtk::prelude::*;
use libadwaita::prelude::*;

pub(super) fn refresh(row: &libadwaita::ComboRow, config: &crate::config::AppConfig) {
    row.set_selected(Selection::from_settings(&config.theme_set_id, &config.theme).index());
}

pub(super) fn row(deps: &SettingsDeps) -> libadwaita::ComboRow {
    let labels = Selection::ALL.map(|choice| i18n::t(choice.label_key()));
    let row = libadwaita::ComboRow::builder()
        .title(i18n::t("theme"))
        .model(&gtk::StringList::new(
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .use_subtitle(true)
        .build();
    row.set_subtitle_lines(0);
    row.set_widget_name("theme-selection");
    refresh(&row, &deps.config.borrow());
    let (config, data_dir, toast) = (
        deps.config.clone(),
        deps.data_dir.clone(),
        deps.toast.clone(),
    );
    row.connect_selected_notify(move |row| {
        let Some(selection) = Selection::ALL.get(row.selected() as usize).copied() else {
            return;
        };
        // Rollback notifications can be delivered after this handler returns.
        let previous = {
            let config = config.borrow();
            Selection::from_settings(&config.theme_set_id, &config.theme)
        };
        if selection == previous {
            return;
        }
        let result = config
            .borrow_mut()
            .set_theme_selection(&data_dir, selection);
        crate::ui::theme::apply_appearance(&config.borrow());
        if let Err(error) = result {
            tracing::error!(%error, "failed to save theme selection");
            refresh(row, &config.borrow());
            let message = i18n::t("theme_save_failed");
            if let Some(window) = row.root().and_downcast::<libadwaita::PreferencesWindow>() {
                window.add_toast(crate::ui::toasts::plain(&message));
            } else {
                toast(&message);
            }
        }
    });
    row
}

#[cfg(test)]
#[path = "presets_tests.rs"]
mod tests;
