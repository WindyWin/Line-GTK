//! Wallpaper anchored to the chat workspace.
use crate::theme::{Background, Backgrounds, Fit};
use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

mod widget {
    use super::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Wallpaper {
        pub(super) panels: RefCell<Vec<(glib::WeakRef<gtk::Widget>, f32)>>,
        pub(super) message_scroll: glib::WeakRef<gtk::ScrolledWindow>,
        pub(super) image: RefCell<Option<Image>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Wallpaper {
        const NAME: &'static str = "LineGtkWallpaper";
        type Type = super::Wallpaper;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk::BinLayout>();
            klass.set_accessible_role(gtk::AccessibleRole::Generic);
        }
    }

    impl ObjectImpl for Wallpaper {
        fn dispose(&self) {
            if let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Wallpaper {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            draw(&widget, snapshot);
            if let Some(child) = widget.first_child() {
                widget.snapshot_child(&child, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct Wallpaper(ObjectSubclass<widget::Wallpaper>)
        @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

use gtk::subclass::prelude::ObjectSubclassIsExt;

impl Wallpaper {
    pub fn blur_message_bubbles(&self, scroll: &gtk::ScrolledWindow) {
        self.imp().message_scroll.set(Some(scroll));
    }
}

struct Image {
    bounds: graphene::Rect,
    sharp: gsk::RenderNode,
    blurred: Option<gsk::BlurNode>,
}

#[derive(Default)]
struct State {
    data_dir: PathBuf,
    backgrounds: Backgrounds,
    active: Background,
    requested: Option<String>,
    texture: Option<gdk::Texture>,
    generation: u64,
    loading: bool,
    layers: Vec<glib::WeakRef<Wallpaper>>,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

pub fn configure(data_dir: &Path) {
    STATE.with_borrow_mut(|state| {
        if state.data_dir != data_dir {
            state.data_dir = data_dir.into();
            state.requested = None;
            state.texture = None;
            state.generation += 1;
        }
    });
}
pub fn apply(backgrounds: &Backgrounds) {
    STATE.with_borrow_mut(|state| state.backgrounds = backgrounds.clone());
    refresh();
}
fn redraw(state: &mut State) {
    let enabled = match &state.active {
        Background::Default => false,
        Background::Solid { .. } => true,
        Background::Image { .. } => state.texture.is_some(),
    };
    let shadow = enabled
        && state
            .backgrounds
            .text_shadow(libadwaita::StyleManager::default().is_dark());
    state.layers.retain(|weak| {
        let Some(layer) = weak.upgrade() else {
            return false;
        };
        if shadow {
            layer.add_css_class("line-wallpaper-text-shadow");
        } else {
            layer.remove_css_class("line-wallpaper-text-shadow");
        }
        if enabled {
            layer.add_css_class("line-wallpaper-active");
        } else {
            layer.remove_css_class("line-wallpaper-active");
        }
        layer.imp().image.replace(None);
        layer.queue_draw();
        true
    });
}
pub(super) fn refresh() {
    let manager = libadwaita::StyleManager::default();
    let job = STATE.with_borrow_mut(|state| {
        state.active = if manager.is_high_contrast() {
            Background::Default
        } else {
            state.backgrounds.variant(manager.is_dark()).clone()
        };
        let asset = match &state.active {
            Background::Image { asset, .. } => Some(asset.clone()),
            _ => None,
        };
        if asset != state.requested {
            state.requested = asset.clone();
            state.texture = None;
            state.generation += 1;
        }
        let job = if !state.loading && state.texture.is_none() {
            asset.map(|asset| {
                state.loading = true;
                (state.generation, state.data_dir.clone(), asset)
            })
        } else {
            None
        };
        redraw(state);
        job
    });
    if let Some((generation, data_dir, asset)) = job {
        let (send, receive) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = send.send_blocking(crate::theme::backgrounds::load(&data_dir, &asset));
        });
        glib::spawn_future_local(async move {
            let Ok(result) = receive.recv().await else {
                return;
            };
            let stale = STATE.with_borrow_mut(|state| {
                state.loading = false;
                if state.generation != generation {
                    return true;
                }
                match result {
                    Ok(decoded) => {
                        #[cfg(target_endian = "little")]
                        let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
                        #[cfg(target_endian = "big")]
                        let format = gdk::MemoryFormat::A8r8g8b8Premultiplied;
                        state.texture = Some(
                            gdk::MemoryTexture::new(
                                decoded.width as i32,
                                decoded.height as i32,
                                format,
                                &glib::Bytes::from_owned(decoded.pixels),
                                decoded.width as usize * 4,
                            )
                            .upcast(),
                        );
                    }
                    Err(error) => {
                        tracing::warn!(%error, "wallpaper unavailable; using built-in background")
                    }
                }
                redraw(state);
                false
            });
            if stale {
                refresh();
            }
        });
    }
}
/// Draw the wallpaper in the content's allocation. Panel bounds affect painting only.
pub fn backdrop(content: &impl IsA<gtk::Widget>, panels: &[(&gtk::Widget, f32)]) -> Wallpaper {
    let layer = glib::Object::builder::<Wallpaper>()
        .property("hexpand", true)
        .property("vexpand", true)
        .build();
    content.as_ref().set_parent(&layer);
    layer.imp().panels.replace(
        panels
            .iter()
            .map(|(widget, radius)| (widget.downgrade(), *radius))
            .collect(),
    );
    STATE.with_borrow_mut(|state| {
        state.layers.push(layer.downgrade());
        redraw(state);
    });
    layer
}

fn draw(widget: &Wallpaper, snapshot: &gtk::Snapshot) {
    let width = widget.width() as f32;
    let height = widget.height() as f32;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let bounds = graphene::Rect::new(0.0, 0.0, width, height);
    STATE.with_borrow(|state| match &state.active {
        Background::Default => {}
        Background::Solid { color } => {
            snapshot.append_color(&gdk::RGBA::parse(color.css()).unwrap(), &bounds);
        }
        Background::Image { fit, dim, blur, .. } => {
            let Some(texture) = &state.texture else {
                return;
            };
            let mut image = widget.imp().image.borrow_mut();
            if image.as_ref().is_none_or(|image| image.bounds != bounds) {
                let radius = f32::from(*blur);
                let source = image_node(texture, bounds, *fit, radius);
                let blurred = (*blur > 0).then(|| gsk::BlurNode::new(&source, radius));
                *image = Some(Image {
                    bounds,
                    sharp: gsk::ClipNode::new(source, &bounds).upcast(),
                    blurred,
                });
            }
            let image = image.as_ref().unwrap();
            if let Some(blurred) = &image.blurred
                && let Some(mask) = panel_mask(widget)
            {
                // Replace the image behind panels, including where its pixels have alpha.
                snapshot.push_clip(&bounds);
                snapshot.append_node(gsk::MaskNode::new(
                    &image.sharp,
                    &mask,
                    gsk::MaskMode::InvertedAlpha,
                ));
                snapshot.append_node(gsk::MaskNode::new(blurred, &mask, gsk::MaskMode::Alpha));
                snapshot.pop();
            } else {
                snapshot.append_node(&image.sharp);
            }
            if *dim > 0 {
                snapshot.append_color(
                    &gdk::RGBA::new(0.0, 0.0, 0.0, f32::from(*dim) / 100.0),
                    &bounds,
                );
            }
        }
    });
}

fn image_node(
    texture: &gdk::Texture,
    bounds: graphene::Rect,
    fit: Fit,
    radius: f32,
) -> gsk::RenderNode {
    let iw = texture.width() as f32;
    let ih = texture.height() as f32;
    let mut expanded = bounds;
    // Sample past the viewport edge where the fitted image or repeating tile extends.
    expanded.inset(-3.0 * radius, -3.0 * radius);
    if fit == Fit::Tile {
        let tile = graphene::Rect::new(0.0, 0.0, iw, ih);
        let source = gsk::TextureNode::new(texture, &tile);
        return gsk::RepeatNode::new(&expanded, source, Some(&tile)).upcast();
    }
    let width = bounds.width();
    let height = bounds.height();
    let scale = if fit == Fit::Contain {
        (width / iw).min(height / ih)
    } else {
        (width / iw).max(height / ih)
    };
    let fitted = graphene::Rect::new(
        (width - iw * scale) / 2.0,
        (height - ih * scale) / 2.0,
        iw * scale,
        ih * scale,
    );
    gsk::ClipNode::new(gsk::TextureNode::new(texture, &fitted), &expanded).upcast()
}

fn panel_mask(widget: &Wallpaper) -> Option<gsk::RenderNode> {
    let mask = gtk::Snapshot::new();
    for (panel, radius) in widget.imp().panels.borrow().iter() {
        let Some(panel) = panel.upgrade().filter(gtk::Widget::is_mapped) else {
            continue;
        };
        let Some(bounds) = panel.compute_bounds(widget) else {
            continue;
        };
        // Revealers can allocate their child beyond the visible edge during a slide.
        let clip = panel
            .parent()
            .filter(|parent| parent.is::<gtk::Revealer>())
            .and_then(|parent| parent.compute_bounds(widget));
        if let Some(clip) = clip {
            mask.push_clip(&clip);
        }
        append_mask(&mask, bounds, *radius);
        if clip.is_some() {
            mask.pop();
        }
    }
    if let Some(scroll) = widget
        .imp()
        .message_scroll
        .upgrade()
        .filter(gtk::ScrolledWindow::is_mapped)
        && let Some(bounds) = scroll.compute_bounds(widget)
        && let Some(list) = scroll.child()
        && let Some(list_bounds) = list.compute_bounds(widget)
        && let Some(clip) = bounds.intersection(&list_bounds)
    {
        mask.push_clip(&clip);
        // The ListView only parents rows around the viewport.
        append_list_masks(&mask, widget, &list);
        mask.pop();
    }
    mask.to_node()
}

fn append_mask(mask: &gtk::Snapshot, bounds: graphene::Rect, radius: f32) {
    if radius > 0.0 {
        mask.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, radius));
    }
    mask.append_color(&gdk::RGBA::WHITE, &bounds);
    if radius > 0.0 {
        mask.pop();
    }
}

/// Mask the message bubbles and history notices inside the list.
fn append_list_masks(mask: &gtk::Snapshot, backdrop: &Wallpaper, widget: &gtk::Widget) {
    if !widget.is_mapped() {
        return;
    }
    let radius = if widget.has_css_class("line-history-notice") {
        Some(18.0)
    } else if widget.has_css_class("line-bubble-in") || widget.has_css_class("line-bubble-out") {
        Some(16.0)
    } else {
        None
    };
    if let Some(radius) = radius {
        if let Some(bounds) = widget.compute_bounds(backdrop) {
            append_mask(mask, bounds, radius);
        }
        return;
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        append_list_masks(mask, backdrop, &widget);
    }
}

#[cfg(test)]
pub(in crate::ui) fn active() -> Background {
    STATE.with_borrow(|state| state.active.clone())
}
#[cfg(test)]
pub(in crate::ui) fn loaded() -> bool {
    STATE.with_borrow(|state| state.texture.is_some())
}
