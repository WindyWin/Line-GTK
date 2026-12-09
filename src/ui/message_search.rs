use super::*;
use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;

const PAGE_SIZE: u64 = 50;
const SEARCH_ACTION: &str = "search-messages";

pub(super) struct SearchUi {
    window: gtk::Window,
    entry: gtk::SearchEntry,
    results: gtk::ListBox,
    message_ids: RefCell<Vec<String>>,
    pages: gtk::Stack,
    scroll: gtk::ScrolledWindow,
    footer: gtk::Box,
    count: gtk::Label,
    spinner: gtk::Spinner,
    previous: gtk::Button,
    next: gtk::Button,
    chat_mid: String,
    account: String,
    generation: Cell<u64>,
    offset: Cell<u64>,
    closed: Cell<bool>,
}

pub(super) fn wire(state: &AppState) {
    let action = gio::SimpleAction::new(SEARCH_ACTION, None);
    action.set_enabled(false);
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

pub(super) fn set_available(state: &AppState, available: bool) {
    if let Some(action) = state
        .window
        .lookup_action(SEARCH_ACTION)
        .and_downcast::<gio::SimpleAction>()
    {
        action.set_enabled(available);
    }
}

pub(super) fn localize_header(state: &AppState) {
    shortcuts::label_shortcut(
        state,
        &state.message_search_btn,
        "message_search",
        SEARCH_ACTION,
    );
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

fn open(state: &AppState) {
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    let Some(chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    let existing = state.message_search_ui.borrow().clone();
    if let Some(ui) = existing {
        if !ui.closed.get() && ui.chat_mid == chat_mid && ui.account == account {
            ui.window.present();
            ui.entry.grab_focus();
            ui.entry.select_region(0, -1);
            return;
        }
        close(state);
    }
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .destroy_with_parent(true)
        .title(crate::i18n::t("message_search"))
        .default_width(560)
        .default_height(580)
        .build();
    crate::ui::theme::scope(&window);
    window.add_css_class("line-message-search");
    let title = libadwaita::WindowTitle::new(
        &crate::i18n::t("message_search"),
        &peer_display_name(state, &chat_mid),
    );
    window.set_titlebar(Some(
        &libadwaita::HeaderBar::builder()
            .title_widget(&title)
            .build(),
    ));
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("message_search_placeholder"))
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "message_search_placeholder",
    ))]);
    let spinner = gtk::Spinner::new();
    let loading = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    spinner.set_size_request(28, 28);
    spinner.set_halign(gtk::Align::Center);
    loading.append(&spinner);
    let loading_label = gtk::Label::new(Some(&crate::i18n::t("message_search_loading")));
    loading.append(&loading_label);
    let results = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .valign(gtk::Align::Start)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&results)
        .build();
    let pages = gtk::Stack::builder()
        .vexpand(true)
        .vhomogeneous(false)
        .build();
    let idle = status_page(
        "system-search-symbolic",
        "message_search_saved",
        Some("message_search_scope"),
    );
    let empty = status_page(
        "edit-find-symbolic",
        "message_search_no_results",
        Some("message_search_empty"),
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
    let ui = Rc::new(SearchUi {
        window,
        entry,
        results,
        message_ids: RefCell::new(Vec::new()),
        pages,
        scroll,
        footer,
        count,
        spinner,
        previous,
        next,
        chat_mid,
        account,
        generation: Cell::new(0),
        offset: Cell::new(0),
        closed: Cell::new(false),
    });
    *state.message_search_ui.borrow_mut() = Some(ui.clone());
    let s = state.clone();
    let weak = Rc::downgrade(&ui);
    connect_result_activation(&ui.results, move |index| {
        if let Some(ui) = weak.upgrade()
            && valid(&s, &ui)
        {
            let message_id = ui.message_ids.borrow().get(index).cloned();
            if let Some(message_id) = message_id {
                history::jump_to_search_message(&s, &ui.chat_mid, &message_id);
                ui.window.close();
                s.window.present();
            }
        }
    });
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
            let current = s.message_search_ui.borrow().clone();
            if current
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, &ui))
            {
                s.message_search_ui.borrow_mut().take();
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
    let weak = Rc::downgrade(&ui);
    ui.entry.connect_activate(move |_| {
        if let Some(ui) = weak.upgrade()
            && let Some(row) = ui.results.row_at_index(0)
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
            && let Some(row) = ui.results.row_at_index(0)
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
            && modifiers & gtk::accelerator_get_default_mod_mask()
                == gdk::ModifierType::CONTROL_MASK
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
    ui.entry.grab_focus();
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

fn set_page(ui: &SearchUi, page: &str) {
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

// Pointer activation is emitted by ListBox; Row::activate is a keyboard action.
// Listening to the list handles both inputs through the same navigation path.
fn connect_result_activation(list: &gtk::ListBox, activate: impl Fn(usize) + 'static) {
    list.connect_row_activated(move |_, row| {
        if let Ok(index) = usize::try_from(row.index()) {
            activate(index);
        }
    });
}

fn clear_results(ui: &SearchUi) {
    ui.message_ids.borrow_mut().clear();
    while let Some(child) = ui.results.first_child() {
        ui.results.remove(&child);
    }
}

fn valid(state: &AppState, ui: &SearchUi) -> bool {
    !ui.closed.get()
        && *state.session_ready.borrow()
        && state.self_mid.borrow().as_deref() == Some(ui.account.as_str())
        && state.current_chat.borrow().as_deref() == Some(ui.chat_mid.as_str())
}

fn load(state: &AppState, ui: &Rc<SearchUi>, offset: u64) {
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
        "search_messages",
        Some(serde_json::json!({
            "chatMid": ui.chat_mid, "query": query, "offset": offset,
        })),
    ) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::MessageSearch {
                    ui: Rc::downgrade(ui),
                    generation: ui.generation.get(),
                },
            );
        }
        Err(_) => set_page(ui, "failed"),
    }
}

pub(super) fn response(
    state: &AppState,
    ui: &Rc<SearchUi>,
    generation: u64,
    ok: bool,
    result: &serde_json::Value,
) {
    if !valid(state, ui) || generation != ui.generation.get() {
        return;
    }
    if !ok || result["chatMid"].as_str() != Some(ui.chat_mid.as_str()) {
        set_page(ui, "failed");
        return;
    }
    let Ok(messages) = serde_json::from_value::<Vec<MessageInfo>>(result["messages"].clone())
    else {
        set_page(ui, "failed");
        return;
    };
    let offset = ui.offset.get();
    let total = result["total"].as_u64().unwrap_or(0);
    let has_more = result["hasMore"].as_bool().unwrap_or(false);
    let end = offset.saturating_add(messages.len() as u64);
    let query =
        glib::normalize(ui.entry.text().trim(), glib::NormalizeMode::AllCompose).to_lowercase();
    for message in messages {
        if state
            .unsent_ids
            .borrow()
            .contains(&(ui.account.clone(), message.id.clone()))
        {
            continue;
        }
        let row = result_row(state, &message, &query);
        ui.message_ids.borrow_mut().push(message.id);
        ui.results.append(&row);
    }
    let is_empty = ui.message_ids.borrow().is_empty();
    let paginated = offset > 0 || has_more;
    let count = if paginated && !is_empty {
        crate::i18n::tf(
            "message_search_range",
            &[
                ("start", &offset.saturating_add(1).to_string()),
                ("end", &end.to_string()),
                ("count", &total.to_string()),
            ],
        )
    } else {
        crate::i18n::tf("message_search_count", &[("count", &total.to_string())])
    };
    ui.count.set_text(&count);
    ui.previous.set_sensitive(offset > 0);
    ui.next.set_sensitive(has_more);
    ui.previous.set_visible(paginated);
    ui.next.set_visible(paginated);
    set_page(ui, if is_empty { "empty" } else { "results" });
    ui.footer.set_visible(!is_empty || paginated);
    let adjustment = ui.scroll.vadjustment();
    adjustment.set_value(adjustment.lower());
}

fn result_row(state: &AppState, message: &MessageInfo, query: &str) -> gtk::ListBoxRow {
    let sender = if message.mine {
        state.self_display_name.borrow().clone()
    } else {
        state
            .sender_names
            .borrow()
            .get(&message.from)
            .cloned()
            .unwrap_or_else(|| peer_display_name(state, &message.from))
    };
    let date = messages::format_message_stamp(message.created_time);
    let byline = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    byline.append(
        &gtk::Label::builder()
            .label(sender)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build(),
    );
    if let Some(date) = date {
        byline.append(
            &gtk::Label::builder()
                .label(date)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["line-search-meta", "caption"])
                .build(),
        );
    }

    let (snippet, is_file) = result_excerpt(
        &message.text,
        message.file_name.as_deref().unwrap_or(""),
        query,
    );
    let preview = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if is_file {
        preview.append(
            &gtk::Image::builder()
                .icon_name("text-x-generic-symbolic")
                .accessible_role(gtk::AccessibleRole::Presentation)
                .valign(gtk::Align::Start)
                .margin_top(2)
                .css_classes(["dim-label"])
                .build(),
        );
    }
    let text = gtk::Label::builder()
        .use_markup(true)
        .label(snippet)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(3)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    preview.append(&text);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(10)
        .hexpand(true)
        .build();
    content.append(&byline);
    content.append(&preview);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&content);
    row.append(
        &gtk::Image::builder()
            .icon_name("go-next-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .margin_end(12)
            .css_classes(["dim-label"])
            .build(),
    );
    gtk::ListBoxRow::builder().child(&row).build()
}

fn result_excerpt(text: &str, file: &str, query: &str) -> (String, bool) {
    for (value, is_file) in [(text, false), (file, true)] {
        if query.is_empty() || value.is_empty() {
            continue;
        }
        let mut display = Cow::Borrowed(value);
        let mut matched = matching_range(value, query);
        if matched.is_none() {
            // Match the sidecar's NFKC search, while preferring the original text for display.
            display = Cow::Owned(glib::normalize(value, glib::NormalizeMode::AllCompose).into());
            matched = matching_range(&display, query);
        }
        if let Some(matched) = matched {
            return (excerpt(&display, matched), is_file);
        }
    }
    let is_file = text.is_empty() && !file.is_empty();
    (excerpt(if is_file { file } else { text }, 0..0), is_file)
}

fn matching_range(text: &str, query: &str) -> Option<Range<usize>> {
    let lower = text.to_lowercase();
    let start = lower.find(query)?;
    let end = start + query.len();
    // Lowercasing can expand a character, so offsets in `lower` may differ.
    let mut lower_offset = 0;
    let mut source_start = None;
    for (i, ch) in text.char_indices() {
        lower_offset += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if lower_offset > start {
            let source_start = *source_start.get_or_insert(i);
            if lower_offset >= end {
                return Some(source_start..i + ch.len_utf8());
            }
        }
    }
    None
}

fn excerpt(text: &str, matched: Range<usize>) -> String {
    let leading = &text[..matched.start];
    let start = leading.char_indices().rev().nth(35).map_or(0, |(i, _)| i);
    let end = text[matched.end..]
        .char_indices()
        .nth(120)
        .map_or(text.len(), |(i, _)| matched.end + i);
    let escape = |part: &str| {
        glib::markup_escape_text(&part.replace(|ch: char| ch.is_whitespace() || ch == '\0', " "))
    };
    let mut snippet = String::new();
    let mut before = &leading[start..];
    if start > 0 {
        if !leading[..start].ends_with(char::is_whitespace)
            && let Some((_, rest)) = before.split_once(char::is_whitespace)
        {
            before = rest;
        }
        snippet.push_str("… ");
        before = before.trim_start();
    }
    snippet.push_str(&escape(before));
    if !matched.is_empty() {
        snippet.push_str("<b>");
        snippet.push_str(&escape(&text[matched.clone()]));
        snippet.push_str("</b>");
    }
    snippet.push_str(&escape(&text[matched.end..end]));
    if end < text.len() {
        snippet.push('…');
    }
    snippet
}

pub(super) fn close(state: &AppState) {
    let ui = state.message_search_ui.borrow_mut().take();
    if let Some(ui) = ui {
        ui.closed.set(true);
        ui.window.close();
    }
}

pub(super) fn unsent(state: &AppState, chat_mid: &str) {
    let ui = state.message_search_ui.borrow().clone();
    if let Some(ui) = ui
        && ui.chat_mid == chat_mid
    {
        load(state, &ui, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::history::integration_tests::{fixture_state, message_json, screenshot, settle};
    use serde_json::json;

    #[test]
    fn snippets_show_the_matching_field_and_keep_markup_literal() {
        let text = format!("{} before <Needle> & after", "unrelated ".repeat(80));
        let (snippet, is_file) = result_excerpt(&text, "", "<needle>");
        assert!(snippet.starts_with('…'));
        assert!(snippet.ends_with("before <b>&lt;Needle&gt;</b> &amp; after"));
        assert!(!is_file);

        let (snippet, is_file) = result_excerpt("Read this", "Ｂáo cáo.pdf", "báo cáo");
        assert_eq!(snippet, "<b>Báo cáo</b>.pdf");
        assert!(is_file);
        assert_eq!(
            result_excerpt("İstanbul 👋", "", "i").0,
            "<b>İ</b>stanbul 👋"
        );
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
    fn fixture_message_search_feedback_paging_and_activation() {
        let (state, _) = fixture_state("message-search");
        let chat: ChatInfo = serde_json::from_value(json!({
            "mid": "c-fixture", "name": "Weekend plans", "kind": "group",
        }))
        .unwrap();
        *state.session_ready.borrow_mut() = true;
        apply_chats(&state, vec![chat.clone()], false);
        state.stack.set_visible_child_name("shell");
        state.window.present();
        prepare_chat_header(&state, &chat);
        let pictures = std::env::var_os("LINE_GTK_SEARCH_SCREENSHOTS").map(PathBuf::from);
        let capture = |widget: &gtk::Widget, name: &str| {
            if let Some(directory) = &pictures {
                std::fs::create_dir_all(directory).unwrap();
                settle();
                screenshot(widget, &directory.join(format!("{name}.png")));
            }
        };
        state.conversation_menu.popup();
        let popover = state.conversation_menu.popover().unwrap();
        capture(popover.upcast_ref(), "conversation-menu");
        if pictures.is_some() {
            let style = libadwaita::StyleManager::default();
            let scheme = style.color_scheme();
            style.set_color_scheme(libadwaita::ColorScheme::ForceDark);
            capture(popover.upcast_ref(), "conversation-menu-dark");
            style.set_color_scheme(scheme);
        }
        settle();
        let menu_focus = gtk::prelude::GtkWindowExt::focus(&state.window).unwrap();
        assert!(menu_focus.is_ancestor(&popover));
        assert!(popover.child_focus(gtk::DirectionType::Down));
        assert_ne!(
            gtk::prelude::GtkWindowExt::focus(&state.window).as_ref(),
            Some(&menu_focus)
        );
        assert!(popover.child_focus(gtk::DirectionType::Up));
        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&state.window).as_ref(),
            Some(&menu_focus)
        );
        assert!(menu_focus.activate());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while popover.is_visible() && std::time::Instant::now() < deadline {
            settle();
        }
        assert!(!popover.is_visible());
        let ui = state.message_search_ui.borrow().clone().unwrap();
        state.message_search_btn.emit_clicked();
        assert!(Rc::ptr_eq(
            &ui,
            state.message_search_ui.borrow().as_ref().unwrap()
        ));
        settle();
        assert!(
            gtk::prelude::GtkWindowExt::focus(&ui.window).is_some_and(|w| w.is_ancestor(&ui.entry))
        );
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("idle"));
        assert!(!ui.footer.is_visible());
        capture(ui.window.upcast_ref(), "search-idle");

        ui.entry.set_text("old");
        settle();
        let stale = ui.generation.get();
        ui.entry.set_text("needle");
        response(&state, &ui, stale, false, &json!(null));
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("loading"));
        assert!(ui.spinner.is_spinning());
        settle();
        response(
            &state,
            &ui,
            ui.generation.get(),
            true,
            &json!({
                "chatMid": "c-fixture", "total": 0, "hasMore": false, "messages": [],
            }),
        );
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("empty"));
        assert!(!ui.footer.is_visible());
        ui.entry.set_text("Needle");
        settle();
        response(&state, &ui, ui.generation.get(), false, &json!(null));
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("failed"));
        capture(ui.window.upcast_ref(), "search-error");
        let retry = ui
            .pages
            .visible_child()
            .unwrap()
            .downcast::<libadwaita::StatusPage>()
            .unwrap()
            .child()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        retry.emit_clicked();
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("loading"));
        assert_eq!(ui.entry.text(), "Needle");

        let mut hit = message_json(51);
        hit["text"] = json!(format!(
            "{} here is the Needle from yesterday.",
            "Older discussion ".repeat(20)
        ));
        let mut file = message_json(50);
        file["text"] = json!("Notes from the meeting");
        file["fileName"] = json!("Needle report.pdf");
        let mut messages = vec![hit, file];
        messages.extend((2..50).rev().map(|id| {
            let mut message = message_json(id);
            message["text"] = json!(format!("Needle {id}"));
            message
        }));
        response(
            &state,
            &ui,
            ui.generation.get(),
            true,
            &json!({
                "chatMid": "c-fixture", "total": 51, "hasMore": true, "messages": messages,
            }),
        );
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("results"));
        assert_eq!(
            ui.count.text(),
            crate::i18n::tf(
                "message_search_range",
                &[("start", "1"), ("end", "50"), ("count", "51")]
            )
        );
        assert!(!ui.previous.is_sensitive());
        assert!(ui.next.is_sensitive());
        capture(ui.window.upcast_ref(), "search-results");
        if pictures.is_some() {
            libadwaita::StyleManager::default()
                .set_color_scheme(libadwaita::ColorScheme::ForceDark);
            ui.window.set_default_size(380, 500);
            capture(ui.window.upcast_ref(), "search-results-dark");
            libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::Default);
        }

        ui.next.emit_clicked();
        assert_eq!(ui.offset.get(), PAGE_SIZE);
        response(
            &state,
            &ui,
            ui.generation.get(),
            true,
            &json!({
                "chatMid": "c-fixture", "total": 51, "hasMore": false, "messages": [message_json(1)],
            }),
        );
        assert!(ui.previous.is_sensitive());
        assert!(!ui.next.is_sensitive());
        ui.entry.emit_by_name::<()>("activate", &[]);
        assert!(state.message_search_ui.borrow().is_none());
        assert!(state.pending.borrow().values().any(|request| matches!(request, Pending::SharedMessageContext { message_id, .. } if message_id == "1")));
        state.window.destroy();
    }

    #[test]
    #[ignore = "requires a GTK display; run with --ignored --test-threads=1"]
    fn pointer_and_keyboard_activation_open_the_selected_result() {
        gtk::test_synced(|| {
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .build();
            let window = gtk::Window::new();
            window.set_child(Some(&list));
            let first = gtk::ListBoxRow::new();
            let second = gtk::ListBoxRow::new();
            list.append(&first);
            list.append(&second);
            let activated = Rc::new(RefCell::new(Vec::new()));
            let received = activated.clone();
            connect_result_activation(&list, move |index| received.borrow_mut().push(index));

            // GtkListBox emits this signal for a pointer click, without emitting
            // the GtkListBoxRow keyboard action that the old code listened to.
            list.emit_by_name::<()>("row-activated", &[&second]);
            assert_eq!(*activated.borrow(), [1]);
            first.emit_activate();
            assert_eq!(*activated.borrow(), [1, 0]);

            // Results are replaced when the query or page changes. New rows must
            // use the new page's indices, with exactly one handler per activation.
            list.remove(&first);
            list.remove(&second);
            let replacement = gtk::ListBoxRow::new();
            list.append(&replacement);
            list.emit_by_name::<()>("row-activated", &[&replacement]);
            assert_eq!(*activated.borrow(), [1, 0, 0]);
            window.destroy();
        });
    }
}
