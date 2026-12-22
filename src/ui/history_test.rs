use super::*;

#[test]
#[ignore = "requires a desktop display and isolated XDG directories"]
fn fixture_settings_avatar_refresh_persists() {
    let (state, _) = fixture_state("avatar-refresh");
    state.window.present();
    let open_settings = || {
        state.settings_btn.emit_clicked();
        settle();
        let win = visible_window(|win| win.is::<libadwaita::PreferencesWindow>())
            .downcast::<libadwaita::PreferencesWindow>()
            .unwrap();
        win.set_visible_page_name("cache");
        settle();
        let title = crate::i18n::t("avatar_refresh");
        let row = find(win.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<libadwaita::SpinRow>()
                .is_some_and(|row| row.is_mapped() && row.title() == title)
        })
        .unwrap()
        .downcast::<libadwaita::SpinRow>()
        .unwrap();
        (win, row)
    };

    let (win, row) = open_settings();
    assert_eq!(row.value(), 24.0);
    row.set_value(6.0);
    assert_eq!(AppConfig::load(&state.data_dir).avatar_refresh_hours, 6);
    win.close();
    settle();

    let (win, row) = open_settings();
    assert_eq!(row.value(), 6.0);
    win.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories"]
fn fixture_settings_cache_shows_compact_action() {
    let (state, root) = fixture_state("settings-cache");
    let cache = state.data_dir.join("cache/media");
    std::fs::create_dir_all(&cache).unwrap();
    for name in ["1.full.jpg", "2.full.jpg"] {
        std::fs::write(cache.join(name), vec![1; 8192]).unwrap();
    }
    let avatars = state.data_dir.join("cache/avatars");
    std::fs::create_dir_all(&avatars).unwrap();
    std::fs::write(avatars.join("avatar"), vec![2; 4096]).unwrap();
    state.window.present();
    state.settings_btn.emit_clicked();
    settle();
    let win = visible_window(|win| win.is::<libadwaita::PreferencesWindow>())
        .downcast::<libadwaita::PreferencesWindow>()
        .unwrap();
    win.set_visible_page_name("cache");
    settle();
    let title = crate::i18n::t("media_compact");
    let row = find(win.upcast_ref(), &|widget| {
        widget
            .downcast_ref::<libadwaita::ActionRow>()
            .is_some_and(|row| row.title() == title && row.is_mapped() && row.is_activatable())
    })
    .unwrap()
    .downcast::<libadwaita::ActionRow>()
    .unwrap();
    assert!(
        find(win.upcast_ref(), &|widget| widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(
                |label| label.is_mapped() && label.text().contains("80.0%")
            ))
        .is_some()
    );
    row.emit_by_name::<()>("activated", &[]);
    settle();
    let subtitle = row.subtitle().unwrap();
    assert!(
        [("1", "0"), ("0", "1")]
            .iter()
            .any(|(shared, unsupported)| {
                subtitle
                    == crate::i18n::tf(
                        "compact_result",
                        &[
                            ("shared", shared),
                            ("unsupported", unsupported),
                            ("skipped", "0"),
                        ],
                    )
            })
    );
    if rustix::fs::statfs(&cache).unwrap().f_type as u64 == libc::BTRFS_SUPER_MAGIC as u64
        && std::process::Command::new("btrfs")
            .arg("--version")
            .output()
            .is_ok()
    {
        assert!(
            find(win.upcast_ref(), &|widget| widget
                .downcast_ref::<gtk::ProgressBar>()
                .is_some_and(|bar| bar.is_mapped() && bar.fraction() > 0.0))
            .is_some()
        );
    }
    screenshot(&win, &root.join("compact-settings.png"));
    win.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_image_viewer_context_menu_copies_full_image() {
    let (state, root) = fixture_state("image-copy");
    let path = root.join("picture.png");
    let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 800, 600).unwrap();
    image.fill(0x3388ccff);
    image.savev(&path, "png", &[]).unwrap();
    let viewer = gtk::Window::builder()
        .default_width(1000)
        .default_height(760)
        .build();
    let root_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .build();
    media::append_image_viewer(&state, &bar, &body, path.to_str().unwrap(), &viewer, false);
    root_box.append(&bar);
    root_box.append(&body);
    viewer.set_child(Some(&root_box));
    viewer.present();
    settle();
    // Copy stays bound to this viewer even after navigating away from its chat.
    *state.current_chat.borrow_mut() = None;
    let controllers = body.observe_controllers();
    let keys: Vec<_> = (0..controllers.n_items())
        .filter_map(|i| {
            controllers
                .item(i)?
                .downcast::<gtk::EventControllerKey>()
                .ok()
        })
        .collect();
    let click = (0..controllers.n_items())
        .find_map(|i| controllers.item(i)?.downcast::<gtk::GestureClick>().ok())
        .unwrap();
    assert_eq!(click.button(), 3);
    assert_eq!(click.propagation_phase(), gtk::PropagationPhase::Capture);
    for dark in [false, true] {
        libadwaita::StyleManager::default().set_color_scheme(if dark {
            libadwaita::ColorScheme::ForceDark
        } else {
            libadwaita::ColorScheme::ForceLight
        });
        click.emit_by_name::<()>("pressed", &[&1i32, &200f64, &200f64]);
        settle();
        let menu = find(body.upcast_ref(), &|w| w.is::<gtk::PopoverMenu>())
            .unwrap()
            .downcast::<gtk::PopoverMenu>()
            .unwrap();
        assert!(menu.is_mapped());
        let model = menu.menu_model().unwrap();
        assert_eq!(
            model.item_attribute_value(0, "label", None).unwrap().str(),
            Some(crate::i18n::t("copy_image").as_str())
        );
        let paintable = gtk::WidgetPaintable::new(Some(&menu));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, menu.width() as f64, menu.height() as f64);
        let renderer = gtk::gsk::CairoRenderer::new();
        renderer.realize(None::<&gdk::Surface>).unwrap();
        renderer
            .render_texture(snapshot.to_node().unwrap(), None)
            .save_to_png(root.join(if dark {
                "copy-menu-dark.png"
            } else {
                "copy-menu-light.png"
            }))
            .unwrap();
        renderer.unrealize();
        body.activate_action("image.copy", None).unwrap();
        let texture = glib::MainContext::default()
            .block_on(state.window.clipboard().read_texture_future())
            .unwrap()
            .unwrap();
        assert_eq!((texture.width(), texture.height()), (800, 600));
        let expected = gdk::Texture::from_filename(&path).unwrap();
        let mut actual_pixels = vec![0; 800 * 600 * 4];
        let mut expected_pixels = actual_pixels.clone();
        texture.download(&mut actual_pixels, 800 * 4);
        expected.download(&mut expected_pixels, 800 * 4);
        assert_eq!(actual_pixels, expected_pixels);
        menu.popdown();
        settle();
    }
    assert!(keys.iter().any(|key| key.emit_by_name::<bool>(
        "key-pressed",
        &[&gdk::Key::Menu, &0u32, &gdk::ModifierType::empty()]
    )));
    settle();
    let menu = find(body.upcast_ref(), &|w| w.is::<gtk::PopoverMenu>()).unwrap();
    assert!(menu.is_mapped());
    menu.downcast::<gtk::PopoverMenu>().unwrap().popdown();
    settle();
    state
        .window
        .clipboard()
        .set_text("replace previous clipboard");
    assert!(keys.iter().any(|key| key.emit_by_name::<bool>(
        "key-pressed",
        &[&gdk::Key::c, &0u32, &gdk::ModifierType::CONTROL_MASK]
    )));
    let texture = glib::MainContext::default()
        .block_on(state.window.clipboard().read_texture_future())
        .unwrap()
        .unwrap();
    assert_eq!((texture.width(), texture.height()), (800, 600));
    viewer.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    println!("Image copy screenshots: {}", root.display());
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_cached_gif_plays_in_the_image_viewer() {
    let (state, root) = fixture_state("cached-gif");
    let original = root.join("1.jpg");
    let thumb = root.join("1.thumb.jpg");
    let mut encoder =
        image::codecs::gif::GifEncoder::new(std::fs::File::create(&original).unwrap());
    encoder
        .set_repeat(image::codecs::gif::Repeat::Infinite)
        .unwrap();
    for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
        encoder
            .encode_frame(image::Frame::from_parts(
                image::RgbaImage::from_pixel(64, 64, image::Rgba(color)),
                0,
                0,
                image::Delay::from_numer_denom_ms(200, 1),
            ))
            .unwrap();
    }
    drop(encoder);
    let preview = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, 16, 16).unwrap();
    preview.fill(0x00ff00ff);
    preview.savev(&thumb, "jpeg", &[]).unwrap();

    state.window.present();
    let mut message = message(1);
    message.content_type = "IMAGE".into();
    message.image_path = Some(thumb.to_str().unwrap().into());
    let sample = |animated| {
        state.config.borrow_mut().animations = animated;
        media::request_media_download(&state, &message, "open_viewer");
        let viewer = visible_window(|window| window.has_css_class("line-media-viewer"));
        let area = find(viewer.upcast_ref(), &|w| {
            w.has_css_class("line-media-viewer-image")
        })
        .unwrap();
        let renderer = gtk::gsk::CairoRenderer::new();
        renderer.realize(None::<&gdk::Surface>).unwrap();
        let paintable = gtk::WidgetPaintable::new(Some(&area));
        let mut colors = std::collections::HashSet::new();
        for _ in 0..4 {
            settle();
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(&snapshot, area.width() as f64, area.height() as f64);
            let texture = renderer.render_texture(snapshot.to_node().unwrap(), None);
            let width = texture.width() as usize;
            let height = texture.height() as usize;
            let mut pixels = vec![0; width * height * 4];
            texture.download(&mut pixels, width * 4);
            let center = (height / 2 * width + width / 2) * 4;
            colors.insert(<[u8; 4]>::try_from(&pixels[center..center + 4]).unwrap());
        }
        renderer.unrealize();
        viewer.close();
        colors
    };
    let animated = sample(true);
    let still = sample(false);
    assert_eq!(animated.len(), 2);
    assert_eq!(still.len(), 1);
    assert!(still.is_subset(&animated));
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_file_preview_navigates_in_chat_order_and_ignores_late_downloads() {
    let (state, root) = fixture_state("file-preview");
    state.stack.set_visible_child_name("shell");
    set_msg_state(&state, "list", None);
    state.window.present();
    let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 600, 600).unwrap();
    image.fill(0x3388ccff);
    let image_path = root.join("first.png");
    image.savev(&image_path, "png", &[]).unwrap();
    let slow_path = root.join("slow.txt");
    std::fs::write(&slow_path, "Finished download").unwrap();
    let text_path = root.join("last.txt");
    std::fs::write(&text_path, "Cached document").unwrap();
    for (id, name, path) in [
        (30, "first.png", Some(&image_path)),
        (10, "slow.txt", None),
        (20, "last.txt", Some(&text_path)),
    ] {
        let mut file = message(id);
        file.created_time = 1700000000000;
        file.content_type = "FILE".into();
        file.file_name = Some(name.into());
        file.file_path = path.map(|path| path.to_str().unwrap().into());
        append_message(&state, &file, false);
        if id == 30 {
            append_message(&state, &message(99), false);
        }
    }
    let first_row = state.message_rows.borrow()["30"].clone();
    let file_card = find(first_row.upcast_ref(), &|w| {
        w.has_css_class("line-file-card")
    })
    .unwrap()
    .downcast::<gtk::Button>()
    .unwrap();
    file_card.emit_clicked();
    settle();
    let viewer = visible_window(|window| window.has_css_class("line-media-viewer"));
    let title = preview_title(&viewer);
    let previous = preview_arrow(&viewer, "go-previous-symbolic");
    let next = preview_arrow(&viewer, "go-next-symbolic");
    let controllers = viewer.observe_controllers();
    let keys = (0..controllers.n_items())
        .filter_map(|i| {
            controllers
                .item(i)?
                .downcast::<gtk::EventControllerKey>()
                .ok()
        })
        .find(|keys| keys.propagation_phase() == gtk::PropagationPhase::Capture)
        .unwrap();
    let press =
        |key| keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &gdk::ModifierType::empty()]);
    assert_eq!(title.text(), "first.png");
    assert!(!previous.is_sensitive());
    assert!(press(gdk::Key::Left));
    assert_eq!(title.text(), "first.png");

    let old_image = find(viewer.upcast_ref(), &|w| {
        w.has_css_class("line-media-viewer-image")
    })
    .unwrap()
    .downgrade();
    next.emit_clicked();
    assert_eq!(title.text(), "slow.txt");
    let request = state
        .pending
        .borrow()
        .iter()
        .find_map(|(id, request)| {
            matches!(request, Pending::PreviewDownload { chat_message: Some(message_id), .. }
            if message_id == "10")
            .then_some(*id)
        })
        .unwrap();
    assert!(press(gdk::Key::Right));
    assert_eq!(title.text(), "last.txt");
    assert!(!next.is_sensitive());
    assert!(previous.is_sensitive());
    handle_event(
        &state,
        ProtocolEvent::Response {
            id: request,
            ok: true,
            result: serde_json::json!({ "path": slow_path }),
            error: None,
        },
    );
    settle();
    assert_eq!(title.text(), "last.txt");
    assert!(old_image.upgrade().is_none());

    previous.emit_clicked();
    assert_eq!(title.text(), "slow.txt");
    let text = find(viewer.upcast_ref(), &|w| w.is::<gtk::TextView>())
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap()
        .buffer();
    assert_eq!(
        text.text(&text.start_iter(), &text.end_iter(), false),
        "Finished download"
    );
    assert!(press(gdk::Key::Left));
    assert_eq!(title.text(), "first.png");
    assert!(!previous.is_sensitive());
    viewer.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_file_preview_follows_the_shared_media_page_and_retries_downloads() {
    let (state, root) = fixture_state("shared-file-preview");
    *state.session_ready.borrow_mut() = true;
    shared_media::open(&state);
    let shared_title = crate::i18n::t("shared_media");
    let shared = visible_window(|window| window.title().as_deref() == Some(shared_title.as_str()));
    let files = crate::i18n::t("shared_media_files");
    find(shared.upcast_ref(), &|w| {
        w.downcast_ref::<gtk::ToggleButton>()
            .is_some_and(|button| button.label().as_deref() == Some(files.as_str()))
    })
    .unwrap()
    .downcast::<gtk::ToggleButton>()
    .unwrap()
    .set_active(true);
    let page = state
        .pending
        .borrow()
        .iter()
        .find_map(|(id, request)| {
            matches!(
                request,
                Pending::SharedMedia {
                    request: shared_media::SharedMediaRequest::List { category: 2, .. },
                    ..
                }
            )
            .then_some(*id)
        })
        .unwrap();
    let items = [(30, "newer.txt"), (10, "older.txt")].map(|(id, name)| {
        serde_json::json!({
            "key": id.to_string(), "messageId": id.to_string(), "chatMid": "c-fixture",
            "createdTime": 1700000000000_i64 + id, "senderMid": "u-friend",
            "kind": "file", "fileName": name,
        })
    });
    handle_event(
        &state,
        ProtocolEvent::Response {
            id: page,
            ok: true,
            error: None,
            result: serde_json::json!({
                "chatMid": "c-fixture", "category": "files", "items": items, "scanState": "complete",
            }),
        },
    );
    find(shared.upcast_ref(), &|w| {
        w.is::<gtk::Button>()
            && w.tooltip_text()
                .is_some_and(|text| text.starts_with("newer.txt\n"))
    })
    .unwrap()
    .downcast::<gtk::Button>()
    .unwrap()
    .emit_clicked();
    let viewer = visible_window(|window| window.has_css_class("line-media-viewer"));
    let title = preview_title(&viewer);
    let previous = preview_arrow(&viewer, "go-previous-symbolic");
    let next = preview_arrow(&viewer, "go-next-symbolic");
    let complete = |target, file: Option<&str>| {
        let id = state
            .pending
            .borrow()
            .iter()
            .find_map(|(id, request)| {
                matches!(request, Pending::PreviewDownload { index, chat_message: None, .. }
                if *index == target)
                .then_some(*id)
            })
            .unwrap();
        let result = file
            .map(|name| {
                let path = root.join(name);
                std::fs::write(&path, name).unwrap();
                serde_json::json!({ "path": path, "fileName": name, "contentType": "FILE" })
            })
            .unwrap_or_default();
        handle_event(
            &state,
            ProtocolEvent::Response {
                id,
                ok: file.is_some(),
                result,
                error: None,
            },
        );
        id
    };
    complete(0, Some("newer.txt"));
    assert_eq!(title.text(), "newer.txt");
    assert!(!previous.is_sensitive());
    next.emit_clicked();
    assert_eq!(title.text(), "older.txt");
    assert!(!next.is_sensitive());
    let failed = complete(1, None);
    let retry = crate::i18n::t("retry");
    find(viewer.upcast_ref(), &|w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.label().as_deref() == Some(retry.as_str()))
    })
    .unwrap()
    .downcast::<gtk::Button>()
    .unwrap()
    .emit_clicked();
    assert_ne!(complete(1, Some("older.txt")), failed);
    previous.emit_clicked();
    assert_eq!(title.text(), "newer.txt");
    assert!(find(viewer.upcast_ref(), &|w| w.is::<gtk::TextView>()).is_some());
    viewer.close();
    shared.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

fn visible_window(predicate: impl Fn(&gtk::Window) -> bool) -> gtk::Window {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.is_visible() && predicate(window))
        .unwrap()
}

fn preview_title(window: &gtk::Window) -> gtk::Label {
    find(window.upcast_ref(), &|w| w.has_css_class("heading"))
        .unwrap()
        .downcast()
        .unwrap()
}

fn preview_arrow(window: &gtk::Window, icon: &str) -> gtk::Button {
    find(window.upcast_ref(), &|w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.icon_name().as_deref() == Some(icon))
    })
    .unwrap()
    .downcast()
    .unwrap()
}

pub(in crate::ui) fn settle() {
    let context = glib::MainContext::default();
    let until = Instant::now() + Duration::from_millis(250);
    while Instant::now() < until {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn find(widget: &gtk::Widget, matches: &impl Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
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

fn status_row(state: &AppState) -> gtk::Widget {
    find(state.message_list.widget().upcast_ref(), &|widget| {
        widget.has_css_class("line-history-sentinel")
    })
    .expect("the history status must be visible at the top")
}

fn assert_status(state: &AppState, key: &str, loading: bool, failed: bool) {
    let row = status_row(state);
    let label = find(&row, &|widget| widget.is::<gtk::Label>())
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(label.text(), crate::i18n::t(key));
    let spinner = find(&row, &|widget| widget.is::<gtk::Spinner>())
        .unwrap()
        .downcast::<gtk::Spinner>()
        .unwrap();
    assert_eq!(spinner.is_spinning(), loading);
    assert_eq!(spinner.is_visible(), loading);
    let retry = find(&row, &|widget| widget.is::<gtk::Button>()).unwrap();
    assert_eq!(retry.is_visible(), failed);
    assert!(
        row.height() >= 52,
        "{key}: row height {}, mapped {}",
        row.height(),
        row.is_mapped()
    );
}

fn complete(state: &AppState, ok: bool, result: serde_json::Value) {
    let id = state.history.borrow().older_request.unwrap();
    let pending = state.pending.borrow_mut().remove(&id).unwrap();
    response(state, id, pending, ok, &result);
    settle();
}

fn message(id: u32) -> MessageInfo {
    serde_json::from_value(message_json(id)).unwrap()
}

pub(in crate::ui) fn message_json(id: u32) -> serde_json::Value {
    serde_json::json!({
        "id": id.to_string(), "from": "u-friend", "to": "c-fixture",
        "text": format!("Tin nhắn {id}"), "createdTime": 1700000000000_i64 + i64::from(id) * 1000,
        "mine": false, "contentType": "TEXT",
    })
}

pub(in crate::ui) fn screenshot(window: &impl IsA<gtk::Widget>, path: &std::path::Path) {
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let node = loop {
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, window.width() as f64, window.height() as f64);
        if let Some(node) = snapshot.to_node() {
            break node;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "widget did not render"
        );
        window.queue_draw();
        settle();
    };
    let renderer = gtk::gsk::CairoRenderer::new();
    renderer.realize(None::<&gdk::Surface>).unwrap();
    let texture = renderer.render_texture(node, None);
    texture.save_to_png(path).unwrap();
    renderer.unrealize();
}

pub(in crate::ui) fn fixture_state(tag: &str) -> (AppState, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    libadwaita::init().unwrap();
    let root = std::env::temp_dir().join(format!("linegtk-history-{tag}-{}", std::process::id()));
    let protocol = root.join("protocol");
    let data = root.join("data");
    std::fs::create_dir_all(&protocol).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::os::unix::fs::symlink(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"),
        root.join("assets"),
    )
    .unwrap();
    AppConfig {
        language: "vi".into(),
        animations: true,
        tray_enabled: false,
        close_to_tray: false,
        ..AppConfig::default()
    }
    .save(&data);
    let binary = protocol.join("line-gtk-protocol");
    std::fs::write(
        &binary,
        "#!/usr/bin/env python3\nimport json, sys\nfor line in sys.stdin:\n    if json.loads(line)['method'] == 'fixture_exit': break\n",
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let app = Application::builder()
        .application_id("dev.linegtk.HistoryFixture")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let state = build_ui(&app, root.clone(), data, false).unwrap();
    *state.self_mid.borrow_mut() = Some("u-fixture".into());
    *state.current_chat.borrow_mut() = Some("c-fixture".into());
    (state, root)
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories"]
fn fixture_read_receipts_header_toggle() {
    let (state, _) = fixture_state("read-receipts");
    state.stack.set_visible_child_name("shell");
    let toggle = &state.read_pause.button;
    let t = crate::i18n::t;
    settle();
    assert!(state.read_pause.pause_label.is_mapped());
    let width = toggle.width();

    assert!(toggle.grab_focus());
    assert!(toggle.activate());
    settle();
    assert!(toggle.is_active());
    assert!(state.read_pause.paused_label.is_mapped());
    assert_eq!(
        toggle.tooltip_text().as_deref(),
        Some(&*t("read_receipts_resume"))
    );
    assert_eq!(toggle.width(), width);
    assert!(AppConfig::load(&state.data_dir).pause_read_receipts);

    state.settings_btn.emit_clicked();
    settle();
    let win = visible_window(|win| win.is::<libadwaita::PreferencesWindow>());
    let find_switch = |title| {
        find(win.upcast_ref(), &|widget| {
            widget
                .downcast_ref::<libadwaita::SwitchRow>()
                .is_some_and(|row| row.title() == t(title))
        })
        .unwrap()
        .downcast::<libadwaita::SwitchRow>()
        .unwrap()
    };
    let pause = find_switch("read_receipts_pause");
    let auto_mark = find_switch("auto_mark_read");
    assert!(pause.is_active());
    assert!(!auto_mark.is_sensitive());
    pause.set_active(false);
    settle();
    assert!(!toggle.is_active());
    assert!(auto_mark.is_sensitive());
    assert!(!AppConfig::load(&state.data_dir).pause_read_receipts);

    let blocked_save = state.data_dir.join(".settings.json.tmp");
    std::fs::create_dir(&blocked_save).unwrap();
    pause.set_active(true);
    settle();
    assert!(!pause.is_active());
    assert!(!toggle.is_active());
    assert!(auto_mark.is_sensitive());
    assert_eq!(
        toggle.tooltip_text().as_deref(),
        Some(&*t("read_receipts_pause"))
    );
    std::fs::remove_dir(blocked_save).unwrap();

    win.close();
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_conversation_dates_and_composer() {
    use chrono::TimeZone;

    let (state, root) = fixture_state("conversation-design");
    assert!(!state.poll_create_btn.is_sensitive());
    state.config.borrow_mut().language = "en".into();
    apply_ui_language(&state);
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    let group: ChatInfo = serde_json::from_value(serde_json::json!({
        "mid": "c-weekend", "name": "Weekend plans", "kind": "group",
        "preview": "Perfect. Let’s meet at 10 by the main entrance.",
    }))
    .unwrap();
    let direct: ChatInfo = serde_json::from_value(serde_json::json!({
        "mid": "u-friend", "name": "Mina", "preview": "Thanks for the photos!",
    }))
    .unwrap();
    apply_chats(&state, vec![group.clone(), direct.clone()], false);
    open_chat(&state, &group);
    let message = |id: u32, when: chrono::DateTime<chrono::Local>, text: &str, mine: bool| {
        serde_json::from_value::<MessageInfo>(serde_json::json!({
            "id": id.to_string(), "from": if mine {"u-fixture"} else {"u-friend"},
            "to": group.mid, "text": text, "createdTime": when.timestamp_millis(),
            "mine": mine, "contentType": "TEXT",
        }))
        .unwrap()
    };
    let before_midnight = chrono::Local
        .with_ymd_and_hms(2025, 12, 31, 23, 55, 0)
        .single()
        .unwrap();
    let after_midnight = before_midnight + chrono::Duration::minutes(15);
    state
        .sender_names
        .borrow_mut()
        .insert("u-friend".into(), "Mina".into());
    apply_messages(
        &state,
        vec![
            message(2, before_midnight, "Should we meet at the station?", false),
            message(
                3,
                after_midnight,
                "Happy New Year! The station works for me.",
                true,
            ),
            message(
                4,
                after_midnight + chrono::Duration::minutes(4),
                "Perfect. Let’s meet at 10 by the main entrance.",
                false,
            ),
        ],
    );
    state.window.set_default_size(940, 700);
    state.window.present();
    settle();
    state.history.borrow_mut().armed = false;
    apply_older(
        &state,
        vec![message(
            1,
            before_midnight - chrono::Duration::minutes(3),
            "I'm free on Saturday.",
            true,
        )],
        true,
    );
    settle();

    let list = state.message_list.widget();
    let model = list.model().unwrap();
    let dates: Vec<_> = (0..model.n_items())
        .filter_map(|index| {
            let item = model.item(index)?.downcast::<glib::BoxedAnyObject>().ok()?;
            let row = item.borrow::<gtk::Widget>();
            find(&row, &|widget| widget.has_css_class("line-day-sep"))
                .and_downcast::<gtk::Label>()
                .map(|label| label.text())
        })
        .collect();
    assert_eq!(dates, ["Wed, Dec 31, 2025", "Thu, Jan 1, 2026"]);
    let row = state.message_rows.borrow()["4"].clone();
    let time = find(row.upcast_ref(), &|w| w.has_css_class("line-msg-time")).unwrap();
    assert_eq!(
        time.tooltip_text().as_deref(),
        Some("Thu, Jan 1, 2026 · 12:14 AM")
    );

    let icons = gtk::IconTheme::for_display(&gdk::Display::default().unwrap());
    for button in [
        &state.attach_btn,
        &state.poll_create_btn,
        &state.composer_emoji,
        &state.mention_btn,
        &state.sticker_btn,
        &state.mic_btn,
        &state.record_send_btn,
    ] {
        assert!(icons.has_icon(&button.icon_name().unwrap()));
        assert!(button.tooltip_text().is_some());
    }
    assert!(state.mention_btn.is_mapped());
    assert!(state.poll_create_btn.is_mapped());
    assert!(state.poll_create_btn.is_sensitive());
    assert!(state.poll_create_btn.is_ancestor(&state.composer_row));
    let (key, mods) = gtk::accelerator_parse("<Control><Shift>p").unwrap();
    assert_eq!(
        state.poll_create_btn.tooltip_text().unwrap(),
        format!("Create poll ({})", gtk::accelerator_get_label(key, mods))
    );
    let style = libadwaita::StyleManager::default();
    style.set_color_scheme(libadwaita::ColorScheme::ForceLight);
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    assert!(state.read_pause.pause_label.is_mapped());
    assert!(!state.status.text().contains(&group.name));
    screenshot(&state.window, &root.join("conversation-light.png"));
    state.read_pause.button.emit_clicked();
    settle();
    assert!(state.read_pause.paused_label.is_mapped());
    screenshot(&state.window, &root.join("conversation-paused-light.png"));

    style.set_color_scheme(libadwaita::ColorScheme::ForceDark);
    state.window.set_default_size(720, 700);
    settle();
    state.sidebar_paned.set_position(359);
    settle();
    assert_eq!(state.window.width(), WINDOW_MIN_W);
    assert!(!state.read_pause.paused_label.is_mapped());
    assert!(state.read_pause.button.is_mapped());
    screenshot(&state.window, &root.join("conversation-paused-compact.png"));
    state.read_pause.button.emit_clicked();
    settle();
    assert!(!state.read_pause.pause_label.is_mapped());
    let fits = |button: &gtk::Button| {
        let bounds = button.compute_bounds(&state.window).unwrap();
        assert!(
            bounds.x() + bounds.width() <= state.window.width() as f32,
            "button extends beyond the window: {bounds:?}"
        );
    };
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    screenshot(&state.window, &root.join("conversation-dark.png"));
    fits(&state.poll_create_btn);
    fits(&state.send_btn);
    let adjustment = state.message_scroll.vadjustment();
    adjustment.set_value(adjustment.upper() - adjustment.page_size());
    settle();
    assert!(time.is_mapped());
    let clock = time.compute_bounds(&state.window).unwrap();
    assert!(
        clock.x() + clock.width() <= state.window.width() as f32,
        "timestamp extends beyond the window: {clock:?}"
    );
    state.composer_stack.set_visible_child_name("record");
    settle();
    fits(&state.record_send_btn);
    state.composer_stack.set_visible_child_name("compose");
    settle();

    state.composer.set_text("Hi 👋there");
    state.composer.set_position(4);
    let scroll_before = state.message_scroll.vadjustment().value();
    let row_before = state.message_rows.borrow()["4"].clone();
    let mut appearance = state.config.borrow().clone();
    appearance.theme = "dark".into();
    for _ in 0..3 {
        super::super::theme::apply(&appearance);
    }
    settle();
    assert_eq!(state.composer.text(), "Hi 👋there");
    assert_eq!(state.composer.position(), 4);
    assert_eq!(state.message_rows.borrow()["4"], row_before);
    assert!((state.message_scroll.vadjustment().value() - scroll_before).abs() < 1.0);
    state.poll_create_btn.emit_clicked();
    let poll = visible_window(|win| win.title().as_deref() == Some("Create poll"));
    assert!(poll.is_modal());
    assert_eq!(
        poll.transient_for().as_ref(),
        Some(state.window.upcast_ref())
    );
    poll.close();
    settle();
    assert_eq!(state.composer.text(), "Hi 👋there");
    assert_eq!(state.composer.position(), 4);

    state.mention_btn.emit_clicked();
    assert_eq!(state.composer.text(), "Hi 👋 @ there");
    assert_eq!(state.composer.position(), 6);
    assert!(mentions::suggestions_yield(&state));
    state.mention_btn.emit_clicked();
    assert_eq!(state.composer.text(), "Hi 👋 @ there");

    open_chat(&state, &direct);
    assert!(!state.mention_btn.is_visible());
    assert!(state.poll_create_btn.is_sensitive());
    assert!(state.composer.text().is_empty());
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    println!("Conversation screenshots are in {}", root.display());
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_compact_message_metadata() {
    let (state, root) = fixture_state("compact-message");
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    state.chat_title.set_text("Weekend plans");
    set_msg_state(&state, "list", None);
    state
        .sender_names
        .borrow_mut()
        .insert("u-friend".into(), "Mina".into());
    let reaction = |from: &str, kind: &str| crate::protocol::MessageReaction {
        from: from.into(),
        at: 0,
        kind: kind.into(),
        emoji: None,
        resource_type: None,
        version: None,
    };
    let mut incoming = message(1);
    incoming.text = "Cảm ơn, hẹn gặp mọi người ở ga nhé!".into();
    incoming.reactions = vec![reaction("u-fixture", "LOVE")];
    let mut outgoing = message(2);
    outgoing.from = "u-fixture".into();
    outgoing.mine = true;
    outgoing.text = "Mình sẽ đến lúc 7 giờ.".into();
    outgoing.reactions = vec![reaction("u-friend", "NICE")];
    append_message(&state, &incoming, false);
    append_message(&state, &outgoing, false);
    state
        .peer_reads
        .borrow_mut()
        .observe("c-fixture", "u-friend", "2", "u-fixture");
    refresh_read_labels(&state);
    state.window.set_default_size(940, 650);
    state.window.present();
    settle();

    let incoming_row = state.message_rows.borrow()["1"].clone();
    let outgoing_row = state.message_rows.borrow()["2"].clone();
    let child = |row: &gtk::Box, class: &str| {
        find(row.upcast_ref(), &|widget| widget.has_css_class(class)).unwrap()
    };
    let bounds = |widget: &gtk::Widget| {
        assert!(widget.is_mapped());
        widget.compute_bounds(&state.window).unwrap()
    };
    let center_y = |rect: gtk::graphene::Rect| rect.y() + rect.height() / 2.0;
    let right = |rect: gtk::graphene::Rect| rect.top_right().x();
    let time = child(&incoming_row, "line-msg-time");
    let strip = child(&incoming_row, "line-reaction-strip");
    let bubble = child(&incoming_row, "line-bubble");
    let reply = child(&incoming_row, "line-reply-button");
    let react = child(&incoming_row, "line-react-button");
    assert!((center_y(bounds(&time)) - center_y(bounds(&strip))).abs() <= 1.0);
    assert!(bounds(&time).x() >= right(bounds(&strip)));
    assert!((center_y(bounds(&bubble)) - center_y(bounds(&reply))).abs() <= 1.0);
    assert!((center_y(bounds(&bubble)) - center_y(bounds(&react))).abs() <= 1.0);
    let status = child(&outgoing_row, "line-msg-status");
    let readers = child(&outgoing_row, "line-readers");
    let outgoing_strip = child(&outgoing_row, "line-reaction-strip");
    let outgoing_bubble = child(&outgoing_row, "line-bubble");
    assert!((center_y(bounds(&status)) - center_y(bounds(&outgoing_strip))).abs() <= 1.0);
    assert!((right(bounds(&readers)) - right(bounds(&outgoing_bubble))).abs() <= 1.0);

    let details = child(&incoming_row, "line-reaction-details")
        .downcast::<gtk::Button>()
        .unwrap();
    let chip = child(&incoming_row, "line-reaction-chip");
    assert!((bounds(details.upcast_ref()).x() - right(bounds(&chip)) - 4.0).abs() <= 1.0);
    assert!(chip.grab_focus());
    assert!(state.window.child_focus(gtk::DirectionType::TabForward));
    assert!(details.has_focus());
    details.emit_clicked();
    settle();
    let popover = child(&incoming_row, "line-reaction-list")
        .downcast::<gtk::Popover>()
        .unwrap();
    assert!(popover.is_mapped());
    popover.popdown();
    settle();

    react.downcast::<gtk::Button>().unwrap().emit_clicked();
    settle();
    let picker = child(&incoming_row, "line-reaction-picker")
        .downcast::<gtk::Popover>()
        .unwrap();
    assert!(picker.is_mapped());
    picker.popdown();
    settle();

    let style = libadwaita::StyleManager::default();
    style.set_color_scheme(libadwaita::ColorScheme::ForceLight);
    reply.grab_focus();
    settle();
    screenshot(&state.window, &root.join("compact-message-light.png"));

    style.set_color_scheme(libadwaita::ColorScheme::ForceDark);
    state.window.set_default_size(WINDOW_MIN_W, 650);
    settle();
    state.sidebar_paned.set_position(359);
    assert_eq!(state.window.width(), WINDOW_MIN_W);
    let reacted_kinds = ["NICE", "FUN", "AMAZING", "SAD", "OMG", "EMOJI"];
    for (index, kind) in reacted_kinds.into_iter().enumerate() {
        let mid = format!("u-reactor-{index}");
        let mut added = reaction(&mid, kind);
        if kind == "EMOJI" {
            added.emoji = Some("5ac1bfd5040ab15980c9b435_001".into());
        }
        reactions::apply(&state, "u-fixture", "c-fixture", "1", &mid, Some(added));
    }
    settle();
    assert!(bounds(&strip).height() > bounds(&child(&incoming_row, "line-reaction-chip")).height());
    assert!(right(bounds(&time)) <= state.window.width() as f32);
    assert!((center_y(bounds(&bubble)) - center_y(bounds(&reply))).abs() <= 1.0);
    screenshot(&state.window, &root.join("compact-message-dark.png"));

    for index in 0..reacted_kinds.len() {
        let mid = format!("u-reactor-{index}");
        reactions::apply(&state, "u-fixture", "c-fixture", "1", &mid, None);
    }
    reactions::apply(&state, "u-fixture", "c-fixture", "1", "u-fixture", None);
    settle();
    assert!(!strip.is_visible());
    assert!((bounds(&time).x() - bounds(&bubble).x()).abs() <= 1.0);
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_history_loading_retry_end_and_chat_switch() {
    let (state, root) = fixture_state("ui");
    state.stack.set_visible_child_name("shell");
    state.chat_title.set_text("Lịch sử tin nhắn");
    set_msg_state(&state, "list", None);
    for id in 41..=60 {
        append_message(&state, &message(id), false);
    }
    reset_for_latest(&state, true);
    arm(&state);
    state.window.present();
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    screenshot(&state.window, &root.join("waiting-light.png"));
    assert_status(&state, "history_waiting", false, false);

    *state.session_ready.borrow_mut() = true;
    on_edge(&state, Edge::Top);
    settle();
    assert_status(&state, "history_older_loading", true, false);
    let request_id = state.history.borrow().older_request;
    on_edge(&state, Edge::Top);
    assert_eq!(state.history.borrow().older_request, request_id);
    for (name, scheme) in [
        ("loading-light.png", libadwaita::ColorScheme::ForceLight),
        ("loading-dark.png", libadwaita::ColorScheme::ForceDark),
    ] {
        libadwaita::StyleManager::default().set_color_scheme(scheme);
        settle();
        screenshot(&state.window, &root.join(name));
    }

    for failure in 1..=MAX_FAILURES {
        complete(&state, false, serde_json::json!({}));
        assert_status(&state, "history_failed", false, true);
        assert_eq!(state.history.borrow().older_failures, failure);
        state.history.borrow_mut().older_ready_at = None;
        on_edge(&state, Edge::Top);
        if failure < MAX_FAILURES {
            assert!(state.history.borrow().older_request.is_some());
        } else {
            assert!(state.history.borrow().older_request.is_none());
        }
    }
    screenshot(&state.window, &root.join("failed-dark.png"));
    let retry = find(&status_row(&state), &|widget| widget.is::<gtk::Button>())
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    retry.emit_clicked();
    settle();
    assert_status(&state, "history_older_loading", true, false);
    assert_eq!(state.history.borrow().older_failures, 0);

    // Exhausting a nonempty final page must keep both the messages and status.
    let anchor_row = state.message_rows.borrow().get("41").unwrap().clone();
    let before = anchor_row
        .compute_bounds(&state.message_scroll)
        .unwrap()
        .y();
    complete(
        &state,
        true,
        serde_json::json!({
            "messages": (31..41).map(message_json).collect::<Vec<_>>(), "hasMore": false,
        }),
    );
    let after = anchor_row
        .compute_bounds(&state.message_scroll)
        .unwrap()
        .y();
    assert!(
        (before - after).abs() < 2.0,
        "prepending history must preserve the reading position"
    );
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    assert_status(&state, "history_start", false, false);
    assert_eq!(state.message_list.message_count(), 30);
    assert!(state.seen_msg_ids.borrow().contains("31"));
    on_edge(&state, Edge::Top);
    assert!(state.history.borrow().older_request.is_none());
    gtk::Settings::default()
        .unwrap()
        .set_gtk_enable_animations(false);
    libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::ForceLight);
    settle();
    screenshot(&state.window, &root.join("exhausted-light.png"));

    // An old response must not change the loading row in the next chat.
    state.history.borrow_mut().has_more_older = true;
    state.history.borrow_mut().older_ready_at = None;
    state.history.borrow_mut().older_scroll_required = false;
    on_edge(&state, Edge::Top);
    let stale_id = state.history.borrow().older_request.unwrap();
    let stale_pending = state.pending.borrow_mut().remove(&stale_id).unwrap();
    clear_messages(&state);
    *state.history_request_generation.borrow_mut() += 1;
    *state.current_chat.borrow_mut() = Some("c-next".into());
    append_message(&state, &message(90), false);
    reset_for_latest(&state, true);
    arm(&state);
    on_edge(&state, Edge::Top);
    response(
        &state,
        stale_id,
        stale_pending,
        true,
        &serde_json::json!({"messages": [], "hasMore": false}),
    );
    settle();
    assert_status(&state, "history_older_loading", true, false);
    assert!(state.history.borrow().has_more_older);
    complete(
        &state,
        true,
        serde_json::json!({"messages": [], "hasMore": false}),
    );
    assert_status(&state, "history_start", false, false);

    // A partial page can leave a long list near the top. Restoring its anchor
    // must not request another page until the reader scrolls upward again.
    clear_messages(&state);
    *state.history_request_generation.borrow_mut() += 1;
    *state.current_chat.borrow_mut() = Some("c-prefetch".into());
    reset(&state);
    for id in 101..=140 {
        append_message(&state, &message(id), false);
    }
    settle();
    reset_for_latest(&state, true);
    arm(&state);
    state.message_scroll.vadjustment().set_value(0.0);
    settle();
    on_edge(&state, Edge::Top);
    let id = state.history.borrow().older_request.unwrap();
    let pending = state.pending.borrow_mut().remove(&id).unwrap();
    response(
        &state,
        id,
        pending,
        true,
        &serde_json::json!({"messages": [message_json(100)], "hasMore": true}),
    );
    assert!(*state.scroll_pinning.borrow());
    let adj = state.message_scroll.vadjustment();
    assert!(adj.upper() > adj.page_size() * 1.5);
    let deadline = Instant::now() + COOLDOWN + Duration::from_millis(500);
    while Instant::now() < deadline {
        settle();
    }
    assert!(near_edge(&state, Edge::Top));
    assert!(
        state.history.borrow().older_request.is_none(),
        "restoring the reading position must not keep loading older pages"
    );
    adj.set_value(adj.value() + 50.0);
    settle();
    assert!(
        state.history.borrow().older_request.is_none(),
        "scrolling away from the top must not request older history"
    );
    adj.set_value(0.0);
    let deadline = Instant::now() + Duration::from_secs(2);
    while state.history.borrow().older_request.is_none() && Instant::now() < deadline {
        settle();
    }
    assert!(
        state.history.borrow().older_request.is_some(),
        "scrolling upward again must request the next page"
    );
    assert_status(&state, "history_older_loading", true, false);

    // Moving away before the response arrives must stop further prefetching.
    adj.set_value(adj.upper() - adj.page_size());
    settle();
    complete(
        &state,
        true,
        serde_json::json!({"messages": [message_json(99)], "hasMore": true}),
    );
    let deadline = Instant::now() + COOLDOWN + Duration::from_millis(500);
    while Instant::now() < deadline {
        settle();
    }
    assert!(!near_edge(&state, Edge::Top));
    assert!(state.history.borrow().older_request.is_none());

    // Start the next request while there are still two screens left to scroll.
    adj.set_value(adj.page_size() * 2.0);
    settle();
    assert!(state.history.borrow().older_request.is_some());
    complete(
        &state,
        true,
        serde_json::json!({"messages": [], "hasMore": false}),
    );

    // Prepending a full page while trimming the far end must preserve the
    // visible message, even though the list's total height barely changes.
    clear_messages(&state);
    *state.history_request_generation.borrow_mut() += 1;
    *state.current_chat.borrow_mut() = Some("c-bounded".into());
    reset(&state);
    for id in 201..=400 {
        append_message(&state, &message(id), false);
    }
    settle();
    reset_for_latest(&state, true);
    arm(&state);
    adj.set_value(adj.page_size() * 2.0);
    settle();
    on_edge(&state, Edge::Top);
    let (visible_row, before) = state
        .message_rows
        .borrow()
        .values()
        .filter_map(|row| {
            let rect = row.compute_bounds(&state.message_scroll)?;
            (row.is_mapped() && rect.y() >= 0.0 && rect.y() < adj.page_size() as f32)
                .then(|| (row.clone(), rect.y()))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .expect("a message must be visible before prepending");
    complete(
        &state,
        true,
        serde_json::json!({
            "messages": (151..201).map(message_json).collect::<Vec<_>>(), "hasMore": true,
        }),
    );
    let deadline = Instant::now() + COOLDOWN + Duration::from_millis(500);
    while Instant::now() < deadline {
        settle();
    }
    let after = visible_row
        .compute_bounds(&state.message_scroll)
        .expect("the reading anchor must remain attached")
        .y();
    assert!(
        (before - after).abs() < 2.0,
        "trimming the far end must preserve the reading position: {before} -> {after}"
    );
    assert_eq!(state.message_list.message_count(), WINDOW_MAX);
    assert!(state.history.borrow().older_request.is_none());

    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    println!("History screenshots: {}", root.display());
}

/// A chat with only a few messages cannot be scrolled, so the first load is the
/// only chance to ask for older history. The top sentinel binds while the view
/// is still pinning to the newest message; that request must not be dropped.
#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_short_chat_loads_older_history_after_first_render() {
    let (state, root) = fixture_state("short");
    state.stack.set_visible_child_name("shell");
    set_msg_state(&state, "list", None);
    *state.session_ready.borrow_mut() = true;
    for id in 58..=60 {
        append_message(&state, &message(id), false);
    }
    reset_for_latest(&state, true);
    // The first render pins the list to the newest message for a short while.
    *state.scroll_pinning.borrow_mut() = true;
    let released = state.clone();
    glib::timeout_add_local_once(Duration::from_millis(300), move || {
        *released.scroll_pinning.borrow_mut() = false;
    });
    arm(&state);
    state.window.present();

    let adj = state.message_scroll.vadjustment();
    let deadline = Instant::now() + Duration::from_secs(3);
    while state.history.borrow().older_request.is_none() && Instant::now() < deadline {
        settle();
    }
    assert!(
        adj.upper() <= adj.page_size(),
        "the fixture must be too short to scroll"
    );
    assert!(
        state.history.borrow().older_request.is_some(),
        "a short chat must request older history without any scrolling"
    );

    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_navigation_does_not_repin_and_offline_jump_terminates() {
    let (state, root) = fixture_state("navigation");
    state.stack.set_visible_child_name("shell");
    set_msg_state(&state, "list", None);
    for id in 41..=120 {
        append_message(&state, &message(id), false);
    }
    reset_for_latest(&state, true);
    arm(&state);
    state.window.present();
    settle();
    let adj = state.message_scroll.vadjustment();
    adj.set_value(0.0);
    jump_to_message(&state, "60");
    let token = state
        .history
        .borrow()
        .navigation
        .as_ref()
        .unwrap()
        .token
        .clone();
    jump_to_message(&state, "60");
    assert!(Rc::ptr_eq(
        &token,
        &state.history.borrow().navigation.as_ref().unwrap().token
    ));
    adj.set_value((adj.upper() - adj.page_size()).max(0.0));
    let repinned = *state.stick_bottom.borrow();
    state.history.borrow_mut().navigation = None;
    jump_to_message(&state, "1");
    let offline_waiting = state.history.borrow().navigation.is_some();
    state.history.borrow_mut().navigation = None;
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    let _ = std::fs::remove_dir_all(root);
    assert!(!repinned, "navigation must not enable bottom pinning");
    assert!(
        !offline_waiting,
        "offline missing target must terminate navigation"
    );
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_custom_backgrounds_older_history_anchor() {
    let (state, root) = fixture_state("background-history-anchor");
    state.stack.set_visible_child_name("shell");
    state.msg_stack.set_visible_child_name("list");
    *state.current_chat.borrow_mut() = Some("c-fixture".into());
    *state.session_ready.borrow_mut() = true;
    for id in 201..=400 {
        append_message(
            &state,
            &serde_json::from_value(message_json(id)).unwrap(),
            false,
        );
    }
    state.window.present();
    settle();
    *state.stick_bottom.borrow_mut() = false;
    let adj = state.message_scroll.vadjustment();
    adj.set_value(adj.page_size() * 2.0);
    settle();
    let source = root.join("wallpaper.png");
    image::RgbImage::from_pixel(320, 180, image::Rgb([120, 170, 210]))
        .save(&source)
        .unwrap();
    let asset = crate::theme::backgrounds::import(&state.data_dir, &source).unwrap();
    let background = crate::theme::Background::Image {
        asset,
        fit: crate::theme::Fit::Cover,
        dim: 20,
        blur: 12,
    };
    let backgrounds = crate::theme::Backgrounds {
        light: background.clone(),
        dark: background,
        ..Default::default()
    };
    let anchor = || {
        state
            .message_rows
            .borrow()
            .values()
            .filter_map(|row| {
                let rect = row.compute_bounds(&state.message_scroll)?;
                (row.is_mapped() && rect.y() >= 0.0 && rect.y() < adj.page_size() as f32)
                    .then(|| (row.clone(), rect.y()))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap()
    };
    let (row, before) = anchor();
    let upper = adj.upper();
    super::theme::backgrounds::apply(&backgrounds);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !super::theme::backgrounds::loaded() && Instant::now() < deadline {
        settle();
    }
    assert!(super::theme::backgrounds::loaded());
    assert!((row.compute_bounds(&state.message_scroll).unwrap().y() - before).abs() < 2.0);
    assert_eq!(
        adj.upper(),
        upper,
        "wallpaper must not measure as message content"
    );
    apply_older(
        &state,
        (151..201)
            .map(|id| serde_json::from_value(message_json(id)).unwrap())
            .collect(),
        true,
    );
    settle();
    assert!(
        (row.compute_bounds(&state.message_scroll).unwrap().y() - before).abs() < 2.0,
        "loading older messages shifted the anchor"
    );
    assert_eq!(state.message_list.message_count(), WINDOW_MAX);
    // GTK can move rows when the viewport height changes. Compare identical resize
    // operations against the built-in control so decoration cannot add movement.
    let original_size = (state.window.width(), state.window.height());
    let original_scroll = adj.value();
    let row = state
        .message_rows
        .borrow()
        .values()
        .filter(|row| row.is_mapped())
        .min_by(|a, b| {
            let middle = adj.page_size() as f32 / 2.0;
            let distance = |row: &gtk::Box| {
                (row.compute_bounds(&state.message_scroll).unwrap().y() - middle).abs()
            };
            distance(a).total_cmp(&distance(b))
        })
        .unwrap()
        .clone();
    super::theme::backgrounds::apply(&crate::theme::Backgrounds::default());
    settle();
    let before_default = row.compute_bounds(&state.message_scroll).unwrap().y();
    state.window.set_default_size(820, 680);
    settle();
    let default_delta = row.compute_bounds(&state.message_scroll).unwrap().y() - before_default;
    state
        .window
        .set_default_size(original_size.0, original_size.1);
    settle();
    adj.set_value(original_scroll);
    settle();
    super::theme::backgrounds::apply(&backgrounds);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !super::theme::backgrounds::loaded() && Instant::now() < deadline {
        settle();
    }
    assert!(super::theme::backgrounds::loaded());
    let before_wallpaper = row.compute_bounds(&state.message_scroll).unwrap().y();
    assert!(
        (before_wallpaper - before_default).abs() < 2.0,
        "control scroll did not restore"
    );
    state.window.set_default_size(820, 680);
    settle();
    let after = row.compute_bounds(&state.message_scroll).unwrap();
    assert!(
        (after.y() - before_wallpaper - default_delta).abs() < 2.0,
        "wallpaper introduced resize drift"
    );
    assert!(
        after.y() + after.height() > 0.0 && after.y() < adj.page_size() as f32,
        "reading message left the viewport"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/screenshots/custom-backgrounds");
    std::fs::create_dir_all(&path).unwrap();
    screenshot(&state.window, &path.join("older-history-resized.png"));
    state.window.destroy();
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_group_rename_updates_open_header() {
    let (state, _) = fixture_state("group-rename");
    *state.session_ready.borrow_mut() = true;
    *state.current_chat.borrow_mut() = None;
    let chat = |mid: &str, name: &str| -> ChatInfo {
        serde_json::from_value(serde_json::json!({ "mid": mid, "name": name, "kind": "group" }))
            .unwrap()
    };
    let group = chat("c-weekend", "Old name");
    apply_chats(&state, vec![group.clone(), chat("c-other", "Other")], false);
    open_chat(&state, &group);
    assert_eq!(state.chat_title.text(), "Old name");

    upsert_chat_row(&state, chat("c-other", "Other renamed"));
    assert_eq!(state.chat_title.text(), "Old name");

    upsert_chat_row(&state, chat("c-weekend", "New name"));
    assert_eq!(state.chat_title.text(), "New name");

    // A rename missed while offline arrives with the next full chat list.
    apply_chats(
        &state,
        vec![chat("c-weekend", "Newer name"), chat("c-other", "Other")],
        false,
    );
    assert_eq!(state.chat_title.text(), "Newer name");
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_mute_change_from_another_device_applies() {
    let (state, _) = fixture_state("remote-mute");
    *state.session_ready.borrow_mut() = true;
    *state.current_chat.borrow_mut() = None;
    let chat = |mid: &str, muted: bool| -> ChatInfo {
        serde_json::from_value(serde_json::json!({
            "mid": mid, "name": mid, "kind": "group", "muted": muted
        }))
        .unwrap()
    };
    let group = chat("c-weekend", false);
    apply_chats(&state, vec![group.clone(), chat("c-other", false)], false);
    open_chat(&state, &group);
    let muted = |mid: &str| state.chats.borrow().iter().any(|c| c.mid == mid && c.muted);
    let icon = || state.mute_btn.icon_name().unwrap().to_string();

    upsert_chat_row(&state, chat("c-other", true));
    assert!(muted("c-other"));
    assert_eq!(icon(), "audio-volume-high-symbolic");

    upsert_chat_row(&state, chat("c-weekend", true));
    assert!(muted("c-weekend"));
    assert_eq!(icon(), "audio-volume-muted-symbolic");

    upsert_chat_row(&state, chat("c-weekend", false));
    assert!(!muted("c-weekend"));
    assert_eq!(icon(), "audio-volume-high-symbolic");
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_departed_group_leaves_the_sidebar() {
    let (state, _) = fixture_state("departed-group");
    *state.session_ready.borrow_mut() = true;
    *state.current_chat.borrow_mut() = None;
    let chat = |mid: &str| -> ChatInfo {
        serde_json::from_value(serde_json::json!({ "mid": mid, "name": mid, "kind": "group" }))
            .unwrap()
    };
    apply_chats(
        &state,
        vec![chat("c-weekend"), chat("c-other"), chat("c-third")],
        false,
    );
    open_chat(&state, &chat("c-weekend"));
    let remove = |account: &str, mid: &str| {
        handle_event(
            &state,
            ProtocolEvent::ChatRemoved {
                account_mid: account.into(),
                chat_mid: mid.into(),
            },
        )
    };
    let listed = || -> Vec<String> {
        let chats = state.chats.borrow();
        let rows = (0..)
            .map_while(|index| state.chat_list.row_at_index(index))
            .count();
        assert_eq!(rows, chats.len(), "rows follow the chat list");
        chats.iter().map(|c| c.mid.clone()).collect()
    };

    remove("u-another-account", "c-other");
    assert_eq!(listed().len(), 3);

    remove("u-fixture", "c-other");
    assert_eq!(listed(), ["c-weekend", "c-third"]);
    assert_eq!(state.current_chat.borrow().as_deref(), Some("c-weekend"));
    assert_eq!(state.chat_title.text(), "c-weekend");

    remove("u-fixture", "c-weekend");
    assert_eq!(listed(), ["c-third"]);
    assert_eq!(state.current_chat.borrow().as_deref(), None);
    assert_eq!(state.chat_title.text(), crate::i18n::t("select_chat"));
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_own_profile_edit_from_another_device_applies() {
    let (state, _) = fixture_state("self-profile");
    *state.session_ready.borrow_mut() = true;
    state.profile_label.set_text("Old me");
    let edit = |mid: &str, name: &str, status: &str| {
        handle_event(
            &state,
            ProtocolEvent::SelfProfile {
                mid: mid.into(),
                display_name: name.into(),
                status_message: status.into(),
                avatar_path: None,
                picture_url: None,
            },
        )
    };

    edit("u-another-account", "Someone else", "");
    assert_eq!(state.profile_label.text(), "Old me");
    assert_eq!(state.self_mid.borrow().as_deref(), Some("u-fixture"));

    edit("u-fixture", "New me", "On holiday");
    assert_eq!(state.profile_label.text(), "New me");
    assert_eq!(*state.self_display_name.borrow(), "New me");
    assert_eq!(
        state.profile_label.tooltip_text().as_deref(),
        Some("On holiday")
    );
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_composer_line_emoji() {
    const PACK: &str = "5ac1bfd5040ab15980c9b435";
    let (state, root) = fixture_state("composer-emoji");
    let chat = |mid: &str| -> ChatInfo {
        serde_json::from_value(serde_json::json!({
            "mid": mid, "name": "Weekend plans", "kind": "dm", "unread": 0,
        }))
        .unwrap()
    };
    let (first, second) = (chat("u-first"), chat("u-second"));
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    state
        .chats
        .borrow_mut()
        .extend([first.clone(), second.clone()]);
    open_chat(&state, &first);
    set_msg_state(&state, "list", None);
    let mut incoming = message(1);
    incoming.text = "Đỡ tốn token hẳn".into();
    let reaction = |from: &str, kind: &str| crate::protocol::MessageReaction {
        from: from.into(),
        at: 0,
        kind: kind.into(),
        emoji: None,
        resource_type: None,
        version: None,
    };
    incoming.reactions = vec![reaction("u-fixture", "FUN"), reaction("u-friend", "LOVE")];
    append_message(&state, &incoming, false);
    state.window.set_default_size(940, 650);
    state.window.present();
    settle();

    state.composer.set_text("Hi 👋  there");
    state.composer.set_position(5);
    state.composer_emoji.emit_clicked();
    settle();
    let picker = find(state.composer_emoji.upcast_ref(), &|w| {
        w.has_css_class("line-reaction-picker")
    })
    .unwrap()
    .downcast::<gtk::Popover>()
    .unwrap();
    assert!(picker.is_mapped());
    reactions::packs_response(
        &state,
        "u-fixture",
        true,
        &serde_json::json!({"packs": [{"id": PACK, "name": "Moon"}]}),
    );
    for (id, color) in [("001", [250, 200, 40, 255]), ("002", [60, 160, 250, 255])] {
        let path = root.join(format!("{id}.png"));
        image::RgbaImage::from_pixel(60, 60, image::Rgba(color))
            .save(&path)
            .unwrap();
        emojis::ready(
            &state,
            format!("{PACK}_{id}"),
            path.to_string_lossy().into_owned(),
        );
    }
    find(picker.upcast_ref(), &|w| {
        w.tooltip_text().as_deref() == Some("Moon")
    })
    .unwrap()
    .downcast::<gtk::Button>()
    .unwrap()
    .emit_clicked();
    reactions::pack_response(
        &state,
        "u-fixture",
        PACK,
        true,
        &serde_json::json!({"emojis": [
            {"key": format!("{PACK}_001"), "resourceType": 1, "version": 3, "name": "happy Moon"},
            {"key": format!("{PACK}_002"), "resourceType": 1, "version": 3, "name": "sad Moon"},
        ]}),
    );
    let pick = |name: &str| {
        find(picker.upcast_ref(), &|w| {
            w.tooltip_text().as_deref() == Some(name)
        })
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked()
    };
    pick("happy Moon");
    pick("sad Moon");
    settle();
    assert!(picker.is_mapped(), "several emoji can be picked in a row");
    screenshot(&state.window, &root.join("composer-emoji.png"));
    picker.popdown();
    settle();

    let sent = || {
        let (text, spans) = mentions::outgoing(&state);
        let (_, emojis) = crate::protocol::split_spans(&spans);
        let keys: Vec<String> = emojis.iter().map(|e| e.key[25..].to_string()).collect();
        (text, keys)
    };
    let draft = (
        "Hi 👋 (happy Moon)(sad Moon) there".to_string(),
        vec!["001".to_string(), "002".to_string()],
    );
    assert_eq!(sent(), draft);
    // The draft survives a visit to another chat, pictures and caret included.
    let caret = state.composer.position();
    open_chat(&state, &second);
    assert!(state.composer.text().is_empty());
    open_chat(&state, &first);
    assert_eq!(sent(), draft);
    assert_eq!(state.composer.position(), caret);
    // Deleting the first of two neighbours keeps the right one.
    let buffer = state.composer.buffer();
    buffer.delete(&mut buffer.iter_at_offset(5), &mut buffer.iter_at_offset(6));
    assert_eq!(sent().1, ["002"]);
    // A failed send gives the draft back with its pictures.
    let (text, spans) = mentions::outgoing(&state);
    state.composer.set_text("");
    mentions::restore_failed(
        &state,
        &mentions::MentionDraft {
            account: state.self_mid.borrow().clone(),
            chat_mid: first.mid.clone(),
            text: text.clone(),
            mentions: spans,
        },
    );
    assert_eq!(state.composer.text(), "Hi 👋 \u{fffc} there");
    assert_eq!(sent().0, text);

    set_msg_state(&state, "list", None);
    append_message(&state, &incoming, false);
    let shell = find(state.window.upcast_ref(), &|w| {
        w.has_css_class("line-shell")
    })
    .unwrap();
    for (scheme, name) in [
        (libadwaita::ColorScheme::ForceDark, "dark"),
        (libadwaita::ColorScheme::ForceLight, "light"),
    ] {
        libadwaita::StyleManager::default().set_color_scheme(scheme);
        settle();
        // Switching the scheme recomputes this from the configured wallpaper.
        shell.add_css_class("line-wallpaper-active");
        settle();
        screenshot(&state.window, &root.join(format!("reaction-{name}.png")));
    }
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    println!("Composer emoji screenshots are in {}", root.display());
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_emoji_bubbles_wrap_only_when_full() {
    const KEY: &str = "5ac1bfd5040ab15980c9b435_001";
    let (state, root) = fixture_state("emoji-bubble");
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    set_msg_state(&state, "list", None);
    let picture = root.join("emoji.png");
    image::RgbaImage::from_pixel(60, 60, image::Rgba([250, 200, 40, 255]))
        .save(&picture)
        .unwrap();
    let texts = [
        "hi * test",
        "* ok",
        "ok *",
        "*",
        "***",
        "Đỡ tốn token hẳn *",
        "nó sẽ bỏ hết mấy cái tool đi * nhé",
        "@Friend * xem cái này",
        "nó sẽ bỏ hết mấy cái tool đi * nhé, đỡ tốn token hẳn * nên chắc là dùng được lâu hơn",
    ];
    state.window.set_default_size(940, 900);
    state.window.present();
    settle();
    let mut wrapped = Vec::new();
    for (round, font) in [
        ("", 1.0),
        ("", 1.3),
        ("Noto Serif", 1.0),
        ("monospace", 1.15),
    ]
    .into_iter()
    .enumerate()
    {
        super::super::theme::apply_font(font.0, font.1);
        settle();
        for (index, text) in texts.iter().enumerate() {
            let id = 100 * (round + 1) + index;
            let mut message = message(id as u32);
            message.text = text.replace('*', "(m)");
            let mut offset = 0;
            for ch in text.chars() {
                if ch == '*' {
                    message.emojis.push(crate::protocol::LineEmoji {
                        start: offset,
                        end: offset + 3,
                        key: KEY.into(),
                    });
                    offset += 3;
                } else {
                    offset += 1;
                }
            }
            if text.starts_with('@') {
                message.mentions.push(crate::protocol::Mention {
                    start: 0,
                    end: 7,
                    mid: "u-friend".into(),
                    all: false,
                    emoji: None,
                });
            }
            append_message(&state, &message, false);
        }
        settle();
        // The first round shows the bubbles before the picture has loaded.
        emojis::ready(&state, KEY.into(), picture.to_string_lossy().into_owned());
        settle();
        let mut long_seen = false;
        for bottom in [false, true] {
            let adjustment = state.message_scroll.vadjustment();
            adjustment.set_value(if bottom { adjustment.upper() } else { 0.0 });
            settle();
            // Bubbles of earlier rounds must follow the new font too.
            for (index, text) in texts
                .iter()
                .cycle()
                .take(texts.len() * (round + 1))
                .enumerate()
            {
                let round = index / texts.len();
                let index = index % texts.len();
                let row =
                    state.message_rows.borrow()[&(100 * (round + 1) + index).to_string()].clone();
                let view = find(row.upcast_ref(), &|w| w.has_css_class("line-emoji-text"))
                    .unwrap()
                    .downcast::<gtk::TextView>()
                    .unwrap();
                if !view.is_mapped() {
                    continue;
                }
                // One line of text and one 28 px picture, without space below.
                let end = view.iter_location(&view.buffer().end_iter());
                let lines = 1 + end.y() / 28;
                let spare = view.height() - end.y() - end.height();
                long_seen |= text.chars().count() > 60;
                println!(
                    "{font:?} {text}: {lines} lines, {}x{} spare={spare}",
                    view.width(),
                    view.height()
                );
                let long = text.chars().count() > 60;
                if (end.y() > 20) != long || !(0..=6).contains(&spare) {
                    wrapped.push(format!("{font:?} {text}"));
                }
            }
            let place = if bottom { "bottom" } else { "top" };
            screenshot(
                &state.window,
                &root.join(format!("bubbles-{round}-{place}.png")),
            );
        }
        assert!(long_seen);
    }
    println!("Emoji bubble screenshots are in {}", root.display());
    assert!(wrapped.is_empty(), "wrong bubble size: {wrapped:#?}");
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}
