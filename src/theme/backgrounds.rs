//! Static, bounded wallpapers owned by the application, outside clearable caches.
use super::Color;
use image::ImageDecoder;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// Imports and runtime loads share one decoder budget, including their source bytes.
static DECODER: Mutex<()> = Mutex::new(());

pub const MAX_BYTES: u64 = 12 * 1024 * 1024;
pub const MAX_EDGE: u32 = 4096;
pub const MAX_PIXELS: u64 = 12_000_000;
pub const MAX_PANEL_BLUR: u8 = 24;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Tile,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Background {
    #[default]
    Default,
    Solid {
        color: Color,
    },
    Image {
        asset: String,
        #[serde(default)]
        fit: Fit,
        #[serde(default)]
        dim: u8,
        #[serde(default, deserialize_with = "deserialize_panel_blur")]
        blur: u8,
    },
}
impl Background {
    fn normalize(self) -> Self {
        match self {
            Self::Image {
                asset,
                fit,
                dim,
                blur,
            } if valid_asset(&asset) => Self::Image {
                asset,
                fit,
                dim: dim.min(100),
                blur,
            },
            Self::Image { .. } => Self::Default,
            other => other,
        }
    }
}
fn deserialize_panel_blur<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<u8, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_u64()
        .unwrap_or_default()
        .min(u64::from(MAX_PANEL_BLUR)) as u8)
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Backgrounds {
    pub light: Background,
    pub dark: Background,
    pub light_text_shadow: bool,
    pub dark_text_shadow: bool,
}
impl Backgrounds {
    pub fn text_shadow(&self, dark: bool) -> bool {
        if dark {
            self.dark_text_shadow
        } else {
            self.light_text_shadow
        }
    }
    pub fn variant(&self, dark: bool) -> &Background {
        if dark { &self.dark } else { &self.light }
    }
    pub fn variant_mut(&mut self, dark: bool) -> &mut Background {
        if dark {
            &mut self.dark
        } else {
            &mut self.light
        }
    }
}
impl<'de> Deserialize<'de> for Backgrounds {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let variant = |key| {
            value
                .get(key)
                .cloned()
                .and_then(|v| serde_json::from_value::<Background>(v).ok())
                .unwrap_or_default()
                .normalize()
        };
        Ok(Self {
            light: variant("light"),
            dark: variant("dark"),
            light_text_shadow: value["light_text_shadow"].as_bool().unwrap_or(false),
            dark_text_shadow: value["dark_text_shadow"].as_bool().unwrap_or(false),
        })
    }
}
fn valid_asset(name: &str) -> bool {
    name.len() <= 96
        && name.starts_with("wallpaper-")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && matches!(name.rsplit('.').next(), Some("png" | "jpg" | "webp"))
}
pub fn directory(data_dir: &Path) -> PathBuf {
    data_dir.join("themes/personal/backgrounds")
}
pub fn asset_path(data_dir: &Path, name: &str) -> Option<PathBuf> {
    valid_asset(name).then(|| directory(data_dir).join(name))
}

#[derive(Debug)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    /// Premultiplied native-endian ARGB32 for Cairo.
    pub pixels: Vec<u8>,
}

fn bounded_bytes(path: &Path) -> anyhow::Result<Vec<u8>> {
    // Opening with O_NOFOLLOW also rejects a replaced managed asset symlink.
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    anyhow::ensure!(file.metadata()?.is_file(), "not a regular image file");
    anyhow::ensure!(file.metadata()?.len() <= MAX_BYTES, "image exceeds 12 MiB");
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= MAX_BYTES, "image exceeds 12 MiB");
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> anyhow::Result<Decoded> {
    let format = image::guess_format(bytes)?;
    anyhow::ensure!(
        matches!(
            format,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
        ),
        "expected PNG, JPEG or WebP"
    );
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(96 * 1024 * 1024);
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits.clone());
    // Inspect animation headers under the same limits before decoding any frames.
    match format {
        image::ImageFormat::Png => anyhow::ensure!(
            !image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits)?.is_apng()?,
            "animated PNG is unsupported"
        ),
        image::ImageFormat::WebP => anyhow::ensure!(
            !image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))?.has_animation(),
            "animated WebP is unsupported"
        ),
        _ => {}
    }
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    anyhow::ensure!(
        width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "image exceeds 12 million pixels"
    );
    let orientation = decoder.orientation()?;
    let mut image = image::DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    let rgba = image.into_rgba8();
    let mut pixels = rgba.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(pixel[3]);
        let r = (u32::from(pixel[0]) * a + 127) / 255;
        let g = (u32::from(pixel[1]) * a + 127) / 255;
        let b = (u32::from(pixel[2]) * a + 127) / 255;
        pixel.copy_from_slice(&((a << 24) | (r << 16) | (g << 8) | b).to_ne_bytes());
    }
    Ok(Decoded {
        width,
        height,
        pixels,
    })
}
pub fn load(data_dir: &Path, asset: &str) -> anyhow::Result<Decoded> {
    let _budget = DECODER.lock().unwrap_or_else(|error| error.into_inner());
    let path =
        asset_path(data_dir, asset).ok_or_else(|| anyhow::anyhow!("invalid wallpaper asset"))?;
    decode(&bounded_bytes(&path)?)
}
/// Call on a worker: validation and decoding complete before the durable copy is published.
/// Copies are immutable and retained; Cancel never removes another saved/previewed reference.
pub fn import(data_dir: &Path, source: &Path) -> anyhow::Result<String> {
    let _budget = DECODER.lock().unwrap_or_else(|error| error.into_inner());
    let bytes = bounded_bytes(source)?;
    let _decoded = decode(&bytes)?;
    let extension = match image::guess_format(&bytes)? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        _ => "webp",
    };
    let folder = directory(data_dir);
    crate::config::ensure_private_dir(&data_dir.join("themes"))?;
    crate::config::ensure_private_dir(&data_dir.join("themes/personal"))?;
    crate::config::ensure_private_dir(&folder)?;
    let mut staged = tempfile::Builder::new()
        .prefix("wallpaper-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(&folder)?;
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    let name = staged
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    staged.keep()?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variants_recover_independently_and_reject_escaping_paths() {
        let value = serde_json::json!({"light":{"kind":"image","asset":"../../secret.png"}, "dark":{"kind":"solid","color":"#123456"}});
        let backgrounds: Backgrounds = serde_json::from_value(value).unwrap();
        assert_eq!(backgrounds.light, Background::Default);
        assert!(matches!(backgrounds.dark, Background::Solid { .. }));
        for name in [
            "/tmp/foo.png",
            "wallpaper-../foo.png",
            "wallpaper-foo.svg",
            "wallpaper-foo..png/other",
        ] {
            assert!(asset_path(Path::new("/tmp"), name).is_none());
        }
        assert_eq!(
            serde_json::from_str::<Backgrounds>("null").unwrap(),
            Backgrounds::default()
        );
    }
    #[test]
    fn import_owns_copy_and_missing_corrupt_oversized_files_fail() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("original.png");
        image::RgbaImage::from_pixel(30, 20, image::Rgba([30, 90, 180, 128]))
            .save(&source)
            .unwrap();
        let asset = import(dir.path(), &source).unwrap();
        std::fs::remove_file(&source).unwrap();
        let loaded = load(dir.path(), &asset).unwrap();
        assert_eq!((loaded.width, loaded.height), (30, 20));
        assert_eq!(loaded.pixels.len(), 30 * 20 * 4);
        std::fs::write(&source, b"bad image").unwrap();
        assert!(import(dir.path(), &source).is_err());
        std::fs::File::create(&source)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(import(dir.path(), &source).is_err());
        assert!(load(dir.path(), "wallpaper-missing.png").is_err());
        let huge = image::RgbaImage::new(MAX_EDGE + 1, 1);
        huge.save(&source).unwrap();
        assert!(import(dir.path(), &source).is_err());
        #[cfg(unix)]
        {
            let link = directory(dir.path()).join("wallpaper-link.png");
            std::os::unix::fs::symlink(&source, &link).unwrap();
            assert!(load(dir.path(), "wallpaper-link.png").is_err());
        }
    }
    #[test]
    fn jpeg_orientation_and_static_formats() {
        let dir = tempfile::tempdir().unwrap();
        let jpeg = dir.path().join("portrait.jpg");
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&image::DynamicImage::ImageRgb8(
                image::RgbImage::from_pixel(30, 20, image::Rgb([40, 80, 120])),
            ))
            .unwrap();
        // APP1 Exif, little-endian TIFF, one Orientation (6 = rotate 90°) entry.
        let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut oriented = vec![0xff, 0xd8, 0xff, 0xe1];
        oriented.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        oriented.extend_from_slice(exif);
        oriented.extend_from_slice(&bytes[2..]);
        std::fs::write(&jpeg, oriented).unwrap();
        let asset = import(dir.path(), &jpeg).unwrap();
        let decoded = load(dir.path(), &asset).unwrap();
        assert_eq!((decoded.width, decoded.height), (20, 30));
        for extension in ["png", "webp"] {
            let path = dir.path().join(format!("static.{extension}"));
            image::RgbaImage::from_pixel(5, 7, image::Rgba([100, 50, 20, 128]))
                .save(&path)
                .unwrap();
            let asset = import(dir.path(), &path).unwrap();
            let decoded = load(dir.path(), &asset).unwrap();
            assert_eq!((decoded.width, decoded.height), (5, 7));
            let expected = (128u32 << 24) | (50 << 16) | (25 << 8) | 10;
            assert_eq!(&decoded.pixels[..4], &expected.to_ne_bytes());
        }
    }
    #[test]
    fn reject_animation_and_pixel_budget_before_frame_decode() {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_animated(2, 0).unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[255; 16]).unwrap();
            writer.write_image_data(&[0; 16]).unwrap();
        }
        assert!(
            decode(&bytes)
                .unwrap_err()
                .to_string()
                .contains("animated PNG")
        );
        assert!(
            decode(include_bytes!("fixtures/animated.webp"))
                .unwrap_err()
                .to_string()
                .contains("animated WebP")
        );
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 4000, 3100);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![0; 4000 * 3100])
                .unwrap();
        }
        assert!(
            decode(&bytes)
                .unwrap_err()
                .to_string()
                .contains("12 million pixels")
        );
    }
}
