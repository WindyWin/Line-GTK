use crate::theme::{Palette, Role};
fn builtin(role: Role) -> &'static str {
    match role {
        Role::Accent | Role::Selection => "@accent_bg_color",
        Role::OnAccent | Role::OnSelection => "@accent_fg_color",
        Role::Window | Role::Conversation => "@window_bg_color",
        Role::Sidebar => "alpha(@window_bg_color, 0.96)",
        Role::Header => "@headerbar_bg_color",
        Role::Incoming => "@card_bg_color",
        Role::Outgoing => "mix(@window_bg_color, @accent_bg_color, 0.19)",
        Role::OnIncoming => "@card_fg_color",
        Role::Text | Role::OnOutgoing => "@window_fg_color",
        Role::Secondary => "mix(@window_bg_color, @window_fg_color, 0.76)",
        Role::Border => "@borders",
        Role::Focus | Role::Link => "@accent_color",
        Role::Error => "@error_color",
        Role::Success => "@success_color",
    }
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
    css.push_str(include_str!("../../../assets/styles/palette.css"));
    // Keep the original gradient when its surface has no explicit override.
    if palette.conversation.is_some() {
        css.push_str(".line-theme .line-conversation { background: @line_conversation; }");
    }
    css
}
