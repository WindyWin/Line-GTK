use super::*;

#[derive(Clone)]
pub(super) struct HeaderToggle {
    pub button: gtk::ToggleButton,
    pub pause_label: gtk::Label,
    pub paused_label: gtk::Label,
    content: gtk::Stack,
}

impl HeaderToggle {
    pub fn new() -> Self {
        let content = gtk::Stack::new();
        let normal_icon = gtk::Image::from_icon_name("view-reveal-symbolic");
        let paused_icon = gtk::Image::new();
        theme_icons::image(&paused_icon, crate::theme::icons::Key::ReadPause);
        let [pause_label, paused_label] =
            [("normal", normal_icon), ("paused", paused_icon)].map(|(name, icon)| {
                icon.set_accessible_role(gtk::AccessibleRole::Presentation);
                let label = gtk::Label::builder()
                    .css_classes(["caption"])
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                let row = gtk::Box::builder()
                    .spacing(6)
                    .halign(gtk::Align::Center)
                    .build();
                row.append(&icon);
                row.append(&label);
                content.add_named(&row, Some(name));
                label
            });
        let button = gtk::ToggleButton::builder()
            .child(&content)
            .valign(gtk::Align::Center)
            .css_classes(["flat", "line-read-pause"])
            .build();
        Self {
            button,
            pause_label,
            paused_label,
            content,
        }
    }

    fn refresh(&self) {
        let paused = self.button.is_active();
        let pause = crate::i18n::t("read_receipts_pause");
        self.pause_label.set_text(&pause);
        self.paused_label
            .set_text(&crate::i18n::t("read_receipts_paused"));
        self.content
            .set_visible_child_name(if paused { "paused" } else { "normal" });
        self.button.set_tooltip_text(Some(&if paused {
            crate::i18n::t("read_receipts_resume")
        } else {
            pause.clone()
        }));
        self.button.update_property(&[
            gtk::accessible::Property::Label(&pause),
            gtk::accessible::Property::Description(&crate::i18n::t("read_receipts_pause_subtitle")),
        ]);
    }
}

pub(super) fn chat_paused(state: &AppState, mid: &str) -> bool {
    let account = state.self_mid.borrow();
    account.as_deref().is_some_and(|account| {
        state
            .config
            .borrow()
            .chat_read_receipts_paused(account, mid)
    })
}

pub(super) fn is_paused(state: &AppState, mid: &str) -> bool {
    state.config.borrow().pause_read_receipts || chat_paused(state, mid)
}

pub(super) fn can_mark_read(state: &AppState, mid: &str) -> bool {
    let account = state.self_mid.borrow();
    account
        .as_deref()
        .is_some_and(|account| state.config.borrow().can_mark_chat_read(account, mid))
}

// 復帰や再描画ではなく、本文・入力欄での操作をきっかけに既読を再開する。
pub(super) fn read_on_interaction(state: &AppState) {
    let chat_mid = state.current_chat.borrow().clone();
    let account = state.self_mid.borrow().clone();
    let generation = *state.message_render_generation.borrow();
    let s = state.clone();
    glib::idle_add_local_once(move || {
        // スクロール操作の適用後に判定し、トーク切り替え後の遅延処理は捨てる。
        if *s.current_chat.borrow() != chat_mid
            || *s.self_mid.borrow() != account
            || *s.message_render_generation.borrow() != generation
            || !*s.session_ready.borrow()
            || history::is_detached(&s)
            || !s.window.is_active()
            || s.msg_stack.visible_child_name().as_deref() != Some("list")
            || !*s.stick_bottom.borrow()
        {
            return;
        }
        let Some(mid) = chat_mid else { return };
        let adjustment = s.message_scroll.vadjustment();
        let bottom = (adjustment.upper() - adjustment.page_size()).max(0.0);
        if adjustment.value() + 120.0 < bottom
            || !can_mark_read(&s, &mid)
            || !s
                .chats
                .borrow()
                .iter()
                .any(|c| c.mid == mid && c.unread > 0)
            || !s
                .last_incoming_id
                .borrow()
                .as_ref()
                .is_some_and(|id| s.seen_msg_ids.borrow().contains(id))
        {
            return;
        }
        mark_chat_read(&s, &mid);
        clear_unread_badge(&s, &mid);
        dismiss_new_marker(&s);
    });
}

pub(super) fn eligible(chat: &ChatInfo) -> bool {
    chat.mid.starts_with('u') && chat.kind != "bot"
}

fn once_pending(state: &AppState, mid: &str) -> bool {
    state.pending.borrow().values().any(|request| {
        matches!(request,
        Pending::MarkReadOnce { chat_mid, .. } if chat_mid == mid)
    })
}

pub(super) fn refresh_once_button(state: &AppState) {
    let mid = state.current_chat.borrow();
    let chat = state
        .chats
        .borrow()
        .iter()
        .find(|c| Some(c.mid.as_str()) == mid.as_deref())
        .cloned();
    let visible = chat
        .as_ref()
        .is_some_and(|c| eligible(c) && is_paused(state, &c.mid));
    state.read_once_btn.set_visible(visible);
    state.read_once_btn.set_sensitive(
        *state.session_ready.borrow()
            && chat
                .as_ref()
                .is_some_and(|c| c.unread > 0 && !once_pending(state, &c.mid)),
    );
    state
        .read_once_btn
        .update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
            "mark_read_once",
        ))]);
    state
        .read_once_btn
        .set_tooltip_text(Some(&crate::i18n::t("mark_read_once_tooltip")));
}

fn mark_once(state: &AppState, mid: &str) {
    if !*state.session_ready.borrow()
        || once_pending(state, mid)
        || hidden_chats::is_hidden(state, mid)
        || !state
            .chats
            .borrow()
            .iter()
            .any(|c| c.mid == mid && eligible(c))
    {
        return;
    }
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    let through = if state.current_chat.borrow().as_deref() == Some(mid) {
        state.last_incoming_id.borrow().clone().unwrap_or_default()
    } else {
        String::new()
    };
    match state.sidecar.mark_read_once(mid, &through) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::MarkReadOnce {
                    account,
                    chat_mid: mid.into(),
                },
            );
            refresh_once_button(state);
        }
        Err(_) => toast(state, &crate::i18n::t("mark_read_once_failed")),
    }
}

pub(super) fn once_response(
    state: &AppState,
    account: &str,
    mid: &str,
    ok: bool,
    result: &serde_json::Value,
) {
    if !*state.session_ready.borrow() || state.self_mid.borrow().as_deref() != Some(account) {
        return;
    }
    refresh_once_button(state);
    // 成功後の未読件数はchat_unread通知で反映し、送信中に届いた新着を消さない。
    let marked = ok && result.get("marked").and_then(|v| v.as_bool()) == Some(true);
    if marked
        && result.get("chatMid").and_then(|v| v.as_str()) == Some(mid)
        && let Some(through) = result.get("lastMessageId").and_then(|v| v.as_str())
    {
        // 新着が残っている場合も、遅れて再配信された既読済み本文は未読に戻さない。
        state.unread_sync.borrow_mut().note_read(mid, through);
        read_position::record(state, account, mid, through);
    }
    toast(
        state,
        &crate::i18n::t(if marked {
            "mark_read_once_done"
        } else {
            "mark_read_once_failed"
        }),
    );
}

pub(super) fn append_chat_menu(menu: &gio::Menu, mid: &str, paused: bool) {
    let item = gio::MenuItem::new(
        Some(&crate::i18n::t(if paused {
            "chat_read_pause_disable"
        } else {
            "chat_read_pause_enable"
        })),
        None,
    );
    item.set_action_and_target_value(Some("win.toggle-chat-read-pause"), Some(&mid.to_variant()));
    menu.append_item(&item);
    let item = gio::MenuItem::new(Some(&crate::i18n::t("mark_read_once")), None);
    item.set_action_and_target_value(Some("win.mark-chat-read-once"), Some(&mid.to_variant()));
    menu.append_item(&item);
}

pub(super) fn refresh_chat_row(state: &AppState, chat: &ChatInfo, row: &gtk::ListBoxRow) {
    let paused = chat_paused(state, &chat.mid);
    let label = crate::i18n::t("chat_read_pause_active");
    fn update(widget: &gtk::Widget, paused: bool, label: &str) {
        if widget.has_css_class("line-chat-read-paused") {
            widget.set_visible(paused);
            widget.set_tooltip_text(Some(label));
            widget.update_property(&[gtk::accessible::Property::Label(label)]);
            return;
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            update(&next, paused, label);
        }
    }
    if let Some(child) = row.child() {
        update(&child, paused, &label);
    }
    row.set_tooltip_text(Some(&if paused {
        format!("{}\n{label}", chat.name)
    } else {
        chat.name.clone()
    }));
}

pub(super) fn wire(state: &AppState) {
    let action = gio::SimpleAction::new("mark-chat-read-once", Some(glib::VariantTy::STRING));
    let s = state.clone();
    action.connect_activate(move |_, value| {
        if let Some(mid) = value.and_then(|v| v.str()) {
            mark_once(&s, mid);
        }
    });
    state.window.add_action(&action);
    let s = state.clone();
    state.read_once_btn.connect_clicked(move |_| {
        let mid = s.current_chat.borrow().clone();
        if let Some(mid) = mid {
            mark_once(&s, &mid);
        }
    });
    for widget in [
        state.message_scroll.clone().upcast::<gtk::Widget>(),
        state.composer.clone().upcast::<gtk::Widget>(),
    ] {
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let s = state.clone();
        // 入力欄がジェスチャーを取得する前に、操作の開始を受け取る。
        click.connect_pressed(move |_, _, _, _| read_on_interaction(&s));
        widget.add_controller(click);
    }
    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let s = state.clone();
    key.connect_key_released(move |_, _, _, _| read_on_interaction(&s));
    state.conversation.add_controller(key);

    // ScrolledWindow内の標準処理より前に観測し、スクロール自体は妨げない。
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let s = state.clone();
    wheel.connect_scroll(move |_, _, _| {
        read_on_interaction(&s);
        glib::Propagation::Proceed
    });
    state.conversation.add_controller(wheel);

    let action = gio::SimpleAction::new("toggle-chat-read-pause", Some(glib::VariantTy::STRING));
    let s = state.clone();
    action.connect_activate(move |_, value| {
        if !*s.session_ready.borrow() {
            return;
        }
        let Some(mid) = value.and_then(|value| value.str()) else {
            return;
        };
        if !s
            .chats
            .borrow()
            .iter()
            .any(|chat| chat.mid == mid && eligible(chat))
        {
            return;
        }
        let Some(account) = s.self_mid.borrow().clone() else {
            return;
        };
        let paused = !chat_paused(&s, mid);
        let result =
            s.config
                .borrow_mut()
                .set_chat_read_receipts_paused(&s.data_dir, &account, mid, paused);
        if let Err(error) = result {
            tracing::error!(%error, "友だち別の既読停止を保存できませんでした");
            toast(&s, &crate::i18n::t("read_receipts_pause_save_failed"));
            return;
        }
        // 解除だけでは履歴を読み直したり、まとめて既読を送ったりしない。
        chat_filter::refresh(&s);
        toast(
            &s,
            &crate::i18n::t(if paused {
                "chat_read_pause_enabled"
            } else {
                "chat_read_pause_disabled"
            }),
        );
    });
    state.window.add_action(&action);
    state
        .read_pause
        .button
        .set_active(state.config.borrow().pause_read_receipts);
    let s = state.clone();
    state.read_pause.button.connect_toggled(move |button| {
        let paused = button.is_active();
        let previous = s.config.borrow().pause_read_receipts;
        if paused != previous {
            let result = s
                .config
                .borrow_mut()
                .set_read_receipts_paused(&s.data_dir, paused);
            if let Err(error) = result {
                tracing::error!(%error, "既読スイッチを保存できませんでした");
                // Restore after the bidirectional Settings binding finishes updating.
                let s = s.clone();
                glib::idle_add_local_once(move || {
                    let saved = s.config.borrow().pause_read_receipts;
                    s.read_pause.button.set_active(saved);
                    toast(&s, &crate::i18n::t("read_receipts_pause_save_failed"));
                });
                return;
            }
        }
        // オフに戻しただけでは、開いているトークの既読を送らない。
        apply_language(&s);
    });
    apply_language(state);
}

pub(super) fn apply_language(state: &AppState) {
    refresh_once_button(state);
    state.read_pause.refresh();
}
