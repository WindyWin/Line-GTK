use super::*;
use crate::protocol::{ConversationDetails, ConversationPerson as Person};
use std::cell::Cell;

const INVITE_LIMIT: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Details,
    Candidates,
    Invite,
}

#[derive(Clone)]
struct Ui {
    window: gtk::Window,
    account: String,
    mid: String,
    generation: u64,
    pages: gtk::Stack,
    title: libadwaita::WindowTitle,
    toasts: libadwaita::ToastOverlay,
    refresh: gtk::Button,
    invite: gtk::Button,
    back: gtk::Button,
    retry_candidates: gtk::Button,
    submit: gtk::Button,
    spinner: gtk::Spinner,
    status: gtk::Label,
    invite_status: gtk::Label,
    search: gtk::SearchEntry,
    search_friends: gtk::SearchEntry,
    tabs: gtk::Stack,
    member_tab: gtk::StackPage,
    pending_tab: gtk::StackPage,
    members: PeopleList,
    pending: PeopleList,
    candidates: PeopleList,
    selected: Rc<RefCell<HashSet<String>>>,
    busy: Rc<Cell<bool>>,
    loaded: Rc<Cell<bool>>,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn close() {
    if let Some(ui) = UI.with(|slot| slot.borrow_mut().take()) {
        user_profile::close_for_parent(&ui.window);
        ui.window.destroy();
    }
}

fn for_generation(generation: u64) -> Option<Ui> {
    UI.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|ui| ui.generation == generation)
            .cloned()
    })
}

fn active(state: &AppState, ui: &Ui) -> bool {
    *state.session_ready.borrow() && state.self_mid.borrow().as_deref() == Some(&ui.account)
}

fn search_key(text: &str) -> glib::GString {
    glib::normalize(
        glib::casefold(text.trim()),
        glib::NormalizeMode::DefaultCompose,
    )
}

#[derive(Clone)]
struct PeopleList {
    rows: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    placeholder: gtk::Label,
    empty_key: &'static str,
    query: Rc<RefCell<glib::GString>>,
}

impl PeopleList {
    fn new(empty_key: &'static str) -> Self {
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .valign(gtk::Align::Start)
            .build();
        let placeholder = gtk::Label::builder()
            .label(crate::i18n::t(empty_key))
            .wrap(true)
            .justify(gtk::Justification::Center)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["dim-label"])
            .build();
        rows.set_placeholder(Some(&placeholder));
        let query = Rc::new(RefCell::new(search_key("")));
        let term = query.clone();
        rows.set_filter_func(move |row| {
            let term = term.borrow();
            term.is_empty()
                || row
                    .downcast_ref::<libadwaita::ActionRow>()
                    .is_some_and(|row| search_key(&row.title()).contains(term.as_str()))
        });
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&rows)
            .build();
        Self {
            rows,
            scroll,
            placeholder,
            empty_key,
            query,
        }
    }

    fn filter(&self, text: &str) {
        let query = search_key(text);
        self.placeholder
            .set_text(&crate::i18n::t(if query.is_empty() {
                self.empty_key
            } else {
                "group_search_no_matches"
            }));
        *self.query.borrow_mut() = query;
        self.rows.invalidate_filter();
        self.scroll.vadjustment().set_value(0.0);
    }

    fn clear(&self) {
        while let Some(row) = self.rows.row_at_index(0) {
            self.rows.remove(&row);
        }
    }
}

fn populate(
    list: &PeopleList,
    mut people: Vec<Person>,
    row: impl Fn(&Person) -> libadwaita::ActionRow,
) {
    people.sort_by_cached_key(|person| {
        (
            glib::CollationKey::from(search_key(&person.name)),
            person.mid.clone(),
        )
    });
    list.clear();
    for person in &people {
        list.rows.append(&row(person));
    }
}

fn person_row(state: &AppState, person: &Person, account: &str) -> libadwaita::ActionRow {
    let row = libadwaita::ActionRow::builder()
        .title(&person.name)
        .use_markup(false)
        .title_lines(1)
        .tooltip_text(&person.name)
        .subtitle(if person.mid == account {
            crate::i18n::t("group_member_you")
        } else {
            String::new()
        })
        .build();
    let avatar = user_profile::list_avatar(state, &person.mid, &person.name);
    avatar.set_valign(gtk::Align::Center);
    row.add_prefix(&avatar);
    row
}

#[derive(Clone, Copy)]
enum MemberAction {
    Profile,
    Message,
    Mention,
    CopyName,
}

impl MemberAction {
    fn name(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Message => "message",
            Self::Mention => "mention",
            Self::CopyName => "copy-name",
        }
    }

    fn label(self) -> String {
        crate::i18n::t(match self {
            Self::Profile => "group_member_view_profile",
            Self::Message => "user_profile_send_message",
            Self::Mention => "group_member_mention",
            Self::CopyName => "group_member_copy_name",
        })
    }

    fn detailed_name(self) -> String {
        format!("member.{}", self.name())
    }
}

fn can_mention(state: &AppState, ui: &Ui) -> bool {
    state.current_chat.borrow().as_deref() == Some(ui.mid.as_str())
        && state.composer_stack.visible_child_name().as_deref() == Some("compose")
}

fn handle_member_action(state: &AppState, ui: &Ui, action: MemberAction, mid: &str, name: &str) {
    match action {
        MemberAction::Profile => user_profile::open_member(state, mid, name, &ui.window),
        MemberAction::Message if mid != ui.account => {
            if let Some(chat) = user_profile::chat_for(state, mid)
                && !hidden_chats::is_hidden(state, mid)
            {
                open_chat(state, &chat);
            }
        }
        MemberAction::Mention if mid != ui.account && can_mention(state, ui) => {
            close();
            mentions::insert_member(state, mid, name);
        }
        MemberAction::CopyName => {
            ui.window.clipboard().set_text(name);
            ui.toasts
                .add_toast(crate::ui::toasts::plain(&crate::i18n::t(
                    "group_member_name_copied",
                )));
        }
        _ => {}
    }
}

fn wire_member_actions(state: &AppState, ui: &Ui) {
    let actions = gio::SimpleActionGroup::new();
    for kind in [
        MemberAction::Profile,
        MemberAction::Message,
        MemberAction::Mention,
        MemberAction::CopyName,
    ] {
        let action =
            gio::SimpleAction::new(kind.name(), Some(glib::VariantTy::new("(ss)").unwrap()));
        let state = state.clone();
        let generation = ui.generation;
        action.connect_activate(move |_, param| {
            if let Some((mid, name)) = param.and_then(|param| param.get::<(String, String)>())
                && let Some(ui) = for_generation(generation).filter(|ui| active(&state, ui))
                && mentions::is_user_mid(&mid)
            {
                handle_member_action(&state, &ui, kind, &mid, &name);
            }
        });
        actions.add_action(&action);
    }
    ui.window.insert_action_group("member", Some(&actions));
}

fn member_row(state: &AppState, ui: &Ui, person: &Person) -> libadwaita::ActionRow {
    let row = person_row(state, person, &ui.account);
    let target = (person.mid.as_str(), person.name.as_str()).to_variant();
    row.set_activatable(true);
    let profile_target = target.clone();
    row.connect_activated(move |row| {
        let _ = row.activate_action("member.profile", Some(&profile_target));
    });
    let is_self = person.mid == ui.account;
    let message = !is_self
        && user_profile::chat_for(state, &person.mid).is_some()
        && !hidden_chats::is_hidden(state, &person.mid);
    let mention = !is_self && can_mention(state, ui);
    let quick_action = if message {
        Some(MemberAction::Message)
    } else if mention {
        Some(MemberAction::Mention)
    } else {
        None
    };
    if let Some(action) = quick_action {
        let button = gtk::Button::builder()
            .label(action.label())
            .action_name(action.detailed_name())
            .action_target(&target)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&button);
    }
    let menu = gio::Menu::new();
    let append = |action: MemberAction| {
        let item = gio::MenuItem::new(Some(&action.label()), None);
        item.set_action_and_target_value(Some(&action.detailed_name()), Some(&target));
        menu.append_item(&item);
    };
    append(MemberAction::Profile);
    if message && mention {
        append(MemberAction::Mention);
    }
    append(MemberAction::CopyName);
    let label = crate::i18n::tf("group_member_actions", &[("name", &person.name)]);
    let overflow = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(&label)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    overflow.set_create_popup_func(move |button| button.set_menu_model(Some(&menu)));
    overflow.update_property(&[gtk::accessible::Property::Label(&label)]);
    row.add_suffix(&overflow);
    row
}

fn search_entry(key: &str) -> gtk::SearchEntry {
    let label = crate::i18n::t(key);
    let entry = gtk::SearchEntry::builder().placeholder_text(&label).build();
    entry.update_property(&[gtk::accessible::Property::Label(&label)]);
    entry
}

fn icon_button(icon: &str, key: &str) -> gtk::Button {
    let label = crate::i18n::t(key);
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(&label)
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
    button
}

fn page() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build()
}

fn status_label() -> gtk::Label {
    gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .hexpand(true)
        .visible(false)
        .build()
}

fn set_status(label: &gtk::Label, key: Option<&str>) {
    label.set_text(&key.map(crate::i18n::t).unwrap_or_default());
    label.set_visible(key.is_some());
}

fn set_page(ui: &Ui, picking: bool) {
    let (page, key) = if picking {
        ("invite", "group_invite_friends")
    } else {
        ("roster", "group_members")
    };
    let title = crate::i18n::t(key);
    ui.title.set_title(&title);
    ui.window.set_title(Some(&title));
    ui.pages.set_visible_child_name(page);
    ui.back.set_visible(picking);
    ui.refresh.set_visible(!picking);
    if picking {
        ui.search_friends.grab_focus();
    } else {
        ui.search.grab_focus();
    }
}

fn return_to_roster(ui: &Ui) {
    ui.selected.borrow_mut().clear();
    ui.candidates.clear();
    set_status(&ui.invite_status, None);
    set_page(ui, false);
}

fn go_back(generation: u64) {
    if let Some(ui) = for_generation(generation) {
        if ui.pages.visible_child_name().as_deref() == Some("invite") {
            if !ui.busy.get() {
                return_to_roster(&ui);
            }
        } else {
            close();
        }
    }
}

fn update_submit(submit: &gtk::Button, count: usize, busy: bool) {
    submit.set_label(&crate::i18n::tf(
        "group_send_invitations",
        &[("n", &count.to_string())],
    ));
    submit.set_sensitive(!busy && (1..=INVITE_LIMIT).contains(&count));
}

fn set_busy(ui: &Ui, busy: bool) {
    ui.busy.set(busy);
    ui.spinner.set_spinning(busy);
    ui.spinner.set_visible(busy);
    ui.refresh.set_sensitive(!busy);
    ui.invite.set_sensitive(!busy && ui.loaded.get());
    ui.candidates.rows.set_sensitive(!busy);
    ui.retry_candidates.set_sensitive(!busy);
    ui.back.set_sensitive(!busy);
    update_submit(&ui.submit, ui.selected.borrow().len(), busy);
}

fn send(state: &AppState, ui: &Ui, request: Request) {
    if !active(state, ui) || ui.busy.get() {
        return;
    }
    let (method, status, key) = match request {
        Request::Details => (
            "get_conversation_settings",
            &ui.status,
            "group_settings_loading",
        ),
        Request::Candidates => (
            "get_group_invite_candidates",
            &ui.invite_status,
            "group_invite_candidates_loading",
        ),
        Request::Invite => ("invite_chat_members", &ui.invite_status, "group_inviting"),
    };
    let mut params = serde_json::json!({"chatMid": ui.mid});
    if request == Request::Invite {
        let mut mids: Vec<_> = ui.selected.borrow().iter().cloned().collect();
        if !(1..=INVITE_LIMIT).contains(&mids.len()) {
            return;
        }
        mids.sort();
        params["mids"] = serde_json::json!(mids);
    }
    set_status(status, Some(key));
    ui.retry_candidates.set_visible(false);
    set_busy(ui, true);
    match state.sidecar.request(method, Some(params)) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::ConversationSettings {
                    account: ui.account.clone(),
                    chat_mid: ui.mid.clone(),
                    generation: ui.generation,
                    request,
                },
            );
        }
        Err(_) => failed(ui, request),
    }
}

fn failed(ui: &Ui, request: Request) {
    set_busy(ui, false);
    match request {
        Request::Details => set_status(&ui.status, Some("group_settings_failed")),
        Request::Candidates | Request::Invite => {
            let key = if request == Request::Invite {
                "group_invite_failed"
            } else {
                "group_invite_candidates_failed"
            };
            set_status(&ui.invite_status, Some(key));
            ui.retry_candidates.set_visible(true);
        }
    }
}

pub(super) fn open(state: &AppState, chat: &ChatInfo) {
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    let generation = GENERATION.with(|counter| {
        let generation = counter.get().wrapping_add(1);
        counter.set(generation);
        generation
    });
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .destroy_with_parent(true)
        .modal(true)
        .default_width(480)
        .default_height(620)
        .build();
    crate::ui::theme::scope(&window);
    let title = libadwaita::WindowTitle::new(&crate::i18n::t("group_members"), &chat.name);
    let header = libadwaita::HeaderBar::builder()
        .title_widget(&title)
        .build();
    let refresh = icon_button("view-refresh-symbolic", "group_settings_refresh");
    let back = icon_button("go-previous-symbolic", "group_invite_back");
    let spinner = gtk::Spinner::new();
    header.pack_start(&back);
    header.pack_end(&refresh);
    header.pack_end(&spinner);
    window.set_titlebar(Some(&header));

    let roster = page();
    let members = PeopleList::new("group_no_members");
    let pending = PeopleList::new("group_no_invitations");
    let tabs = gtk::Stack::builder().vexpand(true).visible(false).build();
    let member_tab = tabs.add_titled(
        &members.scroll,
        Some("members"),
        &crate::i18n::t("group_members"),
    );
    let pending_tab = tabs.add_titled(
        &pending.scroll,
        Some("pending"),
        &crate::i18n::t("group_pending_invitations"),
    );
    let switcher = gtk::StackSwitcher::builder()
        .stack(&tabs)
        .hexpand(true)
        .halign(gtk::Align::Start)
        .build();
    let invite = gtk::Button::with_label(&crate::i18n::t("group_invite_friends"));
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    toolbar.add_css_class("line-roster-controls");
    toolbar.append(&switcher);
    toolbar.append(&invite);
    let search = search_entry("group_search_people");
    let status = status_label();
    roster.append(&toolbar);
    roster.append(&search);
    roster.append(&status);
    roster.append(&tabs);

    let picker = page();
    let search_friends = search_entry("friends_search");
    let invite_status = status_label();
    let retry_candidates = icon_button("view-refresh-symbolic", "group_invite_candidates_refresh");
    let picker_feedback = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    picker_feedback.append(&invite_status);
    picker_feedback.append(&retry_candidates);
    retry_candidates.set_visible(false);
    let candidates = PeopleList::new("group_no_candidates");
    candidates.scroll.set_visible(false);
    let candidate_area = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .build();
    candidate_area.append(&candidates.scroll);
    let submit = gtk::Button::builder()
        .halign(gtk::Align::End)
        .css_classes(["suggested-action"])
        .build();
    picker.append(&search_friends);
    picker.append(&picker_feedback);
    picker.append(&candidate_area);
    picker.append(&submit);

    let pages = gtk::Stack::builder().vhomogeneous(false).build();
    pages.add_named(&roster, Some("roster"));
    pages.add_named(&picker, Some("invite"));
    let toasts = libadwaita::ToastOverlay::new();
    toasts.set_child(Some(&pages));
    window.set_child(Some(&toasts));
    let ui = Ui {
        window,
        account,
        mid: chat.mid.clone(),
        generation,
        pages,
        title,
        toasts,
        refresh,
        invite,
        back,
        retry_candidates,
        submit,
        spinner,
        status,
        invite_status,
        search,
        search_friends,
        tabs,
        member_tab,
        pending_tab,
        members,
        pending,
        candidates,
        selected: Rc::new(RefCell::new(HashSet::new())),
        busy: Rc::new(Cell::new(false)),
        loaded: Rc::new(Cell::new(false)),
    };
    wire(state, &ui);
    UI.with(|slot| *slot.borrow_mut() = Some(ui.clone()));
    set_page(&ui, false);
    send(state, &ui, Request::Details);
    ui.window.present();
}

fn wire(state: &AppState, ui: &Ui) {
    let generation = ui.generation;
    let members = ui.members.clone();
    let pending = ui.pending.clone();
    ui.search.connect_search_changed(move |entry| {
        members.filter(&entry.text());
        pending.filter(&entry.text());
    });
    ui.search.connect_activate(move |entry| {
        if !entry.text().trim().is_empty()
            && let Some(ui) = for_generation(generation)
            && ui.tabs.visible_child_name().as_deref() == Some("members")
        {
            // SearchEntry can emit activate before its debounced search-changed signal.
            ui.members.filter(&entry.text());
            let mut rows = (0..).map_while(|index| ui.members.rows.row_at_index(index));
            if let Some(row) = rows
                .find(|row| row.is_child_visible())
                .and_downcast::<libadwaita::ActionRow>()
            {
                libadwaita::prelude::ActionRowExt::activate(&row);
            }
        }
    });
    let candidates = ui.candidates.clone();
    ui.search_friends
        .connect_search_changed(move |entry| candidates.filter(&entry.text()));

    let s = state.clone();
    ui.invite.connect_clicked(move |_| {
        if let Some(ui) = for_generation(generation).filter(|ui| active(&s, ui) && !ui.busy.get()) {
            ui.search_friends.set_text("");
            ui.candidates.filter("");
            ui.candidates.scroll.set_visible(false);
            set_page(&ui, true);
            send(&s, &ui, Request::Candidates);
        }
    });
    for (button, request) in [
        (&ui.refresh, Request::Details),
        (&ui.retry_candidates, Request::Candidates),
        (&ui.submit, Request::Invite),
    ] {
        let s = state.clone();
        button.connect_clicked(move |_| {
            if let Some(ui) = for_generation(generation) {
                send(&s, &ui, request);
            }
        });
    }
    ui.back.connect_clicked(move |_| go_back(generation));
    for entry in [&ui.search, &ui.search_friends] {
        entry.connect_stop_search(move |_| go_back(generation));
    }
    ui.window.connect_close_request(|_| {
        close();
        glib::Propagation::Stop
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gdk::Key::Escape {
            go_back(generation);
        } else if key == gdk::Key::f
            && modifiers.contains(gdk::ModifierType::CONTROL_MASK)
            && let Some(ui) = for_generation(generation)
        {
            let entry = if ui.pages.visible_child_name().as_deref() == Some("invite") {
                &ui.search_friends
            } else {
                &ui.search
            };
            entry.grab_focus();
        } else {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    });
    ui.window.add_controller(keys);
    wire_member_actions(state, ui);
}

pub(super) fn response(
    state: &AppState,
    account: &str,
    mid: &str,
    generation: u64,
    request: Request,
    ok: bool,
    result: &serde_json::Value,
) {
    let Some(ui) = for_generation(generation)
        .filter(|ui| ui.account == account && ui.mid == mid && active(state, ui))
    else {
        return;
    };
    if !ok
        || (request != Request::Details
            && result.get("chatMid").and_then(|v| v.as_str()) != Some(mid))
    {
        failed(&ui, request);
        return;
    }
    match request {
        Request::Details => {
            let Ok(details) = serde_json::from_value::<ConversationDetails>(result.clone()) else {
                failed(&ui, request);
                return;
            };
            if details.chat_mid != mid {
                failed(&ui, request);
                return;
            }
            let count = details.members.len();
            ui.member_tab.set_title(&crate::i18n::tf(
                "group_members_count",
                &[("n", &count.to_string())],
            ));
            ui.pending_tab.set_title(&crate::i18n::tf(
                "group_invitees_count",
                &[("n", &details.invitees.len().to_string())],
            ));
            populate(&ui.members, details.members, |person| {
                member_row(state, &ui, person)
            });
            populate(&ui.pending, details.invitees, |person| {
                person_row(state, person, &ui.account)
            });
            ui.title.set_subtitle(&details.name);
            set_status(&ui.status, None);
            ui.loaded.set(true);
            ui.tabs.set_visible(true);
            conversation_settings::update_count(state, mid, count);
        }
        Request::Candidates => {
            let Some(people) = result
                .get("candidates")
                .cloned()
                .and_then(|value| serde_json::from_value::<Vec<Person>>(value).ok())
            else {
                failed(&ui, request);
                return;
            };
            let hint = (!people.is_empty()).then_some("group_choose_friends");
            let eligible: HashSet<_> = people.iter().map(|person| &person.mid).collect();
            ui.selected
                .borrow_mut()
                .retain(|mid| eligible.contains(mid));
            populate(&ui.candidates, people, |person| {
                candidate_row(state, &ui, person)
            });
            set_status(&ui.invite_status, hint);
            ui.candidates.scroll.set_visible(true);
        }
        Request::Invite => {
            return_to_roster(&ui);
            ui.toasts
                .add_toast(crate::ui::toasts::plain(&crate::i18n::t(
                    "group_invite_done",
                )));
            set_busy(&ui, false);
            send(state, &ui, Request::Details);
            return;
        }
    }
    set_busy(&ui, false);
}

fn candidate_row(state: &AppState, ui: &Ui, person: &Person) -> libadwaita::ActionRow {
    let row = person_row(state, person, &ui.account);
    let check = gtk::CheckButton::builder()
        .active(ui.selected.borrow().contains(&person.mid))
        .valign(gtk::Align::Center)
        .build();
    check.update_property(&[gtk::accessible::Property::Label(&person.name)]);
    let selected = ui.selected.clone();
    let submit = ui.submit.clone();
    let mid = person.mid.clone();
    check.connect_toggled(move |check| {
        if check.is_active() {
            if selected.borrow().len() == INVITE_LIMIT {
                check.set_active(false);
                return;
            }
            selected.borrow_mut().insert(mid.clone());
        } else {
            selected.borrow_mut().remove(&mid);
        }
        update_submit(&submit, selected.borrow().len(), false);
    });
    row.add_suffix(&check);
    row.set_activatable_widget(Some(&check));
    row.set_activatable(true);
    row
}

#[cfg(test)]
#[path = "group_members_test.rs"]
mod tests;
