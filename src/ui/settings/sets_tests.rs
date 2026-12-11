use super::*;
use crate::theme::{Background, Color};
use crate::ui::history::integration_tests::{fixture_state, message_json, screenshot, settle};
use crate::ui::*;
use std::path::Path;

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/themes/examples/sakura.linetheme"
);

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
fn click(window: &libadwaita::Window, name: &str) {
    named::<gtk::Button>(window, name).emit_clicked();
    settle();
}
fn dialog(window: &libadwaita::Window) -> Option<libadwaita::AlertDialog> {
    window.visible_dialog().and_downcast()
}
fn respond(window: &libadwaita::Window, response: &str) {
    let dialog = dialog(window).expect("a confirmation dialog");
    dialog.emit_by_name::<()>("response", &[&response]);
    dialog.force_close();
    settle();
}
fn status(window: &libadwaita::Window) -> gtk::Label {
    named(window, "sets-status")
}
fn wait(what: &str, done: impl Fn() -> bool) {
    for _ in 0..50 {
        if done() {
            return;
        }
        settle();
    }
    panic!("timed out waiting for {what}");
}
fn pictures() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots/theme-sets");
    std::fs::create_dir_all(&path).unwrap();
    path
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
fn color(value: &str) -> Option<Color> {
    Some(Color::parse(value).unwrap())
}
fn fixture(tag: &str) -> (AppState, PathBuf) {
    let (state, root) = fixture_state(tag);
    state.config.borrow_mut().language = "en".into();
    state.config.borrow_mut().theme = "light".into();
    state.config.borrow_mut().animations = false;
    apply_ui_language(&state);
    theme::backgrounds::configure(&state.data_dir);
    theme_icons::configure(&state.data_dir);
    theme::apply(&state.config.borrow());
    state.stack.set_visible_child_name("shell");
    *state.session_ready.borrow_mut() = true;
    let chat: ChatInfo = serde_json::from_value(
        serde_json::json!({"mid":"c-fixture","name":"Weekend plans","kind":"group"}),
    )
    .unwrap();
    apply_chats(&state, vec![chat], false);
    state.chat_title.set_label("Mina · Theme sets");
    apply_messages(
        &state,
        (1..=12)
            .map(|id| {
                let mut value = message_json(id);
                value["mine"] = serde_json::json!(id % 3 == 0);
                value["text"] =
                    serde_json::json!(format!("Message {id}: こんにちは / สวัสดี / Xin chào 👋"));
                serde_json::from_value(value).unwrap()
            })
            .collect(),
    );
    state.window.present();
    settle();
    (state, root)
}
type Opened = (libadwaita::Window, Rc<Gallery>, Rc<Cell<u32>>);
/// A narrow gallery, with a count of the "appearance changed" notifications.
fn gallery(state: &AppState, data_dir: PathBuf) -> Opened {
    let changes = Rc::new(Cell::new(0));
    let counter = changes.clone();
    let (window, weak) = build(&state.window, state.config.clone(), data_dir, move || {
        counter.set(counter.get() + 1)
    });
    window.set_default_size(420, 760);
    window.present();
    settle();
    (window, weak.upgrade().unwrap(), changes)
}
fn finish(state: AppState, root: PathBuf) {
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.close();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_sets_save_use_update_rename_delete() {
    let (state, root) = fixture("theme-sets");
    state.config.borrow_mut().custom_colors.light.text = color("#224466");
    theme::apply(&state.config.borrow());
    let (window, gallery_ref, changes) = gallery(&state, state.data_dir.clone());
    let data = state.data_dir.clone();
    assert!(find(&window, "sets-update").is_none());

    named::<libadwaita::EntryRow>(&window, "sets-name").set_text("Ocean");
    click(&window, "sets-save");
    let ocean = sets::list(&data).remove(0);
    assert_eq!(ocean.name, "Ocean");
    assert_eq!(state.config.borrow().theme_set_id, ocean.id);
    assert!(find(&window, &format!("sets-in-use-{}", ocean.id)).is_some());
    assert!(!named::<gtk::Button>(&window, "sets-update").is_sensitive());

    // Duplicating a preset leaves the appearance alone; using it is explicit.
    click(&window, "sets-duplicate-catppuccin-mocha");
    let copy = sets::list(&data)
        .into_iter()
        .find(|set| set.id != ocean.id)
        .unwrap();
    assert_eq!(copy.mode, Some(Mode::Dark));
    assert_eq!(rgba(&state.chat_title), "#224466");
    click(&window, &format!("sets-use-{}", copy.id));
    assert!(
        dialog(&window).is_none(),
        "Ocean already holds the current look"
    );
    assert_eq!(rgba(&state.chat_title), "#cdd6f4");
    assert!(libadwaita::StyleManager::default().is_dark());
    assert_eq!(changes.get(), 1);

    // An edit that no set holds needs confirmation before it is replaced.
    let mut colors = state.config.borrow().custom_colors.clone();
    colors.dark.text = color("#ffddaa");
    state
        .config
        .borrow_mut()
        .set_custom_colors(&data, colors)
        .unwrap();
    theme::apply(&state.config.borrow());
    gallery_ref.rebuild();
    settle();
    assert!(named::<gtk::Button>(&window, "sets-update").is_sensitive());
    click(&window, &format!("sets-use-{}", ocean.id));
    respond(&window, "cancel");
    assert_eq!(rgba(&state.chat_title), "#ffddaa");
    click(&window, "sets-update");
    assert_eq!(
        sets::load(&data, &copy.id).unwrap().look.colors.dark.text,
        color("#ffddaa")
    );
    let mut colors = state.config.borrow().custom_colors.clone();
    colors.dark.text = color("#aaffdd");
    state
        .config
        .borrow_mut()
        .set_custom_colors(&data, colors)
        .unwrap();
    gallery_ref.rebuild();
    click(&window, &format!("sets-use-{}", ocean.id));
    respond(&window, "replace");
    assert_eq!(state.config.borrow().theme_set_id, ocean.id);
    assert_eq!(state.config.borrow().personal_look(), ocean.look);

    // A failed save changes nothing and says so.
    let blocker = data.join(".settings.json.tmp");
    std::fs::create_dir(&blocker).unwrap();
    click(&window, &format!("sets-use-{}", copy.id));
    assert!(status(&window).has_css_class("error"));
    assert_eq!(state.config.borrow().theme_set_id, ocean.id);
    assert_eq!(rgba(&state.chat_title), "#224466");
    std::fs::remove_dir(&blocker).unwrap();

    click(&window, &format!("sets-rename-{}", ocean.id));
    let entry = dialog(&window)
        .unwrap()
        .extra_child()
        .and_downcast::<gtk::Entry>()
        .unwrap();
    entry.set_text("Deep ocean");
    respond(&window, "rename");
    assert_eq!(sets::load(&data, &ocean.id).unwrap().name, "Deep ocean");

    click(&window, &format!("sets-delete-{}", ocean.id));
    respond(&window, "cancel");
    assert_eq!(sets::list(&data).len(), 2);
    click(&window, &format!("sets-delete-{}", ocean.id));
    respond(&window, "delete");
    assert_eq!(sets::list(&data).len(), 1);
    assert_eq!(state.config.borrow().theme_set_id, "default");
    assert_eq!(rgba(&state.chat_title), "#224466", "appearance stays");

    // A preset keeps the personal colors; saving from it does not overwrite them.
    click(&window, "sets-use-catppuccin-latte");
    assert_eq!(rgba(&state.chat_title), "#4c4f69");
    click(&window, "sets-save");
    assert_eq!(state.config.borrow().theme_set_id, "catppuccin-latte");
    assert_eq!(
        state.config.borrow().custom_colors.light.text,
        color("#224466")
    );
    window.close();
    drop(gallery_ref);
    finish(state, root);
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_sets_export_import_fresh_directory_and_reset() {
    let (state, root) = fixture("theme-sets-packages");
    let pictures = pictures();
    let data = state.data_dir.clone();
    let built_in_title = rgba(&state.chat_title);
    let (window, gallery_ref, _) = gallery(&state, data.clone());
    gallery_ref.import_from(EXAMPLE.into());
    wait("example import", || !sets::list(&data).is_empty());
    settle();
    let set = sets::list(&data).remove(0);
    assert_eq!(set.name, "Sakura");
    assert_eq!(
        rgba(&state.chat_title),
        built_in_title,
        "import only installs"
    );

    click(&window, &format!("sets-use-{}", set.id));
    wait("wallpaper", theme::backgrounds::loaded);
    assert_eq!(set.mode, None);
    assert!(
        !named::<gtk::Button>(&window, "sets-update").is_sensitive(),
        "nothing to update right after using a set"
    );
    assert_eq!(rgba(&state.chat_title), "#3b2330");
    window.close();
    settle();
    screenshot(
        &state.window,
        &pictures.join("conversation-sakura-light.png"),
    );
    theme::apply_theme("dark");
    wait("dark wallpaper", theme::backgrounds::loaded);
    assert_eq!(rgba(&state.chat_title), "#f7e4ec");
    screenshot(
        &state.window,
        &pictures.join("conversation-sakura-dark.png"),
    );
    theme::apply_theme("light");
    wait("light wallpaper", theme::backgrounds::loaded);
    settle();
    let before = root.join("before.png");
    screenshot(&state.window, &before);

    let (window, gallery_ref_2, _) = gallery(&state, data.clone());
    drop(gallery_ref);
    let exported = root.join("exported.linetheme");
    gallery_ref_2.export_to(set.clone(), exported.clone());
    wait("export", || exported.exists());
    // The same file again is a conflict the user resolves.
    gallery_ref_2.import_from(exported.clone());
    wait("conflict dialog", || dialog(&window).is_some());
    respond(&window, "cancel");
    assert_eq!(sets::list(&data).len(), 1);
    gallery_ref_2.import_from(exported.clone());
    wait("conflict dialog", || dialog(&window).is_some());
    respond(&window, "copy");
    assert_eq!(sets::list(&data).len(), 2);
    gallery_ref_2.import_from(exported.clone());
    wait("conflict dialog", || dialog(&window).is_some());
    respond(&window, "replace");
    assert_eq!(sets::list(&data).len(), 2);

    let broken = root.join("broken.linetheme");
    std::fs::write(&broken, "{}").unwrap();
    gallery_ref_2.import_from(broken);
    wait("rejection", || status(&window).has_css_class("error"));
    assert_eq!(sets::list(&data).len(), 2);
    window.close();
    drop(gallery_ref_2);

    // A data directory that has never seen the theme.
    let fresh = root.join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    state.config.borrow_mut().reset_appearance(&fresh).unwrap();
    theme::backgrounds::configure(&fresh);
    theme_icons::configure(&fresh);
    state.config.borrow_mut().theme = "light".into();
    theme::apply(&state.config.borrow());
    settle();
    assert_eq!(rgba(&state.chat_title), built_in_title);
    let (window, gallery_ref, _) = gallery(&state, fresh.clone());
    gallery_ref.import_from(exported);
    wait("fresh import", || !sets::list(&fresh).is_empty());
    settle();
    let imported = sets::list(&fresh).remove(0);
    click(&window, &format!("sets-use-{}", imported.id));
    wait("imported wallpaper", theme::backgrounds::loaded);
    window.close();
    settle();
    let after = root.join("after.png");
    screenshot(&state.window, &after);
    // Leave out the rounded window corners and the fading overlay scrollbar.
    let pixels = |path: &Path| {
        let image = image::open(path).unwrap().to_rgb8();
        let (width, height) = image.dimensions();
        image::imageops::crop_imm(&image, 0, 16, width - 16, height - 32).to_image()
    };
    assert!(
        pixels(&before) == pixels(&after),
        "the imported theme must render like the original"
    );

    // Reset: the set still holds the look, so no confirmation is needed.
    let (window, gallery_reset, _) = gallery(&state, fresh.clone());
    drop(gallery_ref);
    click(&window, "sets-use-default");
    assert!(dialog(&window).is_none());
    assert_eq!(state.config.borrow().personal_look(), Look::default());
    assert_eq!(theme::backgrounds::active(), Background::Default);
    window.close();
    drop(gallery_reset);
    finish(state, root);
}

#[test]
#[ignore = "requires an isolated GTK display and fixture sidecar"]
fn fixture_theme_sets_narrow_translated_gallery() {
    let (state, root) = fixture("theme-sets-narrow");
    let pictures = pictures();
    let data = state.data_dir.clone();
    let staged = sets::stage(&data, Path::new(EXAMPLE)).unwrap();
    let mut sakura = sets::install(&data, staged, None).unwrap();
    sakura.name = "Sakura with a deliberately long name that must wrap".into();
    sakura.look.font = Font::Installed {
        family: "Uninstalled Example Family".into(),
    };
    sets::save(&data, &sakura).unwrap();
    state
        .config
        .borrow_mut()
        .use_theme_set(&data, &sakura)
        .unwrap();
    for (language, mode) in [
        ("en", "light"),
        ("vi", "dark"),
        ("th", "light"),
        ("ja", "dark"),
    ] {
        state.config.borrow_mut().language = language.into();
        state.config.borrow_mut().theme = mode.into();
        apply_ui_language(&state);
        theme::apply(&state.config.borrow());
        let (window, gallery_ref, _) = gallery(&state, data.clone());
        // Previews decode their wallpapers on a worker.
        settle();
        settle();
        assert!(window.width() <= 420, "{language}: {}", window.width());
        screenshot(
            &window,
            &pictures.join(format!("gallery-{language}-420.png")),
        );
        window.close();
        drop(gallery_ref);
    }
    finish(state, root);
}
