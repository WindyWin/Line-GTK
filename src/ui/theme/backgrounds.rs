//! Viewport-anchored decoration. No message row owns or measures this layer.
use crate::theme::{Background, Backgrounds, Fit};
use gtk::prelude::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct State {
    data_dir: PathBuf,
    backgrounds: Backgrounds,
    active: Background,
    requested: Option<String>,
    surface: Option<cairo::ImageSurface>,
    generation: u64,
    loading: bool,
    layers: Vec<glib::WeakRef<gtk::DrawingArea>>,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

pub fn configure(data_dir: &Path) {
    STATE.with_borrow_mut(|state| {
        if state.data_dir != data_dir {
            state.data_dir = data_dir.into();
            state.requested = None;
            state.surface = None;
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
        Background::Image { .. } => state.surface.is_some(),
    };
    let shadow = enabled
        && state
            .backgrounds
            .text_shadow(libadwaita::StyleManager::default().is_dark());
    state.layers.retain(|weak| {
        let Some(layer) = weak.upgrade() else {
            return false;
        };
        if let Some(viewport) = layer.parent() {
            if shadow {
                viewport.add_css_class("line-wallpaper-text-shadow");
            } else {
                viewport.remove_css_class("line-wallpaper-text-shadow");
            }
            if enabled {
                viewport.add_css_class("line-wallpaper-active");
            } else {
                viewport.remove_css_class("line-wallpaper-active");
            }
        }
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
            state.surface = None;
            state.generation += 1;
        }
        let job = if !state.loading && state.surface.is_none() {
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
                        state.surface = cairo::ImageSurface::create_for_data(
                            decoded.pixels,
                            cairo::Format::ARgb32,
                            decoded.width as i32,
                            decoded.height as i32,
                            decoded.width as i32 * 4,
                        )
                        .ok();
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
/// The stack remains the sole measured overlay. The zero-minimum drawing area is
/// the main child, which GTK snapshots first; it never receives input or focus.
pub fn viewport(stack: &gtk::Stack) -> gtk::Overlay {
    let layer = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .can_target(false)
        .focusable(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    layer.set_widget_name("chat-wallpaper");
    layer.set_draw_func(|_, context, width, height| {
        STATE.with_borrow(|state| match &state.active {
            Background::Default => {}
            Background::Solid { color } => {
                let rgba = gtk::gdk::RGBA::parse(color.css()).unwrap();
                context.set_source_rgb(
                    f64::from(rgba.red()),
                    f64::from(rgba.green()),
                    f64::from(rgba.blue()),
                );
                let _ = context.paint();
            }
            Background::Image { fit, dim, .. } => {
                let Some(surface) = &state.surface else {
                    return;
                };
                draw_image(context, surface, width as f64, height as f64, *fit);
                context.set_source_rgba(0.0, 0.0, 0.0, f64::from(*dim) / 100.0);
                let _ = context.paint();
            }
        });
    });
    let overlay = gtk::Overlay::builder()
        .child(&layer)
        .hexpand(true)
        .vexpand(true)
        .build();
    overlay.set_widget_name("chat-wallpaper-viewport");
    overlay.add_overlay(stack);
    overlay.set_measure_overlay(stack, true);
    overlay.set_clip_overlay(stack, true);
    STATE.with_borrow_mut(|state| {
        state.layers.push(layer.downgrade());
        redraw(state);
    });
    overlay
}
fn draw_image(
    context: &cairo::Context,
    surface: &cairo::ImageSurface,
    width: f64,
    height: f64,
    fit: Fit,
) {
    let iw = surface.width() as f64;
    let ih = surface.height() as f64;
    let _ = context.save();
    if fit == Fit::Tile {
        let pattern = cairo::SurfacePattern::create(surface);
        pattern.set_extend(cairo::Extend::Repeat);
        let _ = context.set_source(&pattern);
        let _ = context.paint();
    } else {
        let scale = if fit == Fit::Contain {
            (width / iw).min(height / ih)
        } else {
            (width / iw).max(height / ih)
        };
        context.translate((width - iw * scale) / 2.0, (height - ih * scale) / 2.0);
        context.scale(scale, scale);
        let _ = context.set_source_surface(surface, 0.0, 0.0);
        context.rectangle(0.0, 0.0, iw, ih);
        let _ = context.fill();
    }
    let _ = context.restore();
}

#[cfg(test)]
pub(in crate::ui) fn active() -> Background {
    STATE.with_borrow(|state| state.active.clone())
}
#[cfg(test)]
pub(in crate::ui) fn loaded() -> bool {
    STATE.with_borrow(|state| state.surface.is_some())
}
