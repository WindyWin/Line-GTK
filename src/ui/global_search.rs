//! Search saved messages in every chat at once, grouped by chat.
//!
//! The sidecar scans the saved history of the chats listed here (hidden chats
//! are never listed) and returns each matching chat with its newest few hits.
//! Choosing a hit jumps to it like the in-chat search does; choosing a chat
//! opens it with the in-chat search already filled in.

use super::*;
use std::cell::Cell;

const PAGE_SIZE: u64 = 20;
pub(super) const ACTION: &str = "search-all-messages";

#[derive(Clone)]
enum Target {
    Chat(String),
    Message { chat: String, id: String },
}

pub(super) struct GlobalSearchUi {
    window: gtk::Window,
    entry: gtk::SearchEntry,
    groups: gtk::Box,
    pages: gtk::Stack,
    scroll: gtk::ScrolledWindow,
    footer: gtk::Box,
    count: gtk::Label,
    spinner: gtk::Spinner,
    previous: gtk::Button,
    next: gtk::Button,
    account: String,
    generation: Cell<u64>,
    offset: Cell<u64>,
    closed: Cell<bool>,
}

fn status_page(icon: &str, title: &str, description: Option<&str>) -> libadwaita::StatusPage {
    let page = libadwaita::StatusPage::builder()
        .icon_name(icon)
        .title(crate::i18n::t(title))
        .build();
    if let Some(description) = description {
        page.set_description(Some(&crate::i18n::t(description)));
    }
    page.add_css_class("compact");
    page
}

fn page_button(icon: &str, key: &str) -> gtk::Button {
    let label = crate::i18n::t(key);
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(&label)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
    button
}

/// Text typed in the sidebar's chat search, used as a starting query.
fn sidebar_query(state: &AppState) -> String {
    let entry = if *state.sidebar_compact.borrow() {
        &state.compact_search_entry
    } else {
        &state.search_entry
    };
    entry.text().trim().to_string()
}

pub(super) fn open(state: &AppState) {
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    let query = sidebar_query(state);
    let existing = state.global_search_ui.borrow().clone();
    if let Some(ui) = existing {
        if !ui.closed.get() && ui.account == account {
            ui.window.present();
            if !query.is_empty() && ui.entry.text().trim().is_empty() {
                ui.entry.set_text(&query);
            }
            ui.entry.grab_focus();
            ui.entry.select_region(0, -1);
            return;
        }
        close(state);
    }
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .destroy_with_parent(true)
        .title(crate::i18n::t("message_search_all"))
        .default_width(560)
        .default_height(620)
        .build();
    crate::ui::theme::scope(&window);
    window.add_css_class("line-message-search");
    window.set_titlebar(Some(
        &libadwaita::HeaderBar::builder()
            .title_widget(&libadwaita::WindowTitle::new(
                &crate::i18n::t("message_search_all"),
                "",
            ))
            .build(),
    ));
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("message_search_placeholder"))
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "message_search_all",
    ))]);
    let spinner = gtk::Spinner::new();
    spinner.set_size_request(28, 28);
    spinner.set_halign(gtk::Align::Center);
    let loading = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    loading.append(&spinner);
    loading.append(&gtk::Label::new(Some(&crate::i18n::t(
        "message_search_loading",
    ))));
    let groups = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .valign(gtk::Align::Start)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&groups)
        .build();
    let pages = gtk::Stack::builder()
        .vexpand(true)
        .vhomogeneous(false)
        .build();
    let idle = status_page(
        "system-search-symbolic",
        "message_search_all",
        Some("message_search_all_scope"),
    );
    let empty = status_page(
        "edit-find-symbolic",
        "message_search_no_results",
        Some("message_search_all_empty"),
    );
    let failed = status_page("dialog-warning-symbolic", "message_search_failed", None);
    let retry = gtk::Button::builder()
        .label(crate::i18n::t("retry"))
        .halign(gtk::Align::Center)
        .build();
    failed.set_child(Some(&retry));
    pages.add_named(&idle, Some("idle"));
    pages.add_named(&loading, Some("loading"));
    pages.add_named(&empty, Some("empty"));
    pages.add_named(&failed, Some("failed"));
    pages.add_named(&scroll, Some("results"));

    let count = gtk::Label::builder()
        .hexpand(true)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["line-search-meta"])
        .build();
    let previous = page_button("go-previous-symbolic", "message_search_newer");
    let next = page_button("go-next-symbolic", "message_search_older");
    let footer = gtk::Box::builder()
        .spacing(8)
        .visible(false)
        .css_classes(["line-search-footer"])
        .build();
    footer.append(&count);
    footer.append(&previous);
    footer.append(&next);
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    root.append(&entry);
    root.append(&pages);
    root.append(&footer);
    window.set_child(Some(&root));
    let ui = Rc::new(GlobalSearchUi {
        window,
        entry,
        groups,
        pages,
        scroll,
        footer,
        count,
        spinner,
        previous,
        next,
        account,
        generation: Cell::new(0),
        offset: Cell::new(0),
        closed: Cell::new(false),
    });
    *state.global_search_ui.borrow_mut() = Some(ui.clone());

    // Invalidate immediately, before SearchEntry's debounce can deliver an old result.
    let weak = Rc::downgrade(&ui);
    ui.entry.connect_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.generation.set(ui.generation.get().wrapping_add(1));
            clear_results(&ui);
            set_page(
                &ui,
                if ui.entry.text().trim().is_empty() {
                    "idle"
                } else {
                    "loading"
                },
            );
        }
    });
    let s = state.clone();
    let weak = Rc::downgrade(&ui);
    ui.entry.connect_search_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            load(&s, &ui, 0);
        }
    });
    for (button, change) in [
        (&ui.previous, -(PAGE_SIZE as i64)),
        (&ui.next, PAGE_SIZE as i64),
        (&retry, 0),
    ] {
        let s = state.clone();
        let weak = Rc::downgrade(&ui);
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                let offset = ui.offset.get().saturating_add_signed(change);
                ui.entry.grab_focus();
                load(&s, &ui, offset);
            }
        });
    }
    let s = state.clone();
    let weak = Rc::downgrade(&ui);
    ui.window.connect_close_request(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.closed.set(true);
            let current = s.global_search_ui.borrow().clone();
            if current
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, &ui))
            {
                s.global_search_ui.borrow_mut().take();
            }
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&ui);
    ui.entry.connect_stop_search(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.window.close();
        }
    });
    // Enter opens the newest hit, as in the in-chat search.
    let weak = Rc::downgrade(&ui);
    ui.entry.connect_activate(move |_| {
        if let Some(ui) = weak.upgrade()
            && let Some(row) = first_hit(&ui)
        {
            row.emit_activate();
        }
    });
    let entry_keys = gtk::EventControllerKey::new();
    entry_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&ui);
    entry_keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gdk::Key::Down
            && (modifiers & gtk::accelerator_get_default_mod_mask()).is_empty()
            && let Some(ui) = weak.upgrade()
            && let Some(row) = first_row(&ui)
            && row.grab_focus()
        {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    ui.entry.add_controller(entry_keys);
    shortcuts::close_on_escape(&ui.window);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(&ui);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if matches!(key, gdk::Key::f | gdk::Key::F)
            && (modifiers & gtk::accelerator_get_default_mod_mask())
                .contains(gdk::ModifierType::CONTROL_MASK)
            && let Some(ui) = weak.upgrade()
        {
            ui.entry.grab_focus();
            ui.entry.select_region(0, -1);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    ui.window.add_controller(keys);
    ui.window.present();
    if !query.is_empty() {
        ui.entry.set_text(&query);
    }
    ui.entry.grab_focus();
    ui.entry.select_region(0, -1);
}

fn lists(ui: &GlobalSearchUi) -> impl Iterator<Item = gtk::ListBox> {
    let mut child = ui.groups.first_child();
    std::iter::from_fn(move || {
        let current = child.take()?;
        child = current.next_sibling();
        Some(current)
    })
    .filter_map(|widget| widget.downcast::<gtk::ListBox>().ok())
}

fn first_row(ui: &GlobalSearchUi) -> Option<gtk::ListBoxRow> {
    lists(ui).next()?.row_at_index(0)
}

/// The newest hit: the first message row under the first chat.
fn first_hit(ui: &GlobalSearchUi) -> Option<gtk::ListBoxRow> {
    lists(ui).next()?.row_at_index(1)
}

fn set_page(ui: &GlobalSearchUi, page: &str) {
    ui.spinner.set_spinning(page == "loading");
    ui.pages.set_visible_child_name(page);
    ui.footer.set_visible(page == "results");
    let announcement = match page {
        "empty" => crate::i18n::t("message_search_no_results"),
        "failed" => crate::i18n::t("message_search_failed"),
        "results" => ui.count.text().to_string(),
        _ => return,
    };
    ui.pages
        .announce(&announcement, gtk::AccessibleAnnouncementPriority::Low);
}

fn clear_results(ui: &GlobalSearchUi) {
    while let Some(child) = ui.groups.first_child() {
        ui.groups.remove(&child);
    }
}

fn valid(state: &AppState, ui: &GlobalSearchUi) -> bool {
    !ui.closed.get()
        && *state.session_ready.borrow()
        && state.self_mid.borrow().as_deref() == Some(ui.account.as_str())
}

/// Every chat in the list, except those hidden on this computer.
fn searchable_chats(state: &AppState) -> Vec<String> {
    state
        .chats
        .borrow()
        .iter()
        .filter(|chat| !hidden_chats::is_hidden(state, &chat.mid))
        .map(|chat| chat.mid.clone())
        .collect()
}

fn load(state: &AppState, ui: &Rc<GlobalSearchUi>, offset: u64) {
    if !valid(state, ui) {
        return;
    }
    ui.generation.set(ui.generation.get().wrapping_add(1));
    clear_results(ui);
    let query = ui.entry.text();
    let query = query.trim();
    if query.is_empty() {
        set_page(ui, "idle");
        return;
    }
    ui.offset.set(offset);
    set_page(ui, "loading");
    match state.sidecar.request(
        "search_all_messages",
        Some(serde_json::json!({
            "chatMids": searchable_chats(state), "query": query, "offset": offset,
        })),
    ) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::GlobalSearch {
                    ui: Rc::downgrade(ui),
                    generation: ui.generation.get(),
                },
            );
        }
        Err(_) => set_page(ui, "failed"),
    }
}

#[derive(Debug, serde::Deserialize)]
struct Group {
    #[serde(rename = "chatMid")]
    chat_mid: String,
    total: u64,
    messages: Vec<MessageInfo>,
}

pub(super) fn response(
    state: &AppState,
    ui: &Rc<GlobalSearchUi>,
    generation: u64,
    ok: bool,
    result: &serde_json::Value,
) {
    if !valid(state, ui) || generation != ui.generation.get() {
        return;
    }
    if !ok {
        set_page(ui, "failed");
        return;
    }
    let Ok(groups) = serde_json::from_value::<Vec<Group>>(result["groups"].clone()) else {
        set_page(ui, "failed");
        return;
    };
    clear_results(ui);
    let offset = ui.offset.get();
    let total_chats = result["totalChats"].as_u64().unwrap_or(0);
    let total_messages = result["totalMessages"].as_u64().unwrap_or(0);
    let has_more = result["hasMore"].as_bool().unwrap_or(false);
    let query =
        glib::normalize(ui.entry.text().trim(), glib::NormalizeMode::AllCompose).to_lowercase();
    let mut shown = 0u64;
    for group in groups {
        // The chat may have been hidden or left while the search ran.
        let chat = state
            .chats
            .borrow()
            .iter()
            .find(|chat| chat.mid == group.chat_mid)
            .cloned();
        let Some(chat) = chat.filter(|chat| !hidden_chats::is_hidden(state, &chat.mid)) else {
            continue;
        };
        let hits: Vec<MessageInfo> = group
            .messages
            .into_iter()
            .filter(|message| {
                !state
                    .unsent_ids
                    .borrow()
                    .contains(&(ui.account.clone(), message.id.clone()))
            })
            .collect();
        if hits.is_empty() {
            continue;
        }
        append_group(state, ui, &chat, group.total, &hits, &query);
        shown += 1;
    }
    let paginated = offset > 0 || has_more;
    let count = if paginated && shown > 0 {
        crate::i18n::tf(
            "message_search_all_range",
            &[
                ("start", &offset.saturating_add(1).to_string()),
                ("end", &offset.saturating_add(shown).to_string()),
                ("chats", &total_chats.to_string()),
                ("messages", &total_messages.to_string()),
            ],
        )
    } else {
        crate::i18n::tf(
            "message_search_all_count",
            &[
                ("chats", &total_chats.to_string()),
                ("messages", &total_messages.to_string()),
            ],
        )
    };
    ui.count.set_text(&count);
    ui.previous.set_sensitive(offset > 0);
    ui.next.set_sensitive(has_more);
    ui.previous.set_visible(paginated);
    ui.next.set_visible(paginated);
    set_page(ui, if shown == 0 { "empty" } else { "results" });
    ui.footer.set_visible(shown > 0 || paginated);
    let adjustment = ui.scroll.vadjustment();
    adjustment.set_value(adjustment.lower());
}

fn append_group(
    state: &AppState,
    ui: &Rc<GlobalSearchUi>,
    chat: &ChatInfo,
    total: u64,
    hits: &[MessageInfo],
    query: &str,
) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let mut targets = vec![Target::Chat(chat.mid.clone())];
    list.append(&chat_row(state, chat, total, hits.len() as u64));
    for message in hits {
        list.append(&message_search::result_row(state, message, query));
        targets.push(Target::Message {
            chat: chat.mid.clone(),
            id: message.id.clone(),
        });
    }
    let s = state.clone();
    let weak = Rc::downgrade(ui);
    list.connect_row_activated(move |_, row| {
        let target = usize::try_from(row.index())
            .ok()
            .and_then(|index| targets.get(index).cloned());
        if let (Some(ui), Some(target)) = (weak.upgrade(), target)
            && valid(&s, &ui)
        {
            activate(&s, &ui, target);
        }
    });
    ui.groups.append(&list);
}

fn chat_row(state: &AppState, chat: &ChatInfo, total: u64, shown: u64) -> gtk::ListBoxRow {
    let avatar = libadwaita::Avatar::new(32, Some(chat.name.trim()), true);
    if let Some(picture) = state.chat_avatars.borrow().get(&chat.mid) {
        avatar.set_custom_image(picture.paintable().as_ref());
    }
    let name = gtk::Label::builder()
        .label(chat.name.as_str())
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let total_text = total.to_string();
    let summary = crate::i18n::tf(
        if total > shown {
            "message_search_chat_more"
        } else {
            "message_search_chat_hits"
        },
        &[("count", &total_text)],
    );
    let count = gtk::Label::builder()
        .label(summary.as_str())
        .css_classes(["line-search-meta", "caption"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();
    content.append(&avatar);
    content.append(&name);
    content.append(&count);
    content.append(
        &gtk::Image::builder()
            .icon_name("go-next-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .css_classes(["dim-label"])
            .build(),
    );
    let row = gtk::ListBoxRow::builder().child(&content).build();
    row.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {summary}",
        chat.name
    ))]);
    row
}

fn activate(state: &AppState, ui: &GlobalSearchUi, target: Target) {
    match target {
        Target::Message { chat, id } => {
            ui.window.close();
            history::jump_to_search_message(state, &chat, &id);
            state.window.present();
        }
        Target::Chat(mid) => {
            let query = ui.entry.text().trim().to_string();
            let index = state.chats.borrow().iter().position(|chat| chat.mid == mid);
            let Some(index) = index else {
                toast(state, &crate::i18n::t("reply_original_unavailable"));
                return;
            };
            ui.window.close();
            // Open through the sidebar row so it behaves exactly like a click.
            if let Some(row) = state.chat_list.row_at_index(index as i32) {
                state.chat_list.emit_by_name::<()>("row-activated", &[&row]);
            }
            state.window.present();
            if state.current_chat.borrow().as_deref() == Some(mid.as_str()) {
                message_search::open_with_query(state, &query);
            }
        }
    }
}

pub(super) fn close(state: &AppState) {
    let ui = state.global_search_ui.borrow_mut().take();
    if let Some(ui) = ui {
        ui.closed.set(true);
        ui.window.close();
    }
}

/// Refresh the page after a message was unsent, since it may have been shown.
pub(super) fn unsent(state: &AppState) {
    let ui = state.global_search_ui.borrow().clone();
    if let Some(ui) = ui
        && !ui.entry.text().trim().is_empty()
    {
        load(state, &ui, ui.offset.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn groups_parse_from_the_sidecar_reply() {
        let groups: Vec<Group> = serde_json::from_value(json!([{
            "chatMid": "c-one", "total": 4,
            "messages": [{"id": "12", "from": "u-a", "text": "lunch?", "createdTime": 5}],
        }]))
        .unwrap();
        assert_eq!(groups[0].chat_mid, "c-one");
        assert_eq!(groups[0].total, 4);
        assert_eq!(groups[0].messages[0].id, "12");
    }
}
