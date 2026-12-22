use super::*;
use crate::protocol::LineEmoji;

#[derive(Clone)]
pub(super) struct EmojiText {
    view: gtk::TextView,
    list: glib::WeakRef<gtk::Widget>,
    text: String,
    emojis: Vec<LineEmoji>,
    mentions: Vec<crate::protocol::Mention>,
    links: Vec<link_policy::LinkSpan>,
}

impl EmojiText {
    pub(super) fn is_inside(&self, ancestor: &gtk::Widget) -> bool {
        self.view.is_ancestor(ancestor)
    }
}

fn ranges(text: &str, emojis: &[LineEmoji]) -> Vec<(usize, usize, String)> {
    let mut boundaries: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
    boundaries.push(text.len());
    let mut previous = 0;
    emojis
        .iter()
        .take(100)
        .filter_map(|emoji| {
            if emoji.start < previous || emoji.end <= emoji.start {
                return None;
            }
            let (&start, &end) = (boundaries.get(emoji.start)?, boundaries.get(emoji.end)?);
            previous = emoji.end;
            Some((start, end, emoji.key.clone()))
        })
        .collect()
}

fn shifts(
    textures: &HashMap<String, gdk::Texture>,
    text: &str,
    emojis: &[LineEmoji],
) -> Vec<(usize, usize)> {
    ranges(text, emojis)
        .into_iter()
        .filter(|(_, _, key)| textures.contains_key(key))
        .map(|(start, end, _)| {
            (
                text[..end].chars().count(),
                text[start..end].chars().count() - 1,
            )
        })
        .collect()
}

/// Maps a buffer offset (emoji images count as one char) back to a message text offset.
fn original_offset(buffer_offset: usize, shifts: &[(usize, usize)]) -> usize {
    let mut shifted = 0;
    for (end, n) in shifts {
        if buffer_offset >= end.saturating_sub(shifted + n) {
            shifted += n;
        } else {
            break;
        }
    }
    buffer_offset + shifted
}

fn text_offset_at(
    view: &gtk::TextView,
    textures: &HashMap<String, gdk::Texture>,
    content: &EmojiText,
    x: f64,
    y: f64,
) -> Option<usize> {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
    let iter = view.iter_at_location(bx, by)?;
    Some(original_offset(
        iter.offset().max(0) as usize,
        &shifts(textures, &content.text, &content.emojis),
    ))
}

fn wire_click(state: &AppState, content: &EmojiText) {
    let click = gtk::GestureClick::builder()
        .button(1)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let press = Rc::new(std::cell::Cell::new((0.0, 0.0)));
    {
        let press = press.clone();
        click.connect_pressed(move |_, _, x, y| {
            // Let the TextView start a text selection; a press that stays put
            // still activates a mention or link on release.
            press.set((x, y));
        });
    }
    {
        let (state, content) = (state.clone(), content.clone());
        click.connect_released(move |_, n, x, y| {
            let (px, py) = press.get();
            if n != 1 || (x - px).abs() > 4.0 || (y - py).abs() > 4.0 {
                return;
            }
            let textures = state.emoji_textures.borrow();
            let Some(offset) = text_offset_at(&content.view, &textures, &content, x, y) else {
                return;
            };
            if let Some(mid) = mentions::mention_at(&content.mentions, offset) {
                let mid = mid.to_string();
                drop(textures);
                user_profile::open(&state, &mid);
            } else if let Some(url) =
                link_policy::link_at(&content.links, offset).map(|l| l.url.clone())
            {
                drop(textures);
                super::open_uri(&url);
            }
        });
    }
    content.view.add_controller(click);
    let motion = gtk::EventControllerMotion::new();
    {
        let (textures, content) = (state.emoji_textures.clone(), content.clone());
        motion.connect_motion(move |_, x, y| {
            let textures = textures.borrow();
            let clickable =
                text_offset_at(&content.view, &textures, &content, x, y).is_some_and(|offset| {
                    mentions::mention_at(&content.mentions, offset).is_some()
                        || link_policy::link_at(&content.links, offset).is_some()
                });
            content
                .view
                .set_cursor_from_name(Some(if clickable { "pointer" } else { "text" }));
        });
    }
    content.view.add_controller(motion);
}

fn render(textures: &HashMap<String, gdk::Texture>, content: &EmojiText) {
    let buffer = content.view.buffer();
    buffer.set_text("");
    let mut iter = buffer.end_iter();
    let mut previous = 0;
    let mut shifts: Vec<(usize, usize)> = Vec::new();
    for (start, end, key) in ranges(&content.text, &content.emojis) {
        buffer.insert(&mut iter, &content.text[previous..start]);
        if let Some(texture) = textures.get(&key) {
            buffer.insert_paintable(&mut iter, texture);
            shifts.push((
                content.text[..end].chars().count(),
                content.text[start..end].chars().count() - 1,
            ));
        } else {
            // 取得失敗時も代替テキストを残し、本文を欠落させない。
            buffer.insert(&mut iter, &content.text[start..end]);
        }
        previous = end;
    }
    buffer.insert(&mut iter, &content.text[previous..]);
    let tag = buffer.tag_table().lookup("mention").unwrap_or_else(|| {
        let tag = gtk::TextTag::builder()
            .name("mention")
            .weight(700)
            .underline(gtk::pango::Underline::Single)
            .build();
        buffer.tag_table().add(&tag);
        tag
    });
    tag.set_foreground_rgba(Some(&mentions::color(&content.view)));
    theme::bind_inline_tag(&tag, &content.view);
    let adjust = |offset: usize| {
        offset.saturating_sub(
            shifts
                .iter()
                .filter(|(end, _)| *end <= offset)
                .map(|(_, n)| *n)
                .sum::<usize>(),
        )
    };
    for mention in &content.mentions {
        if mention.start < mention.end && mention.end <= content.text.chars().count() {
            buffer.apply_tag(
                &tag,
                &buffer.iter_at_offset(adjust(mention.start) as i32),
                &buffer.iter_at_offset(adjust(mention.end) as i32),
            );
        }
    }
    let link_tag = buffer.tag_table().lookup("link").unwrap_or_else(|| {
        let tag = gtk::TextTag::builder()
            .name("link")
            .underline(gtk::pango::Underline::Single)
            .build();
        buffer.tag_table().add(&tag);
        tag
    });
    link_tag.set_foreground_rgba(Some(&mentions::color(&content.view)));
    theme::bind_inline_tag(&link_tag, &content.view);
    for link in &content.links {
        buffer.apply_tag(
            &link_tag,
            &buffer.iter_at_offset(adjust(link.start) as i32),
            &buffer.iter_at_offset(adjust(link.end) as i32),
        );
    }
    if let Some(list) = content.list.upgrade() {
        fit(&content.view, &list);
    }
}

/// Sizes the view to its text, up to the width of other bubbles, because a text
/// view asks for no size of its own before it is drawn.
/// A new view reports the default font until its first frame, so the font comes
/// from the conversation around it, which already has the chosen one.
fn fit(view: &gtk::TextView, list: &gtk::Widget) {
    let buffer = view.buffer();
    let text = buffer.slice(&buffer.start_iter(), &buffer.end_iter(), true);
    let layout = view.create_pango_layout(Some(&text));
    layout.set_font_description(list.pango_context().font_description().as_ref());
    let attrs = gtk::pango::AttrList::new();
    let mention = buffer.tag_table().lookup("mention");
    let mut iter = buffer.start_iter();
    for (index, ch) in text.char_indices() {
        let (start, end) = (index as u32, (index + ch.len_utf8()) as u32);
        if let Some(picture) = iter.paintable() {
            let (width, height) = (picture.intrinsic_width(), picture.intrinsic_height());
            // Pictures stand on the baseline of their line.
            let area = gtk::pango::Rectangle::new(
                0,
                -height * gtk::pango::SCALE,
                width * gtk::pango::SCALE,
                height * gtk::pango::SCALE,
            );
            let mut shape = gtk::pango::AttrShape::new(&area, &area);
            shape.set_start_index(start);
            shape.set_end_index(end);
            attrs.insert(shape);
        } else if mention.as_ref().is_some_and(|tag| iter.has_tag(tag)) {
            let mut bold = gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold);
            bold.set_start_index(start);
            bold.set_end_index(end);
            attrs.insert(bold);
        }
        iter.forward_char();
    }
    layout.set_attributes(Some(&attrs));
    // Each run of text is rounded up on its own when it is drawn.
    let width = layout.pixel_size().0 + 4;
    let wraps = width > 340;
    if wraps {
        layout.set_width(340 * gtk::pango::SCALE);
        layout.set_wrap(gtk::pango::WrapMode::WordChar);
    }
    view.set_wrap_mode(if wraps {
        gtk::WrapMode::WordChar
    } else {
        gtk::WrapMode::None
    });
    // The list measures a row before its text view has laid out any text, and
    // can keep that height, so ask for the height as well.
    view.set_size_request(width.clamp(28, 340), layout.pixel_size().1);
}

/// Fits the view again after the user changes the font. New styles reach the
/// widgets during a frame, so measure at the start of the one after it.
fn refit_on_font_change(view: &gtk::TextView, list: &gtk::Widget) {
    let (view, list) = (view.downgrade(), list.downgrade());
    theme::observe_fonts(move |before| {
        let (Some(current), Some(_)) = (view.upgrade(), list.upgrade()) else {
            return false;
        };
        if !before {
            let list = list.clone();
            let frames = std::cell::Cell::new(0);
            current.add_tick_callback(move |view, _| {
                frames.set(frames.get() + 1);
                if frames.get() < 2 {
                    return glib::ControlFlow::Continue;
                }
                if let Some(list) = list.upgrade() {
                    fit(view, &list);
                }
                glib::ControlFlow::Break
            });
        }
        true
    });
}

fn links_for(
    text: &str,
    mentions: &[crate::protocol::Mention],
    links: &[link_policy::LinkSpan],
) -> Vec<link_policy::LinkSpan> {
    let chars = text.chars().count();
    links
        .iter()
        .filter(|link| {
            link.kind != link_policy::LinkKind::Skip
                && link.end > link.start
                && link.end <= chars
                && !mentions.iter().any(|mention| {
                    !mention.all
                        && mentions::is_user_mid(&mention.mid)
                        && mention.start < link.end
                        && link.start < mention.end
                })
        })
        .cloned()
        .collect()
}

pub(super) fn append(state: &AppState, bubble: &gtk::Box, message: &MessageInfo) {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .css_classes(["line-bubble-text", "line-emoji-text"])
        .build();
    view.set_cursor_from_name(Some("default"));
    view.update_property(&[gtk::accessible::Property::Label(&message.text)]);
    let list: &gtk::Widget = state.message_scroll.upcast_ref();
    let content = EmojiText {
        view: view.clone(),
        list: list.downgrade(),
        text: message.text.clone(),
        emojis: message.emojis.clone(),
        mentions: message.mentions.clone(),
        links: links_for(
            &message.text,
            &message.mentions,
            &link_policy::link_spans(&message.text),
        ),
    };
    render(&state.emoji_textures.borrow(), &content);
    // 親の日本語フォントが適用された後に幅を測り直す。
    let textures = state.emoji_textures.clone();
    let weak = view.downgrade();
    let text = message.text.clone();
    let emojis = message.emojis.clone();
    let mentions = message.mentions.clone();
    let links = content.links.clone();
    let list = content.list.clone();
    view.connect_map(move |_| {
        if let Some(view) = weak.upgrade() {
            render(
                &textures.borrow(),
                &EmojiText {
                    view,
                    list: list.clone(),
                    text: text.clone(),
                    emojis: emojis.clone(),
                    mentions: mentions.clone(),
                    links: links.clone(),
                },
            );
        }
    });
    wire_click(state, &content);
    refit_on_font_change(&view, state.message_scroll.upcast_ref());
    state.emoji_views.borrow_mut().push(content);
    bubble.append(&view);
}

pub(super) fn ready(state: &AppState, key: String, path: String) {
    if state.emoji_textures.borrow().contains_key(&key) {
        return;
    }
    let Ok(pixbuf) = Pixbuf::from_file_at_scale(path, 28, 28, true) else {
        return;
    };
    state
        .emoji_textures
        .borrow_mut()
        .insert(key.clone(), gdk::Texture::for_pixbuf(&pixbuf));
    for content in state.emoji_views.borrow().iter() {
        if content.emojis.iter().any(|emoji| emoji.key == key) {
            render(&state.emoji_textures.borrow(), content);
        }
    }
    reactions::emoji_ready(state, &key);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buffer_offsets_map_back_past_emoji_images() {
        // "a(smile)b@c": emoji occupies chars 1..8 and renders as one image char.
        let shifts = vec![(8, 6)];
        assert_eq!(original_offset(0, &shifts), 0);
        assert_eq!(original_offset(1, &shifts), 1);
        assert_eq!(original_offset(2, &shifts), 8);
        assert_eq!(original_offset(4, &shifts), 10);
    }
    #[test]
    fn emoji_ranges_keep_unicode_and_reject_overlapping_or_invalid_offsets() {
        let text = "😀前(顔)後";
        let emojis = vec![
            LineEmoji {
                start: 2,
                end: 5,
                key: "face".into(),
            },
            LineEmoji {
                start: 3,
                end: 6,
                key: "overlap".into(),
            },
            LineEmoji {
                start: 6,
                end: 999,
                key: "outside".into(),
            },
        ];
        let ranges = ranges(text, &emojis);
        assert_eq!(ranges.len(), 1);
        assert_eq!(&text[..ranges[0].0], "😀前");
        assert_eq!(&text[ranges[0].0..ranges[0].1], "(顔)");
        assert_eq!(&text[ranges[0].1..], "後");
    }

    #[test]
    fn emoji_messages_link_urls_but_not_code_or_mention_ranges() {
        let text = "😀 see https://example.org/x";
        let mentions = vec![crate::protocol::Mention {
            start: 6,
            end: 27,
            mid: "u-person".into(),
            all: false,
            emoji: None,
        }];
        let links = link_policy::link_spans(text);
        assert_eq!(links.len(), 1);
        assert!(links_for(text, &mentions, &links).is_empty());
        assert_eq!(links_for(text, &[], &links).len(), 1);
        let code = "```\nhttps://example.org/x\n```";
        let links = link_policy::link_spans(code);
        assert!(links_for(code, &[], &links).is_empty());
    }
}
