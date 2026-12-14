use crate::theme::{Palette, Role};
fn builtin(role: Role) -> &'static str {
    match role {
        Role::Accent | Role::Selection => "@accent_bg_color",
        Role::OnAccent | Role::OnSelection => "@accent_fg_color",
        Role::Window | Role::Conversation => "@window_bg_color",
        Role::Sidebar => "@window_bg_color",
        Role::Header => "@headerbar_bg_color",
        Role::Incoming => "@card_bg_color",
        Role::Outgoing => "mix(@window_bg_color, @accent_bg_color, 0.19)",
        Role::OnIncoming => "@card_fg_color",
        Role::Text | Role::OnOutgoing => "@window_fg_color",
        Role::Secondary => "mix(@window_bg_color, @window_fg_color, 0.76)",
        Role::Border => "@borders",
        // A soft tint of the accent, as in the built-in chat list.
        Role::ActiveRow => "mix(@line_sidebar, @line_accent, 0.28)",
        Role::OnActiveRow => "@line_text",
        Role::Focus | Role::Link => "@accent_color",
        Role::Error => "@error_color",
        Role::Success => "@success_color",
    }
}
/// Libadwaita 1.6+ styles stock controls (switches, checks, dropdown
/// selections, focus rings) from CSS variables that follow the desktop accent.
/// Scope explicit palette accents to app-owned windows so those controls match.
/// Only explicit roles are emitted: built-in values already are these variables.
fn adwaita_accent(palette: &Palette, variables: bool) -> String {
    if !variables {
        return String::new();
    }
    let declarations: String = [
        ("--accent-bg-color", Role::Accent),
        ("--accent-fg-color", Role::OnAccent),
        ("--accent-color", Role::Focus),
    ]
    .into_iter()
    .filter_map(|(name, role)| Some(format!(" {name}: {};", palette.get(role)?.css())))
    .collect();
    if declarations.is_empty() {
        String::new()
    } else {
        format!("\n.line-theme {{{declarations} }}\n")
    }
}
fn adwaita_has_variables() -> bool {
    (libadwaita::major_version(), libadwaita::minor_version()) >= (1, 6)
}
pub(super) fn css(palette: Option<&Palette>) -> String {
    let Some(palette) = palette else {
        return String::new();
    };
    let mut css = String::new();
    for role in Role::ALL {
        let value = palette
            .get(*role)
            .map(|color| color.css())
            .unwrap_or_else(|| builtin(*role).into());
        css.push_str(&format!("@define-color line_{} {};\n", role.key(), value));
    }
    // The stock card color itself can be translucent, especially in dark mode.
    css.push_str(if palette.incoming.is_some() {
        "@define-color line_wallpaper_incoming @line_incoming;\n"
    } else {
        "@define-color line_wallpaper_incoming @headerbar_bg_color;\n"
    });
    css.push_str(include_str!("../../../assets/styles/palette.css"));
    css.push_str(&adwaita_accent(palette, adwaita_has_variables()));
    // Keep the original gradient when its surface has no explicit override.
    if palette.conversation.is_some() {
        css.push_str(".line-theme .line-conversation { background: @line_conversation; }");
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Color;
    #[test]
    fn explicit_accents_scope_adwaita_variables() {
        let mut palette = Palette::default();
        assert_eq!(adwaita_accent(&palette, true), "");
        palette.accent = Some(Color::parse("#cba6f7").unwrap());
        palette.focus = Some(Color::parse("#b4befe").unwrap());
        let css = adwaita_accent(&palette, true);
        assert!(
            css.contains(".line-theme { --accent-bg-color: #cba6f7; --accent-color: #b4befe; }")
        );
        assert!(!css.contains("--accent-fg-color"));
        assert_eq!(adwaita_accent(&palette, false), "");
    }
}
