use super::*;
use std::time::{Duration, Instant};

#[test]
fn pack_folder_only_contains_available_stickers_from_that_pack() {
    let data = tempfile::tempdir().unwrap();
    let still = data.path().join("still.png");
    let animated = data.path().join("animated.gif");
    let unrelated = data.path().join("another-pack.png");
    for path in [&still, &animated, &unrelated] {
        std::fs::write(path, b"sticker image").unwrap();
    }
    let item = |path: PathBuf| StickerItem {
        image_path: Some(path.to_str().unwrap().into()),
        ..StickerItem::default()
    };
    let mut pack = StickerPack {
        stickers: vec![
            item(still.clone()),
            item(data.path().join("missing.png")),
            item(animated.clone()),
            StickerItem::default(),
        ],
        ..StickerPack::default()
    };
    let folder = create_pack_folder(data.path(), &pack).unwrap();
    assert_eq!(folder.path().read_dir().unwrap().count(), 2);
    assert_eq!(
        std::fs::read_link(folder.path().join("0001.png")).unwrap(),
        still.canonicalize().unwrap()
    );
    assert_eq!(
        std::fs::read_link(folder.path().join("0003.gif")).unwrap(),
        animated.canonicalize().unwrap()
    );

    pack.stickers.remove(0);
    let refreshed = create_pack_folder(data.path(), &pack).unwrap();
    assert_eq!(refreshed.path().read_dir().unwrap().count(), 1);
    drop(folder);
    assert!(still.is_file());
    assert!(unrelated.is_file());

    pack.stickers.retain(|sticker| sticker.image_path.is_none());
    assert_eq!(
        create_pack_folder(data.path(), &pack).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
}

fn settle() {
    let context = glib::MainContext::default();
    let end = Instant::now() + Duration::from_millis(400);
    while Instant::now() < end {
        while context.pending() && Instant::now() < end {
            context.iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn descendants(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    fn visit(widget: &gtk::Widget, all: &mut Vec<gtk::Widget>) {
        all.push(widget.clone());
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            visit(&current, all);
        }
    }
    let mut all = Vec::new();
    visit(widget.as_ref(), &mut all);
    all
}

fn button(widget: &impl IsA<gtk::Widget>, text: &str) -> gtk::Button {
    descendants(widget)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some(text))
        .unwrap_or_else(|| panic!("missing button: {text}"))
}

fn context_menu(widget: &impl IsA<gtk::Widget>) -> gtk::PopoverMenu {
    assert!(
        widget.as_ref().is_mapped(),
        "sticker is unmapped before Shift+F10"
    );
    let controllers = widget.observe_controllers();
    let keys = (0..controllers.n_items())
        .filter_map(|i| {
            controllers
                .item(i)?
                .downcast::<gtk::EventControllerKey>()
                .ok()
        })
        .next()
        .unwrap();
    assert!(keys.emit_by_name::<bool>(
        "key-pressed",
        &[&gdk::Key::F10, &0u32, &gdk::ModifierType::SHIFT_MASK],
    ));
    settle();
    descendants(widget)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::PopoverMenu>().ok())
        .find(WidgetExt::is_mapped)
        .unwrap_or_else(|| {
            panic!(
                "no mapped context menu after Shift+F10, sticker mapped: {}",
                widget.as_ref().is_mapped()
            )
        })
}

fn has_tooltip(widget: &impl IsA<gtk::Widget>, text: &str) -> bool {
    descendants(widget)
        .into_iter()
        .any(|w| w.tooltip_text().is_some_and(|tip| tip.contains(text)))
}

fn menu_button_by_tooltip(widget: &impl IsA<gtk::Widget>, text: &str) -> gtk::MenuButton {
    descendants(widget)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::MenuButton>().ok())
        .find(|button| button.tooltip_text().as_deref() == Some(text))
        .unwrap_or_else(|| panic!("missing menu button: {text}"))
}

fn has_label(widget: &impl IsA<gtk::Widget>, text: &str) -> bool {
    descendants(widget)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .any(|label| label.text() == text && label.is_visible())
}

fn open_preview(tile: &gtk::Button) -> gtk::Popover {
    assert!(tile.grab_focus());
    let menu = context_menu(tile);
    assert!(has_label(&menu, "Sticker preview"));
    menu.activate_action("sticker-library.preview", None)
        .unwrap();
    settle();
    let preview = descendants(tile)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Popover>().ok())
        .find(|preview| preview.is_mapped() && !preview.is::<gtk::PopoverMenu>())
        .unwrap();
    assert!(button(&preview, "Done").has_focus());
    assert!(descendants(&preview).into_iter().any(|widget| {
        widget
            .downcast::<gtk::Picture>()
            .is_ok_and(|picture| picture.paintable().is_some())
    }));
    preview
}

fn screenshot(widget: &impl IsA<gtk::Widget>, path: &std::path::Path) {
    settle();
    let widget = widget.as_ref();
    assert!(widget.width() > 0 && widget.height() > 0);
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    // A theme change can invalidate the paintable until the next rendered frame.
    let end = Instant::now() + Duration::from_secs(2);
    let node = loop {
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, widget.width() as f64, widget.height() as f64);
        if let Some(node) = snapshot.to_node() {
            break node;
        }
        assert!(Instant::now() < end, "widget did not render");
        widget.queue_draw();
        settle();
    };
    let renderer = gtk::gsk::CairoRenderer::new();
    renderer.realize(None::<&gdk::Surface>).unwrap();
    let texture = renderer.render_texture(&node, None);
    texture.save_to_png(path).unwrap();
    renderer.unrealize();
}

/// Run manually in a private D-Bus session with isolated XDG directories.
#[test]
#[ignore = "requires a desktop display; uses a fixture sidecar and no LINE account"]
fn fixture_picker_and_import_dialogs() {
    libadwaita::init().unwrap();
    let root = std::env::temp_dir().join(format!("linegtk-sticker-ui-{}", std::process::id()));
    let protocol = root.join("protocol");
    let data = root.join("data");
    std::fs::create_dir_all(&protocol).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::os::unix::fs::symlink(assets, root.join("assets")).unwrap();
    let cfg = AppConfig {
        language: "en".into(),
        theme: "light".into(),
        tray_enabled: false,
        close_to_tray: false,
        ..AppConfig::default()
    };
    cfg.save(&data);
    let image = root.join("personal.png");
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 96, 96).unwrap();
    let cr = cairo::Context::new(&surface).unwrap();
    cr.set_source_rgb(0.03, 0.76, 0.38);
    cr.arc(48., 48., 40., 0., std::f64::consts::TAU);
    cr.fill().unwrap();
    cr.set_source_rgb(0.05, 0.12, 0.08);
    for x in [33., 63.] {
        cr.arc(x, 38., 4., 0., std::f64::consts::TAU);
        cr.fill().unwrap();
    }
    cr.set_line_width(4.);
    cr.arc(48., 48., 23., 0.2, 2.94);
    cr.stroke().unwrap();
    surface
        .write_to_png(&mut std::fs::File::create(&image).unwrap())
        .unwrap();
    let animation = root.join("animated.png");
    let gif = root.join("animated.gif");
    let first = image::open(&image).unwrap().into_rgba8();
    let mut second = first.clone();
    for pixel in second.pixels_mut() {
        if pixel[1] > pixel[0].saturating_mul(3) {
            pixel[0] = 50;
            pixel[1] = 90;
            pixel[2] = 240;
        }
    }
    let mut encoder = png::Encoder::new(std::fs::File::create(&animation).unwrap(), 96, 96);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_animated(2, 0).unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.set_frame_delay(1, 5).unwrap();
    writer.write_image_data(first.as_raw()).unwrap();
    writer.write_image_data(second.as_raw()).unwrap();
    writer.finish().unwrap();
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap());
    encoder
        .set_repeat(image::codecs::gif::Repeat::Infinite)
        .unwrap();
    for frame in [first, second] {
        encoder
            .encode_frame(image::Frame::from_parts(
                frame,
                0,
                0,
                image::Delay::from_numer_denom_ms(200, 1),
            ))
            .unwrap();
    }
    drop(encoder);
    let script = format!(
        r#"#!/usr/bin/env python3
import json,sys
image={image:?}
animation={animation:?}
gif={gif:?}
log=image+".requests"
imports=0
for line in sys.stdin:
    r=json.loads(line); m=r['method']; p=r.get('params') or {{}}
    with open(log,'a') as out: out.write(json.dumps(r)+'\n')
    if m == 'fixture_exit': break
    if m == 'inspect_sticker_pngs':
        result={{'accountMid':'u-fixture','files':[{{'index':i,'valid':True,'digest':'fixture','previewPath':image}} for i in range(len(p['paths']))]}}
    elif m == 'prepare_sticker_image':
        animated='animated' in p.get('optionKey','')
        result={{'accountMid':'u-fixture','path':gif if animated else image,'animated':animated,'originalBytes':1024,'optimizedBytes':512,'options':p.get('options') or {{'maxDimension':0,'fps':15,'colors':128}}}}
    elif m == 'prepare_sticker_pack_images':
        assert p == {{'packId':'store-2'}}
        result={{'accountMid':'u-fixture','stickers':[{{'imagePath':gif}}]}}
    elif m == 'set_sticker_optimization':
        result={{'accountMid':'u-fixture'}}
    elif m == 'import_sticker_pngs':
        imports+=1
        if imports == 1:
            result={{'accountMid':'u-fixture','added':1,'errors':[{{'index':1,'error':'sticker_png_unreadable'}}],
                     'packs':[{{'id':'new-local','name':p['name'],'source':'local_png'}}]}}
        elif imports == 2:
            print(json.dumps({{'id':r['id'],'ok':False,'error':'sticker_import_unavailable'}}),flush=True)
            continue
        else:
            result={{'accountMid':'u-fixture','added':len(p['paths']),'errors':[]}}
    elif m == 'preview_sticker_pack':
        result={{'accountMid':'u-fixture','packageId':'2','name':'A creator’s sticker pack','count':40,'previews':[image]*4}}
    elif m == 'sticker_owned_pack':
        result={{'id':'2','name':'Owned creator pack','stickers':[{{'stickerId':'10','packageId':'2','imagePath':image}}]}}
    else: result={{}}
    print(json.dumps({{'id':r['id'],'ok':True,'result':result}}),flush=True)
"#,
        image = image.to_string_lossy(),
        animation = animation.to_string_lossy(),
        gif = gif.to_string_lossy()
    );
    let binary = protocol.join("line-gtk-protocol");
    std::fs::write(&binary, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let app = Application::builder()
        .application_id("dev.linegtk.StickerFixture")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let state = crate::ui::build_ui(&app, root.clone(), data.clone(), false).unwrap();
    *state.self_mid.borrow_mut() = Some("u-fixture".into());
    *state.current_chat.borrow_mut() = Some("c-fixture".into());
    *state.session_ready.borrow_mut() = true;
    state.stack.set_visible_child_name("shell");
    state.conversation.set_visible(true);
    settle();
    let local: Vec<Value> = (0..61).map(|i| json!({ "stickerId": format!("item-{i}"), "packageId": "personal", "imagePath": image.to_string_lossy(), "optionKey": format!("fixture/personal/{i}"), "personal": true })).collect();
    let packs = json!([
        {"id":"personal","name":"My PNGs","source":"local_png","imageOnly":true,"stickers":local},
        {"id":"store-2","name":"Downloaded creator pack","source":"line_store","imageOnly":true,"sourceUrl":"https://store.line.me/stickershop/product/2/en","importPack":"2","incomplete":true,"stickers":[
            {"stickerId":"10","packageId":"store-2","imagePath":animation.to_string_lossy(),"optionKey":"fixture/animated/10","animated":true,"optimization":{"maxDimension":128,"fps":10,"colors":32}},
            {"stickerId":"11","packageId":"store-2","error":"sticker_import_unavailable"}
        ]},
        {"id":"7","name":"Frequently used pack","lazy":true,"iconPath":image.to_string_lossy(),"stickers":[]},
        {"id":"2","name":"Owned creator pack","lazy":true,"stickers":[]}
    ]);
    fill(
        &state,
        &json!({"accountMid":"u-fixture","packs":packs,"ownedPackages":2}),
    );
    state.sticker_popover.popup();
    settle();
    let grid = descendants(&state.sticker_popover)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::FlowBox>().ok())
        .unwrap();
    let count = |g: &gtk::FlowBox| {
        let mut n = 0;
        let mut c = g.first_child();
        while let Some(w) = c {
            n += 1;
            c = w.next_sibling();
        }
        n
    };
    assert_eq!(count(&grid), 60);
    assert!(has_tooltip(
        &state.sticker_popover,
        &crate::i18n::t("sticker_library_send_hint")
    ));
    screenshot(&state.sticker_popover, &root.join("picker-light.png"));
    let next = button(&state.sticker_popover, "Next");
    assert!(next.grab_focus());
    next.emit_clicked();
    settle();
    let previous = button(&state.sticker_popover, "Previous");
    assert!(!next.is_sensitive() && previous.has_focus());
    let grid = descendants(&state.sticker_popover)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::FlowBox>().ok())
        .unwrap();
    assert_eq!(count(&grid), 1);
    let local_sticker = descendants(&grid)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.has_css_class("line-sticker-cell"))
        .unwrap();
    let menu = context_menu(&local_sticker);
    assert!(
        !descendants(&menu)
            .iter()
            .filter_map(|w| w.downcast_ref::<gtk::Label>())
            .any(|label| label.text() == "Show in folder")
    );
    menu.popdown();
    settle();
    let selector = descendants(&state.sticker_popover)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::DropDown>().ok())
        .unwrap();
    let model = selector.model().unwrap();
    let pack_names: Vec<_> = (0..model.n_items())
        .map(|index| {
            let choice = model
                .item(index)
                .and_downcast::<glib::BoxedAnyObject>()
                .unwrap();
            choice.borrow::<PackChoice>().name.clone()
        })
        .collect();
    assert!(selector.enables_search());
    assert_eq!(
        pack_names,
        [
            "My PNGs",
            "Downloaded creator pack",
            "Frequently used pack",
            "Owned creator pack",
        ]
    );
    let search_button = menu_button_by_tooltip(
        &state.sticker_popover,
        &crate::i18n::t("sticker_library_search_sets"),
    );
    search_button.popup();
    settle();
    selector.emit_activate();
    settle();
    let search = descendants(&selector)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::SearchEntry>().ok())
        .find(WidgetExt::is_mapped)
        .unwrap();
    let choices = descendants(&selector)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ListView>().ok())
        .find(WidgetExt::is_mapped)
        .unwrap();
    let pack_popover = search.ancestor(gtk::Popover::static_type()).unwrap();
    screenshot(&pack_popover, &root.join("pack-selector-light.png"));
    search.set_text("Downloaded");
    settle();
    assert_eq!(choices.model().unwrap().n_items(), 1);
    choices.emit_by_name::<()>("activate", &[&0u32]);
    settle();
    assert_eq!(selector.selected(), 1);
    assert!(
        !search_button.popover().unwrap().is_mapped(),
        "picking a set left the search list open"
    );
    assert!(has_label(&state.sticker_popover, "1 of 2 images available"));
    assert!(button(&state.sticker_popover, "Retry missing images").is_sensitive());
    selector.set_selected(0);
    settle();
    assert!(has_label(&state.sticker_popover, "2 / 2"));
    selector.set_selected(1);
    settle();
    let pack_menu = menu_button_by_tooltip(
        &state.sticker_popover,
        &crate::i18n::t("sticker_library_pack_actions"),
    );
    assert!(pack_menu.is_mapped());
    pack_menu.popup();
    settle();
    let menu = pack_menu
        .popover()
        .and_downcast::<gtk::PopoverMenu>()
        .unwrap();
    assert!(menu.is_mapped());
    let labels: Vec<_> = descendants(&menu)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    assert!(labels.iter().any(|l| l == "Retry missing images"));
    assert!(labels.iter().any(|l| l == "Rename"));
    assert!(labels.iter().any(|l| l == "Show in folder"));
    screenshot(&menu, &root.join("pack-context-menu-light.png"));
    menu.popdown();
    settle();
    let picture = descendants(&state.sticker_popover)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Picture>().ok())
        .find(|picture| {
            picture
                .parent()
                .is_some_and(|w| w.has_css_class("line-sticker-cell"))
        })
        .unwrap();
    let first = picture.paintable().unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while picture.paintable().as_ref() == Some(&first) && Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_ne!(
        picture.paintable().as_ref(),
        Some(&first),
        "grid preview must animate without hovering"
    );
    let send_gif = picture.parent().unwrap().downcast::<gtk::Button>().unwrap();
    let preview = open_preview(&send_gif);
    screenshot(&preview, &root.join("sticker-keyboard-preview-light.png"));
    button(&preview, "Done").emit_clicked();
    settle();
    assert!(!preview.is_mapped(), "Done left the preview open");
    assert!(state.sticker_popover.is_mapped(), "Done closed the picker");
    assert!(
        send_gif.has_focus(),
        "Done did not return focus to the original tile: {:?}",
        send_gif.root().and_then(|root| root.focus())
    );
    let menu = context_menu(&send_gif);
    let labels: Vec<_> = descendants(&menu)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    assert!(labels.iter().any(|l| l == "Optimize image"));
    assert!(labels.iter().any(|l| l == "Remove image"));
    assert!(labels.iter().any(|l| l == "Show in folder"));
    screenshot(&menu, &root.join("image-context-menu-light.png"));
    menu.popdown();
    settle();
    screenshot(&state.sticker_popover, &root.join("creator-pack-light.png"));
    selector.set_selected(3);
    settle();
    assert!(!pack_menu.is_mapped());
    assert!(
        has_tooltip(
            &state.sticker_popover,
            &crate::i18n::t("sticker_library_native")
        ),
        "native set type missing from the panel tooltip; selected={}",
        selector.selected()
    );
    let native = descendants(&state.sticker_popover)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| button.has_css_class("line-sticker-cell"))
        .unwrap();
    let preview = open_preview(&native);
    button(&preview, "Done").emit_clicked();
    settle();
    assert!(!preview.is_mapped() && native.has_focus());
    selector.set_selected(1);
    settle();
    let picture = descendants(&state.sticker_popover)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Picture>().ok())
        .find(|picture| {
            picture
                .parent()
                .is_some_and(|w| w.has_css_class("line-sticker-cell"))
        })
        .unwrap();
    picture
        .parent()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    settle();
    assert!(
        state
            .sticker_dialogs
            .borrow()
            .iter()
            .all(|d| d.upgrade().is_none_or(|d| d.parent().is_none()))
    );
    state.sticker_popover.popdown();
    store_dialog(&state);
    settle();
    let d = state
        .sticker_dialogs
        .borrow()
        .last()
        .unwrap()
        .upgrade()
        .unwrap();
    let entry = descendants(&d)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap();
    entry.set_text("2");
    button(&d, "Preview pack").emit_clicked();
    settle();
    assert!(button(&d, "Download").is_sensitive());
    screenshot(&d, &root.join("store-preview-light.png"));
    close(&state);
    settle();
    let second = root.join("second.png");
    std::fs::copy(&image, &second).unwrap();
    png_review(
        &state,
        vec![
            image.to_string_lossy().to_string(),
            second.to_string_lossy().to_string(),
        ],
        Rc::new(serde_json::from_value(packs.clone()).unwrap()),
        None,
    );
    settle();
    let d = state
        .sticker_dialogs
        .borrow()
        .last()
        .unwrap()
        .upgrade()
        .unwrap();
    let import = button(&d, "Import selected");
    assert!(!import.is_sensitive());
    assert!(has_label(&d, "Enter a pack name of 1–100 characters."));
    let destination = descendants(&d)
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::DropDown>().ok())
        .unwrap();
    let checks: Vec<_> = descendants(&d)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::CheckButton>().ok())
        .filter(|check| {
            check
                .label()
                .as_deref()
                .is_some_and(|label| label.ends_with(".png"))
        })
        .collect();
    assert_eq!(checks.len(), 2);
    destination.set_selected(1);
    assert!(import.is_sensitive());
    for check in &checks {
        check.set_active(false);
    }
    assert!(!import.is_sensitive());
    for check in &checks {
        check.set_active(true);
    }
    assert!(import.is_sensitive());
    destination.set_selected(0);
    assert!(!import.is_sensitive());
    let name = descendants(&d)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap();
    name.set_text(&"x".repeat(101));
    assert!(!import.is_sensitive());
    name.set_text("  My imported PNGs  ");
    assert!(import.is_sensitive());
    assert!(!has_label(&d, "Enter a pack name of 1–100 characters."));
    screenshot(&d, &root.join("png-review-light.png"));
    libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::ForceDark);
    screenshot(&d, &root.join("png-review-dark.png"));
    import.emit_clicked();
    assert!(!import.is_sensitive() && !destination.is_sensitive());
    settle();
    assert!(
        descendants(&d)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .any(|l| l.text().starts_with("Added 1 images.\nsecond.png:"))
    );
    assert!(!checks[0].is_active() && !checks[0].is_sensitive());
    assert!(checks[1].is_active() && import.is_sensitive());
    assert_eq!(destination.selected(), 2);
    import.emit_clicked();
    settle();
    assert!(checks[1].is_active() && import.is_sensitive());
    assert!(has_label(&d, &crate::i18n::t("sticker_import_unavailable")));
    import.emit_clicked();
    settle();
    assert!(!import.is_sensitive());
    let requests = std::fs::read_to_string(root.join("personal.png.requests")).unwrap();
    let imports: Vec<Value> = requests
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|r| r["method"] == "import_sticker_pngs")
        .collect();
    assert_eq!(imports.len(), 3);
    assert_eq!(imports[0]["params"]["name"], "My imported PNGs");
    assert_eq!(
        imports[0]["params"]["digests"],
        json!(["fixture", "fixture"])
    );
    for retry in &imports[1..] {
        assert_eq!(retry["params"]["packId"], "new-local");
        assert_eq!(retry["params"]["paths"], json!([second.to_string_lossy()]));
        assert_eq!(retry["params"]["digests"], json!(["fixture"]));
    }
    close(&state);
    settle();
    assert!(state.sticker_dialogs.borrow().is_empty());
    libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::ForceLight);
    let source = sticker_image_editor::Source {
        path: image.clone(),
        key: "fixture/personal/0".into(),
        personal: true,
        animated: false,
        optimized: false,
        optimization: json!({"maxDimension":0,"fps":15,"colors":128}),
    };
    optimize_dialog(&state, source);
    settle();
    let d = state
        .sticker_dialogs
        .borrow()
        .last()
        .unwrap()
        .upgrade()
        .unwrap();
    button(&d, "Preview optimized image").emit_clicked();
    settle();
    assert!(button(&d, "Save settings").is_sensitive());
    screenshot(&d, &root.join("optimize-static-light.png"));
    close(&state);
    settle();
    let source = sticker_image_editor::Source {
        path: animation,
        key: "fixture/animated/0".into(),
        personal: true,
        animated: true,
        optimized: false,
        optimization: json!({"maxDimension":0,"fps":15,"colors":128}),
    };
    optimize_dialog(&state, source);
    settle();
    let d = state
        .sticker_dialogs
        .borrow()
        .last()
        .unwrap()
        .upgrade()
        .unwrap();
    assert_eq!(
        descendants(&d)
            .iter()
            .filter(|w| w.is::<gtk::DropDown>())
            .count(),
        3
    );
    button(&d, "Small GIF").emit_clicked();
    settle();
    assert!(button(&d, "Send GIF").is_sensitive());
    screenshot(&d, &root.join("optimize-animation-light.png"));
    libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::ForceDark);
    screenshot(&d, &root.join("optimize-animation-dark.png"));
    button(&d, "Send GIF").emit_clicked();
    settle();
    let requests = std::fs::read_to_string(root.join("personal.png.requests")).unwrap();
    let previews: Vec<Value> = requests
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|r| r["method"] == "prepare_sticker_image")
        .collect();
    assert_eq!(
        previews.last().unwrap()["params"]["options"],
        json!({"maxDimension":128,"fps":10,"colors":32})
    );
    let sends: Vec<Value> = requests
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|r| r["method"] == "send_media")
        .collect();
    assert_eq!(sends.len(), 2);
    assert!(sends.iter().all(|r| r["params"]["oType"] == "gif"));
    assert!(
        !requests
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .any(|r| r["method"] == "send_sticker")
    );
    pack_menu
        .activate_action("sticker-library.show-folder", None)
        .unwrap();
    settle();
    let opened_pack = state.sticker_pack_folders.borrow()["store-2"]
        .path()
        .to_path_buf();
    assert_eq!(opened_pack.read_dir().unwrap().count(), 1);
    assert_eq!(
        std::fs::read_link(opened_pack.join("0001.gif")).unwrap(),
        gif.canonicalize().unwrap()
    );
    fill(
        &state,
        &json!({"accountMid":"u-fixture","packs":packs,"ownedPackages":2}),
    );
    state.sticker_popover.popup();
    descendants(&state.sticker_popover)
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::DropDown>().ok())
        .unwrap()
        .set_selected(1);
    settle();
    button(&state.sticker_popover, "Retry missing images").emit_clicked();
    settle();
    let requests = std::fs::read_to_string(root.join("personal.png.requests")).unwrap();
    assert!(requests.lines().any(|line| {
        serde_json::from_str::<Value>(line).is_ok_and(|request| {
            request["method"] == "import_sticker_pack" && request["params"]["link"] == "2"
        })
    }));
    settle();
    close(&state);
    settle();
    assert!(!opened_pack.exists());
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
    println!("GTK fixture screenshots: {}", root.display());
}
