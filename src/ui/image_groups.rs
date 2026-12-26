//! Photos sent together (same LINE group tags, same sender, one after another)
//! are drawn as one grid, like LINE does, instead of a bubble per photo.
//!
//! The first photo of a group that reaches the list owns the row. Later photos
//! of the same group are added to that row while nothing else came between
//! them. Each photo keeps its own media slot, context menu and reactions, so
//! downloads, replies, reactions and unsending still work per photo.

use super::*;
use crate::protocol::ImageGroup;
use std::collections::BTreeMap;

/// Width of the whole grid, in pixels.
const GRID_WIDTH: i32 = 300;
/// Space between tiles.
const GAP: i32 = 3;
/// Photos drawn in the grid; the last tile says how many more there are.
const MOST_SHOWN: usize = 9;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GroupKey {
    from: String,
    id: String,
}

struct Grid {
    key: GroupKey,
    row: gtk::Box,
    bubble: gtk::Box,
    /// Photos by their place in the group, then id.
    members: BTreeMap<(u32, String), MessageInfo>,
}

#[derive(Default)]
pub(super) struct ImageGrids {
    /// Grids by the id of the message that owns the row.
    grids: HashMap<String, Grid>,
    /// Row owner of every photo in a grid, the owner included.
    owners: HashMap<String, String>,
    /// The group of the last message added below, while it can still grow.
    tail: Option<GroupKey>,
}

fn group_of(msg: &MessageInfo) -> Option<&ImageGroup> {
    let group = msg.image_group.as_ref()?;
    let plain = msg.content_type.eq_ignore_ascii_case("image")
        && !msg.id.is_empty()
        && !msg.id.starts_with("pending-")
        && !msg.decryption_failed
        && !msg.unsent_retained
        && msg.reply_to.is_none()
        && msg.chat_event.is_none();
    (plain && group.total > 1).then_some(group)
}

fn key_of(msg: &MessageInfo) -> Option<GroupKey> {
    group_of(msg).map(|group| GroupKey {
        from: msg.from.clone(),
        id: group.id.clone(),
    })
}

fn place(msg: &MessageInfo) -> (u32, String) {
    let seq = msg.image_group.as_ref().map_or(0, |group| group.seq);
    (seq, msg.id.clone())
}

/// How many tiles go on each line of a grid of `count` photos: lines of two
/// and three, the lines of two first.
pub(super) fn line_lengths(count: usize) -> Vec<usize> {
    match count {
        0 => Vec::new(),
        1 => vec![1],
        _ => {
            let pairs = match count % 3 {
                0 => 0,
                1 => 2,
                _ => 1,
            };
            let mut lines = vec![2; pairs];
            lines.extend(std::iter::repeat_n(3, (count - 2 * pairs) / 3));
            lines
        }
    }
}

/// Width and height of each tile on a line of `length` tiles.
pub(super) fn tile_size(length: usize) -> (i32, i32) {
    let length = length.max(1) as i32;
    let width = (GRID_WIDTH - GAP * (length - 1)) / length;
    let height = if length == 1 { 200 } else { width };
    (width, height)
}

/// Add `msg` to the grid above it when it is the next photo of that group.
/// Returns true when the message needs no row of its own.
pub(super) fn take(state: &AppState, msg: &MessageInfo) -> bool {
    let key = key_of(msg);
    let owner = {
        let grids = state.image_grids.borrow();
        let Some(key) = key.as_ref().filter(|key| grids.tail.as_ref() == Some(*key)) else {
            drop(grids);
            state.image_grids.borrow_mut().tail = None;
            return false;
        };
        grids
            .grids
            .iter()
            .find(|(_, grid)| grid.key == *key)
            .map(|(owner, grid)| (owner.clone(), grid.row.clone()))
    };
    let Some((owner, row)) = owner else {
        state.image_grids.borrow_mut().tail = None;
        return false;
    };
    {
        let mut grids = state.image_grids.borrow_mut();
        grids.owners.insert(msg.id.clone(), owner.clone());
        if let Some(grid) = grids.grids.get_mut(&owner) {
            grid.members.insert(place(msg), msg.clone());
        }
    }
    state.message_rows.borrow_mut().insert(msg.id.clone(), row);
    if !msg.mine {
        *state.last_incoming_id.borrow_mut() = Some(msg.id.clone());
    }
    if msg.created_time > 0 {
        state
            .msg_created
            .borrow_mut()
            .insert(msg.id.clone(), msg.created_time);
    }
    redraw(state, &owner);
    true
}

/// Start a grid in `bubble` when `msg` is a photo sent with others.
pub(super) fn start(
    state: &AppState,
    msg: &MessageInfo,
    row: &gtk::Box,
    bubble: &gtk::Box,
) -> bool {
    let Some(key) = key_of(msg) else {
        return false;
    };
    bubble.add_css_class("line-image-grid-bubble");
    {
        let mut grids = state.image_grids.borrow_mut();
        grids.owners.insert(msg.id.clone(), msg.id.clone());
        grids.grids.insert(
            msg.id.clone(),
            Grid {
                key: key.clone(),
                row: row.clone(),
                bubble: bubble.clone(),
                members: BTreeMap::from([(place(msg), msg.clone())]),
            },
        );
        grids.tail = Some(key);
    }
    redraw(state, &msg.id);
    true
}

/// Use a newer copy of a photo shown in a grid. Returns false when the photo
/// is not in a grid.
pub(super) fn replace(state: &AppState, msg: &MessageInfo) -> bool {
    let Some(owner) = owner_of(state, &msg.id) else {
        return false;
    };
    if msg.content_type == "UNSENT" {
        return remove(state, &msg.id);
    }
    state
        .reply_messages
        .borrow_mut()
        .insert(msg.id.clone(), msg.clone());
    // The newer copy decides what the viewer opens.
    state.media_msgs.borrow_mut().remove(&msg.id);
    {
        let mut grids = state.image_grids.borrow_mut();
        let Some(grid) = grids.grids.get_mut(&owner) else {
            return false;
        };
        grid.members.retain(|(_, id), _| *id != msg.id);
        grid.members.insert(place(msg), msg.clone());
    }
    redraw(state, &owner);
    true
}

/// Take an unsent photo out of its grid. Returns false when the photo is not
/// in a grid, or was its last photo: its row then shows the usual notice.
pub(super) fn remove(state: &AppState, id: &str) -> bool {
    let Some(owner) = owner_of(state, id) else {
        return false;
    };
    let left = {
        let mut grids = state.image_grids.borrow_mut();
        grids.owners.remove(id);
        let Some(grid) = grids.grids.get_mut(&owner) else {
            return false;
        };
        grid.members.retain(|(_, member), _| member != id);
        grid.members.len()
    };
    reactions::forget(state, id);
    state.media_slots.borrow_mut().remove(id);
    state.media_msgs.borrow_mut().remove(id);
    if left == 0 {
        let mut grids = state.image_grids.borrow_mut();
        if let Some(grid) = grids.grids.remove(&owner)
            && grids.tail.as_ref() == Some(&grid.key)
        {
            grids.tail = None;
        }
        return false;
    }
    redraw(state, &owner);
    true
}

/// The message whose row shows `id`, when `id` is a photo in a grid.
pub(super) fn owner_of(state: &AppState, id: &str) -> Option<String> {
    state.image_grids.borrow().owners.get(id).cloned()
}

/// `ids` in list order with the other photos of each grid after its owner.
pub(super) fn with_members(state: &AppState, ids: Vec<String>) -> Vec<String> {
    let grids = state.image_grids.borrow();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        match grids.grids.get(&id) {
            Some(grid) => out.extend(grid.members.values().map(|m| m.id.clone())),
            None => out.push(id),
        }
    }
    out
}

/// Forget grids whose rows were dropped; returns the ids of their photos.
pub(super) fn forget_rows(state: &AppState, rows: &[gtk::Widget]) -> Vec<String> {
    let mut grids = state.image_grids.borrow_mut();
    let gone: Vec<String> = grids
        .grids
        .iter()
        .filter(|(_, grid)| {
            rows.iter()
                .any(|row| row == grid.row.upcast_ref::<gtk::Widget>())
        })
        .map(|(owner, _)| owner.clone())
        .collect();
    let mut ids = Vec::new();
    for owner in gone {
        if let Some(grid) = grids.grids.remove(&owner) {
            if grids.tail.as_ref() == Some(&grid.key) {
                grids.tail = None;
            }
            for member in grid.members.values() {
                grids.owners.remove(&member.id);
                ids.push(member.id.clone());
            }
        }
    }
    ids
}

/// Let the next message start fresh, e.g. before older rows are added above.
pub(super) fn end_tail(state: &AppState) {
    state.image_grids.borrow_mut().tail = None;
}

/// The group the next message may join, kept while a row is rebuilt.
pub(super) struct Tail(Option<GroupKey>);

pub(super) fn tail(state: &AppState) -> Tail {
    Tail(state.image_grids.borrow().tail.clone())
}

pub(super) fn restore_tail(state: &AppState, tail: Tail) {
    state.image_grids.borrow_mut().tail = tail.0;
}

pub(super) fn clear(state: &AppState) {
    *state.image_grids.borrow_mut() = ImageGrids::default();
}

/// Give a picture added to a tile the tile's size instead of its own.
pub(super) fn fit_picture(slot: &gtk::Box, picture: &gtk::Picture) {
    if slot.has_css_class("line-image-tile-slot") {
        picture.set_size_request(-1, -1);
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_content_fit(gtk::ContentFit::Cover);
    }
}

fn redraw(state: &AppState, owner: &str) {
    let (bubble, members) = {
        let grids = state.image_grids.borrow();
        let Some(grid) = grids.grids.get(owner) else {
            return;
        };
        (
            grid.bubble.clone(),
            grid.members.values().cloned().collect::<Vec<_>>(),
        )
    };
    while let Some(child) = bubble.first_child() {
        bubble.remove(&child);
    }
    let count = members.len();
    let label = crate::i18n::tf("image_group_count", &[("n", &count.to_string())]);
    bubble.update_property(&[gtk::accessible::Property::Label(&label)]);
    let shown = count.min(MOST_SHOWN);
    let more = count - shown;
    let grid = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(GAP)
        .overflow(gtk::Overflow::Hidden)
        .halign(gtk::Align::Start)
        .css_classes(["line-image-grid"])
        .build();
    let mut members = members.into_iter();
    let lines = line_lengths(shown);
    let last_line = lines.len().saturating_sub(1);
    for (index, length) in lines.into_iter().enumerate() {
        let line = gtk::Box::builder().spacing(GAP).build();
        let (width, height) = tile_size(length);
        for column in 0..length {
            let Some(msg) = members.next() else {
                break;
            };
            let last = index == last_line && column + 1 == length;
            line.append(&tile(
                state,
                &msg,
                width,
                height,
                if last { more } else { 0 },
            ));
        }
        grid.append(&line);
    }
    // Photos past the grid still open from the viewer, so keep them known.
    for msg in members {
        state.media_slots.borrow_mut().remove(&msg.id);
        remember(state, &msg);
    }
    bubble.append(&grid);
    state.message_list.queue_allocate();
}

fn ready_path(state: &AppState, msg: &MessageInfo) -> Option<String> {
    let exists = |path: &String| std::path::Path::new(path).exists();
    let known = state
        .media_msgs
        .borrow()
        .get(&msg.id)
        .and_then(|known| known.image_path.clone());
    msg.image_path
        .clone()
        .filter(exists)
        .or_else(|| known.filter(exists))
        .or_else(|| {
            state
                .media_ready_paths
                .borrow()
                .get(&msg.id)
                .cloned()
                .filter(exists)
        })
}

fn tile(state: &AppState, msg: &MessageInfo, width: i32, height: i32, more: usize) -> gtk::Overlay {
    // The overlay is as large as the sizer; the picture on top never changes that.
    let sizer = gtk::Box::builder()
        .width_request(width)
        .height_request(height)
        .build();
    let tile = gtk::Overlay::builder()
        .child(&sizer)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["line-image-tile"])
        .build();
    let slot = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["line-image-tile-slot"])
        .build();
    match ready_path(state, msg) {
        Some(path) => {
            let picture = make_media_picture_placeholder(false);
            fit_picture(&slot, &picture);
            let animate = state.config.borrow().animations;
            attach_texture_async_anim(picture.clone(), path, 2 * width.max(height), animate);
            wire_media_open_click(state, &picture, msg, "image");
            picture.set_tooltip_text(Some(&crate::i18n::t("media_open_image")));
            slot.append(&picture);
        }
        None => {
            let placeholder = gtk::Label::builder()
                .label(crate::i18n::t("loading_image"))
                .wrap(true)
                .justify(gtk::Justification::Center)
                .vexpand(true)
                .css_classes(["dim-label", "caption", "line-media-placeholder"])
                .build();
            slot.append(&placeholder);
        }
    }
    tile.add_overlay(&slot);
    replies::wire_context(&slot, msg);
    let reactions = reactions::strip(state, msg, &slot);
    reactions.set_halign(gtk::Align::Start);
    reactions.set_valign(gtk::Align::End);
    reactions.add_css_class("line-image-tile-reactions");
    tile.add_overlay(&reactions);
    if more > 0 {
        let label = gtk::Label::builder()
            .label(format!("+{more}"))
            .can_target(false)
            .css_classes(["line-image-tile-more"])
            .build();
        tile.add_overlay(&label);
    }
    state.media_slots.borrow_mut().insert(msg.id.clone(), slot);
    remember(state, msg);
    tile
}

/// Keep what the viewer knows of a photo, including paths that arrived after
/// the photo was added to the grid.
fn remember(state: &AppState, msg: &MessageInfo) {
    state
        .media_msgs
        .borrow_mut()
        .entry(msg.id.clone())
        .or_insert_with(|| msg.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(id: &str, from: &str, group: Option<(&str, u32, u32)>) -> MessageInfo {
        let mut msg: MessageInfo = serde_json::from_value(serde_json::json!({
            "id": id, "from": from, "contentType": "IMAGE"
        }))
        .unwrap();
        msg.image_group = group.map(|(id, seq, total)| ImageGroup {
            id: id.into(),
            seq,
            total,
        });
        msg
    }

    #[test]
    fn grids_use_lines_of_two_and_three() {
        assert_eq!(line_lengths(0), Vec::<usize>::new());
        assert_eq!(line_lengths(1), vec![1]);
        assert_eq!(line_lengths(2), vec![2]);
        assert_eq!(line_lengths(3), vec![3]);
        assert_eq!(line_lengths(4), vec![2, 2]);
        assert_eq!(line_lengths(5), vec![2, 3]);
        assert_eq!(line_lengths(6), vec![3, 3]);
        assert_eq!(line_lengths(7), vec![2, 2, 3]);
        assert_eq!(line_lengths(8), vec![2, 3, 3]);
        assert_eq!(line_lengths(9), vec![3, 3, 3]);
        for count in 1..=40 {
            assert_eq!(line_lengths(count).iter().sum::<usize>(), count);
        }
    }

    #[test]
    fn every_line_is_as_wide_as_the_grid() {
        for length in 1..=3 {
            let (width, _) = tile_size(length);
            let used = width * length as i32 + GAP * (length as i32 - 1);
            assert!(GRID_WIDTH - used < length as i32, "{length}: {used}");
        }
    }

    #[test]
    fn only_plain_received_photos_of_a_real_group_join_a_grid() {
        let grouped = photo("10", "u1", Some(("g", 1, 3)));
        assert!(key_of(&grouped).is_some());
        assert!(key_of(&photo("11", "u1", None)).is_none());
        assert!(key_of(&photo("12", "u1", Some(("g", 1, 1)))).is_none());
        let mut video = grouped.clone();
        video.content_type = "VIDEO".into();
        assert!(key_of(&video).is_none());
        let mut pending = grouped.clone();
        pending.id = "pending-1".into();
        assert!(key_of(&pending).is_none());
        let mut failed = grouped.clone();
        failed.decryption_failed = true;
        assert!(key_of(&failed).is_none());
        let mut kept = grouped.clone();
        kept.unsent_retained = true;
        assert!(key_of(&kept).is_none());
    }

    #[test]
    fn the_same_group_tag_from_another_sender_is_another_group() {
        let a = key_of(&photo("1", "u1", Some(("g", 1, 2)))).unwrap();
        let b = key_of(&photo("2", "u2", Some(("g", 2, 2)))).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn photos_sort_by_their_place_in_the_group() {
        let mut members = BTreeMap::new();
        for (id, seq) in [("30", 3), ("10", 1), ("20", 2)] {
            let msg = photo(id, "u1", Some(("g", seq, 3)));
            members.insert(place(&msg), msg);
        }
        let ids: Vec<_> = members.values().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["10", "20", "30"]);
    }
}
