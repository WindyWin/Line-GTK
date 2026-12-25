//! Files handed over by a file manager ("Open with LINE GTK").
//!
//! They wait here until the user picks a chat, then join that chat's
//! attachment drafts. Nothing is sent until the user presses Send.

use super::*;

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
    let s = state.clone();
    let shown = chat_picker::open(
        state,
        &crate::i18n::t("open_files_title"),
        &file_names(paths),
        move |mid, dialog, notice| choose(&s, mid, dialog, notice),
    );
    {
        // Closing without a choice drops the files; nothing was attached.
        let pending = state.open_files.clone();
        shown.dialog.connect_closed(move |_| {
            let mut pending = pending.borrow_mut();
            pending.paths.clear();
            pending.picker = None;
        });
    }
    state.open_files.borrow_mut().picker = Some(Picker {
        dialog: shown.dialog.downgrade(),
        title: shown.title.downgrade(),
    });
}

/// Open the chosen chat and put the waiting files in its attachment drafts.
fn choose(state: &AppState, mid: &str, dialog: &libadwaita::Dialog, notice: &gtk::Label) {
    let Some(name) = chat_picker::open_chat(state, mid, notice) else {
        return;
    };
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
