// Based on yuki-kanemaru/Line-GTK f8a249b (src/ui/sticker_suggest.rs).
use super::*;

const SUGGEST_DEBOUNCE_MS: u64 = 90;
const SUGGEST_LIMIT: usize = 16;
const SUGGEST_MAX_CHARS: usize = 24;

pub(super) struct State {
    revealer: gtk::Revealer,
    list: gtk::Box,
    close_btn: gtk::Button,
    hover_preview: sticker_preview::HoverPreview,
    /// An input method is composing. Lookups wait until it commits or cancels.
    composing: bool,
    generation: u64,
    /// The query the user dismissed or sent from. It stays hidden until the text changes.
    dismissed_query: Option<String>,
    /// The query whose suggestions the row currently shows.
    last_query: String,
}

impl State {
    pub(super) fn new() -> Self {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .valign(gtk::Align::Center)
            .css_classes(["line-sticker-suggest-list"])
            .build();
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .propagate_natural_height(true)
            .child(&list)
            .css_classes(["line-sticker-suggest-scroll"])
            .build();
        // Focusable so keyboard users can Tab to it; a click must not steal focus from the composer.
        let close_btn = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .valign(gtk::Align::Center)
            .focus_on_click(false)
            .css_classes(["flat", "circular", "line-sticker-suggest-close"])
            .build();
        let bar = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .margin_start(12)
            .margin_end(12)
            .margin_top(2)
            .margin_bottom(2)
            .css_classes(["line-sticker-suggest-bar"])
            .build();
        bar.append(&scroll);
        bar.append(&close_btn);
        let revealer = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .transition_duration(120)
            .reveal_child(false)
            .child(&bar)
            .css_classes(["line-sticker-suggest-revealer"])
            .build();
        Self {
            revealer,
            list,
            close_btn,
            hover_preview: sticker_preview::HoverPreview::default(),
            composing: false,
            generation: 0,
            dismissed_query: None,
            last_query: String::new(),
        }
    }
}

pub(super) fn wire(state: &AppState) {
    let (revealer, close_btn) = {
        let suggest = state.sticker_suggest.borrow();
        (suggest.revealer.clone(), suggest.close_btn.clone())
    };
    state
        .conversation
        .insert_child_after(&revealer, Some(&state.reply_preview));

    let s = state.clone();
    close_btn.connect_clicked(move |_| {
        dismiss(&s);
    });

    let s = state.clone();
    state.composer.buffer().connect_changed(move |_| {
        schedule_query(&s);
    });
    // The caret moving into an @mention must hide the row too.
    let s = state.clone();
    state
        .composer
        .buffer()
        .connect_cursor_position_notify(move |_| schedule_query(&s));

    let s = state.clone();
    state.composer.connect_preedit_changed(move |_, text| {
        let composing = !text.is_empty();
        if composing {
            // Hide and drop in-flight answers so the candidate list cannot be
            // clicked while the input method is still composing.
            s.sticker_suggest.borrow_mut().composing = true;
            hide(&s);
        } else {
            s.sticker_suggest.borrow_mut().composing = false;
            schedule_query(&s);
        }
    });

    apply_language(state);
}

pub(super) fn apply_language(state: &AppState) {
    let tip = crate::i18n::t("sticker_suggest_close");
    let close_btn = state.sticker_suggest.borrow().close_btn.clone();
    close_btn.set_tooltip_text(Some(&tip));
    close_btn.update_property(&[gtk::accessible::Property::Label(&tip)]);
}

/// The setting was switched in Settings.
pub(super) fn on_preference_changed(state: &AppState) {
    if !state.config.borrow().sticker_suggestions {
        reset(state);
    } else {
        {
            let mut suggest = state.sticker_suggest.borrow_mut();
            suggest.dismissed_query = None;
            suggest.last_query.clear();
        }
        schedule_query(state);
    }
}

/// Escape closes the row. Returns false when no row is open, so the key goes on.
pub(super) fn dismiss(state: &AppState) -> bool {
    let was_open = state.sticker_suggest.borrow().revealer.reveals_child();
    if !was_open {
        return false;
    }
    let query = active_query(state);
    {
        let mut suggest = state.sticker_suggest.borrow_mut();
        suggest.dismissed_query = if query.trim().is_empty() {
            None
        } else {
            Some(query)
        };
    }
    hide(state);
    true
}

/// Closes the row and drops any lookup still in flight.
pub(super) fn hide(state: &AppState) {
    {
        let mut suggest = state.sticker_suggest.borrow_mut();
        suggest.generation = suggest.generation.wrapping_add(1);
        suggest.last_query.clear();
        suggest.revealer.set_reveal_child(false);
    }
    clear_list(state);
}

/// Chat switch, logout, session end, or the setting turned off.
pub(super) fn reset(state: &AppState) {
    {
        let mut suggest = state.sticker_suggest.borrow_mut();
        suggest.dismissed_query = None;
    }
    hide(state);
}

fn clear_list(state: &AppState) {
    let list = state.sticker_suggest.borrow().list.clone();
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn active_query(state: &AppState) -> String {
    let buffer = state.composer.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

/// Everything the lookup needs to be true right now.
fn lookup_allowed(state: &AppState, query: &str) -> bool {
    let composing = state.sticker_suggest.borrow().composing;
    lookup_gate(
        state.config.borrow().sticker_suggestions,
        *state.session_ready.borrow(),
        state.current_chat.borrow().is_some(),
        composing,
        mentions::suggestions_yield(state),
        query,
    )
}

/// Pure form of the lookup rules; `schedule_query` runs no lookup unless this is true.
fn lookup_gate(
    enabled: bool,
    session_ready: bool,
    has_chat: bool,
    composing: bool,
    yields_to_mentions: bool,
    query: &str,
) -> bool {
    enabled && session_ready && has_chat && !composing && !yields_to_mentions && should_query(query)
}

fn should_query(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && !text.contains('\n')
        && !text.contains('\r')
        && trimmed.chars().count() <= SUGGEST_MAX_CHARS
}

pub(super) fn schedule_query(state: &AppState) {
    let query = active_query(state);
    if !lookup_allowed(state, &query) {
        if !should_query(&query) {
            state.sticker_suggest.borrow_mut().dismissed_query = None;
        }
        hide(state);
        return;
    }

    let generation = {
        let mut suggest = state.sticker_suggest.borrow_mut();
        if suggest.dismissed_query.as_deref() == Some(query.as_str()) {
            return;
        }
        suggest.dismissed_query = None;
        if suggest.last_query == query && suggest.revealer.reveals_child() {
            return;
        }
        suggest.generation = suggest.generation.wrapping_add(1);
        suggest.generation
    };

    let s = state.clone();
    let query_clone = query.clone();
    glib::timeout_add_local_once(
        std::time::Duration::from_millis(SUGGEST_DEBOUNCE_MS),
        move || {
            if s.sticker_suggest.borrow().generation != generation {
                return;
            }
            if active_query(&s) != query_clone || !lookup_allowed(&s, &query_clone) {
                return;
            }
            let account = s.self_mid.borrow().clone().unwrap_or_default();
            match s.sidecar.suggest_stickers(&query_clone, SUGGEST_LIMIT) {
                Ok(id) => {
                    s.pending.borrow_mut().insert(
                        id,
                        Pending::SuggestStickers {
                            generation,
                            query: query_clone,
                            account,
                        },
                    );
                }
                Err(error) => {
                    tracing::debug!(%error, "sticker suggest request failed");
                }
            }
        },
    );
}

pub(super) fn handle_result(
    state: &AppState,
    generation: u64,
    account: &str,
    query: &str,
    result: &serde_json::Value,
) {
    let current_account = state.self_mid.borrow().clone().unwrap_or_default();
    if state.sticker_suggest.borrow().generation != generation
        || current_account != account
        || result.get("stale").and_then(|v| v.as_bool()) == Some(true)
    {
        return;
    }
    if active_query(state) != query || !lookup_allowed(state, query) {
        hide(state);
        return;
    }

    let items = result
        .get("suggestions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    clear_list(state);
    let (list, revealer, hover_preview) = {
        let suggest = state.sticker_suggest.borrow();
        (
            suggest.list.clone(),
            suggest.revealer.clone(),
            suggest.hover_preview.clone(),
        )
    };

    let mut added = 0usize;
    for (idx, item) in items.iter().enumerate() {
        let sticker_id = item
            .get("stickerId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let package_id = item
            .get("packageId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let version = item
            .get("version")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let pack_name = item
            .get("packName")
            .and_then(|v| v.as_str())
            .unwrap_or("Stickers")
            .to_string();
        let Some(path) = item
            .get("imagePath")
            .and_then(|v| v.as_str())
            .filter(|p| !p.is_empty())
            .map(|s| s.to_string())
        else {
            continue;
        };
        if sticker_id.is_empty() || package_id.is_empty() {
            continue;
        }

        // Buttons take keyboard focus (Tab) but a click must not move focus out of the composer.
        let btn = gtk::Button::builder()
            .focus_on_click(false)
            .can_focus(true)
            .css_classes(["flat", "line-sticker-suggest-cell"])
            .build();
        let choice = crate::i18n::tf(
            "sticker_choice",
            &[("pack", &pack_name), ("number", &(idx + 1).to_string())],
        );
        btn.set_tooltip_text(Some(&choice));
        btn.update_property(&[gtk::accessible::Property::Label(&choice)]);

        let pic = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .css_classes(["line-sticker-suggest-thumb"])
            .build();
        pic.set_size_request(58, 58);
        media::attach_texture_async(pic.clone(), path.clone(), 96);
        btn.set_child(Some(&pic));

        let animate = state.config.borrow().animations;
        hover_preview.wire(
            &btn,
            Some(path.clone()),
            pack_name,
            animate,
            state.config.clone(),
        );

        let s = state.clone();
        let query_owned = query.to_string();
        btn.connect_clicked(move |_| {
            send_choice(
                &s,
                &query_owned,
                &sticker_id,
                &package_id,
                version.as_deref(),
                &path,
            );
        });

        list.append(&btn);
        added += 1;
    }

    if added > 0 {
        state.sticker_suggest.borrow_mut().last_query = query.to_string();
        revealer.set_reveal_child(true);
    } else {
        hide(state);
    }
}

/// Sends the sticker the user clicked. Only an explicit click reaches here.
/// The row closes and the typed text stays in the composer; the same text is
/// not suggested again until it changes.
fn send_choice(
    state: &AppState,
    query: &str,
    sticker_id: &str,
    package_id: &str,
    version: Option<&str>,
    path: &str,
) {
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    if state.current_chat.borrow().is_none() {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    }
    if cache_boot::active(state) {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    state.sticker_suggest.borrow_mut().dismissed_query = Some(query.to_string());
    hide(state);
    composer_media::send_sticker_now(state, sticker_id, package_id, version, Some(path));
    state.composer.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_empty_multiline_and_long_queries() {
        assert!(should_query("了解！"));
        assert!(should_query("眠いー"));
        assert!(!should_query(""));
        assert!(!should_query("   "));
        assert!(!should_query("了解\n明日ね"));
        assert!(!should_query(
            "これは二十五文字を超えるとても長い文章なので予測変換しない"
        ));
    }

    #[test]
    fn setting_off_means_no_lookup_at_all() {
        assert!(lookup_gate(true, true, true, false, false, "了解"));
        assert!(!lookup_gate(false, true, true, false, false, "了解"));
    }

    #[test]
    fn no_lookup_before_session_chat_or_while_composing() {
        assert!(!lookup_gate(true, false, true, false, false, "了解"));
        assert!(!lookup_gate(true, true, false, false, false, "了解"));
        assert!(!lookup_gate(true, true, true, true, false, "了解"));
    }

    #[test]
    fn mention_picker_and_empty_text_block_suggestions() {
        assert!(!lookup_gate(true, true, true, false, true, "了解"));
        assert!(!lookup_gate(true, true, true, false, false, ""));
    }
}
