//! Turn a folder chosen in the attachment picker into something LINE can
//! carry: one `.zip` of the whole folder, or the list of its files.
//!
//! LINE has no folder message, so the composer either packs the folder or adds
//! its files one by one. Nothing here touches GTK; the picker runs it on a
//! worker thread.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

/// How much of a folder one pick may take. The walk stops as soon as a limit
/// is passed, so choosing the home folder by mistake fails quickly instead of
/// reading every file on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_files: usize,
    pub max_bytes: u64,
}

/// Packing into one archive: keeps the archive far below the 4 GiB and
/// 65 535-entry points where zip needs its 64-bit extension.
pub const ZIP_LIMITS: Limits = Limits {
    max_files: 10_000,
    max_bytes: 1024 * 1024 * 1024,
};

/// Adding files one by one: each file becomes its own message.
pub const SEPARATE_LIMITS: Limits = Limits {
    max_files: 50,
    max_bytes: 1024 * 1024 * 1024,
};

#[derive(Debug)]
pub enum FolderError {
    /// The folder has no file to send.
    Empty,
    TooManyFiles {
        limit: usize,
    },
    TooLarge {
        limit: u64,
    },
    Io(io::Error),
}

impl std::fmt::Display for FolderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("the folder has no files"),
            Self::TooManyFiles { limit } => write!(f, "more than {limit} files"),
            Self::TooLarge { limit } => write!(f, "larger than {} MiB", limit / (1024 * 1024)),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FolderError {}

impl From<io::Error> for FolderError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    /// Path inside the folder, using `/`, without the folder's own name.
    pub relative: String,
    pub size: u64,
}

/// What a walk found. `skipped` counts links, devices, sockets and anything
/// that could not be read; they are left out rather than followed.
#[derive(Debug, Default)]
pub struct Scan {
    pub files: Vec<FileEntry>,
    pub directories: Vec<String>,
    pub skipped: usize,
}

fn hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Walks `root` in name order, each folder's files before its subfolders. Symbolic links are never followed, so a link
/// cannot pull files from outside the chosen folder or loop forever.
pub fn scan(root: &Path, include_hidden: bool, limits: Limits) -> Result<Scan, FolderError> {
    let mut found = Scan::default();
    let mut bytes = 0u64;
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = pending.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            // The chosen folder itself must be readable.
            Err(error) if prefix.is_empty() => return Err(error.into()),
            Err(_) => {
                found.skipped += 1;
                continue;
            }
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|entry| entry.file_name());
        let mut subdirectories = Vec::new();
        for entry in entries {
            let name = entry.file_name();
            if !include_hidden && hidden(&name) {
                continue;
            }
            let relative = format!("{prefix}{}", name.to_string_lossy());
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                found.skipped += 1;
                continue;
            };
            let kind = meta.file_type();
            if kind.is_dir() {
                found.directories.push(relative.clone());
                subdirectories.push((entry.path(), format!("{relative}/")));
            } else if kind.is_file() {
                if found.files.len() >= limits.max_files {
                    return Err(FolderError::TooManyFiles {
                        limit: limits.max_files,
                    });
                }
                bytes = bytes.saturating_add(meta.len());
                if bytes > limits.max_bytes {
                    return Err(FolderError::TooLarge {
                        limit: limits.max_bytes,
                    });
                }
                found.files.push(FileEntry {
                    path: entry.path(),
                    relative,
                    size: meta.len(),
                });
            } else {
                found.skipped += 1;
            }
        }
        // A folder's own files come first, then its subfolders in name order.
        pending.extend(subdirectories.into_iter().rev());
    }
    if found.files.is_empty() {
        return Err(FolderError::Empty);
    }
    found
        .directories
        .sort_by(|a, b| a.split('/').cmp(b.split('/')));
    Ok(found)
}

/// `Photos` becomes `Photos.zip`. A folder whose name cannot be used (the
/// file system root) becomes `folder.zip`.
pub fn archive_name(root: &Path) -> String {
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "folder".to_string());
    format!("{name}.zip")
}

/// Formats whose data is already compressed: storing them as they are is as
/// small and much faster than compressing them again.
fn already_compressed(path: &Path) -> bool {
    const EXTENSIONS: &[&str] = &[
        "7z", "aac", "avif", "bz2", "docx", "epub", "flac", "gif", "gz", "heic", "jpeg", "jpg",
        "m4a", "m4v", "mkv", "mov", "mp3", "mp4", "odp", "ods", "odt", "ogg", "opus", "png",
        "pptx", "rar", "webm", "webp", "xlsx", "xz", "zip", "zst",
    ];
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

fn modified(meta: &fs::Metadata) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    let Ok(time) = meta.modified() else {
        return zip::DateTime::default();
    };
    let local: chrono::DateTime<chrono::Local> = time.into();
    let (Ok(year), Ok(month), Ok(day), Ok(hour), Ok(minute), Ok(second)) = (
        u16::try_from(local.year()),
        u8::try_from(local.month()),
        u8::try_from(local.day()),
        u8::try_from(local.hour()),
        u8::try_from(local.minute()),
        u8::try_from(local.second()),
    ) else {
        return zip::DateTime::default();
    };
    // Zip dates start in 1980; older files keep the default date.
    zip::DateTime::from_date_and_time(year, month, day, hour, minute, second).unwrap_or_default()
}

/// Writes `scan` into a zip at `destination`, with every entry under the
/// folder's own name, as file managers do. The archive appears under its
/// final name only once it is complete.
pub fn write_zip(root: &Path, scan: &Scan, destination: &Path) -> io::Result<()> {
    let top = archive_name(root);
    let top = top.trim_end_matches(".zip");
    let partial = destination.with_extension("zip.part");
    let result = (|| {
        let mut writer = zip::ZipWriter::new(BufWriter::new(File::create(&partial)?));
        let folder = SimpleFileOptions::default().unix_permissions(0o755);
        writer.add_directory(format!("{top}/"), folder)?;
        for directory in &scan.directories {
            writer.add_directory(format!("{top}/{directory}/"), folder)?;
        }
        for file in &scan.files {
            let mut source = File::open(&file.path)?;
            let meta = source.metadata()?;
            let method = if already_compressed(&file.path) {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .last_modified_time(modified(&meta))
                .unix_permissions(unix_mode(&meta));
            writer.start_file(format!("{top}/{}", file.relative), options)?;
            io::copy(&mut source, &mut writer)?;
        }
        let mut output = writer.finish()?;
        output.flush()?;
        output.get_ref().sync_all()?;
        Ok::<_, io::Error>(())
    })();
    match result {
        Ok(()) => fs::rename(&partial, destination),
        Err(error) => {
            let _ = fs::remove_file(&partial);
            Err(error)
        }
    }
}

#[cfg(unix)]
fn unix_mode(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    // Keep the executable bit; never carry setuid or sticky bits.
    meta.permissions().mode() & 0o777 | 0o600
}

#[cfg(not(unix))]
fn unix_mode(_: &fs::Metadata) -> u32 {
    0o644
}

#[derive(Debug)]
pub struct Packed {
    pub archive: PathBuf,
    pub skipped: usize,
}

/// Packs `root` into `<directory>/<folder name>.zip`, hidden files included,
/// so the archive matches the folder the person chose.
pub fn pack(root: &Path, directory: &Path) -> Result<Packed, FolderError> {
    let found = scan(root, true, ZIP_LIMITS)?;
    fs::create_dir_all(directory)?;
    let archive = directory.join(archive_name(root));
    write_zip(root, &found, &archive)?;
    Ok(Packed {
        archive,
        skipped: found.skipped,
    })
}

/// The folder's own files, hidden ones left out, for adding one by one.
pub fn separate_files(root: &Path) -> Result<Scan, FolderError> {
    scan(root, false, SEPARATE_LIMITS)
}

/// Removes leftover archives older than `age` from `parent`, where each pick
/// gets its own subfolder. An archive is removed as soon as it is sent; this
/// catches ones that were taken off the draft or never sent.
pub fn prune(parent: &Path, age: std::time::Duration) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.filter_map(Result::ok) {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let old = meta
            .modified()
            .ok()
            .and_then(|time| now.duration_since(time).ok())
            .is_some_and(|elapsed| elapsed > age);
        if old && meta.is_dir() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// After `archive` has been copied for sending, drop it and its subfolder when
/// it is one this module made under `parent`.
pub fn discard_sent(parent: &Path, archive: &Path) {
    let Some(directory) = archive.parent() else {
        return;
    };
    if directory.parent() != Some(parent) {
        return;
    }
    let _ = fs::remove_file(archive);
    let _ = fs::remove_dir(directory);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn folder(name: &str) -> (tempfile::TempDir, PathBuf) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join(name);
        fs::create_dir_all(root.join("sub/deeper")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join("b.txt"), "bravo ".repeat(200)).unwrap();
        fs::write(root.join("a.jpg"), [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]).unwrap();
        fs::write(root.join("sub/c.txt"), "charlie").unwrap();
        fs::write(root.join("sub/deeper/d.txt"), "delta").unwrap();
        fs::write(root.join(".hidden"), "secret-ish").unwrap();
        fs::write(root.join(".git/HEAD"), "ref").unwrap();
        (base, root)
    }

    fn names(scan: &Scan) -> Vec<&str> {
        scan.files
            .iter()
            .map(|file| file.relative.as_str())
            .collect()
    }

    #[test]
    fn scans_files_before_subfolders_in_name_order() {
        let (_base, root) = folder("Trip");
        let found = scan(&root, true, ZIP_LIMITS).unwrap();
        assert_eq!(
            names(&found),
            [
                ".hidden",
                "a.jpg",
                "b.txt",
                ".git/HEAD",
                "sub/c.txt",
                "sub/deeper/d.txt"
            ]
        );
        assert_eq!(found.directories, [".git", "empty", "sub", "sub/deeper"]);
        assert_eq!(found.skipped, 0);
    }

    #[test]
    fn separate_files_leave_hidden_files_out() {
        let (_base, root) = folder("Trip");
        let found = separate_files(&root).unwrap();
        assert_eq!(
            names(&found),
            ["a.jpg", "b.txt", "sub/c.txt", "sub/deeper/d.txt"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_are_skipped_not_followed() {
        let (base, root) = folder("Trip");
        let outside = base.path().join("outside.txt");
        fs::write(&outside, "not in the folder").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("sub/loop")).unwrap();
        let found = scan(&root, true, ZIP_LIMITS).unwrap();
        assert!(!names(&found).iter().any(|name| name.contains("link")));
        assert!(!found.directories.iter().any(|dir| dir.contains("loop")));
        assert_eq!(found.skipped, 2);
    }

    #[test]
    fn limits_stop_the_walk() {
        let (_base, root) = folder("Trip");
        let few = Limits {
            max_files: 3,
            max_bytes: u64::MAX,
        };
        assert!(matches!(
            scan(&root, true, few),
            Err(FolderError::TooManyFiles { limit: 3 })
        ));
        let small = Limits {
            max_files: 100,
            max_bytes: 100,
        };
        assert!(matches!(
            scan(&root, true, small),
            Err(FolderError::TooLarge { limit: 100 })
        ));
    }

    #[test]
    fn a_folder_without_files_is_refused() {
        let base = tempfile::tempdir().unwrap();
        fs::create_dir_all(base.path().join("only/dirs")).unwrap();
        assert!(matches!(
            scan(&base.path().join("only"), true, ZIP_LIMITS),
            Err(FolderError::Empty)
        ));
        fs::write(base.path().join("only/.dotfile"), "x").unwrap();
        assert!(matches!(
            separate_files(&base.path().join("only")),
            Err(FolderError::Empty)
        ));
    }

    #[test]
    fn archive_names_follow_the_folder() {
        assert_eq!(archive_name(Path::new("/home/a/Ảnh Tết")), "Ảnh Tết.zip");
        assert_eq!(archive_name(Path::new("/")), "folder.zip");
    }

    #[test]
    fn packs_the_whole_folder_under_its_name() {
        let (base, root) = folder("Ảnh Tết");
        let out = base.path().join("out/1");
        let packed = pack(&root, &out).unwrap();
        assert_eq!(packed.archive, out.join("Ảnh Tết.zip"));
        assert_eq!(packed.skipped, 0);
        assert!(!out.join("Ảnh Tết.zip.part").exists());

        let mut archive = zip::ZipArchive::new(File::open(&packed.archive).unwrap()).unwrap();
        let mut entries: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        entries.sort();
        assert_eq!(
            entries,
            [
                "Ảnh Tết/",
                "Ảnh Tết/.git/",
                "Ảnh Tết/.git/HEAD",
                "Ảnh Tết/.hidden",
                "Ảnh Tết/a.jpg",
                "Ảnh Tết/b.txt",
                "Ảnh Tết/empty/",
                "Ảnh Tết/sub/",
                "Ảnh Tết/sub/c.txt",
                "Ảnh Tết/sub/deeper/",
                "Ảnh Tết/sub/deeper/d.txt",
            ]
        );
        let mut text = String::new();
        archive
            .by_name("Ảnh Tết/b.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "bravo ".repeat(200));
        assert_eq!(
            archive.by_name("Ảnh Tết/b.txt").unwrap().compression(),
            CompressionMethod::Deflated
        );
        assert_eq!(
            archive.by_name("Ảnh Tết/a.jpg").unwrap().compression(),
            CompressionMethod::Stored
        );
    }

    #[test]
    fn sent_archives_and_old_leftovers_are_removed() {
        let base = tempfile::tempdir().unwrap();
        let parent = base.path().join("folders");
        let (_src, root) = folder("Trip");
        let packed = pack(&root, &parent.join("1")).unwrap();
        // Something else in the cache is never touched.
        let other = base.path().join("paste.png");
        fs::write(&other, "x").unwrap();
        discard_sent(&parent, &other);
        assert!(other.exists());
        discard_sent(&parent, &packed.archive);
        assert!(!parent.join("1").exists());

        pack(&root, &parent.join("2")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        prune(&parent, std::time::Duration::from_secs(3600));
        assert!(parent.join("2/Trip.zip").exists());
        prune(&parent, std::time::Duration::ZERO);
        assert!(!parent.join("2").exists());
    }
}
