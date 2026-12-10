//! Weak live bindings keep control identity, action, tooltip and accessibility intact.
use crate::theme::icons::{Icons, Key, Rendering};
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static LOAD_GENERATION: AtomicU64 = AtomicU64::new(0);
mod symbolic {
    use gtk::{gdk, prelude::*, subclass::prelude::*};
    use std::cell::OnceCell;
    #[derive(Default)]
    pub struct Icon {
        pub texture: OnceCell<gdk::Texture>,
        pub mask: OnceCell<cairo::ImageSurface>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Icon {
        const NAME: &'static str = "LineThemeSymbolicIcon";
        type Type = super::SymbolicIcon;
        type Interfaces = (gdk::Paintable, gtk::SymbolicPaintable);
    }
    impl ObjectImpl for Icon {}
    impl PaintableImpl for Icon {
        fn intrinsic_width(&self) -> i32 {
            self.texture.get().unwrap().width()
        }
        fn intrinsic_height(&self) -> i32 {
            self.texture.get().unwrap().height()
        }
        fn intrinsic_aspect_ratio(&self) -> f64 {
            f64::from(self.intrinsic_width()) / f64::from(self.intrinsic_height())
        }
        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
        }
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            self.snapshot_symbolic(snapshot, width, height, &[gdk::RGBA::BLACK]);
        }
    }
    impl SymbolicPaintableImpl for Icon {
        fn snapshot_symbolic(
            &self,
            snapshot: &gdk::Snapshot,
            width: f64,
            height: f64,
            colors: &[gdk::RGBA],
        ) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            let color = colors.first().copied().unwrap_or(gdk::RGBA::BLACK);
            let context = snapshot.append_cairo(&gtk::graphene::Rect::new(
                0.,
                0.,
                width as f32,
                height as f32,
            ));
            context.scale(
                width / f64::from(self.intrinsic_width()),
                height / f64::from(self.intrinsic_height()),
            );
            context.set_source_rgba(
                f64::from(color.red()),
                f64::from(color.green()),
                f64::from(color.blue()),
                f64::from(color.alpha()),
            );
            let _ = context.mask_surface(self.mask.get().unwrap(), 0., 0.);
        }
    }
}
glib::wrapper! { pub struct SymbolicIcon(ObjectSubclass<symbolic::Icon>) @implements gtk::gdk::Paintable, gtk::SymbolicPaintable; }
fn paintables(image: image::RgbaImage) -> (gtk::gdk::Paintable, gtk::gdk::Paintable) {
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    let texture = gtk::gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels.clone()),
        width as usize * 4,
    );
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        pixel.copy_from_slice(&(u32::from(alpha) << 24).to_ne_bytes());
    }
    let mask = cairo::ImageSurface::create_for_data(
        pixels,
        cairo::Format::ARgb32,
        width as i32,
        height as i32,
        width as i32 * 4,
    )
    .unwrap();
    let symbolic: SymbolicIcon = glib::Object::new();
    symbolic
        .imp()
        .texture
        .set(texture.clone().upcast())
        .unwrap();
    symbolic.imp().mask.set(mask).unwrap();
    (symbolic.upcast(), texture.upcast())
}
#[derive(Clone)]
enum Target {
    Button(glib::WeakRef<gtk::Button>),
    Image(glib::WeakRef<gtk::Image>),
}
struct Binding {
    target: Target,
    key: Key,
}
impl Binding {
    fn alive(&self) -> bool {
        match &self.target {
            Target::Button(weak) => weak.upgrade().is_some(),
            Target::Image(weak) => weak.upgrade().is_some(),
        }
    }
}
#[derive(Default)]
struct State {
    data_dir: PathBuf,
    generation: u64,
    assets: BTreeMap<Key, gtk::gdk::Paintable>,
    bindings: Vec<Binding>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}
pub fn configure(data_dir: &Path) {
    STATE.with_borrow_mut(|state| {
        if state.data_dir != data_dir {
            state.data_dir = data_dir.into();
            state.assets.clear();
            state.generation = LOAD_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        }
    });
}
pub fn apply(icons: &Icons) {
    let (generation, data_dir) = STATE.with_borrow_mut(|state| {
        state.generation = LOAD_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        state.assets.clear();
        refresh(state);
        (state.generation, state.data_dir.clone())
    });
    if icons.0.is_empty() {
        return;
    }
    let icons = icons.clone();
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let mut decoded = Vec::new();
        for (key, entry) in icons.0 {
            if LOAD_GENERATION.load(Ordering::Acquire) != generation {
                return;
            }
            match crate::theme::icons::load(&data_dir, &entry.asset) {
                Ok(image) => decoded.push((key, entry.rendering, image)),
                Err(error) => {
                    tracing::warn!(%error, icon = key.name(), "custom icon unavailable; using built-in");
                }
            }
        }
        let _ = send.send_blocking(decoded);
    });
    glib::spawn_future_local(async move {
        let Ok(decoded) = receive.recv().await else {
            return;
        };
        STATE.with_borrow_mut(|state| {
            if state.generation != generation {
                return;
            }
            for (key, rendering, image) in decoded {
                let (symbolic, color) = paintables(image);
                state.assets.insert(
                    key,
                    if rendering == Rendering::Symbolic {
                        symbolic
                    } else {
                        color
                    },
                );
            }
            refresh(state);
        });
    });
}
fn refresh(state: &mut State) {
    state
        .bindings
        .retain(|binding| render(binding, state.assets.get(&binding.key)));
}
fn render(binding: &Binding, paintable: Option<&gtk::gdk::Paintable>) -> bool {
    let image = match &binding.target {
        Target::Button(weak) => {
            let Some(button) = weak.upgrade() else {
                return false;
            };
            if paintable.is_none() {
                let fallback = binding.key.fallback();
                if !button
                    .child()
                    .and_downcast::<gtk::Image>()
                    .is_some_and(|image| image.icon_name().as_deref() == Some(fallback))
                {
                    // GTK may cache the Button's requested name even after its Image
                    // was changed to a paintable; clear it before restoring that name.
                    button.set_icon_name("");
                    button.set_icon_name(fallback);
                }
                return true;
            }
            if let Some(image) = button.child().and_downcast::<gtk::Image>() {
                image
            } else {
                let image = gtk::Image::new();
                button.set_child(Some(&image));
                image
            }
        }
        Target::Image(weak) => {
            let Some(image) = weak.upgrade() else {
                return false;
            };
            image
        }
    };
    if let Some(paintable) = paintable {
        image.set_paintable(Some(paintable));
    } else {
        image.set_icon_name(Some(binding.key.fallback()));
    }
    image.set_accessible_role(gtk::AccessibleRole::Presentation);
    true
}
pub fn button(button: &gtk::Button, key: Key) {
    // An explicit control name survives replacing an icon-only child. Theme
    // refreshes never change it; dynamic state changes bind the new action here.
    button.update_property(&[gtk::accessible::Property::Label(&crate::i18n::t(&format!(
        "icon_{}",
        key.name()
    )))]);
    bind(Target::Button(button.downgrade()), key);
}
pub fn image(image: &gtk::Image, key: Key) {
    bind(Target::Image(image.downgrade()), key);
}
fn bind(target: Target, key: Key) {
    STATE.with_borrow_mut(|state| {
        state.bindings.retain(|binding| {
            binding.alive()
                && !match (&binding.target, &target) {
                    (Target::Button(old), Target::Button(new)) => old == new,
                    (Target::Image(old), Target::Image(new)) => old == new,
                    _ => false,
                }
        });
        let binding = Binding { target, key };
        render(&binding, state.assets.get(&key));
        state.bindings.push(binding);
    });
}
/// Stop observing a control that has switched from an icon to text content.
pub fn forget_button(button: &gtk::Button) {
    STATE.with_borrow_mut(|state| {
        state.bindings.retain(|binding| {
            let same = match &binding.target {
                Target::Button(weak) => weak.upgrade().as_ref() == Some(button),
                Target::Image(_) => false,
            };
            binding.alive() && !same
        });
    });
}
/// Bind the image inside a labeled Adwaita button or menu without replacing its content.
pub fn content(widget: &impl IsA<gtk::Widget>, key: Key) {
    if let Some(image) = find_image(widget.as_ref()) {
        self::image(&image, key);
    }
}
fn find_image(widget: &gtk::Widget) -> Option<gtk::Image> {
    if let Some(image) = widget.downcast_ref::<gtk::Image>() {
        return Some(image.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_image(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
pub fn key_for_fallback(name: &str) -> Option<Key> {
    Key::ALL.iter().copied().find(|key| key.fallback() == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an isolated GTK display"]
    fn fixture_custom_icons_symbolic_tint_and_weak_bindings() {
        libadwaita::init().unwrap();
        let source = image::RgbaImage::from_pixel(24, 12, image::Rgba([220, 10, 30, 255]));
        let (symbolic, color) = paintables(source);
        assert_eq!(symbolic.intrinsic_width(), 24);
        assert_eq!(symbolic.intrinsic_height(), 12);
        let snapshot = gtk::Snapshot::new();
        symbolic
            .downcast_ref::<gtk::SymbolicPaintable>()
            .unwrap()
            .snapshot_symbolic(&snapshot, 24., 12., &[gtk::gdk::RGBA::GREEN]);
        let renderer = gtk::gsk::CairoRenderer::new();
        renderer.realize(None::<&gtk::gdk::Surface>).unwrap();
        let texture = renderer.render_texture(snapshot.to_node().unwrap(), None);
        let mut pixels = vec![0; 24 * 12 * 4];
        texture.download(&mut pixels, 24 * 4);
        // Texture downloads are native-endian ARGB32. The red source becomes green.
        assert_eq!(
            u32::from_ne_bytes(pixels[..4].try_into().unwrap()),
            0xff00ff00
        );
        let snapshot = gtk::Snapshot::new();
        color.snapshot(&snapshot, 24., 12.);
        let texture = renderer.render_texture(snapshot.to_node().unwrap(), None);
        texture.download(&mut pixels, 24 * 4);
        assert_eq!(
            u32::from_ne_bytes(pixels[..4].try_into().unwrap()),
            0xffdc0a1e
        );
        renderer.unrealize();
        let live = gtk::Button::from_icon_name(Key::Play.fallback());
        button(&live, Key::Play);
        for _ in 0..200 {
            let dead = gtk::Image::new();
            image(&dead, Key::Send);
        }
        let survivor = gtk::Image::new();
        image(&survivor, Key::Send);
        assert_eq!(STATE.with_borrow(|state| state.bindings.len()), 2);
        let target = Target::Button(live.downgrade());
        let binding = Binding {
            target,
            key: Key::Play,
        };
        render(&binding, Some(&symbolic));
        assert_eq!(
            live.child()
                .and_downcast::<gtk::Image>()
                .unwrap()
                .storage_type(),
            gtk::ImageType::Paintable
        );
        render(&binding, None);
        let fallback = live.child().and_downcast::<gtk::Image>().unwrap();
        assert_eq!(fallback.storage_type(), gtk::ImageType::IconName);
        assert_eq!(fallback.icon_name().as_deref(), Some(Key::Play.fallback()));
        forget_button(&live);
        live.set_label("Clear search");
        apply(&Icons::default());
        assert_eq!(live.label().as_deref(), Some("Clear search"));
        assert!(live.child().is_some_and(|child| child.is::<gtk::Label>()));
    }
}
