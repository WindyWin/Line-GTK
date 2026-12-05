use linux_raw_sys::general::{file_dedupe_range, file_dedupe_range_info};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Shared,
    Differs,
    Unsupported,
    MissingOriginal,
    NothingToDo,
}

#[repr(C)]
struct OneDestination {
    range: file_dedupe_range,
    destination: file_dedupe_range_info,
}

#[derive(Default)]
pub struct Summary {
    pub shared: usize,
    pub skipped: usize,
    pub unsupported: usize,
}

fn open_cached(path: &Path, writable: bool) -> io::Result<std::fs::File> {
    let file = OpenOptions::new()
        .read(true)
        .write(writable)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

fn digest(path: &Path, buffer: &mut [u8]) -> io::Result<Vec<u8>> {
    let mut file = open_cached(path, false)?;
    let mut hash = glib::Checksum::new(glib::ChecksumType::Sha256).unwrap();
    loop {
        let count = file.read(buffer)?;
        if count == 0 {
            return Ok(hash.digest());
        }
        hash.update(&buffer[..count]);
    }
}

pub fn compact_cache(cache: &Path) -> io::Result<Summary> {
    let mut summary = Summary::default();
    let entries = match cache.read_dir() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(summary),
        result => result?,
    };
    let mut sizes = HashMap::new();
    for entry in entries {
        let Ok((path, meta)) = entry.and_then(|e| Ok((e.path(), e.metadata()?))) else {
            summary.skipped += 1;
            continue;
        };
        if meta.is_file()
            && meta.len() > 0
            && !path
                .file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b".")
        {
            sizes
                .entry((meta.dev(), meta.len()))
                .or_insert_with(Vec::new)
                .push(path);
        }
    }
    let mut buffer = vec![0; 128 * 1024];
    for paths in sizes.into_values().filter(|group| group.len() > 1) {
        let mut originals = HashMap::new();
        for path in paths {
            let Ok(hash) = digest(&path, &mut buffer) else {
                summary.skipped += 1;
                continue;
            };
            match originals.entry(hash) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(path);
                }
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    match compact(entry.get(), &path) {
                        Ok(Outcome::Shared) => summary.shared += 1,
                        Ok(Outcome::Unsupported) => summary.unsupported += 1,
                        Ok(Outcome::NothingToDo) => (),
                        Ok(Outcome::MissingOriginal | Outcome::Differs) => {
                            entry.insert(path);
                            summary.skipped += 1;
                        }
                        Err(_) => summary.skipped += 1,
                    }
                }
            }
        }
    }
    Ok(summary)
}

fn compact(original: &Path, saved: &Path) -> io::Result<Outcome> {
    let mut source = match open_cached(original, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Outcome::MissingOriginal),
        result => result?,
    };
    let mut target = open_cached(saved, true)?;
    let src = source.metadata()?;
    let dst = target.metadata()?;
    if !src.is_file() || !dst.is_file() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    if src.dev() != dst.dev() {
        return Ok(Outcome::Unsupported);
    }
    if src.len() != dst.len() {
        return Ok(Outcome::Differs);
    }
    if src.ino() == dst.ino() || src.len() == 0 {
        return Ok(Outcome::NothingToDo);
    }

    // Check the whole file before sharing any prefix of an edited attachment.
    let mut a = vec![0; 128 * 1024];
    let mut b = vec![0; a.len()];
    let mut remaining = src.len();
    while remaining > 0 {
        let n = remaining.min(a.len() as u64) as usize;
        source.read_exact(&mut a[..n])?;
        target.read_exact(&mut b[..n])?;
        if a[..n] != b[..n] {
            return Ok(Outcome::Differs);
        }
        remaining -= n as u64;
    }

    let mut offset = 0;
    while offset < src.len() {
        let length = (src.len() - offset).min(16 * 1024 * 1024);
        let mut request = OneDestination {
            range: file_dedupe_range {
                src_offset: offset,
                src_length: length,
                dest_count: 1,
                reserved1: 0,
                reserved2: 0,
                info: linux_raw_sys::general::__IncompleteArrayField::new(),
            },
            destination: file_dedupe_range_info {
                dest_fd: target.as_raw_fd().into(),
                dest_offset: offset,
                bytes_deduped: 0,
                status: 0,
                reserved: 0,
            },
        };
        // SAFETY: the C-layout buffer includes the one declared destination.
        // Both descriptors remain open. The kernel compares each range again.
        let rc = unsafe {
            libc::ioctl(
                source.as_raw_fd(),
                linux_raw_sys::ioctl::FIDEDUPERANGE as _,
                &mut request,
            )
        };
        let status = request.destination.status;
        if rc < 0 || status < 0 {
            let err = if rc < 0 {
                io::Error::last_os_error()
            } else {
                io::Error::from_raw_os_error(-status)
            };
            return match err.raw_os_error() {
                Some(libc::ENOTTY | libc::EOPNOTSUPP | libc::EXDEV) => Ok(Outcome::Unsupported),
                _ => Err(err),
            };
        }
        if status == 1 {
            return Ok(Outcome::Differs);
        }
        let shared = request.destination.bytes_deduped;
        if status != 0 || shared == 0 || shared > length {
            return Err(io::Error::other("Unexpected deduplication result"));
        }
        offset += shared;
    }
    Ok(Outcome::Shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_existing_cache_without_a_saved_file_or_index() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("media");
        assert_eq!(compact_cache(&cache).unwrap().shared, 0);
        std::fs::create_dir(&cache).unwrap();
        for (name, value) in [
            ("123.full.jpg", 1),
            ("456.other", 1),
            ("different.jpg", 2),
            (".partial", 1),
        ] {
            std::fs::write(cache.join(name), vec![value; 8192]).unwrap();
        }
        std::os::unix::fs::symlink(cache.join("456.other"), cache.join("link")).unwrap();
        for _ in 0..2 {
            let result = compact_cache(&cache).unwrap();
            assert_eq!(result.shared + result.unsupported, 1);
            assert_eq!(result.skipped, 0);
        }
        std::fs::write(cache.join("456.other"), b"edit").unwrap();
        assert_eq!(
            std::fs::read(cache.join("123.full.jpg")).unwrap(),
            vec![1; 8192]
        );
    }

    #[test]
    fn compact_preserves_existing_file_and_checks_all_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("cache");
        let dst = dir.path().join("saved");
        let mut bytes = vec![42; 17 * 1024 * 1024 + 17];
        std::fs::write(&dst, &bytes).unwrap();
        let inode = dst.metadata().unwrap().ino();
        assert_eq!(compact(&src, &dst).unwrap(), Outcome::MissingOriginal);
        std::fs::write(&src, &bytes).unwrap();
        assert!(matches!(
            compact(&src, &dst).unwrap(),
            Outcome::Shared | Outcome::Unsupported
        ));
        assert_eq!(dst.metadata().unwrap().ino(), inode);
        assert_eq!(std::fs::read(&dst).unwrap(), bytes);
        *bytes.last_mut().unwrap() = 7;
        std::fs::write(&dst, &bytes).unwrap();
        assert_eq!(compact(&src, &dst).unwrap(), Outcome::Differs);
        assert_eq!(*std::fs::read(&src).unwrap().last().unwrap(), 42);
        std::fs::remove_file(src).unwrap();
        assert_eq!(std::fs::read(dst).unwrap(), bytes);
    }
}
