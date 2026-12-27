use super::*;

pub(super) fn open_sticker_picker(state: &AppState) {
    sticker_library::open(state);
}

pub(super) fn send_sticker_now(
    state: &AppState,
    sticker_id: &str,
    package_id: &str,
    version: Option<&str>,
    image_path: Option<&str>,
) {
    let Some(chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };
    match state
        .sidecar
        .send_sticker(&chat_mid, sticker_id, package_id, version)
    {
        Ok(id) => {
            begin_optimistic_send(
                state,
                id,
                &chat_mid,
                MessageInfo {
                    unsent_retained: false,
                    unsent_owner: None,
                    chat_event: None,
                    emojis: Vec::new(),
                    mentions: Vec::new(),
                    reactions: Vec::new(),
                    id: String::new(),
                    text: "[Sticker]".into(),
                    from: String::new(),
                    to: chat_mid.clone(),
                    mine: true,
                    created_time: now_ms(),
                    content_type: "STICKER".into(),
                    image_path: image_path.map(|p| p.to_string()),
                    audio_path: None,
                    file_name: None,
                    file_path: None,
                    duration_ms: None,
                    flex: None,
                    sticker_id: None,
                    sticker_package_id: None,
                    image_group: None,
                    location: None,
                    call_history: None,
                    decryption_failed: false,
                    reply_to: None,
                },
            );
            dismiss_new_marker(state);
            pin_messages_to_latest(state);
        }
        Err(e) => toast(
            state,
            &crate::i18n::tf("sticker_send_failed", &[("error", &e.to_string())]),
        ),
    }
}

pub(super) fn pick_and_send_media(state: &AppState) {
    let Some(_chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }

    let filter_all = gtk::FileFilter::new();
    filter_all.set_name(Some("Media & files"));
    filter_all.add_mime_type("image/*");
    filter_all.add_mime_type("video/*");
    filter_all.add_mime_type("audio/*");
    filter_all.add_pattern("*");

    let filter_img = gtk::FileFilter::new();
    filter_img.set_name(Some("Images"));
    filter_img.add_mime_type("image/*");

    let filter_vid = gtk::FileFilter::new();
    filter_vid.set_name(Some("Videos"));
    filter_vid.add_mime_type("video/*");

    let filter_aud = gtk::FileFilter::new();
    filter_aud.set_name(Some("Audio"));
    filter_aud.add_mime_type("audio/*");

    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter_all);
    filters.append(&filter_img);
    filters.append(&filter_vid);
    filters.append(&filter_aud);

    let dialog = gtk::FileDialog::builder()
        .title(crate::i18n::t("attach_file"))
        .modal(true)
        .filters(&filters)
        .default_filter(&filter_all)
        .build();

    let s = state.clone();
    dialog.open_multiple(
        Some(&state.window),
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(files) = result else {
                return;
            };
            let paths: Vec<PathBuf> = (0..files.n_items())
                .filter_map(|index| files.item(index).and_downcast::<gio::File>())
                .filter_map(|file| file.path())
                .collect();
            if paths.len() < files.n_items() as usize {
                toast(
                    &s,
                    &crate::i18n::tf("media_send_failed", &[("error", "no path")]),
                );
            }
            // In the order the person picked them, as they will arrive.
            for path in paths {
                send_local_media_path(&s, path);
            }
        },
    );
}

/// Right click, long press or the Menu key on the attach button offers a
/// folder as well as files.
pub(super) fn wire_attach_menu(state: &AppState) {
    let button = state.attach_btn.clone();
    let popup = Rc::new(move |button: &gtk::Button| {
        let menu = gio::Menu::new();
        menu.append(
            Some(&crate::i18n::t("attach_files_menu")),
            Some("win.attach-file"),
        );
        menu.append(
            Some(&crate::i18n::t("attach_folder_menu")),
            Some("win.attach-folder"),
        );
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(button);
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    });

    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    let open = popup.clone();
    let weak = button.downgrade();
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(button) = weak.upgrade()
            && button.is_sensitive()
        {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open(&button);
        }
    });
    button.add_controller(click);

    let press = gtk::GestureLongPress::new();
    press.set_touch_only(true);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    let open = popup.clone();
    let weak = button.downgrade();
    press.connect_pressed(move |gesture, _, _| {
        if let Some(button) = weak.upgrade()
            && button.is_sensitive()
        {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open(&button);
        }
    });
    button.add_controller(press);

    let keys = gtk::EventControllerKey::new();
    let weak = button.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let menu_key = key == gdk::Key::Menu
            || (key == gdk::Key::F10 && modifiers.contains(gdk::ModifierType::SHIFT_MASK));
        match weak.upgrade() {
            Some(button) if menu_key && button.is_sensitive() => {
                popup(&button);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    button.add_controller(keys);
}

pub(super) fn pick_and_attach_folder(state: &AppState) {
    let Some(_chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    let dialog = gtk::FileDialog::builder()
        .title(crate::i18n::t("attach_folder"))
        .modal(true)
        .build();
    let s = state.clone();
    dialog.select_folder(
        Some(&state.window),
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(folder) = result else {
                return;
            };
            let Some(root) = folder.path() else {
                toast(
                    &s,
                    &crate::i18n::tf("media_send_failed", &[("error", "no path")]),
                );
                return;
            };
            attach_folder(&s, root);
        },
    );
}

/// Where packed folders wait until they are sent: one subfolder per pick, so
/// the archive keeps the folder's own name.
fn folder_archive_dir(state: &AppState) -> PathBuf {
    state.data_dir.join("cache/media/folders")
}

/// Packs the folder into a zip, or lists its files, away from the main
/// thread, then hands the result to the chat the folder was chosen for.
pub(super) fn attach_folder(state: &AppState, root: PathBuf) {
    let scope = composer_drafts::scope(state);
    let pack = state.config.borrow().zip_attached_folders;
    let parent = folder_archive_dir(state);
    let pick = format!("{}-{}", now_ms(), std::process::id());
    if pack {
        state.status.set_text(&crate::i18n::t("folder_zipping"));
    }
    let s = state.clone();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            use crate::folder_archive as archive;
            if pack {
                archive::prune(&parent, std::time::Duration::from_secs(7 * 24 * 60 * 60));
                archive::pack(&root, &parent.join(pick))
                    .map(|packed| (vec![packed.archive], packed.skipped))
            } else {
                archive::separate_files(&root).map(|found| {
                    let paths = found.files.into_iter().map(|file| file.path).collect();
                    (paths, found.skipped)
                })
            }
        })
        .await;
        if pack && s.status.text() == crate::i18n::t("folder_zipping") {
            s.status.set_text("");
        }
        match result {
            Ok(Ok((paths, skipped))) => {
                deliver_folder_paths(&s, &scope, paths);
                if skipped > 0 {
                    toast(
                        &s,
                        &crate::i18n::tf("folder_skipped", &[("count", &skipped.to_string())]),
                    );
                }
            }
            Ok(Err(error)) => toast(&s, &folder_error_text(&error)),
            Err(_) => toast(
                &s,
                &crate::i18n::tf("folder_read_failed", &[("error", "stopped")]),
            ),
        }
    });
}

/// Sends at once only when the person chose not to review attachments and
/// still has the same chat open. Otherwise the files wait in the draft of the
/// chat the folder was chosen for, as late clipboard reads do.
fn deliver_folder_paths(state: &AppState, scope: &composer_drafts::Scope, paths: Vec<PathBuf>) {
    let send_now = !state.config.borrow().queue_selected_attachments
        && composer_drafts::scope(state) == *scope;
    for path in paths {
        if send_now {
            try_send_local_media_path(state, path);
        } else {
            composer_drafts::stage(state, scope, path);
        }
    }
}

fn folder_error_text(error: &crate::folder_archive::FolderError) -> String {
    use crate::folder_archive::FolderError;
    match error {
        FolderError::Empty => crate::i18n::t("folder_empty"),
        FolderError::TooManyFiles { limit } => {
            crate::i18n::tf("folder_too_many", &[("limit", &limit.to_string())])
        }
        FolderError::TooLarge { limit } => {
            crate::i18n::tf("folder_too_large", &[("size", &glib::format_size(*limit))])
        }
        FolderError::Io(error) => {
            crate::i18n::tf("folder_read_failed", &[("error", &error.to_string())])
        }
    }
}

/// Ctrl+V attachment: files (URI list / FileList) or a clipboard image.
/// Returns true when paste was handled so text paste is suppressed.
pub(super) fn try_paste_clipboard_attachment(state: &AppState) -> bool {
    if state.current_chat.borrow().is_none() {
        return false;
    }
    if !*state.session_ready.borrow() {
        return false;
    }

    let scope = composer_drafts::scope(state);
    let clipboard = state.composer.clipboard();
    let formats = clipboard.formats();
    let has_files = formats.contains_type(gdk::FileList::static_type())
        || formats.contain_mime_type("text/uri-list");
    let has_image = formats.contains_type(gdk::Texture::static_type())
        || formats.contain_mime_type("image/png")
        || formats.contain_mime_type("image/jpeg")
        || formats.contain_mime_type("image/bmp")
        || formats.contain_mime_type("image/tiff");

    if has_files {
        let s = state.clone();
        clipboard.read_value_async(
            gdk::FileList::static_type(),
            glib::Priority::DEFAULT,
            None::<&gio::Cancellable>,
            move |res| match res {
                Ok(value) => {
                    if let Ok(list) = value.get::<gdk::FileList>() {
                        let mut any = false;
                        for file in list.files() {
                            if let Some(path) = file.path()
                                && path.is_file()
                            {
                                composer_drafts::stage(&s, &scope, path);
                                any = true;
                            }
                        }
                        if !any {
                            paste_clipboard_uri_list(&s, &scope);
                        }
                    } else {
                        paste_clipboard_uri_list(&s, &scope);
                    }
                }
                Err(_) => paste_clipboard_uri_list(&s, &scope),
            },
        );
        return true;
    }

    if has_image {
        let s = state.clone();
        clipboard.read_texture_async(None::<&gio::Cancellable>, move |res| match res {
            Ok(Some(tex)) => match save_clipboard_texture_png(&s, &tex) {
                Ok(path) => composer_drafts::stage(&s, &scope, path),
                Err(e) => toast(
                    &s,
                    &crate::i18n::tf("media_send_failed", &[("error", &e.to_string())]),
                ),
            },
            _ => paste_clipboard_image_bytes(&s, &scope),
        });
        return true;
    }

    false
}

fn paste_clipboard_uri_list(state: &AppState, scope: &composer_drafts::Scope) {
    let scope = scope.clone();
    let clipboard = state.composer.clipboard();
    let s = state.clone();
    clipboard.read_async(
        &["text/uri-list"],
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        move |res| {
            let Ok((stream, _)) = res else {
                return;
            };
            use std::io::Read;
            let mut buf = String::new();
            let mut input = gio::InputStream::into_read(stream);
            if input.read_to_string(&mut buf).is_err() {
                return;
            }
            for line in buf.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let file = gio::File::for_uri(line);
                if let Some(path) = file.path()
                    && path.is_file()
                {
                    composer_drafts::stage(&s, &scope, path);
                }
            }
        },
    );
}

fn paste_clipboard_image_bytes(state: &AppState, scope: &composer_drafts::Scope) {
    let scope = scope.clone();
    let clipboard = state.composer.clipboard();
    let s = state.clone();
    clipboard.read_async(
        &["image/png", "image/jpeg", "image/bmp", "image/tiff"],
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        move |res| {
            let Ok((stream, mime)) = res else {
                return;
            };
            use std::io::Read;
            let mut bytes = Vec::new();
            let mut input = gio::InputStream::into_read(stream);
            if input.read_to_end(&mut bytes).is_err() || bytes.is_empty() {
                return;
            }
            let ext = if mime.as_str().contains("jpeg") {
                "jpg"
            } else if mime.as_str().contains("bmp") {
                "bmp"
            } else if mime.as_str().contains("tiff") {
                "tiff"
            } else {
                "png"
            };
            match write_clipboard_bytes(&s, &bytes, ext) {
                Ok(path) => composer_drafts::stage(&s, &scope, path),
                Err(e) => toast(
                    &s,
                    &crate::i18n::tf("media_send_failed", &[("error", &e.to_string())]),
                ),
            }
        },
    );
}

pub(super) fn save_clipboard_texture_png(
    state: &AppState,
    tex: &gdk::Texture,
) -> anyhow::Result<PathBuf> {
    use gdk::prelude::TextureExt;
    let dir = state.data_dir.join("cache/media");
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(format!(
        "paste-{}.png",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    tex.save_to_png(&dest)?;
    Ok(dest)
}

pub(super) fn write_clipboard_bytes(
    state: &AppState,
    bytes: &[u8],
    ext: &str,
) -> anyhow::Result<PathBuf> {
    let dir = state.data_dir.join("cache/media");
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(format!(
        "paste-{}.{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0),
        ext
    ));
    std::fs::write(&dest, bytes)?;
    Ok(dest)
}

/// File picker and drop entry point: send now, or hold in the composer's
/// attachment list for review when the user chose to review attachments.
pub(super) fn send_local_media_path(state: &AppState, path: PathBuf) {
    if !state.config.borrow().queue_selected_attachments {
        try_send_local_media_path(state, path);
        return;
    }
    if state.current_chat.borrow().is_none() {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    }
    if !path.is_file() {
        toast(
            state,
            &crate::i18n::tf("media_send_failed", &[("error", "not a file")]),
        );
        return;
    }
    let scope = composer_drafts::scope(state);
    composer_drafts::stage(state, &scope, path);
}

pub(super) fn try_send_local_media_path(state: &AppState, path: PathBuf) -> bool {
    send_local_media(state, path, None)
}

/// A sticker library image, sent as media; `key` is its library option key.
pub(super) fn try_send_sticker_image(state: &AppState, path: PathBuf, key: &str) -> bool {
    send_local_media(state, path, Some(key))
}

fn send_local_media(state: &AppState, path: PathBuf, sticker_key: Option<&str>) -> bool {
    let Some(chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return false;
    };
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return false;
    }
    if !path.is_file() {
        toast(
            state,
            &crate::i18n::tf("media_send_failed", &[("error", "not a file")]),
        );
        return false;
    }

    let o_type = guess_media_o_type(&path);
    let duration_ms = if o_type == "audio" || o_type == "video" {
        ffprobe_duration_ms(&path)
    } else {
        None
    };
    let cached = match copy_into_media_cache(state, &path) {
        Ok(p) => p,
        Err(e) => {
            toast(
                state,
                &crate::i18n::tf("media_send_failed", &[("error", &e.to_string())]),
            );
            return false;
        }
    };
    let path_str = cached.to_string_lossy().to_string();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    match state.sidecar.send_media(
        &chat_mid,
        &path_str,
        o_type,
        duration_ms,
        Some(&file_name),
        sticker_key,
    ) {
        Ok(id) => {
            // A packed folder has been copied for sending; drop the original.
            crate::folder_archive::discard_sent(&folder_archive_dir(state), &path);
            let (content_type, text, image_path, audio_path, file_path) = match o_type {
                "image" | "gif" => (
                    "IMAGE",
                    "[Image]".to_string(),
                    Some(path_str.clone()),
                    None,
                    Some(path_str.clone()),
                ),
                "video" => (
                    "VIDEO",
                    "[Video]".to_string(),
                    None,
                    None,
                    Some(path_str.clone()),
                ),
                "audio" => (
                    "AUDIO",
                    "Voice message".to_string(),
                    None,
                    Some(path_str.clone()),
                    Some(path_str.clone()),
                ),
                _ => (
                    "FILE",
                    file_name.clone(),
                    None,
                    None,
                    Some(path_str.clone()),
                ),
            };
            begin_optimistic_send(
                state,
                id,
                &chat_mid,
                MessageInfo {
                    unsent_retained: false,
                    unsent_owner: None,
                    chat_event: None,
                    emojis: Vec::new(),
                    mentions: Vec::new(),
                    reactions: Vec::new(),
                    id: String::new(),
                    text,
                    from: String::new(),
                    to: chat_mid.clone(),
                    mine: true,
                    created_time: now_ms(),
                    content_type: content_type.into(),
                    image_path,
                    audio_path,
                    file_name: Some(file_name),
                    file_path,
                    duration_ms: duration_ms.map(|v| v as i64),
                    flex: None,
                    sticker_id: None,
                    sticker_package_id: None,
                    image_group: None,
                    location: None,
                    call_history: None,
                    decryption_failed: false,
                    reply_to: None,
                },
            );
            show_upload_progress(state, 0.02, &crate::i18n::t("media_uploading"));
            dismiss_new_marker(state);
            pin_messages_to_latest(state);
            true
        }
        Err(e) => {
            toast(
                state,
                &crate::i18n::tf("media_send_failed", &[("error", &e.to_string())]),
            );
            false
        }
    }
}

pub(super) fn start_voice_record(state: &AppState) {
    let Some(_chat_mid) = state.current_chat.borrow().clone() else {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    if state.recording.borrow().is_some() {
        return;
    }

    let wav = state.data_dir.join("cache/media/voice-out.wav");
    let _ = std::fs::create_dir_all(wav.parent().unwrap_or(std::path::Path::new(".")));
    let _ = std::fs::remove_file(&wav);
    let source = {
        let s = state.config.borrow().audio_input.clone();
        if s.is_empty() || s == "default" {
            "default".to_string()
        } else {
            s
        }
    };
    let child = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "pulse",
            "-i",
            &source,
            "-ac",
            "1",
            "-ar",
            "48000",
            "-t",
            "60",
            wav.to_str().unwrap_or("/tmp/voice-out.wav"),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match child {
        Ok(c) => {
            *state.recording.borrow_mut() = Some(c);
            *state.recording_started.borrow_mut() = Some(std::time::Instant::now());
            let bars = spectrum_bar_count(state.record_wave.width().max(320) as f64);
            *state.recording_levels.borrow_mut() = vec![0.12; bars];
            state.record_timer.set_text("0:00");
            state.composer_stack.set_visible_child_name("record");
            state.record_wave.queue_draw();
            state.status.set_text(&crate::i18n::t("voice_recording"));
            start_record_tick(state);
        }
        Err(_) => {
            toast(state, &crate::i18n::t("voice_record_failed"));
        }
    }
}

pub(super) fn stop_record_tick(state: &AppState) {
    if let Some(id) = state.recording_tick.borrow_mut().take() {
        id.remove();
    }
}

pub(super) fn start_record_tick(state: &AppState) {
    stop_record_tick(state);
    let s = state.clone();
    let id = glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
        if s.recording.borrow().is_none() {
            *s.recording_tick.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        let elapsed = s
            .recording_started
            .borrow()
            .map(|t| t.elapsed())
            .unwrap_or_default();
        let total = elapsed.as_secs().min(60);
        s.record_timer
            .set_text(&format!("{}:{:02}", total / 60, total % 60));

        let wav = s.data_dir.join("cache/media/voice-out.wav");
        let level = wav_tail_level(&wav);
        {
            let target = spectrum_bar_count(s.record_wave.width().max(1) as f64);
            let mut levels = s.recording_levels.borrow_mut();
            let len = levels.len();
            if len < target {
                levels.splice(0..0, std::iter::repeat_n(0.12, target - len));
            } else if len > target {
                levels.drain(0..(len - target));
            }
            if !levels.is_empty() {
                levels.remove(0);
                levels.push(level);
            }
        }
        s.record_wave.queue_draw();

        // Auto-stop & send at 60s like LINE.
        if elapsed.as_secs() >= 60 {
            finish_voice_record(&s, true);
            *s.recording_tick.borrow_mut() = None;
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    *state.recording_tick.borrow_mut() = Some(id);
}

pub(super) fn stop_ffmpeg_recording(state: &AppState) -> Option<std::time::Instant> {
    stop_record_tick(state);
    let mut child = state.recording.borrow_mut().take();
    let started = state.recording_started.borrow_mut().take();
    if let Some(ref mut c) = child {
        if let Some(mut stdin) = c.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "q");
            let _ = stdin.flush();
        }
        let _ = c.wait();
    }
    state.composer_stack.set_visible_child_name("compose");
    started
}

/// `send == true` remuxes and uploads; `false` cancels and discards.
pub(super) fn finish_voice_record(state: &AppState, send: bool) {
    if state.recording.borrow().is_none() && state.recording_started.borrow().is_none() {
        state.composer_stack.set_visible_child_name("compose");
        return;
    }
    let Some(chat_mid) = state.current_chat.borrow().clone() else {
        let _ = stop_ffmpeg_recording(state);
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    };

    let started = stop_ffmpeg_recording(state);
    let wav = state.data_dir.join("cache/media/voice-out.wav");
    let m4a = state.data_dir.join("cache/media/voice-out.m4a");

    if !send {
        let _ = std::fs::remove_file(&wav);
        let _ = std::fs::remove_file(&m4a);
        state.status.set_text(&crate::i18n::t("voice_cancelled"));
        return;
    }

    let _ = std::fs::remove_file(&m4a);
    let remux = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            wav.to_str().unwrap_or(""),
            "-c:a",
            "aac",
            "-b:a",
            "64k",
            m4a.to_str().unwrap_or(""),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let ok_file = remux.map(|s| s.success()).unwrap_or(false)
        && m4a.metadata().map(|m| m.len() >= 1024).unwrap_or(false);
    if !ok_file {
        toast(state, &crate::i18n::t("voice_record_failed"));
        return;
    }
    let duration_ms = started
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(2000)
        .max(500);
    match state
        .sidecar
        .send_audio(&chat_mid, m4a.to_str().unwrap_or(""), Some(duration_ms))
    {
        Ok(id) => {
            let path_str = m4a.to_string_lossy().to_string();
            begin_optimistic_send(
                state,
                id,
                &chat_mid,
                MessageInfo {
                    unsent_retained: false,
                    unsent_owner: None,
                    chat_event: None,
                    emojis: Vec::new(),
                    mentions: Vec::new(),
                    reactions: Vec::new(),
                    id: String::new(),
                    text: "Voice message".into(),
                    from: String::new(),
                    to: chat_mid.clone(),
                    mine: true,
                    created_time: now_ms(),
                    content_type: "AUDIO".into(),
                    image_path: None,
                    audio_path: Some(path_str.clone()),
                    file_name: None,
                    file_path: Some(path_str),
                    duration_ms: Some(duration_ms as i64),
                    flex: None,
                    sticker_id: None,
                    sticker_package_id: None,
                    image_group: None,
                    location: None,
                    call_history: None,
                    decryption_failed: false,
                    reply_to: None,
                },
            );
            show_upload_progress(state, 0.02, &crate::i18n::t("media_uploading"));
            dismiss_new_marker(state);
            pin_messages_to_latest(state);
            state.status.set_text(&crate::i18n::t("voice_sending"));
        }
        Err(e) => toast(
            state,
            &crate::i18n::tf("send_failed", &[("error", &e.to_string())]),
        ),
    }
}
