//! End-to-end color transactions against real GTK widgets and the conversation.
use super::history::integration_tests::{fixture_state, message_json, screenshot, settle};
use super::*;
use crate::i18n;
use crate::theme::{Color, CustomColors};
use std::path::Path;

fn find(
    widget: &impl IsA<gtk::Widget>,
    matches: &impl Fn(&gtk::Widget) -> bool,
) -> Option<gtk::Widget> {
    let widget = widget.as_ref();
    if matches(widget) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find(&current, matches) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
fn named<T: IsA<gtk::Widget> + glib::object::Cast>(window: &gtk::Window, name: &str) -> T {
    find(window, &|widget| widget.widget_name() == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .downcast::<T>()
        .unwrap_or_else(|_| panic!("wrong type for {name}"))
}
fn field(window: &gtk::Window, role: &str, value: &str) {
    named::<libadwaita::EntryRow>(window, &format!("colors-field-{role}")).set_text(value);
}
fn click(window: &gtk::Window, action: &str) {
    named::<gtk::Button>(window, &format!("colors-{action}")).emit_clicked();
    settle();
}
fn editor(state: &AppState, path: &Path) -> gtk::Window {
    let window = settings::appearance::build(&state.window, state.config.clone(), path.into());
    window.present();
    settle();
    window
}
fn color(widget: &impl IsA<gtk::Widget>) -> String {
    let rgba = widget.color();
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgba.red() * 255.0).round() as u8,
        (rgba.green() * 255.0).round() as u8,
        (rgba.blue() * 255.0).round() as u8
    )
}
fn screenshots() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/custom-colors");
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn fill(window: &gtk::Window, dark: bool) {
    let values = if dark {
        [
            ("text", "#eef3ff"),
            ("secondary", "#bac8df"),
            ("window", "#182335"),
            ("sidebar", "#111b2c"),
            ("header", "#1b2c45"),
            ("conversation", "#152036"),
            ("incoming", "#263c58"),
            ("on_incoming", "#ffffff"),
            ("outgoing", "#386248"),
            ("on_outgoing", "#ffffff"),
            ("accent", "#8dd9ae"),
            ("on_accent", "#102a1b"),
            ("selection", "#345982"),
            ("on_selection", "#ffffff"),
            ("focus", "#a8cfff"),
            ("link", "#a8cfff"),
        ]
    } else {
        [
            ("text", "#123456"),
            ("secondary", "#425d75"),
            ("window", "#f4f8fc"),
            ("sidebar", "#e4eef8"),
            ("header", "#eaf2fa"),
            ("conversation", "#edf5fb"),
            ("incoming", "#ffffff"),
            ("on_incoming", "#173653"),
            ("outgoing", "#cce9d7"),
            ("on_outgoing", "#173e29"),
            ("accent", "#26724b"),
            ("on_accent", "#ffffff"),
            ("selection", "#245b8a"),
            ("on_selection", "#ffffff"),
            ("focus", "#235f9a"),
            ("link", "#235f9a"),
        ]
    };
    for (role, value) in values {
        field(window, role, value);
    }
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_colors_editor_transactions_and_live_windows() {
    let (state, _root) = fixture_state("custom-colors");
    state.config.borrow_mut().language = "en".into();
    state.config.borrow_mut().theme = "light".into();
    state.config.borrow_mut().animations = false;
    apply_ui_language(&state);
    theme::apply(&state.config.borrow());
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    let chat: ChatInfo = serde_json::from_value(serde_json::json!({
        "mid": "c-fixture", "name": "Mina", "kind": "group", "preview": "Custom colors preview",
    }))
    .unwrap();
    apply_chats(&state, vec![chat], false);
    state.chat_title.set_label("Mina");
    state
        .sender_names
        .borrow_mut()
        .insert("u-friend".into(), "Mina".into());
    let messages = (1..=18)
        .map(|id| {
            let mut value = message_json(id);
            value["mine"] = serde_json::json!(id % 3 == 0);
            value["text"] = serde_json::json!(if id % 3 == 0 {
                "Sounds good! こんにちは 👋".to_string()
            } else {
                format!("Message {id}: See you at the station. https://example.com")
            });
            serde_json::from_value(value).unwrap()
        })
        .collect();
    apply_messages(&state, messages);
    state
        .composer
        .buffer()
        .set_text("Draft stays here — tiếng Việt / 日本語 / ไทย");
    state.window.present();
    settle();
    *state.stick_bottom.borrow_mut() = false;
    let adjustment = state.message_scroll.vadjustment();
    adjustment.set_value((adjustment.upper() - adjustment.page_size()) / 2.0);
    settle();
    let scroll_before = adjustment.value();
    let rows_before = state.message_rows.borrow().clone();

    let auxiliary = gtk::Window::builder().transient_for(&state.window).build();
    theme::scope(&auxiliary);
    let probe = gtk::Label::new(Some("Already open auxiliary window"));
    auxiliary.set_child(Some(&probe));
    auxiliary.present();
    settle();
    let builtin = color(&probe);
    let pictures = screenshots();
    let window = editor(&state, &state.data_dir);
    fill(&window, false);
    assert_eq!(
        color(&probe),
        builtin,
        "editing must not apply until Preview"
    );
    let saved = state.config.borrow().custom_colors.clone();
    click(&window, "preview");
    assert_eq!(color(&probe), "#123456");
    assert_eq!(
        saved,
        state.config.borrow().custom_colors,
        "Preview must not persist"
    );
    assert!(state.config.borrow().theme == "light");
    assert!((adjustment.value() - scroll_before).abs() < 2.0);
    for (id, row) in &rows_before {
        assert_eq!(
            state.message_rows.borrow().get(id),
            Some(row),
            "row was rebuilt"
        );
    }
    assert_eq!(
        state.composer.buffer().text(
            &state.composer.buffer().start_iter(),
            &state.composer.buffer().end_iter(),
            false
        ),
        "Draft stays here — tiếng Việt / 日本語 / ไทย"
    );
    screenshot(&window, &pictures.join("editor-light.png"));
    screenshot(&state.window, &pictures.join("conversation-light.png"));
    // Newly opened windows inherit the same provider, without a rebuild.
    let later = gtk::Window::new();
    theme::scope(&later);
    let later_probe = gtk::Label::new(Some("New auxiliary window"));
    later.set_child(Some(&later_probe));
    later.present();
    settle();
    assert_eq!(color(&later_probe), "#123456");
    later.destroy();

    named::<libadwaita::ComboRow>(&window, "colors-variant").set_selected(1);
    assert_eq!(
        named::<gtk::Label>(&window, "colors-contrast").text(),
        i18n::t("colors_inactive_contrast")
    );
    fill(&window, true);
    click(&window, "preview");
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(color(&probe), "#eef3ff");
    assert_eq!(state.config.borrow().theme, "light");
    screenshot(&window, &pictures.join("editor-dark.png"));
    screenshot(&state.window, &pictures.join("conversation-dark.png"));

    // Invalid text disables both actions and exposes an error next to them.
    field(&window, "text", "#not-a-color");
    assert!(!named::<gtk::Button>(&window, "colors-preview").is_sensitive());
    assert!(!named::<gtk::Button>(&window, "colors-apply").is_sensitive());
    assert!(
        !named::<gtk::Label>(&window, "colors-error")
            .text()
            .is_empty()
    );
    window.set_default_size(420, 780);
    settle();
    assert!(
        window.width() <= 420,
        "editor overflowed narrow width: {}",
        window.width()
    );
    screenshot(&window, &pictures.join("editor-invalid-420.png"));
    field(&window, "text", "#ffffff");
    named::<gtk::Button>(&window, "colors-reset-text").emit_clicked();
    assert!(
        named::<libadwaita::EntryRow>(&window, "colors-field-text")
            .text()
            .is_empty()
    );
    assert_eq!(
        named::<gtk::ColorDialogButton>(&window, "colors-swatch-text").rgba(),
        gtk::gdk::RGBA::parse("#ffffff").unwrap_or(gtk::gdk::RGBA::WHITE)
    );
    field(&window, "text", "#eef3ff");
    field(&window, "on_incoming", "#263c58");
    assert!(
        named::<gtk::Label>(&window, "colors-contrast")
            .text()
            .contains("Low contrast")
    );
    let scroll = find(&window, &|w| w.is::<gtk::ScrolledWindow>())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let scroller = scroll.vadjustment();
    scroller.set_value(scroller.upper() - scroller.page_size());
    settle();
    screenshot(&window, &pictures.join("editor-contrast-420.png"));
    field(&window, "on_incoming", "#ffffff");
    // Save only the palettes; unrelated settings changed while open survive.
    state.config.borrow_mut().font_family = "Noto Sans".into();
    state.config.borrow_mut().font_scale = 1.15;
    state.config.borrow_mut().theme = "system".into();
    click(&window, "apply");
    assert!(!window.is_visible());
    assert_eq!(
        libadwaita::StyleManager::default().color_scheme(),
        libadwaita::ColorScheme::Default
    );
    let reloaded = AppConfig::load(&state.data_dir);
    assert_eq!(reloaded.custom_colors, state.config.borrow().custom_colors);
    assert_eq!(reloaded.theme, "system");
    assert_eq!(reloaded.font_family, "Noto Sans");
    assert_eq!(reloaded.font_scale, 1.15);
    theme::apply(&reloaded);
    theme::apply_theme("light");
    settle();
    assert_eq!(color(&probe), "#123456", "reloaded palette must apply");

    let old = editor(&state, &state.data_dir);
    click(&old, "reset");
    click(&old, "preview");
    assert_eq!(color(&probe), builtin);
    click(&old, "cancel");
    theme::apply_theme("light");
    settle();
    assert_eq!(color(&probe), "#123456");
    let current = editor(&state, &state.data_dir);
    field(&current, "text", "#654321");
    click(&current, "preview");
    old.destroy();
    settle();
    assert_eq!(
        color(&probe),
        "#654321",
        "old editor finalization must not undo a newer preview"
    );
    current.destroy();
    theme::apply_theme("light");
    settle();
    assert_eq!(
        color(&probe),
        "#123456",
        "destroy must restore saved colors"
    );

    let blocked = state.data_dir.join("not-a-directory");
    std::fs::write(&blocked, "force save failure").unwrap();
    let failure = editor(&state, &blocked);
    field(&failure, "text", "#654321");
    click(&failure, "preview");
    click(&failure, "apply");
    assert!(failure.is_visible());
    assert_eq!(
        named::<gtk::Label>(&failure, "colors-error").text(),
        i18n::t("colors_save_failed")
    );
    assert_eq!(state.config.borrow().custom_colors, reloaded.custom_colors);
    theme::apply_theme("light");
    settle();
    assert_eq!(color(&probe), "#123456");
    screenshot(&failure, &pictures.join("editor-save-failure.png"));
    // Closing restores the latest saved mode and colors, rather than an opening snapshot.
    state.config.borrow_mut().theme = "dark".into();
    state.config.borrow_mut().custom_colors.dark.text = Some(Color::parse("#eeddcc").unwrap());
    failure.close();
    settle();
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(color(&probe), "#eeddcc");
    auxiliary.destroy();
    state.window.destroy();
}

#[test]
#[ignore = "requires ADW_DEBUG_HIGH_CONTRAST=1 and an isolated GTK display"]
fn fixture_custom_colors_high_contrast_suspends_palette() {
    let (state, _) = fixture_state("custom-colors-high-contrast");
    assert!(libadwaita::StyleManager::default().is_high_contrast());
    state.config.borrow_mut().language = "en".into();
    apply_ui_language(&state);
    let colors: CustomColors = serde_json::from_value(serde_json::json!({
        "light": {"text": "#123456"}, "dark": {"text": "#123456"},
    }))
    .unwrap();
    let probe = gtk::Label::new(Some("Accessible system palette"));
    let auxiliary = gtk::Window::new();
    theme::scope(&auxiliary);
    auxiliary.set_child(Some(&probe));
    auxiliary.present();
    settle();
    let builtin = color(&probe);
    theme::apply_colors(&colors);
    settle();
    assert_eq!(color(&probe), builtin);
    let window = editor(&state, &state.data_dir);
    fill(&window, false);
    click(&window, "preview");
    assert_eq!(color(&probe), builtin);
    assert_eq!(
        named::<gtk::Label>(&window, "colors-contrast").text(),
        i18n::t("colors_high_contrast")
    );
    screenshot(&window, &screenshots().join("editor-high-contrast.png"));
    window.close();
    auxiliary.destroy();
    state.window.destroy();
}
