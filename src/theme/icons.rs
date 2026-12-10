//! Bounded, self-contained interface artwork. Stored PNGs are immutable and revalidated on load.
use gdk_pixbuf::prelude::*;
use image::ImageDecoder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// Share one decoder budget between imports and live loads.
static DECODER: Mutex<()> = Mutex::new(());

macro_rules! keys {
    ($( $variant:ident => ($name:literal, $fallback:literal) ),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Key { $(#[serde(rename=$name)] $variant),+ }
        impl Key {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str { match self { $(Self::$variant => $name),+ } }
            pub fn fallback(self) -> &'static str { match self { $(Self::$variant => $fallback),+ } }
        }
    }
}
keys! {
    Send => ("send", "line-composer-send-symbolic"),
    Attachment => ("attachment", "line-composer-attachment-symbolic"),
    Sticker => ("sticker", "line-composer-sticker-symbolic"),
    Emoji => ("emoji", "line-composer-emoji-symbolic"),
    Mention => ("mention", "line-composer-mention-symbolic"),
    Poll => ("poll", "line-composer-poll-symbolic"),
    Voice => ("voice", "line-composer-voice-symbolic"),
    Settings => ("settings", "emblem-system-symbolic"),
    Friends => ("friends", "system-users-symbolic"),
    Search => ("search", "system-search-symbolic"),
    Filter => ("filter", "view-list-symbolic"),
    Call => ("call", "call-start-symbolic"),
    Mute => ("mute", "audio-volume-high-symbolic"),
    Unmute => ("unmute", "audio-volume-muted-symbolic"),
    MarkRead => ("mark_read", "mail-mark-read-symbolic"),
    LastRead => ("last_read", "go-jump-symbolic"),
    More => ("more", "view-more-symbolic"),
    JumpDown => ("jump_down", "go-down-symbolic"),
    CancelRecording => ("cancel_recording", "user-trash-symbolic"),
    Play => ("play", "media-playback-start-symbolic"),
    Pause => ("pause", "media-playback-pause-symbolic"),
    Stop => ("stop", "media-playback-stop-symbolic"),
    ReadPause => ("read_pause", "view-conceal-symbolic"),
    Reply => ("reply", "mail-reply-sender-symbolic"),
    Close => ("close", "window-close-symbolic"),
    Clear => ("clear", "edit-clear-symbolic"),
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rendering {
    #[default]
    Symbolic,
    FullColor,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub asset: String,
    #[serde(default)]
    pub rendering: Rendering,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Icons(pub BTreeMap<Key, Entry>);
impl<'de> Deserialize<'de> for Icons {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let mut icons = BTreeMap::new();
        if let Some(map) = value.as_object() {
            for (key, value) in map {
                if let (Ok(key), Ok(entry)) = (
                    serde_json::from_value::<Key>(key.clone().into()),
                    serde_json::from_value::<Entry>(value.clone()),
                ) && valid_asset(&entry.asset)
                {
                    icons.insert(key, entry);
                }
            }
        }
        Ok(Self(icons))
    }
}
pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_EDGE: u32 = 512;
const MAX_SVG_BYTES: usize = 256 * 1024;
fn valid_asset(name: &str) -> bool {
    name.len() <= 96
        && name.starts_with("icon-")
        && name.ends_with(".png")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
}
pub fn directory(data_dir: &Path) -> PathBuf {
    data_dir.join("themes/personal/icons")
}
pub fn asset_path(data_dir: &Path, asset: &str) -> Option<PathBuf> {
    valid_asset(asset).then(|| directory(data_dir).join(asset))
}
fn read(path: &Path) -> anyhow::Result<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    anyhow::ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= MAX_BYTES,
        "expected a regular file up to 1 MiB"
    );
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= MAX_BYTES, "icon exceeds 1 MiB");
    Ok(bytes)
}
fn png(bytes: &[u8]) -> anyhow::Result<image::RgbaImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(4 * 1024 * 1024);
    let decoder = image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits)?;
    anyhow::ensure!(!decoder.is_apng()?, "animated icons are unsupported");
    let (w, h) = decoder.dimensions();
    anyhow::ensure!(w > 0 && h > 0, "empty icon");
    Ok(image::DynamicImage::from_decoder(decoder)?.into_rgba8())
}
/// Intentionally small SVG dialect: shapes, paths and groups with inline presentation
/// attributes. No CSS, links, references, entities, namespaces beyond SVG, or embedded data.
/// Parse a complete document before passing it to the rasterizer; never merely scan URLs.
pub fn validate_svg(bytes: &[u8]) -> anyhow::Result<()> {
    anyhow::ensure!(bytes.len() <= MAX_SVG_BYTES, "SVG exceeds 256 KiB");
    let text = std::str::from_utf8(bytes)?.trim();
    anyhow::ensure!(
        !text.contains(['&', '!', '?']),
        "SVG declarations and entities are unsupported"
    );
    well_formed_xml(text)?;
    let mut input = text;
    let mut stack = Vec::new();
    let mut count = 0;
    let mut root = false;
    while !input.is_empty() {
        input = input.trim_start();
        if input.is_empty() {
            break;
        }
        anyhow::ensure!(input.starts_with('<'), "SVG text is unsupported");
        let (tag, rest) = input[1..]
            .split_once('>')
            .ok_or_else(|| anyhow::anyhow!("unclosed SVG tag"))?;
        input = rest;
        if let Some(name) = tag.strip_prefix('/') {
            anyhow::ensure!(stack.pop() == Some(name.trim()), "unbalanced SVG");
            continue;
        }
        let empty = tag.ends_with('/');
        let tag = tag.trim_end_matches('/').trim();
        let end = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let name = &tag[..end];
        anyhow::ensure!(
            matches!(
                name,
                "svg"
                    | "g"
                    | "path"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "polyline"
                    | "polygon"
            ),
            "unsupported SVG element"
        );
        if stack.is_empty() {
            anyhow::ensure!(!root && name == "svg", "expected one SVG root");
            root = true;
        } else {
            anyhow::ensure!(name != "svg", "nested SVG unsupported");
        }
        count += 1;
        anyhow::ensure!(count <= 1024 && stack.len() < 32, "SVG is too complex");
        let mut attrs = &tag[end..];
        let mut seen = std::collections::HashSet::new();
        while !attrs.trim().is_empty() {
            attrs = attrs.trim_start();
            let (key, rest) = attrs
                .split_once('=')
                .ok_or_else(|| anyhow::anyhow!("invalid SVG attribute"))?;
            let key = key.trim();
            anyhow::ensure!(seen.insert(key), "duplicate SVG attribute");
            let rest = rest.trim_start();
            let quote = rest.chars().next().unwrap_or(' ');
            anyhow::ensure!(
                matches!(quote, '\'' | '"'),
                "quoted SVG attributes required"
            );
            let (value, rest) = rest[1..]
                .split_once(quote)
                .ok_or_else(|| anyhow::anyhow!("unclosed SVG attribute"))?;
            attrs = rest;
            anyhow::ensure!(!value.contains(['<', '>']), "invalid SVG attribute");
            match key {
                "xmlns" => anyhow::ensure!(
                    name == "svg" && value == "http://www.w3.org/2000/svg",
                    "invalid SVG namespace"
                ),
                "fill" | "stroke" | "color" => {
                    anyhow::ensure!(color(value), "unsupported SVG color")
                }
                "fill-rule" | "clip-rule" => {
                    anyhow::ensure!(matches!(value, "evenodd" | "nonzero"), "invalid fill rule")
                }
                "stroke-linecap" => anyhow::ensure!(
                    matches!(value, "butt" | "round" | "square"),
                    "invalid line cap"
                ),
                "stroke-linejoin" => {
                    anyhow::ensure!(matches!(value, "miter" | "round" | "bevel"), "invalid join")
                }
                "viewBox" | "d" | "points" | "transform" | "x" | "y" | "x1" | "y1" | "x2"
                | "y2" | "cx" | "cy" | "r" | "rx" | "ry" | "width" | "height" | "stroke-width"
                | "stroke-miterlimit" | "stroke-dasharray" | "stroke-dashoffset" | "opacity"
                | "fill-opacity" | "stroke-opacity" => {
                    // Only SVG geometry tokens. Named functions are separately restricted.
                    let mut geometry = value.to_string();
                    if key == "transform" {
                        for word in ["matrix", "translate", "scale", "rotate", "skewX", "skewY"] {
                            geometry = geometry.replace(word, "");
                        }
                    }
                    if matches!(key, "width" | "height") {
                        geometry = geometry.trim_end_matches("px").into();
                    }
                    anyhow::ensure!(
                        geometry.bytes().all(|b| b.is_ascii_digit()
                            || b.is_ascii_whitespace()
                            || b".,+-eE()".contains(&b)
                            || (key == "d" && b"MmLlHhVvCcSsQqTtAaZz".contains(&b))),
                        "unsupported SVG geometry"
                    );
                    validate_numbers(&geometry)?;
                    if matches!(key, "width" | "height") {
                        let edge: f64 = geometry.parse()?;
                        anyhow::ensure!(
                            edge > 0. && edge <= f64::from(MAX_EDGE),
                            "SVG exceeds 512 pixels"
                        );
                    }
                }
                _ => anyhow::bail!("unsupported SVG attribute"),
            }
        }
        if !empty {
            stack.push(name);
        }
    }
    anyhow::ensure!(root && stack.is_empty(), "incomplete SVG");
    Ok(())
}
// SVG permits adjacent decimals (a.75.75) and signs (M1-2). Bound every number.
fn validate_numbers(value: &str) -> anyhow::Result<()> {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() && !b".+-".contains(&bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        if b"+-".contains(&bytes[i]) {
            i += 1;
        }
        let mut digits = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
                digits += 1;
            }
        }
        anyhow::ensure!(digits > 0, "invalid SVG number");
        if i < bytes.len() && b"eE".contains(&bytes[i]) {
            i += 1;
            if i < bytes.len() && b"+-".contains(&bytes[i]) {
                i += 1;
            }
            let exponent = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            anyhow::ensure!(i > exponent, "invalid SVG exponent");
        }
        let number: f64 = value[start..i].parse()?;
        anyhow::ensure!(
            number.is_finite() && number.abs() <= 1_000_000.,
            "SVG geometry out of bounds"
        );
    }
    Ok(())
}
fn well_formed_xml(text: &str) -> anyhow::Result<()> {
    // GMarkup is a maintained UTF-8 XML subset parser. No callbacks or user data
    // are supplied; our subsequent pass enforces the stricter supported dialect.
    let parser = glib::ffi::GMarkupParser {
        start_element: None,
        end_element: None,
        text: None,
        passthrough: None,
        error: None,
    };
    let mut error = std::ptr::null_mut();
    // SAFETY: parser and UTF-8 bytes outlive the synchronous calls. The context
    // owns no Rust data, is always freed, and any returned GError is consumed once.
    let valid = unsafe {
        let context = glib::ffi::g_markup_parse_context_new(&parser, 0, std::ptr::null_mut(), None);
        let valid = glib::ffi::g_markup_parse_context_parse(
            context,
            text.as_ptr().cast(),
            text.len() as isize,
            &mut error,
        ) != 0
            && glib::ffi::g_markup_parse_context_end_parse(context, &mut error) != 0;
        glib::ffi::g_markup_parse_context_free(context);
        valid
    };
    if !valid {
        if !error.is_null() {
            let error: glib::Error = unsafe { glib::translate::from_glib_full(error) };
            return Err(error.into());
        }
        anyhow::bail!("invalid SVG XML");
    }
    Ok(())
}
fn color(value: &str) -> bool {
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    matches!(
        value,
        "none"
            | "currentColor"
            | "transparent"
            | "black"
            | "white"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "orange"
            | "purple"
            | "gray"
            | "grey"
    )
}
pub fn load(data_dir: &Path, asset: &str) -> anyhow::Result<image::RgbaImage> {
    let _budget = DECODER.lock().unwrap_or_else(|error| error.into_inner());
    let path = asset_path(data_dir, asset).ok_or_else(|| anyhow::anyhow!("invalid icon asset"))?;
    png(&read(&path)?)
}
/// Rasterize the supported SVG subset after validation and publish a normalized PNG.
/// Called on a worker; source files can subsequently move or disappear.
pub fn import(data_dir: &Path, source: &Path) -> anyhow::Result<String> {
    let _budget = DECODER.lock().unwrap_or_else(|error| error.into_inner());
    let bytes = read(source)?;
    let image = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(&bytes)?
    } else {
        validate_svg(&bytes)?;
        let loader = gdk_pixbuf::PixbufLoader::with_type("svg")?;
        loader.connect_size_prepared(|loader, width, height| {
            let ratio = 128. / f64::from(width.max(height).max(1));
            loader.set_size(
                (f64::from(width) * ratio).round().max(1.) as i32,
                (f64::from(height) * ratio).round().max(1.) as i32,
            );
        });
        loader.write(&bytes)?;
        loader.close()?;
        let pixbuf = loader
            .pixbuf()
            .ok_or_else(|| anyhow::anyhow!("empty SVG"))?;
        png(&pixbuf.save_to_bufferv("png", &[])?)?
    };
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png)?;
    anyhow::ensure!(
        bytes.get_ref().len() as u64 <= MAX_BYTES,
        "normalized icon too large"
    );
    for folder in [
        data_dir.join("themes"),
        data_dir.join("themes/personal"),
        directory(data_dir),
    ] {
        crate::config::ensure_private_dir(&folder)?;
    }
    let mut staged = tempfile::Builder::new()
        .prefix("icon-")
        .suffix(".png")
        .tempfile_in(directory(data_dir))?;
    staged.write_all(bytes.get_ref())?;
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
    fn recover_entries_independently_and_reject_escaping_assets() {
        let icons:Icons=serde_json::from_value(serde_json::json!({"send":{"asset":"icon-good.png","rendering":"full_color"},"voice":{"asset":"../../secret.png"},"play":{"asset":"icon-bad.png","rendering":"future"},"future":{"asset":"icon-good.png"}})).unwrap();
        assert_eq!(icons.0.len(), 1);
        assert_eq!(icons.0[&Key::Send].rendering, Rendering::FullColor);
        for value in [
            serde_json::Value::Null,
            serde_json::json!([]),
            serde_json::json!({"send":null}),
        ] {
            assert_eq!(
                serde_json::from_value::<Icons>(value).unwrap(),
                Icons::default()
            );
        }
        for asset in [
            "../icon-x.png",
            "/tmp/icon-x.png",
            "icon-foo.png/../x",
            "icon-x.svg",
            "icon-x.webp",
        ] {
            assert!(asset_path(Path::new("/tmp"), asset).is_none());
        }
        let mut seen = std::collections::HashSet::new();
        for key in Key::ALL {
            assert!(seen.insert(key.name()));
            assert_eq!(
                serde_json::from_str::<Key>(&format!("\"{}\"", key.name())).unwrap(),
                *key
            );
        }
    }
    #[test]
    fn bundled_svgs_and_compact_geometry_import_with_owned_aspect_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons/conversation");
        let mut count = 0;
        for entry in std::fs::read_dir(source).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "svg") {
                validate_svg(&std::fs::read(&path).unwrap()).unwrap();
                let asset = import(dir.path(), &path).unwrap();
                let image = load(dir.path(), &asset).unwrap();
                assert_eq!(image.dimensions(), (128, 128));
                count += 1;
            }
        }
        assert_eq!(count, 7);
        let source = dir.path().join("wide.svg");
        std::fs::write(&source,br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 40 20"><path d="M1-2a.75.75 0 0 1 1.1.86z" fill="#123456"/></svg>"##).unwrap();
        let asset = import(dir.path(), &source).unwrap();
        std::fs::remove_file(&source).unwrap();
        assert_eq!(load(dir.path(), &asset).unwrap().dimensions(), (128, 64));
        let png = dir.path().join("source.png");
        image::RgbaImage::from_pixel(30, 20, image::Rgba([1, 20, 100, 128]))
            .save(&png)
            .unwrap();
        let asset = import(dir.path(), &png).unwrap();
        std::fs::remove_file(&png).unwrap();
        assert_eq!(load(dir.path(), &asset).unwrap().dimensions(), (30, 20));
    }
    #[test]
    fn svg_rejects_dependencies_malformed_documents_and_unbounded_geometry() {
        for body in [
            "<image href='https://example.com/image.png'/>",
            "<use href='#path'/>",
            "<path fill='url(file:///tmp/secret)'/>",
            "<path style='fill:red'/>",
            "<script/>",
            "<foreignObject/>",
            "<style/>",
            "<text>Hello</text>",
            "<path xmlns:x='urn:x' x:href='foo'/>",
            "<path onload='x()'/>",
            "<path fill='&#114;ed'/>",
            "<path d='M1e10000 0'/>",
            "<path d='M1000001 0'/>",
            "<path fill='red'fill='blue'/>",
            "<path>",
            "</svg><svg>",
            "<![CDATA[<image/>]]>",
            "<path fill='red' opacity='1' opacity='0'/>",
            "<g><path/></path>",
        ] {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg'>{body}</svg>");
            assert!(validate_svg(svg.as_bytes()).is_err(), "accepted {body}");
        }
        for svg in [
            "<?xml version='1.0' encoding='UTF-16'?><svg/>",
            "<!DOCTYPE svg SYSTEM 'file:///tmp/secret'><svg/>",
            "<svg width='513' height='16'/>",
            "<svg width='1e100000' height='1'/>",
            "<svg/><svg/>",
            "<svg a='b'/>",
            "<svg><g/></svg>trailing",
        ] {
            assert!(validate_svg(svg.as_bytes()).is_err(), "accepted {svg}");
        }
        assert!(validate_svg(&vec![b' '; MAX_SVG_BYTES + 1]).is_err());
        let complex = format!("<svg>{}</svg>", "<path/>".repeat(1024));
        assert!(validate_svg(complex.as_bytes()).is_err());
    }
    #[test]
    fn bounded_png_rejects_animation_missing_corruption_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.png");
        image::RgbaImage::new(MAX_EDGE + 1, 1)
            .save(&source)
            .unwrap();
        assert!(import(dir.path(), &source).is_err());
        let mut animated = Vec::new();
        {
            let mut encoder = ::png::Encoder::new(&mut animated, 2, 2);
            encoder.set_color(::png::ColorType::Rgba);
            encoder.set_depth(::png::BitDepth::Eight);
            encoder.set_animated(2, 0).unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0; 16]).unwrap();
            writer.write_image_data(&[1; 16]).unwrap();
        }
        std::fs::write(&source, animated).unwrap();
        assert!(import(dir.path(), &source).is_err());
        std::fs::write(&source, b"not an icon").unwrap();
        assert!(import(dir.path(), &source).is_err());
        std::fs::File::create(&source)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(import(dir.path(), &source).is_err());
        assert!(load(dir.path(), "icon-missing.png").is_err());
        #[cfg(unix)]
        {
            std::fs::create_dir_all(directory(dir.path())).unwrap();
            let link = directory(dir.path()).join("icon-link.png");
            std::os::unix::fs::symlink(&source, &link).unwrap();
            assert!(load(dir.path(), "icon-link.png").is_err());
            assert!(import(dir.path(), &link).is_err());
        }
    }
}
