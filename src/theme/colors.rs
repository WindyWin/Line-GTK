//! Personal semantic colors. Only opaque sRGB colors enter generated CSS.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color([u8; 3]);
impl Color {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let hex = value.strip_prefix('#').ok_or("expected #RRGGBB")?;
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("expected #RRGGBB");
        }
        Ok(Self([
            u8::from_str_radix(&hex[0..2], 16).unwrap(),
            u8::from_str_radix(&hex[2..4], 16).unwrap(),
            u8::from_str_radix(&hex[4..6], 16).unwrap(),
        ]))
    }
    pub fn css(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0[0], self.0[1], self.0[2])
    }
    fn luminance(self) -> f64 {
        let linear = self.0.map(|channel| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722
    }
    pub fn mix(self, other: Self, amount: f64) -> Self {
        Self(std::array::from_fn(|index| {
            (f64::from(self.0[index]) * (1.0 - amount) + f64::from(other.0[index]) * amount).round()
                as u8
        }))
    }
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// Conservatively account for the built-in conversation gradient.
    pub fn gradient_contrast(self, first: Self, second: Self) -> f64 {
        let (a, b) = (first.luminance(), second.luminance());
        if (a.min(b)..=a.max(b)).contains(&self.luminance()) {
            1.0
        } else {
            self.contrast(first).min(self.contrast(second))
        }
    }
}
impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.css())
    }
}
impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}
// Damage to one field must not reset other colors or unrelated settings.
fn optional_color<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Color>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().and_then(|value| Color::parse(value).ok()))
}
macro_rules! palette_roles {
    ($($variant:ident => $field:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Palette { $(#[serde(deserialize_with = "optional_color", skip_serializing_if = "Option::is_none")] pub $field: Option<Color>,)+ }
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Role { $($variant,)+ }
        impl Role {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];
            pub fn key(self) -> &'static str { match self { $(Self::$variant => stringify!($field),)+ } }
        }
        impl Palette {
            pub fn get(&self, role: Role) -> Option<Color> { match role { $(Role::$variant => self.$field,)+ } }
            pub fn set(&mut self, role: Role, value: Option<Color>) { match role { $(Role::$variant => self.$field = value,)+ } }
            pub fn is_empty(&self) -> bool { Role::ALL.iter().all(|role| self.get(*role).is_none()) }
        }
    }
}
palette_roles!(Accent => accent, OnAccent => on_accent, Window => window, Sidebar => sidebar,
    Header => header, Conversation => conversation, Incoming => incoming, OnIncoming => on_incoming,
    Outgoing => outgoing, OnOutgoing => on_outgoing, Text => text, Secondary => secondary,
    Border => border, Selection => selection, OnSelection => on_selection,
    ActiveRow => active_row, OnActiveRow => on_active_row, Focus => focus,
    Link => link, Error => error, Success => success);

fn optional_palette<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Palette, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}
pub fn deserialize_custom_colors<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<CustomColors, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomColors {
    #[serde(deserialize_with = "optional_palette")]
    pub light: Palette,
    #[serde(deserialize_with = "optional_palette")]
    pub dark: Palette,
}
impl CustomColors {
    pub fn variant(&self, dark: bool) -> &Palette {
        if dark { &self.dark } else { &self.light }
    }
    pub fn variant_mut(&mut self, dark: bool) -> &mut Palette {
        if dark {
            &mut self.dark
        } else {
            &mut self.light
        }
    }
    /// High contrast always uses Adwaita's accessible built-in palette.
    pub fn effective(&self, dark: bool, high_contrast: bool) -> Option<&Palette> {
        let palette = self.variant(dark);
        (!high_contrast && !palette.is_empty()).then_some(palette)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_opaque_colors_and_roundtrips() {
        assert_eq!(Color::parse("#aAbBcC").unwrap().css(), "#aabbcc");
        for value in ["red", "#fff", "#ffffff00", "#gggggg", "#fff;}", "#é0000"] {
            assert!(Color::parse(value).is_err(), "{value}");
        }
        let white = Color::parse("#ffffff").unwrap();
        let black = Color::parse("#000000").unwrap();
        assert!((white.contrast(black) - 21.0).abs() < 0.001);
        assert_eq!(white.gradient_contrast(black, white), 1.0);
    }
    #[test]
    fn damaged_fields_fall_back_individually_and_variants_never_cross() {
        let colors: CustomColors = serde_json::from_str(
            r##"{"light":{"accent":"#006600","text":"url(x)","border":24},"dark":null}"##,
        )
        .unwrap();
        assert!(colors.light.accent.is_some());
        assert!(colors.light.text.is_none());
        assert!(colors.light.border.is_none());
        assert!(colors.effective(false, false).is_some());
        assert!(colors.effective(true, false).is_none());
        assert!(colors.effective(false, true).is_none());
        assert_eq!(
            serde_json::from_str::<CustomColors>(&serde_json::to_string(&colors).unwrap()).unwrap(),
            colors
        );
    }
}
