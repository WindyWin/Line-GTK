use super::*;

thread_local! {
    static WINDOW: RefCell<Option<gtk::Window>> = const { RefCell::new(None) };
}

pub(super) fn close() {
    group_members::close();
    if let Some(window) = WINDOW.with(|slot| slot.borrow_mut().take()) {
        window.destroy();
    }
}

pub(super) fn set_header(state: &AppState, chat: Option<&ChatInfo>) {
    state.group_member_count.set(None);
    state.conversation_menu.popdown();
    message_search::set_available(state, chat.is_some());
    set_menu(state, chat.map(|chat| chat.mid.as_str()));
}

pub(super) fn update_count(state: &AppState, chat_mid: &str, count: usize) {
    if state.current_chat.borrow().as_deref() == Some(chat_mid) {
        state.group_member_count.set(Some(count));
        set_menu(state, Some(chat_mid));
    }
}

/// Membership changed, so the open chat's count is no longer known.
pub(super) fn forget_count(state: &AppState) {
    state.group_member_count.set(None);
    set_menu(state, state.current_chat.borrow().as_deref());
}

pub(super) fn localize_header(state: &AppState) {
    let label = crate::i18n::t("conversation_actions");
    state.conversation_menu.set_tooltip_text(Some(&label));
    state
        .conversation_menu
        .update_property(&[gtk::accessible::Property::Label(&label)]);
    set_menu(state, state.current_chat.borrow().as_deref());
}

fn set_menu(state: &AppState, chat_mid: Option<&str>) {
    let members = state.group_member_count.get().map_or_else(
        || crate::i18n::t("group_members"),
        |count| crate::i18n::tf("group_members_count", &[("n", &count.to_string())]),
    );
    let content = [
        (
            chat_mid.is_some(),
            crate::i18n::t("message_search"),
            "win.search-messages",
            "system-search-symbolic",
        ),
        (
            chat_mid.is_some(),
            crate::i18n::t("shared_media"),
            "win.current-shared-media",
            "image-x-generic-symbolic",
        ),
        (
            chat_mid.is_some(),
            crate::i18n::t("history_export_menu"),
            "win.export-history",
            "document-save-symbolic",
        ),
        (
            true,
            crate::i18n::t("albums"),
            "win.current-albums",
            "view-grid-symbolic",
        ),
    ];
    let options = [
        (
            chat_mid.is_some_and(|mid| mid.starts_with('c')),
            members,
            "win.current-group-members",
            "system-users-symbolic",
        ),
        (
            chat_mid.is_some(),
            crate::i18n::t("conversation_settings"),
            "win.current-conversation-settings",
            "emblem-system-symbolic",
        ),
    ];
    let help = [(
        true,
        crate::i18n::t("keyboard_shortcuts"),
        "win.keyboard-shortcuts",
        "preferences-desktop-keyboard-shortcuts-symbolic",
    )];
    let menu = gio::Menu::new();
    let mut rows = Vec::new();
    for entries in [content.as_slice(), options.as_slice(), help.as_slice()] {
        let section = gio::Menu::new();
        for (_, label, action, icon) in entries.iter().filter(|entry| entry.0) {
            let item = gio::MenuItem::new(Some(label), Some(action));
            item.set_attribute_value("custom", Some(&action.to_variant()));
            section.append_item(&item);
            rows.push((label.as_str(), *action, *icon));
        }
        if section.n_items() > 0 {
            menu.append_section(None, &section);
        }
    }
    state.conversation_menu.set_menu_model(Some(&menu));
    let popover = state
        .conversation_menu
        .popover()
        .and_downcast::<gtk::PopoverMenu>()
        .expect("MenuButton creates a PopoverMenu from a menu model");
    // Custom slots let each row display both an icon and a label.
    for (label, action, icon) in rows {
        let row = menu_row(state, label, action, icon);
        row.connect_clicked(glib::clone!(
            #[weak]
            popover,
            move |_| popover.popdown()
        ));
        popover.add_child(&row, action);
    }
}

fn menu_row(state: &AppState, label: &str, action: &str, icon: &str) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let image = gtk::Image::builder()
        .icon_name(icon)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    if let Some(key) = super::theme_icons::key_for_fallback(icon) {
        super::theme_icons::image(&image, key);
    }
    row.append(&image);
    row.append(
        &gtk::Label::builder()
            .label(label)
            .hexpand(true)
            .xalign(0.0)
            .build(),
    );
    let button = gtk::Button::builder()
        .child(&row)
        .action_name(action)
        .accessible_role(gtk::AccessibleRole::MenuItem)
        .css_classes(["flat", "line-conversation-menu-item"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    if let Some((key, modifiers)) = state
        .app
        .accels_for_action(action)
        .first()
        .and_then(gtk::accelerator_parse)
    {
        let accelerator = gtk::accelerator_get_label(key, modifiers);
        button.update_property(&[gtk::accessible::Property::KeyShortcuts(&accelerator)]);
        row.append(
            &gtk::Label::builder()
                .label(accelerator)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .css_classes(["line-conversation-menu-shortcut"])
                .margin_start(12)
                .build(),
        );
    }
    button
}

fn shortcut(group: &libadwaita::PreferencesGroup, key: &str, action: impl Fn() + 'static) {
    let row = libadwaita::ActionRow::builder()
        .title(crate::i18n::t(key))
        .use_markup(false)
        .activatable(true)
        .build();
    let icon = gtk::Image::from_icon_name("go-next-symbolic");
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    row.add_suffix(&icon);
    row.connect_activated(move |_| action());
    group.add(&row);
}

pub(super) fn wire(state: &AppState) {
    let action = gio::SimpleAction::new("conversation-settings", Some(glib::VariantTy::STRING));
    let s = state.clone();
    action.connect_activate(move |_, value| {
        if let Some(mid) = value.and_then(|value| value.str()) {
            open(&s, mid);
        }
    });
    state.window.add_action(&action);

    for (name, open) in [
        ("current-shared-media", shared_media::open as fn(&AppState)),
        ("current-albums", albums::open),
    ] {
        let action = gio::SimpleAction::new(name, None);
        let s = state.clone();
        action.connect_activate(move |_, _| {
            if s.stack.visible_child_name().as_deref() == Some("shell")
                && s.window.visible_dialog().is_none()
            {
                open(&s);
            }
        });
        state.window.add_action(&action);
    }

    for (name, open) in [
        ("current-conversation-settings", open as fn(&AppState, &str)),
        ("current-group-members", open_members),
    ] {
        let action = gio::SimpleAction::new(name, None);
        let s = state.clone();
        action.connect_activate(move |_, _| {
            let mid = s.current_chat.borrow().clone();
            if let Some(mid) = mid {
                open(&s, &mid);
            } else {
                toast(&s, &crate::i18n::t("select_chat"));
            }
        });
        state.window.add_action(&action);
    }
}

fn find_chat(state: &AppState, mid: &str) -> Option<ChatInfo> {
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return None;
    }
    state
        .chats
        .borrow()
        .iter()
        .find(|chat| chat.mid == mid)
        .cloned()
}

fn open_members(state: &AppState, mid: &str) {
    if !mid.starts_with('c') {
        return;
    }
    if let Some(chat) = find_chat(state, mid) {
        close();
        group_members::open(state, &chat);
    }
}

fn open(state: &AppState, mid: &str) {
    let Some(chat) = find_chat(state, mid) else {
        return;
    };
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    close();
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .destroy_with_parent(true)
        .modal(true)
        .title(crate::i18n::t("conversation_settings"))
        .default_width(420)
        .default_height(360)
        .build();
    crate::ui::theme::scope(&window);
    window.set_titlebar(Some(&libadwaita::HeaderBar::new()));
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .margin_top(20)
        .margin_bottom(20)
        .margin_start(20)
        .margin_end(20)
        .build();
    let title = gtk::Label::builder()
        .label(&chat.name)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["title-2"])
        .build();
    body.append(&title);
    let general = libadwaita::PreferencesGroup::new();
    let pinned = state.config.borrow().is_chat_pinned(&account, mid);
    for (key, action) in [
        (
            if pinned { "unpin_chat" } else { "pin_chat" },
            "win.toggle-chat-pin",
        ),
        ("hide_chat", "win.hide-chat"),
    ] {
        let s = state.clone();
        let mid = mid.to_string();
        let account = account.clone();
        shortcut(&general, key, move || {
            if s.self_mid.borrow().as_deref() == Some(&account) && *s.session_ready.borrow() {
                close();
                let _ = gtk::prelude::WidgetExt::activate_action(
                    &s.window,
                    action,
                    Some(&mid.to_variant()),
                );
            }
        });
    }
    if mid.starts_with('u') || mid.starts_with('c') {
        let s = state.clone();
        let mid = mid.to_string();
        let account = account.clone();
        shortcut(
            &general,
            if chat.muted {
                "unmute_chat"
            } else {
                "mute_chat"
            },
            move || {
                if s.self_mid.borrow().as_deref() == Some(&account) && *s.session_ready.borrow() {
                    close();
                    if let Err(error) = s.sidecar.mute_chat(&mid, !chat.muted) {
                        toast(
                            &s,
                            &crate::i18n::tf("mute_failed", &[("error", &error.to_string())]),
                        );
                    }
                }
            },
        );
    }
    if state.current_chat.borrow().as_deref() == Some(mid) {
        let s = state.clone();
        shortcut(&general, "shared_media", move || {
            close();
            shared_media::open(&s);
        });
        if mid.starts_with('c') {
            let s = state.clone();
            shortcut(&general, "albums", move || {
                close();
                albums::open(&s);
            });
        }
    }
    if mid.starts_with('c') {
        let s = state.clone();
        let mid = mid.to_string();
        shortcut(&general, "group_members", move || open_members(&s, &mid));
    }
    body.append(&general);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    window.set_child(Some(&scroll));
    window.connect_close_request(|_| {
        close();
        glib::Propagation::Stop
    });
    shortcuts::close_on_escape(&window);
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
    window.present();
}
