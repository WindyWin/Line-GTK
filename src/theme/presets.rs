//! Immutable color presets. Personal palettes and other appearance preferences
//! remain in settings when a preset is selected.
use super::{Color, Palette};
use std::sync::LazyLock;

pub const LATTE_ID: &str = "catppuccin-latte";
pub const MOCHA_ID: &str = "catppuccin-mocha";
pub const FRAPPE_ID: &str = "catppuccin-frappe";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    System,
    Dark,
    Light,
    Latte,
    Mocha,
    Frappe,
}
impl Selection {
    pub const ALL: [Self; 6] = [
        Self::System,
        Self::Dark,
        Self::Light,
        Self::Latte,
        Self::Mocha,
        Self::Frappe,
    ];
    pub fn from_settings(id: &str, mode: &str) -> Self {
        match id {
            LATTE_ID => Self::Latte,
            MOCHA_ID => Self::Mocha,
            FRAPPE_ID => Self::Frappe,
            _ => match mode {
                "dark" => Self::Dark,
                "light" => Self::Light,
                _ => Self::System,
            },
        }
    }
    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|value| *value == self).unwrap() as u32
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "theme_system",
            Self::Dark => "theme_dark",
            Self::Light => "theme_light",
            Self::Latte => "theme_catppuccin_latte",
            Self::Mocha => "theme_catppuccin_mocha",
            Self::Frappe => "theme_catppuccin_frappe",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Latte => LATTE_ID,
            Self::Mocha => MOCHA_ID,
            Self::Frappe => FRAPPE_ID,
            _ => super::DEFAULT_THEME_ID,
        }
    }
    pub fn mode(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light | Self::Latte => "light",
            Self::Dark | Self::Mocha | Self::Frappe => "dark",
        }
    }
}

/// Official Catppuccin values, verified against https://catppuccin.com/palette/.
struct Flavor {
    mauve: &'static str,
    base: &'static str,
    mantle: &'static str,
    crust: &'static str,
    surface0: &'static str,
    surface1: &'static str,
    surface2: &'static str,
    text: &'static str,
    subtext1: &'static str,
    blue: &'static str,
    red: &'static str,
    green: &'static str,
}

// Dark flavors raise bubbles with Surface 0/1. Latte's Text on Surface 1 is
// below 4.5:1, so its bubbles use Crust (incoming) and Surface 0 (outgoing).
fn catppuccin(flavor: Flavor, dark: bool) -> Palette {
    let color = |value: &str| Some(Color::parse(value).expect("valid embedded preset color"));
    let (incoming, outgoing) = if dark {
        (flavor.surface0, flavor.surface1)
    } else {
        (flavor.crust, flavor.surface0)
    };
    // Latte's Text on a 28% tint is 4.44:1, so the light flavor tints less.
    let active_tint = if dark { 0.28 } else { 0.2 };
    Palette {
        accent: color(flavor.mauve),
        on_accent: color(flavor.base),
        window: color(flavor.base),
        sidebar: color(flavor.mantle),
        header: color(flavor.mantle),
        conversation: color(flavor.base),
        incoming: color(incoming),
        on_incoming: color(flavor.text),
        outgoing: color(outgoing),
        on_outgoing: color(flavor.text),
        text: color(flavor.text),
        secondary: color(flavor.subtext1),
        border: color(flavor.surface2),
        selection: color(flavor.mauve),
        on_selection: color(flavor.base),
        // The open chat is a soft Mauve tint of the sidebar with ordinary text,
        // like the built-in theme, rather than a solid accent block.
        active_row: Some(
            Color::parse(flavor.mantle)
                .unwrap()
                .mix(Color::parse(flavor.mauve).unwrap(), active_tint),
        ),
        on_active_row: color(flavor.text),
        focus: color(flavor.mauve),
        link: color(flavor.blue),
        error: color(flavor.red),
        success: color(flavor.green),
    }
}
static LATTE: LazyLock<Palette> = LazyLock::new(|| {
    catppuccin(
        Flavor {
            mauve: "#8839ef",
            base: "#eff1f5",
            mantle: "#e6e9ef",
            crust: "#dce0e8",
            surface0: "#ccd0da",
            surface1: "#bcc0cc",
            surface2: "#acb0be",
            text: "#4c4f69",
            subtext1: "#5c5f77",
            blue: "#1e66f5",
            red: "#d20f39",
            green: "#40a02b",
        },
        false,
    )
});
static MOCHA: LazyLock<Palette> = LazyLock::new(|| {
    catppuccin(
        Flavor {
            mauve: "#cba6f7",
            base: "#1e1e2e",
            mantle: "#181825",
            crust: "#11111b",
            surface0: "#313244",
            surface1: "#45475a",
            surface2: "#585b70",
            text: "#cdd6f4",
            subtext1: "#bac2de",
            blue: "#89b4fa",
            red: "#f38ba8",
            green: "#a6e3a1",
        },
        true,
    )
});
static FRAPPE: LazyLock<Palette> = LazyLock::new(|| {
    catppuccin(
        Flavor {
            mauve: "#ca9ee6",
            base: "#303446",
            mantle: "#292c3c",
            crust: "#232634",
            surface0: "#414559",
            surface1: "#51576d",
            surface2: "#626880",
            text: "#c6d0f5",
            subtext1: "#b5bfe2",
            blue: "#8caaee",
            red: "#e78284",
            green: "#a6d189",
        },
        true,
    )
});
pub fn palette(id: &str) -> Option<&'static Palette> {
    match id {
        LATTE_ID => Some(&LATTE),
        MOCHA_ID => Some(&MOCHA),
        FRAPPE_ID => Some(&FRAPPE),
        _ => None,
    }
}
/// Whether a preset is a dark appearance; `None` for non-preset IDs.
pub fn is_dark(id: &str) -> Option<bool> {
    match id {
        LATTE_ID => Some(false),
        MOCHA_ID | FRAPPE_ID => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_complete_and_readable() {
        for id in [LATTE_ID, MOCHA_ID, FRAPPE_ID] {
            assert!(is_dark(id).is_some());
            let palette = palette(id).unwrap();
            assert!(
                super::super::Role::ALL
                    .iter()
                    .all(|role| palette.get(*role).is_some())
            );
            for (foreground, background) in [
                (palette.text, palette.window),
                (palette.secondary, palette.window),
                (palette.on_incoming, palette.incoming),
                (palette.on_outgoing, palette.outgoing),
                (palette.on_accent, palette.accent),
                (palette.on_selection, palette.selection),
                (palette.on_active_row, palette.active_row),
            ] {
                assert!(
                    foreground.unwrap().contrast(background.unwrap()) >= 4.5,
                    "{id}"
                );
            }
            assert!(palette.focus.unwrap().contrast(palette.window.unwrap()) >= 3.0);
        }
        assert!(palette("missing").is_none() && is_dark("missing").is_none());
        assert_eq!(is_dark(LATTE_ID), Some(false));
    }
    #[test]
    fn selection_keeps_legacy_modes_and_unknown_ids() {
        for selection in Selection::ALL {
            assert_eq!(
                Selection::from_settings(selection.id(), selection.mode()),
                selection
            );
        }
        assert_eq!(
            Selection::from_settings("unavailable", "light"),
            Selection::Light
        );
        assert_eq!(
            Selection::from_settings("default", "invalid"),
            Selection::System
        );
    }
}
