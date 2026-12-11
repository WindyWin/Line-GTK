use super::*;
use crate::ui::history::integration_tests::{fixture_state, screenshot, settle};

#[test]
fn only_a_real_change_is_saved() {
    assert_eq!(field_change(Field::Name, "An", " An "), None);
    assert_eq!(field_change(Field::Name, "An", "  "), None);
    assert_eq!(field_change(Field::Name, "An", &"x".repeat(21)), None);
    assert_eq!(
        field_change(Field::Name, "An", " Bình "),
        Some(json!({ "displayName": "Bình" }))
    );
    // Clearing the status message is a change of its own.
    assert_eq!(
        field_change(Field::Status, "hello", ""),
        Some(json!({ "statusMessage": "" }))
    );
    assert_eq!(field_change(Field::Status, "", &"x".repeat(501)), None);
}

/// Answer the waiting profile request for `method`, as the sidecar would.
fn answer(state: &AppState, method: &str, result: Value) {
    let (id, request) = state
        .pending
        .borrow()
        .iter()
        .find_map(|(id, pending)| match pending {
            Pending::MyProfile(request) if request.method == method => Some((*id, request.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {method} request is waiting"));
    state.pending.borrow_mut().remove(&id);
    response(state, &request, true, &result, None);
    settle();
}

/// A short video encoded like the sidecar's output.
fn make_clip(path: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=s=640x640:r=30:d=2")
        .args([
            "-c:v",
            "libx264",
            "-profile:v",
            "main",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
}

/// Whether the picture changes frame while the main loop runs.
fn moves(picture: &gtk::Picture) -> bool {
    let before = picture.paintable();
    settle();
    picture.paintable() != before
}

/// The named picture, once it is playing a video.
fn playing(state: &AppState, name: &str) -> gtk::Picture {
    let picture = find(state.window.upcast_ref(), &|widget| {
        widget.widget_name() == name
    })
    .and_downcast::<gtk::Picture>()
    .unwrap_or_else(|| panic!("no picture {name}"));
    for _ in 0..12 {
        // A still arriving changes the picture once; a video keeps on.
        if picture.is_mapped() && moves(&picture) && moves(&picture) {
            return picture;
        }
        settle();
    }
    panic!("{name} is not playing");
}

fn portrait(still: &gtk::Picture) -> Portrait {
    Portrait {
        still: still.downgrade(),
        video: Default::default(),
    }
}

fn named(state: &AppState, name: &str) -> gtk::Button {
    find(state.window.upcast_ref(), &|widget| {
        widget.widget_name() == name
    })
    .and_downcast()
    .unwrap_or_else(|| panic!("no widget {name}"))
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

/// The newest mapped button with this label; dialogs stack above the window.
fn button(state: &AppState, key: &str) -> gtk::Button {
    let text = t(key);
    find(state.window.upcast_ref(), &|widget| {
        widget
            .downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.is_mapped() && button.label().as_deref() == Some(&text))
    })
    .unwrap_or_else(|| panic!("no button {key}"))
    .downcast()
    .unwrap()
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_profile_editor_saves_and_previews_a_new_picture() {
    let (state, root) = fixture_state("my-profile");
    *state.session_ready.borrow_mut() = true;
    *state.self_display_name.borrow_mut() = "Lan Anh".into();
    state.stack.set_visible_child_name("shell");
    state.window.set_default_size(900, 760);
    state.window.present();
    settle();

    let wash = root.join("cover.png");
    let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 270, 480).unwrap();
    image.fill(0x7fb7e6ff);
    image.savev(&wash, "png", &[]).unwrap();

    state.profile_button.emit_clicked();
    settle();
    let name = named(&state, "my_profile_edit_name");
    let status = named(&state, "my_profile_edit_status");
    // Nothing can be edited before the saved values are known.
    assert!(!name.is_sensitive() && !status.is_sensitive());
    answer(
        &state,
        "get_my_profile",
        json!({ "displayName": "Lan Anh", "statusMessage": "Đang bận" }),
    );
    assert!(name.is_sensitive() && status.is_sensitive());
    screenshot(&state.window, &root.join("profile-no-cover.png"));
    answer(&state, "get_my_cover", json!({ "coverPath": wash }));
    settle();
    screenshot(&state.window, &root.join("profile.png"));
    // A video picture plays on top of the still.
    let moving = root.join("avatar.mp4");
    make_clip(&moving);
    answer(
        &state,
        "get_my_avatar_video",
        json!({ "videoPath": moving }),
    );
    let avatar = playing(&state, "my_profile_avatar_video");
    screenshot(&state.window, &root.join("profile-video-avatar.png"));
    // So does a video cover, behind everything else.
    answer(&state, "get_my_cover_video", json!({ "videoPath": moving }));
    let backdrop = playing(&state, "my_profile_cover_video");
    screenshot(&state.window, &root.join("profile-video-cover.png"));
    // Looking at a video picture plays it larger, until that is closed.
    named(&state, "my_profile_view_picture").emit_clicked();
    settle();
    let large = playing(&state, "my_profile_view_media");
    screenshot(&state.window, &root.join("profile-view-video.png"));
    large
        .ancestor(libadwaita::Dialog::static_type())
        .and_downcast::<libadwaita::Dialog>()
        .unwrap()
        .force_close();
    for _ in 0..4 {
        settle();
    }
    assert!(!moves(&large));

    let menu = find(state.window.upcast_ref(), &|widget| {
        widget.has_css_class("line-profile-avatar")
    })
    .and_downcast::<gtk::MenuButton>()
    .unwrap();
    menu.popup();
    settle();
    let popover = menu.popover().unwrap();
    assert!(popover.is_mapped());
    // There is no picture yet, so there is nothing to look at.
    assert!(!named(&state, "my_profile_view_picture").is_visible());
    for key in [
        "my_profile_from_file",
        "my_profile_from_sticker",
        "my_profile_from_gif",
    ] {
        assert!(named(&state, key).is_mapped(), "{key}");
    }
    screenshot(&popover, &root.join("profile-menu.png"));
    menu.popdown();
    settle();

    name.emit_clicked();
    settle();
    let save = button(&state, "my_profile_save");
    assert!(!save.is_sensitive());
    let entry = find(state.window.upcast_ref(), &|widget| {
        widget
            .downcast_ref::<gtk::Entry>()
            .is_some_and(|entry| entry.is_mapped() && entry.text() == "Lan Anh")
    })
    .and_downcast::<gtk::Entry>()
    .unwrap();
    entry.set_text("Lan");
    assert!(save.is_sensitive());
    screenshot(&state.window, &root.join("profile-edit-name.png"));
    save.emit_clicked();
    answer(&state, "update_my_profile", json!({}));
    settle();
    assert_eq!(*state.self_display_name.borrow(), "Lan");
    assert!(!save.is_mapped());

    status.emit_clicked();
    settle();
    let text = find(state.window.upcast_ref(), &|widget| {
        widget.is::<gtk::TextView>()
            && widget.is_mapped()
            && widget.is_sensitive()
            && widget.ancestor(libadwaita::Dialog::static_type()).is_some()
    })
    .and_downcast::<gtk::TextView>()
    .unwrap();
    let save = button(&state, "my_profile_save");
    text.buffer().set_text("");
    assert!(save.is_sensitive());
    save.emit_clicked();
    answer(&state, "update_my_profile", json!({}));
    settle();
    screenshot(&state.window, &root.join("profile-saved.png"));

    let still = root.join("still.png");
    let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 640, 640).unwrap();
    image.fill(0x06c755ff);
    image.savev(&still, "png", &[]).unwrap();
    let editor = gtk::Picture::new();
    preview(
        &state,
        Source::File(still.clone()),
        false,
        portrait(&editor),
    );
    settle();
    let apply = button(&state, "my_profile_use");
    assert!(!apply.is_sensitive());
    answer(
        &state,
        "prepare_my_avatar",
        json!({
            "token": "prepared-1",
            "kind": "image",
            "imagePath": still,
            "videoPath": null,
            "sourceDurationMs": 20_000,
            "durationMs": 5_900,
        }),
    );
    assert!(apply.is_sensitive());
    // A long source offers a starting point.
    let scale = find(state.window.upcast_ref(), &|widget| {
        widget.is::<gtk::Scale>() && widget.is_mapped()
    })
    .unwrap()
    .downcast::<gtk::Scale>()
    .unwrap();
    assert!((scale.adjustment().upper() - 14.1).abs() < 0.001);
    screenshot(&state.window, &root.join("profile-preview.png"));

    // Moving it makes the old preview unusable until the new one arrives.
    scale.set_value(3.0);
    assert!(!apply.is_sensitive());
    std::thread::sleep(Duration::from_millis(450));
    settle();
    answer(
        &state,
        "prepare_my_avatar",
        json!({
            "token": "prepared-2",
            "kind": "image",
            "imagePath": still,
            "sourceDurationMs": 20_000,
        }),
    );
    apply.emit_clicked();
    assert!(!apply.is_sensitive());
    answer(&state, "set_my_avatar", json!({ "kind": "image" }));
    assert!(!apply.is_mapped());
    // Closing the profile stops its videos.
    assert!(moves(&avatar) && moves(&backdrop));
    sticker_library::close(&state);
    for _ in 0..4 {
        settle();
    }
    assert!(!moves(&avatar) && !moves(&backdrop));
    println!("screenshots in {}", root.display());
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}

fn waiting(state: &AppState) -> usize {
    state
        .pending
        .borrow()
        .values()
        .filter(|pending| matches!(pending, Pending::MyProfile(_)))
        .count()
}

fn sticker_cells(state: &AppState) -> Option<gtk::Button> {
    find(state.window.upcast_ref(), &|widget| {
        widget.is_mapped() && widget.has_css_class("line-sticker-cell")
    })
    .and_downcast()
}

#[test]
#[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
fn fixture_profile_picture_from_a_sticker_previews_as_video() {
    let (state, root) = fixture_state("my-profile-sticker");
    *state.session_ready.borrow_mut() = true;
    state.stack.set_visible_child_name("shell");
    state.window.set_default_size(900, 760);
    state.window.present();
    settle();

    let sticker = root.join("sticker.png");
    let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 200, 200).unwrap();
    image.fill(0xf5a623ff);
    image.savev(&sticker, "png", &[]).unwrap();
    let clip = root.join("clip.mp4");
    make_clip(&clip);

    let editor = gtk::Picture::new();
    sticker_chooser(&state, portrait(&editor));
    settle();
    let item = json!({ "stickerId": "1", "packageId": "mine", "imagePath": sticker });
    let saved = json!({ "id": "mine", "name": "Mèo", "imageOnly": true, "stickers": [item] });
    answer(
        &state,
        "list_sticker_library",
        json!({ "packs": [saved.clone()] }),
    );
    // Saved packs are usable while LINE's own packs are still loading.
    assert!(sticker_cells(&state).is_some());
    let owned = json!({ "id": "900", "name": "LINE", "lazy": true, "stickers": [] });
    answer(
        &state,
        "list_stickers",
        json!({ "packs": [saved, owned], "ownedPackages": [] }),
    );
    let selector = find(state.window.upcast_ref(), &|widget| {
        widget.is::<gtk::DropDown>() && widget.is_mapped()
    })
    .and_downcast::<gtk::DropDown>()
    .unwrap();
    selector.set_selected(1);
    settle();
    assert!(sticker_cells(&state).is_none());
    answer(
        &state,
        "sticker_owned_pack",
        json!({ "stickers": [{ "stickerId": "52002734", "packageId": "900", "imagePath": sticker }] }),
    );
    screenshot(&state.window, &root.join("profile-stickers.png"));

    sticker_cells(&state).unwrap().emit_clicked();
    settle();
    assert_eq!(waiting(&state), 1);
    answer(
        &state,
        "prepare_my_avatar",
        json!({
            "token": "prepared-video",
            "kind": "video",
            "imagePath": sticker,
            "videoPath": clip,
            "sourceDurationMs": 2_000,
            "durationMs": 2_000,
        }),
    );
    let shown = playing(&state, "my_profile_preview_media");
    assert!(button(&state, "my_profile_use").is_sensitive());
    screenshot(&state.window, &root.join("profile-video.png"));
    // Closing the preview stops the video.
    sticker_library::close(&state);
    for _ in 0..4 {
        settle();
    }
    assert!(!moves(&shown));
    println!("screenshots in {}", root.display());
    state.window.destroy();
    let _ = state.sidecar.request("fixture_exit", None);
}
