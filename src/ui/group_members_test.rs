use super::*;

fn ui() -> Ui {
    UI.with(|slot| slot.borrow().clone().unwrap())
}

fn menu_labels(state: &AppState) -> Vec<String> {
    let menu = state.conversation_menu.menu_model().unwrap();
    (0..menu.n_items())
        .filter_map(|index| menu.item_link(index, "section"))
        .flat_map(|section| {
            (0..section.n_items()).filter_map(move |index| {
                section
                    .item_attribute_value(index, "label", None)?
                    .get::<String>()
            })
        })
        .collect()
}

fn settle() {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(180);
    while std::time::Instant::now() < until {
        while glib::MainContext::default().pending() {
            glib::MainContext::default().iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn screenshot(window: &gtk::Window, name: &str) {
    let Some(directory) = std::env::var_os("LINE_GTK_SETTINGS_SCREENSHOTS") else {
        return;
    };
    settle();
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, window.width() as f64, window.height() as f64);
    let node = snapshot.to_node().expect("rendered settings");
    let texture = window.renderer().unwrap().render_texture(&node, None);
    std::fs::create_dir_all(&directory).unwrap();
    texture
        .save_to_png(PathBuf::from(directory).join(format!("{name}.png")))
        .unwrap();
}

#[test]
#[ignore = "requires a GTK display and isolated XDG directories; run with --ignored --test-threads=1"]
fn group_settings_picker_refresh_failure_and_stale_responses() {
    use std::os::unix::fs::PermissionsExt;
    libadwaita::init().unwrap();
    let root = std::env::temp_dir().join(format!("linegtk-group-settings-{}", std::process::id()));
    std::fs::create_dir_all(root.join("protocol")).unwrap();
    let sidecar = root.join("protocol/line-gtk-protocol");
    // Consume requests without connecting to LINE. Responses below are deterministic fixtures.
    std::fs::write(
        &sidecar,
        "#!/bin/sh\nwhile IFS= read -r request; do :; done\n",
    )
    .unwrap();
    std::fs::set_permissions(&sidecar, std::fs::Permissions::from_mode(0o700)).unwrap();
    let assets = root.join("assets");
    if !assets.exists() {
        std::os::unix::fs::symlink(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"),
            &assets,
        )
        .unwrap();
    }
    let config = AppConfig {
        language: "en".into(),
        tray_enabled: false,
        autostart: false,
        animations: false,
        ..AppConfig::default()
    };
    config.save(&root.join("data"));
    let app = Application::builder()
        .application_id("dev.linegtk.GroupSettingsTest")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>).unwrap();
    let state = super::super::build_ui(&app, root.clone(), root.join("data"), false).unwrap();
    assert_eq!(menu_labels(&state), ["Albums", "Keyboard Shortcuts"]);
    assert!(!state.message_search_btn.is_sensitive());
    *state.self_mid.borrow_mut() = Some("u-self".into());
    *state.session_ready.borrow_mut() = true;
    let chat: ChatInfo = serde_json::from_value(serde_json::json!({
        "mid": "c-group", "name": "Weekend plans", "kind": "group",
    }))
    .unwrap();
    let direct: ChatInfo = serde_json::from_value(serde_json::json!({
        "mid": "u-member", "name": "Jamie <&>", "kind": "friend",
    }))
    .unwrap();
    apply_chats(&state, vec![chat.clone(), direct], false);
    state.stack.set_visible_child_name("shell");
    state.window.present();
    prepare_chat_header(&state, &chat);

    assert!(
        state
            .conversation_menu
            .popover()
            .unwrap()
            .is::<gtk::PopoverMenu>()
    );
    assert_eq!(
        menu_labels(&state),
        [
            "Search messages",
            "Shared media",
            "Albums",
            "Members",
            "Conversation settings",
            "Keyboard Shortcuts"
        ]
    );
    gtk::prelude::WidgetExt::activate_action(
        &state.window,
        "win.current-conversation-settings",
        None,
    )
    .unwrap();
    let settings = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.title().as_deref() == Some("Conversation settings"))
        .unwrap();
    assert!(UI.with(|slot| slot.borrow().is_none()));
    let members_link = descendants(&settings)
        .into_iter()
        .filter_map(|widget| widget.downcast::<libadwaita::ActionRow>().ok())
        .find(|row| row.title() == "Members")
        .unwrap();
    libadwaita::prelude::ActionRowExt::activate(&members_link);
    assert_eq!(ui().pages.visible_child_name().as_deref(), Some("roster"));
    close();
    state.conversation_menu.popup();
    let popover = state.conversation_menu.popover().unwrap();
    let icons: Vec<_> = descendants(&popover)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Image>().ok())
        .filter(|image| image.is_visible())
        .filter_map(|image| image.icon_name())
        .collect();
    assert_eq!(
        icons,
        [
            "system-search-symbolic",
            "image-x-generic-symbolic",
            "view-grid-symbolic",
            "system-users-symbolic",
            "emblem-system-symbolic",
            "preferences-desktop-keyboard-shortcuts-symbolic"
        ]
    );
    let theme = gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&popover));
    assert!(icons.iter().all(|icon| theme.has_icon(icon)));
    gtk::prelude::WidgetExt::activate_action(&state.window, "win.current-group-members", None)
        .unwrap();
    let first_generation = ui().generation;

    let mut people = vec![
        serde_json::json!({"mid":"u-no-direct","name":"Lính"}),
        serde_json::json!({"mid":"u-member","name":"Jamie <&>"}),
        serde_json::json!({"mid":"u-self","name":"Alex"}),
    ];
    for index in 1..=36 {
        people.push(serde_json::json!({
            "mid": format!("u-roster-{index}"),
            "name": format!("Roster member {index:02}"),
        }));
    }
    let details = serde_json::json!({
        "chatMid": "c-group", "name": "Weekend plans", "members": people,
        "invitees": [{"mid":"u-pending","name":"Taylor"}],
    });
    let respond = |request, ok, result: &serde_json::Value| {
        response(
            &state,
            "u-self",
            "c-group",
            first_generation,
            request,
            ok,
            result,
        )
    };
    respond(Request::Details, true, &details);
    let roster = ui();
    assert_eq!(roster.member_tab.title().as_deref(), Some("Members (39)"));
    assert_eq!(roster.pending_tab.title().as_deref(), Some("Pending (1)"));
    assert!(menu_labels(&state).contains(&"Members (39)".to_string()));
    settle();
    assert!(
        gtk::prelude::GtkWindowExt::focus(&roster.window)
            .is_some_and(|focus| focus.is_ancestor(&roster.search))
    );

    // Someone outside the chat list: their picture arrives after the list, and
    // is still there when the list is built again.
    let picture = root.join("linh.png");
    let image = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 64, 64).unwrap();
    image.fill(0xd6336cff);
    image.savev(&picture, "png", &[]).unwrap();
    let shows_picture = |row: &libadwaita::ActionRow| {
        descendants(row)
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Picture>().ok())
            .any(|picture| picture.paintable().is_some())
    };
    assert!(!shows_picture(&person_at(&roster.members, 2)));
    let announce = || {
        handle_event(
            &state,
            crate::protocol::ProtocolEvent::AvatarReady {
                mid: "u-no-direct".into(),
                avatar_path: picture.to_string_lossy().into_owned(),
            },
        );
        settle();
    };
    announce();
    assert!(shows_picture(&person_at(&roster.members, 2)));
    screenshot(&roster.window, "members-pictures");
    respond(Request::Details, true, &details);
    settle();
    assert!(shows_picture(&person_at(&roster.members, 2)));
    roster.search.grab_focus();

    let alex = person_at(&roster.members, 0);
    let jamie = person_at(&roster.members, 1);
    let linh = person_at(&roster.members, 2);
    assert_eq!(alex.subtitle().as_deref(), Some("You"));
    assert_eq!(jamie.title(), "Jamie <&>");
    assert!(quick_action(&alex).is_none());
    assert_eq!(
        quick_action(&jamie).unwrap().label().as_deref(),
        Some("Message")
    );
    assert_eq!(
        quick_action(&linh).unwrap().label().as_deref(),
        Some("Mention")
    );

    roster.search.set_text("LI\u{301}NH");
    settle();
    assert!(!alex.is_child_visible());
    assert!(linh.is_child_visible());
    roster.tabs.set_visible_child_name("pending");
    settle();
    assert!(!person_at(&roster.pending, 0).is_child_visible());
    assert!(roster.pending.placeholder.is_mapped());
    roster.search.set_text("tay");
    settle();
    assert!(person_at(&roster.pending, 0).is_child_visible());
    roster.tabs.set_visible_child_name("members");

    roster.search.set_text("roster");
    settle();
    let scroll = roster.members.scroll.vadjustment();
    scroll.set_value(220.0);
    assert!(scroll.value() > 0.0);
    let position = scroll.value();
    libadwaita::prelude::ActionRowExt::activate(&person_at(&roster.members, 8));
    let profile = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(|window| window.transient_for().as_ref() == Some(&roster.window))
        .unwrap();
    profile.close();
    settle();
    assert_eq!(roster.search.text(), "roster");
    assert_eq!(scroll.value(), position);

    roster.search.set_text("Jamie");
    roster.search.emit_activate();
    assert!(
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .any(|window| window.transient_for().as_ref() == Some(&roster.window))
    );
    user_profile::close();
    roster.search.set_text("");
    super::theme::apply_theme("light");
    screenshot(&roster.window, "members-light");
    super::theme::apply_theme("dark");
    screenshot(&roster.window, "members-dark");
    roster.window.set_default_size(380, 520);
    settle();
    assert_eq!(roster.window.width(), 380);
    screenshot(&roster.window, "members-narrow");
    roster.window.set_default_size(480, 620);
    super::theme::apply_theme("light");

    let overflow = descendants(&jamie)
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::MenuButton>().ok())
        .unwrap();
    overflow.popup();
    let menu = overflow.menu_model().unwrap();
    let labels: Vec<_> = (0..menu.n_items())
        .filter_map(|index| menu.item_attribute_value(index, "label", None))
        .filter_map(|value| value.get::<String>())
        .collect();
    assert_eq!(labels, ["View profile", "Mention", "Copy name"]);
    screenshot(&roster.window, "member-actions-light");
    overflow.popdown();

    roster.invite.emit_clicked();
    assert_eq!(roster.pages.visible_child_name().as_deref(), Some("invite"));
    assert!(roster.busy.get());
    assert!(!roster.submit.is_sensitive());
    respond(Request::Candidates, false, &serde_json::Value::Null);
    assert!(roster.retry_candidates.is_visible());
    roster.retry_candidates.emit_clicked();
    let candidates = serde_json::json!({
        "chatMid": "c-group",
        "candidates": [{"mid":"u-friend","name":"Morgan"}, {"mid":"u-second","name":"Robin"}],
    });
    respond(Request::Candidates, true, &candidates);
    assert!(!roster.retry_candidates.is_visible());
    roster.search_friends.set_text("morgan");
    settle();
    select_candidate(&roster.candidates, 0);
    roster.search_friends.set_text("robin");
    settle();
    assert!(!person_at(&roster.candidates, 0).is_child_visible());
    select_candidate(&roster.candidates, 1);
    assert_eq!(
        roster.submit.label().as_deref(),
        Some("Send invitations (2)")
    );
    assert!(roster.submit.is_sensitive());
    screenshot(&roster.window, "invite-light");
    roster.submit.emit_clicked();
    assert!(roster.busy.get());
    assert!(!roster.candidates.rows.is_sensitive());
    respond(Request::Invite, false, &serde_json::Value::Null);
    assert!(!roster.busy.get());
    assert_eq!(roster.selected.borrow().len(), 2);
    assert!(roster.submit.is_sensitive());
    roster.retry_candidates.emit_clicked();
    respond(Request::Candidates, true, &candidates);
    assert_eq!(roster.selected.borrow().len(), 2);
    roster.submit.emit_clicked();
    respond(
        Request::Invite,
        true,
        &serde_json::json!({"chatMid":"c-group","invited":["u-friend","u-second"]}),
    );
    assert!(roster.busy.get());
    assert_eq!(roster.pages.visible_child_name().as_deref(), Some("roster"));
    assert!(roster.selected.borrow().is_empty());
    respond(Request::Details, true, &details);

    roster.invite.emit_clicked();
    respond(Request::Candidates, true, &candidates);
    roster.back.emit_clicked();
    assert_eq!(roster.pages.visible_child_name().as_deref(), Some("roster"));
    roster.invite.emit_clicked();
    respond(Request::Candidates, true, &candidates);
    roster.search_friends.emit_stop_search();
    assert_eq!(roster.pages.visible_child_name().as_deref(), Some("roster"));

    state.composer.set_text("Hi 👋 @Jamie");
    state.composer.set_position(5);
    mentions::restore(
        &state,
        &[crate::protocol::Mention {
            start: 5,
            end: 11,
            mid: "u-member".into(),
            all: false,
            emoji: None,
        }],
    );
    quick_action(&person_at(&roster.members, 2))
        .unwrap()
        .emit_clicked();
    assert!(UI.with(|slot| slot.borrow().is_none()));
    assert_eq!(state.composer.text(), "Hi 👋 @Lính @Jamie");
    let spans = mentions::snapshot(&state);
    assert_eq!(
        (spans[0].start, spans[0].end, spans[0].mid.as_str()),
        (5, 10, "u-no-direct")
    );
    assert_eq!(
        (spans[1].start, spans[1].end, spans[1].mid.as_str()),
        (11, 17, "u-member")
    );
    assert_eq!(state.composer.position(), 11);

    state.conversation_menu.popup();
    gtk::prelude::WidgetExt::activate_action(&state.window, "win.current-group-members", None)
        .unwrap();
    assert_ne!(ui().generation, first_generation);
    respond(Request::Details, true, &details);
    assert!(!ui().loaded.get());
    *state.self_mid.borrow_mut() = Some("u-other".into());
    let latest_generation = ui().generation;
    response(
        &state,
        "u-self",
        "c-group",
        latest_generation,
        Request::Details,
        true,
        &details,
    );
    assert!(!ui().loaded.get());
    *state.self_mid.borrow_mut() = Some("u-self".into());
    response(
        &state,
        "u-self",
        "c-group",
        latest_generation,
        Request::Details,
        true,
        &details,
    );
    quick_action(&person_at(&ui().members, 1))
        .unwrap()
        .emit_clicked();
    assert_eq!(state.current_chat.borrow().as_deref(), Some("u-member"));
    state.conversation_menu.popup();
    assert_eq!(
        menu_labels(&state),
        [
            "Search messages",
            "Shared media",
            "Albums",
            "Conversation settings",
            "Keyboard Shortcuts"
        ]
    );
    state.conversation_menu.popdown();
    assert!(UI.with(|slot| slot.borrow().is_none()));
    state.window.destroy();
}

fn descendants(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut widgets = vec![root.as_ref().clone()];
    let mut index = 0;
    while let Some(widget) = widgets.get(index) {
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            widgets.push(current);
        }
        index += 1;
    }
    widgets
}

fn person_at(list: &PeopleList, index: i32) -> libadwaita::ActionRow {
    list.rows.row_at_index(index).unwrap().downcast().unwrap()
}

fn quick_action(row: &libadwaita::ActionRow) -> Option<gtk::Button> {
    descendants(row)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| button.action_name().is_some())
}

fn select_candidate(list: &PeopleList, index: i32) {
    person_at(list, index)
        .activatable_widget()
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .set_active(true);
}
