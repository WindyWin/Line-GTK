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
    named::<gtk::Button>(window, &format!("background-{name}")).emit_clicked();
    settle();
}
fn wait_until(check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() && Instant::now() < deadline {
        settle();
    }
    assert!(check(), "async wallpaper job timed out");
}
fn pictures() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/custom-backgrounds");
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
    let chat: ChatInfo = serde_json::from_value(serde_json::json!({"mid":"c-fixture","name":"Photo background · 日本語 / ไทย / Tiếng Việt","kind":"group"})).unwrap();
    apply_chats(&state, vec![chat], false);
    state.chat_title.set_label("Mina · Background preview");
    state
        .sender_names
        .borrow_mut()
        .insert("u-friend".into(), "Mina".into());
    apply_messages(
        &state,
        (1..=100)
            .map(|id| {
                let mut value = message_json(id);
                value["mine"] = serde_json::json!(id % 3 == 0);
                value["text"] =
                    serde_json::json!(format!("Message {id}: こんにちは / สวัสดี / Xin chào 👋"));
                serde_json::from_value(value).unwrap()
            })
            .collect(),
    );
    state.composer.buffer().set_text("Draft stays here");
    state.window.present();
    settle();
    *state.stick_bottom.borrow_mut() = false;
    (state, root)
}
#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_backgrounds_transactions_viewport_and_assets() {
    let (state, root) = fixture("backgrounds");
    let pictures = pictures();
    // A high-frequency bright/dark photo-like fixture exposes unprotected metadata.
    let source = root.join("source.png");
    image::RgbImage::from_fn(420, 280, |x, y| {
        let stripe = (x / 42 + y / 28) % 2;
        image::Rgb(if stripe == 0 {
            [245, (x % 180) as u8, 95]
        } else {
            [18, 95, (y % 240) as u8]
        })
    })
    .save(&source)
    .unwrap();
    let (window, draft, controls) =
        build_editor(&state.window, state.config.clone(), state.data_dir.clone());
    window.present();
    settle();
    named::<libadwaita::ComboRow>(&window, "background-kind").set_selected(2);
    begin_import(&draft, &controls, state.data_dir.clone(), source.clone());
    assert!(!named::<gtk::Button>(&window, "background-apply").is_sensitive());
    wait_until(|| !draft.busy.get());
    std::fs::remove_file(&source).unwrap();
    let saved = state.config.borrow().chat_backgrounds.clone();
    let adj = state.message_scroll.vadjustment();
    adj.set_value((adj.upper() - adj.page_size()) / 2.0);
    settle();
    let value = adj.value();
    let upper = adj.upper();
    let rows = state.message_rows.borrow().clone();
    named::<libadwaita::SpinRow>(&window, "background-dim").set_value(20.0);
    click(&window, "preview");
    wait_until(theme::backgrounds::loaded);
    assert_eq!(state.config.borrow().chat_backgrounds, saved);
    assert!((adj.value() - value).abs() < 2.0);
    assert!((adj.upper() - upper).abs() < 2.0);
    let layer = find(&state.window, "chat-wallpaper").unwrap();
    assert!(!layer.can_target());
    assert!(!layer.is_focusable());
    let viewport = find(&state.window, "chat-wallpaper-viewport")
        .unwrap()
        .downcast::<gtk::Overlay>()
        .unwrap();
    assert!(viewport.is_measure_overlay(&state.msg_stack));
    assert!(viewport.is_clip_overlay(&state.msg_stack));
    assert!(layer.height() <= state.message_scroll.height() + 1);
    for (id, row) in &rows {
        assert_eq!(state.message_rows.borrow().get(id), Some(row));
    }
    screenshot(&window, &pictures.join("editor-light.png"));
    screenshot(
        &state.window,
        &pictures.join("conversation-cover-light.png"),
    );
    for (index, name) in [(1, "contain"), (2, "tile")] {
        named::<libadwaita::ComboRow>(&window, "background-fit").set_selected(index);
        click(&window, "preview");
        assert!((adj.value() - value).abs() < 2.0);
        assert_eq!(adj.upper(), upper);
        screenshot(
            &state.window,
            &pictures.join(format!("conversation-{name}-light.png")),
        );
    }
    named::<libadwaita::ComboRow>(&window, "background-variant").set_selected(1);
    named::<libadwaita::ComboRow>(&window, "background-kind").set_selected(1);
    named::<libadwaita::EntryRow>(&window, "background-color").set_text("#163047");
    click(&window, "preview");
    assert!(libadwaita::StyleManager::default().is_dark());
    screenshot(&window, &pictures.join("editor-dark.png"));
    screenshot(&state.window, &pictures.join("conversation-solid-dark.png"));
    named::<libadwaita::EntryRow>(&window, "background-color").set_text("bad");
    assert!(!named::<gtk::Button>(&window, "background-apply").is_sensitive());
    named::<libadwaita::EntryRow>(&window, "background-color").set_text("#163047");
    state.config.borrow_mut().font_scale = 1.15;
    click(&window, "apply");
    assert!(!window.is_visible());
    let reloaded = AppConfig::load(&state.data_dir);
    assert_eq!(reloaded.chat_backgrounds, *draft.backgrounds.borrow());
    assert_eq!(reloaded.font_scale, 1.15);
    assert_eq!(reloaded.theme, "light");
    wait_until(theme::backgrounds::loaded);
    // Missing and damaged assets recover independently without touching saved values.
    let asset = match &reloaded.chat_backgrounds.light {
        Background::Image { asset, .. } => asset.clone(),
        _ => panic!(),
    };
    let asset_path = crate::theme::backgrounds::asset_path(&state.data_dir, &asset).unwrap();
    let bytes = std::fs::read(&asset_path).unwrap();
    theme::backgrounds::apply(&Backgrounds::default());
    std::fs::remove_file(&asset_path).unwrap();
    theme::backgrounds::apply(&reloaded.chat_backgrounds);
    settle();
    assert!(!theme::backgrounds::loaded());
    assert!(!viewport.has_css_class("line-wallpaper-active"));
    theme::backgrounds::apply(&Backgrounds::default());
    std::fs::write(&asset_path, b"corrupt").unwrap();
    theme::backgrounds::apply(&reloaded.chat_backgrounds);
    settle();
    assert!(!theme::backgrounds::loaded());
    std::fs::write(&asset_path, bytes).unwrap();
    theme::backgrounds::apply(&Backgrounds::default());
    theme::backgrounds::apply(&reloaded.chat_backgrounds);
    wait_until(theme::backgrounds::loaded);
    // Cancel a preview, then finalize that old window after a newer preview.
    let old = build(&state.window, state.config.clone(), state.data_dir.clone());
    old.present();
    settle();
    click(&old, "reset");
    click(&old, "preview");
    click(&old, "cancel");
    wait_until(theme::backgrounds::loaded);
    let current = build(&state.window, state.config.clone(), state.data_dir.clone());
    current.present();
    settle();
    click(&current, "reset");
    click(&current, "preview");
    old.destroy();
    settle();
    assert_eq!(theme::backgrounds::active(), Background::Default);
    current.destroy();
    wait_until(theme::backgrounds::loaded);
    // Pending import completion must not resurrect a reset or canceled draft.
    let (pending, pending_draft, pending_controls) =
        build_editor(&state.window, state.config.clone(), state.data_dir.clone());
    pending.present();
    settle();
    named::<libadwaita::ComboRow>(&pending, "background-kind").set_selected(2);
    begin_import(
        &pending_draft,
        &pending_controls,
        state.data_dir.clone(),
        asset_path.clone(),
    );
    click(&pending, "reset");
    settle();
    assert_eq!(*pending_draft.backgrounds.borrow(), Backgrounds::default());
    pending.close();
    // Atomic save rollback leaves the draft open and restores saved appearance.
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"file").unwrap();
    let failed = build(&state.window, state.config.clone(), blocked);
    failed.present();
    settle();
    click(&failed, "reset");
    click(&failed, "preview");
    click(&failed, "apply");
    assert!(failed.is_visible());
    assert_eq!(
        named::<gtk::Label>(&failed, "background-error").text(),
        i18n::t("background_save_failed")
    );
    assert_eq!(
        state.config.borrow().chat_backgrounds,
        reloaded.chat_backgrounds
    );
    wait_until(theme::backgrounds::loaded);
    screenshot(&failed, &pictures.join("editor-save-failure.png"));
    failed.close();
    state.window.set_default_size(760, 700);
    settle();
    assert_eq!(state.message_rows.borrow().len(), rows.len());
    assert_eq!(
        state.composer.buffer().text(
            &state.composer.buffer().start_iter(),
            &state.composer.buffer().end_iter(),
            false
        ),
        "Draft stays here"
    );
    state.window.destroy();
}
#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_backgrounds_narrow_localization_and_import_errors() {
    let (state, root) = fixture("background-localization");
    let pictures = pictures();
    for language in ["en", "ja", "vi", "th"] {
        state.config.borrow_mut().language = language.into();
        apply_ui_language(&state);
        let (window, draft, controls) =
            build_editor(&state.window, state.config.clone(), state.data_dir.clone());
        window.set_default_size(420, 700);
        window.present();
        settle();
        named::<libadwaita::ComboRow>(&window, "background-kind").set_selected(2);
        let invalid = root.join("invalid.png");
        std::fs::write(&invalid, b"unsupported").unwrap();
        begin_import(&draft, &controls, state.data_dir.clone(), invalid);
        wait_until(|| !draft.busy.get());
        assert_eq!(
            named::<gtk::Label>(&window, "background-error").text(),
            i18n::t("background_import_failed")
        );
        assert!(
            window.width() <= 420,
            "{language}: width {}",
            window.width()
        );
        for name in ["reset", "cancel", "preview", "apply"] {
            let bounds = named::<gtk::Button>(&window, &format!("background-{name}"))
                .compute_bounds(&window)
                .unwrap();
            assert!(
                bounds.x() >= 0.0 && bounds.x() + bounds.width() <= 420.0,
                "{language}: clipped {name}"
            );
        }
        screenshot(
            &window,
            &pictures.join(format!("editor-{language}-420.png")),
        );
        window.destroy();
        settle();
    }
    state.window.destroy();
}
#[test]
#[ignore = "requires ADW_DEBUG_HIGH_CONTRAST=1 and an isolated GTK display"]
fn fixture_custom_backgrounds_high_contrast() {
    let (state, _) = fixture("background-high-contrast");
    let backgrounds = Backgrounds {
        light: Background::Solid {
            color: Color::parse("#fa0066").unwrap(),
        },
        dark: Background::Solid {
            color: Color::parse("#fa0066").unwrap(),
        },
    };
    theme::backgrounds::apply(&backgrounds);
    settle();
    if libadwaita::StyleManager::default().is_high_contrast() {
        assert_eq!(theme::backgrounds::active(), Background::Default);
        screenshot(
            &state.window,
            &pictures().join("conversation-high-contrast.png"),
        );
    } else {
        assert_eq!(theme::backgrounds::active(), backgrounds.light);
    }
    state.window.destroy();
}
