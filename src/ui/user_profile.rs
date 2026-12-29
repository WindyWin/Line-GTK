use super::*;
use crate::protocol::UserProfile;
use serde_json::json;
use std::cell::Cell;

struct Ui {
    dialog: libadwaita::Dialog,
    parent: glib::WeakRef<gtk::Window>,
    mid: String,
    generation: u64,
    portrait: profile_card::Portrait,
    avatar: gtk::Button,
    /// The picture on disk, once there is one to look at.
    avatar_path: Rc<RefCell<Option<String>>>,
    name: gtk::Label,
    status: gtk::Label,
    note: gtk::Label,
    message: gtk::Button,
    add: Action,
    /// Unknown until the profile has loaded.
    friend: Cell<Option<bool>>,
    kind: RefCell<String>,
    block: Action,
    blocked: gtk::Label,
    rename: Action,
    /// The name they chose on LINE, and this user's nickname for them.
    line_name: RefCell<String>,
    nickname: RefCell<String>,
}

impl Ui {
    fn show_avatar(&self, path: &str) {
        self.portrait.show_still(path);
        *self.avatar_path.borrow_mut() = Some(path.to_string());
        self.avatar.set_can_target(true);
        self.avatar.set_focusable(true);
    }

    /// Anyone can be written to; whoever is not a friend can also be added.
    fn refresh_actions(&self, state: &AppState) {
        let blocked = contact_blocks::blocked(state, &self.mid) == Some(true);
        let add = self.friend.get() == Some(false) && !blocked;
        self.add.button.set_visible(add);
        // LINE keeps nicknames for friends only.
        self.rename
            .button
            .set_visible(self.friend.get() == Some(true));
        // Only the first choice is green.
        if add {
            self.message.remove_css_class("line-profile-primary");
        } else {
            self.message.add_css_class("line-profile-primary");
        }
    }

    fn set_name(&self, name: &str) {
        self.name.set_text(name);
        if let Some(still) = self.portrait.still.upgrade() {
            avatars::set_name(&still, name);
        }
    }
}

/// A round button on the cover with its label underneath.
struct Action {
    button: gtk::Button,
    label: gtk::Label,
}

impl Action {
    fn new(name: &str, icon: &str, key: &str) -> Self {
        let label = gtk::Label::builder()
            .label(crate::i18n::t(key))
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .max_width_chars(11)
            .css_classes(["caption"])
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        content.append(
            &gtk::Image::builder()
                .icon_name(icon)
                .pixel_size(20)
                .halign(gtk::Align::Center)
                .css_classes(["line-profile-action-icon"])
                .build(),
        );
        content.append(&label);
        let button = gtk::Button::builder()
            .name(name)
            .child(&content)
            .valign(gtk::Align::Start)
            .css_classes(["flat", "line-profile-text", "line-profile-action"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&label.text())]);
        Self { button, label }
    }

    fn set_label(&self, key: &str) {
        let text = crate::i18n::t(key);
        self.label.set_text(&text);
        self.button
            .update_property(&[gtk::accessible::Property::Label(&text)]);
    }
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static HEADER_AVATAR: RefCell<Option<(gtk::Overlay, gtk::Picture)>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static ROW_AVATARS: RefCell<HashMap<String, Vec<glib::WeakRef<gtk::Picture>>>> =
        RefCell::new(HashMap::new());
}

pub(super) fn close() {
    if let Some(ui) = UI.with(|ui| ui.borrow_mut().take()) {
        ui.dialog.force_close();
    }
}

pub(super) fn close_for_parent(parent: &gtk::Window) {
    let attached = UI.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|ui| ui.parent.upgrade().as_ref() == Some(parent))
    });
    if attached {
        close();
    }
}

/// The picture on disk of anyone seen so far, in the chat list or not.
pub(super) fn known_avatar(state: &AppState, mid: &str) -> Option<String> {
    let path = if state.self_mid.borrow().as_deref() == Some(mid) {
        state.self_avatar_path.borrow().clone()
    } else {
        None
    };
    path.or_else(|| {
        let paths = state.avatar_paths.borrow();
        paths.get(mid).map(|(path, _)| path.clone())
    })
    .or_else(|| chat_for(state, mid).and_then(|chat| chat.avatar_path))
    .filter(|p| std::path::Path::new(p).exists())
}

/// Keep an announced picture; false when it is the one already known.
pub(super) fn remember_avatar(state: &AppState, mid: &str, path: &str) -> bool {
    let Ok(file) = std::fs::metadata(path) else {
        return false;
    };
    let next = (path.to_string(), file.modified().ok());
    let previous = state
        .avatar_paths
        .borrow_mut()
        .insert(mid.to_string(), next.clone());
    previous != Some(next)
}

fn avatar_picture(class: &str) -> gtk::Picture {
    gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .css_classes(["line-avatar", class])
        .build()
}

fn avatar_frame(size: i32, class: &str, name: &str) -> (gtk::Box, gtk::Picture) {
    let frame = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .css_classes(["line-avatar-frame", class])
        .build();
    let picture = avatar_picture(class);
    frame.append(&avatars::wrap(&picture, name, size));
    (frame, picture)
}

fn pointer(widget: &impl IsA<gtk::Widget>, state: &AppState, mid: &str) {
    widget.set_cursor_from_name(Some("pointer"));
    let click = gtk::GestureClick::builder().button(1).build();
    let (state, mid) = (state.clone(), mid.to_string());
    click.connect_released(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open(&state, &mid);
    });
    widget.add_controller(click);
}

pub(super) fn wire_link(state: &AppState, widget: &impl IsA<gtk::Widget>, mid: &str) {
    pointer(widget, state, mid);
}

pub(super) fn profile_mid_for_chat(chat: &ChatInfo) -> Option<&str> {
    (mentions::is_user_mid(&chat.mid) && !matches!(chat.kind.as_str(), "group" | "room" | "bot"))
        .then_some(chat.mid.as_str())
}

pub(super) fn wire_header(state: &AppState, widget: &impl IsA<gtk::Widget>) {
    let click = gtk::GestureClick::builder().button(1).build();
    let state = state.clone();
    click.connect_released(move |gesture, _, _, _| {
        let mid = {
            let current = state.current_chat.borrow();
            let chats = state.chats.borrow();
            current
                .as_deref()
                .and_then(|mid| chats.iter().find(|chat| chat.mid == mid))
                .and_then(|chat| profile_mid_for_chat(chat).map(str::to_string))
        };
        if let Some(mid) = mid {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open(&state, &mid);
        }
    });
    widget.add_controller(click);
}

pub(super) fn update_header(state: &AppState, chat: Option<&ChatInfo>) {
    let mid = chat.and_then(profile_mid_for_chat);
    let clickable = mid.is_some();
    state.chat_avatar_frame.set_visible(clickable);
    if clickable {
        state.chat_header.add_css_class("line-chat-header-link");
        state.chat_header.set_cursor_from_name(Some("pointer"));
        state
            .chat_header
            .set_tooltip_text(Some(&crate::i18n::t("user_profile_open_hint")));
    } else {
        state.chat_header.remove_css_class("line-chat-header-link");
        state.chat_header.set_cursor_from_name(None);
        state.chat_header.set_tooltip_text(None);
    }
    if let Some((old, _)) = HEADER_AVATAR.with(|h| h.borrow_mut().take()) {
        state.chat_avatar_frame.remove(&old);
    }
    let Some(chat) = chat.filter(|_| clickable) else {
        return;
    };
    let picture = avatar_picture("line-avatar-xs");
    let overlay = avatars::wrap(&picture, &chat.name, 32);
    state.chat_avatar_frame.append(&overlay);
    if let Some(path) = chat
        .avatar_path
        .as_ref()
        .filter(|p| std::path::Path::new(p).exists())
    {
        attach_texture_async(picture.clone(), path.clone(), 64);
    }
    HEADER_AVATAR.with(|h| *h.borrow_mut() = Some((overlay, picture)));
}

pub(super) fn header_avatar_ready(state: &AppState, mid: &str, path: &str) {
    if !std::path::Path::new(path).exists() {
        return;
    }
    let active = state.current_chat.borrow().as_deref() == Some(mid);
    if !active {
        return;
    }
    if let Some((_, picture)) = HEADER_AVATAR.with(|h| h.borrow().clone()) {
        attach_texture_async(picture, path.to_string(), 64);
    }
}

/// A small round picture for a list, filled in when it arrives.
pub(super) fn list_avatar(state: &AppState, mid: &str, name: &str) -> gtk::Box {
    let (frame, picture) = avatar_frame(32, "line-avatar-xs", name);
    if let Some(path) = known_avatar(state, mid) {
        attach_texture_async(picture.clone(), path, 64);
    }
    ROW_AVATARS.with(|map| {
        let mut map = map.borrow_mut();
        let list = map.entry(mid.to_string()).or_default();
        list.retain(|weak| weak.upgrade().is_some());
        list.push(picture.downgrade());
    });
    frame
}

/// The same picture, opening the person's profile when clicked.
pub(super) fn row_avatar(state: &AppState, mid: &str) -> gtk::Box {
    let frame = list_avatar(state, mid, &message_senders::name(state, mid));
    pointer(&frame, state, mid);
    frame
}

pub(super) fn avatar_ready(mid: &str, path: &str) {
    if !std::path::Path::new(path).exists() {
        return;
    }
    let pictures: Vec<gtk::Picture> = ROW_AVATARS.with(|map| {
        let mut map = map.borrow_mut();
        let Some(list) = map.get_mut(mid) else {
            return Vec::new();
        };
        list.retain(|weak| weak.upgrade().is_some());
        list.iter().filter_map(|weak| weak.upgrade()).collect()
    });
    for picture in pictures {
        attach_texture_async(picture, path.to_string(), 64);
    }
    UI.with(|ui| {
        if let Some(ui) = ui.borrow().as_ref()
            && ui.mid == mid
        {
            ui.show_avatar(path);
        }
    });
}

pub(super) fn name_ready(mid: &str, name: &str) {
    ROW_AVATARS.with(|map| {
        if let Some(pictures) = map.borrow().get(mid) {
            for picture in pictures.iter().filter_map(glib::WeakRef::upgrade) {
                avatars::set_name(&picture, name);
            }
        }
    });
    UI.with(|ui| {
        if let Some(ui) = ui.borrow().as_ref()
            && ui.mid == mid
        {
            ui.set_name(name);
        }
    });
}

pub(super) fn refresh_block(state: &AppState) {
    UI.with(|ui| {
        let ui = ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let blocked = contact_blocks::blocked(state, &ui.mid);
        ui.block.button.set_sensitive(blocked.is_some());
        ui.block.set_label(if blocked == Some(true) {
            "unblock_contact"
        } else {
            "block_contact"
        });
        ui.blocked.set_visible(blocked == Some(true));
        ui.refresh_actions(state);
    });
}

/// The open profile of this user, to show a question about them over it.
pub(super) fn showing(mid: &str) -> Option<gtk::Widget> {
    UI.with(|ui| {
        ui.borrow()
            .as_ref()
            .filter(|ui| ui.mid == mid)
            .map(|ui| ui.dialog.clone().upcast())
    })
}

pub(super) fn chat_for(state: &AppState, mid: &str) -> Option<ChatInfo> {
    state.chats.borrow().iter().find(|c| c.mid == mid).cloned()
}

pub(super) fn open(state: &AppState, mid: &str) {
    open_profile(state, mid, state.window.upcast_ref(), None);
}

pub(super) fn open_member(state: &AppState, mid: &str, name: &str, parent: &gtk::Window) {
    open_profile(state, mid, parent, Some(name));
}

fn open_profile(state: &AppState, mid: &str, parent: &gtk::Window, name: Option<&str>) {
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    if !*state.session_ready.borrow() || !mentions::is_user_mid(mid) {
        return;
    }
    close();
    let generation = GENERATION.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    if account == mid {
        // The member list would stay on top of the editor and its pickers.
        if parent != state.window.upcast_ref::<gtk::Window>() {
            group_members::close();
        }
        profile_edit::open(state);
        return;
    }
    let display_name = name.map_or_else(|| message_senders::name(state, mid), str::to_owned);
    let screen = profile_card::Screen::new(
        state,
        &crate::i18n::t("user_profile_title"),
        "user_profile_cover_video",
    );
    let (stack, portrait) = profile_card::Portrait::new(&display_name, "user_profile_avatar_video");
    let avatar = gtk::Button::builder()
        .name("user_profile_avatar")
        .child(&stack)
        .halign(gtk::Align::Center)
        .tooltip_text(crate::i18n::t("my_profile_view_picture"))
        .can_target(false)
        .focusable(false)
        .css_classes(["line-profile-avatar"])
        .build();
    let avatar_path = Rc::new(RefCell::new(None::<String>));
    {
        let (state, video, path) = (state.clone(), portrait.video.clone(), avatar_path.clone());
        avatar.connect_clicked(move |button| {
            if let Some(video) = video.path() {
                profile_edit::view_video(&state, button, &video);
            } else if let Some(path) = path.borrow().as_deref()
                && let Some(window) = button.root().and_downcast::<gtk::Window>()
            {
                media::open_media_viewer_for(&state, &window, path, "IMAGE", "avatar.jpg", None);
            }
        });
    }
    let text = |class: &str| {
        gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .max_width_chars(30)
            .selectable(true)
            .halign(gtk::Align::Center)
            .margin_start(24)
            .margin_end(24)
            .css_classes([class, "line-profile-text"])
            .build()
    };
    let name = text("title-1");
    name.set_text(&display_name);
    name.set_margin_top(8);
    let status = text("body");
    status.set_visible(false);
    let note = profile_card::note();
    let blocked = gtk::Label::builder()
        .label(crate::i18n::t("contact_blocked"))
        .halign(gtk::Align::Center)
        .margin_top(4)
        .visible(false)
        .css_classes(["caption-heading", "line-profile-blocked"])
        .build();

    let message = Action::new(
        "user_profile_send_message",
        "line-profile-message-symbolic",
        "user_profile_send_message",
    )
    .button;
    {
        let (state, mid) = (state.clone(), mid.to_string());
        message.connect_clicked(move |_| {
            let chat = chat_for(&state, &mid).or_else(|| new_chat(&mid));
            if let Some(chat) = chat {
                close();
                open_chat(&state, &chat);
            }
        });
    }
    let add = Action::new(
        "user_profile_add_friend",
        "line-profile-add-friend-symbolic",
        "add_friend",
    );
    add.button.add_css_class("line-profile-primary");
    {
        let (state, mid) = (state.clone(), mid.to_string());
        add.button
            .connect_clicked(move |_| add_friend(&state, &mid, generation));
    }
    let copy = Action::new(
        "user_profile_copy_id",
        "line-profile-copy-symbolic",
        "user_profile_copy_id",
    );
    copy.button.set_tooltip_text(Some(mid));
    {
        let (state, mid) = (state.clone(), mid.to_string());
        let label = copy.label.downgrade();
        copy.button.connect_clicked(move |_| {
            state.window.clipboard().set_text(&mid);
            // Said on the button: a toast would be behind the profile.
            if let Some(label) = label.upgrade() {
                label.set_text(&crate::i18n::t("user_profile_id_copied"));
            }
        });
    }
    let block = Action::new(
        "user_profile_block",
        "line-profile-block-symbolic",
        "block_contact",
    );
    {
        let (state, mid) = (state.clone(), mid.to_string());
        block.button.connect_clicked(move |_| {
            let blocked = contact_blocks::blocked(&state, &mid) == Some(true);
            contact_blocks::change(&state, &mid, !blocked);
        });
    }
    let rename = Action::new(
        "user_profile_rename",
        "line-profile-rename-symbolic",
        "user_profile_rename",
    );
    rename.button.set_visible(false);
    {
        let (state, mid) = (state.clone(), mid.to_string());
        rename
            .button
            .connect_clicked(move |_| ask_nickname(&state, &mid, generation));
    }
    let actions = gtk::Box::builder()
        .homogeneous(true)
        .halign(gtk::Align::Center)
        .margin_top(20)
        .margin_start(12)
        .margin_end(12)
        .build();
    for button in [
        &add.button,
        &message,
        &rename.button,
        &copy.button,
        &block.button,
    ] {
        actions.append(button);
    }
    screen.body.append(&avatar);
    for label in [&name, &blocked, &status, &note] {
        screen.body.append(label);
    }
    screen.body.append(&actions);
    screen.dialog.connect_closed(move |_| {
        UI.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_some_and(|ui| ui.generation == generation) {
                slot.take();
            }
        });
    });
    // Otherwise the name takes the focus and shows up selected.
    screen.dialog.set_focus(Some(&message));

    let ui = Ui {
        dialog: screen.dialog.clone(),
        parent: parent.downgrade(),
        mid: mid.to_string(),
        generation,
        portrait: portrait.clone(),
        avatar,
        avatar_path,
        name,
        status,
        note,
        message,
        add,
        friend: Cell::new(None),
        kind: RefCell::new("dm".to_string()),
        block,
        blocked,
        rename,
        line_name: RefCell::new(String::new()),
        nickname: RefCell::new(String::new()),
    };
    if let Some(path) = known_avatar(state, mid) {
        ui.show_avatar(&path);
    }
    UI.with(|slot| *slot.borrow_mut() = Some(ui));
    refresh_block(state);
    if contact_blocks::blocked(state, mid).is_none() {
        contact_blocks::request_refresh(state);
    }
    screen.dialog.present(Some(parent));
    let params = json!({ "mid": mid });
    screen.load_cover(
        state,
        "get_user_cover",
        "get_user_cover_video",
        params.clone(),
    );
    profile_edit::request(state, "get_user_avatar_video", params, move |_, result| {
        portrait.play(result);
    });
    match state.sidecar.user_profile(mid, false) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::UserProfile {
                    account,
                    mid: mid.to_string(),
                    generation,
                },
            );
        }
        Err(_) => fail(),
    }
}

/// A chat with someone who is not in the chat list yet.
fn new_chat(mid: &str) -> Option<ChatInfo> {
    UI.with(|ui| {
        let ui = ui.borrow();
        let ui = ui.as_ref().filter(|ui| ui.mid == mid)?;
        Some(ChatInfo {
            mid: mid.to_string(),
            name: ui.name.text().to_string(),
            kind: ui.kind.borrow().clone(),
            avatar_path: ui.avatar_path.borrow().clone(),
            last_activity: 0,
            unread: 0,
            preview: String::new(),
            muted: false,
            contact_only: Some(true),
        })
    })
}

fn add_friend(state: &AppState, mid: &str, generation: u64) {
    UI.with(|ui| {
        if let Some(ui) = ui.borrow().as_ref() {
            ui.add.button.set_sensitive(false);
            ui.add.set_label("user_profile_adding_friend");
            ui.note.set_visible(false);
        }
    });
    // Where the person was found, when that is a group.
    let chat = state.current_chat.borrow().clone();
    let params = json!({ "mid": mid, "chatMid": chat });
    profile_edit::request(state, "add_user_as_friend", params, move |state, result| {
        UI.with(|ui| {
            let ui = ui.borrow();
            let Some(ui) = ui.as_ref().filter(|ui| ui.generation == generation) else {
                return;
            };
            ui.add.button.set_sensitive(true);
            ui.add.set_label("add_friend");
            match result {
                Ok(_) => {
                    ui.friend.set(Some(true));
                    ui.refresh_actions(state);
                    ui.message.grab_focus();
                }
                Err(error) => {
                    ui.note.set_text(&error);
                    ui.note.set_visible(true);
                }
            }
        });
    });
}

/// LINE's own apps stop a nickname at 20 characters.
const MAX_NICKNAME_CHARS: i32 = 20;

/// Ask for a nickname that only this user sees. Ported from
/// yu88569/Line-GTK@85c7a8a and @614e4ca.
fn ask_nickname(state: &AppState, mid: &str, generation: u64) {
    let Some((profile, shown, line_name, nickname)) = UI.with(|ui| {
        let ui = ui.borrow();
        let ui = ui.as_ref().filter(|ui| ui.generation == generation)?;
        Some((
            ui.dialog.clone(),
            ui.name.text().to_string(),
            ui.line_name.borrow().clone(),
            ui.nickname.borrow().clone(),
        ))
    }) else {
        return;
    };
    let line_name = if line_name.is_empty() {
        shown
    } else {
        line_name
    };
    let dialog = libadwaita::AlertDialog::new(
        Some(&crate::i18n::t("user_profile_rename_title")),
        Some(&crate::i18n::tf(
            "user_profile_rename_body",
            &[("name", &line_name)],
        )),
    );
    let entry = gtk::Entry::builder()
        .text(&nickname)
        .placeholder_text(&line_name)
        .max_length(MAX_NICKNAME_CHARS)
        .activates_default(true)
        .build();
    entry.set_widget_name("user-profile-nickname");
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "user_profile_rename_entry",
    ))]);
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", &crate::i18n::t("cancel"));
    if !nickname.is_empty() {
        dialog.add_response("clear", &crate::i18n::t("user_profile_rename_clear"));
    }
    dialog.add_response("save", &crate::i18n::t("my_profile_save"));
    dialog.set_response_appearance("save", libadwaita::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    {
        let (state, mid) = (state.clone(), mid.to_string());
        dialog.connect_response(None, move |_, response| match response {
            "save" => rename(&state, &mid, &entry.text(), generation),
            "clear" => rename(&state, &mid, "", generation),
            _ => {}
        });
    }
    dialog.present(Some(&profile));
}

/// Save the nickname on LINE; an empty one goes back to their own name.
fn rename(state: &AppState, mid: &str, nickname: &str, generation: u64) {
    UI.with(|ui| {
        if let Some(ui) = ui.borrow().as_ref() {
            ui.rename.button.set_sensitive(false);
            ui.note.set_visible(false);
        }
    });
    let params = json!({ "mid": mid, "name": nickname });
    let mid = mid.to_string();
    profile_edit::request(state, "rename_contact", params, move |state, result| {
        let profile = result.map(|value| {
            serde_json::from_value::<UserProfile>(value.clone())
                .ok()
                .filter(|profile| profile.mid == mid)
        });
        if let Ok(Some(profile)) = &profile
            && !profile.name.is_empty()
        {
            state
                .sender_names
                .borrow_mut()
                .insert(profile.mid.clone(), profile.name.clone());
        }
        UI.with(|ui| {
            let ui = ui.borrow();
            let Some(ui) = ui.as_ref().filter(|ui| ui.generation == generation) else {
                return;
            };
            ui.rename.button.set_sensitive(true);
            match profile {
                Ok(Some(profile)) => {
                    if !profile.name.is_empty() {
                        ui.set_name(&profile.name);
                    }
                    *ui.line_name.borrow_mut() = profile.line_name;
                    *ui.nickname.borrow_mut() = profile.nickname;
                }
                Ok(None) => {}
                Err(error) => {
                    ui.note.set_text(&error);
                    ui.note.set_visible(true);
                }
            }
        });
    });
}

fn fail() {
    UI.with(|ui| {
        if let Some(ui) = ui.borrow().as_ref() {
            ui.note.set_text(&crate::i18n::t("user_profile_failed"));
        }
    });
}

pub(super) fn response(
    state: &AppState,
    account: &str,
    mid: &str,
    generation: u64,
    ok: bool,
    result: &serde_json::Value,
) {
    if state.self_mid.borrow().as_deref() != Some(account) || !*state.session_ready.borrow() {
        return;
    }
    let current = UI.with(|ui| {
        ui.borrow()
            .as_ref()
            .is_some_and(|ui| ui.mid == mid && ui.generation == generation)
    });
    if !current {
        return;
    }
    let profile = ok
        .then(|| serde_json::from_value::<UserProfile>(result.clone()).ok())
        .flatten()
        .filter(|p| p.mid == mid);
    let Some(profile) = profile else {
        fail();
        return;
    };
    if !profile.name.is_empty() && !profile.is_self {
        state
            .sender_names
            .borrow_mut()
            .insert(profile.mid.clone(), profile.name.clone());
    }
    UI.with(|ui| {
        let ui = ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        ui.note.set_visible(false);
        if !profile.name.is_empty() {
            ui.set_name(&profile.name);
        }
        ui.status.set_visible(true);
        if profile.status_message.is_empty() {
            ui.status
                .set_text(&crate::i18n::t("user_profile_status_empty"));
            ui.status.add_css_class("dim-label");
        } else {
            ui.status.set_text(&profile.status_message);
            ui.status.remove_css_class("dim-label");
        }
        if let Some(path) = profile.avatar_path.as_deref()
            && std::path::Path::new(path).exists()
        {
            ui.show_avatar(path);
        }
        ui.friend.set(profile.is_friend);
        *ui.line_name.borrow_mut() = profile.line_name.clone();
        *ui.nickname.borrow_mut() = profile.nickname.clone();
        if !profile.kind.is_empty() {
            *ui.kind.borrow_mut() = profile.kind.clone();
        }
        ui.refresh_actions(state);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(mid: &str, kind: &str) -> ChatInfo {
        ChatInfo {
            mid: mid.to_string(),
            name: String::new(),
            kind: kind.to_string(),
            avatar_path: None,
            last_activity: 0,
            unread: 0,
            preview: String::new(),
            muted: false,
            contact_only: Some(true),
        }
    }

    #[test]
    fn profile_mid_only_for_user_chats() {
        assert_eq!(profile_mid_for_chat(&chat("u123", "dm")), Some("u123"));
        assert_eq!(profile_mid_for_chat(&chat("u123", "")), Some("u123"));
        assert_eq!(profile_mid_for_chat(&chat("c123", "group")), None);
        assert_eq!(profile_mid_for_chat(&chat("r123", "room")), None);
        assert_eq!(profile_mid_for_chat(&chat("u123", "bot")), None);
        assert_eq!(profile_mid_for_chat(&chat("", "dm")), None);
    }

    use crate::ui::history::integration_tests::{fixture_state, screenshot, settle};

    fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if widget.widget_name() == name {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(found) = find(&current, name) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }

    fn picture(path: &std::path::Path, width: i32, height: i32, color: u32) {
        let image = Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, width, height).unwrap();
        image.fill(color);
        image.savev(path, "png", &[]).unwrap();
    }

    fn answer(state: &AppState, method: &str, result: serde_json::Value) {
        reply(state, method, true, result, None);
    }

    fn reply(
        state: &AppState,
        method: &str,
        ok: bool,
        result: serde_json::Value,
        error: Option<&str>,
    ) {
        let (id, request) = state
            .pending
            .borrow()
            .iter()
            .find_map(|(id, pending)| match pending {
                Pending::MyProfile(request) if request.is(method) => Some((*id, request.clone())),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {method} request is waiting"));
        state.pending.borrow_mut().remove(&id);
        profile_edit::response(state, &request, ok, &result, error);
        settle();
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories; uses a fixture sidecar"]
    fn fixture_user_profile_has_the_same_layout_as_your_own() {
        let (state, root) = fixture_state("user-profile");
        *state.session_ready.borrow_mut() = true;
        let mut friend = chat("u-friend", "dm");
        friend.name = "Minh Châu".into();
        state.chats.borrow_mut().push(friend);
        contact_blocks::apply(&state, "u-fixture", Vec::new());
        state.stack.set_visible_child_name("shell");
        state.window.set_default_size(900, 760);
        state.window.present();
        settle();
        let shown = |name: &str| {
            let dialog = showing("u-friend").expect("the profile is open");
            find(&dialog, name).unwrap_or_else(|| panic!("no widget {name}"))
        };
        let load = |status: &str, avatar: Option<&std::path::Path>| {
            let generation = GENERATION.with(Cell::get);
            response(
                &state,
                "u-fixture",
                "u-friend",
                generation,
                true,
                &json!({
                    "mid": "u-friend", "name": "Minh Châu",
                    "statusMessage": status, "avatarPath": avatar,
                }),
            );
            settle();
        };

        open(&state, "u-friend");
        for _ in 0..3 {
            settle();
        }
        screenshot(&state.window, &root.join("user-loading.png"));
        assert!(shown("user_profile_send_message").is_visible());
        // Every icon must come with the app: desktop themes differ.
        let theme = gtk::IconTheme::new();
        theme.set_theme_name(Some("hicolor"));
        theme.set_search_path(&[&root.join("assets/icons")]);
        for name in ["message", "add-friend", "rename", "copy", "block"] {
            let icon = format!("line-profile-{name}-symbolic");
            assert!(theme.has_icon(&icon), "{icon}");
        }
        // There is nothing to look at until a picture has arrived.
        assert!(!shown("user_profile_avatar").can_target());
        load("", None);
        screenshot(&state.window, &root.join("user-plain.png"));
        let (still, cover) = (root.join("still.png"), root.join("cover.png"));
        picture(&still, 640, 640, 0xf2a65aff);
        picture(&cover, 270, 480, 0xeef3f7ff);
        load("Đi đâu loanh quanh cho đời mỏi mệt", Some(&still));
        assert!(shown("user_profile_avatar").can_target());
        answer(&state, "get_user_cover", json!({ "coverPath": cover }));
        settle();
        screenshot(&state.window, &root.join("user-cover.png"));

        // A blocked person is marked, and the button offers the way back.
        let person = serde_json::from_value(json!({ "mid": "u-friend", "name": "Minh Châu" }));
        contact_blocks::apply(&state, "u-fixture", vec![person.unwrap()]);
        load(&"Một dòng trạng thái rất dài. ".repeat(17), Some(&still));
        screenshot(&state.window, &root.join("user-blocked-long.png"));
        close();
        settle();
        assert!(showing("u-friend").is_none());

        // The list of blocked people shows their pictures too.
        contact_blocks::open(&state, state.window.upcast_ref());
        settle();
        let blocked = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .find(|window| window.title().as_deref() == Some(&*crate::i18n::t("blocked_contacts")))
            .unwrap();
        crate::ui::events::handle_event(
            &state,
            crate::protocol::ProtocolEvent::AvatarReady {
                mid: "u-friend".into(),
                avatar_path: still.to_string_lossy().into_owned(),
            },
        );
        settle();
        let shown_there = ROW_AVATARS.with(|map| {
            map.borrow()["u-friend"]
                .iter()
                .filter_map(glib::WeakRef::upgrade)
                .any(|picture| picture.is_ancestor(&blocked) && picture.paintable().is_some())
        });
        assert!(shown_there);
        screenshot(&blocked, &root.join("blocked-list.png"));
        blocked.close();
        settle();

        // Someone from a group can be written to without being a friend.
        *state.current_chat.borrow_mut() = Some("c-fixture".into());
        open(&state, "u-stranger");
        settle();
        let shown = |name: &str| {
            let dialog = showing("u-stranger").expect("the profile is open");
            find(&dialog, name).unwrap_or_else(|| panic!("no widget {name}"))
        };
        let (add, message) = (
            shown("user_profile_add_friend"),
            shown("user_profile_send_message"),
        );
        assert!(!add.is_visible() && message.is_visible());
        response(
            &state,
            "u-fixture",
            "u-stranger",
            GENERATION.with(Cell::get),
            true,
            &json!({ "mid": "u-stranger", "name": "Quốc Bảo", "isFriend": false }),
        );
        settle();
        assert!(add.is_visible() && message.is_visible());
        screenshot(&state.window, &root.join("user-stranger.png"));
        let add = add.downcast::<gtk::Button>().unwrap();
        add.emit_clicked();
        assert!(!add.is_sensitive());
        reply(
            &state,
            "add_user_as_friend",
            false,
            json!(null),
            Some("friend_add_failed"),
        );
        assert!(add.is_visible() && add.is_sensitive() && message.is_visible());
        screenshot(&state.window, &root.join("user-add-failed.png"));
        add.emit_clicked();
        answer(&state, "add_user_as_friend", json!({ "isFriend": true }));
        assert!(!add.is_visible() && message.is_visible());
        screenshot(&state.window, &root.join("user-added.png"));
        message.downcast::<gtk::Button>().unwrap().emit_clicked();
        settle();
        assert_eq!(state.current_chat.borrow().as_deref(), Some("u-stranger"));

        // Your own picture leads to your own profile.
        open(&state, "u-fixture");
        settle();
        assert!(find(state.window.upcast_ref(), "my_profile_edit_name").is_some());
        println!("screenshots in {}", root.display());
        state.window.destroy();
        let _ = state.sidecar.request("fixture_exit", None);
    }
}
