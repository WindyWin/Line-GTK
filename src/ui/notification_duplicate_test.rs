//! Plasma refuses a request repeated within one second, replacements included.
//! See docs/notification-duplicate-incident.md.
use super::tests::*;
use super::*;

const CHAT: &str = "u-friend";

fn pump_for(duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        while glib::MainContext::default().pending() {
            glib::MainContext::default().iteration(false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pump_until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        pump_for(Duration::from_millis(5));
    }
}

fn calls(daemon: &FixtureNotifications) -> Vec<NotifyCall> {
    daemon.calls.lock().unwrap().clone()
}

fn popups(daemon: &FixtureNotifications) -> std::collections::BTreeSet<u32> {
    calls(daemon).iter().filter_map(|call| call.shown).collect()
}

fn fixture_chat(label: &str) -> (std::path::PathBuf, AppState) {
    let (root, state) = fixture_app(label);
    state.config.borrow_mut().notification_sound = false;
    state.config.borrow_mut().notifications = true;
    state
        .chats
        .borrow_mut()
        .push(serde_json::from_value(json!({"mid": CHAT, "name": "Bạn"})).unwrap());
    (root, state)
}

fn picture(root: &std::path::Path, name: &str) -> String {
    let path = root.join(name);
    image::RgbaImage::from_pixel(8, 8, image::Rgba([20, 80, 120, 255]))
        .save(&path)
        .unwrap();
    path.to_str().unwrap().into()
}

fn receive_photo(state: &AppState, id: &str, image_path: &str) {
    let message = serde_json::from_value(json!({
        "id": id, "from": CHAT, "to": "u-self", "text": "", "contentType": "IMAGE",
        "imagePath": image_path, "createdTime": 1700000000000_i64,
    }))
    .unwrap();
    notifications::notify_incoming(state, &message, CHAT);
}

fn finish(daemon: FixtureNotifications, root: std::path::PathBuf, state: AppState) {
    let _ = state.sidecar.request("fixture_exit", None);
    state.window.destroy();
    daemon.stop.send(()).unwrap();
    daemon.server.join().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires a desktop display and isolated D-Bus/XDG directories; fixture sidecar only"]
fn fixture_suppressed_preview_refresh_keeps_one_clickable_popup() {
    let daemon = notification_daemon();
    let (root, state) = fixture_chat("duplicate-refresh");
    let photo = picture(&root, "photo.png");
    receive_photo(&state, "201", &photo);
    pump_until("the popup", || popups(&daemon).len() == 1);

    refresh_notification_media(&state, "201", &photo);
    pump_for(Duration::from_millis(400));
    assert_eq!(calls(&daemon)[1].shown, None, "the repeat must be refused");
    assert_eq!(popups(&daemon), [71].into());
    assert!(state.notification_replies.borrow().fallbacks.is_empty());

    daemon.click.send(71).unwrap();
    pump_until("the chat to open", || {
        state.current_chat.borrow().as_deref() == Some(CHAT)
    });
    // A popup the user already used must not come back.
    let sent = calls(&daemon).len();
    pump_for(Duration::from_millis(1500));
    assert_eq!(calls(&daemon).len(), sent);
    finish(daemon, root, state);
}

#[test]
#[ignore = "requires a desktop display and isolated D-Bus/XDG directories; fixture sidecar only"]
fn fixture_failed_notification_still_falls_back_to_gio() {
    let daemon = notification_daemon();
    let (root, state) = fixture_chat("duplicate-failure");
    *daemon.refuse_next.lock().unwrap() = Some("org.freedesktop.DBus.Error.Failed");
    receive_photo(&state, "202", &picture(&root, "photo.png"));
    pump_until("the GIO popup", || popups(&daemon).len() == 1);
    assert_eq!(calls(&daemon).len(), 2);
    assert_eq!(state.notification_replies.borrow().fallbacks.len(), 1);
    finish(daemon, root, state);
}

#[test]
#[ignore = "requires a desktop display and isolated D-Bus/XDG directories; fixture sidecar only"]
fn fixture_suppressed_late_image_reaches_the_popup_after_the_window() {
    let daemon = notification_daemon();
    let (root, state) = fixture_chat("duplicate-late-image");
    receive_photo(&state, "203", &picture(&root, "thumbnail.png"));
    pump_until("the popup", || popups(&daemon).len() == 1);

    refresh_notification_media(&state, "203", &picture(&root, "original.png"));
    pump_until("the later image", || {
        calls(&daemon).iter().any(|call| {
            call.shown == Some(71)
                && call
                    .image
                    .as_deref()
                    .is_some_and(|image| image.ends_with("original.png"))
        })
    });
    assert_eq!(popups(&daemon), [71].into());
    assert_eq!(calls(&daemon).last().unwrap().replaces, 71);
    finish(daemon, root, state);
}

#[test]
#[ignore = "requires a desktop display and isolated D-Bus/XDG directories; fixture sidecar only"]
fn fixture_suppressed_first_popup_is_shown_after_the_window() {
    let daemon = notification_daemon();
    let (root, state) = fixture_chat("duplicate-first");
    *daemon.refuse_next.lock().unwrap() = Some(EXCESS_NOTIFICATION);
    receive_photo(&state, "204", &picture(&root, "photo.png"));
    pump_until("the popup", || popups(&daemon).len() == 1);
    let calls_made = calls(&daemon);
    assert_eq!(calls_made.len(), 2);
    assert_eq!(calls_made[1].replaces, 0);
    assert!(state.notification_replies.borrow().fallbacks.is_empty());
    finish(daemon, root, state);
}

/// Without a reply button, two messages can look identical while carrying
/// different tokens, and registering the newer one retires the older one.
#[test]
#[ignore = "requires a desktop display and isolated D-Bus/XDG directories; fixture sidecar only"]
fn fixture_suppressed_replacement_routes_the_kept_popup_to_the_new_token() {
    use crate::desktop_notify::{ChatNotification, show_chat_notification};
    use crate::tray::TrayAction;
    let daemon = notification_daemon();
    let (tx, rx) = async_channel::unbounded();
    let request = ChatNotification {
        title: "Fixture",
        body: "Same text",
        avatar_path: None,
        image_path: None,
        reply_token: Some("old-context"),
        allow_reply: false,
        suppress_sound: true,
        sticker: false,
        replace: None,
    };
    let first = show_chat_notification(&request, tx.clone()).unwrap();
    let repeat = ChatNotification {
        reply_token: Some("new-context"),
        replace: Some(&first),
        ..request
    };
    assert!(show_chat_notification(&repeat, tx).is_err());
    daemon.click.send(71).unwrap();
    pump_until("the click", || !rx.is_empty());
    assert!(matches!(
        rx.try_recv().unwrap(),
        TrayAction::OpenNotification { token } if token == "new-context"
    ));
    daemon.stop.send(()).unwrap();
    daemon.server.join().unwrap();
}
