//! One search box for chats, friends and saved messages (Ctrl+K).
//!
//! Chat and friend names are matched here, in memory, on every key press.
//! Messages are searched by the sidecar over the saved history of every chat
//! the sidebar can show (hidden chats are never listed) and appear below the
//! names when the reply comes. Saved histories start loading as soon as the
//! window opens, so the first message search does not wait on that.

use super::*;
use std::cell::Cell;

const PAGE_SIZE: u64 = 20;
/// Names shown per section in the "All" view; a filter shows more.
const NAMES_IN_ALL: usize = 5;
const NAMES_FILTERED: usize = 50;
/// Chats with message hits shown in the "All" view.
const MESSAGE_CHATS_IN_ALL: usize = 5;
/// Shorter queries match too many messages to be useful in the "All" view.
const MESSAGE_MIN_CHARS_IN_ALL: usize = 2;

pub(super) const ACTION: &str = "search-everything";
pub(super) const MESSAGES_ACTION: &str = "search-all-messages";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scope {
    All,
    Chats,
    Friends,
    Messages,
}

impl Scope {
    const ITEMS: [(Self, &'static str); 4] = [
        (Self::All, "search_scope_all"),
        (Self::Chats, "search_scope_chats"),
        (Self::Friends, "search_scope_friends"),
        (Self::Messages, "search_scope_messages"),
    ];

    fn names_limit(self) -> usize {
        if self == Self::All {
            NAMES_IN_ALL
        } else {
            NAMES_FILTERED
        }
    }

    fn shows_chats(self) -> bool {
        matches!(self, Self::All | Self::Chats)
    }

    fn shows_friends(self) -> bool {
        matches!(self, Self::All | Self::Friends)
    }

    fn searches_messages(self, query: &str) -> bool {
        match self {
            Self::Messages => !query.is_empty(),
            Self::All => query.chars().count() >= MESSAGE_MIN_CHARS_IN_ALL,
            Self::Chats | Self::Friends => false,
        }
    }
}

#[derive(Clone)]
enum Target {
    /// Open a chat, or start one with a friend.
    Chat(ChatInfo),
    /// Open a chat with its in-chat search filled in.
    ChatSearch(String),
    Message {
        chat: String,
        id: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MessageState {
    Off,
    Loading,
    Found,
    Nothing,
    Failed,
}

struct Section {
    root: gtk::Box,
    list: gtk::ListBox,
    targets: Rc<RefCell<Vec<Target>>>,
}

pub(super) struct GlobalSearchUi {
    window: gtk::Window,
    entry: gtk::SearchEntry,
    scope: Cell<Scope>,
    scope_buttons: Vec<(Scope, gtk::ToggleButton)>,
    pages: gtk::Stack,
    scroll: gtk::ScrolledWindow,
    chats: Section,
    friends: Section,
    messages_root: gtk::Box,
    message_status: gtk::Stack,
    message_groups: gtk::Box,
    message_count: gtk::Label,
    spinner: gtk::Spinner,
    retry: gtk::Button,
    more: gtk::Button,
    footer: gtk::Box,
    previous: gtk::Button,
    next: gtk::Button,
    friend_list: RefCell<Option<Vec<ChatInfo>>>,
    message_state: Cell<MessageState>,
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

fn heading(key: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(crate::i18n::t(key))
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["heading"])
        .build()
}

fn section(key: &str) -> Section {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .visible(false)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    root.append(&heading(key));
    root.append(&list);
    Section {
        root,
        list,
        targets: Rc::new(RefCell::new(Vec::new())),
    }
}

fn clear_list(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn clear_box(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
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
    open_in(state, Scope::All);
}

/// Ctrl+Shift+F: the same window, showing only messages.
pub(super) fn open_messages(state: &AppState) {
    open_in(state, Scope::Messages);
}

fn open_in(state: &AppState, scope: Scope) {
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
            select_scope(&ui, scope);
            if !query.is_empty() && ui.entry.text().trim().is_empty() {
                ui.entry.set_text(&query);
            }
            ui.entry.grab_focus();
            ui.entry.select_region(0, -1);
            return;
        }
        close(state);
    }
    let ui = build(state, account);
    *state.global_search_ui.borrow_mut() = Some(ui.clone());
    connect(state, &ui);
    select_scope(&ui, scope);
    ui.window.present();
    warm(state);
    request_friends(state, &ui);
    if !query.is_empty() {
        ui.entry.set_text(&query);
    }
    ui.entry.grab_focus();
    ui.entry.select_region(0, -1);
}

fn build(state: &AppState, account: String) -> Rc<GlobalSearchUi> {
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .destroy_with_parent(true)
        .title(crate::i18n::t("search_everything"))
        .default_width(580)
        .default_height(640)
        .build();
    crate::ui::theme::scope(&window);
    window.add_css_class("line-message-search");
    window.set_titlebar(Some(
        &libadwaita::HeaderBar::builder()
            .title_widget(&libadwaita::WindowTitle::new(
                &crate::i18n::t("search_everything"),
                "",
            ))
            .build(),
    ));
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("search_everything_placeholder"))
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "search_everything_placeholder",
    ))]);

    let scope_bar = gtk::Box::builder()
        .css_classes(["linked"])
        .halign(gtk::Align::Start)
        .build();
    let mut scope_buttons = Vec::new();
    let mut first: Option<gtk::ToggleButton> = None;
    for (scope, key) in Scope::ITEMS {
        let button = gtk::ToggleButton::builder()
            .label(crate::i18n::t(key))
            .build();
        if let Some(first) = &first {
            button.set_group(Some(first));
        } else {
            button.set_active(true);
            first = Some(button.clone());
        }
        scope_bar.append(&button);
        scope_buttons.push((scope, button));
    }

    let chats = section("search_scope_chats");
    let friends = section("search_scope_friends");

    let spinner = gtk::Spinner::new();
    let loading = gtk::Box::builder()
        .spacing(8)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    loading.append(&spinner);
    loading.append(
        &gtk::Label::builder()
            .label(crate::i18n::t("search_messages_searching"))
            .css_classes(["dim-label"])
            .build(),
    );
    let nothing = gtk::Label::builder()
        .label(crate::i18n::t("message_search_no_results"))
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    let failed = gtk::Box::builder().spacing(8).build();
    failed.append(
        &gtk::Label::builder()
            .label(crate::i18n::t("message_search_failed"))
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["dim-label"])
            .build(),
    );
    let retry = gtk::Button::builder()
        .label(crate::i18n::t("retry"))
        .build();
    failed.append(&retry);
    let message_groups = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .build();
    let message_status = gtk::Stack::builder()
        .vhomogeneous(false)
        .hhomogeneous(false)
        .build();
    message_status.add_named(&loading, Some("loading"));
    message_status.add_named(&nothing, Some("nothing"));
    message_status.add_named(&failed, Some("failed"));
    message_status.add_named(&message_groups, Some("found"));
    let message_count = gtk::Label::builder()
        .wrap(true)
        .css_classes(["line-search-meta", "caption"])
        .build();
    let message_heading = gtk::Box::builder().spacing(8).build();
    message_heading.append(&heading("search_scope_messages"));
    message_heading.append(&message_count);
    let more = gtk::Button::builder()
        .label(crate::i18n::t("search_messages_more"))
        .halign(gtk::Align::Start)
        .css_classes(["flat"])
        .visible(false)
        .build();
    let previous = page_button("go-previous-symbolic", "message_search_newer");
    let next = page_button("go-next-symbolic", "message_search_older");
    let footer = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::End)
        .visible(false)
        .css_classes(["line-search-footer"])
        .build();
    footer.append(&previous);
    footer.append(&next);
    let messages_root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .visible(false)
        .build();
    messages_root.append(&message_heading);
    messages_root.append(&message_status);
    messages_root.append(&more);
    messages_root.append(&footer);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .valign(gtk::Align::Start)
        .build();
    content.append(&chats.root);
    content.append(&friends.root);
    content.append(&messages_root);
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    let pages = gtk::Stack::builder()
        .vexpand(true)
        .vhomogeneous(false)
        .build();
    pages.add_named(
        &status_page(
            "system-search-symbolic",
            "search_everything",
            Some("search_everything_scope"),
        ),
        Some("idle"),
    );
    pages.add_named(
        &status_page(
            "edit-find-symbolic",
            "search_everything_no_results",
            Some("message_search_all_empty"),
        ),
        Some("empty"),
    );
    pages.add_named(&scroll, Some("results"));

    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    root.append(&entry);
    root.append(&scope_bar);
    root.append(&pages);
    window.set_child(Some(&root));
    Rc::new(GlobalSearchUi {
        window,
        entry,
        scope: Cell::new(Scope::All),
        scope_buttons,
        pages,
        scroll,
        chats,
        friends,
        messages_root,
        message_status,
        message_groups,
        message_count,
        spinner,
        retry,
        more,
        footer,
        previous,
        next,
        friend_list: RefCell::new(None),
        message_state: Cell::new(MessageState::Off),
        account,
        generation: Cell::new(0),
        offset: Cell::new(0),
        closed: Cell::new(false),
    })
}

fn connect(state: &AppState, ui: &Rc<GlobalSearchUi>) {
    // Names follow every key press; messages wait for SearchEntry's debounce.
    let s = state.clone();
    let weak = Rc::downgrade(ui);
    ui.entry.connect_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.generation.set(ui.generation.get().wrapping_add(1));
            refresh_names(&s, &ui);
            let query = query(&ui);
            if ui.scope.get().searches_messages(&query) {
                clear_box(&ui.message_groups);
                set_message_state(&ui, MessageState::Loading);
            } else {
                set_message_state(&ui, MessageState::Off);
            }
            update_page(&ui);
        }
    });
    let s = state.clone();
    let weak = Rc::downgrade(ui);
    ui.entry.connect_search_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            load_messages(&s, &ui, 0);
        }
    });
    for (scope, button) in &ui.scope_buttons {
        let s = state.clone();
        let weak = Rc::downgrade(ui);
        let scope = *scope;
        button.connect_toggled(move |button| {
            if button.is_active()
                && let Some(ui) = weak.upgrade()
                && ui.scope.get() != scope
            {
                ui.scope.set(scope);
                refresh_names(&s, &ui);
                load_messages(&s, &ui, 0);
                ui.entry.grab_focus();
                ui.entry.set_position(-1);
            }
        });
    }
    for (button, change) in [
        (&ui.previous, -(PAGE_SIZE as i64)),
        (&ui.next, PAGE_SIZE as i64),
        (&ui.retry, 0),
    ] {
        let s = state.clone();
        let weak = Rc::downgrade(ui);
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                let offset = ui.offset.get().saturating_add_signed(change);
                load_messages(&s, &ui, offset);
            }
        });
    }
    let weak = Rc::downgrade(ui);
    ui.more.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            select_scope(&ui, Scope::Messages);
        }
    });
    for section in [&ui.chats, &ui.friends] {
        let s = state.clone();
        let weak = Rc::downgrade(ui);
        let targets = section.targets.clone();
        section.list.connect_row_activated(move |_, row| {
            let target = usize::try_from(row.index())
                .ok()
                .and_then(|index| targets.borrow().get(index).cloned());
            if let (Some(ui), Some(target)) = (weak.upgrade(), target)
                && valid(&s, &ui)
            {
                activate(&s, &ui, target);
            }
        });
    }
    let s = state.clone();
    let weak = Rc::downgrade(ui);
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
    let weak = Rc::downgrade(ui);
    ui.entry.connect_stop_search(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.window.close();
        }
    });
    // Enter opens the first result, so Ctrl+K, a few letters, Enter switches chats.
    let weak = Rc::downgrade(ui);
    ui.entry.connect_activate(move |_| {
        if let Some(ui) = weak.upgrade()
            && let Some(row) = first_result(&ui, true)
        {
            row.emit_activate();
        }
    });
    let entry_keys = gtk::EventControllerKey::new();
    entry_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    entry_keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gdk::Key::Down
            && (modifiers & gtk::accelerator_get_default_mod_mask()).is_empty()
            && let Some(ui) = weak.upgrade()
            && let Some(row) = first_result(&ui, false)
            && row.grab_focus()
        {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    ui.entry.add_controller(entry_keys);
    shortcuts::close_on_escape(&ui.window);
    // Pressing the opening shortcut again returns to the search box.
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(ui);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if matches!(key, gdk::Key::f | gdk::Key::F | gdk::Key::k | gdk::Key::K)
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
}

fn select_scope(ui: &GlobalSearchUi, scope: Scope) {
    if let Some((_, button)) = ui.scope_buttons.iter().find(|(s, _)| *s == scope) {
        button.set_active(true);
    }
}

fn query(ui: &GlobalSearchUi) -> String {
    ui.entry.text().trim().to_string()
}

fn folded(text: &str) -> String {
    glib::normalize(text, glib::NormalizeMode::AllCompose).to_lowercase()
}

/// Matching names, those starting with the query first, otherwise in the
/// order given (the sidebar's, most recent first).
fn matching<'a>(items: impl IntoIterator<Item = &'a ChatInfo>, needle: &str) -> Vec<&'a ChatInfo> {
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    for item in items {
        let name = folded(item.name.trim());
        if name.starts_with(needle) {
            starts.push(item);
        } else if name.contains(needle) {
            contains.push(item);
        }
    }
    starts.extend(contains);
    starts
}

fn refresh_names(state: &AppState, ui: &GlobalSearchUi) {
    let scope = ui.scope.get();
    let query = query(ui);
    let needle = folded(&query);
    let limit = scope.names_limit();
    let chats: Vec<ChatInfo> = state
        .chats
        .borrow()
        .iter()
        .filter(|chat| !hidden_chats::is_hidden(state, &chat.mid))
        .cloned()
        .collect();
    let chat_hits = if needle.is_empty() {
        Vec::new()
    } else {
        matching(&chats, &needle)
    };
    let shown_chats: Vec<ChatInfo> = if scope.shows_chats() {
        chat_hits.iter().take(limit).map(|c| (*c).clone()).collect()
    } else {
        Vec::new()
    };
    fill_section(state, &ui.chats, &shown_chats);
    let friends: Vec<ChatInfo> = if scope.shows_friends() && !needle.is_empty() {
        let list = ui.friend_list.borrow();
        let list = list.as_deref().unwrap_or_default();
        // A friend already listed as a chat is not repeated.
        let listed: std::collections::HashSet<&str> = if scope.shows_chats() {
            chat_hits.iter().map(|chat| chat.mid.as_str()).collect()
        } else {
            Default::default()
        };
        matching(
            list.iter().filter(|friend| {
                !listed.contains(friend.mid.as_str())
                    && !hidden_chats::is_hidden(state, &friend.mid)
            }),
            &needle,
        )
        .into_iter()
        .take(limit)
        .map(|friend| {
            // Prefer the chat row, which knows the latest name and avatar.
            chats
                .iter()
                .find(|chat| chat.mid == friend.mid)
                .cloned()
                .unwrap_or_else(|| friend.clone())
        })
        .collect()
    } else {
        Vec::new()
    };
    fill_section(state, &ui.friends, &friends);
}

fn fill_section(state: &AppState, section: &Section, items: &[ChatInfo]) {
    clear_list(&section.list);
    let mut targets = section.targets.borrow_mut();
    targets.clear();
    for item in items {
        section.list.append(&name_row(state, item, None));
        targets.push(Target::Chat(item.clone()));
    }
    section.root.set_visible(!items.is_empty());
}

fn name_row(state: &AppState, chat: &ChatInfo, summary: Option<&str>) -> gtk::ListBoxRow {
    let avatar = libadwaita::Avatar::new(32, Some(chat.name.trim()), true);
    if let Some(picture) = state.chat_avatars.borrow().get(&chat.mid) {
        avatar.set_custom_image(picture.paintable().as_ref());
    }
    let name = gtk::Label::builder()
        .label(chat.name.as_str())
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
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
    if let Some(summary) = summary {
        name.add_css_class("heading");
        content.append(
            &gtk::Label::builder()
                .label(summary)
                .css_classes(["line-search-meta", "caption"])
                .build(),
        );
    }
    content.append(
        &gtk::Image::builder()
            .icon_name("go-next-symbolic")
            .accessible_role(gtk::AccessibleRole::Presentation)
            .css_classes(["dim-label"])
            .build(),
    );
    let row = gtk::ListBoxRow::builder().child(&content).build();
    let label = match summary {
        Some(summary) => format!("{}, {summary}", chat.name),
        None => chat.name.clone(),
    };
    row.update_property(&[gtk::accessible::Property::Label(&label)]);
    row
}

fn message_lists(ui: &GlobalSearchUi) -> Vec<gtk::ListBox> {
    let mut lists = Vec::new();
    let mut child = ui.message_groups.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Ok(list) = widget.downcast::<gtk::ListBox>() {
            lists.push(list);
        }
    }
    lists
}

/// The first result on screen: a chat, then a friend, then a message.
/// For Enter, a message group starts at its newest hit rather than the chat.
fn first_result(ui: &GlobalSearchUi, for_enter: bool) -> Option<gtk::ListBoxRow> {
    for section in [&ui.chats, &ui.friends] {
        if section.root.is_visible()
            && let Some(row) = section.list.row_at_index(0)
        {
            return Some(row);
        }
    }
    if ui.message_state.get() != MessageState::Found {
        return None;
    }
    let list = message_lists(ui).into_iter().next()?;
    list.row_at_index(if for_enter { 1 } else { 0 })
}

fn set_message_state(ui: &GlobalSearchUi, message_state: MessageState) {
    ui.message_state.set(message_state);
    ui.spinner
        .set_spinning(message_state == MessageState::Loading);
    ui.messages_root
        .set_visible(message_state != MessageState::Off);
    let page = match message_state {
        MessageState::Off | MessageState::Loading => "loading",
        MessageState::Found => "found",
        MessageState::Nothing => "nothing",
        MessageState::Failed => "failed",
    };
    ui.message_status.set_visible_child_name(page);
    if message_state != MessageState::Found {
        ui.message_count.set_text("");
        ui.more.set_visible(false);
        ui.footer.set_visible(false);
    }
}

fn update_page(ui: &GlobalSearchUi) {
    let page = if query(ui).is_empty() {
        "idle"
    } else if ui.chats.root.is_visible()
        || ui.friends.root.is_visible()
        || matches!(
            ui.message_state.get(),
            MessageState::Loading | MessageState::Found | MessageState::Failed
        )
    {
        "results"
    } else {
        "empty"
    };
    let changed = ui.pages.visible_child_name().as_deref() != Some(page);
    ui.pages.set_visible_child_name(page);
    if changed && page == "empty" {
        ui.pages.announce(
            &crate::i18n::t("search_everything_no_results"),
            gtk::AccessibleAnnouncementPriority::Low,
        );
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

/// Start reading saved histories now; the reply needs no handling.
fn warm(state: &AppState) {
    if let Ok(id) = state.sidecar.request(
        "warm_message_search",
        Some(serde_json::json!({ "chatMids": searchable_chats(state) })),
    ) {
        state
            .pending
            .borrow_mut()
            .insert(id, Pending::GlobalSearchWarm);
    }
}

fn request_friends(state: &AppState, ui: &Rc<GlobalSearchUi>) {
    match state.sidecar.list_friends() {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::GlobalSearchFriends {
                    ui: Rc::downgrade(ui),
                },
            );
        }
        Err(_) => *ui.friend_list.borrow_mut() = Some(Vec::new()),
    }
}

pub(super) fn friends_response(
    state: &AppState,
    ui: &Rc<GlobalSearchUi>,
    ok: bool,
    result: &serde_json::Value,
) {
    if !valid(state, ui) {
        return;
    }
    // Without the friend list, chats and messages still work.
    let friends = if ok {
        serde_json::from_value::<Vec<ChatInfo>>(result["friends"].clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    *ui.friend_list.borrow_mut() = Some(friends);
    refresh_names(state, ui);
    update_page(ui);
}

fn load_messages(state: &AppState, ui: &Rc<GlobalSearchUi>, offset: u64) {
    if !valid(state, ui) {
        return;
    }
    ui.generation.set(ui.generation.get().wrapping_add(1));
    clear_box(&ui.message_groups);
    let query = query(ui);
    if !ui.scope.get().searches_messages(&query) {
        set_message_state(ui, MessageState::Off);
        update_page(ui);
        return;
    }
    ui.offset.set(offset);
    set_message_state(ui, MessageState::Loading);
    update_page(ui);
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
        Err(_) => {
            set_message_state(ui, MessageState::Failed);
            update_page(ui);
        }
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
    let groups = if ok {
        serde_json::from_value::<Vec<Group>>(result["groups"].clone()).ok()
    } else {
        None
    };
    let Some(groups) = groups else {
        set_message_state(ui, MessageState::Failed);
        update_page(ui);
        return;
    };
    clear_box(&ui.message_groups);
    let scope = ui.scope.get();
    let offset = ui.offset.get();
    let total_chats = result["totalChats"].as_u64().unwrap_or(0);
    let total_messages = result["totalMessages"].as_u64().unwrap_or(0);
    let has_more = result["hasMore"].as_bool().unwrap_or(false);
    let query = folded(&query(ui));
    let limit = if scope == Scope::All {
        MESSAGE_CHATS_IN_ALL
    } else {
        PAGE_SIZE as usize
    };
    let mut shown = 0u64;
    for group in groups {
        if shown as usize >= limit {
            break;
        }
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
    if shown == 0 {
        set_message_state(ui, MessageState::Nothing);
        update_page(ui);
        return;
    }
    set_message_state(ui, MessageState::Found);
    let paginated = scope == Scope::Messages && (offset > 0 || has_more);
    let count = if paginated {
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
    ui.message_count.set_text(&count);
    ui.more
        .set_visible(scope == Scope::All && total_chats > shown);
    ui.footer.set_visible(paginated);
    ui.previous.set_sensitive(offset > 0);
    ui.next.set_sensitive(has_more);
    update_page(ui);
    if scope == Scope::Messages {
        let adjustment = ui.scroll.vadjustment();
        adjustment.set_value(adjustment.lower());
    }
    ui.message_status
        .announce(&count, gtk::AccessibleAnnouncementPriority::Low);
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
    let total_text = total.to_string();
    let summary = crate::i18n::tf(
        if total > hits.len() as u64 {
            "message_search_chat_more"
        } else {
            "message_search_chat_hits"
        },
        &[("count", &total_text)],
    );
    let mut targets = vec![Target::ChatSearch(chat.mid.clone())];
    list.append(&name_row(state, chat, Some(&summary)));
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
    ui.message_groups.append(&list);
}

fn activate(state: &AppState, ui: &GlobalSearchUi, target: Target) {
    let query = query(ui);
    ui.window.close();
    match target {
        Target::Chat(chat) => open_chat(state, &chat),
        Target::Message { chat, id } => history::jump_to_search_message(state, &chat, &id),
        Target::ChatSearch(mid) => {
            let chat = state
                .chats
                .borrow()
                .iter()
                .find(|chat| chat.mid == mid)
                .cloned();
            let Some(chat) = chat else {
                toast(state, &crate::i18n::t("reply_original_unavailable"));
                return;
            };
            open_chat(state, &chat);
            if state.current_chat.borrow().as_deref() == Some(mid.as_str()) {
                message_search::open_with_query(state, &query);
            }
        }
    }
    state.window.present();
}

pub(super) fn close(state: &AppState) {
    let ui = state.global_search_ui.borrow_mut().take();
    if let Some(ui) = ui {
        ui.closed.set(true);
        ui.window.close();
    }
}

/// Refresh the messages after one was unsent, since it may have been shown.
pub(super) fn unsent(state: &AppState) {
    let ui = state.global_search_ui.borrow().clone();
    if let Some(ui) = ui
        && ui.message_state.get() != MessageState::Off
    {
        load_messages(state, &ui, ui.offset.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat(mid: &str, name: &str) -> ChatInfo {
        serde_json::from_value(json!({ "mid": mid, "name": name })).unwrap()
    }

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

    #[test]
    fn names_starting_with_the_query_come_first() {
        let chats = [
            chat("c1", "Team Anna"),
            chat("u2", "Bob"),
            chat("u3", "Anna Lee"),
            chat("u4", "ＡＮＮＥ"),
        ];
        let found: Vec<&str> = matching(&chats, &folded("ann"))
            .into_iter()
            .map(|chat| chat.mid.as_str())
            .collect();
        assert_eq!(found, ["u3", "u4", "c1"]);
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
    fn fixture_search_everything() {
        use crate::ui::history::integration_tests::{
            fixture_state, message_json, screenshot, settle,
        };
        let (state, _) = fixture_state("global-search");
        *state.session_ready.borrow_mut() = true;
        let chats: Vec<ChatInfo> = [
            ("c-team", "Nhóm dự án Anh Đào", "group"),
            ("u-anh", "Anh Tuấn", "dm"),
            ("u-lan", "Lan Anh", "dm"),
            ("c-family", "Gia đình", "group"),
        ]
        .into_iter()
        .map(|(mid, name, kind)| {
            serde_json::from_value(json!({
                "mid": mid, "name": name, "kind": kind, "lastActivity": 1700000000000_i64,
                "preview": "Hẹn gặp lúc 7 giờ",
            }))
            .unwrap()
        })
        .collect();
        apply_chats(&state, chats, false);
        state.stack.set_visible_child_name("shell");
        state.window.present();
        let pictures = std::env::var_os("LINE_GTK_SEARCH_SCREENSHOTS").map(PathBuf::from);
        let capture = |widget: &gtk::Widget, name: &str| {
            if let Some(directory) = &pictures {
                std::fs::create_dir_all(directory).unwrap();
                settle();
                screenshot(widget, &directory.join(format!("{name}.png")));
            }
        };
        let wait = |ms: u64| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            while std::time::Instant::now() < deadline {
                settle();
            }
        };

        WidgetExt::activate_action(&state.window, &format!("win.{ACTION}"), None).unwrap();
        settle();
        let ui = state.global_search_ui.borrow().clone().unwrap();
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("idle"));
        capture(ui.window.upcast_ref(), "search-idle");
        friends_response(
            &state,
            &ui,
            true,
            &json!({"friends": [
                {"mid": "u-anh", "name": "Anh Tuấn"},
                {"mid": "u-anhthu", "name": "Anh Thư"},
                {"mid": "u-minh", "name": "Minh"},
            ]}),
        );

        ui.entry.set_text("anh");
        settle();
        // Names appear at once; messages wait for the reply.
        assert_eq!(ui.pages.visible_child_name().as_deref(), Some("results"));
        assert!(ui.chats.list.row_at_index(2).is_some());
        let chat_targets: Vec<String> = ui
            .chats
            .targets
            .borrow()
            .iter()
            .map(|target| match target {
                Target::Chat(chat) => chat.mid.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(chat_targets, ["u-anh", "c-team", "u-lan"]);
        // Anh Tuấn is already listed as a chat, so only Anh Thư remains.
        assert_eq!(ui.friends.targets.borrow().len(), 1);
        assert_eq!(ui.message_state.get(), MessageState::Loading);
        wait(400);
        let mut first = message_json(41);
        first["to"] = json!("c-team");
        first["text"] = json!("Anh gửi lại bản thiết kế mới nhé, mình xem trước buổi họp");
        let mut second = message_json(40);
        second["to"] = json!("c-team");
        second["text"] = json!("Bản này anh sửa phần đầu rồi");
        let mut file = message_json(30);
        file["to"] = json!("c-family");
        file["text"] = json!("");
        file["fileName"] = json!("Ảnh cưới anh chị.zip");
        let reply = json!({
            "groups": [
                {"chatMid": "c-team", "total": 7, "messages": [first, second]},
                {"chatMid": "c-family", "total": 1, "messages": [file]},
            ],
            "totalChats": 2, "totalMessages": 8, "offset": 0, "hasMore": false,
        });
        response(&state, &ui, ui.generation.get(), true, &reply);
        assert_eq!(ui.message_state.get(), MessageState::Found);
        assert_eq!(message_lists(&ui).len(), 2);
        capture(ui.window.upcast_ref(), "search-all");
        if pictures.is_some() {
            let style = libadwaita::StyleManager::default();
            style.set_color_scheme(libadwaita::ColorScheme::ForceDark);
            capture(ui.window.upcast_ref(), "search-all-dark");
            style.set_color_scheme(libadwaita::ColorScheme::Default);
        }

        select_scope(&ui, Scope::Messages);
        settle();
        assert!(!ui.chats.root.is_visible());
        assert!(!ui.friends.root.is_visible());
        assert_eq!(ui.message_state.get(), MessageState::Loading);
        response(&state, &ui, ui.generation.get(), true, &reply);
        capture(ui.window.upcast_ref(), "search-messages");

        select_scope(&ui, Scope::Friends);
        settle();
        assert_eq!(ui.message_state.get(), MessageState::Off);
        assert_eq!(ui.friends.targets.borrow().len(), 2);

        // Enter opens the first result.
        select_scope(&ui, Scope::All);
        settle();
        ui.entry.emit_by_name::<()>("activate", &[]);
        settle();
        assert!(state.global_search_ui.borrow().is_none());
        assert_eq!(state.current_chat.borrow().as_deref(), Some("u-anh"));
        state.window.destroy();
        let _ = state.sidecar.request("fixture_exit", None);
    }

    #[test]
    fn short_queries_only_search_messages_when_asked() {
        assert!(!Scope::All.searches_messages("a"));
        assert!(Scope::All.searches_messages("ab"));
        assert!(Scope::All.searches_messages("日本"));
        assert!(Scope::Messages.searches_messages("a"));
        assert!(!Scope::Chats.searches_messages("abc"));
        assert!(!Scope::Friends.searches_messages("abc"));
        assert_eq!(Scope::All.names_limit(), NAMES_IN_ALL);
        assert_eq!(Scope::Chats.names_limit(), NAMES_FILTERED);
    }
}
