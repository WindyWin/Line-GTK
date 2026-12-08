//! Runtime ownership of application styling. No files are needed at launch.
use crate::config::AppConfig;
use crate::theme::AppearanceMode;
use gtk::CssProvider;
use std::cell::RefCell;

const BASE_CSS: &str = include_str!("../../assets/styles/base.css");
const MOTION_CSS: &str = include_str!("../../assets/styles/motion.css");
// Preserve existing precedence. Reserve APPLICATION + 5 for custom palette CSS.
const BASE_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
const FONT_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 10;
const MOTION_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 25;

#[derive(Default)]
struct Runtime {
    base: Option<CssProvider>,
    font: Option<CssProvider>,
    motion: Option<CssProvider>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

/// Only create a provider when a display exists, so an early call cannot poison
/// later initialization. Each layer is registered once on the application display.
fn provider(slot: &mut Option<CssProvider>, priority: u32) -> Option<&CssProvider> {
    if slot.is_none() {
        let display = gtk::gdk::Display::default()?;
        let css = CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, priority);
        *slot = Some(css);
    }
    slot.as_ref()
}

pub fn load_base() {
    RUNTIME.with_borrow_mut(|runtime| {
        if runtime.base.is_none()
            && let Some(css) = provider(&mut runtime.base, BASE_PRIORITY)
        {
            css.load_from_string(BASE_CSS);
        }
    });
}

pub fn apply(config: &AppConfig) {
    let _resolved = crate::theme::resolve(&config.theme_set_id);
    load_base();
    apply_theme(&config.theme);
    apply_font(&config.font_family, config.font_scale);
    apply_animations(config.animations);
}

pub fn apply_theme(mode: &str) {
    let scheme = match AppearanceMode::from(mode) {
        AppearanceMode::Dark => libadwaita::ColorScheme::ForceDark,
        AppearanceMode::Light => libadwaita::ColorScheme::ForceLight,
        AppearanceMode::System => libadwaita::ColorScheme::Default,
    };
    // Adwaita named colors already react to effective dark/high-contrast changes.
    // Custom palette resolution can subscribe here when those palettes exist.
    libadwaita::StyleManager::default().set_color_scheme(scheme);
}

pub fn apply_font(family: &str, scale: f64) {
    let scale = scale.clamp(0.60, 1.40);
    let family = family.trim();
    let size = 11.0 * scale;
    let css = if family.is_empty() {
        format!(
            ".line-shell, .line-shell label, .line-shell entry, .line-shell textview, .line-shell textview text {{ font-size: {size}pt; }}"
        )
    } else {
        let escaped = family.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            ".line-shell, .line-shell label, .line-shell entry, .line-shell textview, .line-shell textview text {{ font-family: \"{escaped}\", \"Noto Sans\", sans-serif; font-size: {size}pt; }}"
        )
    };
    RUNTIME.with_borrow_mut(|runtime| {
        if let Some(provider) = provider(&mut runtime.font, FONT_PRIORITY) {
            provider.load_from_string(&css);
        }
    });
}

/// Widget transitions remain controlled separately by the existing animation setting.
pub fn apply_animations(enabled: bool) {
    RUNTIME.with_borrow_mut(|runtime| {
        if let Some(provider) = provider(&mut runtime.motion, MOTION_PRIORITY) {
            provider.load_from_string(if enabled {
                MOTION_CSS
            } else {
                "/* animations disabled */"
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an isolated GTK display"]
    fn fixture_theme_runtime_reuses_providers_and_switches_modes() {
        libadwaita::init().unwrap();
        // Preserve the baseline stylesheet in this extraction. It already has
        // unsupported web CSS declarations; reject any new parser diagnostics.
        let css = CssProvider::new();
        let errors = std::rc::Rc::new(RefCell::new(Vec::new()));
        let captured = errors.clone();
        css.connect_parsing_error(move |_, _, error| captured.borrow_mut().push(error.to_string()));
        css.load_from_string(BASE_CSS);
        let known_diagnostics = ["margin-start", "margin-end", "overflow", "max-width"]
            .map(|property| format!("No property named \"{property}\""));
        assert!(
            errors
                .borrow()
                .iter()
                .all(|error| known_diagnostics.contains(error)),
            "unexpected base CSS diagnostics: {:?}",
            errors.borrow()
        );
        errors.borrow_mut().clear();
        css.load_from_string(MOTION_CSS);
        assert!(
            errors.borrow().is_empty(),
            "invalid embedded CSS: {:?}",
            errors.borrow()
        );
        let mut config = AppConfig::default();
        apply(&config);
        let first = RUNTIME.with_borrow(|runtime| {
            (
                runtime.base.clone(),
                runtime.font.clone(),
                runtime.motion.clone(),
            )
        });
        assert!(first.0.is_some() && first.1.is_some() && first.2.is_some());
        for mode in ["dark", "light", "system", "dark", "light"] {
            config.theme = mode.into();
            config.animations = !config.animations;
            apply(&config);
            let manager = libadwaita::StyleManager::default();
            match mode {
                "dark" => assert!(manager.is_dark()),
                "light" => assert!(!manager.is_dark()),
                _ => assert_eq!(manager.color_scheme(), libadwaita::ColorScheme::Default),
            }
            RUNTIME.with_borrow(|runtime| {
                assert_eq!(first.0, runtime.base);
                assert_eq!(first.1, runtime.font);
                assert_eq!(first.2, runtime.motion);
            });
        }
    }
}
