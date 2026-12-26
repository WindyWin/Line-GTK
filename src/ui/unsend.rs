use super::*;

pub(super) fn eligible(message: &MessageInfo) -> bool {
    message.mine
        && !message.unsent_retained
        && message.id.parse::<u128>().is_ok_and(|id| id > 0)
        && message.chat_event.is_none()
        && !["CALL", "CHATEVENT", "CHAT_EVENT", "UNSENT"]
            .contains(&message.content_type.to_ascii_uppercase().as_str())
}

/// A received text or photo message the sender unsent, kept for the account that
/// kept it. Other accounts, and any other kind of message, never count as kept.
pub(super) fn is_kept(message: &MessageInfo, account: &str) -> bool {
    message.unsent_retained
        && !message.mine
        && !account.is_empty()
        && message.unsent_owner.as_deref() == Some(account)
        && message.from != account
        && message.chat_event.is_none()
        && !message.decryption_failed
        && message.id.parse::<u128>().is_ok_and(|id| id > 0)
        && match message.content_type.to_ascii_uppercase().as_str() {
            "NONE" | "TEXT" => true,
            "IMAGE" => message.image_path.is_some(),
            _ => false,
        }
}

pub(super) fn masked(state: &AppState, message: &MessageInfo) -> MessageInfo {
    let account = state.self_mid.borrow().clone().unwrap_or_default();
    let ids = state.unsent_ids.borrow();
    let kept = is_kept(message, &account);
    if !kept
        && (ids.contains(&(account.clone(), message.id.clone()))
            || message.content_type == "UNSENT"
            || message.unsent_retained)
    {
        return MessageInfo {
            unsent_retained: false,
            unsent_owner: None,
            text: String::new(),
            content_type: "UNSENT".into(),
            image_path: None,
            audio_path: None,
            file_path: None,
            file_name: None,
            flex: None,
            call_history: None,
            reply_to: None,
            chat_event: None,
            emojis: Vec::new(),
            mentions: Vec::new(),
            reactions: Vec::new(),
            decryption_failed: false,
            duration_ms: None,
            ..message.clone()
        };
    }
    let mut message = message.clone();
    if let Some(quote) = &mut message.reply_to
        && ids.contains(&(account, quote.message_id.clone()))
    {
        quote.text.clear();
        quote.content_type = "UNAVAILABLE".into();
    }
    message
}

const CONCEALED: &str = "line-unsent-concealed";

/// Blurs or shows a kept message's content. While blurred it cannot be selected,
/// copied, opened or read out.
fn set_concealed(bubble: &gtk::Box, toggle: &gtk::Button, concealed: bool) {
    if concealed {
        bubble.add_css_class(CONCEALED);
        bubble.set_overflow(gtk::Overflow::Hidden);
    } else {
        bubble.remove_css_class(CONCEALED);
        bubble.set_overflow(gtk::Overflow::Visible);
    }
    bubble.set_can_target(!concealed);
    bubble.set_can_focus(!concealed);
    bubble.update_state(&[gtk::accessible::State::Hidden(concealed)]);
    if let Some(holder) = bubble.parent() {
        holder.set_cursor_from_name(concealed.then_some("pointer"));
    }
    toggle.set_label(&crate::i18n::t(if concealed {
        "unsent_show"
    } else {
        "unsent_hide"
    }));
}

/// Marks a kept row as kept, hides its reply and reaction buttons, and blurs its
/// content until the user asks to see it.
pub(super) fn retained_notice(row: &gtk::Box, bubble: &gtk::Box) {
    if row.has_css_class("line-unsent-retained-row") {
        return;
    }
    row.add_css_class("line-unsent-retained-row");
    row.set_orientation(gtk::Orientation::Vertical);
    let note = gtk::Box::builder()
        .spacing(6)
        .margin_start(8)
        .margin_top(4)
        .css_classes(["line-unsent-retained-note"])
        .build();
    note.append(
        &gtk::Label::builder()
            .label(crate::i18n::t("message_unsent_retained"))
            .xalign(0.0)
            .wrap(true)
            .css_classes(["caption", "dim-label"])
            .build(),
    );
    let toggle = gtk::Button::builder()
        .valign(gtk::Align::Center)
        .css_classes(["flat", "caption", "line-unsent-toggle"])
        .build();
    note.append(&toggle);
    row.prepend(&note);
    set_concealed(bubble, &toggle, true);
    let weak = bubble.downgrade();
    toggle.connect_clicked(move |toggle| {
        if let Some(bubble) = weak.upgrade() {
            set_concealed(&bubble, toggle, !bubble.has_css_class(CONCEALED));
        }
    });
    // A blurred bubble takes no clicks itself, so its parent listens for them.
    if let Some(holder) = bubble.parent() {
        let click = gtk::GestureClick::new();
        let bubble = bubble.downgrade();
        let toggle = toggle.downgrade();
        click.connect_released(move |_, _, _, _| {
            if let (Some(bubble), Some(toggle)) = (bubble.upgrade(), toggle.upgrade())
                && bubble.has_css_class(CONCEALED)
            {
                set_concealed(&bubble, &toggle, false);
            }
        });
        holder.add_controller(click);
    }
    fn hide_actions(widget: &gtk::Widget) {
        if widget.has_css_class("line-reply-button") || widget.has_css_class("line-react-button") {
            widget.set_visible(false);
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            hide_actions(&widget);
        }
    }
    hide_actions(row.upcast_ref());
}

pub(super) fn placeholder(row: &gtk::Box) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    row.set_halign(gtk::Align::Fill);
    let label = gtk::Label::builder()
        .label(crate::i18n::t("message_unsent"))
        .halign(gtk::Align::Center)
        .hexpand(true)
        .wrap(true)
        .css_classes(["dim-label", "caption"])
        .margin_top(8)
        .margin_bottom(8)
        .build();
    row.append(&label);
}

/// `retained` is the kept copy the sidecar sends with the unsend event, if any.
pub(super) fn apply(
    state: &AppState,
    account: &str,
    chat_mid: &str,
    id: &str,
    retained: Option<&MessageInfo>,
) {
    if !*state.session_ready.borrow()
        || state.self_mid.borrow().as_deref() != Some(account)
        || !id.parse::<u128>().is_ok_and(|id| id > 0)
    {
        return;
    }
    state
        .unsent_ids
        .borrow_mut()
        .insert((account.into(), id.into()));
    state.notif_pending.borrow_mut().remove(id);
    let playing = state
        .voice_playback
        .borrow()
        .as_ref()
        .is_some_and(|p| p.msg_id == id);
    if playing {
        messages::stop_voice_playback(state);
    }
    if state.current_chat.borrow().as_deref() != Some(chat_mid) {
        return;
    }
    // A kept received message stays on screen, labelled, instead of the placeholder.
    if let Some(copy) = retained
        .filter(|copy| copy.id == id && is_kept(copy, account))
        .cloned()
    {
        state
            .reply_messages
            .borrow_mut()
            .insert(id.into(), copy.clone());
        // A kept photo is redrawn from its own file, not the ordinary cache.
        state.media_slots.borrow_mut().remove(id);
        state.media_msgs.borrow_mut().remove(id);
        state.media_ready_paths.borrow_mut().remove(id);
        messages::replace_shown_message(state, &copy);
        refresh_after_unsend(state, id);
        return;
    }
    let original = state.reply_messages.borrow().get(id).cloned();
    if let Some(original) = original {
        state
            .reply_messages
            .borrow_mut()
            .insert(id.into(), masked(state, &original));
    }
    // A photo in a grid leaves the grid; the row stays for the other photos.
    if !image_groups::remove(state, id)
        && let Some(row) = state.message_rows.borrow().get(id)
    {
        placeholder(row);
    }
    state.media_slots.borrow_mut().remove(id);
    state.media_msgs.borrow_mut().remove(id);
    state.media_ready_paths.borrow_mut().remove(id);
    state.receipt_slots.borrow_mut().remove(id);
    read_details::collapse(state);
    state.msg_created.borrow_mut().remove(id);
    reactions::forget(state, id);
    refresh_after_unsend(state, id);
}

fn refresh_after_unsend(state: &AppState, id: &str) {
    // A kept copy is not a new incoming message.
    let incoming = state
        .reply_messages
        .borrow()
        .values()
        .filter(|m| {
            !m.mine && !m.unsent_retained && m.chat_event.is_none() && m.content_type != "UNSENT"
        })
        .max_by_key(|m| m.created_time)
        .map(|m| m.id.clone());
    *state.last_incoming_id.borrow_mut() = incoming;
    replies::redact(state, id);
    *state.msg_list_fp.borrow_mut() = None;
    if let Some(chat) = state.current_chat.borrow().as_deref() {
        chat_snapshots::forget(state, chat);
    }
    state.message_list.queue_allocate();
}

fn pending(state: &AppState, account: &str, id: &str) -> bool {
    state.pending.borrow().values().any(|p| matches!(p, Pending::Unsend { account: a, message_id, .. } if a == account && message_id == id))
}

pub(super) fn wire(state: &AppState) {
    let action = gio::SimpleAction::new("unsend-message", Some(glib::VariantTy::STRING));
    let s = state.clone();
    action.connect_activate(move |_, value| {
        let Some(id) = value.and_then(|v| v.str()) else { return; };
        let Some(account) = s.self_mid.borrow().clone() else { return; };
        let Some(chat_mid) = s.current_chat.borrow().clone() else { return; };
        if !*s.session_ready.borrow() || pending(&s, &account, id) { return; }
        let Some(message) = s.reply_messages.borrow().get(id).filter(|m| eligible(m)).cloned() else { return; };
        let dialog = libadwaita::AlertDialog::new(Some(&crate::i18n::t("unsend_confirm")), Some(&crate::i18n::t("unsend_body")));
        dialog.add_response("cancel", &crate::i18n::t("unsend_cancel"));
        dialog.add_response("unsend", &crate::i18n::t("unsend_message"));
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        dialog.set_response_appearance("unsend", libadwaita::ResponseAppearance::Destructive);
        let s = s.clone();
        let parent = s.window.clone();
        dialog.connect_response(None, move |_, response| {
            if response != "unsend" || !*s.session_ready.borrow() || s.self_mid.borrow().as_deref() != Some(&account) || s.current_chat.borrow().as_deref() != Some(&chat_mid) || pending(&s, &account, &message.id) { return; }
            if !s.reply_messages.borrow().get(&message.id).is_some_and(eligible) { return; }
            match s.sidecar.request("unsend_message", Some(serde_json::json!({"chatMid":chat_mid,"messageId":message.id,"createdTime":message.created_time}))) {
                Ok(request) => { s.pending.borrow_mut().insert(request, Pending::Unsend { account: account.clone(), chat_mid: chat_mid.clone(), message_id: message.id.clone() }); }
                Err(_) => toast(&s, &crate::i18n::t("unsend_failed")),
            }
        });
        dialog.present(Some(&parent));
    });
    state.window.add_action(&action);
}

pub(super) fn response(state: &AppState, account: &str, chat_mid: &str, id: &str, ok: bool) {
    if state.self_mid.borrow().as_deref() != Some(account) || !*state.session_ready.borrow() {
        return;
    }
    if ok {
        apply(state, account, chat_mid, id, None);
    } else {
        toast(state, &crate::i18n::t("unsend_failed"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_confirmed_own_messages_can_be_unsent() {
        let mut message: MessageInfo = serde_json::from_value(
            serde_json::json!({"id":"9007199254740993","mine":true,"contentType":"IMAGE"}),
        )
        .unwrap();
        assert!(eligible(&message));
        message.mine = false;
        assert!(!eligible(&message));
        message.mine = true;
        message.id = "pending-1".into();
        assert!(!eligible(&message));
        message.id = "10".into();
        message.content_type = "UNSENT".into();
        assert!(!eligible(&message));
        message.content_type = "CALL".into();
        assert!(!eligible(&message));
    }

    #[test]
    fn cached_chat_events_without_metadata_cannot_be_unsent() {
        for content_type in ["CHATEVENT", "CHAT_EVENT", "chatEvent", "chat_event"] {
            let message: MessageInfo = serde_json::from_value(serde_json::json!({
                "id": "42",
                "mine": true,
                "contentType": content_type,
                "text": "[CHATEVENT]"
            }))
            .unwrap();
            assert!(message.chat_event.is_none());
            assert!(!eligible(&message), "{content_type}");
        }
    }

    #[test]
    fn kept_copies_show_only_for_the_account_that_kept_them_as_text_or_photo() {
        let message: MessageInfo = serde_json::from_value(serde_json::json!({
            "id": "42",
            "from": "u-peer",
            "to": "u-self",
            "mine": false,
            "contentType": "NONE",
            "text": "keep me",
            "unsentRetained": true,
            "unsentAccountMid": "u-self"
        }))
        .unwrap();
        assert!(is_kept(&message, "u-self"));
        assert!(
            !is_kept(&message, "u-other"),
            "another account must not see it"
        );
        assert!(!is_kept(&message, ""));
        let mut photo = message.clone();
        photo.content_type = "IMAGE".into();
        assert!(!is_kept(&photo, "u-self"), "a photo needs its kept file");
        photo.image_path = Some("/kept.full.jpg".into());
        assert!(is_kept(&photo, "u-self"));
        assert!(!is_kept(&photo, "u-other"));
        photo.content_type = "VIDEO".into();
        assert!(!is_kept(&photo, "u-self"), "other media is never kept");
        let mut own = message.clone();
        own.mine = true;
        assert!(!is_kept(&own, "u-self"), "own unsends are never kept");
        let mut plain = message.clone();
        plain.unsent_retained = false;
        assert!(!is_kept(&plain, "u-self"));
        assert!(!eligible(&message), "a kept copy cannot be unsent again");
    }

    #[test]
    #[ignore = "requires a GTK display; run with --ignored --test-threads=1"]
    fn kept_content_starts_blurred_and_the_button_toggles_it() {
        libadwaita::init().unwrap();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let bubble = gtk::Box::new(gtk::Orientation::Vertical, 0);
        row.append(&bubble);
        retained_notice(&row, &bubble);
        let toggle = row
            .first_child()
            .and_then(|note| note.last_child())
            .and_downcast::<gtk::Button>()
            .unwrap();
        let hidden = || bubble.has_css_class(CONCEALED) && !bubble.can_target();
        assert!(hidden());
        toggle.emit_clicked();
        assert!(!hidden() && bubble.can_target() && bubble.can_focus());
        toggle.emit_clicked();
        assert!(hidden() && !bubble.can_focus());
    }
}
