use super::*;
use crate::theme::{
    Color,
    presets::{FRAPPE_ID, LATTE_ID, MOCHA_ID, Selection},
};
use crate::ui::history::integration_tests::{fixture_state, message_json, screenshot, settle};
use crate::ui::*;
use std::path::{Path, PathBuf};

fn find(widget: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let widget = widget.as_ref();
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
fn named<T: IsA<gtk::Widget> + glib::object::Cast>(
    window: &impl IsA<gtk::Widget>,
    name: &str,
) -> T {
    find(window, name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .downcast::<T>()
        .ok()
        .unwrap()
}
fn pictures() -> PathBuf {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/theme-presets");
    if libadwaita::StyleManager::default().is_high_contrast() {
        path = path.join("high-contrast");
    }
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn settings(state: &AppState) -> libadwaita::PreferencesWindow {
    state.settings_btn.emit_clicked();
    settle();
    let window = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<libadwaita::PreferencesWindow>().ok())
        .find(|w| w.is_visible())
        .unwrap();
    // A default size changed after mapping is only a request; remap so the
    // compositor applies the narrow size deterministically.
    window.set_visible(false);
    window.set_default_size(420, 740);
    window.present();
    settle();
    window
}
fn rgba(widget: &impl IsA<gtk::Widget>) -> String {
    let color = widget.color();
    format!(
        "#{:02x}{:02x}{:02x}",
        (color.red() * 255.0).round() as u8,
        (color.green() * 255.0).round() as u8,
        (color.blue() * 255.0).round() as u8
    )
}
fn select(row: &libadwaita::ComboRow, selection: Selection) {
    row.set_selected(selection.index());
    settle();
}
fn fixture(tag: &str) -> (AppState, PathBuf) {
    let (state, root) = fixture_state(tag);
    state.config.borrow_mut().language = "en".into();
    state.config.borrow_mut().theme = "light".into();
    state.config.borrow_mut().animations = false;
    apply_ui_language(&state);
    theme::apply(&state.config.borrow());
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    let chat: ChatInfo = serde_json::from_value(
        serde_json::json!({"mid":"c-fixture","name":"Weekend plans","kind":"group"}),
    )
    .unwrap();
    apply_chats(&state, vec![chat], false);
    state.chat_title.set_label("Mina · Theme presets");
    apply_messages(
        &state,
        (1..=24)
            .map(|id| {
                let mut value = message_json(id);
                value["mine"] = serde_json::json!(id % 3 == 0);
                value["text"] =
                    serde_json::json!(format!("Message {id}: こんにちは / สวัสดี / Xin chào 👋"));
                serde_json::from_value(value).unwrap()
            })
            .collect(),
    );
    state
        .composer
        .buffer()
        .set_text("Draft stays here · 日本語 / Tiếng Việt / ไทย");
    state.window.present();
    settle();
    (state, root)
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_presets_live_rendering_and_narrow_settings() {
    let (state, root) = fixture("theme-presets");
    let pictures = pictures();
    let rows = state.message_rows.borrow().clone();
    let buffer = state.composer.buffer();
    let draft = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let window = settings(&state);
    let row = named::<libadwaita::ComboRow>(&window, "theme-selection");
    assert_eq!(row.model().unwrap().n_items(), 6);
    let auxiliary = gtk::Window::builder().transient_for(&state.window).build();
    theme::scope(&auxiliary);
    let probe = gtk::Label::new(Some("Already open auxiliary window"));
    auxiliary.set_child(Some(&probe));
    auxiliary.present();
    for (selection, name, text, base) in [
        (Selection::Light, "light", "", ""),
        (Selection::Dark, "dark", "", ""),
        (Selection::Latte, "latte", "#4c4f69", "#eff1f5"),
        (Selection::Mocha, "mocha", "#cdd6f4", "#1e1e2e"),
        (Selection::Frappe, "frappe", "#c6d0f5", "#303446"),
    ] {
        select(&row, selection);
        assert_eq!(state.config.borrow().theme_set_id, selection.id());
        let loaded = AppConfig::load(&state.data_dir);
        assert_eq!(loaded.theme_set_id, selection.id());
        theme::apply(&loaded);
        settle();
        assert_eq!(
            libadwaita::StyleManager::default().is_dark(),
            selection.mode() == "dark"
        );
        let conversation = pictures.join(format!("conversation-{name}.png"));
        screenshot(&state.window, &conversation);
        screenshot(&window, &pictures.join(format!("settings-{name}-420.png")));
        if !text.is_empty() && !libadwaita::StyleManager::default().is_high_contrast() {
            assert_eq!(rgba(&probe), text);
            let later = gtk::Window::new();
            theme::scope(&later);
            let label = gtk::Label::new(Some("New window"));
            // Stock Adwaita accents must follow the preset, not the desktop accent.
            let accent = gtk::Label::new(Some("Accent"));
            accent.add_css_class("accent");
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            column.append(&label);
            column.append(&accent);
            later.set_child(Some(&column));
            later.present();
            settle();
            assert_eq!(rgba(&label), text);
            let focus = crate::theme::presets::palette(selection.id())
                .and_then(|palette| palette.focus)
                .unwrap();
            assert_eq!(rgba(&accent), focus.css(), "{name}: Adwaita accent");
            later.close();
            // Verify actual rendered conversation pixels, rather than CSS strings.
            let image = image::open(conversation).unwrap().to_rgb8();
            let base = Color::parse(base).unwrap().css();
            let channels: Vec<u8> = (1..7)
                .step_by(2)
                .map(|i| u8::from_str_radix(&base[i..i + 2], 16).unwrap())
                .collect();
            let count = image
                .pixels()
                .filter(|pixel| pixel.0.as_slice() == channels.as_slice())
                .count();
            assert!(count > 10_000, "{name}: only {count} base-color pixels");
        }
        assert_eq!(*state.message_rows.borrow(), rows);
        assert_eq!(
            buffer.text(&buffer.start_iter(), &buffer.end_iter(), false),
            draft
        );
    }
    select(&row, Selection::System);
    assert_eq!(
        libadwaita::StyleManager::default().color_scheme(),
        libadwaita::ColorScheme::Default
    );
    window.close();
    for language in ["en", "vi", "th", "ja"] {
        state.config.borrow_mut().language = language.into();
        apply_ui_language(&state);
        let window = settings(&state);
        let row = named::<libadwaita::ComboRow>(&window, "theme-selection");
        select(&row, Selection::Frappe);
        assert!(window.width() <= 420, "{language}: {}", window.width());
        assert!(row.uses_subtitle());
        screenshot(
            &window,
            &pictures.join(format!("settings-{language}-420.png")),
        );
        window.close();
    }
    auxiliary.close();
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.close();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_presets_personal_preview_restore_and_failed_save() {
    let (state, root) = fixture("theme-presets-transactions");
    let personal = Color::parse("#abcdef").unwrap();
    state.config.borrow_mut().custom_colors.dark.text = Some(personal);
    state.config.borrow_mut().font_scale = 1.15;
    let before = state.config.borrow().clone();
    let window = settings(&state);
    let row = named::<libadwaita::ComboRow>(&window, "theme-selection");
    select(&row, Selection::Mocha);
    assert_eq!(state.config.borrow().custom_colors, before.custom_colors);
    assert_eq!(state.config.borrow().font_scale, before.font_scale);
    std::fs::create_dir(state.data_dir.join(".settings.json.tmp")).unwrap();
    select(&row, Selection::Frappe);
    assert_eq!(row.selected(), Selection::Mocha.index());
    assert_eq!(state.config.borrow().theme_set_id, MOCHA_ID);
    assert_eq!(AppConfig::load(&state.data_dir).theme_set_id, MOCHA_ID);
    assert!(libadwaita::StyleManager::default().is_dark());
    std::fs::remove_dir(state.data_dir.join(".settings.json.tmp")).unwrap();

    let editor =
        super::super::appearance::build(&window, state.config.clone(), state.data_dir.clone());
    editor.present();
    named::<libadwaita::EntryRow>(&editor, "colors-field-text").set_text("#ffddaa");
    named::<gtk::Button>(&editor, "colors-preview").emit_clicked();
    settle();
    assert_eq!(rgba(&state.chat_title), "#ffddaa");
    named::<gtk::Button>(&editor, "colors-cancel").emit_clicked();
    settle();
    assert_eq!(state.config.borrow().theme_set_id, MOCHA_ID);
    assert_eq!(rgba(&state.chat_title), "#cdd6f4");
    assert_eq!(state.config.borrow().custom_colors, before.custom_colors);
    let background_editor =
        super::super::backgrounds::build(&window, state.config.clone(), state.data_dir.clone());
    background_editor.present();
    named::<libadwaita::ComboRow>(&background_editor, "background-variant").set_selected(0);
    named::<gtk::Button>(&background_editor, "background-preview").emit_clicked();
    settle();
    assert!(!libadwaita::StyleManager::default().is_dark());
    assert_ne!(rgba(&state.chat_title), "#cdd6f4");
    background_editor.close();
    settle();
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(rgba(&state.chat_title), "#cdd6f4");
    select(&row, Selection::Dark);
    assert_eq!(rgba(&state.chat_title), personal.css());
    assert_eq!(state.config.borrow().custom_colors, before.custom_colors);
    assert_eq!(
        state.config.borrow().chat_backgrounds,
        before.chat_backgrounds
    );
    assert_eq!(state.config.borrow().custom_icons, before.custom_icons);
    select(&row, Selection::Frappe);
    // A contradictory hand-edited mode must still reload this dark flavor.
    state.config.borrow_mut().theme = "light".into();
    theme::apply(&state.config.borrow());
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(state.config.borrow().theme_set_id, FRAPPE_ID);
    // Likewise, the light Latte flavor ignores a contradictory dark mode.
    select(&row, Selection::Latte);
    state.config.borrow_mut().theme = "dark".into();
    theme::apply(&state.config.borrow());
    assert!(!libadwaita::StyleManager::default().is_dark());
    assert_eq!(rgba(&state.chat_title), "#4c4f69");
    assert_eq!(state.config.borrow().theme_set_id, LATTE_ID);
    // A dark background preview from Latte shows the personal dark palette.
    let background_editor =
        super::super::backgrounds::build(&window, state.config.clone(), state.data_dir.clone());
    background_editor.present();
    named::<libadwaita::ComboRow>(&background_editor, "background-variant").set_selected(1);
    named::<gtk::Button>(&background_editor, "background-preview").emit_clicked();
    settle();
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(rgba(&state.chat_title), personal.css());
    background_editor.close();
    settle();
    assert!(!libadwaita::StyleManager::default().is_dark());
    assert_eq!(rgba(&state.chat_title), "#4c4f69");
    select(&row, Selection::Frappe);
    state.config.borrow_mut().theme = "dark".into();
    // Open through Settings to verify its selector synchronizes after Apply.
    named::<libadwaita::ActionRow>(&window, "colors-settings").emit_by_name::<()>("activated", &[]);
    settle();
    let editor = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.is_visible() && find(w, "colors-apply").is_some())
        .unwrap();
    named::<libadwaita::EntryRow>(&editor, "colors-field-text").set_text("#ffddaa");
    named::<gtk::Button>(&editor, "colors-preview").emit_clicked();
    std::fs::create_dir(state.data_dir.join(".settings.json.tmp")).unwrap();
    named::<gtk::Button>(&editor, "colors-apply").emit_clicked();
    settle();
    assert_eq!(state.config.borrow().theme_set_id, FRAPPE_ID);
    assert_eq!(rgba(&state.chat_title), "#c6d0f5");
    assert!(editor.is_visible());
    assert!(
        !named::<gtk::Label>(&editor, "colors-error")
            .label()
            .is_empty()
    );
    std::fs::remove_dir(state.data_dir.join(".settings.json.tmp")).unwrap();
    named::<gtk::Button>(&editor, "colors-apply").emit_clicked();
    settle();
    assert_eq!(
        state.config.borrow().theme_set_id,
        crate::theme::DEFAULT_THEME_ID
    );
    assert_eq!(row.selected(), Selection::Dark.index());
    assert_eq!(rgba(&state.chat_title), "#ffddaa");
    window.close();
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.close();
    let _ = std::fs::remove_dir_all(root);
}

/// Stock Adwaita controls under each preset, for visual review of accent and
/// focus colors. `LINE_GTK_CONTROLS_DIR` redirects output, e.g. for before/after.
#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_presets_stock_controls() {
    let (state, _root) = fixture("theme-preset-controls");
    let pictures = std::env::var_os("LINE_GTK_CONTROLS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(pictures);
    std::fs::create_dir_all(&pictures).unwrap();
    for (id, mode, name) in [
        (LATTE_ID, "light", "latte"),
        (MOCHA_ID, "dark", "mocha"),
        (FRAPPE_ID, "dark", "frappe"),
    ] {
        {
            let mut config = state.config.borrow_mut();
            config.theme_set_id = id.into();
            config.theme = mode.into();
        }
        theme::apply(&state.config.borrow());
        let window = gtk::Window::new();
        theme::scope(&window);
        window.set_default_size(360, 0);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 14);
        for side in ["top", "bottom", "start", "end"] {
            column.set_property(&format!("margin-{side}"), 18);
        }
        let row = |label: &str, widget: &gtk::Widget| {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let text = gtk::Label::new(Some(label));
            text.set_hexpand(true);
            text.set_xalign(0.0);
            line.append(&text);
            line.append(widget);
            column.append(&line);
        };
        let switch = gtk::Switch::new();
        switch.set_active(true);
        row("Switch on", switch.upcast_ref());
        let check = gtk::CheckButton::new();
        check.set_active(true);
        row("Check", check.upcast_ref());
        let toggle = gtk::ToggleButton::with_label("Toggled");
        toggle.set_active(true);
        row("Toggle button", toggle.upcast_ref());
        let suggested = gtk::Button::with_label("Primary");
        suggested.add_css_class("suggested-action");
        row("Suggested action", suggested.upcast_ref());
        let accent = gtk::Label::new(Some("Accent text"));
        accent.add_css_class("accent");
        row("Accent label", accent.upcast_ref());
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
        scale.set_value(0.6);
        scale.set_size_request(140, -1);
        row("Slider", scale.upcast_ref());
        let progress = gtk::ProgressBar::new();
        progress.set_fraction(0.6);
        progress.set_valign(gtk::Align::Center);
        progress.set_size_request(140, -1);
        row("Progress", progress.upcast_ref());
        let focused = gtk::Button::with_label("Focused");
        row("Keyboard focus", focused.upcast_ref());
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Focused entry"));
        column.append(&entry);
        window.set_child(Some(&column));
        window.present();
        window.set_focus_visible(true);
        settle();
        entry.grab_focus();
        settle();
        screenshot(
            &window,
            &pictures.join(format!("controls-{name}-entry.png")),
        );
        focused.grab_focus();
        settle();
        screenshot(&window, &pictures.join(format!("controls-{name}.png")));
        window.close();
    }
}
