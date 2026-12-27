use super::*;
use crate::i18n::{t, tf};
use std::cell::Cell;

#[derive(Clone)]
struct FileChoice {
    path: String,
    digest: String,
    check: glib::WeakRef<gtk::CheckButton>,
}

enum Destination {
    New(String),
    Existing(String),
}

struct Review {
    pack_ids: RefCell<Vec<String>>,
    files: RefCell<Vec<FileChoice>>,
    pending: Cell<Option<u64>>,
    pack: glib::WeakRef<gtk::DropDown>,
    name_group: glib::WeakRef<gtk::Box>,
    name: glib::WeakRef<gtk::Entry>,
    name_error: glib::WeakRef<gtk::Label>,
    rows: glib::WeakRef<gtk::Box>,
    import: glib::WeakRef<gtk::Button>,
    close: glib::WeakRef<gtk::Button>,
}

impl Review {
    fn destination(&self) -> Option<Destination> {
        let position = self.pack.upgrade()?.selected();
        if position == 0 {
            let name = self.name.upgrade()?.text();
            let trimmed = name.trim();
            if (1..=100).contains(&trimmed.chars().count()) {
                return Some(Destination::New(trimmed.into()));
            }
            return None;
        }
        self.pack_ids
            .borrow()
            .get((position - 1) as usize)
            .cloned()
            .map(Destination::Existing)
    }

    fn refresh(&self) {
        let (
            Some(pack),
            Some(name_group),
            Some(name),
            Some(error),
            Some(rows),
            Some(import),
            Some(close),
        ) = (
            self.pack.upgrade(),
            self.name_group.upgrade(),
            self.name.upgrade(),
            self.name_error.upgrade(),
            self.rows.upgrade(),
            self.import.upgrade(),
            self.close.upgrade(),
        )
        else {
            return;
        };
        let has_files = self
            .files
            .borrow()
            .iter()
            .any(|file| file.check.upgrade().is_some_and(|check| check.is_active()));
        let destination_valid = self.destination().is_some();
        let busy = self.pending.get().is_some();
        let new_pack = pack.selected() == 0;
        let name_invalid = new_pack && has_files && !destination_valid;
        name_group.set_visible(new_pack);
        error.set_visible(name_invalid);
        name.update_state(&[gtk::accessible::State::Invalid(if name_invalid {
            gtk::AccessibleInvalidState::True
        } else {
            gtk::AccessibleInvalidState::False
        })]);
        pack.set_sensitive(!busy);
        name_group.set_sensitive(!busy);
        rows.set_sensitive(!busy);
        import.set_sensitive(!busy && has_files && destination_valid);
        close.set_label(&t(if busy {
            "unsend_cancel"
        } else {
            "sticker_library_done"
        }));
    }

    fn select_created_pack(&self, result: &Value, new_name: &str) {
        // The import inserts a new pack at the head of the returned library.
        // Keep retries in that pack, including after a partial import.
        let Some(created) = result["packs"].as_array().and_then(|packs| packs.first()) else {
            return;
        };
        let Some(id) = created["id"].as_str() else {
            return;
        };
        if created["source"] != "local_png"
            || created["name"] != new_name
            || self.pack_ids.borrow().iter().any(|known| known == id)
        {
            return;
        }
        if let Some(pack) = self.pack.upgrade()
            && let Some(names) = pack.model().and_downcast::<gtk::StringList>()
        {
            let position = names.n_items();
            self.pack_ids.borrow_mut().push(id.to_owned());
            names.append(new_name);
            pack.set_selected(position);
        }
    }

    fn finished(
        &self,
        status: &gtk::Label,
        result: &Value,
        selected: &[FileChoice],
        new_name: Option<&str>,
    ) {
        if self.pending.take().is_none() {
            return;
        }
        if let Some(name) = new_name {
            self.select_created_pack(result, name);
        }
        let cancelled = result["cancelled"].as_bool().unwrap_or(false);
        let mut details = if cancelled {
            t("sticker_import_cancelled")
        } else {
            tf(
                "sticker_library_imported",
                &[("count", &result["added"].as_u64().unwrap_or(0).to_string())],
            )
        };
        let errors = result["errors"].as_array();
        for (index, file) in selected.iter().enumerate() {
            let error = errors
                .into_iter()
                .flatten()
                .find(|error| error["index"].as_u64() == Some(index as u64));
            if let Some(error) = error {
                let file_name = std::path::Path::new(&file.path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let message = t(error["error"].as_str().unwrap_or("sticker_png_unreadable"));
                details.push_str(&format!("\n{file_name}: {message}"));
            } else if !cancelled && let Some(check) = file.check.upgrade() {
                check.set_active(false);
                check.set_sensitive(false);
            }
        }
        status.set_text(&details);
        self.refresh();
    }
}

pub(super) fn review(
    state: &AppState,
    paths: Vec<String>,
    packs: Rc<Vec<StickerPack>>,
    target: Option<String>,
    from_gif: bool,
) {
    let (title, hint) = if from_gif {
        ("sticker_library_save_to_set", "sticker_library_gif_copy")
    } else {
        ("sticker_library_png", "sticker_library_copies")
    };
    let (dialog, content) = dialog(state, &t(title));
    content.append(&label(&t(hint)));
    let local: Vec<_> = packs
        .iter()
        .filter(|pack| pack.source == "local_png")
        .collect();
    let new_pack = t("sticker_library_new_pack");
    let names: Vec<_> = std::iter::once(new_pack.as_str())
        .chain(local.iter().map(|pack| pack.name.as_str()))
        .collect();
    let pack = gtk::DropDown::from_strings(&names);
    let pack_label = label(&t("sticker_library_pack"));
    pack.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
        pack_label.upcast_ref()
    ])]);
    if let Some(id) = target
        && let Some(index) = local.iter().position(|pack| pack.id == id)
    {
        pack.set_selected(index as u32 + 1);
    }
    content.append(&pack_label);
    content.append(&pack);
    let name_group = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let name_label = label(&t("sticker_library_pack_name"));
    let name = gtk::Entry::new();
    let name_error = label(&t("sticker_pack_name_invalid"));
    name_error.add_css_class("error");
    name.update_relation(&[
        gtk::accessible::Relation::LabelledBy(&[name_label.upcast_ref()]),
        gtk::accessible::Relation::ErrorMessage(&[name_error.upcast_ref()]),
    ]);
    name_group.append(&name_label);
    name_group.append(&name);
    name_group.append(&name_error);
    content.append(&name_group);
    let status = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .accessible_role(gtk::AccessibleRole::Status)
        .build();
    content.append(&status);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&rows);
    let import = gtk::Button::with_label(&t("sticker_library_import"));
    import.add_css_class("suggested-action");
    content.append(&import);
    let close = gtk::Button::with_label(&t("sticker_library_done"));
    content.append(&close);

    let review = Rc::new(Review {
        pack_ids: RefCell::new(local.iter().map(|pack| pack.id.clone()).collect()),
        files: RefCell::default(),
        pending: Cell::default(),
        pack: pack.downgrade(),
        name_group: name_group.downgrade(),
        name: name.downgrade(),
        name_error: name_error.downgrade(),
        rows: rows.downgrade(),
        import: import.downgrade(),
        close: close.downgrade(),
    });
    review.refresh();
    let update = review.clone();
    pack.connect_selected_notify(move |_| update.refresh());
    let update = review.clone();
    name.connect_changed(move |_| update.refresh());

    let inspected = review.clone();
    let originals = paths.clone();
    request(
        state,
        "inspect_sticker_pngs",
        json!({ "paths": paths }),
        &status,
        move |state, result| show_files(state, &inspected, &originals, result),
    );

    let s = state.clone();
    let scope = composer_drafts::scope(state);
    let pending = review.clone();
    let status = status.downgrade();
    import.connect_clicked(move |_| {
        if composer_drafts::scope(&s) == scope
            && let Some(status) = status.upgrade()
        {
            import_selected(&s, &pending, &status);
        }
    });
    let s = state.clone();
    let scope = composer_drafts::scope(state);
    let weak = dialog.downgrade();
    close.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
        if composer_drafts::scope(&s) == scope {
            open(&s);
        }
    });
    let s = state.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = review.pending.take() {
            let _ = s
                .sidecar
                .request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
    });
    dialog.present(Some(&state.window));
}

fn show_files(state: &AppState, review: &Rc<Review>, originals: &[String], result: &Value) {
    let Some(rows) = review.rows.upgrade() else {
        return;
    };
    let animate = state.config.borrow().animations;
    for file in result["files"].as_array().into_iter().flatten() {
        let Some(path) = file["index"]
            .as_u64()
            .and_then(|index| originals.get(index as usize))
        else {
            continue;
        };
        let valid = file["valid"].as_bool().unwrap_or(false);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let file_name = std::path::Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let check = gtk::CheckButton::with_label(&file_name);
        check.set_active(valid);
        check.set_sensitive(valid);
        if valid {
            let picture = gtk::Picture::new();
            picture.set_size_request(64, 64);
            row.append(&picture);
            attach_texture_async_anim(
                picture,
                file["previewPath"].as_str().unwrap_or(path).to_owned(),
                80,
                animate,
            );
        }
        row.append(&check);
        rows.append(&row);
        if let Some(error) = file["error"].as_str() {
            rows.append(&label(&t(error)));
        }
        review.files.borrow_mut().push(FileChoice {
            path: path.clone(),
            digest: file["digest"].as_str().unwrap_or_default().to_owned(),
            check: check.downgrade(),
        });
        let update = review.clone();
        check.connect_toggled(move |_| update.refresh());
    }
    review.refresh();
}

fn import_selected(state: &AppState, review: &Rc<Review>, status: &gtk::Label) {
    if review.pending.get().is_some() {
        return;
    }
    let Some(destination) = review.destination() else {
        return;
    };
    let selected: Vec<_> = review
        .files
        .borrow()
        .iter()
        .filter(|file| file.check.upgrade().is_some_and(|check| check.is_active()))
        .cloned()
        .collect();
    if selected.is_empty() {
        return;
    }
    let (name, target) = match destination {
        Destination::New(name) => (Some(name), None),
        Destination::Existing(id) => (None, Some(id)),
    };
    let params = json!({
        "paths": selected.iter().map(|file| &file.path).collect::<Vec<_>>(),
        "digests": selected.iter().map(|file| &file.digest).collect::<Vec<_>>(),
        "name": name.as_deref().unwrap_or_default(),
        "packId": target,
    });
    let completed = review.clone();
    let failed = review.clone();
    let weak_status = status.downgrade();
    let id = request_with_failure(
        state,
        "import_sticker_pngs",
        params,
        status,
        move |_, result| {
            if let Some(status) = weak_status.upgrade() {
                completed.finished(&status, result, &selected, name.as_deref());
            }
        },
        Some(Box::new(move || {
            if failed.pending.take().is_some() {
                failed.refresh();
            }
        })),
    );
    review.pending.set(id);
    review.refresh();
}
