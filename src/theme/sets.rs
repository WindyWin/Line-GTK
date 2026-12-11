//! Named appearance sets and their portable single-file packages.
//!
//! A set is a snapshot of colors, wallpapers, icons and font preference. Saved
//! manifests reference immutable files in the shared theme storage. A package is
//! the same manifest with those files embedded as base64, so it carries no paths.
use super::{Backgrounds, CustomColors, backgrounds, icons};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const EXTENSION: &str = "linetheme";
pub const MAX_NAME_CHARS: usize = 60;
const FORMAT: &str = "line-gtk-theme";
const SCHEMA_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
// Two wallpapers and every icon at their individual limits, in base64.
const MAX_PACKAGE_BYTES: u64 = 72 * 1024 * 1024;
const MAX_FAMILY_BYTES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Light,
    Dark,
}
impl Mode {
    pub fn setting(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
    /// `None` for the system mode.
    pub fn from_setting(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Text scale is an accessibility preference and deliberately not part of a set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "selection", rename_all = "snake_case")]
pub enum Font {
    #[default]
    Automatic,
    System,
    Installed {
        family: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    #[serde(deserialize_with = "super::deserialize_custom_colors")]
    pub colors: CustomColors,
    pub backgrounds: Backgrounds,
    pub icons: icons::Icons,
    pub font: Font,
}
impl Look {
    pub fn wallpapers(&self) -> impl Iterator<Item = &str> {
        [&self.backgrounds.light, &self.backgrounds.dark]
            .into_iter()
            .filter_map(|background| match background {
                super::Background::Image { asset, .. } => Some(asset.as_str()),
                _ => None,
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSet {
    pub id: String,
    pub name: String,
    /// Appearance mode to switch to when used; `None` keeps the current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    #[serde(flatten)]
    pub look: Look,
}

/// The package or manifest was written by a newer application version.
#[derive(Debug)]
pub struct NewerVersion;
impl std::fmt::Display for NewerVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("theme uses a newer schema version")
    }
}
impl std::error::Error for NewerVersion {}

pub fn directory(data_dir: &Path) -> PathBuf {
    data_dir.join("themes/sets")
}
/// IDs become file names, so only a narrow alphabet is accepted.
pub fn valid_id(id: &str) -> bool {
    id.len() <= 64
        && id.strip_prefix("set-").is_some_and(|rest| {
            !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
fn new_id() -> String {
    format!("set-{}", glib::uuid_string_random())
}
fn path(data_dir: &Path, id: &str) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(valid_id(id), "invalid theme id");
    Ok(directory(data_dir).join(format!("{id}.json")))
}
/// Trimmed, single-line and bounded; `None` when nothing readable remains.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_string())
}

fn manifest(set: &ThemeSet) -> anyhow::Result<Value> {
    let mut value = serde_json::to_value(set)?;
    value["format"] = FORMAT.into();
    value["schema_version"] = SCHEMA_VERSION.into();
    Ok(value)
}
/// Lenient loading drops damaged entries one by one, but a reference that is not
/// a plain packaged file name (a path or URL) rejects the whole manifest.
fn check_references(value: &Value) -> anyhow::Result<()> {
    for variant in ["light", "dark"] {
        let background = &value["backgrounds"][variant];
        if background["kind"] == "image" {
            anyhow::ensure!(
                background["asset"]
                    .as_str()
                    .is_some_and(|name| backgrounds::asset_path(Path::new(""), name).is_some()),
                "wallpaper does not name a theme file"
            );
        }
    }
    for entry in value["icons"].as_object().into_iter().flatten() {
        anyhow::ensure!(
            entry.1["asset"]
                .as_str()
                .is_some_and(|name| icons::asset_path(Path::new(""), name).is_some()),
            "icon does not name a theme file"
        );
    }
    Ok(())
}
fn parse(value: &Value) -> anyhow::Result<ThemeSet> {
    anyhow::ensure!(value["format"] == FORMAT, "not a LINE GTK theme");
    match value["schema_version"].as_u64() {
        Some(version) if version == u64::from(SCHEMA_VERSION) => {}
        Some(version) if version > u64::from(SCHEMA_VERSION) => return Err(NewerVersion.into()),
        _ => anyhow::bail!("unsupported theme schema"),
    }
    check_references(value)?;
    let mut set = ThemeSet::deserialize(value)?;
    anyhow::ensure!(valid_id(&set.id), "invalid theme id");
    set.name = clean_name(&set.name).ok_or_else(|| anyhow::anyhow!("theme has no name"))?;
    if let Font::Installed { family } = &set.look.font {
        anyhow::ensure!(
            !family.trim().is_empty()
                && family.len() <= MAX_FAMILY_BYTES
                && !family.chars().any(char::is_control),
            "invalid font family"
        );
    }
    Ok(set)
}

/// A regular file up to `limit` bytes. Non-blocking so a FIFO cannot hang us.
fn read_bounded(path: &Path, limit: u64) -> anyhow::Result<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    anyhow::ensure!(file.metadata()?.is_file(), "not a regular file");
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= limit, "file is too large");
    Ok(bytes)
}
/// Readers see either the previous file or the complete new one.
fn write_atomic(destination: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let folder = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("no parent folder"))?;
    let mut staged = tempfile::Builder::new()
        .prefix(".theme-")
        .tempfile_in(folder)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    staged.persist(destination)?;
    Ok(())
}
fn private_dirs(data_dir: &Path, leaf: &Path) -> std::io::Result<()> {
    crate::config::ensure_private_dir(&data_dir.join("themes"))?;
    if let Some(parent) = leaf.parent() {
        crate::config::ensure_private_dir(parent)?;
    }
    crate::config::ensure_private_dir(leaf)
}

pub fn load(data_dir: &Path, id: &str) -> anyhow::Result<ThemeSet> {
    let bytes = read_bounded(&path(data_dir, id)?, MAX_MANIFEST_BYTES)?;
    let set = parse(&serde_json::from_slice(&bytes)?)?;
    anyhow::ensure!(set.id == id, "theme id does not match its file");
    Ok(set)
}
/// Readable sets, by name. Damaged ones are left on disk and logged.
pub fn list(data_dir: &Path) -> Vec<ThemeSet> {
    let Ok(entries) = std::fs::read_dir(directory(data_dir)) else {
        return Vec::new();
    };
    let mut sets: Vec<_> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json")?;
            load(data_dir, id)
                .inspect_err(|error| tracing::warn!(%error, id, "skipping unreadable theme set"))
                .ok()
        })
        .collect();
    sets.sort_by_cached_key(|set| (set.name.to_lowercase(), set.id.clone()));
    sets
}
pub fn save(data_dir: &Path, set: &ThemeSet) -> anyhow::Result<()> {
    let destination = path(data_dir, &set.id)?;
    let bytes = serde_json::to_vec_pretty(&manifest(set)?)?;
    anyhow::ensure!(
        bytes.len() as u64 <= MAX_MANIFEST_BYTES,
        "theme manifest is too large"
    );
    private_dirs(data_dir, &directory(data_dir))?;
    write_atomic(&destination, &bytes)
}
pub fn create(
    data_dir: &Path,
    name: &str,
    mode: Option<Mode>,
    look: Look,
) -> anyhow::Result<ThemeSet> {
    let set = ThemeSet {
        id: new_id(),
        name: clean_name(name).ok_or_else(|| anyhow::anyhow!("theme has no name"))?,
        mode,
        look,
    };
    save(data_dir, &set)?;
    Ok(set)
}
pub fn rename(data_dir: &Path, id: &str, name: &str) -> anyhow::Result<ThemeSet> {
    let mut set = load(data_dir, id)?;
    set.name = clean_name(name).ok_or_else(|| anyhow::anyhow!("theme has no name"))?;
    save(data_dir, &set)?;
    Ok(set)
}
/// Removes only the manifest. Files it used are reclaimed later by [`sweep`].
pub fn delete(data_dir: &Path, id: &str) -> anyhow::Result<()> {
    std::fs::remove_file(path(data_dir, id)?)?;
    Ok(())
}

/// Write a self-contained package. A missing or damaged file fails the export
/// rather than producing a package that looks different from the set.
pub fn export(data_dir: &Path, set: &ThemeSet, destination: &Path) -> anyhow::Result<()> {
    let mut assets = serde_json::Map::new();
    for name in set.look.wallpapers() {
        let source = backgrounds::asset_path(data_dir, name)
            .ok_or_else(|| anyhow::anyhow!("invalid wallpaper"))?;
        backgrounds::load(data_dir, name)?;
        let bytes = read_bounded(&source, backgrounds::MAX_BYTES)?;
        assets.insert(name.into(), glib::base64_encode(&bytes).as_str().into());
    }
    for entry in set.look.icons.0.values() {
        let source = icons::asset_path(data_dir, &entry.asset)
            .ok_or_else(|| anyhow::anyhow!("invalid icon"))?;
        icons::load(data_dir, &entry.asset)?;
        let bytes = read_bounded(&source, icons::MAX_BYTES)?;
        assets.insert(
            entry.asset.clone(),
            glib::base64_encode(&bytes).as_str().into(),
        );
    }
    let mut package = manifest(set)?;
    package["assets"] = assets.into();
    write_atomic(destination, &serde_json::to_vec_pretty(&package)?)
}

/// A fully validated package waiting to be installed. Dropping it discards it.
#[derive(Debug)]
pub struct Staged {
    pub set: ThemeSet,
    folder: tempfile::TempDir,
}

fn unpack(
    package: &Value,
    folder: &Path,
    name: &str,
    limit: u64,
    import: fn(&Path, &Path) -> anyhow::Result<String>,
) -> anyhow::Result<String> {
    let encoded = package["assets"][name]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("package is missing {name}"))?;
    anyhow::ensure!(
        encoded.len() as u64 <= limit.div_ceil(3) * 4,
        "packaged file is too large"
    );
    let mut source = tempfile::NamedTempFile::new_in(folder)?;
    source.write_all(&glib::base64_decode(encoded))?;
    // The same decoder limits and format checks as a file chosen in an editor.
    import(folder, source.path())
}

/// Validate a package and every file in it without touching installed themes.
/// Call on a worker.
pub fn stage(data_dir: &Path, source: &Path) -> anyhow::Result<Staged> {
    let package: Value = serde_json::from_slice(&read_bounded(source, MAX_PACKAGE_BYTES)?)?;
    let mut set = parse(&package)?;
    private_dirs(data_dir, &directory(data_dir))?;
    let folder = tempfile::Builder::new()
        .prefix("staging-")
        .tempdir_in(data_dir.join("themes"))?;
    let mut renamed = HashMap::new();
    for variant in [false, true] {
        if let super::Background::Image { asset, .. } = set.look.backgrounds.variant_mut(variant) {
            if !renamed.contains_key(asset) {
                let new = unpack(
                    &package,
                    folder.path(),
                    asset,
                    backgrounds::MAX_BYTES,
                    backgrounds::import,
                )?;
                renamed.insert(asset.clone(), new);
            }
            *asset = renamed[asset].clone();
        }
    }
    for entry in set.look.icons.0.values_mut() {
        if !renamed.contains_key(&entry.asset) {
            let new = unpack(
                &package,
                folder.path(),
                &entry.asset,
                icons::MAX_BYTES,
                icons::import,
            )?;
            renamed.insert(entry.asset.clone(), new);
        }
        entry.asset = renamed[&entry.asset].clone();
    }
    Ok(Staged { set, folder })
}

/// Publish a staged package. `copy_name` installs it alongside a set with the
/// same ID; `None` keeps the ID, replacing that set only once the new files and
/// manifest are completely written.
pub fn install(
    data_dir: &Path,
    staged: Staged,
    copy_name: Option<&str>,
) -> anyhow::Result<ThemeSet> {
    let Staged { mut set, folder } = staged;
    if let Some(name) = copy_name {
        set.id = new_id();
        set.name = clean_name(name).ok_or_else(|| anyhow::anyhow!("theme has no name"))?;
    }
    let mut files: Vec<(PathBuf, PathBuf)> = Vec::new();
    let wallpapers: HashSet<_> = set.look.wallpapers().collect();
    for name in wallpapers {
        files.extend(
            backgrounds::asset_path(folder.path(), name)
                .zip(backgrounds::asset_path(data_dir, name)),
        );
    }
    let artwork: HashSet<_> = set.look.icons.0.values().map(|e| &e.asset).collect();
    for name in artwork {
        files.extend(icons::asset_path(folder.path(), name).zip(icons::asset_path(data_dir, name)));
    }
    let mut published = Vec::new();
    let result = (|| {
        for (from, to) in &files {
            if let Some(parent) = to.parent() {
                private_dirs(data_dir, parent)?;
            }
            anyhow::ensure!(!to.exists(), "theme file already exists");
            std::fs::rename(from, to)?;
            published.push(to.clone());
        }
        save(data_dir, &set)
    })();
    if let Err(error) = result {
        for path in published {
            let _ = std::fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(set)
}

fn collect_strings(value: &Value, into: &mut HashSet<String>) {
    match value {
        Value::String(text) => {
            into.insert(text.clone());
        }
        Value::Array(values) => values.iter().for_each(|v| collect_strings(v, into)),
        Value::Object(map) => map.values().for_each(|v| collect_strings(v, into)),
        _ => {}
    }
}
/// Every string in settings and saved sets, or `None` if any of them cannot be
/// read: then nothing is provably unused.
fn referenced(data_dir: &Path) -> Option<HashSet<String>> {
    let mut strings = HashSet::new();
    let mut files = vec![crate::config::AppConfig::path(data_dir)];
    match std::fs::read_dir(directory(data_dir)) {
        Ok(entries) => {
            for entry in entries {
                let path = entry.ok()?.path();
                if path.extension().is_some_and(|e| e == "json") {
                    files.push(path);
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    for file in files {
        let value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        collect_strings(&value, &mut strings);
    }
    Some(strings)
}
/// Delete wallpapers and icons that neither settings nor a saved set mention.
/// Run at startup, before any editor holds an unsaved reference; `min_age` also
/// protects files another running instance has only just imported.
pub fn sweep(data_dir: &Path, min_age: Duration) -> usize {
    let Some(used) = referenced(data_dir) else {
        return 0;
    };
    let mut removed = 0;
    type Validate = fn(&Path, &str) -> Option<PathBuf>;
    let pools: [(PathBuf, Validate); 2] = [
        (backgrounds::directory(data_dir), backgrounds::asset_path),
        (icons::directory(data_dir), icons::asset_path),
    ];
    for (folder, owned) in pools {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age >= min_age);
            if old
                && !used.contains(&name)
                && owned(data_dir, &name).is_some()
                && std::fs::remove_file(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(test)]
#[path = "sets_tests.rs"]
mod tests;
