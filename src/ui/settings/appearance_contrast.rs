use crate::i18n;
use crate::theme::{Color, CustomColors, Palette, Role};
use gtk::prelude::*;

pub(super) fn from_rgba(rgba: gtk::gdk::RGBA) -> Color {
    Color::parse(&format!(
        "#{:02x}{:02x}{:02x}",
        (rgba.red() * 255.0).round() as u8,
        (rgba.green() * 255.0).round() as u8,
        (rgba.blue() * 255.0).round() as u8
    ))
    .unwrap()
}
#[allow(deprecated)] // Supported on GTK 4.14; no replacement resolves named Adwaita colors.
pub(super) fn resolved(widget: &impl IsA<gtk::Widget>, palette: &Palette, role: Role) -> Color {
    if let Some(color) = palette.get(role) {
        return color;
    }
    let name = match role {
        Role::Accent | Role::Selection => "accent_bg_color",
        Role::OnAccent | Role::OnSelection => "accent_fg_color",
        Role::Header => "headerbar_bg_color",
        Role::Incoming => "card_bg_color",
        Role::OnIncoming => "card_fg_color",
        Role::Text | Role::OnOutgoing => "window_fg_color",
        Role::Focus | Role::Link => "accent_color",
        Role::Error => "error_color",
        Role::Success => "success_color",
        Role::Border => "borders",
        _ => "window_bg_color",
    };
    let context = widget.style_context();
    let get = |name| from_rgba(context.lookup_color(name).unwrap_or(gtk::gdk::RGBA::BLACK));
    match role {
        Role::Outgoing => get("window_bg_color").mix(get("accent_bg_color"), 0.19),
        Role::Secondary => get("window_bg_color").mix(get("window_fg_color"), 0.76),
        Role::Sidebar => get("window_bg_color"), // 96% over the same built-in window surface.
        Role::ActiveRow => resolved(widget, palette, Role::Sidebar)
            .mix(resolved(widget, palette, Role::Accent), 0.28),
        Role::OnActiveRow => resolved(widget, palette, Role::Text),
        _ => get(name),
    }
}
pub(super) fn feedback(
    window: &impl IsA<gtk::Widget>,
    colors: &CustomColors,
    dark: bool,
) -> String {
    let manager = libadwaita::StyleManager::default();
    if manager.is_high_contrast() {
        return i18n::t("colors_high_contrast");
    }
    if manager.is_dark() != dark {
        return i18n::t("colors_inactive_contrast");
    }
    let palette = colors.variant(dark);
    let pairs = [
        (Role::Text, Role::Window),
        (Role::Text, Role::Sidebar),
        (Role::Text, Role::Header),
        (Role::Text, Role::Conversation),
        (Role::Secondary, Role::Window),
        (Role::Secondary, Role::Sidebar),
        (Role::Secondary, Role::Header),
        (Role::Secondary, Role::Conversation),
        (Role::OnAccent, Role::Accent),
        (Role::OnIncoming, Role::Incoming),
        (Role::OnOutgoing, Role::Outgoing),
        (Role::OnSelection, Role::Selection),
        (Role::OnActiveRow, Role::ActiveRow),
        (Role::Link, Role::Conversation),
        (Role::Link, Role::Window),
        (Role::Link, Role::Header),
        (Role::Error, Role::Window),
        (Role::Success, Role::Window),
        (Role::Focus, Role::Window),
        (Role::Focus, Role::Sidebar),
        (Role::Focus, Role::Conversation),
    ];
    pairs
        .into_iter()
        .map(|(foreground, background)| {
            let foreground_color = resolved(window, palette, foreground);
            let ratio = if background == Role::Conversation && palette.conversation.is_none() {
                let builtin = Palette::default();
                let base = resolved(window, &builtin, Role::Window);
                foreground_color.gradient_contrast(
                    base,
                    base.mix(resolved(window, &builtin, Role::Accent), 0.08),
                )
            } else {
                foreground_color.contrast(resolved(window, palette, background))
            };
            let target = if foreground == Role::Focus { 3.0 } else { 4.5 };
            format!(
                "{} / {}: {:.2}:1 · {}",
                i18n::t(&format!("color_{}", foreground.key())),
                i18n::t(&format!("color_{}", background.key())),
                ratio,
                i18n::t(if ratio >= target {
                    "colors_contrast_pass"
                } else {
                    "colors_contrast_low"
                })
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
