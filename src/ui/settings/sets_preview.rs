//! Miniature of a set in both variants, painted from the set's own data so
//! several different themes can be compared without applying any of them.
use crate::i18n;
use crate::theme::sets::{Font, Look, ThemeSet};
use crate::theme::{Background, Color, Fit, Palette, Role, backgrounds, icons};
use gtk::prelude::*;
use std::{cell::RefCell, path::Path, rc::Rc};

const HEIGHT: i32 = 104;
const THUMBNAIL: u32 = 360;

#[derive(Default)]
struct Art {
    wallpapers: [Option<cairo::ImageSurface>; 2],
    send: [Option<cairo::ImageSurface>; 2],
}

/// Adwaita's stock colors, standing in for roles the set leaves to the desktop.
fn stock(palette: &Palette, role: Role, dark: bool) -> Color {
    if let Some(color) = palette.get(role) {
        return color;
    }
    let hex = |value| Color::parse(value).unwrap();
    let pick = |light, night| hex(if dark { night } else { light });
    let of = |role| stock(palette, role, dark);
    match role {
        Role::Accent | Role::Selection | Role::Focus => hex("#3584e4"),
        Role::OnAccent | Role::OnSelection => hex("#ffffff"),
        Role::Window | Role::Conversation => pick("#fafafb", "#222226"),
        Role::Sidebar | Role::Header => pick("#ebebed", "#2e2e32"),
        Role::Incoming => pick("#ffffff", "#38383c"),
        Role::Outgoing => of(Role::Window).mix(of(Role::Accent), 0.19),
        Role::Text | Role::OnIncoming | Role::OnOutgoing | Role::OnActiveRow => {
            pick("#323237", "#ffffff")
        }
        Role::Secondary => of(Role::Window).mix(of(Role::Text), 0.76),
        Role::Border => of(Role::Window).mix(of(Role::Text), 0.15),
        Role::ActiveRow => of(Role::Sidebar).mix(of(Role::Accent), 0.28),
        Role::Link => pick("#0461be", "#81d0ff"),
        Role::Error => pick("#c30000", "#ff938c"),
        Role::Success => pick("#007c3d", "#78e9ab"),
    }
}
fn source(context: &cairo::Context, color: Color) {
    let rgba = gtk::gdk::RGBA::parse(color.css()).unwrap();
    context.set_source_rgb(
        f64::from(rgba.red()),
        f64::from(rgba.green()),
        f64::from(rgba.blue()),
    );
}
fn rounded(context: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    context.new_sub_path();
    context.arc(x + width - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    context.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        FRAC_PI_2,
    );
    context.arc(x + radius, y + height - radius, radius, FRAC_PI_2, PI);
    context.arc(x + radius, y + radius, radius, PI, 3.0 * FRAC_PI_2);
    context.close_path();
}
fn fill(context: &cairo::Context, color: Color, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    source(context, color);
    rounded(context, x, y, w, h, radius);
    let _ = context.fill();
}

fn variant(context: &cairo::Context, look: &Look, art: &Art, dark: bool, width: f64) {
    let palette = look.colors.variant(dark);
    let color = |role| stock(palette, role, dark);
    let height = f64::from(HEIGHT);
    let sidebar = (width * 0.28).round();
    let header = 18.0;
    let _ = context.save();
    rounded(context, 0.0, 0.0, width, height, 8.0);
    context.clip();
    source(context, color(Role::Conversation));
    let _ = context.paint();
    let has_wallpaper = match look.backgrounds.variant(dark) {
        Background::Default => false,
        Background::Solid { color } => {
            source(context, *color);
            let _ = context.paint();
            true
        }
        Background::Image { fit, dim, .. } => match &art.wallpapers[usize::from(dark)] {
            Some(image) => {
                let _ = context.save();
                wallpaper(context, image, width, height, *fit);
                context.set_source_rgba(0.0, 0.0, 0.0, f64::from(*dim) / 100.0);
                let _ = context.paint();
                let _ = context.restore();
                true
            }
            None => false,
        },
    };
    let panel = |role, x, y, w, h, radius| {
        let _ = context.save();
        rounded(context, x, y, w, h, radius);
        context.clip();
        source(context, color(role));
        let _ = context.paint_with_alpha(if has_wallpaper { 0.82 } else { 1.0 });
        let _ = context.restore();
    };
    panel(Role::Sidebar, 0.0, 0.0, sidebar, height, 0.0);
    panel(Role::Header, sidebar, 0.0, width - sidebar, header, 0.0);
    fill(
        context,
        color(Role::ActiveRow),
        4.0,
        22.0,
        sidebar - 8.0,
        14.0,
        4.0,
    );
    fill(
        context,
        color(Role::OnActiveRow),
        8.0,
        27.0,
        sidebar * 0.5,
        4.0,
        2.0,
    );
    for row in [46.0, 64.0] {
        fill(
            context,
            color(Role::Secondary),
            8.0,
            row,
            sidebar * 0.45,
            4.0,
            2.0,
        );
    }
    fill(
        context,
        color(Role::Text),
        sidebar + 8.0,
        7.0,
        width * 0.2,
        4.0,
        2.0,
    );

    let family = match &look.font {
        Font::Installed { family } => family.as_str(),
        _ => "sans-serif",
    };
    context.select_font_face(family, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    context.set_font_size(12.0);
    let bubble = (width - sidebar) * 0.58;
    // Cairo's simple text API has no per-glyph fallback, so keep samples Latin.
    let text = |x: f64, y: f64, role, value: &str| {
        source(context, color(role));
        context.move_to(x, y);
        let _ = context.show_text(value);
    };
    fill(
        context,
        color(Role::Incoming),
        sidebar + 6.0,
        28.0,
        bubble,
        22.0,
        9.0,
    );
    text(sidebar + 14.0, 43.0, Role::OnIncoming, "Aa");
    let x = width - bubble - 6.0;
    fill(context, color(Role::Outgoing), x, 56.0, bubble, 22.0, 9.0);
    text(x + 8.0, 71.0, Role::OnOutgoing, "Abc");

    let button = 16.0;
    panel(
        Role::Window,
        sidebar + 6.0,
        height - 20.0,
        width - sidebar - 30.0,
        15.0,
        6.0,
    );
    let (x, y) = (width - button - 4.0, height - 21.0);
    fill(context, color(Role::Accent), x, y, button, button, 8.0);
    if let Some(icon) = &art.send[usize::from(dark)] {
        let scale = (button - 4.0) / f64::from(icon.width().max(icon.height()));
        let _ = context.save();
        context.translate(x + 2.0, y + 2.0);
        context.scale(scale, scale);
        let _ = context.set_source_surface(icon, 0.0, 0.0);
        let _ = context.paint();
        let _ = context.restore();
    }
    let _ = context.restore();
    source(context, color(Role::Border));
    context.set_line_width(1.0);
    rounded(context, 0.5, 0.5, width - 1.0, height - 1.0, 8.0);
    let _ = context.stroke();
}
fn wallpaper(
    context: &cairo::Context,
    image: &cairo::ImageSurface,
    width: f64,
    height: f64,
    fit: Fit,
) {
    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
    if fit == Fit::Tile {
        // Roughly the proportion the tile has in a full-size conversation.
        context.scale(0.5, 0.5);
        let pattern = cairo::SurfacePattern::create(image);
        pattern.set_extend(cairo::Extend::Repeat);
        let _ = context.set_source(&pattern);
    } else {
        let scale = if fit == Fit::Contain {
            (width / iw).min(height / ih)
        } else {
            (width / iw).max(height / ih)
        };
        context.translate((width - iw * scale) / 2.0, (height - ih * scale) / 2.0);
        context.scale(scale, scale);
        let _ = context.set_source_surface(image, 0.0, 0.0);
    }
    let _ = context.paint();
}

struct Pixels {
    width: i32,
    height: i32,
    argb: Vec<u8>,
}
impl Pixels {
    fn surface(self) -> Option<cairo::ImageSurface> {
        cairo::ImageSurface::create_for_data(
            self.argb,
            cairo::Format::ARgb32,
            self.width,
            self.height,
            self.width * 4,
        )
        .ok()
    }
}
fn thumbnail(data_dir: &Path, asset: &str) -> Option<Pixels> {
    let decoded = backgrounds::load(data_dir, asset).ok()?;
    let image = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.pixels)?;
    let edge = decoded.width.max(decoded.height);
    let image = if edge > THUMBNAIL {
        // Channel order is irrelevant to resizing, so ARGB passes through.
        let side = |v: u32| (u64::from(v) * u64::from(THUMBNAIL) / u64::from(edge)).max(1) as u32;
        image::imageops::thumbnail(&image, side(decoded.width), side(decoded.height))
    } else {
        image
    };
    Some(Pixels {
        width: image.width() as i32,
        height: image.height() as i32,
        argb: image.into_raw(),
    })
}
/// The custom send icon, tinted like the live button when it is symbolic.
fn send_icon(data_dir: &Path, look: &Look, dark: bool) -> Option<Pixels> {
    let entry = look.icons.0.get(&icons::Key::Send)?;
    let image = icons::load(data_dir, &entry.asset).ok()?;
    let symbolic = entry.rendering == icons::Rendering::Symbolic;
    let color = stock(look.colors.variant(dark), Role::OnAccent, dark);
    let tint = gtk::gdk::RGBA::parse(color.css()).unwrap();
    let mut argb = Vec::with_capacity(image.len());
    for pixel in image.pixels() {
        let a = u32::from(pixel[3]);
        let rgb = if symbolic {
            [tint.red(), tint.green(), tint.blue()].map(|c| (c * 255.0).round() as u32)
        } else {
            [pixel[0], pixel[1], pixel[2]].map(u32::from)
        };
        let [r, g, b] = rgb.map(|c| (c * a + 127) / 255);
        argb.extend_from_slice(&((a << 24) | (r << 16) | (g << 8) | b).to_ne_bytes());
    }
    Some(Pixels {
        width: image.width() as i32,
        height: image.height() as i32,
        argb,
    })
}

/// Light on the left, dark on the right.
pub(super) fn new(data_dir: &Path, set: &ThemeSet) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(HEIGHT)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Img)
        .build();
    area.update_property(&[gtk::accessible::Property::Label(&i18n::tf(
        "sets_preview",
        &[("name", &set.name)],
    ))]);
    let art = Rc::new(RefCell::new(Art::default()));
    {
        let look = set.look.clone();
        let art = art.clone();
        area.set_draw_func(move |_, context, width, _| {
            let gap = 8.0;
            let half = (f64::from(width) - gap) / 2.0;
            for (index, dark) in [false, true].into_iter().enumerate() {
                let _ = context.save();
                context.translate(index as f64 * (half + gap), 0.0);
                variant(context, &look, &art.borrow(), dark, half);
                let _ = context.restore();
            }
        });
    }
    if set.look.wallpapers().next().is_some() || set.look.icons.0.contains_key(&icons::Key::Send) {
        let (data_dir, look) = (data_dir.to_path_buf(), set.look.clone());
        let weak = area.downgrade();
        glib::spawn_future_local(async move {
            let loaded = gtk::gio::spawn_blocking(move || {
                let wallpapers = [false, true].map(|dark| match look.backgrounds.variant(dark) {
                    Background::Image { asset, .. } => thumbnail(&data_dir, asset),
                    _ => None,
                });
                let send = [false, true].map(|dark| send_icon(&data_dir, &look, dark));
                (wallpapers, send)
            })
            .await;
            let (Ok((wallpapers, send)), Some(area)) = (loaded, weak.upgrade()) else {
                return;
            };
            *art.borrow_mut() = Art {
                wallpapers: wallpapers.map(|pixels| pixels.and_then(Pixels::surface)),
                send: send.map(|pixels| pixels.and_then(Pixels::surface)),
            };
            area.queue_draw();
        });
    }
    area
}
