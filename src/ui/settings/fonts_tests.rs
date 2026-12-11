use super::*;
use crate::config::AppConfig;
use crate::ui::history::integration_tests::{fixture_state, screenshot, settle};
use crate::ui::{AppState, theme};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

fn find<T: IsA<gtk::Widget> + glib::object::Cast>(
    widget: &impl IsA<gtk::Widget>,
    name: &str,
) -> Option<T> {
    let widget = widget.as_ref();
    if widget.widget_name() == name {
        return widget.clone().downcast::<T>().ok();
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
fn pictures() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/custom-fonts");
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn editor(
    state: &AppState,
    path: PathBuf,
    toasts: Rc<RefCell<Vec<String>>>,
) -> (libadwaita::PreferencesWindow, libadwaita::ComboRow) {
    let deps = SettingsDeps {
        read_pause_switch: state.read_pause_switch.clone(),
        sidecar: state.sidecar.clone(),
        data_dir: path,
        config: state.config.clone(),
        on_sticker_suggestions: Rc::new(|| {}),
        on_auto_login: Rc::new(|_| {}),
        on_logout: Rc::new(|| {}),
        on_lang: Rc::new(|| {}),
        on_animations: Rc::new(|_| {}),
        on_experimental_calls: Rc::new(|_| {}),
        on_hidden_chats: Rc::new(|_| {}),
        on_blocked_contacts: Rc::new(|_| {}),
        on_tray_settings: Rc::new(|| {}),
        on_autostart: Rc::new(|| {}),
        on_discord_rpc: Rc::new(|| {}),
        toast: Rc::new(move |text| toasts.borrow_mut().push(text.into())),
    };
    let language = libadwaita::ComboRow::new();
    let (group, _) = group(&deps, &language);
    let page = libadwaita::PreferencesPage::new();
    page.add(&group);
    let window = libadwaita::PreferencesWindow::builder()
        .title(i18n::t("features_font"))
        .default_width(420)
        .default_height(700)
        .transient_for(&state.window)
        .build();
    theme::scope(&window);
    window.add(&page);
    window.present();
    settle();
    (window, language)
}
fn font_size(widget: &impl IsA<gtk::Widget>) -> i32 {
    widget.pango_context().font_description().unwrap().size()
}

#[test]
#[ignore = "requires an isolated GTK display"]
fn fixture_typography_scope_hierarchy_and_fallback() {
    libadwaita::init().unwrap();
    theme::load_base();
    let errors = Rc::new(RefCell::new(Vec::new()));
    let captured = errors.clone();
    let css = gtk::CssProvider::new();
    css.connect_parsing_error(move |_, _, error| captured.borrow_mut().push(error.to_string()));
    for family in ["", "Noto Sans", "Unknown\"; }\nlabel { color: red; }"] {
        css.load_from_string(&typography::css(family, 1.4));
    }
    assert!(errors.borrow().is_empty(), "{:?}", errors.borrow());
    theme::apply_font("", 1.0);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let body = gtk::Label::new(Some(typography::SAMPLE));
    let heading = gtk::Label::builder()
        .label("Heading")
        .css_classes(["title-1"])
        .build();
    let caption = gtk::Label::builder()
        .label("Caption")
        .css_classes(["caption"])
        .build();
    let mono = gtk::Label::builder()
        .label("let message = 42;")
        .css_classes(["monospace"])
        .build();
    let entry = gtk::Entry::builder()
        .text("Tiếng Việt / ไทย / 日本語")
        .build();
    let text = gtk::TextView::new();
    text.buffer().set_text("A message draft 👋");
    for widget in [
        body.clone().upcast::<gtk::Widget>(),
        heading.clone().upcast(),
        caption.clone().upcast(),
        mono.clone().upcast(),
        entry.clone().upcast(),
        text.clone().upcast(),
    ] {
        content.append(&widget);
    }
    let menu_text = gtk::Label::new(Some("Menu: tiếng Việt / ไทย / 日本語"));
    let popover = gtk::Popover::new();
    popover.set_child(Some(&menu_text));
    let menu = gtk::MenuButton::builder()
        .label("Menu")
        .popover(&popover)
        .build();
    content.append(&menu);
    let window = gtk::Window::builder()
        .child(&content)
        .default_width(420)
        .build();
    theme::scope(&window);
    window.present();
    let external_text = gtk::Label::new(Some("Unscoped desktop control"));
    let external = gtk::Window::builder().child(&external_text).build();
    external.present();
    settle();
    let base = font_size(&body);
    let unscoped = font_size(&external_text);
    let mono_family = mono.pango_context().font_description().unwrap().family();
    assert!(font_size(&heading) > base);
    assert!(font_size(&caption) < base);
    for scale in [0.6, 1.4, 1.0, 1.4] {
        theme::apply_font("Noto Sans", scale);
        settle();
        let size = font_size(&body);
        assert!(
            (size as f64 / base as f64 - scale).abs() < 0.02,
            "base={base}, size={size}, scale={scale}"
        );
        assert!(font_size(&heading) > size);
        assert!(font_size(&caption) < size);
        assert_eq!(font_size(&entry), size);
        assert_eq!(font_size(&text), size);
        assert_eq!(font_size(&external_text), unscoped);
        assert_eq!(
            mono.pango_context().font_description().unwrap().family(),
            mono_family
        );
    }
    popover.popup();
    settle();
    assert_eq!(font_size(&menu_text), font_size(&body));
    let later_text = gtk::Label::new(Some("Later auxiliary window"));
    let later = gtk::Window::builder().child(&later_text).build();
    theme::scope(&later);
    later.present();
    settle();
    assert_eq!(font_size(&later_text), font_size(&body));
    theme::apply_font("Missing Font Family Fixture", 0.6);
    settle();
    assert!(body.layout().pixel_size().0 > 0);
    screenshot(&window, &pictures().join("hierarchy-60.png"));
    theme::apply_theme("dark");
    theme::apply_font("Noto Sans", 1.4);
    settle();
    let name = if libadwaita::StyleManager::default().is_high_contrast() {
        "hierarchy-high-contrast-140.png"
    } else {
        "hierarchy-dark-140.png"
    };
    screenshot(&window, &pictures().join(name));
    let desktop = gtk::Settings::default().unwrap();
    let saved = desktop.gtk_font_name();
    theme::apply_font("", 1.0);
    desktop.set_gtk_font_name(Some("Sans 12"));
    settle();
    let size12 = font_size(&body);
    desktop.set_gtk_font_name(Some("Sans 15"));
    settle();
    assert!((f64::from(font_size(&body)) / f64::from(size12) - 1.25).abs() < 0.02);
    // Presenting the auxiliary window dismissed the popover; GTK updates its
    // inherited context when it is mapped again.
    window.present();
    popover.popup();
    settle();
    assert!(menu_text.is_mapped());
    assert_eq!(font_size(&menu_text), font_size(&body));
    desktop.set_gtk_font_name(saved.as_deref());
    later.destroy();
    external.destroy();
    window.destroy();
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_typography_settings_narrow_localized_and_persistence() {
    let (state, _) = fixture_state("typography-settings");
    let toasts = Rc::new(RefCell::new(Vec::new()));
    for language in ["en", "vi", "th", "ja"] {
        state.config.borrow_mut().set_language(language);
        i18n::set_lang(&state.repo_root, language);
        state
            .config
            .borrow_mut()
            .set_font_selection(FontSelection::Installed, "Missing Font Family Fixture");
        for scale in [0.6, 1.4] {
            state
                .config
                .borrow_mut()
                .set_font_selection(FontSelection::Installed, "Missing Font Family Fixture");
            state.config.borrow_mut().font_scale = scale;
            theme::apply(&state.config.borrow());
            let (window, _) = editor(&state, state.data_dir.clone(), toasts.clone());
            let row = find::<libadwaita::ComboRow>(&window, "font-family").unwrap();
            let status = find::<gtk::Label>(&window, "font-status").unwrap();
            let sample = find::<gtk::Label>(&window, "font-sample").unwrap();
            assert!(status.text().contains("Missing Font Family Fixture"));
            assert_eq!(
                row.selected_item()
                    .unwrap()
                    .downcast::<gtk::StringObject>()
                    .unwrap()
                    .string(),
                "Missing Font Family Fixture"
            );
            assert!(row.enables_search());
            assert!(sample.width() <= window.width());
            assert!(window.width() <= 420, "{}", window.width());
            screenshot(
                &window,
                &pictures().join(format!(
                    "settings-{language}-{}.png",
                    (scale * 100.0) as u32
                )),
            );
            if language == "en" && scale == 1.4 {
                theme::apply_theme("dark");
                settle();
                screenshot(&window, &pictures().join("settings-en-dark-140.png"));
                theme::apply_theme("light");
            }
            row.set_selected(1);
            assert_eq!(
                AppConfig::load(&state.data_dir).font_selection(),
                FontSelection::System
            );
            assert_eq!(AppConfig::load(&state.data_dir).font_scale, scale);
            row.set_selected(0);
            assert_eq!(
                AppConfig::load(&state.data_dir).font_selection(),
                FontSelection::Automatic
            );
            row.set_selected(2);
            let saved = AppConfig::load(&state.data_dir);
            assert_eq!(saved.font_selection(), FontSelection::Installed);
            assert_eq!(
                saved.font_family,
                row.selected_item()
                    .unwrap()
                    .downcast::<gtk::StringObject>()
                    .unwrap()
                    .string()
            );
            let slider = find::<gtk::Scale>(&window, "text-scale").unwrap();
            slider.set_value(if scale == 0.6 { 140.0 } else { 60.0 });
            assert_eq!(
                AppConfig::load(&state.data_dir).font_scale,
                slider.value() / 100.0
            );
            let weak = row.downgrade();
            drop(row);
            window.destroy();
            drop(window);
            settle();
            assert!(weak.upgrade().is_none(), "font chooser reference cycle");
        }
    }
    i18n::set_lang(&state.repo_root, "en");
    state
        .config
        .borrow_mut()
        .set_font_selection(FontSelection::Installed, "Noto Sans");
    state.config.borrow_mut().font_scale = 1.0;
    let blocked = state.data_dir.join("blocked-font-settings");
    std::fs::write(&blocked, "not a directory").unwrap();
    let (window, _) = editor(&state, blocked, toasts.clone());
    let row = find::<libadwaita::ComboRow>(&window, "font-family").unwrap();
    let selected = row.selected();
    row.set_selected(1);
    assert_eq!(row.selected(), selected);
    assert_eq!(
        state.config.borrow().font_selection(),
        FontSelection::Installed
    );
    let slider = find::<gtk::Scale>(&window, "text-scale").unwrap();
    slider.set_value(140.0);
    assert_eq!(slider.value(), 100.0);
    assert_eq!(state.config.borrow().font_scale, 1.0);
    assert_eq!(
        toasts.borrow().as_slice(),
        [i18n::t("font_save_failed"), i18n::t("font_save_failed")]
    );
    window.destroy();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}
