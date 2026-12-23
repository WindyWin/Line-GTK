//! The profile screen shared by the signed-in user and everyone else, laid out
//! like LINE's on a phone: the cover fills it, with the round picture, name and
//! status over its lower part.

use super::*;
use crate::i18n::t;
use serde_json::Value;

/// Height of the profile when the window has room for it.
const HEIGHT: i32 = 680;
const AVATAR_SIZE: i32 = 112;
/// Pixels decoded for a video picture and for a 9:16 video cover.
pub(super) const AVATAR_FRAME: (i32, i32) = (256, 256);
const COVER_FRAME: (i32, i32) = (360, 640);

pub(super) fn circle_picture() -> gtk::Picture {
    gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .css_classes(["line-avatar"])
        .build()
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

/// The picture on a profile: the still, with the video over it when the
/// picture is one.
#[derive(Clone)]
pub(super) struct Portrait {
    pub(super) still: glib::WeakRef<gtk::Picture>,
    pub(super) video: video_frames::Clip,
}

impl Portrait {
    pub(super) fn new(name: &str, video_name: &str) -> (gtk::Overlay, Self) {
        let still = circle_picture();
        let video = circle_picture();
        video.set_widget_name(video_name);
        video.set_overflow(gtk::Overflow::Hidden);
        video.set_visible(false);
        let stack = gtk::Overlay::builder()
            .child(&avatars::wrap(&still, name, AVATAR_SIZE))
            .build();
        stack.add_overlay(&avatars::wrap(&video, "", AVATAR_SIZE));
        let portrait = Portrait {
            still: still.downgrade(),
            video: video_frames::Clip::new(&video),
        };
        (stack, portrait)
    }

    pub(super) fn show_still(&self, path: &str) {
        if let Some(still) = self.still.upgrade() {
            attach_texture_async(still, path.to_string(), 256);
        }
    }

    pub(super) fn play(&self, result: Result<&Value, String>) {
        play_downloaded(&self.video, result, AVATAR_FRAME);
    }
}

pub(super) struct Screen {
    pub(super) dialog: libadwaita::Dialog,
    /// Holds the picture, name and status, over the shaded end of the cover.
    pub(super) body: gtk::Box,
    pub(super) cover: glib::WeakRef<gtk::Picture>,
    pub(super) cover_video: video_frames::Clip,
}

impl Screen {
    pub(super) fn new(state: &AppState, title: &str, video_name: &str) -> Self {
        // LINE's covers are 9:16; a smaller window gets a smaller profile of the
        // same shape rather than a cropped cover.
        let height = (state.window.height() - 60).clamp(480, HEIGHT);
        let dialog = libadwaita::Dialog::builder()
            .title(title)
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
        let picture = || {
            gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Cover)
                .can_shrink(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build()
        };
        let cover = picture();
        screen.add_overlay(&cover);
        // A video cover plays over its still.
        let video = picture();
        video.set_widget_name(video_name);
        video.set_visible(false);
        screen.add_overlay(&video);
        // Shaded from the bottom so the text reads on any cover.
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .valign(gtk::Align::End)
            .vexpand(true)
            .css_classes(["line-profile-info"])
            .build();
        screen.add_overlay(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&body)
                .build(),
        );
        let header = libadwaita::HeaderBar::builder().show_title(false).build();
        header.add_css_class("line-profile-header");
        let toolbar = libadwaita::ToolbarView::builder()
            .extend_content_to_top_edge(true)
            .content(&screen)
            .build();
        toolbar.add_top_bar(&header);
        dialog.set_child(Some(&toolbar));
        Screen {
            dialog,
            body,
            cover: cover.downgrade(),
            cover_video: video_frames::Clip::new(&video),
        }
    }

    /// Ask for the cover and, on its own so the picture need not wait, its video.
    pub(super) fn load_cover(
        &self,
        state: &AppState,
        picture: &'static str,
        video: &'static str,
        params: Value,
    ) {
        let clip = self.cover_video.clone();
        profile_edit::request(state, video, params.clone(), move |_, result| {
            play_downloaded(&clip, result, COVER_FRAME);
        });
        let cover = self.cover.clone();
        profile_edit::request(state, picture, params, move |_, result| {
            if let Some(path) = result.ok().and_then(|reply| reply["coverPath"].as_str())
                && let Some(cover) = cover.upgrade()
            {
                attach_texture_async(cover, path.to_string(), 900);
            }
        });
    }
}

/// The line under the status: loading, or what went wrong.
pub(super) fn note() -> gtk::Label {
    gtk::Label::builder()
        .label(t("user_profile_loading"))
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .margin_start(16)
        .margin_end(16)
        .css_classes(["line-profile-text"])
        .build()
}
