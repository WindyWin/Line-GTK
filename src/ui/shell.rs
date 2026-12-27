use super::avatars;
use gtk::prelude::*;

pub struct ShellWidgets {
    pub page: super::theme::backgrounds::Wallpaper,
    pub chat_list: gtk::ListBox,
    pub message_list: super::virtual_list::VirtualMessageList,
    pub message_scroll: gtk::ScrolledWindow,
    pub composer: gtk::TextView,
    pub composer_placeholder: gtk::Label,
    pub composer_emoji: gtk::Button,
    pub mention_btn: gtk::Button,
    pub send_content: libadwaita::ButtonContent,
    pub attachment_preview: gtk::Box,
    pub reply_preview: gtk::Revealer,
    pub reply_title: gtk::Label,
    pub reply_text: gtk::Label,
    pub reply_cancel: gtk::Button,
    pub composer_row: gtk::Box,
    pub composer_stack: gtk::Stack,
    pub record_cancel_btn: gtk::Button,
    pub record_send_btn: gtk::Button,
    pub record_timer: gtk::Label,
    pub record_wave: gtk::DrawingArea,
    pub upload_revealer: gtk::Revealer,
    pub upload_bar: gtk::ProgressBar,
    pub upload_label: gtk::Label,
    pub conversation: gtk::Box,
    pub send_btn: gtk::Button,
    pub status: gtk::Label,
    pub read_pause: super::read_pause::HeaderToggle,
    pub read_once_btn: gtk::Button,
    pub last_read_btn: gtk::Button,
    pub profile_button: gtk::Button,
    pub profile_label: gtk::Label,
    pub profile_avatar: gtk::Picture,
    pub brand_label: gtk::Label,
    pub brand_icon: gtk::Image,
    pub chat_header: gtk::Box,
    pub chat_avatar_frame: gtk::Box,
    pub chat_title: gtk::Label,
    pub chat_subtitle: gtk::Label,
    pub sync_spinner: gtk::Spinner,
    pub side_stack: gtk::Stack,
    pub side_spinner: gtk::Spinner,
    pub side_empty: gtk::Label,
    pub side_filtered_empty: gtk::Label,
    pub clear_chat_filter: gtk::Button,
    pub side_load_label: gtk::Label,
    pub msg_stack: gtk::Stack,
    pub msg_spinner: gtk::Spinner,
    pub msg_empty: gtk::Label,
    pub msg_load_label: gtk::Label,
    pub msg_idle: gtk::Label,
    pub settings_btn: gtk::Button,
    pub friends_btn: gtk::Button,
    pub message_search_btn: gtk::Button,
    pub global_search_btn: gtk::Button,
    pub poll_create_btn: gtk::Button,
    pub conversation_menu: gtk::MenuButton,
    pub side_title: gtk::Label,
    pub search_entry: gtk::SearchEntry,
    pub chat_filter_bar: gtk::Box,
    pub chat_filter_btn: gtk::MenuButton,
    pub chat_filter_label: gtk::Label,
    pub compact_filter_btn: gtk::MenuButton,
    pub compact_search_btn: gtk::Button,
    pub compact_search_entry: gtk::SearchEntry,
    pub mic_btn: gtk::Button,
    pub attach_btn: gtk::Button,
    pub sticker_btn: gtk::Button,
    pub gif_btn: gtk::Button,
    pub call_btn: gtk::Button,
    pub mute_btn: gtk::Button,
    pub jump_banner: gtk::Revealer,
    pub jump_banner_btn: gtk::Button,
    pub jump_banner_label: gtk::Label,
    pub sticker_popover: gtk::Popover,
    pub sidebar: gtk::Box,
    pub sidebar_paned: gtk::Paned,
    pub side_header: gtk::Box,
}

pub fn build_shell_page() -> ShellWidgets {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();

    let header = libadwaita::HeaderBar::new();
    header.add_css_class("line-shell-header");

    let brand_icon = gtk::Image::builder()
        .icon_name("line-gtk")
        .pixel_size(22)
        .css_classes(["line-app-brand-icon"])
        .build();
    // KDE may put the application icon in the window controls. Keep our
    // brand icon only when the desktop layout does not already show one.
    header
        .settings()
        .bind_property("gtk-decoration-layout", &brand_icon, "visible")
        .transform_to(|_, layout: Option<String>| {
            Some(
                !layout.is_some_and(|layout| {
                    layout.split([',', ':']).any(|control| control == "icon")
                }),
            )
        })
        .sync_create()
        .build();
    let brand_label = gtk::Label::builder()
        .label("LINE GTK")
        .css_classes(["heading", "line-app-brand-label"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let brand = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .valign(gtk::Align::Center)
        .css_classes(["line-app-brand"])
        .build();
    brand.append(&brand_icon);
    brand.append(&brand_label);
    header.pack_start(&brand);

    let profile_avatar = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .width_request(26)
        .height_request(26)
        .visible(false)
        .css_classes(["line-title-avatar"])
        .build();
    let profile_label = gtk::Label::builder()
        .css_classes(["heading", "line-title-name"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(24)
        .build();
    let profile_title = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .css_classes(["line-title-profile"])
        .build();
    profile_title.append(&avatars::wrap(&profile_avatar, "", 26));
    profile_title.append(&profile_label);
    let profile_button = gtk::Button::builder()
        .child(&profile_title)
        .halign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    header.set_title_widget(Some(&profile_button));

    let status = gtk::Label::builder()
        .css_classes(["line-secondary-text", "caption"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(24)
        .margin_end(10)
        .build();
    status
        .bind_property("label", &status, "tooltip-text")
        .build();
    header.pack_end(&status);

    let settings_btn = gtk::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Settings")
        .css_classes(["flat"])
        .build();
    let friends_btn = gtk::Button::builder()
        .icon_name("system-users-symbolic")
        .tooltip_text("Friends")
        .css_classes(["flat"])
        .build();
    header.pack_end(&settings_btn);
    header.pack_end(&friends_btn);

    let read_pause = super::read_pause::HeaderToggle::new();
    header.pack_end(&read_pause.button);

    // ---- Sidebar ----
    let sidebar = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(false)
        .vexpand(true)
        .css_classes(["line-sidebar"])
        .build();
    sidebar.set_size_request(80, -1);

    let side_header = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_start(16)
        .margin_end(16)
        .margin_top(12)
        .margin_bottom(8)
        .css_classes(["line-side-header"])
        .build();
    let side_title = gtk::Label::builder()
        .label(crate::i18n::t("chats"))
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["title-3", "line-side-title"])
        .build();
    let side_spinner = gtk::Spinner::new();
    let global_search_icon = gtk::Image::new();
    super::theme_icons::image(&global_search_icon, crate::theme::icons::Key::Search);
    let global_search_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    global_search_content.append(&global_search_icon);
    if let Some((key, modifiers)) = gtk::accelerator_parse(super::global_search::ACCELERATOR) {
        let accelerator = gtk::accelerator_get_label(key, modifiers);
        global_search_content.append(
            &gtk::Label::builder()
                .label(accelerator)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .css_classes(["line-search-key"])
                .build(),
        );
    }
    let global_search_btn = gtk::Button::builder()
        .child(&global_search_content)
        .action_name("win.search-everything")
        .valign(gtk::Align::Center)
        .css_classes(["flat", "line-global-search-launcher"])
        .build();
    side_header.append(&side_title);
    side_header.append(&side_spinner);
    side_header.append(&global_search_btn);

    let compact_search_btn = gtk::Button::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("Search")
        .css_classes(["flat", "circular", "line-compact-search-btn"])
        .halign(gtk::Align::Center)
        .margin_top(8)
        .margin_bottom(4)
        .visible(false)
        .build();
    let compact_search_entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("search_chats"))
        .width_request(200)
        .css_classes(["line-search"])
        .build();
    let compact_search_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .position(gtk::PositionType::Bottom)
        .build();
    compact_search_popover.set_child(Some(&compact_search_entry));
    compact_search_popover.set_parent(&compact_search_btn);
    {
        let pop = compact_search_popover.clone();
        let entry = compact_search_entry.clone();
        compact_search_btn.connect_clicked(move |_| {
            pop.popup();
            entry.grab_focus();
        });
    }

    let search_entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("search_chats"))
        .hexpand(true)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(8)
        .css_classes(["line-search"])
        .build();

    let chat_filter_bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(0)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(8)
        .build();
    let filter_content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let filter_icon = gtk::Image::from_icon_name("view-list-symbolic");
    filter_icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    filter_content.append(&filter_icon);
    let chat_filter_label = gtk::Label::builder()
        .label(crate::i18n::t("chat_filter_all"))
        .xalign(0.0)
        .hexpand(true)
        .wrap(true)
        .build();
    filter_content.append(&chat_filter_label);
    let filter_arrow = gtk::Image::from_icon_name("pan-down-symbolic");
    filter_arrow.set_accessible_role(gtk::AccessibleRole::Presentation);
    filter_content.append(&filter_arrow);
    let chat_filter_btn = gtk::MenuButton::builder()
        .child(&filter_content)
        .hexpand(true)
        .css_classes(["flat", "line-chat-filter"])
        .build();
    chat_filter_bar.append(&chat_filter_btn);
    let compact_filter_btn = gtk::MenuButton::builder()
        .icon_name("view-list-symbolic")
        .css_classes(["flat", "circular"])
        .halign(gtk::Align::Center)
        .visible(false)
        .build();

    let side_stack = gtk::Stack::builder()
        .vexpand(true)
        .hexpand(true)
        .hhomogeneous(false)
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(160)
        .build();

    let chat_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .build();
    let chat_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["line-chat-list"])
        .vexpand(true)
        .build();
    chat_scroll.set_child(Some(&chat_list));

    let side_loading = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .build();
    let side_load_spin = gtk::Spinner::builder().spinning(true).build();
    side_load_spin.set_size_request(28, 28);
    let side_load_label = gtk::Label::builder()
        .label(crate::i18n::t("loading_chats"))
        .css_classes(["line-secondary-text"])
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .build();
    side_loading.append(&side_load_spin);
    side_loading.append(&side_load_label);

    let side_empty = gtk::Label::builder()
        .label(crate::i18n::t("no_chats"))
        .css_classes(["line-secondary-text", "title-4"])
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .build();
    let filtered_empty = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .spacing(10)
        .margin_start(6)
        .margin_end(6)
        .build();
    let side_filtered_empty = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .css_classes(["line-secondary-text"])
        .build();
    filtered_empty.append(&side_filtered_empty);
    let clear_chat_filter = gtk::Button::builder().halign(gtk::Align::Center).build();
    filtered_empty.append(&clear_chat_filter);

    side_stack.add_named(&side_loading, Some("loading"));
    side_stack.add_named(&chat_scroll, Some("list"));
    side_stack.add_named(&side_empty, Some("empty"));
    side_stack.add_named(&filtered_empty, Some("filtered-empty"));
    side_stack.set_visible_child_name("loading");

    sidebar.append(&side_header);
    sidebar.append(&compact_search_btn);
    sidebar.append(&search_entry);
    sidebar.append(&chat_filter_bar);
    sidebar.append(&compact_filter_btn);
    sidebar.append(&side_stack);

    // ---- Conversation ----
    let conversation = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["line-conversation"])
        .build();

    let chat_bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .css_classes(["line-chat-bar"])
        .build();
    let title_col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .build();
    let chat_title = gtk::Label::builder()
        .label(crate::i18n::t("select_chat"))
        .xalign(0.0)
        .css_classes(["title-3"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let chat_subtitle = gtk::Label::builder()
        .label(crate::i18n::t("pick_chat"))
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["line-secondary-text", "caption"])
        .build();
    // Small sign that the chat is refreshing; the conversation stays usable.
    let sync_spinner = gtk::Spinner::builder()
        .visible(false)
        .valign(gtk::Align::Center)
        .build();
    sync_spinner.set_size_request(10, 10);
    let subtitle_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .build();
    subtitle_row.append(&chat_subtitle);
    subtitle_row.append(&sync_spinner);
    title_col.append(&chat_title);
    title_col.append(&subtitle_row);
    let chat_avatar_frame = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes(["line-avatar-frame", "line-avatar-xs"])
        .build();
    let chat_header = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .hexpand(true)
        .css_classes(["line-chat-header"])
        .build();
    chat_header.append(&chat_avatar_frame);
    chat_header.append(&title_col);
    let call_btn = gtk::Button::builder()
        .icon_name("call-start-symbolic")
        .tooltip_text("Voice call")
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .visible(false)
        .build();
    let mute_btn = gtk::Button::builder()
        .icon_name("audio-volume-high-symbolic")
        .tooltip_text("Mute chat")
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .build();
    chat_bar.append(&chat_header);
    let read_once_btn = gtk::Button::builder()
        .icon_name("mail-mark-read-symbolic")
        .tooltip_text(crate::i18n::t("mark_read_once_tooltip"))
        .css_classes(["flat", "circular"])
        .visible(false)
        .build();
    chat_bar.append(&read_once_btn);
    let last_read_btn = gtk::Button::builder()
        .icon_name("go-jump-symbolic")
        .tooltip_text(crate::i18n::t("jump_last_read"))
        .css_classes(["flat", "circular"])
        .visible(false)
        .build();
    chat_bar.append(&last_read_btn);
    let message_search_btn = gtk::Button::builder()
        .icon_name("system-search-symbolic")
        .action_name("win.search-messages")
        .css_classes(["flat", "circular"])
        .build();
    chat_bar.append(&message_search_btn);
    let conversation_menu = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .css_classes(["flat", "circular"])
        .build();
    chat_bar.append(&conversation_menu);
    chat_bar.append(&mute_btn);
    chat_bar.append(&call_btn);

    let msg_stack = gtk::Stack::builder()
        .vexpand(true)
        .hexpand(true)
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(160)
        .build();

    let message_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["line-msg-scroll"])
        .build();
    let message_list = super::virtual_list::VirtualMessageList::new();
    message_scroll.set_child(Some(message_list.widget()));

    let msg_loading = gtk::Box::builder()
        .spacing(9)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["line-conversation-loading"])
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    let msg_spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(18)
        .height_request(18)
        .valign(gtk::Align::Center)
        .build();
    let msg_load_label = gtk::Label::builder()
        .label(crate::i18n::t("loading_messages"))
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .build();
    msg_loading.append(&msg_spinner);
    msg_loading.append(&msg_load_label);

    let msg_empty = gtk::Label::builder()
        .label(crate::i18n::t("no_messages"))
        .css_classes(["dim-label", "title-4"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();

    let msg_idle = gtk::Label::builder()
        .label(crate::i18n::t("select_chat_start"))
        .css_classes(["dim-label", "title-4"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();

    for note in [&msg_idle, &msg_empty] {
        note.set_margin_start(12);
        note.set_margin_end(12);
        note.add_css_class("line-conversation-notice");
    }
    msg_stack.add_named(&msg_idle, Some("idle"));
    msg_stack.add_named(&msg_loading, Some("loading"));
    msg_stack.add_named(&message_scroll, Some("list"));
    msg_stack.add_named(&msg_empty, Some("empty"));
    msg_stack.set_visible_child_name("idle");

    let jump_banner = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .transition_duration(180)
        .reveal_child(false)
        .css_classes(["line-jump-banner-revealer"])
        .build();
    let jump_banner_btn = gtk::Button::builder()
        .css_classes(["pill", "line-jump-banner"])
        .halign(gtk::Align::Center)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    let jump_inner = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    let jump_banner_label = gtk::Label::builder()
        .label(crate::i18n::t("new_messages_badge"))
        .css_classes(["caption"])
        .build();
    let jump_icon = gtk::Image::from_icon_name("go-down-symbolic");
    jump_inner.append(&jump_banner_label);
    jump_inner.append(&jump_icon);
    jump_banner_btn.set_child(Some(&jump_inner));
    jump_banner.set_child(Some(&jump_banner_btn));

    let composer_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .css_classes(["line-composer"])
        .build();
    let composer = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(8)
        .right_margin(8)
        .hexpand(true)
        .css_classes(["line-composer-text"])
        .build();
    let composer_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(42)
        .max_content_height(160)
        .propagate_natural_height(true)
        .hexpand(true)
        .child(&composer)
        .build();
    let composer_placeholder = gtk::Label::builder()
        .label(crate::i18n::t("type_message"))
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(8)
        .margin_start(8)
        .margin_end(8)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .css_classes(["line-secondary-text"])
        .build();
    let composer_overlay = gtk::Overlay::new();
    composer_overlay.set_child(Some(&composer_scroll));
    composer_overlay.add_overlay(&composer_placeholder);
    let placeholder = composer_placeholder.clone();
    composer.buffer().connect_changed(move |buffer| {
        placeholder.set_visible(buffer.char_count() == 0);
    });
    let composer_emoji = composer_icon("line-composer-emoji-symbolic");
    let attach_btn = composer_icon("line-composer-attachment-symbolic");
    let poll_create_btn = composer_icon("line-composer-poll-symbolic");
    poll_create_btn.set_sensitive(false);
    let mention_btn = composer_icon("line-composer-mention-symbolic");
    mention_btn.set_visible(false);
    let sticker_btn = composer_icon("line-composer-sticker-symbolic");
    let gif_btn = gtk::Button::builder()
        .label("GIF")
        .valign(gtk::Align::Center)
        .css_classes(["flat", "line-composer-icon"])
        .build();
    let mic_btn = composer_icon("line-composer-voice-symbolic");
    let send_content = libadwaita::ButtonContent::builder()
        .icon_name("line-composer-send-symbolic")
        .build();
    let send_btn = gtk::Button::builder()
        .child(&send_content)
        .valign(gtk::Align::Center)
        .css_classes(["suggested-action", "pill", "line-send-btn"])
        .build();
    let composer_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    composer_actions.append(&attach_btn);
    composer_actions.append(&poll_create_btn);
    composer_actions.append(&mention_btn);
    composer_actions.append(&composer_emoji);
    composer_actions.append(&sticker_btn);
    composer_actions.append(&gif_btn);
    composer_actions.append(&mic_btn);
    composer_actions.append(&gtk::Box::builder().hexpand(true).build());
    composer_actions.append(&send_btn);
    composer_row.append(&composer_overlay);
    composer_row.append(&composer_actions);

    // Recording overlay: cancel | live wave | timer | send (replaces composer; no toast)
    let record_bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .valign(gtk::Align::Center)
        .css_classes(["line-record-bar"])
        .build();
    let record_cancel_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text("Cancel recording")
        .valign(gtk::Align::Center)
        .css_classes([
            "flat",
            "circular",
            "destructive-action",
            "line-record-cancel",
        ])
        .build();
    let record_dot = gtk::Label::builder()
        .label("●")
        .valign(gtk::Align::Center)
        .css_classes(["line-record-dot"])
        .build();
    let record_wave = gtk::DrawingArea::builder()
        .hexpand(true)
        .hexpand_set(true)
        .content_height(28)
        .valign(gtk::Align::Center)
        .css_classes(["line-record-wave"])
        .build();
    let record_timer = gtk::Label::builder()
        .label("0:00")
        .valign(gtk::Align::Center)
        .css_classes(["line-record-timer"])
        .width_chars(5)
        .build();
    let record_send_btn = gtk::Button::builder()
        .icon_name("line-composer-send-symbolic")
        .tooltip_text("Send voice message")
        .valign(gtk::Align::Center)
        .css_classes(["suggested-action", "circular", "line-record-send"])
        .build();
    record_bar.append(&record_cancel_btn);
    record_bar.append(&record_dot);
    record_bar.append(&record_wave);
    record_bar.append(&record_timer);
    record_bar.append(&record_send_btn);

    let composer_stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(120)
        .vhomogeneous(false)
        .hhomogeneous(true)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(12)
        .build();
    composer_stack.add_named(&composer_row, Some("compose"));
    composer_stack.add_named(&record_bar, Some("record"));
    composer_stack.set_visible_child_name("compose");

    let upload_label = gtk::Label::builder()
        .label("")
        .xalign(0.0)
        .css_classes(["caption", "line-upload-label"])
        .build();
    let upload_bar = gtk::ProgressBar::builder()
        .show_text(false)
        .fraction(0.0)
        .hexpand(true)
        .css_classes(["line-upload-bar"])
        .build();
    let upload_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .margin_start(12)
        .margin_end(12)
        .margin_top(4)
        .css_classes(["line-upload-box"])
        .build();
    upload_box.append(&upload_label);
    upload_box.append(&upload_bar);
    let upload_revealer = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .reveal_child(false)
        .child(&upload_box)
        .css_classes(["line-upload-revealer"])
        .build();

    let sticker_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .position(gtk::PositionType::Top)
        .css_classes(["line-sticker-popover"])
        .build();
    sticker_popover.set_parent(&sticker_btn);

    conversation.append(&chat_bar);
    conversation.append(&msg_stack);
    conversation.append(&jump_banner);
    conversation.append(&upload_revealer);
    let reply_title = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(40)
        .xalign(0.0)
        .css_classes(["heading", "caption"])
        .build();
    let reply_text = gtk::Label::builder()
        .xalign(0.0)
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .hexpand(true)
        .build();
    let reply_column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(3)
        .hexpand(true)
        .build();
    reply_column.append(&reply_title);
    reply_column.append(&reply_text);
    let reply_cancel = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular", "line-reply-cancel"])
        .build();
    let reply_bar = gtk::Box::builder()
        .spacing(10)
        .margin_start(12)
        .margin_end(12)
        .margin_top(4)
        .margin_bottom(4)
        .css_classes(["line-reply-preview"])
        .build();
    let reply_icon = gtk::Image::builder()
        .icon_name("mail-reply-sender-symbolic")
        .pixel_size(20)
        .css_classes(["line-reply-preview-icon"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    reply_bar.append(&reply_icon);
    reply_bar.append(&reply_column);
    reply_bar.append(&reply_cancel);
    let reply_preview = gtk::Revealer::builder()
        .child(&reply_bar)
        .reveal_child(false)
        .build();
    conversation.append(&reply_preview);
    let attachment_preview = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .css_classes(["line-attachment-preview"])
        .margin_start(12)
        .margin_end(12)
        .margin_top(4)
        .visible(false)
        .build();
    conversation.append(&attachment_preview);
    conversation.append(&composer_stack);

    let sidebar_paned = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .hexpand(true)
        .vexpand(true)
        .wide_handle(false)
        .resize_start_child(false)
        .shrink_start_child(false)
        .resize_end_child(true)
        .shrink_end_child(false)
        .css_classes(["line-sidebar-paned"])
        .build();
    sidebar_paned.set_start_child(Some(&sidebar));
    sidebar_paned.set_end_child(Some(&conversation));
    sidebar_paned.set_position(320);

    content.append(&header);
    content.append(&sidebar_paned);
    let page = super::theme::backgrounds::backdrop(
        &content,
        &[
            (header.upcast_ref(), 0.0),
            (sidebar.upcast_ref(), 0.0),
            (chat_bar.upcast_ref(), 0.0),
            (msg_loading.upcast_ref(), 18.0),
            (msg_idle.upcast_ref(), 18.0),
            (msg_empty.upcast_ref(), 18.0),
            (composer_row.upcast_ref(), 16.0),
            (record_bar.upcast_ref(), 16.0),
            (reply_bar.upcast_ref(), 10.0),
            (upload_box.upcast_ref(), 10.0),
            (attachment_preview.upcast_ref(), 10.0),
        ],
    );
    page.add_css_class("line-shell");
    page.blur_message_bubbles(&message_scroll);

    use crate::theme::icons::Key;
    for (button, key) in [
        (&settings_btn, Key::Settings),
        (&friends_btn, Key::Friends),
        (&compact_search_btn, Key::Search),
        (&call_btn, Key::Call),
        (&mute_btn, Key::Mute),
        (&read_once_btn, Key::MarkRead),
        (&last_read_btn, Key::LastRead),
        (&message_search_btn, Key::Search),
        (&record_cancel_btn, Key::CancelRecording),
        (&record_send_btn, Key::Send),
        (&reply_cancel, Key::Close),
    ] {
        super::theme_icons::button(button, key);
    }
    super::theme_icons::image(&reply_icon, Key::Reply);
    super::theme_icons::image(&filter_icon, Key::Filter);
    super::theme_icons::image(&jump_icon, Key::JumpDown);
    super::theme_icons::content(&compact_filter_btn, Key::Filter);
    super::theme_icons::content(&conversation_menu, Key::More);
    super::theme_icons::content(&send_content, Key::Send);

    ShellWidgets {
        read_once_btn,
        last_read_btn,
        page,
        chat_list,
        message_list,
        message_scroll,
        composer,
        composer_placeholder,
        composer_emoji,
        mention_btn,
        send_content,
        attachment_preview,
        reply_preview,
        reply_title,
        reply_text,
        reply_cancel,
        composer_row,
        composer_stack,
        record_cancel_btn,
        record_send_btn,
        record_timer,
        record_wave,
        upload_revealer,
        upload_bar,
        upload_label,
        conversation,
        send_btn,
        status,
        read_pause,
        profile_button,
        profile_label,
        profile_avatar,
        brand_label,
        brand_icon,
        chat_header,
        chat_avatar_frame,
        chat_title,
        chat_subtitle,
        sync_spinner,
        side_stack,
        side_spinner,
        side_empty,
        side_filtered_empty,
        clear_chat_filter,
        side_load_label,
        msg_stack,
        msg_spinner,
        msg_empty,
        msg_load_label,
        msg_idle,
        settings_btn,
        friends_btn,
        message_search_btn,
        global_search_btn,
        poll_create_btn,
        conversation_menu,
        side_title,
        search_entry,
        chat_filter_bar,
        chat_filter_btn,
        chat_filter_label,
        compact_filter_btn,
        compact_search_btn,
        compact_search_entry,
        mic_btn,
        attach_btn,
        sticker_btn,
        gif_btn,
        call_btn,
        mute_btn,
        jump_banner,
        jump_banner_btn,
        jump_banner_label,
        sticker_popover,
        sidebar,
        sidebar_paned,
        side_header,
    }
}

fn composer_icon(icon: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular", "line-composer-icon"])
        .build();
    if let Some(key) = super::theme_icons::key_for_fallback(icon) {
        super::theme_icons::button(&button, key);
    }
    button
}

pub fn load_css() {
    super::theme::load_base();
}
