//! Typography inherits from each explicitly scoped application window. Applying
//! a size to every label would erase Adwaita headings and our relative captions.
use gtk::prelude::*;

pub const SAMPLE: &str =
    "Tiếng Việt: Chào bạn!\nไทย: สวัสดีครับ\n日本語: こんにちは\nEnglish: Hello! 👋 😊 ❤️";

pub fn installed_families(widget: &impl IsA<gtk::Widget>) -> Vec<String> {
    let mut families: Vec<_> = widget
        .pango_context()
        .list_families()
        .iter()
        .map(|family| family.name().to_string())
        .collect();
    families.sort_by_key(|family| family.to_lowercase());
    families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    families
}

pub fn available(family: &str, families: &[String]) -> bool {
    family.is_empty()
        || families
            .iter()
            .any(|installed| installed.eq_ignore_ascii_case(family))
}

pub(in crate::ui) fn css(family: &str, scale: f64) -> String {
    let scale = if scale.is_finite() { scale } else { 1.0 }.clamp(0.60, 1.40);
    let family = family.trim();
    let declaration = if family.is_empty() {
        String::new()
    } else {
        // Font names come from settings as well as Pango. Escape CSS strings,
        // including newlines/control characters; never accept CSS declarations.
        let mut escaped = String::new();
        for character in family.chars() {
            match character {
                '\\' | '"' => {
                    escaped.push('\\');
                    escaped.push(character);
                }
                c if c.is_control() => escaped.push_str(&format!("\\{:x} ", c as u32)),
                c => escaped.push(c),
            }
        }
        format!(
            "font-family: \"{escaped}\", \"Noto Sans\", \"Noto Sans Thai\", \"Noto Sans CJK JP\", \"Noto Color Emoji\", sans-serif;"
        )
    };
    // Popovers have their own style baseline, even when parented to app controls.
    // Use the desktop font's actual size for both roots so menus scale exactly
    // once, while descendant em sizes preserve headings and captions.
    let desktop_font = if gtk::is_initialized_main_thread() {
        gtk::Settings::default().and_then(|settings| settings.gtk_font_name())
    } else {
        None
    };
    let description =
        gtk::pango::FontDescription::from_string(desktop_font.as_deref().unwrap_or("Sans 11"));
    let size = if description.size() > 0 {
        f64::from(description.size()) / f64::from(gtk::pango::SCALE)
    } else {
        11.0
    } * scale;
    let unit = if description.is_size_absolute() {
        "px"
    } else {
        "pt"
    };
    format!(".line-theme, .line-theme popover {{ {declaration} font-size: {size:.4}{unit}; }}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_css_preserves_hierarchy_and_bounds_scale() {
        let css = css("Font\"; }\nlabel { color: red; }", f64::NAN);
        assert!(css.contains("Font\\\"; }\\a label"));
        assert!(css.contains("font-size: 11.0000pt"));
        assert!(!css.contains(".line-theme label"));
        assert!(super::css("", 10.0).contains("15.4000pt"));
        assert!(!super::css("", -1.0).contains("font-family"));
        assert!(super::css("", -1.0).contains("6.6000pt"));
    }

    #[test]
    fn missing_font_detection_is_case_insensitive_and_keeps_system() {
        let fonts = vec!["Noto Sans".into(), "Noto Sans Thai".into()];
        assert!(available("noto sans", &fonts));
        assert!(available("", &fonts));
        assert!(!available("Uninstalled Example", &fonts));
    }
}
