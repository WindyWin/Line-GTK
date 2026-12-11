use super::*;
use crate::ui::history::integration_tests::{fixture_state, message_json, screenshot, settle};
use crate::ui::*;
use std::path::Path;
use std::time::{Duration, Instant};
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
fn named<T: IsA<gtk::Widget> + glib::object::Cast>(window: &gtk::Window, name: &str) -> T {
    find(window, name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .downcast::<T>()
        .ok()
        .unwrap()
}
fn click(window: &gtk::Window, name: &str) {
    named::<gtk::Button>(window, &format!("icons-{name}")).emit_clicked();
    settle();
}
fn wait_until(check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() && Instant::now() < deadline {
        settle();
    }
    assert!(check(), "icon worker timed out");
}
fn custom(button: &gtk::Button) -> bool {
    button
        .child()
        .and_downcast::<gtk::Image>()
        .is_some_and(|image| image.storage_type() == gtk::ImageType::Paintable)
}
fn artwork(root: &Path) -> PathBuf {
    let path = root.join("source.png");
    // Colored asymmetric artwork exposes full-color/symbolic and aspect-ratio differences.
    image::RgbaImage::from_fn(48, 32, |x, y| {
        let offset = (y as i32 - 16).abs();
        if (5..=43).contains(&x) && offset <= ((43 - x) * 14 / 38) as i32 && !(x < 30 && offset < 3)
        {
            image::Rgba([230, 60, 100, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    })
    .save(&path)
    .unwrap();
    path
}
fn pictures() -> PathBuf {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/custom-icons");
    if libadwaita::StyleManager::default().is_high_contrast() {
        path = path.join("high-contrast");
    }
    std::fs::create_dir_all(&path).unwrap();
    path
}
fn fixture(tag: &str) -> (AppState, PathBuf) {
    let (state, root) = fixture_state(tag);
    state.config.borrow_mut().theme = "light".into();
    state.config.borrow_mut().language = "en".into();
    state.config.borrow_mut().animations = false;
    apply_ui_language(&state);
    theme::apply(&state.config.borrow());
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    let chat:ChatInfo=serde_json::from_value(serde_json::json!({"mid":"c-fixture","name":"Interface icons · 日本語 / ไทย / Tiếng Việt","kind":"group"})).unwrap();
    apply_chats(&state, vec![chat], false);
    state.chat_title.set_label("Mina · Live icons");
    apply_messages(
        &state,
        (1..=30)
            .map(|id| {
                let mut value = message_json(id);
                value["text"] =
                    serde_json::json!(format!("Message {id}: こんにちは / สวัสดี / Xin chào 👋"));
                serde_json::from_value(value).unwrap()
            })
            .collect(),
    );
    state
        .composer
        .buffer()
        .set_text("Draft: こんにちは / Xin chào 👋");
    state.window.present();
    settle();
    (state, root)
}
#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_icons_transactions_live_widgets_and_rollback() {
    let (state, root) = fixture("custom-icons-transactions");
    let source = artwork(&root);
    let pictures = pictures();
    let buffer = state.composer.buffer();
    let draft_text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let rows = state.message_rows.borrow().clone();
    let label = state.attach_btn.tooltip_text();
    let sensitive = state.poll_create_btn.is_sensitive();
    let (window, draft, controls) =
        build_editor(&state.window, state.config.clone(), state.data_dir.clone());
    window.present();
    settle();
    named::<libadwaita::ComboRow>(&window, "icons-key").set_selected(1);
    named::<libadwaita::ComboRow>(&window, "icons-rendering").set_selected(1);
    begin_import(&draft, &controls, state.data_dir.clone(), source.clone());
    assert!(!named::<gtk::Button>(&window, "icons-apply").is_sensitive());
    wait_until(|| !draft.busy.get());
    assert_eq!(
        draft.icons.borrow().0[&Key::Attachment].rendering,
        Rendering::FullColor
    );
    let saved = state.config.borrow().custom_icons.clone();
    click(&window, "preview");
    wait_until(|| custom(&state.attach_btn));
    assert_eq!(state.config.borrow().custom_icons, saved);
    assert_eq!(state.attach_btn.tooltip_text(), label);
    assert_eq!(state.poll_create_btn.is_sensitive(), sensitive);
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false),
        draft_text
    );
    assert_eq!(*state.message_rows.borrow(), rows);
    screenshot(
        &state.window,
        &pictures.join("conversation-light-preview.png"),
    );
    // A different editor can update its component without this editor undoing it.
    let colors = serde_json::from_value(serde_json::json!({"light":{"accent":"#267f65"}})).unwrap();
    state
        .config
        .borrow_mut()
        .set_custom_colors(&state.data_dir, colors)
        .unwrap();
    state
        .config
        .borrow_mut()
        .set_text_scale(&state.data_dir, 1.15)
        .unwrap();
    click(&window, "cancel");
    wait_until(|| !custom(&state.attach_btn));
    assert_eq!(
        state.attach_btn.icon_name().as_deref(),
        Some(Key::Attachment.fallback())
    );
    assert_eq!(state.config.borrow().font_scale, 1.15);
    assert!(state.config.borrow().custom_colors.light.accent.is_some());
    // Apply owns an immutable copy, survives source deletion and a settings reload.
    let (window, draft, controls) =
        build_editor(&state.window, state.config.clone(), state.data_dir.clone());
    window.present();
    settle();
    named::<libadwaita::ComboRow>(&window, "icons-key").set_selected(1);
    begin_import(&draft, &controls, state.data_dir.clone(), source.clone());
    wait_until(|| !draft.busy.get());
    std::fs::remove_file(&source).unwrap();
    click(&window, "apply");
    wait_until(|| custom(&state.attach_btn));
    let loaded = AppConfig::load(&state.data_dir);
    assert_eq!(loaded.custom_icons, state.config.borrow().custom_icons);
    assert_eq!(loaded.font_scale, 1.15);
    assert!(loaded.custom_colors.light.accent.is_some());
    // A newly created control uses the same current registry.
    let later = gtk::Button::from_icon_name(Key::Attachment.fallback());
    theme_icons::button(&later, Key::Attachment);
    assert!(custom(&later));
    let (window, draft, _) =
        build_editor(&state.window, state.config.clone(), state.data_dir.clone());
    window.present();
    settle();
    click(&window, "reset");
    click(&window, "preview");
    assert!(!custom(&state.attach_btn));
    assert!(!custom(&later));
    // Failed atomic saves restore rendering and keep the edit available for retry.
    std::fs::create_dir(state.data_dir.join(".settings.json.tmp")).unwrap();
    click(&window, "apply");
    wait_until(|| custom(&state.attach_btn));
    assert!(window.is_visible());
    assert_eq!(*draft.icons.borrow(), Icons::default());
    assert!(
        !named::<gtk::Label>(&window, "icons-error")
            .label()
            .is_empty()
    );
    assert_eq!(state.config.borrow().custom_icons, loaded.custom_icons);
    std::fs::remove_dir(state.data_dir.join(".settings.json.tmp")).unwrap();
    click(&window, "apply");
    wait_until(|| !custom(&state.attach_btn));
    assert_eq!(
        AppConfig::load(&state.data_dir).custom_icons,
        Icons::default()
    );
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false),
        draft_text
    );
    assert_eq!(*state.message_rows.borrow(), rows);
    screenshot(&state.window, &pictures.join("conversation-reset.png"));
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.close();
    let _ = std::fs::remove_dir_all(root);
}
#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_icons_states_missing_assets_and_narrow_languages() {
    let (state, root) = fixture("custom-icons-states");
    let source = artwork(&root);
    let asset = crate::theme::icons::import(&state.data_dir, &source).unwrap();
    let pictures = pictures();
    let mut icons = Icons::default();
    for key in Key::ALL {
        icons.0.insert(
            *key,
            Entry {
                asset: asset.clone(),
                rendering: if matches!(key, Key::Attachment | Key::Settings | Key::Pause) {
                    Rendering::FullColor
                } else {
                    Rendering::Symbolic
                },
            },
        );
    }
    // Stateful actions use different silhouettes so stale state is visible too.
    for (key, geometry) in [
        (Key::Play, "<path d='M4 2L14 8L4 14Z'/>"),
        (
            Key::Pause,
            "<rect x='3' y='2' width='4' height='12'/><rect x='9' y='2' width='4' height='12'/>",
        ),
        (
            Key::Stop,
            "<rect x='3' y='3' width='10' height='10' rx='1'/>",
        ),
        (
            Key::Mute,
            "<path d='M2 6H5L9 2V14L5 10H2Z'/><path d='M12 4Q16 8 12 12' fill='none' stroke='#e63c64' stroke-width='2'/>",
        ),
        (
            Key::Unmute,
            "<path d='M2 6H5L9 2V14L5 10H2Z'/><path d='M11 5L15 11M15 5L11 11' fill='none' stroke='#e63c64' stroke-width='2'/>",
        ),
    ] {
        let path = root.join(format!("{}.svg", key.name()));
        std::fs::write(&path,format!("<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16' fill='#e63c64'>{geometry}</svg>")).unwrap();
        icons.0.get_mut(&key).unwrap().asset =
            crate::theme::icons::import(&state.data_dir, &path).unwrap();
    }
    // Keep a missing entry isolated, while valid partial entries still apply.
    icons.0.insert(
        Key::Settings,
        Entry {
            asset: "icon-missing.png".into(),
            rendering: Rendering::FullColor,
        },
    );
    theme_icons::apply(&icons);
    wait_until(|| custom(&state.attach_btn));
    assert!(!custom(&state.settings_btn));
    chats::update_mute_btn(&state, true);
    let unmute = state
        .mute_btn
        .child()
        .and_downcast::<gtk::Image>()
        .unwrap()
        .paintable()
        .unwrap();
    assert_eq!(
        state.mute_btn.tooltip_text().as_deref(),
        Some(i18n::t("unmute_chat").as_str())
    );
    chats::update_mute_btn(&state, false);
    let mute = state
        .mute_btn
        .child()
        .and_downcast::<gtk::Image>()
        .unwrap()
        .paintable()
        .unwrap();
    assert_ne!(mute, unmute);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_top(16);
    row.set_margin_bottom(16);
    row.set_halign(gtk::Align::Center);
    let selected = gtk::ToggleButton::builder()
        .icon_name(Key::Attachment.fallback())
        .active(true)
        .tooltip_text("Selected attachment")
        .build();
    theme_icons::button(selected.upcast_ref(), Key::Attachment);
    let disabled = gtk::Button::builder()
        .icon_name(Key::Poll.fallback())
        .sensitive(false)
        .tooltip_text("Unavailable poll")
        .build();
    theme_icons::button(&disabled, Key::Poll);
    let play = gtk::Button::from_icon_name(Key::Play.fallback());
    theme_icons::button(&play, Key::Play);
    let old_play = play
        .child()
        .and_downcast::<gtk::Image>()
        .unwrap()
        .paintable()
        .unwrap();
    theme_icons::button(&play, Key::Stop);
    assert_ne!(
        old_play,
        play.child()
            .and_downcast::<gtk::Image>()
            .unwrap()
            .paintable()
            .unwrap()
    );
    let gallery = gtk::Window::builder()
        .title("Icon states")
        .default_width(420)
        .child(&row)
        .build();
    theme::scope(&gallery);
    row.append(&selected);
    row.append(&disabled);
    row.append(&play);
    gallery.present();
    settle();
    assert!(selected.is_active());
    assert!(!disabled.is_sensitive());
    screenshot(&gallery, &pictures.join("selected-disabled-stop.png"));
    for mode in ["light", "dark"] {
        theme::apply_theme(mode);
        settle();
        screenshot(
            &state.window,
            &pictures.join(format!("conversation-{mode}-custom.png")),
        );
    }
    theme::apply_theme("light");
    theme_icons::apply(&Icons::default());
    assert!(!custom(&state.attach_btn));
    assert!(selected.is_active());
    assert!(!disabled.is_sensitive());
    assert_eq!(play.icon_name().as_deref(), Some(Key::Stop.fallback()));
    // Pending stale loads may never overwrite a later Reset.
    theme_icons::apply(&icons);
    theme_icons::apply(&Icons::default());
    settle();
    assert!(!custom(&state.attach_btn));
    // All four translations fit the narrow editor; action buttons keep full labels.
    for language in ["en", "vi", "th", "ja"] {
        state.config.borrow_mut().language = language.into();
        apply_ui_language(&state);
        let (window, draft, controls) =
            build_editor(&state.window, state.config.clone(), state.data_dir.clone());
        window.set_default_size(420, 680);
        window.present();
        settle();
        assert!(window.width() <= 420, "{}: {}", language, window.width());
        named::<libadwaita::ComboRow>(&window, "icons-key").set_selected(1);
        begin_import(&draft, &controls, state.data_dir.clone(), source.clone());
        wait_until(|| !draft.busy.get());
        click(&window, "preview");
        wait_until(|| custom(&state.attach_btn));
        for name in ["preview", "apply", "cancel", "reset"] {
            let button = named::<gtk::Button>(&window, &format!("icons-{name}"));
            let label = button.child().and_downcast::<gtk::Label>().unwrap();
            assert!(!label.layout().is_ellipsized(), "{language}: {name}");
            assert!(
                label.width() >= label.layout().pixel_size().0,
                "{language}: {name} label clipped"
            );
        }
        screenshot(
            &window,
            &pictures.join(format!("settings-{language}-420.png")),
        );
        click(&window, "cancel");
        wait_until(|| !custom(&state.attach_btn));
    }
    // Corrupt a managed asset: fresh resolution falls back individually without cached artwork.
    std::fs::write(
        crate::theme::icons::asset_path(&state.data_dir, &asset).unwrap(),
        b"broken",
    )
    .unwrap();
    theme_icons::apply(&icons);
    settle();
    assert!(!custom(&state.attach_btn));
    gallery.close();
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.close();
    let _ = std::fs::remove_dir_all(root);
}
