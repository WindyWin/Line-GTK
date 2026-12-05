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
    state
        .group_members_btn
        .set_visible(chat.is_some_and(|chat| chat.mid.starts_with('c')));
    localize_header(state);
}

pub(super) fn update_count(state: &AppState, chat_mid: &str, count: usize) {
    if state.current_chat.borrow().as_deref() == Some(chat_mid) {
        state.group_member_count.set(Some(count));
        localize_header(state);
    }
}

pub(super) fn localize_header(state: &AppState) {
    let label = state.group_member_count.get().map_or_else(
        || crate::i18n::t("group_members"),
        |count| crate::i18n::tf("group_members_count", &[("n", &count.to_string())]),
    );
    state.group_members_btn.set_label(&label);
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
                s.album_btn.emit_clicked();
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
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(|_, key, _, _| {
        if key == gdk::Key::Escape {
            close();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
    window.present();
}
