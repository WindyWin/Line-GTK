use crate::protocol::{CallHistory, MessageInfo};
use gtk::prelude::*;

struct HistoryCard {
    title_key: &'static str,
    icon_name: &'static str,
    duration: Option<String>,
    missed: bool,
    invite: bool,
}

fn legacy_duration(text: &str) -> Option<i64> {
    let (duration, result) = text
        .trim()
        .strip_prefix("Call History : ")?
        .split_once(" millisecs, Result: ")?;
    if !result.chars().all(|c| c.is_ascii_digit()) || result.is_empty() {
        return None;
    }
    duration.parse::<i64>().ok().filter(|value| *value >= 0)
}

fn card_data(message: &MessageInfo) -> Option<HistoryCard> {
    if !message.content_type.eq_ignore_ascii_case("CALL") {
        return None;
    }
    let fallback = CallHistory {
        group: false,
        invite: false,
        group_mid: None,
        video: false,
        status: "unknown".into(),
        duration_ms: message
            .duration_ms
            .filter(|value| *value >= 0)
            .or_else(|| legacy_duration(&message.text)),
    };
    let history = message.call_history.as_ref().unwrap_or(&fallback);
    let invite = history.invite;
    let duration = (!invite)
        .then(|| history.duration_ms.filter(|value| *value > 0))
        .flatten()
        .map(|value| {
            let seconds = value / 1000;
            let minutes = seconds / 60;
            if minutes >= 60 {
                format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds % 60)
            } else {
                format!("{}:{:02}", minutes, seconds % 60)
            }
        });
    // 時間ゼロや未知の数値コードから、応答の有無を推測しない。
    let group = is_group_call(message);
    let unanswered = !group && duration.is_none() && history.status == "unanswered";
    let title_key = if invite {
        match (history.video, message.mine) {
            (false, false) => "call_history_group_invite",
            (false, true) => "call_history_group_invite_sent",
            (true, false) => "call_history_group_video_invite",
            (true, true) => "call_history_group_video_invite_sent",
        }
    } else if group {
        if history.video {
            "call_history_group_video"
        } else {
            "call_history_group"
        }
    } else {
        match (history.video, message.mine, unanswered) {
            (false, false, false) => "call_history_incoming",
            (false, true, false) => "call_history_outgoing",
            (false, false, true) => "call_history_missed",
            (false, true, true) => "call_history_unanswered",
            (true, false, false) => "call_history_video_incoming",
            (true, true, false) => "call_history_video_outgoing",
            (true, false, true) => "call_history_video_missed",
            (true, true, true) => "call_history_video_unanswered",
        }
    };
    let missed = unanswered && !message.mine;
    let icon_name = if history.video {
        "camera-video-symbolic"
    } else if group {
        "system-users-symbolic"
    } else if missed {
        "call-missed-symbolic"
    } else if message.mine {
        "call-outgoing-symbolic"
    } else {
        "call-incoming-symbolic"
    };
    Some(HistoryCard {
        title_key,
        icon_name,
        duration,
        missed,
        invite,
    })
}

pub(super) fn is_group_call(message: &MessageInfo) -> bool {
    message.content_type.eq_ignore_ascii_case("CALL")
        && (message
            .call_history
            .as_ref()
            .is_some_and(|history| history.group || history.invite || history.group_mid.is_some())
            || message.to.starts_with(['c', 'r'])
            || message.from.starts_with(['c', 'r']))
}

pub(super) fn group_name(state: &super::AppState, message: &MessageInfo) -> Option<String> {
    let mid = message
        .call_history
        .as_ref()
        .and_then(|history| history.group_mid.as_deref())
        .filter(|mid| !mid.is_empty())?;
    state
        .chats
        .borrow()
        .iter()
        .find(|chat| chat.mid == mid)
        .map(|chat| chat.name.trim())
        .filter(|name| !name.is_empty() && *name != mid)
        .map(str::to_string)
}

pub(super) fn history_preview(message: &MessageInfo) -> Option<String> {
    history_preview_with_group(message, None)
}

pub(super) fn history_preview_with_group(
    message: &MessageInfo,
    group_name: Option<&str>,
) -> Option<String> {
    let card = card_data(message)?;
    let title = crate::i18n::t(card.title_key);
    if card.invite
        && let Some(group) = group_name.map(str::trim).filter(|name| !name.is_empty())
    {
        return Some(crate::i18n::tf(
            "call_history_group_invite_named",
            &[("label", &title), ("group", group)],
        ));
    }
    Some(match card.duration {
        Some(duration) => format!("{title} · {duration}"),
        None => title,
    })
}

pub(super) fn append_history_card(
    bubble: &gtk::Box,
    message: &MessageInfo,
    group_name: Option<&str>,
) {
    let Some(card) = card_data(message) else {
        return;
    };
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(14)
        .css_classes(["line-history-card"])
        .build();
    if card.missed {
        row.add_css_class("line-history-missed");
    }
    let icon = gtk::Image::builder()
        .icon_name(card.icon_name)
        .pixel_size(28)
        .valign(gtk::Align::Center)
        .css_classes(["line-history-icon"])
        .build();
    let text = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(5)
        .valign(gtk::Align::Center)
        .build();
    text.append(
        &gtk::Label::builder()
            .label(crate::i18n::t(card.title_key))
            .xalign(0.0)
            .wrap(true)
            .max_width_chars(24)
            .selectable(true)
            .css_classes(["line-history-title"])
            .build(),
    );
    if let Some(duration) = card.duration {
        text.append(
            &gtk::Label::builder()
                .label(crate::i18n::tf(
                    "call_history_duration",
                    &[("duration", &duration)],
                ))
                .xalign(0.0)
                .selectable(true)
                .css_classes(["line-history-duration"])
                .build(),
        );
    } else if card.invite
        && let Some(group) = group_name.map(str::trim).filter(|name| !name.is_empty())
    {
        text.append(
            &gtk::Label::builder()
                .label(group)
                .xalign(0.0)
                .wrap(true)
                .max_width_chars(24)
                .selectable(true)
                .css_classes(["line-history-duration"])
                .build(),
        );
    }
    row.append(&icon);
    row.append(&text);
    bubble.append(&row);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(value: serde_json::Value) -> MessageInfo {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn old_incoming_and_outgoing_records_keep_direction_and_duration() {
        let mut incoming = message(serde_json::json!({
            "contentType": "CALL", "text": "Call History : 136000 millisecs, Result: 16"
        }));
        let card = card_data(&incoming).unwrap();
        assert_eq!(card.title_key, "call_history_incoming");
        assert_eq!(card.icon_name, "call-incoming-symbolic");
        assert_eq!(card.duration.as_deref(), Some("2:16"));
        incoming.mine = true;
        assert_eq!(
            card_data(&incoming).unwrap().title_key,
            "call_history_outgoing"
        );
    }

    #[test]
    fn unknown_zero_duration_is_not_assumed_to_be_missed() {
        let incoming = message(serde_json::json!({
            "contentType": "CALL", "text": "Call History : 0 millisecs, Result: 77", "durationMs": 0
        }));
        let card = card_data(&incoming).unwrap();
        assert_eq!(card.title_key, "call_history_incoming");
        assert!(!card.missed);
        assert!(card.duration.is_none());
    }

    #[test]
    fn explicit_missed_video_and_long_calls_have_specific_presentations() {
        let missed = message(serde_json::json!({
            "contentType": "CALL", "callHistory": { "video": true, "status": "unanswered", "durationMs": 0 }
        }));
        let card = card_data(&missed).unwrap();
        assert_eq!(card.title_key, "call_history_video_missed");
        assert!(card.missed);
        let completed = message(serde_json::json!({
            "contentType": "CALL", "durationMs": 3723000
        }));
        assert_eq!(
            card_data(&completed).unwrap().duration.as_deref(),
            Some("1:02:03")
        );
    }

    #[test]
    fn group_calls_do_not_imply_incoming_outgoing_or_missed() {
        for mid in ["c-group", "r-room"] {
            for mine in [false, true] {
                for status in ["completed", "unanswered", "unknown"] {
                    let message = message(serde_json::json!({
                        "to": mid, "mine": mine, "contentType": "CALL",
                        "callHistory": {"status":status,"durationMs":0}
                    }));
                    let card = card_data(&message).unwrap();
                    assert_eq!(card.title_key, "call_history_group");
                    assert_eq!(card.icon_name, "system-users-symbolic");
                    assert!(!card.missed);
                }
            }
        }
    }

    #[test]
    fn cached_group_records_keep_duration_and_video_without_destination() {
        let old = message(serde_json::json!({
            "to":"c-group", "contentType":"CALL", "text":"Call History : 10147000 millisecs, Result: 16"
        }));
        assert_eq!(
            card_data(&old).unwrap().duration.as_deref(),
            Some("2:49:07")
        );
        let saved = message(serde_json::json!({
            "contentType":"CALL", "callHistory":{"group":true,"video":true,"status":"unanswered"}
        }));
        let card = card_data(&saved).unwrap();
        assert_eq!(card.title_key, "call_history_group_video");
        assert!(!card.missed);
        assert!(!is_group_call(&message(
            serde_json::json!({"to":"c-group", "contentType":"NONE"})
        )));
    }

    #[test]
    fn regular_text_is_not_converted_into_call_history() {
        let text = message(serde_json::json!({
            "contentType": "NONE", "text": "Call History : 136000 millisecs, Result: 16"
        }));
        assert!(card_data(&text).is_none());
    }

    #[test]
    fn dm_group_call_invites_are_not_treated_as_incoming_calls() {
        let invite = message(serde_json::json!({
            "from": "u-inviter",
            "to": "u-self",
            "mine": false,
            "contentType": "CALL",
            "callHistory": {
                "group": true,
                "invite": true,
                "groupMid": "c-group-target",
                "video": false,
                "status": "unknown",
                "durationMs": 0
            }
        }));
        assert!(is_group_call(&invite));
        let card = card_data(&invite).unwrap();
        assert_eq!(card.title_key, "call_history_group_invite");
        assert_eq!(card.icon_name, "system-users-symbolic");
        assert!(card.invite);
        assert!(!card.missed);
        assert!(card.duration.is_none());

        let video_invite = message(serde_json::json!({
            "from": "u-inviter",
            "to": "u-self",
            "mine": false,
            "contentType": "CALL",
            "callHistory": {
                "group": true,
                "invite": true,
                "groupMid": "c-group-target",
                "video": true,
                "status": "unknown",
                "durationMs": 0
            }
        }));
        let video_card = card_data(&video_invite).unwrap();
        assert_eq!(video_card.title_key, "call_history_group_video_invite");
        assert_eq!(video_card.icon_name, "camera-video-symbolic");

        let sent_invite = message(serde_json::json!({
            "from": "u-self",
            "to": "u-peer",
            "mine": true,
            "contentType": "CALL",
            "callHistory": {
                "group": true,
                "invite": true,
                "video": false,
                "status": "unknown",
                "durationMs": 0
            }
        }));
        assert_eq!(
            card_data(&sent_invite).unwrap().title_key,
            "call_history_group_invite_sent"
        );
    }
}
