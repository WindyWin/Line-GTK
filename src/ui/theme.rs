//! Runtime ownership of application styling. No files are needed at launch.
use crate::config::AppConfig;
use crate::theme::{AppearanceMode, CustomColors, Palette};
use gtk::prelude::*;
pub mod backgrounds;
mod inline;
mod palette;
pub mod typography;
use gtk::CssProvider;
use inline::InlineText;
use std::cell::RefCell;

const BASE_CSS: &str = include_str!("../../assets/styles/base.css");
const MOTION_CSS: &str = include_str!("../../assets/styles/motion.css");
// Explicit provider ordering: base, colors, fonts, motion.
const BASE_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
const PALETTE_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 5;
const FONT_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 10;
const MOTION_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 25;

#[derive(Default)]
struct Runtime {
    base: Option<CssProvider>,
    palette: Option<CssProvider>,
    colors: CustomColors,
    preset_id: String,
    observing: bool,
    inline: Vec<InlineText>,
    font: Option<CssProvider>,
    motion: Option<CssProvider>,
    font_observers: Vec<Box<dyn Fn(bool) -> bool>>,
    font_preference: Option<(String, f64)>,
    font_settings_observing: bool,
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
    apply_appearance(config);
    backgrounds::apply(&config.chat_backgrounds);
    super::theme_icons::apply(&config.custom_icons);
    apply_font(config.effective_font_family(), config.font_scale);
    apply_animations(config.animations);
}

/// Restore the persisted selection, including after an editor's temporary preview.
/// A preset's own variant wins over a contradictory hand-edited mode.
pub fn apply_appearance(config: &AppConfig) {
    set_colors(&config.custom_colors, &config.theme_set_id);
    apply_theme(match crate::theme::presets::is_dark(&config.theme_set_id) {
        Some(true) => "dark",
        Some(false) => "light",
        None => &config.theme,
    });
}

/// Previewing the other variant than a selected preset's uses personal colors
/// for that variant. Neither preview changes saved preferences.
pub fn preview_variant(config: &AppConfig, dark: bool) {
    set_colors(
        &config.custom_colors,
        if crate::theme::presets::is_dark(&config.theme_set_id) == Some(dark) {
            &config.theme_set_id
        } else {
            crate::theme::DEFAULT_THEME_ID
        },
    );
    apply_theme(if dark { "dark" } else { "light" });
}

pub fn apply_theme(mode: &str) {
    let scheme = match AppearanceMode::from(mode) {
        AppearanceMode::Dark => libadwaita::ColorScheme::ForceDark,
        AppearanceMode::Light => libadwaita::ColorScheme::ForceLight,
        AppearanceMode::System => libadwaita::ColorScheme::Default,
    };
    libadwaita::StyleManager::default().set_color_scheme(scheme);
}

/// Explicit scope for app-owned windows, excluding native file dialogs.
pub fn scope(window: &impl IsA<gtk::Window>) {
    window.as_ref().add_css_class("line-theme");
}

pub fn apply_colors(colors: &CustomColors) {
    // Personal-color previews temporarily replace the immutable preset.
    set_colors(colors, crate::theme::DEFAULT_THEME_ID);
}
fn set_colors(colors: &CustomColors, id: &str) {
    let observe = RUNTIME.with_borrow_mut(|runtime| {
        runtime.colors = colors.clone();
        runtime.preset_id = id.into();
        let observe = !runtime.observing;
        runtime.observing = true;
        observe
    });
    if observe {
        // Exactly one runtime subscription covers both effective-mode properties.
        libadwaita::StyleManager::default().connect_notify_local(None, |_, property| {
            if matches!(property.name(), "dark" | "high-contrast") {
                refresh_colors();
                backgrounds::refresh();
            }
        });
    }
    refresh_colors();
}
fn refresh_colors() {
    let manager = libadwaita::StyleManager::default();
    RUNTIME.with_borrow_mut(|runtime| {
        let active = effective_palette(runtime, manager.is_dark(), manager.is_high_contrast());
        let css = palette::css(active);
        let custom = active.is_some();
        if let Some(provider) = provider(&mut runtime.palette, PALETTE_PRIORITY) {
            provider.load_from_string(&css);
        }
        runtime.inline.retain(|binding| binding.refresh(custom));
    });
}
fn effective_palette(runtime: &Runtime, dark: bool, high_contrast: bool) -> Option<&Palette> {
    if high_contrast {
        None
    } else {
        crate::theme::presets::palette(&runtime.preset_id)
            .or_else(|| runtime.colors.effective(dark, false))
    }
}
fn custom_active(runtime: &Runtime) -> bool {
    let manager = libadwaita::StyleManager::default();
    effective_palette(runtime, manager.is_dark(), manager.is_high_contrast()).is_some()
}
pub fn bind_inline_label(label: &gtk::Label, original: &gtk::pango::AttrList) {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.inline.retain(|binding| binding.alive() && !matches!(binding, InlineText::Label(weak, _) if weak.upgrade().as_ref() == Some(label)));
        let binding = InlineText::Label(label.downgrade(), original.clone());
        binding.refresh(custom_active(runtime));
        runtime.inline.push(binding);
    });
}
pub fn bind_inline_tag(tag: &gtk::TextTag, widget: &impl IsA<gtk::Widget>) {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.inline.retain(|binding| binding.alive() && !matches!(binding, InlineText::Tag(weak, _) if weak.upgrade().as_ref() == Some(tag)));
        let binding = InlineText::Tag(tag.downgrade(), widget.as_ref().downgrade());
        binding.refresh(custom_active(runtime));
        runtime.inline.push(binding);
    });
}

/// Register a weakly-owned observer. `true` prepares the current viewport before
/// CSS changes; `false` invalidates cached measurements afterwards. Dead lists
/// are removed on the next application.
pub(super) fn observe_fonts(observer: impl Fn(bool) -> bool + 'static) {
    RUNTIME.with_borrow_mut(|runtime| runtime.font_observers.push(Box::new(observer)));
}

pub fn apply_font(family: &str, scale: f64) {
    let css = typography::css(family, scale);
    RUNTIME.with_borrow_mut(|runtime| runtime.font_preference = Some((family.into(), scale)));
    if gtk::is_initialized_main_thread()
        && let Some(settings) = gtk::Settings::default()
    {
        let observe = RUNTIME.with_borrow_mut(|runtime| {
            let observe = !runtime.font_settings_observing;
            runtime.font_settings_observing = true;
            observe
        });
        if observe {
            settings.connect_gtk_font_name_notify(|_| {
                let preference = RUNTIME.with_borrow(|runtime| runtime.font_preference.clone());
                if let Some((family, scale)) = preference {
                    apply_font(&family, scale);
                }
            });
        }
    }
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.font_observers.retain(|observer| observer(true));
        if let Some(provider) = provider(&mut runtime.font, FONT_PRIORITY) {
            provider.load_from_string(&css);
        }
        runtime.font_observers.retain(|observer| observer(false));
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
    fn preset_resolution_keeps_personal_colors_and_respects_high_contrast() {
        let mut runtime = Runtime::default();
        runtime.colors.light.text = Some(crate::theme::Color::parse("#123456").unwrap());
        runtime.preset_id = crate::theme::presets::MOCHA_ID.into();
        assert_eq!(
            effective_palette(&runtime, false, false)
                .unwrap()
                .text
                .unwrap()
                .css(),
            "#cdd6f4"
        );
        assert!(effective_palette(&runtime, true, true).is_none());
        assert!(effective_palette(&runtime, false, true).is_none());
        runtime.preset_id = "missing-personal-set".into();
        assert_eq!(
            effective_palette(&runtime, false, false),
            Some(&runtime.colors.light)
        );
        assert!(effective_palette(&runtime, true, false).is_none());
    }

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
        for role in crate::theme::Role::ALL {
            config
                .custom_colors
                .light
                .set(*role, Some(crate::theme::Color::parse("#123456").unwrap()));
            config
                .custom_colors
                .dark
                .set(*role, Some(crate::theme::Color::parse("#abcdef").unwrap()));
        }
        for palette in [
            None,
            Some(&config.custom_colors.light),
            Some(&config.custom_colors.dark),
        ] {
            css.load_from_string(&palette::css(palette));
        }
        assert!(
            errors.borrow().is_empty(),
            "palette CSS diagnostics: {:?}",
            errors.borrow()
        );
        let attrs = gtk::pango::AttrList::new();
        attrs.insert(gtk::pango::AttrColor::new_foreground(65535, 0, 0));
        attrs.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold));
        let label = gtk::Label::new(Some("Inline emoji text"));
        let tag = gtk::TextTag::builder().foreground("red").build();
        bind_inline_label(&label, &attrs);
        bind_inline_label(&label, &attrs);
        bind_inline_tag(&tag, &label);
        bind_inline_tag(&tag, &label);
        assert_eq!(
            RUNTIME.with_borrow(|runtime| runtime.inline.len()),
            2,
            "deduplicate bindings"
        );
        {
            let dead = gtk::Label::new(None);
            bind_inline_label(&dead, &attrs);
        }
        apply(&config);
        assert_eq!(
            RUNTIME.with_borrow(|runtime| runtime.inline.len()),
            2,
            "prune destroyed widgets"
        );
        let active_attrs = label.attributes().unwrap().attributes();
        assert!(
            !active_attrs
                .iter()
                .any(|attr| attr.type_() == gtk::pango::AttrType::Foreground)
        );
        assert!(
            active_attrs
                .iter()
                .any(|attr| attr.type_() == gtk::pango::AttrType::Weight)
        );
        assert!(!tag.property::<bool>("foreground-set"));
        apply_colors(&CustomColors::default());
        assert!(
            label
                .attributes()
                .unwrap()
                .attributes()
                .iter()
                .any(|attr| attr.type_() == gtk::pango::AttrType::Foreground)
        );
        assert!(tag.property::<bool>("foreground-set"));
        apply(&config);
        let first = RUNTIME.with_borrow(|runtime| {
            (
                runtime.base.clone(),
                runtime.font.clone(),
                runtime.motion.clone(),
                runtime.palette.clone(),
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
                assert_eq!(first.3, runtime.palette);
            });
        }
    }
}
