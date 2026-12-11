use crate::i18n;
use gtk::prelude::*;

/// The same semantic classes as the real conversation, available even before login.
pub(super) fn sample() -> gtk::Box {
    let sample = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .css_classes(["line-colors-sample", "card"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    let sidebar = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-sidebar"])
        .width_request(105)
        .build();
    let list = gtk::ListBox::builder()
        .css_classes(["line-chat-list"])
        .selection_mode(gtk::SelectionMode::Single)
        .build();
    for name in ["Mina", "Alex"] {
        list.append(
            &gtk::Label::builder()
                .label(name)
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(10)
                .margin_end(10)
                .xalign(0.0)
                .build(),
        );
    }
    list.select_row(list.row_at_index(0).as_ref());
    sidebar.append(&list);
    sample.append(&sidebar);
    let conversation = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-conversation"])
        .hexpand(true)
        .spacing(6)
        .build();
    let header = gtk::Box::builder().css_classes(["line-chat-bar"]).build();
    header.append(&gtk::Label::new(Some("Mina")));
    conversation.append(&header);
    let incoming = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-bubble", "line-bubble-in"])
        .halign(gtk::Align::Start)
        .margin_start(10)
        .margin_end(10)
        .spacing(4)
        .build();
    let reply = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-reply-quote"])
        .build();
    reply.append(
        &gtk::Label::builder()
            .label("Alex")
            .xalign(0.0)
            .css_classes(["line-reply-author"])
            .build(),
    );
    reply.append(
        &gtk::Label::builder()
            .label(i18n::t("colors_sample_reply"))
            .wrap(true)
            .xalign(0.0)
            .css_classes(["line-reply-excerpt", "dim-label"])
            .build(),
    );
    incoming.append(&reply);
    incoming.append(
        &gtk::Label::builder()
            .label(i18n::t("colors_sample_message"))
            .wrap(true)
            .xalign(0.0)
            .max_width_chars(30)
            .css_classes(["line-bubble-text"])
            .build(),
    );
    incoming.append(
        &gtk::Label::builder()
            .label("<a href=\"https://example.com\">example.com</a>")
            .use_markup(true)
            .xalign(0.0)
            .css_classes(["line-bubble-text"])
            .build(),
    );
    conversation.append(&incoming);
    conversation.append(
        &gtk::Label::builder()
            .label("10:24")
            .xalign(0.0)
            .margin_start(12)
            .css_classes(["line-msg-time"])
            .build(),
    );
    let outgoing = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-bubble", "line-bubble-out"])
        .halign(gtk::Align::End)
        .margin_start(10)
        .margin_end(10)
        .build();
    outgoing.append(
        &gtk::Label::builder()
            .label(i18n::t("colors_sample_outgoing"))
            .wrap(true)
            .max_width_chars(28)
            .css_classes(["line-bubble-text"])
            .build(),
    );
    conversation.append(&outgoing);
    let composer = gtk::Box::builder()
        .css_classes(["line-composer-bar"])
        .spacing(6)
        .margin_start(8)
        .margin_end(8)
        .margin_bottom(8)
        .build();
    composer.append(
        &gtk::Entry::builder()
            .placeholder_text(i18n::t("colors_sample_composer"))
            .editable(false)
            .hexpand(true)
            .width_chars(8)
            .build(),
    );
    composer.append(
        &gtk::Button::builder()
            .icon_name("document-send-symbolic")
            .tooltip_text(i18n::t("send"))
            .css_classes(["suggested-action"])
            .sensitive(false)
            .build(),
    );
    conversation.append(&composer);
    sample.append(&conversation);
    sample
}
