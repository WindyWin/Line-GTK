use super::*;

type Binding = (&'static str, &'static str, &'static str, fn(&AppState));

const APP: &[Binding] = &[
    ("keyboard-shortcuts", "keyboard_shortcuts", "F1", show_help),
    (
        global_search::ACTION,
        "search_everything_placeholder",
        global_search::ACCELERATOR,
        global_search::open,
    ),
    ("previous-chat", "previous_chat", "<Alt>Up", |s| {
        switch_chat(s, false)
    }),
    ("next-chat", "next_chat", "<Alt>Down", |s| {
        switch_chat(s, true)
    }),
    (
        "previous-unread-chat",
        "previous_unread_chat",
        "<Alt><Shift>Up",
        |s| switch_unread_chat(s, false),
    ),
    (
        "next-unread-chat",
        "next_unread_chat",
        "<Alt><Shift>Down",
        |s| switch_unread_chat(s, true),
    ),
    (
        global_search::MESSAGES_ACTION,
        "message_search_all",
        "<Control><Shift>f",
        global_search::open_messages,
    ),
    ("open-settings", "settings", "<Control>comma", |s| {
        click(&s.settings_btn)
    }),
];

const CHAT: &[Binding] = &[
    (
        "focus-composer",
        "focus_composer",
        "<Control>l",
        focus_composer,
    ),
    (
        "latest-messages",
        "shared_media_back_to_latest",
        "<Alt>End",
        |s| {
            if state_chat_open(s) {
                jump_to_latest(s);
            }
        },
    ),
    ("attach-file", "attach_file", "<Control>o", |s| {
        click(&s.attach_btn)
    }),
    ("attach-folder", "attach_folder", "<Control><Shift>o", |s| {
        if s.attach_btn.is_mapped() && s.attach_btn.is_sensitive() {
            pick_and_attach_folder(s);
        }
    }),
    ("open-poll", "poll_create", "<Control><Shift>p", |s| {
        click(&s.poll_create_btn)
    }),
    ("open-stickers", "stickers", "<Control><Shift>s", |s| {
        click(&s.sticker_btn)
    }),
    ("open-gifs", "gif_button", "<Control><Shift>g", |s| {
        click(&s.gif_btn)
    }),
    ("open-emoji", "insert_emoji", "<Control>period", |s| {
        click(&s.composer_emoji)
    }),
];

const CHAT_ACTIONS: &[(&str, &str, &str)] = &[
    ("search-messages", "message_search", "<Control>f"),
    ("current-shared-media", "shared_media", "<Control><Shift>m"),
    ("current-albums", "albums", "<Control><Shift>a"),
];

pub(super) fn wire(state: &AppState) {
    for (bindings, needs_chat) in [(APP, false), (CHAT, true)] {
        for &(name, _, accelerator, run) in bindings {
            let action = gio::SimpleAction::new(name, None);
            let s = state.clone();
            action.connect_activate(move |_, _| {
                if s.window.visible_dialog().is_none()
                    && (name == "keyboard-shortcuts"
                        || (s.stack.visible_child_name().as_deref() == Some("shell")
                            && (!needs_chat || s.current_chat.borrow().is_some())))
                {
                    run(&s);
                }
            });
            state.window.add_action(&action);
            state
                .app
                .set_accels_for_action(&format!("win.{name}"), &[accelerator]);
        }
    }
    for &(name, _, accelerator) in CHAT_ACTIONS {
        state
            .app
            .set_accels_for_action(&format!("win.{name}"), &[accelerator]);
    }
    // Ctrl+K now opens the search for chats, friends and messages; the
    // sidebar's own chat search keeps an action without a shortcut.
    let action = gio::SimpleAction::new("focus-chat-search", None);
    let s = state.clone();
    action.connect_activate(move |_, _| {
        if s.window.visible_dialog().is_none()
            && s.stack.visible_child_name().as_deref() == Some("shell")
        {
            focus_chat_search(&s);
        }
    });
    state.window.add_action(&action);
    for entry in [&state.search_entry, &state.compact_search_entry] {
        let s = state.clone();
        entry.connect_activate(move |entry| {
            filter_chats(&s, &entry.text());
            if let Some(row) = chat_rows(&s).next() {
                if let Some(popover) = entry
                    .ancestor(gtk::Popover::static_type())
                    .and_downcast::<gtk::Popover>()
                {
                    popover.popdown();
                }
                open_chat_row(&s, &row);
                focus_composer(&s);
            }
        });
    }
    wire_escape(state);
}

fn click(button: &gtk::Button) {
    if button.is_mapped() && button.is_sensitive() {
        button.emit_clicked();
    }
}

fn focus_chat_search(state: &AppState) {
    if *state.sidebar_compact.borrow() {
        click(&state.compact_search_btn);
        state.compact_search_entry.select_region(0, -1);
    } else if state.search_entry.grab_focus() {
        state.search_entry.select_region(0, -1);
    }
}

fn focus_composer(state: &AppState) {
    if state.current_chat.borrow().is_some() && state.composer.is_mapped() {
        state.composer.grab_focus();
    }
}

fn chat_rows(state: &AppState) -> impl DoubleEndedIterator<Item = gtk::ListBoxRow> + '_ {
    let len = state.chats.borrow().len() as i32;
    (0..len)
        .filter_map(|index| state.chat_list.row_at_index(index))
        .filter(WidgetExt::is_mapped)
}

fn open_chat_row(state: &AppState, row: &gtk::ListBoxRow) {
    if *state.session_ready.borrow() || cache_boot::active(state) {
        row.grab_focus();
        state.chat_list.emit_by_name::<()>("row-activated", &[row]);
    }
}

fn switch_chat(state: &AppState, forward: bool) {
    let selected = state.chat_list.selected_row().map(|row| row.index());
    let mut rows = chat_rows(state);
    let row = match (selected, forward) {
        (Some(index), true) => rows.find(|row| row.index() > index),
        (Some(index), false) => rows.rfind(|row| row.index() < index),
        (None, true) => rows.next(),
        (None, false) => rows.next_back(),
    };
    if let Some(row) = row {
        open_chat_row(state, &row);
    }
}

/// Opens the nearest visible chat with unread messages, skipping the open one.
/// Unlike Alt+Up/Down this wraps around, because a chat that gets a new message
/// moves to the top of the list, above the one being read.
fn switch_unread_chat(state: &AppState, forward: bool) {
    let selected = state.chat_list.selected_row().map(|row| row.index());
    let unread: Vec<gtk::ListBoxRow> = {
        let chats = state.chats.borrow();
        chat_rows(state)
            .filter(|row| Some(row.index()) != selected)
            .filter(|row| {
                usize::try_from(row.index())
                    .ok()
                    .and_then(|index| chats.get(index))
                    .is_some_and(|chat| chat.unread > 0)
            })
            .collect()
    };
    let indexes: Vec<i32> = unread.iter().map(gtk::ListBoxRow::index).collect();
    if let Some(target) = next_unread_index(&indexes, selected, forward)
        && let Some(row) = unread.iter().find(|row| row.index() == target)
    {
        open_chat_row(state, row);
    }
}

/// Picks from `unread` (row indexes in list order) the first one after
/// `selected` in the given direction, wrapping around at either end.
fn next_unread_index(unread: &[i32], selected: Option<i32>, forward: bool) -> Option<i32> {
    let after = |index: &&i32| selected.is_none_or(|selected| **index > selected);
    let before = |index: &&i32| selected.is_none_or(|selected| **index < selected);
    if forward {
        unread.iter().find(after).or(unread.first()).copied()
    } else {
        unread.iter().rev().find(before).or(unread.last()).copied()
    }
}

fn focused_popover(window: &impl IsA<gtk::Window>) -> Option<gtk::Popover> {
    let focus = gtk::prelude::GtkWindowExt::focus(window)?;
    focus
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
        .filter(WidgetExt::is_mapped)
}

fn escape_controller(
    phase: gtk::PropagationPhase,
    dismiss: impl Fn() -> bool + 'static,
) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(phase);
    keys.set_propagation_limit(gtk::PropagationLimit::None);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        (key == gdk::Key::Escape
            && (modifiers & gtk::accelerator_get_default_mod_mask()).is_empty()
            && dismiss())
        .into()
    });
    keys
}

pub(super) fn close_on_escape(window: &impl IsA<gtk::Window>) {
    let window = window.as_ref();
    let weak = window.downgrade();
    window.add_controller(escape_controller(
        gtk::PropagationPhase::Capture,
        move || {
            let Some(window) = weak.upgrade() else {
                return false;
            };
            if let Some(popover) = focused_popover(&window) {
                popover.popdown();
            } else {
                window.close();
            }
            true
        },
    ));
}

fn wire_escape(state: &AppState) {
    let s = state.clone();
    state.window.add_controller(escape_controller(
        gtk::PropagationPhase::Capture,
        move || {
            if let Some(popover) = focused_popover(&s.window) {
                popover.popdown();
            } else if let Some(dialog) = s.window.visible_dialog() {
                dialog.close();
            } else if s.sticker_popover.is_mapped() {
                // The loading view in the sticker picker has no focusable child.
                s.sticker_popover.popdown();
            } else {
                return false;
            }
            true
        },
    ));

    // Let focused controls (including the mention picker and the input method)
    // handle Escape before changing anything in the conversation itself.
    let s = state.clone();
    state.window.add_controller(escape_controller(
        gtk::PropagationPhase::Bubble,
        move || {
            if s.current_chat.borrow().is_none()
                || s.window.visible_dialog().is_some()
                || !gtk::prelude::GtkWindowExt::focus(&s.window)
                    .is_some_and(|widget| widget.is_ancestor(&s.conversation))
            {
                return false;
            }
            if sticker_suggest::dismiss(&s) {
                return true;
            }
            if s.composer_stack.visible_child_name().as_deref() == Some("record") {
                finish_voice_record(&s, false);
                focus_composer(&s);
            } else if s.attachment_preview.is_visible() {
                composer_drafts::cancel(&s);
            } else if s.reply_target.borrow().is_some() {
                replies::cancel(&s);
            } else if s.new_sep_row.borrow().is_some() || *s.pending_new_below.borrow() > 0 {
                dismiss_new_marker(&s);
            } else {
                return false;
            }
            true
        },
    ));
}

pub(super) fn localize(state: &AppState) {
    let search_chats = crate::i18n::t("search_chats");
    for entry in [&state.search_entry, &state.compact_search_entry] {
        entry.set_placeholder_text(Some(&search_chats));
        entry.update_property(&[gtk::accessible::Property::Label(&search_chats)]);
    }
    state
        .compact_search_btn
        .set_tooltip_text(Some(&search_chats));
    state
        .compact_search_btn
        .update_property(&[gtk::accessible::Property::Label(&search_chats)]);
    label_shortcut(state, &state.composer, "type_message", "focus-composer");
    for (button, label, action) in [
        (&state.settings_btn, "settings", "open-settings"),
        (
            &state.global_search_btn,
            "search_everything_placeholder",
            global_search::ACTION,
        ),
        (&state.attach_btn, "attach_file", "attach-file"),
        (&state.poll_create_btn, "poll_create", "open-poll"),
        (&state.sticker_btn, "stickers", "open-stickers"),
        (&state.gif_btn, "gif_button", "open-gifs"),
        (&state.composer_emoji, "insert_emoji", "open-emoji"),
    ] {
        label_shortcut(state, button, label, action);
    }
}

pub(super) fn label_shortcut(
    state: &AppState,
    widget: &impl IsA<gtk::Widget>,
    label: &str,
    action: &str,
) {
    let widget = widget.as_ref();
    let label = crate::i18n::t(label);
    let accelerator = state.app.accels_for_action(&format!("win.{action}"));
    if let Some((key, mods)) = accelerator.first().and_then(gtk::accelerator_parse) {
        let display = gtk::accelerator_get_label(key, mods);
        widget.set_tooltip_text(Some(&format!("{label} ({display})")));
        let accessible = gtk::accelerator_name(key, mods)
            .replace("<Control>", "Control+")
            .replace("<Shift>", "Shift+")
            .replace("<Alt>", "Alt+");
        widget.update_property(&[
            gtk::accessible::Property::Label(&label),
            gtk::accessible::Property::KeyShortcuts(&accessible),
        ]);
    }
}

fn show_help(state: &AppState) {
    let dialog = libadwaita::PreferencesDialog::builder()
        .title(crate::i18n::t("keyboard_shortcuts"))
        .search_enabled(false)
        .content_width(470)
        .content_height(560)
        .build();
    let page = libadwaita::PreferencesPage::new();
    let app = libadwaita::PreferencesGroup::new();
    let chat = libadwaita::PreferencesGroup::new();
    chat.set_title(&crate::i18n::t("conversation"));
    for (group, bindings) in [(&app, APP), (&chat, CHAT)] {
        for &(_, label, accelerator, _) in bindings {
            add_help_row(group, label, accelerator);
        }
    }
    for &(_, label, accelerator) in CHAT_ACTIONS {
        add_help_row(&chat, label, accelerator);
    }
    let (send, newline) = if state.config.borrow().send_on_enter {
        ("Return", "<Shift>Return")
    } else {
        ("<Control>Return", "Return")
    };
    add_help_row(&chat, "send", send);
    add_help_row(&chat, "insert_newline", newline);
    add_help_row(&app, "dismiss_panel", "Escape");
    page.add(&app);
    page.add(&chat);
    dialog.add(&page);
    dialog.present(Some(&state.window));
}

fn add_help_row(group: &libadwaita::PreferencesGroup, label: &str, accelerator: &str) {
    let row = libadwaita::ActionRow::builder()
        .title(crate::i18n::t(label))
        .use_markup(false)
        .build();
    row.add_suffix(&gtk::ShortcutLabel::new(accelerator));
    group.add(&row);
}

#[cfg(test)]
mod tests {
    use super::*;
    use history::integration_tests::{fixture_state, settle};

    #[test]
    fn next_unread_index_moves_in_list_order_and_wraps() {
        let unread = [1, 4, 7];
        assert_eq!(next_unread_index(&unread, Some(4), true), Some(7));
        assert_eq!(next_unread_index(&unread, Some(4), false), Some(1));
        assert_eq!(next_unread_index(&unread, Some(2), true), Some(4));
        assert_eq!(next_unread_index(&unread, Some(2), false), Some(1));
        assert_eq!(next_unread_index(&unread, Some(7), true), Some(1));
        assert_eq!(next_unread_index(&unread, Some(9), true), Some(1));
        assert_eq!(next_unread_index(&unread, Some(1), false), Some(7));
        assert_eq!(next_unread_index(&unread, Some(0), false), Some(7));
        assert_eq!(next_unread_index(&unread, None, true), Some(1));
        assert_eq!(next_unread_index(&unread, None, false), Some(7));
        assert_eq!(next_unread_index(&[], Some(3), true), None);
        assert_eq!(next_unread_index(&[], None, false), None);
    }

    fn press_escape(window: &impl IsA<gtk::Window>) {
        let controllers = window.as_ref().observe_controllers();
        let handled = (0..controllers.n_items())
            .filter_map(|i| {
                controllers
                    .item(i)
                    .and_downcast::<gtk::EventControllerKey>()
            })
            .filter(|keys| keys.propagation_phase() == gtk::PropagationPhase::Capture)
            .any(|keys| {
                keys.emit_by_name::<bool>(
                    "key-pressed",
                    &[&gdk::Key::Escape, &0u32, &gdk::ModifierType::empty()],
                )
            });
        assert!(handled);
        settle();
    }

    #[test]
    #[ignore = "requires a display and the fixture sidecar"]
    fn fixture_conversation_shortcuts() {
        let (state, root) = fixture_state("shortcuts");
        state.stack.set_visible_child_name("shell");
        *state.session_ready.borrow_mut() = true;
        let chats = [
            ("c-first", "First"),
            ("c-second", "Second"),
            ("c-third", "Third"),
        ]
        .map(|(mid, name)| {
            let unread = match mid {
                "c-first" => 1,
                "c-third" => 2,
                _ => 0,
            };
            serde_json::from_value::<ChatInfo>(serde_json::json!({
                "mid": mid, "name": name, "preview": "Hello", "kind": "group",
                "unread": unread
            }))
            .unwrap()
        });
        apply_chats(&state, chats.to_vec(), false);
        open_chat(&state, &chats[1]);
        settle();
        let activate = |name| WidgetExt::activate_action(&state.window, name, None).unwrap();

        activate("win.previous-chat");
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-first"));
        activate("win.next-chat");
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-second"));
        activate("win.next-unread-chat");
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-third"));
        activate("win.next-unread-chat");
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-first"));
        activate("win.next-chat");
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-second"));
        activate("win.focus-chat-search");
        assert!(
            gtk::prelude::GtkWindowExt::focus(&state.window)
                .is_some_and(|focus| focus.is_ancestor(&state.search_entry))
        );
        state.search_entry.set_text("Third");
        state.search_entry.emit_by_name::<()>("activate", &[]);
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-third"));
        activate("win.focus-composer");
        assert!(state.composer.has_focus());

        let path = root.join("attachment.txt");
        std::fs::write(&path, "attached draft").unwrap();
        composer_drafts::stage(&state, &composer_drafts::scope(&state), path.clone());
        state.composer.set_text("Keep this draft");

        activate("win.open-poll");
        settle();
        let poll = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .find(|window| window.title().as_deref() == Some(&crate::i18n::t("poll_create")))
            .unwrap();
        assert!(poll.is_mapped());
        press_escape(&poll);
        assert!(!poll.is_mapped());

        activate("win.open-gifs");
        settle();
        assert_eq!(
            state.window.visible_dialog().unwrap().title(),
            crate::i18n::t("gif_title")
        );
        press_escape(&state.window);
        assert!(state.window.visible_dialog().is_none());

        activate("win.open-stickers");
        settle();
        assert!(state.sticker_popover.is_mapped());
        press_escape(&state.window);
        assert!(!state.sticker_popover.is_mapped());

        activate("win.keyboard-shortcuts");
        settle();
        assert!(state.window.visible_dialog().is_some());
        press_escape(&state.window);
        assert!(state.window.visible_dialog().is_none());
        assert_eq!(state.composer.text(), "Keep this draft");
        assert!(state.attachment_preview.is_visible());
        assert!(path.exists());

        let _ = state.sidecar.request("fixture_exit", None);
        state.window.destroy();
        let _ = std::fs::remove_dir_all(root);
    }
}
