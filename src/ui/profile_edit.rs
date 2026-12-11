//! The signed-in user's own profile, laid out like LINE's on a phone: the cover
//! fills the screen, with the round picture, name and status over its lower
//! part, each edited by clicking it. A new picture can come from a photo or video on disk, a sticker or the GIF
//! search. The sidecar prepares it, and nothing is uploaded until the preview
//! is confirmed.

use super::*;
use crate::i18n::{t, tf};
use crate::protocol::StickerPack;
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

/// LINE's limit for a display name.
const NAME_MAX: i32 = 20;
const STATUS_MAX: usize = 500;
/// Height of the profile when the window has room for it.
const PROFILE_HEIGHT: i32 = 680;
const AVATAR_SIZE: i32 = 112;
/// Longest video picture; the sidecar trims to the same length.
const CLIP_MAX_MS: u64 = 5_900;
const STICKERS_PER_BATCH: usize = 60;
/// Pixels decoded for a video picture and for a 9:16 video cover.
const AVATAR_FRAME: (i32, i32) = (256, 256);
const COVER_FRAME: (i32, i32) = (360, 640);
const VIEW_FRAME: (i32, i32) = (480, 480);

type Completion = dyn Fn(&AppState, Result<&Value, String>);

pub(super) struct Request {
    account: String,
    method: &'static str,
    completed: Box<Completion>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MyProfileRequest")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

fn request(
    state: &AppState,
    method: &'static str,
    params: Value,
    completed: impl Fn(&AppState, Result<&Value, String>) + 'static,
) {
    let Some(account) = state.self_mid.borrow().clone() else {
        return;
    };
    match state.sidecar.request(method, Some(params)) {
        Ok(id) => {
            state.pending.borrow_mut().insert(
                id,
                Pending::MyProfile(Rc::new(Request {
                    account,
                    method,
                    completed: Box::new(completed),
                })),
            );
        }
        Err(error) => completed(state, Err(error.to_string())),
    }
}

pub(super) fn response(
    state: &AppState,
    request: &Request,
    ok: bool,
    result: &Value,
    error: Option<&str>,
) {
    if state.self_mid.borrow().as_deref() != Some(request.account.as_str()) {
        return;
    }
    let outcome = if ok {
        Ok(result)
    } else {
        Err(t(error.unwrap_or("my_profile_failed")))
    };
    (request.completed)(state, outcome);
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

fn sheet(state: &AppState, title: &str, height: i32) -> (libadwaita::Dialog, gtk::Box) {
    let dialog = libadwaita::Dialog::builder()
        .title(title)
        .content_width(420)
        .content_height(height)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_start(16)
        .margin_end(16)
        .margin_top(12)
        .margin_bottom(16)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&libadwaita::HeaderBar::new());
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    // Closed together with the other pickers when the account changes.
    sticker_library::track_dialog(state, &dialog);
    (dialog, content)
}

fn circle_picture() -> gtk::Picture {
    gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .css_classes(["line-avatar"])
        .build()
}

fn own_avatar(state: &AppState) -> Option<String> {
    state
        .self_avatar_path
        .borrow()
        .clone()
        .filter(|path| Path::new(path).exists())
}

fn show_own_avatar(state: &AppState, picture: &gtk::Picture) {
    if let Some(path) = own_avatar(state) {
        attach_texture_async(picture.clone(), path, 256);
    }
}

/// The picture on the profile: the still, with the video over it when the
/// picture is one.
#[derive(Clone)]
struct Portrait {
    still: glib::WeakRef<gtk::Picture>,
    video: video_frames::Clip,
}

impl Portrait {
    /// Show the picture LINE has now.
    fn refresh(&self, state: &AppState) {
        if let Some(still) = self.still.upgrade() {
            show_own_avatar(state, &still);
        }
        let Some(picture) = self.video.picture() else {
            return;
        };
        // An old video must not stay on top of a new picture.
        self.video.stop();
        picture.set_visible(false);
        let video = self.video.clone();
        request(state, "get_my_avatar_video", json!({}), move |_, result| {
            play_downloaded(&video, result, AVATAR_FRAME);
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Name,
    Status,
}

impl Field {
    fn limit(self) -> usize {
        match self {
            Field::Name => NAME_MAX as usize,
            Field::Status => STATUS_MAX,
        }
    }

    fn param(self) -> &'static str {
        match self {
            Field::Name => "displayName",
            Field::Status => "statusMessage",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Field::Name => "my_profile_name",
            Field::Status => "my_profile_status",
        }
    }
}

/// The update to send, or `None` when there is nothing that can be saved.
fn field_change(field: Field, saved: &str, next: &str) -> Option<Value> {
    let next = next.trim();
    let empty_name = field == Field::Name && next.is_empty();
    if next == saved || empty_name || next.chars().count() > field.limit() {
        return None;
    }
    Some(json!({ (field.param()): next }))
}

/// Name and status as shown on the profile, kept in step with what LINE saved.
struct Card {
    saved: RefCell<(String, String)>,
    name: gtk::Label,
    status: gtk::Label,
}

impl Card {
    fn value(&self, field: Field) -> String {
        let saved = self.saved.borrow();
        match field {
            Field::Name => saved.0.clone(),
            Field::Status => saved.1.clone(),
        }
    }

    fn set(&self, field: Field, value: &str) {
        match field {
            Field::Name => self.saved.borrow_mut().0 = value.to_string(),
            Field::Status => self.saved.borrow_mut().1 = value.to_string(),
        }
        self.refresh();
    }

    fn refresh(&self) {
        let (name, status) = self.saved.borrow().clone();
        self.name.set_text(&name);
        if status.is_empty() {
            self.status.set_text(&t("my_profile_add_status"));
            self.status.add_css_class("dim-label");
        } else {
            self.status.set_text(&status);
            self.status.remove_css_class("dim-label");
        }
    }
}

/// Text that opens its editor when clicked, marked with a pencil.
fn editable(text: &gtk::Label, key: &str) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    // Balances the pencil so the text stays centred.
    row.append(&gtk::Box::builder().width_request(16).build());
    row.append(text);
    row.append(
        &gtk::Image::builder()
            .icon_name("document-edit-symbolic")
            .pixel_size(16)
            .css_classes(["dim-label"])
            .build(),
    );
    gtk::Button::builder()
        .child(&row)
        .name(key)
        .tooltip_text(t(key))
        .halign(gtk::Align::Center)
        .margin_start(16)
        .margin_end(16)
        .sensitive(false)
        .css_classes(["flat", "line-profile-text"])
        .build()
}

/// The round picture; clicking it lists everything that can be done with it.
fn avatar_menu(state: &AppState) -> (gtk::MenuButton, Portrait) {
    let still = circle_picture();
    let video = circle_picture();
    video.set_widget_name("my_profile_avatar_video");
    video.set_overflow(gtk::Overflow::Hidden);
    video.set_visible(false);
    let stack = gtk::Overlay::builder()
        .child(&avatars::wrap(
            &still,
            &state.self_display_name.borrow(),
            AVATAR_SIZE,
        ))
        .build();
    stack.add_overlay(&avatars::wrap(&video, "", AVATAR_SIZE));
    let portrait = Portrait {
        still: still.downgrade(),
        video: video_frames::Clip::new(&video),
    };
    stack.add_overlay(
        &gtk::Image::builder()
            .icon_name("camera-photo-symbolic")
            .pixel_size(16)
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .can_target(false)
            .css_classes(["line-profile-badge"])
            .build(),
    );
    let popover = gtk::Popover::new();
    let items = gtk::Box::new(gtk::Orientation::Vertical, 2);
    popover.set_child(Some(&items));
    let item = |key: &str, icon: &str| {
        let button = gtk::Button::builder()
            .child(
                &libadwaita::ButtonContent::builder()
                    .icon_name(icon)
                    .label(t(key))
                    .halign(gtk::Align::Start)
                    .build(),
            )
            .name(key)
            .css_classes(["flat"])
            .build();
        let popover = popover.downgrade();
        button.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
        });
        items.append(&button);
        button
    };
    let view = item("my_profile_view_picture", "view-reveal-symbolic");
    let file = item("my_profile_from_file", "folder-pictures-symbolic");
    let sticker = item("my_profile_from_sticker", "face-smile-symbolic");
    let gif = item("my_profile_from_gif", "system-search-symbolic");
    {
        let (state, view) = (state.clone(), view.downgrade());
        popover.connect_show(move |_| {
            if let Some(view) = view.upgrade() {
                view.set_visible(own_avatar(&state).is_some());
            }
        });
    }
    {
        let (state, video) = (state.clone(), portrait.video.clone());
        view.connect_clicked(move |_| {
            if let Some(path) = video.path() {
                view_video(&state, &path);
            } else if let Some(path) = own_avatar(&state) {
                media::open_attachment_preview(&state, &path, "IMAGE", "avatar.jpg");
            }
        });
    }
    {
        let (state, editor) = (state.clone(), portrait.clone());
        file.connect_clicked(move |_| choose_file(&state, editor.clone()));
    }
    {
        let (state, editor) = (state.clone(), portrait.clone());
        sticker.connect_clicked(move |_| sticker_chooser(&state, editor.clone()));
    }
    {
        let (state, editor) = (state.clone(), portrait.clone());
        gif.connect_clicked(move |_| {
            let (s, editor) = (state.clone(), editor.clone());
            gif_picker::pick(
                &state,
                Rc::new(move |path| preview(&s, Source::File(path), false, editor.clone())),
            );
        });
    }
    let button = gtk::MenuButton::builder()
        .child(&stack)
        .popover(&popover)
        .halign(gtk::Align::Center)
        .tooltip_text(t("my_profile_change_picture"))
        .css_classes(["line-profile-avatar"])
        .build();
    (button, portrait)
}

pub(super) fn open(state: &AppState) {
    if state.self_mid.borrow().is_none() || !*state.session_ready.borrow() {
        toast(state, &t("still_restoring"));
        return;
    }
    // LINE's covers are 9:16; a smaller window gets a smaller profile of the
    // same shape rather than a cropped cover.
    let height = (state.window.height() - 60).clamp(480, PROFILE_HEIGHT);
    let dialog = libadwaita::Dialog::builder()
        .title(t("my_profile_title"))
        .content_width(height * 9 / 16)
        .content_height(height)
        .build();

    // A plain colour wash stays visible until LINE's cover has loaded.
    let screen = gtk::Overlay::builder()
        .child(
            &gtk::Box::builder()
                .css_classes(["line-profile-cover"])
                .build(),
        )
        .overflow(gtk::Overflow::Hidden)
        .build();
    let cover = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    screen.add_overlay(&cover);
    // A video cover plays over its still.
    let cover_video = gtk::Picture::builder()
        .name("my_profile_cover_video")
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .visible(false)
        .build();
    screen.add_overlay(&cover_video);
    let cover_video = video_frames::Clip::new(&cover_video);

    let (avatar, portrait) = avatar_menu(state);
    let card = Rc::new(Card {
        saved: RefCell::default(),
        name: gtk::Label::builder()
            .label(&*state.self_display_name.borrow())
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(20)
            .css_classes(["title-1"])
            .build(),
        status: gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .max_width_chars(30)
            .lines(4)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["body"])
            .build(),
    });
    let name = editable(&card.name, "my_profile_edit_name");
    let status = editable(&card.status, "my_profile_edit_status");
    for (button, field) in [(&name, Field::Name), (&status, Field::Status)] {
        let (state, card) = (state.clone(), card.clone());
        button.connect_clicked(move |_| edit_field(&state, &card, field));
    }
    let message = label(&t("user_profile_loading"));
    message.set_xalign(0.5);
    message.set_justify(gtk::Justification::Center);
    message.set_margin_start(16);
    message.set_margin_end(16);
    message.add_css_class("line-profile-text");

    // Shaded from the bottom so the text reads on any cover.
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .valign(gtk::Align::End)
        .vexpand(true)
        .css_classes(["line-profile-info"])
        .build();
    body.append(&avatar);
    body.append(&name);
    body.append(&status);
    body.append(&message);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    screen.add_overlay(&scroll);
    let header = libadwaita::HeaderBar::builder().show_title(false).build();
    header.add_css_class("line-profile-header");
    let toolbar = libadwaita::ToolbarView::builder()
        .extend_content_to_top_edge(true)
        .content(&screen)
        .build();
    toolbar.add_top_bar(&header);
    dialog.set_child(Some(&toolbar));
    sticker_library::track_dialog(state, &dialog);
    dialog.present(Some(&state.window));
    portrait.refresh(state);

    request(state, "get_my_cover_video", json!({}), move |_, result| {
        play_downloaded(&cover_video, result, COVER_FRAME);
    });
    let cover = cover.downgrade();
    request(state, "get_my_cover", json!({}), move |_, result| {
        if let Some(path) = result.ok().and_then(|reply| reply["coverPath"].as_str())
            && let Some(cover) = cover.upgrade()
        {
            attach_texture_async(cover, path.to_string(), 900);
        }
    });
    request(
        state,
        "get_my_profile",
        json!({}),
        move |_, result| match result {
            Ok(profile) => {
                let text = |key: &str| profile[key].as_str().unwrap_or("").trim().to_string();
                *card.saved.borrow_mut() = (text("displayName"), text("statusMessage"));
                card.refresh();
                name.set_sensitive(true);
                status.set_sensitive(true);
                message.set_visible(false);
            }
            Err(error) => message.set_text(&error),
        },
    );
}

fn buffer_text(buffer: &gtk::TextBuffer) -> String {
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

fn edit_field(state: &AppState, card: &Rc<Card>, field: Field) {
    let height = if field == Field::Name { 230 } else { 320 };
    let (dialog, content) = sheet(state, &t(field.title()), height);
    let current = card.value(field);
    let counter = gtk::Label::builder()
        .halign(gtk::Align::End)
        .css_classes(["caption", "dim-label"])
        .build();
    let save = gtk::Button::with_label(&t("my_profile_save"));
    save.add_css_class("suggested-action");
    save.add_css_class("pill");
    save.set_halign(gtk::Align::Center);

    let update: Rc<dyn Fn(&str)> = {
        let (counter, save, current) = (counter.downgrade(), save.downgrade(), current.clone());
        Rc::new(move |text: &str| {
            let (Some(counter), Some(save)) = (counter.upgrade(), save.upgrade()) else {
                return;
            };
            let length = text.trim().chars().count();
            counter.set_text(&format!("{length}/{}", field.limit()));
            if length > field.limit() {
                counter.add_css_class("error");
            } else {
                counter.remove_css_class("error");
            }
            save.set_sensitive(field_change(field, &current, text).is_some());
        })
    };
    update(&current);

    let read: Box<dyn Fn() -> String> = match field {
        Field::Name => {
            let entry = gtk::Entry::builder()
                .max_length(NAME_MAX)
                .text(&current)
                .build();
            entry.update_property(&[gtk::accessible::Property::Label(&t(field.title()))]);
            entry.connect_changed(move |entry| update(&entry.text()));
            let button = save.downgrade();
            entry.connect_activate(move |_| {
                if let Some(button) = button.upgrade()
                    && button.is_sensitive()
                {
                    button.emit_clicked();
                }
            });
            content.append(&entry);
            dialog.set_focus(Some(&entry));
            Box::new(move || entry.text().to_string())
        }
        Field::Status => {
            let view = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .accepts_tab(false)
                .top_margin(8)
                .bottom_margin(8)
                .left_margin(8)
                .right_margin(8)
                .build();
            view.update_property(&[gtk::accessible::Property::Label(&t(field.title()))]);
            let buffer = view.buffer();
            buffer.set_text(&current);
            buffer.connect_changed(move |buffer| update(&buffer_text(buffer)));
            content.append(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .min_content_height(110)
                    .child(&view)
                    .has_frame(true)
                    .build(),
            );
            dialog.set_focus(Some(&view));
            Box::new(move || buffer_text(&buffer))
        }
    };
    content.append(&counter);
    let message = label("");
    content.append(&message);
    content.append(&save);

    {
        let (state, card) = (state.clone(), card.clone());
        let dialog = dialog.downgrade();
        save.connect_clicked(move |button| {
            let next = read().trim().to_string();
            let Some(change) = field_change(field, &card.value(field), &next) else {
                return;
            };
            button.set_sensitive(false);
            message.set_text(&t("my_profile_saving"));
            let (card, dialog, message) = (card.clone(), dialog.clone(), message.clone());
            let button = button.downgrade();
            request(
                &state,
                "update_my_profile",
                change,
                move |state, result| match result {
                    Ok(_) => {
                        card.set(field, &next);
                        let (name, status) = card.saved.borrow().clone();
                        show_saved(state, &name, &status);
                        toast(state, &t("my_profile_saved"));
                        if let Some(dialog) = dialog.upgrade() {
                            dialog.close();
                        }
                    }
                    Err(error) => {
                        message.set_text(&error);
                        if let Some(button) = button.upgrade() {
                            button.set_sensitive(true);
                        }
                    }
                },
            );
        });
    }
    dialog.present(Some(&state.window));
}

fn show_saved(state: &AppState, name: &str, status: &str) {
    let mid = state.self_mid.borrow().clone().unwrap_or_default();
    apply_self_profile(state, &mid, name, None, None);
    if !status.is_empty() {
        state.profile_label.set_tooltip_text(Some(status));
    }
}

fn choose_file(state: &AppState, editor: Portrait) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&t("my_profile_from_file")));
    filter.add_mime_type("image/*");
    filter.add_mime_type("video/*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let chooser = gtk::FileDialog::builder()
        .title(t("my_profile_change_picture"))
        .filters(&filters)
        .default_filter(&filter)
        .modal(true)
        .build();
    let state = state.clone();
    let account = state.self_mid.borrow().clone();
    chooser.open(
        Some(&state.window.clone()),
        None::<&gio::Cancellable>,
        move |result| {
            if *state.self_mid.borrow() != account {
                return;
            }
            if let Some(path) = result.ok().and_then(|file| file.path()) {
                preview(&state, Source::File(path), false, editor.clone());
            }
        },
    );
}

enum Source {
    File(PathBuf),
    Sticker(String),
}

struct Preview {
    state: AppState,
    source: Source,
    editor: Portrait,
    dialog: glib::WeakRef<libadwaita::Dialog>,
    media: glib::WeakRef<gtk::Picture>,
    video: video_frames::Clip,
    status: glib::WeakRef<gtk::Label>,
    controls: glib::WeakRef<gtk::Box>,
    trim: glib::WeakRef<gtk::Box>,
    start: glib::WeakRef<gtk::Scale>,
    apply: glib::WeakRef<gtk::Button>,
    contain: Cell<bool>,
    start_ms: Cell<u64>,
    /// Bumped on every slider move so only the last one prepares again.
    edit: Cell<u64>,
    /// Set while the visible preview matches what would be uploaded.
    token: RefCell<Option<String>>,
    preparing: Cell<bool>,
    outdated: Cell<bool>,
    applying: Cell<bool>,
    closed: Cell<bool>,
}

impl Preview {
    fn say(&self, text: &str) {
        if let Some(status) = self.status.upgrade() {
            status.set_text(text);
        }
    }

    /// Forget the prepared file until a new preview is shown.
    fn invalidate(&self) {
        self.token.take();
        if let Some(apply) = self.apply.upgrade() {
            apply.set_sensitive(false);
        }
    }

    fn set_busy(&self, busy: bool) {
        if let Some(controls) = self.controls.upgrade() {
            controls.set_sensitive(!busy);
        }
    }
}

/// Play the video the sidecar answered with, if there is one.
fn play_downloaded(
    video: &video_frames::Clip,
    result: Result<&Value, String>,
    (width, height): (i32, i32),
) {
    if let Some(path) = result.ok().and_then(|reply| reply["videoPath"].as_str()) {
        video.play(path, width, height);
    }
}

/// The video picture, larger.
fn view_video(state: &AppState, path: &str) {
    let (dialog, content) = sheet(state, &t("my_profile_view_picture"), 460);
    let picture = gtk::Picture::builder()
        .name("my_profile_view_media")
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .height_request(388)
        .build();
    content.append(&picture);
    let video = video_frames::Clip::new(&picture);
    dialog.present(Some(&state.window));
    video.play(path, VIEW_FRAME.0, VIEW_FRAME.1);
}

fn discard(state: &AppState) {
    let _ = state.sidecar.request("discard_my_avatar", Some(json!({})));
}

fn preview(state: &AppState, source: Source, contain: bool, editor: Portrait) {
    let (dialog, content) = sheet(state, &t("my_profile_preview_title"), 520);
    let media = circle_picture();
    media.set_widget_name("my_profile_preview_media");
    content.append(&avatars::wrap(
        &media,
        &state.self_display_name.borrow(),
        240,
    ));

    let controls = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let fits = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    fits.add_css_class("linked");
    fits.set_halign(gtk::Align::Center);
    let cover = gtk::ToggleButton::with_label(&t("my_profile_fill"));
    let whole = gtk::ToggleButton::with_label(&t("my_profile_whole"));
    whole.set_group(Some(&cover));
    if contain {
        whole.set_active(true);
    } else {
        cover.set_active(true);
    }
    fits.append(&cover);
    fits.append(&whole);
    controls.append(&fits);

    let trim = gtk::Box::new(gtk::Orientation::Vertical, 4);
    trim.set_visible(false);
    trim.append(&label(&t("my_profile_trim_hint")));
    let start = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    start.set_draw_value(true);
    start.set_digits(1);
    start.update_property(&[gtk::accessible::Property::Label(&t("my_profile_start"))]);
    trim.append(&start);
    controls.append(&trim);
    content.append(&controls);

    let status = label("");
    status.set_justify(gtk::Justification::Center);
    status.set_xalign(0.5);
    status.set_accessible_role(gtk::AccessibleRole::Status);
    content.append(&status);
    let apply = gtk::Button::with_label(&t("my_profile_use"));
    apply.add_css_class("suggested-action");
    apply.add_css_class("pill");
    apply.set_halign(gtk::Align::Center);
    apply.set_sensitive(false);
    content.append(&apply);

    let preview = Rc::new(Preview {
        state: state.clone(),
        source,
        editor,
        dialog: dialog.downgrade(),
        media: media.downgrade(),
        video: video_frames::Clip::new(&media),
        status: status.downgrade(),
        controls: controls.downgrade(),
        trim: trim.downgrade(),
        start: start.downgrade(),
        apply: apply.downgrade(),
        contain: Cell::new(contain),
        start_ms: Cell::new(0),
        edit: Cell::new(0),
        token: RefCell::new(None),
        preparing: Cell::new(false),
        outdated: Cell::new(false),
        applying: Cell::new(false),
        closed: Cell::new(false),
    });
    {
        let preview = preview.clone();
        whole.connect_toggled(move |button| {
            preview.contain.set(button.is_active());
            prepare(&preview);
        });
    }
    {
        let preview = preview.clone();
        start.connect_value_changed(move |scale| {
            let ms = (scale.value() * 1000.0).round() as u64;
            if preview.start_ms.replace(ms) == ms {
                return;
            }
            preview.invalidate();
            let edit = preview.edit.get() + 1;
            preview.edit.set(edit);
            let preview = preview.clone();
            glib::timeout_add_local_once(Duration::from_millis(400), move || {
                if preview.edit.get() == edit && !preview.closed.get() {
                    prepare(&preview);
                }
            });
        });
    }
    {
        let preview = preview.clone();
        apply.connect_clicked(move |_| upload(&preview));
    }
    {
        let preview = preview.clone();
        dialog.connect_closed(move |_| {
            preview.closed.set(true);
            preview.video.stop();
            // An upload in flight still needs its file.
            if !preview.applying.get() {
                discard(&preview.state);
            }
        });
    }
    dialog.present(Some(&state.window));
    prepare(&preview);
}

fn prepare(preview: &Rc<Preview>) {
    preview.invalidate();
    if preview.preparing.replace(true) {
        preview.outdated.set(true);
        return;
    }
    preview.say(&t("my_profile_preparing"));
    let mut params = json!({
        "fit": if preview.contain.get() { "contain" } else { "cover" },
        "startMs": preview.start_ms.get(),
    });
    match &preview.source {
        Source::File(path) => params["path"] = json!(path),
        Source::Sticker(id) => params["stickerId"] = json!(id),
    }
    let p = preview.clone();
    request(
        &preview.state,
        "prepare_my_avatar",
        params,
        move |state, result| {
            p.preparing.set(false);
            if p.closed.get() {
                discard(state);
            } else if p.outdated.replace(false) {
                prepare(&p);
            } else {
                match result {
                    Ok(prepared) => show_prepared(&p, prepared),
                    Err(error) => p.say(&error),
                }
            }
        },
    );
}

fn show_prepared(preview: &Preview, prepared: &Value) {
    let Some(media) = preview.media.upgrade() else {
        return;
    };
    preview.video.stop();
    let video = prepared["videoPath"].as_str();
    if let Some(path) = video {
        preview.video.play(path, AVATAR_FRAME.0, AVATAR_FRAME.1);
    } else if let Some(path) = prepared["imagePath"].as_str() {
        attach_texture_async(media, path.to_string(), 480);
    }
    let source_ms = prepared["sourceDurationMs"].as_u64().unwrap_or(0);
    if source_ms > CLIP_MAX_MS
        && let (Some(trim), Some(start)) = (preview.trim.upgrade(), preview.start.upgrade())
        && !trim.is_visible()
    {
        start.set_range(0.0, (source_ms - CLIP_MAX_MS) as f64 / 1000.0);
        trim.set_visible(true);
    }
    if video.is_some() {
        let seconds = prepared["durationMs"].as_u64().unwrap_or(0) as f64 / 1000.0;
        preview.say(&tf(
            "my_profile_video_hint",
            &[("seconds", &format!("{seconds:.1}"))],
        ));
    } else {
        preview.say("");
    }
    *preview.token.borrow_mut() = prepared["token"].as_str().map(str::to_string);
    if let Some(apply) = preview.apply.upgrade() {
        apply.set_sensitive(preview.token.borrow().is_some());
    }
}

fn upload(preview: &Rc<Preview>) {
    let Some(token) = preview.token.borrow().clone() else {
        return;
    };
    preview.applying.set(true);
    if let Some(apply) = preview.apply.upgrade() {
        apply.set_sensitive(false);
    }
    preview.set_busy(true);
    preview.say(&t("my_profile_uploading"));
    let p = preview.clone();
    request(
        &preview.state,
        "set_my_avatar",
        json!({ "token": token }),
        move |state, result| {
            p.applying.set(false);
            match result {
                Ok(_) => {
                    toast(state, &t("my_profile_picture_updated"));
                    // The sidecar announced the new file before answering.
                    p.editor.refresh(state);
                    if let Some(dialog) = p.dialog.upgrade()
                        && !p.closed.get()
                    {
                        dialog.close();
                    }
                }
                Err(error) if p.closed.get() => {
                    toast(state, &error);
                    discard(state);
                }
                Err(error) => {
                    p.say(&error);
                    p.set_busy(false);
                    if let Some(apply) = p.apply.upgrade() {
                        apply.set_sensitive(true);
                    }
                }
            }
        },
    );
}

#[derive(Clone)]
struct Chooser {
    editor: Portrait,
    dialog: glib::WeakRef<libadwaita::Dialog>,
    panel: glib::WeakRef<gtk::Box>,
    status: glib::WeakRef<gtk::Label>,
    selected: Rc<RefCell<Option<String>>>,
}

fn sticker_chooser(state: &AppState, editor: Portrait) {
    let (dialog, content) = sheet(state, &t("my_profile_pick_sticker"), 560);
    let status = label(&t("loading_stickers"));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&status);
    content.append(&panel);
    let chooser = Chooser {
        editor,
        dialog: dialog.downgrade(),
        panel: panel.downgrade(),
        status: status.downgrade(),
        selected: Rc::default(),
    };
    dialog.present(Some(&state.window));
    load_packs(state, "list_sticker_library", chooser);
}

/// Saved image packs answer at once; LINE's own packs follow.
fn load_packs(state: &AppState, method: &'static str, chooser: Chooser) {
    request(state, method, json!({}), move |state, result| {
        let (Some(panel), Some(status)) = (chooser.panel.upgrade(), chooser.status.upgrade())
        else {
            return;
        };
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                status.set_text(&error);
                return;
            }
        };
        let packs: Vec<StickerPack> =
            serde_json::from_value(result["packs"].clone()).unwrap_or_default();
        let more = method == "list_sticker_library" && result.get("ownedPackages").is_none();
        status.set_text(&if more {
            t("loading_stickers")
        } else if packs.is_empty() {
            t("stickers_empty")
        } else {
            String::new()
        });
        show_packs(state, &panel, packs, &chooser);
        if more {
            load_packs(state, "list_stickers", chooser.clone());
        }
    });
}

fn show_packs(state: &AppState, panel: &gtk::Box, packs: Vec<StickerPack>, chooser: &Chooser) {
    while let Some(child) = panel.first_child() {
        panel.remove(&child);
    }
    if packs.is_empty() {
        return;
    }
    let selector = sticker_library::pack_selector(&packs);
    let grid_area = gtk::Box::new(gtk::Orientation::Vertical, 6);
    panel.append(&selector);
    panel.append(&grid_area);
    let index = chooser
        .selected
        .borrow()
        .as_ref()
        .and_then(|id| packs.iter().position(|pack| &pack.id == id))
        .unwrap_or(0);
    selector.set_selected(index as u32);
    let (state, chooser) = (state.clone(), chooser.clone());
    let display = move |selector: &gtk::DropDown| {
        if let Some(pack) = packs.get(selector.selected() as usize) {
            *chooser.selected.borrow_mut() = Some(pack.id.clone());
            show_pack(&state, &grid_area, pack, &chooser);
        }
    };
    display(&selector);
    selector.connect_selected_notify(display);
}

fn show_pack(state: &AppState, area: &gtk::Box, pack: &StickerPack, chooser: &Chooser) {
    while let Some(child) = area.first_child() {
        area.remove(&child);
    }
    if !pack.lazy {
        show_stickers(state, area, Rc::new(pack.clone()), chooser);
        return;
    }
    let loading = label(&t("loading_stickers"));
    area.append(&loading);
    let (area, pack, chooser) = (area.downgrade(), pack.clone(), chooser.clone());
    request(
        state,
        "sticker_owned_pack",
        json!({ "packageId": pack.id }),
        move |state, result| {
            let Some(area) = area.upgrade() else { return };
            // Another pack may have been chosen while this one loaded.
            if chooser.selected.borrow().as_deref() != Some(pack.id.as_str()) {
                return;
            }
            match result {
                Ok(result) => {
                    let mut pack = pack.clone();
                    pack.lazy = false;
                    pack.stickers =
                        serde_json::from_value(result["stickers"].clone()).unwrap_or_default();
                    show_pack(state, &area, &pack, &chooser);
                }
                Err(error) => loading.set_text(&error),
            }
        },
    );
}

fn show_stickers(state: &AppState, area: &gtk::Box, pack: Rc<StickerPack>, chooser: &Chooser) {
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(4)
        .max_children_per_line(4)
        .homogeneous(true)
        .row_spacing(4)
        .column_spacing(4)
        .build();
    area.append(&grid);
    let more = gtk::Button::with_label(&t("my_profile_more_stickers"));
    area.append(&more);
    let shown = Cell::new(0);
    let (state, chooser) = (state.clone(), chooser.clone());
    let grid = grid.downgrade();
    let append = Rc::new(move |more: &gtk::Button| {
        let Some(grid) = grid.upgrade() else { return };
        let from = shown.get();
        for (index, item) in pack
            .stickers
            .iter()
            .enumerate()
            .skip(from)
            .take(STICKERS_PER_BATCH)
        {
            let Some(path) = item.image_path.clone() else {
                continue;
            };
            let choice = tf(
                "sticker_choice",
                &[("pack", &pack.name), ("number", &(index + 1).to_string())],
            );
            let picture = gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Contain)
                .can_shrink(true)
                .width_request(72)
                .height_request(72)
                .alternative_text(&choice)
                .build();
            let animate = state.config.borrow().animations;
            let thumbnail = path.clone();
            picture.connect_map(move |picture| {
                attach_texture_async_anim(picture.clone(), thumbnail.clone(), 96, animate);
            });
            let button = gtk::Button::builder()
                .child(&picture)
                .css_classes(["flat", "line-sticker-cell"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label(&choice)]);
            let (state, chooser) = (state.clone(), chooser.clone());
            let (image_only, sticker_id) = (pack.image_only, item.sticker_id.clone());
            button.connect_clicked(move |_| {
                if let Some(dialog) = chooser.dialog.upgrade() {
                    dialog.close();
                }
                // LINE's own stickers are listed as stills; ask by id so a
                // moving sticker keeps moving.
                let source = if image_only {
                    Source::File(PathBuf::from(&path))
                } else {
                    Source::Sticker(sticker_id.clone())
                };
                preview(&state, source, true, chooser.editor.clone());
            });
            grid.append(&button);
        }
        shown.set(from + STICKERS_PER_BATCH);
        more.set_visible(shown.get() < pack.stickers.len());
    });
    append(&more);
    more.connect_clicked(move |more| append(more));
}

#[cfg(test)]
#[path = "profile_edit_test.rs"]
mod tests;
