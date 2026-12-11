//! Theme data independent of GTK.
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const DEFAULT_THEME_ID: &str = "default";
const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

impl From<&str> for AppearanceMode {
    fn from(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeManifest {
    pub schema_version: u32,
    pub id: String,
}

impl ThemeManifest {
    fn parse(source: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(source).map_err(|err| err.to_string())?;
        if manifest.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported theme schema {}",
                manifest.schema_version
            ));
        }
        if manifest.id != DEFAULT_THEME_ID && presets::palette(&manifest.id).is_none() {
            return Err("only built-in themes are supported".into());
        }
        Ok(manifest)
    }
}

static BUILTIN: LazyLock<ThemeManifest> = LazyLock::new(|| {
    ThemeManifest::parse(include_str!("../assets/themes/default/theme.json"))
        .expect("the embedded default theme must be valid")
});
static LATTE: LazyLock<ThemeManifest> = LazyLock::new(|| ThemeManifest {
    schema_version: SCHEMA_VERSION,
    id: presets::LATTE_ID.into(),
});
static MOCHA: LazyLock<ThemeManifest> = LazyLock::new(|| ThemeManifest {
    schema_version: SCHEMA_VERSION,
    id: presets::MOCHA_ID.into(),
});
static FRAPPE: LazyLock<ThemeManifest> = LazyLock::new(|| ThemeManifest {
    schema_version: SCHEMA_VERSION,
    id: presets::FRAPPE_ID.into(),
});

/// Preserve the requested ID in settings; an unavailable set only affects rendering.
/// The built-in theme delegates light/dark and high-contrast colors to Adwaita.
pub fn resolve(requested_id: &str) -> &'static ThemeManifest {
    match requested_id {
        presets::LATTE_ID => return &LATTE,
        presets::MOCHA_ID => return &MOCHA,
        presets::FRAPPE_ID => return &FRAPPE,
        _ => {}
    }
    // A saved set was copied into the personal appearance when it was used.
    if requested_id != BUILTIN.id && !sets::valid_id(requested_id) {
        tracing::warn!(
            requested_id,
            "theme unavailable; using the built-in appearance"
        );
    }
    &BUILTIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_unavailable_sets_resolve_to_embedded_manifest() {
        for id in [DEFAULT_THEME_ID, "", "missing-personal-set"] {
            let manifest = resolve(id);
            assert_eq!(manifest.id, DEFAULT_THEME_ID);
            assert_eq!(manifest.schema_version, 1);
        }
    }

    #[test]
    fn manifest_rejects_unsupported_versions_and_custom_content() {
        for source in [
            r#"{"schema_version":2,"id":"default"}"#,
            r#"{"schema_version":1,"id":"custom"}"#,
            r#"{"schema_version":1,"id":"default","css":"anything"}"#,
            "{}",
        ] {
            assert!(ThemeManifest::parse(source).is_err(), "{source}");
        }
    }

    #[test]
    fn appearance_mode_keeps_legacy_fallback() {
        assert_eq!(AppearanceMode::from("light"), AppearanceMode::Light);
        assert_eq!(AppearanceMode::from("dark"), AppearanceMode::Dark);
        for value in ["system", "", "unknown"] {
            assert_eq!(AppearanceMode::from(value), AppearanceMode::System);
        }
    }
}

mod colors;
pub use colors::{Color, CustomColors, Palette, Role, deserialize_custom_colors};

pub mod backgrounds;
pub use backgrounds::{Background, Backgrounds, Fit};

pub mod icons;
pub mod presets;
pub mod sets;
