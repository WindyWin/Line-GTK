use super::*;
use crate::protocol::{StickerItem, StickerPack};
use serde_json::{Value, json};

mod png_import;
use png_import::review as png_review;

type Completion = dyn Fn(&AppState, &Value);

pub(super) struct Request {
    scope: composer_drafts::Scope,
    status: glib::WeakRef<gtk::Label>,
    completed: Box<Completion>,
    failed: Option<Box<dyn Fn()>>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StickerLibraryRequest")
            .finish_non_exhaustive()
    }
}

fn request(
    state: &AppState,
    method: &str,
    params: Value,
    status: &gtk::Label,
    completed: impl Fn(&AppState, &Value) + 'static,
) -> Option<u64> {
    request_with_failure(state, method, params, status, completed, None)
}

fn request_with_failure(
    state: &AppState,
    method: &str,
    params: Value,
    status: &gtk::Label,
    completed: impl Fn(&AppState, &Value) + 'static,
    failed: Option<Box<dyn Fn()>>,
) -> Option<u64> {
    match state.sidecar.request(method, Some(params)) {
        Ok(id) => {
            status.set_text(&crate::i18n::t("loading_stickers"));
            state.pending.borrow_mut().insert(
                id,
                Pending::StickerLibrary(Rc::new(Request {
                    scope: composer_drafts::scope(state),
                    status: status.downgrade(),
                    completed: Box::new(completed),
                    failed,
                })),
            );
            Some(id)
        }
        Err(e) => {
            status.set_text(&e.to_string());
            None
        }
    }
}

pub(super) fn response(
    state: &AppState,
    req: &Request,
    ok: bool,
    result: &Value,
    error: Option<&str>,
) {
    if composer_drafts::scope(state) != req.scope {
        return;
    }
    let Some(status) = req.status.upgrade() else {
        return;
    };
    if !ok {
        status.set_text(&crate::i18n::t(
            error.unwrap_or("sticker_import_unavailable"),
        ));
        if let Some(failed) = &req.failed {
            failed();
        }
        return;
    }
    if let Some(account) = result.get("accountMid").and_then(Value::as_str)
        && state.self_mid.borrow().as_deref() != Some(account)
    {
        return;
    }
    status.set_text("");
    if let Some(aliases) = result.get("migratedOptions").and_then(Value::as_object)
        && let Err(error) = crate::sticker_image::migrate_options(&state.data_dir, aliases)
    {
        tracing::warn!(%error, "could not migrate sticker image settings");
    }
    (req.completed)(state, result);
}

pub(super) fn progress(state: &AppState, id: u64, account: &str, done: u64, total: u64) {
    if state.self_mid.borrow().as_deref() != Some(account) {
        return;
    }
    let pending = state.pending.borrow();
    if let Some(Pending::StickerLibrary(req)) = pending.get(&id)
        && req.scope == composer_drafts::scope(state)
        && let Some(status) = req.status.upgrade()
    {
        status.set_text(&crate::i18n::tf(
            "sticker_library_progress",
            &[("done", &done.to_string()), ("total", &total.to_string())],
        ));
    }
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .build()
}

/// A status line that takes no room in the picker while it has nothing to say.
fn status_label() -> gtk::Label {
    let status = label("");
    hide_while_empty(&status);
    status
}

fn hide_while_empty(status: &gtk::Label) {
    status.set_visible(!status.text().is_empty());
    status.connect_label_notify(|status| status.set_visible(!status.text().is_empty()));
}

fn body() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_start(12)
        .margin_end(12)
        .margin_top(12)
        .margin_bottom(12)
        .build()
}

fn dialog(state: &AppState, title: &str) -> (libadwaita::Dialog, gtk::Box) {
    let dialog = libadwaita::Dialog::builder()
        .title(title)
        .content_width(480)
        .content_height(520)
        .build();
    let toolbar = libadwaita::ToolbarView::new();
    toolbar.add_top_bar(&libadwaita::HeaderBar::new());
    let content = body();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    track_dialog(state, &dialog);
    (dialog, content)
}

pub(super) fn track_dialog(state: &AppState, dialog: &impl IsA<libadwaita::Dialog>) {
    let dialog: &libadwaita::Dialog = dialog.as_ref();
    let mut dialogs = state.sticker_dialogs.borrow_mut();
    dialogs.retain(|d| d.upgrade().is_some());
    dialogs.push(dialog.downgrade());
}

pub(super) fn close(state: &AppState) {
    state.sticker_popover.popdown();
    state.sticker_pack_folders.borrow_mut().clear();
    let dialogs = state.sticker_dialogs.replace(Vec::new());
    for dialog in dialogs.into_iter().filter_map(|d| d.upgrade()) {
        if dialog.parent().is_some() {
            dialog.close();
        }
    }
}

pub(super) fn open(state: &AppState) {
    open_picker(state, Rc::new(PickerBrowse::default()));
}

#[derive(Default)]
struct PickerBrowse {
    selected: RefCell<Option<String>>,
    pages: RefCell<HashMap<String, usize>>,
    /// Set order of the first full list; later refreshes keep it, so sets do not jump.
    order: RefCell<Option<Vec<String>>>,
}

fn open_picker(state: &AppState, browse: Rc<PickerBrowse>) {
    if state.current_chat.borrow().is_none() {
        toast(state, &crate::i18n::t("select_chat_first"));
        return;
    }
    if !*state.session_ready.borrow() {
        toast(state, &crate::i18n::t("still_restoring"));
        return;
    }
    let content = body();
    let status = label(&crate::i18n::t("loading_stickers"));
    content.append(&status);
    state.sticker_popover.set_child(Some(&content));
    state.sticker_popover.popup();
    request(
        state,
        "list_sticker_library",
        json!({}),
        &status,
        move |s, r| {
            fill_picker(s, r, browse.clone());
        },
    );
}

#[cfg(test)]
fn fill(state: &AppState, result: &Value) {
    fill_picker(state, result, Rc::new(PickerBrowse::default()));
}

fn fill_picker(state: &AppState, result: &Value, browse: Rc<PickerBrowse>) {
    let full = result.get("ownedPackages").is_some();
    let mut loaded: Vec<StickerPack> =
        serde_json::from_value(result.get("packs").cloned().unwrap_or(json!([])))
            .unwrap_or_default();
    let order = browse.order.borrow().clone();
    match order {
        Some(order) => loaded.sort_by_key(|pack| {
            order
                .iter()
                .position(|id| *id == pack.id)
                .unwrap_or(usize::MAX)
        }),
        None if full => {
            *browse.order.borrow_mut() = Some(loaded.iter().map(|pack| pack.id.clone()).collect());
        }
        None => {}
    }
    let packs: Rc<Vec<StickerPack>> = Rc::new(loaded);
    let root = body();
    if result.get("legacyAvailable").and_then(Value::as_bool) == Some(true) {
        let adopt = gtk::Button::with_label(&crate::i18n::t("sticker_library_adopt"));
        adopt.set_tooltip_text(Some(&crate::i18n::t("sticker_library_adopt_hint")));
        let status = status_label();
        root.append(&adopt);
        root.append(&status);
        let s = state.clone();
        adopt.connect_clicked(move |_| {
            request(&s, "adopt_sticker_library", json!({}), &status, |s, _| {
                open(s);
            });
        });
    }
    if packs.is_empty() {
        root.append(&label(&crate::i18n::t("stickers_empty")));
    } else {
        root.append(&picker_controls(state, &packs, &browse, full));
    }
    let native_status = status_label();
    root.append(&native_status);
    if result.get("ownedUnavailable").and_then(Value::as_bool) == Some(true) {
        native_status.set_text(&crate::i18n::t("sticker_library_owned_unavailable"));
        let retry = gtk::Button::with_label(&crate::i18n::t("sticker_library_retry_owned"));
        let s = state.clone();
        let status = native_status.clone();
        let browse = browse.clone();
        retry.connect_clicked(move |_| {
            let browse = browse.clone();
            request(
                &s,
                "list_stickers",
                json!({ "refreshOwned": true }),
                &status,
                move |s, r| fill_picker(s, r, browse.clone()),
            );
        });
        root.append(&retry);
    }
    state.sticker_popover.set_child(Some(&root));
    if !full {
        request(
            state,
            "list_stickers",
            json!({}),
            &native_status,
            move |s, r| fill_picker(s, r, browse.clone()),
        );
    }
}

const PICKER_WIDTH: i32 = 440;
const PANEL_HEIGHT: i32 = 420;
const ICON_SIZE: i32 = 28;
const WHEEL_STEP: f64 = 48.0;

/// The set name and actions, the grid, then the set strip. Recent and search stay
/// on the left of the strip, the add menu on the right; only the set icons scroll.
/// The grid panel has a fixed height so the strip never moves with the grid.
/// `persist` is false for the first, partial list, so it does not decide the
/// default set.
fn picker_controls(
    state: &AppState,
    packs: &Rc<Vec<StickerPack>>,
    browse: &Rc<PickerBrowse>,
    persist: bool,
) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.set_width_request(PICKER_WIDTH);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(30)
        .css_classes(["heading"])
        .build();
    header.append(&title);
    column.append(&header);
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.set_height_request(PANEL_HEIGHT);
    column.append(&panel);

    let recent_index = packs.iter().position(|pack| pack.id == "__recent__");
    let recent = gtk::ToggleButton::builder()
        .css_classes(["flat", "sticker-set-button"])
        .build();
    recent.set_child(Some(&gtk::Image::from_icon_name(
        "document-open-recent-symbolic",
    )));
    let recent_label = crate::i18n::t("sticker_library_recent");
    recent.set_tooltip_text(Some(&recent_label));
    recent.update_property(&[gtk::accessible::Property::Label(&recent_label)]);
    recent.set_sensitive(recent_index.is_some());

    let search = gtk::MenuButton::builder()
        .icon_name("system-search-symbolic")
        .direction(gtk::ArrowType::Up)
        .css_classes(["flat"])
        .build();
    let search_label = crate::i18n::t("sticker_library_search_sets");
    search.set_tooltip_text(Some(&search_label));
    search.update_property(&[gtk::accessible::Property::Label(&search_label)]);

    let strip_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let strip = gtk::ScrolledWindow::builder()
        // No scrollbar: it left an empty band under the buttons. The wheel,
        // touchpad and arrow keys scroll the strip.
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(false)
        .propagate_natural_height(true)
        .min_content_width(120)
        .hexpand(true)
        .child(&strip_box)
        .build();
    let strip_label = crate::i18n::t("sticker_library_sets");
    strip.update_property(&[gtk::accessible::Property::Label(&strip_label)]);

    let mut toggles: Vec<(usize, gtk::ToggleButton)> = Vec::new();
    recent.set_valign(gtk::Align::Center);
    search.set_valign(gtk::Align::Center);
    if let Some(index) = recent_index {
        toggles.push((index, recent.clone()));
    }
    for (index, pack) in packs.iter().enumerate() {
        if Some(index) == recent_index {
            continue;
        }
        let button = gtk::ToggleButton::builder()
            .css_classes(["flat", "sticker-set-button"])
            .build();
        button.set_child(Some(&set_icon(pack.icon_path.as_deref())));
        button.set_tooltip_text(Some(&pack.name));
        button.update_property(&[gtk::accessible::Property::Label(&pack.name)]);
        button.set_group(Some(&recent));
        strip_box.append(&button);
        toggles.push((index, button));
    }

    let pack_actions = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .css_classes(["flat"])
        .build();
    let actions_label = crate::i18n::t("sticker_library_pack_actions");
    pack_actions.set_tooltip_text(Some(&actions_label));
    pack_actions.update_property(&[gtk::accessible::Property::Label(&actions_label)]);
    header.append(&pack_actions);

    let add = gtk::MenuButton::builder()
        .icon_name("list-add-symbolic")
        .css_classes(["flat"])
        .build();
    add.set_valign(gtk::Align::Center);
    let add_label = crate::i18n::t("sticker_library_add");
    add.set_tooltip_text(Some(&add_label));
    add.update_property(&[gtk::accessible::Property::Label(&add_label)]);
    let add_menu = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let store = gtk::Button::with_label(&crate::i18n::t("sticker_library_store"));
    let png = gtk::Button::with_label(&crate::i18n::t("sticker_library_png"));
    let s = state.clone();
    store.connect_clicked(move |_| {
        s.sticker_popover.popdown();
        store_dialog(&s);
    });
    let s = state.clone();
    let choices = packs.clone();
    png.connect_clicked(move |_| {
        s.sticker_popover.popdown();
        choose_pngs(&s, choices.clone(), None);
    });
    let gif = gtk::Button::with_label(&crate::i18n::t("sticker_library_from_gif"));
    let s = state.clone();
    let (choices, selection) = (packs.clone(), browse.clone());
    gif.connect_clicked(move |_| {
        s.sticker_popover.popdown();
        // Offer the open set first when it is one of the person's own.
        let target = selection.selected.borrow().clone().filter(|id| {
            choices
                .iter()
                .any(|pack| &pack.id == id && pack.source == "local_png")
        });
        let state = s.clone();
        gif_picker::pick(
            &s,
            Rc::new(move |path| save_to_set(&state, path, target.clone())),
        );
    });
    add_menu.append(&store);
    add_menu.append(&png);
    add_menu.append(&gif);
    let add_popover = gtk::Popover::new();
    add_popover.set_child(Some(&add_menu));
    add.set_popover(Some(&add_popover));

    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let adjustment = strip.hadjustment();
    wheel.connect_scroll(move |_, dx, dy| {
        // Sideways motion (touchpads) keeps the default scrolling. A vertical
        // wheel step moves the strip sideways, with or without Shift.
        if dx != 0.0 || dy == 0.0 {
            return glib::Propagation::Proceed;
        }
        let top = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
        adjustment.set_value((adjustment.value() + dy * WHEEL_STEP).clamp(adjustment.lower(), top));
        glib::Propagation::Stop
    });
    strip.add_controller(wheel);

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bottom.append(&recent);
    bottom.append(&search);
    bottom.append(&strip);
    bottom.append(&add);
    column.append(&bottom);

    let mut nav: Vec<gtk::Widget> = vec![recent.clone().upcast(), search.clone().upcast()];
    nav.extend(
        toggles
            .iter()
            .filter(|(index, _)| Some(*index) != recent_index)
            .map(|(_, button)| button.clone().upcast::<gtk::Widget>()),
    );
    nav.push(add.clone().upcast());
    let nav = Rc::new(nav);
    let keys = gtk::EventControllerKey::new();
    let (nav_k, strip_k, strip_box_k) = (nav.clone(), strip.clone(), strip_box.clone());
    keys.connect_key_pressed(move |_, key, _, _| {
        let step: isize = match key {
            gtk::gdk::Key::Left => -1,
            gtk::gdk::Key::Right => 1,
            _ => return glib::Propagation::Proceed,
        };
        let Some(current) = nav_k.iter().position(|w| w.has_focus()) else {
            return glib::Propagation::Proceed;
        };
        let next = (current as isize + step).clamp(0, nav_k.len() as isize - 1) as usize;
        nav_k[next].grab_focus();
        reveal(&strip_k, &strip_box_k, &nav_k[next]);
        glib::Propagation::Stop
    });
    bottom.add_controller(keys);

    // Right-clicking a set icon offers the same actions as the header button.
    for (index, toggle) in toggles.iter() {
        let pack = &packs[*index];
        if pack.image_only {
            let (actions, menu) = pack_menu(state, pack, packs.clone(), browse);
            toggle.insert_action_group("sticker-library", Some(&actions));
            wire_context_menu(toggle, menu);
        }
    }

    let shown: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let toggles = Rc::new(toggles);
    let show: Rc<dyn Fn(usize)> = {
        let (state, panel, packs, browse, pack_actions, shown) = (
            state.clone(),
            panel.clone(),
            packs.clone(),
            browse.clone(),
            pack_actions.clone(),
            shown.clone(),
        );
        Rc::new(move |index: usize| {
            let Some(pack) = packs.get(index) else {
                return;
            };
            if shown.borrow().as_deref() == Some(pack.id.as_str()) {
                return;
            }
            *shown.borrow_mut() = Some(pack.id.clone());
            if persist {
                *browse.selected.borrow_mut() = Some(pack.id.clone());
            }
            let name = if pack.id == "__recent__" {
                crate::i18n::t("sticker_library_recent")
            } else {
                pack.name.clone()
            };
            title.set_text(&name);
            title.set_tooltip_text(Some(&name));
            if pack.image_only {
                pack_actions.set_visible(true);
                let (actions, menu) = pack_menu(&state, pack, packs.clone(), &browse);
                pack_actions.insert_action_group("sticker-library", Some(&actions));
                pack_actions.set_menu_model(Some(&menu));
            } else {
                pack_actions.set_visible(false);
                pack_actions.set_menu_model(None::<&gio::Menu>);
                pack_actions
                    .insert_action_group("sticker-library", None::<&gio::SimpleActionGroup>);
            }
            show_pack(&state, &panel, pack, &browse);
        })
    };

    let initial = browse
        .selected
        .borrow()
        .as_ref()
        .and_then(|id| packs.iter().position(|pack| &pack.id == id))
        .or(recent_index)
        .unwrap_or(0);
    // Set the starting state before any handler exists, so nothing reacts to it.
    if let Some((_, toggle)) = toggles.iter().find(|(index, _)| *index == initial) {
        toggle.set_active(true);
    }

    for (index, toggle) in toggles.iter() {
        let (index, show) = (*index, show.clone());
        toggle.connect_toggled(move |button| {
            if button.is_active() {
                show(index);
            }
        });
    }
    let pick: Rc<dyn Fn(usize)> = {
        let (toggles, strip, strip_box, search) = (
            toggles.clone(),
            strip.clone(),
            strip_box.clone(),
            search.downgrade(),
        );
        Rc::new(move |index: usize| {
            let Some((_, toggle)) = toggles.iter().find(|(i, _)| *i == index) else {
                return;
            };
            toggle.set_active(true);
            // Only a pick from the search list brings the strip to the set.
            reveal(&strip, &strip_box, toggle.upcast_ref());
            if let Some(search) = search.upgrade() {
                search.popdown();
            }
        })
    };
    search.set_popover(Some(&set_search_popover(packs, pick)));
    show(initial);
    column
}

/// The searchable list of sets. The entry sits at the bottom, next to the
/// search button, and takes the focus as soon as the list opens.
fn set_search_popover(packs: &[StickerPack], pick: Rc<dyn Fn(usize)>) -> gtk::Popover {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        // Keep a short list next to the entry below it.
        .valign(gtk::Align::End)
        .build();
    let mut names = Vec::with_capacity(packs.len());
    for pack in packs {
        let name = if pack.id == "__recent__" {
            crate::i18n::t("sticker_library_recent")
        } else {
            pack.name.clone()
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.append(&set_icon(pack.icon_path.as_deref()));
        row.append(
            &gtk::Label::builder()
                .label(&name)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(28)
                .build(),
        );
        list.append(
            &gtk::ListBoxRow::builder()
                .child(&row)
                .tooltip_text(&name)
                .build(),
        );
        names.push(name.to_lowercase());
    }
    let names = Rc::new(names);
    let entry = gtk::SearchEntry::new();
    let placeholder = crate::i18n::t("sticker_library_search_sets");
    entry.set_placeholder_text(Some(&placeholder));
    entry.update_property(&[gtk::accessible::Property::Label(&placeholder)]);
    let matches = {
        let (names, entry) = (names.clone(), entry.downgrade());
        move |index: usize| {
            let query = entry
                .upgrade()
                .map(|entry| entry.text().to_lowercase())
                .unwrap_or_default();
            names.get(index).is_some_and(|name| name.contains(&query))
        }
    };
    let filter = matches.clone();
    list.set_filter_func(move |row| filter(row.index() as usize));
    let weak_list = list.downgrade();
    entry.connect_search_changed(move |_| {
        if let Some(list) = weak_list.upgrade() {
            list.invalidate_filter();
        }
    });
    let choose = pick.clone();
    list.connect_row_activated(move |_, row| choose(row.index() as usize));
    let count = names.len();
    entry.connect_activate(move |_| {
        if let Some(index) = (0..count).find(|index| matches(*index)) {
            pick(index);
        }
    });
    content.append(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_width(280)
            .min_content_height(320)
            .child(&list)
            .build(),
    );
    content.append(&entry);
    let popover = gtk::Popover::builder()
        .position(gtk::PositionType::Top)
        .child(&content)
        .build();
    popover.connect_map(move |_| {
        entry.set_text("");
        entry.grab_focus();
    });
    entry_escape(&content, popover.downgrade());
    popover
}

/// SearchEntry keeps Escape for itself, so close the list explicitly.
fn entry_escape(content: &gtk::Box, popover: glib::WeakRef<gtk::Popover>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape
            && let Some(popover) = popover.upgrade()
        {
            popover.popdown();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    content.add_controller(keys);
}

/// Scroll the strip just enough to show `child`. Never called on load or on
/// a click, so the strip stays put when the user switches sets.
fn reveal(strip: &gtk::ScrolledWindow, strip_box: &gtk::Box, child: &gtk::Widget) {
    if !child.is_ancestor(strip_box) {
        return;
    }
    let Some(bounds) = child.compute_bounds(strip_box) else {
        return;
    };
    let adjustment = strip.hadjustment();
    let (left, right) = (
        f64::from(bounds.x()),
        f64::from(bounds.x() + bounds.width()),
    );
    let page = adjustment.page_size();
    if left < adjustment.value() {
        adjustment.set_value(left);
    } else if right > adjustment.value() + page {
        adjustment.set_value(right - page);
    }
}

fn set_icon(path: Option<&str>) -> gtk::Widget {
    if let Some(path) = path {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .width_request(ICON_SIZE)
            .height_request(ICON_SIZE)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        attach_texture_async_anim(picture.clone(), path.to_string(), ICON_SIZE * 2, false);
        // A picture's natural size follows its texture, so a fixed-size child
        // sizes the slot and the picture is only laid over it.
        let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        slot.set_size_request(ICON_SIZE, ICON_SIZE);
        let icon = gtk::Overlay::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .child(&slot)
            .build();
        icon.add_overlay(&picture);
        return icon.upcast();
    }
    gtk::Image::builder()
        .icon_name("image-x-generic-symbolic")
        .pixel_size(ICON_SIZE)
        .build()
        .upcast()
}

struct PackChoice {
    name: String,
    icon_path: Option<String>,
}

pub(super) fn pack_selector(packs: &[StickerPack]) -> gtk::DropDown {
    let model = gio::ListStore::new::<glib::BoxedAnyObject>();
    for pack in packs {
        model.append(&glib::BoxedAnyObject::new(PackChoice {
            name: pack.name.clone(),
            icon_path: pack.icon_path.clone(),
        }));
    }
    let name =
        gtk::ClosureExpression::with_callback(std::iter::empty::<gtk::Expression>(), |values| {
            let choice = values[0].get::<glib::BoxedAnyObject>().unwrap();
            choice.borrow::<PackChoice>().name.clone()
        });
    let selector = gtk::DropDown::new(Some(model), Some(name));
    selector.set_hexpand(true);
    selector.set_enable_search(packs.len() > 1);
    selector.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_library_pack",
    ))]);
    selector.set_factory(Some(&pack_choice_factory()));
    selector.set_list_factory(Some(&pack_choice_factory()));
    selector
}

fn pack_choice_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(|_, object| {
        let item = object.downcast_ref::<gtk::ListItem>().unwrap();
        let data = item.item().and_downcast::<glib::BoxedAnyObject>().unwrap();
        let choice = data.borrow::<PackChoice>();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        if let Some(path) = &choice.icon_path {
            let picture = gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Contain)
                .can_shrink(true)
                .width_request(24)
                .height_request(24)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            attach_texture_async_anim(picture.clone(), path.clone(), 48, false);
            row.append(&picture);
        }
        let name = gtk::Label::builder()
            .label(&choice.name)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(28)
            .build();
        name.set_tooltip_text(Some(&choice.name));
        row.append(&name);
        item.set_child(Some(&row));
    });
    factory.connect_unbind(|_, object| {
        object
            .downcast_ref::<gtk::ListItem>()
            .unwrap()
            .set_child(None::<&gtk::Widget>);
    });
    factory
}

fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn show_pack(state: &AppState, panel: &gtk::Box, pack: &StickerPack, browse: &Rc<PickerBrowse>) {
    clear(panel);
    // The set type and send hint sit in the tooltip, out of the way of the grid.
    let kind = crate::i18n::t(if pack.image_only {
        "sticker_library_photos"
    } else {
        "sticker_library_native"
    });
    panel.set_tooltip_text(Some(&format!(
        "{kind}\n{}",
        crate::i18n::t("sticker_library_send_hint")
    )));
    if pack.incomplete && pack.source == "line_store" {
        let ready = pack
            .stickers
            .iter()
            .filter(|item| item.image_path.is_some())
            .count();
        panel.append(&label(&crate::i18n::tf(
            "sticker_library_images_ready",
            &[
                ("ready", &ready.to_string()),
                ("total", &pack.stickers.len().to_string()),
            ],
        )));
        if let Some(link) = pack.import_pack.clone() {
            let retry = gtk::Button::with_label(&crate::i18n::t("sticker_library_retry"));
            retry.set_halign(gtk::Align::Start);
            let s = state.clone();
            let scope = composer_drafts::scope(state);
            let browse = browse.clone();
            retry.connect_clicked(move |_| {
                if composer_drafts::scope(&s) == scope {
                    s.sticker_popover.popdown();
                    download_dialog(&s, &link, browse.clone());
                }
            });
            panel.append(&retry);
        }
    }
    let gallery = gtk::Box::new(gtk::Orientation::Vertical, 6);
    gallery.set_vexpand(true);
    if pack.lazy {
        let status = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        hide_while_empty(&status);
        panel.append(&status);
        let weak = gallery.downgrade();
        let original = pack.clone();
        let browse = browse.clone();
        request(
            state,
            "sticker_owned_pack",
            json!({ "packageId": pack.id }),
            &status,
            move |s, r| {
                let Some(gallery) = weak.upgrade() else {
                    return;
                };
                let mut pack = original.clone();
                pack.lazy = false;
                pack.stickers =
                    serde_json::from_value(r.get("stickers").cloned().unwrap_or(json!([])))
                        .unwrap_or_default();
                show_gallery(s, &gallery, Rc::new(pack), &browse);
            },
        );
    } else {
        show_gallery(state, &gallery, Rc::new(pack.clone()), browse);
    }
    panel.append(&gallery);
}

fn menu_action(
    state: &AppState,
    actions: &gio::SimpleActionGroup,
    menu: &gio::Menu,
    name: &str,
    text: &str,
    activate: impl Fn(&AppState) + 'static,
) {
    let action = gio::SimpleAction::new(name, None);
    let s = state.clone();
    let scope = composer_drafts::scope(state);
    action.connect_activate(move |_, _| {
        if composer_drafts::scope(&s) == scope {
            s.sticker_popover.popdown();
            activate(&s);
        }
    });
    actions.add_action(&action);
    menu.append(
        Some(&crate::i18n::t(text)),
        Some(&format!("sticker-library.{name}")),
    );
}

fn create_pack_folder(
    data_dir: &std::path::Path,
    pack: &StickerPack,
) -> std::io::Result<tempfile::TempDir> {
    // The host file manager needs to resolve these paths for Flatpak builds too.
    let folder = tempfile::Builder::new()
        .prefix("sticker-pack-")
        .tempdir_in(data_dir)?;
    let mut has_stickers = false;
    for (index, item) in pack.stickers.iter().enumerate() {
        let Some(path) = item.image_path.as_deref() else {
            continue;
        };
        let path = match std::fs::canonicalize(path) {
            Ok(path) if path.is_file() => path,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let extension = if path.extension().is_some_and(|ext| ext == "gif") {
            "gif"
        } else {
            "png"
        };
        std::os::unix::fs::symlink(
            path,
            folder.path().join(format!("{:04}.{extension}", index + 1)),
        )?;
        has_stickers = true;
    }
    if !has_stickers {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    Ok(folder)
}

fn launch_pack_folder(state: &AppState, pack: &StickerPack) {
    let folder = match create_pack_folder(&state.data_dir, pack) {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(%error, "could not prepare sticker pack folder");
            toast(state, &crate::i18n::t("sticker_pack_folder_failed"));
            return;
        }
    };
    let file = gio::File::for_path(folder.path());
    state
        .sticker_pack_folders
        .borrow_mut()
        .insert(pack.id.clone(), folder);
    let overlay = state.toast_overlay.downgrade();
    gtk::FileLauncher::new(Some(&file)).launch(
        Some(&state.window),
        gio::Cancellable::NONE,
        move |result| {
            if let Err(error) = result {
                tracing::warn!(%error, "could not open sticker pack folder");
                if let Some(overlay) = overlay.upgrade() {
                    overlay.add_toast(crate::ui::toasts::plain(&crate::i18n::t(
                        "sticker_pack_folder_failed",
                    )));
                }
            }
        },
    );
}

fn open_pack_folder(state: &AppState, pack: &StickerPack) {
    if !pack
        .stickers
        .iter()
        .any(|item| item.animated && item.image_path.is_some())
    {
        launch_pack_folder(state, pack);
        return;
    }
    let (dialog, content) = dialog(state, &crate::i18n::t("file_action_show_folder"));
    let status = label("");
    content.append(&status);
    let cancel = gtk::Button::with_label(&crate::i18n::t("unsend_cancel"));
    content.append(&cancel);
    let weak_dialog = dialog.downgrade();
    let weak_status = status.downgrade();
    let pack = pack.clone();
    let id = request(
        state,
        "prepare_sticker_pack_images",
        json!({ "packId": pack.id }),
        &status,
        move |s, r| {
            let Some(dialog) = weak_dialog.upgrade().filter(|d| d.parent().is_some()) else {
                return;
            };
            let Some(stickers) = r
                .get("stickers")
                .and_then(|value| serde_json::from_value(value.clone()).ok())
            else {
                if let Some(status) = weak_status.upgrade() {
                    status.set_text(&crate::i18n::t("sticker_pack_folder_failed"));
                }
                return;
            };
            dialog.close();
            let mut pack = pack.clone();
            pack.stickers = stickers;
            launch_pack_folder(s, &pack);
        },
    );
    let weak_dialog = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak_dialog.upgrade() {
            dialog.close();
        }
    });
    let sidecar = state.sidecar.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = id {
            let _ = sidecar.request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
    });
    dialog.present(Some(&state.window));
}

fn pack_menu(
    state: &AppState,
    pack: &StickerPack,
    choices: Rc<Vec<StickerPack>>,
    browse: &Rc<PickerBrowse>,
) -> (gio::SimpleActionGroup, gio::Menu) {
    let actions = gio::SimpleActionGroup::new();
    let menu = gio::Menu::new();
    if pack.source == "line_store" && pack.stickers.iter().any(|item| item.image_path.is_some()) {
        let pack = pack.clone();
        menu_action(
            state,
            &actions,
            &menu,
            "show-folder",
            "file_action_show_folder",
            move |s| open_pack_folder(s, &pack),
        );
    }
    if let Some(url) = pack.source_url.clone() {
        menu_action(
            state,
            &actions,
            &menu,
            "source",
            "sticker_library_source",
            move |_| open_uri(&url),
        );
    }
    if pack.source == "local_png" {
        let id = pack.id.clone();
        menu_action(
            state,
            &actions,
            &menu,
            "add",
            "sticker_library_add_png",
            move |s| choose_pngs(s, choices.clone(), Some(id.clone())),
        );
    }
    if pack.incomplete
        && let Some(link) = pack.import_pack.clone()
    {
        let browse = browse.clone();
        menu_action(
            state,
            &actions,
            &menu,
            "retry",
            "sticker_library_retry",
            move |s| download_dialog(s, &link, browse.clone()),
        );
    }
    let p = pack.clone();
    menu_action(
        state,
        &actions,
        &menu,
        "rename",
        "sticker_library_rename",
        move |s| rename_dialog(s, &p),
    );
    let p = pack.clone();
    menu_action(
        state,
        &actions,
        &menu,
        "remove-pack",
        "sticker_library_remove_pack",
        move |s| confirm_remove(s, &p, None),
    );
    (actions, menu)
}

fn wire_sticker_menu(
    state: &AppState,
    button: &gtk::Button,
    pack: &StickerPack,
    item: &StickerItem,
) {
    let actions = gio::SimpleActionGroup::new();
    let menu = gio::Menu::new();
    if let Some(path) = item.image_path.clone() {
        let action = gio::SimpleAction::new("preview", None);
        let weak = button.downgrade();
        let s = state.clone();
        let scope = composer_drafts::scope(state);
        action.connect_activate(move |_, _| {
            if let Some(button) = weak.upgrade().filter(WidgetExt::is_mapped)
                && composer_drafts::scope(&s) == scope
            {
                preview_sticker(&s, &button, &path);
            }
        });
        actions.add_action(&action);
        menu.append(
            Some(&crate::i18n::t("sticker_preview")),
            Some("sticker-library.preview"),
        );
    }
    if pack.image_only {
        append_image_actions(state, &actions, &menu, pack, item);
    }
    if menu.n_items() > 0 {
        button.insert_action_group("sticker-library", Some(&actions));
        wire_context_menu(button, menu);
    }
}

fn append_image_actions(
    state: &AppState,
    actions: &gio::SimpleActionGroup,
    menu: &gio::Menu,
    pack: &StickerPack,
    item: &StickerItem,
) {
    if pack.source == "line_store"
        && let Some(path) = item.image_path.clone()
    {
        menu_action(
            state,
            actions,
            menu,
            "show-folder",
            "file_action_show_folder",
            move |_| media::show_in_folder(&path),
        );
    }
    if let Some(source) = image_source(item) {
        let input = source.clone();
        menu_action(
            state,
            actions,
            menu,
            "optimize",
            "sticker_optimize",
            move |s| optimize_dialog(s, input.clone()),
        );
        if !source.animated {
            menu_action(
                state,
                actions,
                menu,
                "edit",
                "sticker_library_edit",
                move |s| sticker_image_editor::open(s, source.clone()),
            );
        }
    }
    let p = pack.clone();
    let id = item.sticker_id.clone();
    menu_action(
        state,
        actions,
        menu,
        "remove-item",
        "sticker_library_remove_item",
        move |s| confirm_remove(s, &p, Some(id.clone())),
    );
}

fn preview_sticker(state: &AppState, button: &gtk::Button, path: &str) {
    let mut child = button.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Ok(menu) = widget.downcast::<gtk::PopoverMenu>() {
            menu.popdown();
        }
    }
    let config = state.config.borrow();
    let size = if config.sticker_preview_size > 0 {
        config.sticker_preview_size
    } else {
        crate::config::DEFAULT_STICKER_PREVIEW_SIZE
    };
    let content = body();
    let picture = sticker_preview::picture(size);
    content.append(&picture);
    attach_texture_async_anim(picture, path.into(), size, config.animations);
    let done = gtk::Button::with_label(&crate::i18n::t("sticker_library_done"));
    content.append(&done);
    let popover = gtk::Popover::builder()
        .position(gtk::PositionType::Top)
        .child(&content)
        .build();
    popover.set_parent(button);
    let weak = popover.downgrade();
    done.connect_clicked(move |_| {
        if let Some(popover) = weak.upgrade() {
            popover.popdown();
        }
    });
    let origin = button.downgrade();
    let picker = state.sticker_popover.downgrade();
    popover.connect_closed(move |popover| {
        let popover = popover.clone();
        let origin = origin.clone();
        let picker = picker.clone();
        glib::idle_add_local_once(move || {
            if popover.parent().is_some() {
                popover.unparent();
            }
            // Wait for the closing popover to release its keyboard grab.
            if let Some(origin) = origin.upgrade().filter(WidgetExt::is_mapped)
                && picker.upgrade().is_some_and(|picker| picker.is_mapped())
            {
                origin.grab_focus();
            }
        });
    });
    popover.popup();
    done.grab_focus();
}

fn detach_closed_popover(popover: &impl IsA<gtk::Popover>) {
    let popover = popover.as_ref().clone();
    glib::idle_add_local_once(move || {
        if popover.parent().is_some() {
            popover.unparent();
        }
    });
}

pub(super) fn wire_context_menu(widget: &impl IsA<gtk::Widget>, menu: gio::Menu) {
    let widget = widget.as_ref();
    let popup = Rc::new(move |widget: &gtk::Widget, x: f64, y: f64| {
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(widget);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(detach_closed_popover);
        popover.popup();
        popover.grab_focus();
    });
    widget.connect_unrealize(|widget| {
        let mut child = widget.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if widget.is::<gtk::Popover>() {
                widget.unparent();
            }
        }
    });
    let click = gtk::GestureClick::new();
    click.set_button(3);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = widget.downgrade();
    let popup_c = popup.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        if let Some(widget) = weak.upgrade() {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            popup_c(&widget, x, y);
        }
    });
    widget.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    let weak = widget.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gdk::Key::Menu
            || (key == gdk::Key::F10 && modifiers.contains(gdk::ModifierType::SHIFT_MASK))
        {
            if let Some(widget) = weak.upgrade() {
                popup(&widget, 10.0, 10.0);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    widget.add_controller(keys);
}

const STICKERS_PER_PAGE: usize = 60;

fn sticker_grid(state: &AppState, pack: &StickerPack, page: usize) -> gtk::FlowBox {
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(4)
        .max_children_per_line(5)
        .valign(gtk::Align::Start)
        .homogeneous(true)
        .row_spacing(4)
        .column_spacing(4)
        .build();
    let hover = sticker_preview::HoverPreview::default();
    for (index, item) in pack
        .stickers
        .iter()
        .enumerate()
        .skip(page * STICKERS_PER_PAGE)
        .take(STICKERS_PER_PAGE)
    {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let button = gtk::Button::builder()
            .css_classes(["flat", "line-sticker-cell"])
            .build();
        let choice = crate::i18n::tf(
            "sticker_choice",
            &[("pack", &pack.name), ("number", &(index + 1).to_string())],
        );
        button.update_property(&[gtk::accessible::Property::Label(&choice)]);
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .build();
        picture.set_size_request(80, 80);
        picture.set_alternative_text(Some(&choice));
        if let Some(path) = &item.image_path {
            let path = path.clone();
            let animate = state.config.borrow().animations;
            picture.connect_map(move |picture| {
                attach_texture_async_anim(picture.clone(), path.clone(), 160, animate);
            });
        }
        button.set_child(Some(&picture));
        hover.wire(
            &button,
            item.image_path.clone(),
            pack.name.clone(),
            state.config.borrow().animations,
            state.config.clone(),
        );
        let s = state.clone();
        let scope = composer_drafts::scope(state);
        // Recent mixes LINE stickers with library images, which have a key.
        let image_only = pack.image_only || !item.option_key.is_empty();
        let item_c = item.clone();
        button.connect_clicked(move |_| {
            if composer_drafts::scope(&s) != scope {
                return;
            }
            s.sticker_popover.popdown();
            if image_only {
                if let Some(source) = image_source(&item_c) {
                    sticker_image_editor::send_last(&s, &source);
                }
            } else {
                send_sticker_now(
                    &s,
                    &item_c.sticker_id,
                    &item_c.package_id,
                    item_c.version.as_deref(),
                    item_c.image_path.as_deref(),
                );
            }
        });
        if pack.image_only {
            button.set_sensitive(item.image_path.is_some());
            if let Some(error) = &item.error {
                button.set_tooltip_text(Some(&crate::i18n::t(error)));
            }
        }
        wire_sticker_menu(state, &button, pack, item);
        cell.prepend(&button);
        grid.append(&cell);
    }
    grid
}

fn show_gallery(
    state: &AppState,
    gallery: &gtk::Box,
    pack: Rc<StickerPack>,
    browse: &Rc<PickerBrowse>,
) {
    let last_page = pack.stickers.len().saturating_sub(1) / STICKERS_PER_PAGE;
    let page = browse
        .pages
        .borrow()
        .get(&pack.id)
        .copied()
        .unwrap_or(0)
        .min(last_page);
    browse.pages.borrow_mut().insert(pack.id.clone(), page);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        // Reserve a gutter so the scrollbar never overlays sticker buttons.
        .overlay_scrolling(false)
        .vexpand(true)
        .child(&sticker_grid(state, &pack, page))
        .build();
    gallery.append(&scroll);
    if last_page == 0 {
        return;
    }
    let nav = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let previous = gtk::Button::with_label(&crate::i18n::t("sticker_library_previous"));
    previous.set_sensitive(page > 0);
    let next = gtk::Button::with_label(&crate::i18n::t("sticker_library_next"));
    next.set_sensitive(page < last_page);
    let indicator = label(&format!("{} / {}", page + 1, last_page + 1));
    nav.append(&previous);
    nav.append(&indicator);
    nav.append(&next);
    gallery.append(&nav);

    let s = state.clone();
    let browse = browse.clone();
    let current = std::cell::Cell::new(page);
    let weak_scroll = scroll.downgrade();
    let weak_previous = previous.downgrade();
    let weak_next = next.downgrade();
    let weak_indicator = indicator.downgrade();
    let change_page = Rc::new(move |forward: bool| {
        let (Some(scroll), Some(previous), Some(next), Some(indicator)) = (
            weak_scroll.upgrade(),
            weak_previous.upgrade(),
            weak_next.upgrade(),
            weak_indicator.upgrade(),
        ) else {
            return;
        };
        let page = if forward {
            (current.get() + 1).min(last_page)
        } else {
            current.get().saturating_sub(1)
        };
        if current.replace(page) == page {
            return;
        }
        browse.pages.borrow_mut().insert(pack.id.clone(), page);
        scroll.set_child(Some(&sticker_grid(&s, &pack, page)));
        scroll.vadjustment().set_value(0.0);
        indicator.set_text(&format!("{} / {}", page + 1, last_page + 1));
        previous.set_sensitive(page > 0 || previous.has_focus());
        next.set_sensitive(page < last_page || next.has_focus());
        if page == 0 && previous.has_focus() {
            next.grab_focus();
        } else if page == last_page && next.has_focus() {
            previous.grab_focus();
        }
        previous.set_sensitive(page > 0);
        next.set_sensitive(page < last_page);
    });
    let change = change_page.clone();
    previous.connect_clicked(move |_| change(false));
    next.connect_clicked(move |_| change_page(true));
}

fn image_source(item: &StickerItem) -> Option<sticker_image_editor::Source> {
    Some(sticker_image_editor::Source {
        path: PathBuf::from(item.image_path.as_ref()?),
        key: item.option_key.clone(),
        personal: item.personal,
        animated: item.animated,
        optimized: item.optimized,
        optimization: item.optimization.clone(),
    })
}

pub(super) fn send_optimized(
    state: &AppState,
    source: &sticker_image_editor::Source,
    input: Option<PathBuf>,
) {
    let (dialog, content) = dialog(state, &crate::i18n::t("sticker_optimize_preparing"));
    let status = label("");
    content.append(&status);
    let cancel = gtk::Button::with_label(&crate::i18n::t("unsend_cancel"));
    content.append(&cancel);
    let weak = dialog.downgrade();
    let key = source.key.clone();
    let id = request(
        state,
        "prepare_sticker_image",
        json!({ "optionKey": source.key, "inputPath": input }),
        &status,
        move |s, r| {
            if let Some(path) = r.get("path").and_then(Value::as_str) {
                if let Some(d) = weak.upgrade() {
                    d.close();
                }
                try_send_sticker_image(s, PathBuf::from(path), &key);
            }
        },
    );
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = weak.upgrade() {
            d.close();
        }
    });
    let s = state.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = id {
            let _ = s
                .sidecar
                .request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
    });
    dialog.present(Some(&state.window));
}

pub(super) fn optimize_dialog(state: &AppState, source: sticker_image_editor::Source) {
    let scope = composer_drafts::scope(state);
    let input = match sticker_image_editor::optimization_input(state, &source) {
        Ok(input) => input,
        Err(error) => {
            toast(state, &error.to_string());
            return;
        }
    };
    let (dialog, content) = dialog(state, &crate::i18n::t("sticker_optimize"));
    dialog.set_content_height(if source.animated { 680 } else { 580 });
    content.append(&label(&crate::i18n::t("sticker_optimize_hint")));
    if source.animated {
        content.append(&label(&crate::i18n::t("sticker_optimize_gif_hint")));
    }
    let dimensions = [0u64, 96, 128, 256, 384, 512, 1024];
    let original = crate::i18n::t("sticker_image_original");
    let resolution = gtk::DropDown::from_strings(&[
        &original, "96 px", "128 px", "256 px", "384 px", "512 px", "1024 px",
    ]);
    resolution.set_selected(
        dimensions
            .iter()
            .position(|n| {
                Some(*n)
                    == source
                        .optimization
                        .get("maxDimension")
                        .and_then(Value::as_u64)
            })
            .unwrap_or(if source.animated { 2 } else { 0 }) as u32,
    );
    resolution.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_optimize_resolution",
    ))]);

    let rates = [5u64, 8, 10, 15, 20, 30];
    let fps =
        gtk::DropDown::from_strings(&["5 fps", "8 fps", "10 fps", "15 fps", "20 fps", "30 fps"]);
    fps.set_selected(
        rates
            .iter()
            .position(|n| Some(*n) == source.optimization.get("fps").and_then(Value::as_u64))
            .unwrap_or(if source.animated { 2 } else { 3 }) as u32,
    );
    fps.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_optimize_fps",
    ))]);
    let palette = [32u64, 64, 128, 256];
    let colors = gtk::DropDown::from_strings(&["32", "64", "128", "256"]);
    colors.set_selected(
        palette
            .iter()
            .position(|n| Some(*n) == source.optimization.get("colors").and_then(Value::as_u64))
            .unwrap_or(if source.animated { 0 } else { 2 }) as u32,
    );
    colors.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_optimize_colors",
    ))]);
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    controls.set_homogeneous(source.animated);
    let resolution_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    resolution_box.set_hexpand(true);
    resolution_box.append(&label(&crate::i18n::t("sticker_optimize_resolution")));
    resolution_box.append(&resolution);
    controls.append(&resolution_box);
    if source.animated {
        let rate_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        rate_box.append(&label(&crate::i18n::t("sticker_optimize_fps")));
        rate_box.append(&fps);
        let colors_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        colors_box.append(&label(&crate::i18n::t("sticker_optimize_colors")));
        colors_box.append(&colors);
        controls.append(&rate_box);
        controls.append(&colors_box);
    }
    content.append(&controls);
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let pic = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .alternative_text(crate::i18n::t("sticker_image_preview"))
        .build();
    pic.set_size_request(240, 200);
    preview.append(&pic);
    content.append(&preview);
    attach_texture_async_anim(
        pic,
        input
            .as_ref()
            .unwrap_or(&source.path)
            .to_string_lossy()
            .into_owned(),
        240,
        state.config.borrow().animations,
    );
    let status = label("");
    let build = gtk::Button::with_label(&crate::i18n::t("sticker_optimize_preview"));
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let save = gtk::Button::with_label(&crate::i18n::t("sticker_optimize_save"));
    save.set_sensitive(false);
    let send = gtk::Button::with_label(&crate::i18n::t(if source.animated {
        "sticker_optimize_send_gif"
    } else {
        "send"
    }));
    send.set_sensitive(false);
    send.add_css_class("suggested-action");
    actions.append(&save);
    actions.append(&send);
    let footer = body();
    footer.append(&status);
    let preview_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if source.animated {
        let compact = gtk::Button::with_label(&crate::i18n::t("sticker_optimize_small_gif"));
        compact.set_tooltip_text(Some(&crate::i18n::t("sticker_optimize_small_gif_hint")));
        let resolution = resolution.clone();
        let fps = fps.clone();
        let colors = colors.clone();
        let build = build.clone();
        compact.connect_clicked(move |_| {
            resolution.set_selected(2);
            fps.set_selected(2);
            colors.set_selected(0);
            build.emit_clicked();
        });
        preview_actions.append(&compact);
    }
    build.set_hexpand(true);
    preview_actions.append(&build);
    footer.append(&preview_actions);
    footer.append(&actions);
    if let Some(toolbar) = dialog
        .child()
        .and_then(|child| child.downcast::<libadwaita::ToolbarView>().ok())
    {
        toolbar.add_bottom_bar(&footer);
    }
    let result: Rc<RefCell<Option<Value>>> = Rc::new(RefCell::new(None));
    let generation = Rc::new(std::cell::Cell::new(0u64));
    let pending = Rc::new(std::cell::Cell::new(None));
    for control in [&resolution, &fps, &colors] {
        let result = result.clone();
        let generation = generation.clone();
        let save = save.downgrade();
        let send = send.downgrade();
        control.connect_selected_notify(move |_| {
            *result.borrow_mut() = None;
            generation.set(generation.get().wrapping_add(1));
            if let Some(b) = save.upgrade() {
                b.set_sensitive(false);
            }
            if let Some(b) = send.upgrade() {
                b.set_sensitive(false);
            }
        });
    }
    let s = state.clone();
    let result_c = result.clone();
    let pending_c = pending.clone();
    let generation_c = generation.clone();
    let key = source.key.clone();
    let weak_save = save.downgrade();
    let weak_send = send.downgrade();
    let weak_status = status.downgrade();
    build.connect_clicked(move |_| {
        if composer_drafts::scope(&s) != scope { return; }
        if let Some(id) = pending_c.get() { let _ = s.sidecar.request("cancel_sticker_import", Some(json!({ "requestId": id }))); }
        let options = json!({ "maxDimension": dimensions[resolution.selected() as usize], "fps": rates[fps.selected() as usize], "colors": palette[colors.selected() as usize] });
        let version = generation_c.get().wrapping_add(1); generation_c.set(version);
        *result_c.borrow_mut() = None;
        if let Some(b) = weak_save.upgrade() { b.set_sensitive(false); }
        if let Some(b) = weak_send.upgrade() { b.set_sensitive(false); }
        let result = result_c.clone(); let current = generation_c.clone(); let weak_preview = preview.downgrade();
        let weak_save = weak_save.clone(); let weak_send = weak_send.clone(); let weak_status = weak_status.clone();
        let Some(status) = weak_status.upgrade() else { return; };
        let id = request(&s, "prepare_sticker_image", json!({ "optionKey": key, "options": options, "inputPath": input }), &status, move |s, r| {
            if current.get() != version { return; }
            if let (Some(preview), Some(path)) = (weak_preview.upgrade(), r.get("path").and_then(Value::as_str)) {
                clear(&preview);
                let picture = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).alternative_text(crate::i18n::t("sticker_image_preview")).build();
                picture.set_size_request(240, 200); preview.append(&picture);
                attach_texture_async_anim(picture, path.to_string(), 240, s.config.borrow().animations);
            }
            if let Some(status) = weak_status.upgrade() {
                let before = r.get("originalBytes").and_then(Value::as_u64).unwrap_or(0);
                let after = r.get("optimizedBytes").and_then(Value::as_u64).unwrap_or(0);
                status.set_text(&crate::i18n::tf("sticker_optimize_result", &[("before", &format!("{:.1}", before as f64 / 1024.0)), ("after", &format!("{:.1}", after as f64 / 1024.0))]));
            }
            *result.borrow_mut() = Some(r.clone());
            if let Some(b) = weak_save.upgrade() { b.set_sensitive(true); }
        if let Some(b) = weak_send.upgrade() { b.set_sensitive(true); }
        });
        pending_c.set(id);
    });
    let s = state.clone();
    let weak = dialog.downgrade();
    let result_c = result.clone();
    let status_c = status.clone();
    let key = source.key.clone();
    let scope = composer_drafts::scope(state);
    let applying = pending.clone();
    save.connect_clicked(move |_| {
        if composer_drafts::scope(&s) != scope {
            return;
        }
        if let Some(id) = applying.get()
            && s.pending.borrow().contains_key(&id)
        {
            return;
        }
        let Some(r) = result_c.borrow().clone() else {
            return;
        };
        let weak = weak.clone();
        let id = request(
            &s,
            "set_sticker_optimization",
            json!({ "optionKey": key, "options": r.get("options") }),
            &status_c,
            move |s, _| {
                if let Some(d) = weak.upgrade() {
                    d.close();
                }
                open(s);
            },
        );
        applying.set(id);
    });
    let s = state.clone();
    let weak = dialog.downgrade();
    let key = source.key.clone();
    let scope = composer_drafts::scope(state);
    let applying = pending.clone();
    send.connect_clicked(move |_| {
        if composer_drafts::scope(&s) != scope {
            return;
        }
        if let Some(id) = applying.get()
            && s.pending.borrow().contains_key(&id)
        {
            return;
        }
        let Some(r) = result.borrow().clone() else {
            return;
        };
        let weak = weak.clone();
        let sent_key = key.clone();
        let id = request(
            &s,
            "set_sticker_optimization",
            json!({ "optionKey": key, "options": r.get("options") }),
            &status,
            move |s, _| {
                if let Some(d) = weak.upgrade() {
                    d.close();
                }
                if let Some(path) = r.get("path").and_then(Value::as_str) {
                    try_send_sticker_image(s, PathBuf::from(path), &sent_key);
                }
            },
        );
        applying.set(id);
    });
    let s = state.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = pending.get() {
            let _ = s
                .sidecar
                .request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
    });
    dialog.present(Some(&state.window));
}

fn store_dialog(state: &AppState) {
    let scope = composer_drafts::scope(state);
    let (dialog, content) = dialog(state, &crate::i18n::t("sticker_library_store"));
    content.append(&gtk::LinkButton::with_label(
        "https://store.line.me/stickershop/home/user/en",
        &crate::i18n::t("sticker_import_browse"),
    ));
    let entry = gtk::Entry::builder()
        .placeholder_text(crate::i18n::t("sticker_import_placeholder"))
        .build();
    let title = label(&crate::i18n::t("sticker_import_label"));
    title.set_mnemonic_widget(Some(&entry));
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_import_label",
    ))]);
    content.append(&title);
    content.append(&entry);
    let preview = gtk::Button::with_label(&crate::i18n::t("sticker_library_preview"));
    content.append(&preview);
    let status = label("");
    content.append(&status);
    let result_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&result_box);
    let s = state.clone();
    let weak_dialog = dialog.downgrade();
    let generation = Rc::new(std::cell::Cell::new(0u64));
    preview.connect_clicked(move |_| {
        if composer_drafts::scope(&s) != scope {
            return;
        }
        let version = generation.get().wrapping_add(1);
        generation.set(version);
        let current = generation.clone();
        clear(&result_box);
        let link = entry.text().trim().to_string();
        let weak_box = result_box.downgrade();
        let weak_dialog = weak_dialog.clone();
        request(
            &s,
            "preview_sticker_pack",
            json!({ "link": link }),
            &status,
            move |s, r| {
                if current.get() != version {
                    return;
                }
                let Some(content) = weak_box.upgrade() else {
                    return;
                };
                clear(&content);
                content.append(&label(
                    r.get("name").and_then(Value::as_str).unwrap_or_default(),
                ));
                content.append(&label(&crate::i18n::tf(
                    "sticker_library_count",
                    &[(
                        "count",
                        &r.get("count")
                            .and_then(Value::as_u64)
                            .unwrap_or(0)
                            .to_string(),
                    )],
                )));
                content.append(&label(&crate::i18n::t("sticker_library_photos")));
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                for path in r
                    .get("previews")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    let pic = gtk::Picture::new();
                    pic.set_size_request(80, 80);
                    pic.set_content_fit(gtk::ContentFit::Contain);
                    attach_texture_async_anim(
                        pic.clone(),
                        path.to_string(),
                        96,
                        s.config.borrow().animations,
                    );
                    row.append(&pic);
                }
                content.append(&row);
                let download = gtk::Button::with_label(&crate::i18n::t("sticker_import_download"));
                download.add_css_class("suggested-action");
                content.append(&download);
                let s = s.clone();
                let link = link.clone();
                let weak_dialog = weak_dialog.clone();
                let scope = composer_drafts::scope(&s);
                download.connect_clicked(move |_| {
                    if composer_drafts::scope(&s) != scope {
                        return;
                    }
                    if let Some(d) = weak_dialog.upgrade() {
                        d.close();
                    }
                    download_dialog(&s, &link, Rc::new(PickerBrowse::default()));
                });
            },
        );
    });
    dialog.present(Some(&state.window));
}

fn download_dialog(state: &AppState, link: &str, browse: Rc<PickerBrowse>) {
    let (dialog, content) = dialog(state, &crate::i18n::t("sticker_import_download"));
    let status = label("");
    content.append(&status);
    let cancel = gtk::Button::with_label(&crate::i18n::t("unsend_cancel"));
    content.append(&cancel);
    let weak = dialog.downgrade();
    let id = request(
        state,
        "import_sticker_pack",
        json!({ "link": link }),
        &status,
        move |s, r| {
            if let Some(d) = weak.upgrade() {
                d.close();
            }
            if r.get("cancelled").and_then(Value::as_bool) == Some(true) {
                toast(s, &crate::i18n::t("sticker_import_cancelled"));
            }
            open_picker(s, browse.clone());
        },
    );
    let s = state.clone();
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(id) = id {
            let _ = s
                .sidecar
                .request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
        if let Some(d) = weak.upgrade() {
            d.close();
        }
    });
    let s = state.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = id {
            let _ = s
                .sidecar
                .request("cancel_sticker_import", Some(json!({ "requestId": id })));
        }
    });
    dialog.present(Some(&state.window));
}

/// Review a downloaded GIF or picture, then add it to a new or existing set.
pub(super) fn save_to_set(state: &AppState, path: PathBuf, target: Option<String>) {
    let Some(path) = path.to_str().map(String::from) else {
        return;
    };
    // The reply is dropped if this label is, so both callbacks hold it.
    let status = label("");
    let held = status.clone();
    let failed = status.clone();
    let s = state.clone();
    request_with_failure(
        state,
        "list_sticker_library",
        json!({}),
        &status,
        move |state, result| {
            let _held = &held;
            let packs: Vec<StickerPack> =
                serde_json::from_value(result.get("packs").cloned().unwrap_or(json!([])))
                    .unwrap_or_default();
            png_review(
                state,
                vec![path.clone()],
                Rc::new(packs),
                target.clone(),
                true,
            );
        },
        Some(Box::new(move || toast(&s, &failed.text()))),
    );
}

fn choose_pngs(state: &AppState, packs: Rc<Vec<StickerPack>>, target: Option<String>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("PNG"));
    filter.add_mime_type("image/png");
    filter.add_mime_type("image/apng");
    filter.add_pattern("*.png");
    filter.add_pattern("*.apng");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let chooser = gtk::FileDialog::builder()
        .title(crate::i18n::t("sticker_library_png"))
        .filters(&filters)
        .default_filter(&filter)
        .modal(true)
        .build();
    let s = state.clone();
    let scope = composer_drafts::scope(state);
    chooser.open_multiple(
        Some(&state.window),
        None::<&gio::Cancellable>,
        move |result| {
            if composer_drafts::scope(&s) != scope {
                return;
            }
            let Ok(files) = result else {
                return;
            };
            let paths: Vec<String> = (0..files.n_items())
                .filter_map(|i| {
                    files
                        .item(i)?
                        .downcast::<gio::File>()
                        .ok()?
                        .path()?
                        .to_str()
                        .map(String::from)
                })
                .collect();
            if paths.is_empty() {
                return;
            }
            png_review(&s, paths, packs.clone(), target.clone(), false);
        },
    );
}

fn rename_dialog(state: &AppState, pack: &StickerPack) {
    let scope = composer_drafts::scope(state);
    let (dialog, content) = dialog(state, &crate::i18n::t("sticker_library_rename"));
    let entry = gtk::Entry::builder()
        .text(&pack.name)
        .max_length(100)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(
        "sticker_library_pack_name",
    ))]);
    content.append(&label(&crate::i18n::t("sticker_library_pack_name")));
    content.append(&entry);
    let save = gtk::Button::with_label(&crate::i18n::t("sticker_library_save"));
    content.append(&save);
    let status = label("");
    content.append(&status);
    let s = state.clone();
    let id = pack.id.clone();
    let weak = dialog.downgrade();
    save.connect_clicked(move |_| {
        if composer_drafts::scope(&s) != scope {
            return;
        }
        let weak = weak.clone();
        request(
            &s,
            "update_sticker_library",
            json!({ "packId": id, "action": "rename", "value": entry.text().as_str() }),
            &status,
            move |s, _| {
                if let Some(d) = weak.upgrade() {
                    d.close();
                }
                open(s);
            },
        );
    });
    dialog.present(Some(&state.window));
}

fn confirm_remove(state: &AppState, pack: &StickerPack, item: Option<String>) {
    let scope = composer_drafts::scope(state);
    let dialog = libadwaita::AlertDialog::new(
        Some(&crate::i18n::t(if item.is_some() {
            "sticker_library_remove_item"
        } else {
            "sticker_library_remove_pack"
        })),
        Some(&crate::i18n::t("sticker_library_remove_hint")),
    );
    dialog.add_response("cancel", &crate::i18n::t("unsend_cancel"));
    dialog.add_response("remove", &crate::i18n::t("sticker_library_remove_item"));
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.set_response_appearance("remove", libadwaita::ResponseAppearance::Destructive);
    let s = state.clone();
    let id = pack.id.clone();
    dialog.connect_response(None, move |_, action| {
        if action != "remove" || composer_drafts::scope(&s) != scope { return; }
        let content = body(); let status = label(""); content.append(&status); s.sticker_popover.set_child(Some(&content));
        request(&s, "update_sticker_library", json!({ "packId": id, "action": if item.is_some() { "remove_item" } else { "remove_pack" }, "value": item.clone().unwrap_or_default() }), &status, |s, _| open(s));
    });
    track_dialog(state, &dialog);
    dialog.present(Some(&state.window));
}

#[cfg(test)]
mod tests;
