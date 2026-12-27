use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ChatCategory {
    #[default]
    All,
    Friends,
    Groups,
    Official,
    NoMessages,
}

impl ChatCategory {
    pub const ITEMS: [(Self, &str, &str); 5] = [
        (Self::All, "all", "chat_filter_all"),
        (Self::Friends, "friends", "chat_filter_friends"),
        (Self::Groups, "groups", "chat_filter_groups"),
        (Self::Official, "official", "chat_filter_official"),
        (Self::NoMessages, "no-messages", "chat_filter_no_messages"),
    ];

    fn matches(self, chat: &ChatInfo, query: &str) -> bool {
        let group = is_group(chat);
        let official = chat.kind == "bot";
        let contact_only = !group && has_no_messages(chat);
        let include_contacts = !contact_only || !query.is_empty();
        let category = match self {
            Self::All => include_contacts,
            Self::Friends => include_contacts && !group && !official,
            Self::Groups => group,
            Self::Official => include_contacts && !group && official,
            Self::NoMessages => contact_only,
        };
        category
            && (query.is_empty()
                || chat.name.to_lowercase().contains(query)
                || (!contact_only && chat.preview.to_lowercase().contains(query)))
    }
}

/// Whether the sidebar search, with no category chosen, shows this chat.
/// `query` is already trimmed and lowercased.
pub(super) fn matches_search(chat: &ChatInfo, query: &str) -> bool {
    ChatCategory::All.matches(chat, query)
}

fn is_group(chat: &ChatInfo) -> bool {
    matches!(chat.kind.as_str(), "group" | "room") || chat.mid.starts_with(['c', 'r'])
}

fn has_no_messages(chat: &ChatInfo) -> bool {
    // Older caches did not distinguish contacts from conversations.
    chat.contact_only
        .unwrap_or(chat.last_activity <= 0 && chat.unread == 0 && chat.preview.is_empty())
}

pub(super) fn highlight_markup(text: &str, query: &str, preview: bool) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let mut matches = search_text::matching_ranges(text, query).peekable();
    let first = matches.peek()?.start;
    // Keep the first preview match close to the start of the single-line label.
    let mut offset = if preview {
        text[..first]
            .char_indices()
            .rev()
            .nth(10)
            .map_or(0, |(i, _)| i)
    } else {
        0
    };
    let mut markup = String::new();
    if offset > 0 {
        markup.push_str("… ");
    }
    while let Some(mut matched) = matches.next() {
        while let Some(next) = matches.next_if(|next| next.start <= matched.end) {
            matched.end = next.end;
        }
        markup.push_str(&glib::markup_escape_text(&text[offset..matched.start]));
        markup.push_str("<b><u>");
        markup.push_str(&glib::markup_escape_text(&text[matched.clone()]));
        markup.push_str("</u></b>");
        offset = matched.end;
    }
    markup.push_str(&glib::markup_escape_text(&text[offset..]));
    Some(markup)
}

fn highlight_label(label: &gtk::Label, markup: Option<&str>, plain: impl FnOnce() -> String) {
    if let Some(markup) = markup {
        if !label.uses_markup() || label.label() != markup {
            label.set_markup(markup);
        }
    } else if label.uses_markup() {
        label.set_text(&plain());
    }
}

fn highlight_row(state: &AppState, row: &gtk::ListBoxRow, chat: &ChatInfo, query: &str) {
    let name = highlight_markup(&chat.name, query, false);
    let preview = (is_group(chat) || !has_no_messages(chat))
        .then(|| highlight_markup(&chat.preview, query, true))
        .flatten();
    if let Some(label) = chat_name_label(row) {
        highlight_label(&label, name.as_deref(), || chat.name.clone());
    }
    if let Some(label) = state.chat_previews.borrow().get(&chat.mid) {
        highlight_label(label, preview.as_deref(), || chat_preview_text(chat));
    }
    // Compact rows only show avatars. Their tooltips also expose both types of match.
    let mut tooltip = name.unwrap_or_else(|| glib::markup_escape_text(&chat.name).into());
    if let Some(preview) = preview {
        tooltip.push('\n');
        tooltip.push_str(&preview);
    }
    if row.tooltip_markup().as_deref() != Some(tooltip.as_str()) {
        row.set_tooltip_markup(Some(&tooltip));
    }
}

// Bind text immediately. Mirroring from `search-changed` can replay a stale
// query from the hidden entry while the user is already typing the next one.
fn bind_search_entries(normal: &gtk::SearchEntry, compact: &gtk::SearchEntry) {
    normal
        .bind_property("text", compact, "text")
        .bidirectional()
        .sync_create()
        .build();
}

pub(super) fn wire(state: &AppState) {
    bind_search_entries(&state.search_entry, &state.compact_search_entry);
    let action = gio::SimpleAction::new_stateful(
        "chat-category",
        Some(glib::VariantTy::STRING),
        &"all".to_variant(),
    );
    let s = state.clone();
    action.connect_activate(move |action, value| {
        let Some(value) = value.and_then(|value| value.str()) else {
            return;
        };
        let Some((category, _, _)) = ChatCategory::ITEMS.iter().find(|(_, id, _)| *id == value)
        else {
            return;
        };
        *s.chat_category.borrow_mut() = *category;
        action.set_state(&value.to_variant());
        apply_language(&s);
        refresh(&s);
    });
    state.window.add_action(&action);

    let s = state.clone();
    state.clear_chat_filter.connect_clicked(move |_| {
        let compact = *s.sidebar_compact.borrow();
        let searching = !s.chat_query.borrow().is_empty();
        if searching {
            s.search_entry.set_text("");
            set_query(&s, "");
            if compact {
                s.compact_search_btn.grab_focus();
            } else {
                s.search_entry.grab_focus();
            }
        } else {
            let _ = WidgetExt::activate_action(
                &s.window,
                "win.chat-category",
                Some(&"all".to_variant()),
            );
            if compact {
                s.compact_filter_btn.grab_focus();
            } else {
                s.chat_filter_btn.grab_focus();
            }
        }
    });
}

pub(super) fn apply_language(state: &AppState) {
    update_clear_button(state);
    let menu = gio::Menu::new();
    for (category, id, key) in ChatCategory::ITEMS {
        let label = crate::i18n::t(key);
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some("win.chat-category"), Some(&id.to_variant()));
        menu.append_item(&item);
        if category == *state.chat_category.borrow() {
            let title = crate::i18n::tf("chat_filter_current", &[("category", &label)]);
            state.chat_filter_label.set_text(&label);
            state.chat_filter_btn.set_tooltip_text(Some(&title));
            state
                .chat_filter_btn
                .update_property(&[gtk::accessible::Property::Label(&title)]);
            state.compact_filter_btn.set_tooltip_text(Some(&title));
            state
                .compact_filter_btn
                .update_property(&[gtk::accessible::Property::Label(&title)]);
        }
    }
    state.chat_filter_btn.set_menu_model(Some(&menu));
    state.compact_filter_btn.set_menu_model(Some(&menu));
}

pub(super) fn update_clear_button(state: &AppState) {
    let compact = *state.sidebar_compact.borrow();
    state
        .side_filtered_empty
        .set_text(&crate::i18n::t(if compact {
            "chat_filter_empty_compact"
        } else {
            "chat_filter_empty"
        }));
    let searching = !state.chat_query.borrow().is_empty();
    let label = crate::i18n::t(if searching {
        "chat_filter_clear_search"
    } else {
        "chat_filter_show_all"
    });
    let button = &state.clear_chat_filter;
    if compact {
        super::theme_icons::button(button, crate::theme::icons::Key::Clear);
    } else {
        super::theme_icons::forget_button(button);
        button.set_label(&label);
    }
    button.set_tooltip_text(Some(&label));
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
}

pub(super) fn set_query(state: &AppState, query: &str) {
    let query = query.trim().to_lowercase();
    if *state.chat_query.borrow() == query {
        return;
    }
    *state.chat_query.borrow_mut() = query;
    // SearchEntry already debounces `search-changed`. Only filter here; never
    // write back into either entry from a delayed callback (including IME input).
    refresh(state);
}

pub(super) fn refresh(state: &AppState) {
    read_pause::refresh_once_button(state);
    pinned_chats::reorder(state);
    let category = *state.chat_category.borrow();
    let query = state.chat_query.borrow();
    let chats = state.chats.borrow();
    let mut visible = 0;
    for (index, chat) in chats.iter().enumerate() {
        if let Some(row) = state.chat_list.row_at_index(index as i32) {
            read_pause::refresh_chat_row(state, chat, &row);
            pinned_chats::refresh_row(state, chat, &row);
            contact_blocks::refresh_row(state, chat, &row);
            let matches =
                !hidden_chats::is_hidden(state, &chat.mid) && category.matches(chat, &query);
            row.set_visible(matches);
            visible += usize::from(matches);
            if matches {
                highlight_row(state, &row, chat, &query);
            } else if row.is_selected() {
                state.chat_list.unselect_row(&row);
            }
        }
    }
    if let Some(mid) = state.current_chat.borrow().as_deref()
        && let Some(index) = chats.iter().position(|chat| chat.mid == mid)
        && let Some(row) = state.chat_list.row_at_index(index as i32)
        && row.is_visible()
    {
        state.chat_list.select_row(Some(&row));
    }
    if !chats.is_empty() {
        if visible == 0 && (!query.is_empty() || category != ChatCategory::All) {
            update_clear_button(state);
            set_side_state(state, "filtered-empty", None);
        } else if visible == 0 {
            set_side_state(state, "empty", Some(&crate::i18n::t("no_chats")));
        } else {
            set_side_state(state, "list", None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_markup_preserves_unicode_case_and_literal_text() {
        assert_eq!(
            highlight_markup("<Mina> & MINA", "mina", false).as_deref(),
            Some("&lt;<b><u>Mina</u></b>&gt; &amp; <b><u>MINA</u></b>"),
        );
        assert_eq!(
            highlight_markup("İİİ", "\u{307}i", false).as_deref(),
            Some("<b><u>İİİ</u></b>"),
        );
        let preview = "This message has a long introduction before BÁO CÁO";
        let markup = highlight_markup(preview, "báo cáo", true).unwrap();
        assert!(markup.starts_with("… "));
        assert!(markup.ends_with("<b><u>BÁO CÁO</u></b>"));
        assert!(highlight_markup(preview, "", true).is_none());
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories"]
    fn fixture_sidebar_search_opens_a_friend_without_messages() {
        use crate::ui::history::integration_tests::{fixture_state, settle};

        let (state, _) = fixture_state("sidebar-search-friends");
        state.current_chat.replace(None);
        state.session_ready.replace(true);
        state.stack.set_visible_child_name("shell");
        let friend = |mid, name| {
            serde_json::from_value(serde_json::json!({
                "mid": mid, "name": name, "kind": "dm", "contactOnly": true,
            }))
            .unwrap()
        };
        state
            .config
            .borrow_mut()
            .set_chat_hidden(&state.data_dir, "u-fixture", "u-hidden", Some("Mina B"))
            .unwrap();
        let original_preview = "A long introduction before the <Needle> in the preview";
        let group = serde_json::from_value(serde_json::json!({
            "mid": "c-group", "name": "Weekend plans", "kind": "group", "preview": original_preview,
        }))
        .unwrap();
        apply_chats(
            &state,
            vec![
                group,
                friend("u-mina", "Mina A"),
                friend("u-hidden", "Mina B"),
            ],
            false,
        );
        let row = |mid| {
            let index = state.chats.borrow().iter().position(|chat| chat.mid == mid);
            state.chat_list.row_at_index(index.unwrap() as i32).unwrap()
        };
        let mina = row("u-mina");
        let name = chat_name_label(&mina).unwrap();
        let hidden = row("u-hidden");
        let group = row("c-group");
        let preview = state.chat_previews.borrow()["c-group"].clone();
        state.window.present();
        settle();
        assert!(!mina.is_visible());

        state.search_entry.set_text("  MINA  ");
        settle();
        assert!(mina.is_mapped());
        assert!(!hidden.is_visible());
        assert_eq!(name.label(), "<b><u>Mina</u></b> A");
        state
            .chat_list
            .emit_by_name::<()>("row-activated", &[&mina]);
        assert_eq!(state.current_chat.borrow().as_deref(), Some("u-mina"));

        state.search_entry.set_text("needle");
        settle();
        assert!(group.is_mapped());
        assert!(preview.label().contains("&lt;<b><u>Needle</u></b>&gt;"));
        assert!(preview.text().starts_with("… "));

        handle_event(
            &state,
            ProtocolEvent::ChatPreview {
                mid: "c-group".into(),
                preview: "A new NEEDLE".into(),
                last_activity: 0,
                contact_only: None,
            },
        );
        assert_eq!(preview.label(), "A new <b><u>NEEDLE</u></b>");

        state.search_entry.set_text("");
        settle();
        assert!(!mina.is_visible());
        assert!(!preview.uses_markup());
        assert_eq!(preview.text(), "A new NEEDLE");
        state.sidebar_paned.set_position(80);
        settle();
        assert!(*state.sidebar_compact.borrow());
        state.compact_search_entry.set_text("mina");
        settle();
        assert!(mina.is_mapped());
        assert!(!hidden.is_visible());
        assert_eq!(
            mina.tooltip_markup().as_deref(),
            Some("<b><u>Mina</u></b> A")
        );

        let _ = state.sidecar.request("fixture_exit", None);
        state.window.destroy();
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories"]
    fn fixture_empty_filters_offer_contextual_recovery() {
        use crate::ui::history::integration_tests::{fixture_state, screenshot, settle};

        let (state, root) = fixture_state("chat-filter-recovery");
        state.current_chat.replace(None);
        state.config.borrow_mut().language = "en".into();
        apply_ui_language(&state);
        state.stack.set_visible_child_name("shell");
        let chat = serde_json::from_value(serde_json::json!({
            "mid": "c-weekend", "name": "Weekend plans", "kind": "group",
        }))
        .unwrap();
        apply_chats(&state, vec![chat], false);
        state.window.present();
        settle();

        state.search_entry.set_text("missing");
        settle();
        assert_eq!(
            state.side_stack.visible_child_name().as_deref(),
            Some("filtered-empty")
        );
        assert_eq!(
            state.clear_chat_filter.label().as_deref(),
            Some("Clear search")
        );
        settle();
        screenshot(&state.window, &root.join("filtered-empty.png"));
        state.clear_chat_filter.emit_clicked();
        assert!(state.search_entry.text().is_empty());
        assert!(state.compact_search_entry.text().is_empty());
        assert_eq!(
            state.side_stack.visible_child_name().as_deref(),
            Some("list")
        );

        state.sidebar_paned.set_position(80);
        settle();
        assert!(*state.sidebar_compact.borrow());
        WidgetExt::activate_action(
            &state.window,
            "win.chat-category",
            Some(&"friends".to_variant()),
        )
        .unwrap();
        settle();
        assert_eq!(
            state.side_stack.visible_child_name().as_deref(),
            Some("filtered-empty")
        );
        assert_eq!(
            state.clear_chat_filter.tooltip_text().as_deref(),
            Some("Show all chats")
        );
        assert_eq!(
            state.clear_chat_filter.icon_name().as_deref(),
            Some("edit-clear-symbolic")
        );
        screenshot(&state.window, &root.join("filtered-empty-compact.png"));
        state.clear_chat_filter.emit_clicked();
        assert!(*state.chat_category.borrow() == ChatCategory::All);
        assert_eq!(
            state.side_stack.visible_child_name().as_deref(),
            Some("list")
        );

        apply_chats(&state, Vec::new(), false);
        settle();
        assert_eq!(
            state.side_stack.visible_child_name().as_deref(),
            Some("empty")
        );
        assert!(!state.clear_chat_filter.is_mapped());
        let _ = state.sidecar.request("fixture_exit", None);
        state.window.destroy();
    }

    #[test]
    #[ignore = "requires a GTK display; run with --ignored --test-threads=1"]
    fn search_entries_share_unicode_edits_in_both_directions() {
        gtk::test_synced(|| {
            let normal = gtk::SearchEntry::new();
            let compact = gtk::SearchEntry::new();
            bind_search_entries(&normal, &compact);

            for (source, mirror) in [(&normal, &compact), (&compact, &normal)] {
                source.set_text("");
                let mut position = 0;
                for ch in "Alice tiếng Việt 日本語".chars() {
                    source.insert_text(&ch.to_string(), &mut position);
                    assert_eq!(source.text(), mirror.text());
                    assert_eq!(position as usize, source.text().chars().count());
                }
                // Preserve raw input; normalization belongs to filtering.
                source.set_text("  Tiếng Việt 日本語  ");
                assert_eq!(source.text(), "  Tiếng Việt 日本語  ");
                assert_eq!(source.text(), mirror.text());
                source.set_text("");
                assert!(mirror.text().is_empty());
            }
        });
    }

    #[test]
    fn contacts_without_messages_are_included_in_search() {
        for kind in ["dm", "bot"] {
            for metadata in [
                serde_json::json!({}),
                serde_json::json!({"contactOnly": true, "lastActivity": 123, "preview": "Tap to open"}),
            ] {
                let mut raw =
                    serde_json::json!({"mid": "u-contact", "kind": kind, "name": "Alice"});
                raw.as_object_mut()
                    .unwrap()
                    .extend(metadata.as_object().unwrap().clone());
                let chat: ChatInfo = serde_json::from_value(raw).unwrap();
                for (category, _, _) in ChatCategory::ITEMS {
                    assert_eq!(
                        category.matches(&chat, ""),
                        category == ChatCategory::NoMessages
                    );
                    let searchable =
                        matches!(category, ChatCategory::All | ChatCategory::NoMessages)
                            || (category == ChatCategory::Friends && kind == "dm")
                            || (category == ChatCategory::Official && kind == "bot");
                    assert_eq!(category.matches(&chat, "alice"), searchable);
                    assert!(!category.matches(&chat, "bob"));
                    assert!(!category.matches(&chat, "tap to open"));
                }
            }
        }
    }

    #[test]
    fn real_conversations_stay_visible_while_previews_are_loading() {
        for metadata in [
            serde_json::json!({"lastActivity": 123}),
            serde_json::json!({"unread": 1}),
            serde_json::json!({"contactOnly": false}),
        ] {
            let mut raw = serde_json::json!({"mid": "u-chat", "kind": "dm", "name": "Alice"});
            raw.as_object_mut()
                .unwrap()
                .extend(metadata.as_object().unwrap().clone());
            let chat: ChatInfo = serde_json::from_value(raw).unwrap();
            assert!(ChatCategory::All.matches(&chat, ""));
            assert!(ChatCategory::Friends.matches(&chat, ""));
            assert!(!ChatCategory::NoMessages.matches(&chat, ""));
        }
    }

    #[test]
    fn empty_groups_remain_in_group_and_all_categories() {
        let chat: ChatInfo = serde_json::from_value(serde_json::json!({
            "mid": "c-group", "name": "New group", "kind": "group"
        }))
        .unwrap();
        assert!(ChatCategory::All.matches(&chat, ""));
        assert!(ChatCategory::Groups.matches(&chat, ""));
        assert!(!ChatCategory::NoMessages.matches(&chat, ""));
    }

    #[test]
    fn categories_partition_chats_using_metadata_instead_of_names() {
        for (mid, kind, category) in [
            ("u-friend", "dm", ChatCategory::Friends),
            ("u-official", "bot", ChatCategory::Official),
            ("c-group", "group", ChatCategory::Groups),
            ("r-room", "", ChatCategory::Groups),
            ("c-unknown", "", ChatCategory::Groups),
        ] {
            let chat: ChatInfo = serde_json::from_value(serde_json::json!({
                "mid": mid, "kind": kind, "name": "同じ名前", "preview": "最新の本文"
            }))
            .unwrap();
            assert!(ChatCategory::All.matches(&chat, ""));
            for (candidate, _, _) in ChatCategory::ITEMS.into_iter().skip(1) {
                assert_eq!(candidate.matches(&chat, ""), candidate == category);
            }
            assert!(category.matches(&chat, "本文"));
            assert!(!category.matches(&chat, "見つからない"));
        }
    }
}
