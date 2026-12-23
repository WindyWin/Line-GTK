//! Files handed over by a file manager ("Open with LINE GTK").
//!
//! They wait here until the user picks a chat, then join that chat's
//! attachment drafts. Nothing is sent until the user presses Send.

use super::*;

/// Show at most this many chats; searching narrows the rest.
const PICKER_LIMIT: usize = 200;

#[derive(Default)]
pub(super) struct Pending {
    paths: Vec<PathBuf>,
    picker: Option<Picker>,
}

#[derive(Clone)]
struct Picker {
    dialog: glib::WeakRef<libadwaita::Dialog>,
    title: glib::WeakRef<libadwaita::WindowTitle>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Accepted {
    added: usize,
    skipped: usize,
}

/// Keep regular files only, once each, in the order they arrived.
fn accept(queue: &mut Vec<PathBuf>, incoming: impl IntoIterator<Item = PathBuf>) -> Accepted {
    let mut result = Accepted::default();
    for path in incoming {
        if !path.is_file() {
            result.skipped += 1;
        } else if !queue.contains(&path) {
            queue.push(path);
            result.added += 1;
        }
    }
    result
}

fn file_names(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.file_name().unwrap_or_default().to_string_lossy())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Handles GApplication's `open` signal, for a fresh start and for a
/// launch forwarded to the running instance alike.
pub(super) fn receive(state: &AppState, files: &[gio::File]) {
    // Remote locations without a local path cannot be uploaded.
    let paths: Vec<PathBuf> = files.iter().filter_map(|file| file.path()).collect();
    let without_path = files.len() - paths.len();
    let accepted = accept(&mut state.open_files.borrow_mut().paths, paths);
    tracing::info!(
        added = accepted.added,
        skipped = accepted.skipped + without_path,
        "files opened from outside"
    );
    state.window.set_visible(true);
    state.window.present();
    if accepted.skipped + without_path > 0 {
        toast(state, &crate::i18n::t("open_files_skipped"));
    }
    let offered = offer(state);
    if accepted.added > 0 && !offered {
        toast(state, &crate::i18n::t("open_files_waiting"));
    }
}

/// Ask where the waiting files go. Returns false while there is nothing to
/// choose from yet (signed out or the chat list still loading); the chat
/// list calls this again once it fills.
pub(super) fn offer(state: &AppState) -> bool {
    let (paths, picker) = {
        let pending = state.open_files.borrow();
        (pending.paths.clone(), pending.picker.clone())
    };
    if paths.is_empty() {
        return false;
    }
    if let Some(picker) = picker
        && picker.dialog.upgrade().is_some()
    {
        if let Some(title) = picker.title.upgrade() {
            title.set_subtitle(&file_names(&paths));
        }
        return true;
    }
    if state.stack.visible_child_name().as_deref() != Some("shell")
        || state.chats.borrow().is_empty()
    {
        return false;
    }
    open_picker(state, &paths);
    true
}

fn open_picker(state: &AppState, paths: &[PathBuf]) {
    let title =
        libadwaita::WindowTitle::new(&crate::i18n::t("open_files_title"), &file_names(paths));
    let header = libadwaita::HeaderBar::new();
    header.set_title_widget(Some(&title));

    let entry = gtk::SearchEntry::builder()
        .placeholder_text(crate::i18n::t("search_chats"))
        .hexpand(true)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "search_chats",
    ))]);

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["navigation-sidebar"])
        .build();
    let empty = gtk::Label::builder()
        .label(crate::i18n::t("chat_filter_empty"))
        .wrap(true)
        .vexpand(true)
        .css_classes(["dim-label"])
        .build();
    // Shown inside the picker, since a toast would sit behind the dialog.
    let notice = gtk::Label::builder()
        .wrap(true)
        .visible(false)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .css_classes(["caption", "warning"])
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build(),
        Some("list"),
    );
    stack.add_named(&empty, Some("empty"));

    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&entry);
    toolbar.add_top_bar(&notice);
    toolbar.set_content(Some(&stack));

    let dialog = libadwaita::Dialog::builder()
        .title(crate::i18n::t("open_files_title"))
        .content_width(420)
        .content_height(560)
        .child(&toolbar)
        .build();
    entry.set_key_capture_widget(Some(&dialog));

    let mids: Rc<RefCell<Vec<String>>> = Rc::default();
    let fill = {
        let s = state.clone();
        let list = list.clone();
        let stack = stack.clone();
        let mids = mids.clone();
        move |query: &str| {
            let query = query.trim().to_lowercase();
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let chats: Vec<ChatInfo> = s
                .chats
                .borrow()
                .iter()
                .filter(|chat| {
                    !hidden_chats::is_hidden(&s, &chat.mid)
                        && chat_filter::matches_search(chat, &query)
                })
                .take(PICKER_LIMIT)
                .cloned()
                .collect();
            for chat in &chats {
                list.append(&chat_row(&s, chat));
            }
            *mids.borrow_mut() = chats.into_iter().map(|chat| chat.mid).collect();
            stack.set_visible_child_name(if mids.borrow().is_empty() {
                "empty"
            } else {
                "list"
            });
        }
    };
    fill("");
    let fill = Rc::new(fill);
    {
        let fill = fill.clone();
        entry.connect_search_changed(move |entry| fill(&entry.text()));
    }
    {
        let s = state.clone();
        let mids = mids.clone();
        let notice = notice.clone();
        let weak = dialog.downgrade();
        list.connect_row_activated(move |_, row| {
            let mid = mids.borrow().get(row.index() as usize).cloned();
            if let (Some(mid), Some(dialog)) = (mid, weak.upgrade()) {
                choose(&s, &mid, &dialog, &notice);
            }
        });
    }
    {
        let s = state.clone();
        let mids = mids.clone();
        let notice = notice.clone();
        let weak = dialog.downgrade();
        entry.connect_activate(move |_| {
            let mid = mids.borrow().first().cloned();
            if let (Some(mid), Some(dialog)) = (mid, weak.upgrade()) {
                choose(&s, &mid, &dialog, &notice);
            }
        });
    }
    {
        // Closing without a choice drops the files; nothing was attached.
        let pending = state.open_files.clone();
        dialog.connect_closed(move |_| {
            let mut pending = pending.borrow_mut();
            pending.paths.clear();
            pending.picker = None;
        });
    }

    state.open_files.borrow_mut().picker = Some(Picker {
        dialog: dialog.downgrade(),
        title: title.downgrade(),
    });
    dialog.present(Some(&state.window));
    entry.grab_focus();
}

fn chat_row(state: &AppState, chat: &ChatInfo) -> gtk::ListBoxRow {
    let avatar = libadwaita::Avatar::new(32, Some(chat.name.trim()), true);
    if let Some(picture) = state.chat_avatars.borrow().get(&chat.mid) {
        avatar.set_custom_image(picture.paintable().as_ref());
    }
    let name = gtk::Label::builder()
        .label(chat.name.as_str())
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    content.append(&avatar);
    content.append(&name);
    let row = gtk::ListBoxRow::builder().child(&content).build();
    row.update_property(&[gtk::accessible::Property::Label(&chat.name)]);
    row
}

/// Open the chosen chat and put the waiting files in its attachment drafts.
fn choose(state: &AppState, mid: &str, dialog: &libadwaita::Dialog, notice: &gtk::Label) {
    // Mirrors the check in `open_chat`, whose own toast would be hidden here.
    if !*state.session_ready.borrow() && !cache_boot::active(state) {
        notice.set_text(&crate::i18n::t("still_restoring"));
        notice.set_visible(true);
        return;
    }
    let Some(index) = state.chats.borrow().iter().position(|chat| chat.mid == mid) else {
        return;
    };
    let name = state.chats.borrow()[index].name.clone();
    // Go through the sidebar row so opening behaves exactly like a click.
    if let Some(row) = state.chat_list.row_at_index(index as i32) {
        state.chat_list.emit_by_name::<()>("row-activated", &[&row]);
        if row.is_visible() {
            state.chat_list.select_row(Some(&row));
        }
    }
    // If opening was refused anyway, keep the picker so the user can retry.
    if state.current_chat.borrow().as_deref() != Some(mid) {
        return;
    }
    let paths = std::mem::take(&mut state.open_files.borrow_mut().paths);
    let scope = composer_drafts::scope(state);
    for path in paths {
        composer_drafts::stage(state, &scope, path);
    }
    dialog.close();
    toast(
        state,
        &crate::i18n::tf("open_files_staged", &[("chat", &name)]),
    );
    if state.composer.is_mapped() {
        state.composer.grab_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_regular_files_wait_for_a_chat() {
        let root = std::env::temp_dir().join(format!("line-gtk-open-files-{}", std::process::id()));
        let folder = root.join("folder");
        std::fs::create_dir_all(&folder).unwrap();
        let photo = root.join("photo.jpg");
        let notes = root.join("notes.txt");
        std::fs::write(&photo, b"jpg").unwrap();
        std::fs::write(&notes, b"txt").unwrap();

        let mut queue = Vec::new();
        let first = accept(
            &mut queue,
            [photo.clone(), folder.clone(), root.join("missing.png")],
        );
        assert_eq!(
            first,
            Accepted {
                added: 1,
                skipped: 2
            }
        );
        // A second "Open with" adds to the same queue without repeating a file.
        let second = accept(&mut queue, [notes.clone(), photo.clone()]);
        assert_eq!(
            second,
            Accepted {
                added: 1,
                skipped: 0
            }
        );
        assert_eq!(queue, vec![photo, notes]);
        assert_eq!(file_names(&queue), "photo.jpg, notes.txt");

        std::fs::remove_dir_all(root).unwrap();
    }

    fn find<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Option<T> {
        if let Some(found) = widget.downcast_ref::<T>() {
            return Some(found.clone());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(found) = find::<T>(&widget) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }

    #[test]
    #[ignore = "requires a desktop display and isolated XDG directories"]
    fn fixture_opened_files_wait_in_the_chosen_chat() {
        use history::integration_tests::{fixture_state, settle};

        let (state, root) = fixture_state("open-files");
        state.current_chat.replace(None);
        state.session_ready.replace(true);
        state.stack.set_visible_child_name("shell");
        state.window.present();
        let notes = root.join("notes.txt");
        std::fs::write(&notes, "opened from the file manager").unwrap();

        // Before the chat list loads there is nothing to choose from.
        receive(
            &state,
            &[
                gio::File::for_path(&notes),
                gio::File::for_path(root.join("missing.png")),
            ],
        );
        settle();
        assert!(state.window.visible_dialog().is_none());
        assert_eq!(state.open_files.borrow().paths, vec![notes.clone()]);

        let chats = [("c-first", "First"), ("c-second", "Second")].map(|(mid, name)| {
            serde_json::from_value::<ChatInfo>(serde_json::json!({
                "mid": mid, "name": name, "preview": "Hello", "kind": "group"
            }))
            .unwrap()
        });
        apply_chats(&state, chats.to_vec(), false);
        settle();
        let dialog = state.window.visible_dialog().unwrap();
        assert_eq!(dialog.title(), crate::i18n::t("open_files_title"));
        assert!(state.current_chat.borrow().is_none());

        let entry = find::<gtk::SearchEntry>(dialog.upcast_ref()).unwrap();
        entry.set_text("second");
        settle();
        entry.emit_by_name::<()>("activate", &[]);
        settle();
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-second"));
        // The file waits as a draft attachment; nothing was sent.
        assert!(state.attachment_preview.is_visible());
        assert!(state.window.visible_dialog().is_none());
        assert!(state.open_files.borrow().paths.is_empty());

        // Closing the picker without a choice drops the files.
        receive(&state, &[gio::File::for_path(&notes)]);
        settle();
        state.window.visible_dialog().unwrap().close();
        settle();
        assert!(state.open_files.borrow().paths.is_empty());
        assert_eq!(state.current_chat.borrow().as_deref(), Some("c-second"));

        let _ = state.sidecar.request("fixture_exit", None);
        state.window.destroy();
        let _ = std::fs::remove_dir_all(root);
    }
}
