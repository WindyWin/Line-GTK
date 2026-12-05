# Duplicate LINE GTK notifications on KDE Plasma

On December 1, 2026, two LINE GTK notifications appeared on KDE Plasma. One opened the conversation and the other displayed an “expired session” warning. An isolated test reproduced both symptoms from a single message while LINE remained signed in.

## Live evidence

Plasma returned `org.freedesktop.Notifications.Error.ExcessNotificationGeneration` twice, and LINE GTK logged a retry through GIO each time. The host had KDE Plasma 6.8.2 and GLib 2.90.1 installed. A process check found one LINE GTK instance and its protocol sidecar.

| Local time (UTC+07:00) | Log timestamp (UTC) |
| --- | --- |
| 13:51:52.497621 | `2026-12-01T06:51:52.497621Z` |
| 13:51:53.054292 | `2026-12-01T06:51:53.054292Z` |

Source is `~/.local/share/line-gtk/line-gtk.log`, lines 18739–18740. These entries record the failed desktop calls and the GIO retry attempts. The notification refresh that triggered each call and the subsequent clicks were not recorded.

## Isolated reproduction

The test used LINE GTK, GLib’s freedesktop notification backend, a private D-Bus session, and a fixture sidecar and notification service. The fixture service applied Plasma’s rule for rejecting identical requests within one second. Plasma applies this rule to replacement requests as well as new notifications. [Plasma 6.8.2 notification server](https://github.com/KDE/plasma-workspace/blob/v6.8.2/libnotificationmanager/server_p.cpp#L200-L217)

1. Deliver one synthetic chat message and let LINE GTK show its popup. The service assigned it ID `71`.
2. Refresh the same message’s preview with the same image within one second. LINE GTK requested a replacement of ID `71`. The service returned `ExcessNotificationGeneration`.
3. Let the GIO fallback run. It sent a request with replacement ID `0`, creating popup `72` while `71` was still visible. Both popups carried the same action token. [Media refresh and fallback code](../src/ui/notifications.rs)
4. Click popup `72`. LINE GTK opened the chat and retired the action token. Click popup `71`. LINE GTK showed the expiry warning while its session remained ready. [Notification action handler](../src/ui/notification_reply.rs#L175-L186)

The expected result of a preview refresh is one clickable popup. The reproduced failure starts when LINE GTK treats the desktop service’s duplicate suppression as a generic delivery failure and sends a second popup through GIO.
