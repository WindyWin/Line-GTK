use super::*;
use crate::config::AppConfig;
use crate::theme::{Background, Color, Fit, Role, icons::Key, presets};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/themes/examples/sakura.linetheme"
);

/// A set using every component, with real files in `data_dir`.
fn full_look(data_dir: &Path) -> Look {
    let source = data_dir.join("source.png");
    image::RgbaImage::from_pixel(24, 16, image::Rgba([200, 90, 30, 255]))
        .save(&source)
        .unwrap();
    let wallpaper = backgrounds::import(data_dir, &source).unwrap();
    let icon = icons::import(data_dir, &source).unwrap();
    std::fs::remove_file(source).unwrap();
    let mut look = Look {
        font: Font::Installed {
            family: "Example Sans".into(),
        },
        ..Look::default()
    };
    look.colors.light.accent = Some(Color::parse("#aa3366").unwrap());
    look.colors.dark.text = Some(Color::parse("#eeddee").unwrap());
    look.backgrounds.light = Background::Image {
        asset: wallpaper,
        fit: Fit::Tile,
        dim: 20,
        blur: 12,
    };
    look.backgrounds.dark = Background::Solid {
        color: Color::parse("#221122").unwrap(),
    };
    look.backgrounds.dark_text_shadow = true;
    look.icons.0.insert(
        Key::Send,
        icons::Entry {
            asset: icon,
            rendering: icons::Rendering::FullColor,
        },
    );
    look
}
fn wallpaper_files(data_dir: &Path) -> usize {
    std::fs::read_dir(backgrounds::directory(data_dir)).map_or(0, |files| files.count())
}
fn package(data_dir: &Path, set: &ThemeSet) -> (PathBuf, Value) {
    let path = data_dir.join("exported.linetheme");
    export(data_dir, set, &path).unwrap();
    let value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    (path, value)
}

#[test]
fn create_rename_duplicate_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    assert!(list(data).is_empty());
    let look = full_look(data);
    let second = create(data, "  Zebra\n ", Some(Mode::Dark), look.clone()).unwrap();
    assert_eq!(second.name, "Zebra");
    let first = create(data, "apple", None, Look::default()).unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(list(data), [first.clone(), second.clone()]);
    assert!(create(data, " \t", None, Look::default()).is_err());
    assert!(rename(data, &first.id, "  ").is_err());
    let renamed = rename(data, &first.id, &"x".repeat(200)).unwrap();
    assert_eq!(renamed.name.chars().count(), MAX_NAME_CHARS);
    let copy = create(data, "Zebra copy", second.mode, second.look.clone()).unwrap();
    delete(data, &second.id).unwrap();
    assert_eq!(load(data, &copy.id).unwrap().look, look);
    assert!(load(data, &second.id).is_err());
    for id in ["default", "set-", "set-../x", "../set-x", presets::MOCHA_ID] {
        assert!(!valid_id(id), "{id}");
        assert!(delete(data, id).is_err());
    }
}

#[test]
fn damaged_sets_are_skipped_without_hiding_others() {
    let dir = tempfile::tempdir().unwrap();
    let good = create(dir.path(), "Good", None, Look::default()).unwrap();
    let folder = directory(dir.path());
    std::fs::write(folder.join("set-broken.json"), "{").unwrap();
    // A manifest cannot claim another file's identity.
    std::fs::copy(
        folder.join(format!("{}.json", good.id)),
        folder.join("set-impostor.json"),
    )
    .unwrap();
    assert_eq!(list(dir.path()), [good]);
}

#[test]
fn exported_package_installs_into_a_fresh_data_directory_unchanged() {
    let source = tempfile::tempdir().unwrap();
    let set = create(
        source.path(),
        "Travel",
        Some(Mode::Light),
        full_look(source.path()),
    )
    .unwrap();
    let (path, value) = package(source.path(), &set);
    let text = value.to_string();
    assert!(
        !text.contains(source.path().to_str().unwrap()),
        "no machine paths"
    );
    assert_eq!(value["assets"].as_object().unwrap().len(), 2);

    let target = tempfile::tempdir().unwrap();
    let staged = stage(target.path(), &path).unwrap();
    assert!(
        list(target.path()).is_empty(),
        "staging must not install anything"
    );
    let installed = install(target.path(), staged, None).unwrap();
    assert_eq!(
        (&installed.id, &installed.name, installed.mode),
        (&set.id, &set.name, set.mode)
    );
    assert_eq!(installed.look.colors, set.look.colors);
    assert_eq!(installed.look.font, set.look.font);
    assert_eq!(installed.look.backgrounds.dark, set.look.backgrounds.dark);
    let pixels = |root: &Path, set: &ThemeSet| {
        let wallpaper = set.look.wallpapers().next().unwrap();
        (
            backgrounds::load(root, wallpaper).unwrap().pixels,
            icons::load(root, &set.look.icons.0[&Key::Send].asset).unwrap(),
        )
    };
    assert_eq!(
        pixels(target.path(), &installed),
        pixels(source.path(), &set)
    );
    assert_eq!(list(target.path()), std::slice::from_ref(&installed));
    let leftovers: Vec<_> = std::fs::read_dir(target.path().join("themes"))
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|name| name.starts_with("staging-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Use, then reset: the built-in appearance returns and text scale stays.
    let mut config = AppConfig {
        font_scale: 1.2,
        ..AppConfig::default()
    };
    config.use_theme_set(target.path(), &installed).unwrap();
    let loaded = AppConfig::load(target.path());
    assert_eq!(loaded.personal_look(), installed.look);
    assert_eq!(
        (loaded.theme.as_str(), loaded.theme_set_id.as_str()),
        ("light", installed.id.as_str())
    );
    config.reset_appearance(target.path()).unwrap();
    let loaded = AppConfig::load(target.path());
    assert_eq!(loaded.personal_look(), Look::default());
    assert_eq!(loaded.theme_set_id, crate::theme::DEFAULT_THEME_ID);
    assert_eq!(loaded.font_scale, 1.2);
}

#[test]
fn conflicting_ids_replace_or_copy_and_keep_the_old_revision_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let original = create(data, "Original", None, full_look(data)).unwrap();
    let (path, _) = package(data, &original);

    let copy = install(data, stage(data, &path).unwrap(), Some("Second")).unwrap();
    assert_ne!(copy.id, original.id);
    assert_eq!(list(data).len(), 2);
    assert_eq!(load(data, &original.id).unwrap(), original);

    // A directory where the manifest belongs makes the final rename fail.
    let manifest = directory(data).join(format!("{}.json", original.id));
    let saved = std::fs::read(&manifest).unwrap();
    std::fs::remove_file(&manifest).unwrap();
    std::fs::create_dir(&manifest).unwrap();
    let before = wallpaper_files(data);
    assert!(install(data, stage(data, &path).unwrap(), None).is_err());
    assert_eq!(wallpaper_files(data), before, "roll back published files");
    std::fs::remove_dir(&manifest).unwrap();
    std::fs::write(&manifest, saved).unwrap();

    rename(data, &original.id, "Renamed locally").unwrap();
    let replaced = install(data, stage(data, &path).unwrap(), None).unwrap();
    assert_eq!(replaced.id, original.id);
    assert_eq!(load(data, &original.id).unwrap().name, "Original");
    // The files of the previous revision stay until a sweep finds them unused.
    for name in original.look.wallpapers() {
        assert!(backgrounds::load(data, name).is_ok());
    }
}

#[test]
fn hostile_and_unsupported_packages_install_nothing() {
    let source = tempfile::tempdir().unwrap();
    let set = create(source.path(), "Base", None, full_look(source.path())).unwrap();
    let (_, valid) = package(source.path(), &set);
    let wallpaper = set.look.wallpapers().next().unwrap().to_string();
    let target = tempfile::tempdir().unwrap();
    let path = target.path().join("bad.linetheme");
    let check = |edit: &dyn Fn(&mut Value)| {
        let mut value = valid.clone();
        edit(&mut value);
        std::fs::write(&path, value.to_string()).unwrap();
        let error = stage(target.path(), &path).expect_err(&value.to_string()[..200]);
        assert!(list(target.path()).is_empty());
        assert_eq!(wallpaper_files(target.path()), 0);
        error
    };
    assert!(check(&|v| v["schema_version"] = 2.into()).is::<NewerVersion>());
    check(&|v| v["schema_version"] = 0.into());
    check(&|v| v["format"] = "other".into());
    for id in ["../../settings", "default", "catppuccin-mocha"] {
        check(&|v| v["id"] = id.into());
    }
    check(&|v| v["name"] = "  ".into());
    for reference in [
        "../../settings.json",
        "/etc/passwd",
        "https://example.com/a.png",
        "wallpaper-../x.png",
    ] {
        check(&|v| v["backgrounds"]["light"]["asset"] = reference.into());
        check(&|v| v["icons"]["send"]["asset"] = reference.into());
    }
    check(&|v| v["font"] = serde_json::json!({"selection":"installed","family":"a\nb"}));
    check(&|v| v["assets"] = serde_json::json!({}));
    check(&|v| v["assets"][&wallpaper] = "bm90IGFuIGltYWdl".into());
    check(&|v| {
        v["assets"][&wallpaper] = "A".repeat(17 * 1024 * 1024).into();
    });
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_PACKAGE_BYTES + 1)
        .unwrap();
    assert!(stage(target.path(), &path).is_err());
    #[cfg(unix)]
    {
        let (real, _) = package(source.path(), &set);
        let link = target.path().join("link.linetheme");
        std::os::unix::fs::symlink(real, &link).unwrap();
        assert!(stage(target.path(), &link).is_err());
    }
}

#[test]
fn export_fails_when_a_file_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let set = create(dir.path(), "Broken", None, full_look(dir.path())).unwrap();
    let wallpaper = set.look.wallpapers().next().unwrap();
    std::fs::remove_file(backgrounds::asset_path(dir.path(), wallpaper).unwrap()).unwrap();
    let destination = dir.path().join("out.linetheme");
    assert!(export(dir.path(), &set, &destination).is_err());
    assert!(!destination.exists());
}

#[test]
fn sweep_keeps_files_used_by_settings_or_sets() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let in_set = full_look(data);
    let in_settings = full_look(data);
    let unused = full_look(data);
    let set = create(data, "Kept", None, in_set.clone()).unwrap();
    // Without readable settings nothing is provably unused.
    assert_eq!(sweep(data, Duration::ZERO), 0);
    let mut config = AppConfig::default();
    config
        .set_chat_backgrounds(data, in_settings.backgrounds.clone())
        .unwrap();
    config
        .set_custom_icons(data, in_settings.icons.clone())
        .unwrap();
    assert_eq!(
        sweep(data, Duration::from_secs(3600)),
        0,
        "recent files stay"
    );
    let broken = directory(data).join("set-broken.json");
    std::fs::write(&broken, "{").unwrap();
    assert_eq!(sweep(data, Duration::ZERO), 0, "unreadable set");
    std::fs::remove_file(broken).unwrap();
    assert_eq!(sweep(data, Duration::ZERO), 2);
    for look in [&in_set, &in_settings] {
        assert!(backgrounds::load(data, look.wallpapers().next().unwrap()).is_ok());
        assert!(icons::load(data, &look.icons.0[&Key::Send].asset).is_ok());
    }
    assert!(backgrounds::load(data, unused.wallpapers().next().unwrap()).is_err());
    delete(data, &set.id).unwrap();
    assert_eq!(sweep(data, Duration::ZERO), 2);
}

#[test]
fn using_and_saving_sets_keeps_presets_and_failed_saves_intact() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let mut config = AppConfig::default();
    config.custom_colors.light.text = Some(Color::parse("#111111").unwrap());
    config
        .set_theme_selection(data, presets::Selection::Mocha)
        .unwrap();
    let (mode, visible) = config.visible_look();
    assert_eq!(mode, Some(Mode::Dark));
    assert_eq!(
        &visible.colors.dark,
        presets::palette(presets::MOCHA_ID).unwrap()
    );
    assert_eq!(visible.colors.light, config.custom_colors.light);
    assert!(config.personal_look().colors.dark.is_empty());

    let set = create(data, "From Mocha", mode, visible).unwrap();
    let before = config.personal_look();
    std::fs::create_dir(data.join(".settings.json.tmp")).unwrap();
    assert!(config.use_theme_set(data, &set).is_err());
    assert!(config.reset_appearance(data).is_err());
    assert!(config.set_theme_set_id(data, &set.id).is_err());
    assert_eq!(config.personal_look(), before);
    assert_eq!(config.theme_set_id, presets::MOCHA_ID);
    std::fs::remove_dir(data.join(".settings.json.tmp")).unwrap();

    config.use_theme_set(data, &set).unwrap();
    assert_eq!(config.theme_set_id, set.id);
    // Changing the mode or editing colors stays on the set without changing it.
    config
        .set_theme_selection(data, presets::Selection::Light)
        .unwrap();
    assert_eq!(config.theme_set_id, set.id);
    let mut colors = config.custom_colors.clone();
    colors.dark.link = Some(Color::parse("#00ff00").unwrap());
    config.set_custom_colors(data, colors).unwrap();
    assert_eq!(config.theme_set_id, set.id);
    assert_eq!(load(data, &set.id).unwrap(), set);
    config
        .set_theme_selection(data, presets::Selection::Latte)
        .unwrap();
    assert_eq!(config.theme_set_id, presets::LATTE_ID);
}

#[test]
fn example_package_imports_with_readable_light_and_dark_variants() {
    let dir = tempfile::tempdir().unwrap();
    let set = install(
        dir.path(),
        stage(dir.path(), Path::new(EXAMPLE)).unwrap(),
        None,
    )
    .unwrap();
    for dark in [false, true] {
        let palette = set.look.colors.variant(dark);
        assert!(
            Role::ALL.iter().all(|role| palette.get(*role).is_some()),
            "every role set"
        );
        for (foreground, background) in [
            (palette.text, palette.window),
            (palette.text, palette.conversation),
            (palette.secondary, palette.window),
            (palette.on_incoming, palette.incoming),
            (palette.on_outgoing, palette.outgoing),
            (palette.on_accent, palette.accent),
            (palette.on_selection, palette.selection),
            (palette.on_active_row, palette.active_row),
        ] {
            let ratio = foreground.unwrap().contrast(background.unwrap());
            assert!(
                ratio >= 4.5,
                "dark={dark}: {foreground:?} on {background:?} = {ratio:.2}"
            );
        }
        assert!(matches!(
            set.look.backgrounds.variant(dark),
            Background::Image { .. }
        ));
    }
}
