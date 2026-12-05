use crate::i18n;
use gtk::prelude::*;
use std::{cell::Cell, f64::consts::TAU, fs, io, path::Path, process::Command, rc::Rc};

const CATEGORIES: [(&str, [f64; 3]); 5] = [
    ("storage_media", [0.16, 0.45, 0.78]),
    ("cache_avatars", [0.10, 0.61, 0.52]),
    ("cache_stickers", [0.89, 0.59, 0.13]),
    ("cache_messages", [0.58, 0.39, 0.73]),
    ("storage_other", [0.46, 0.50, 0.55]),
];

#[derive(Default)]
struct Usage {
    sizes: [u64; 5],
    sharing: Option<Sharing>,
}

#[derive(Debug, PartialEq)]
struct Sharing {
    shared: u64,
    distinct: u64,
    saved: u64,
    total: u64,
}

fn parse_sharing(output: &str) -> Option<Sharing> {
    let mut columns = output.lines().nth(1)?.split_whitespace();
    let total: u64 = columns.next()?.parse().ok()?;
    let exclusive: u64 = columns.next()?.parse().ok()?;
    let shared: u64 = columns.next()?.parse().ok()?;
    let distinct = exclusive.checked_add(shared)?;
    // All three columns count extents. Logical file lengths also include holes
    // and omit block rounding, so they cannot serve as this baseline.
    let saved = total.checked_sub(distinct)?;
    Some(Sharing {
        shared,
        distinct,
        saved,
        total,
    })
}

fn sizes(path: &Path) -> io::Result<u64> {
    let meta = path.symlink_metadata()?;
    if meta.is_dir() {
        return fs::read_dir(path)?.try_fold(0, |sum, entry| Ok(sum + sizes(&entry?.path())?));
    }
    Ok(if meta.is_file() { meta.len() } else { 0 })
}

fn sharing(path: &Path) -> Option<Sharing> {
    if rustix::fs::statfs(path).ok()?.f_type as u64 != libc::BTRFS_SUPER_MAGIC as u64 {
        return None;
    }
    let output = Command::new("btrfs")
        .args(["filesystem", "du", "-s", "--raw", "--"])
        .arg(path)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if !output.status.success() || !output.stderr.is_empty() {
        return None;
    }
    parse_sharing(&String::from_utf8_lossy(&output.stdout))
}

fn measure(path: &Path) -> io::Result<Usage> {
    let mut usage = Usage::default();
    let entries = match fs::read_dir(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(usage),
        result => result?,
    };
    for entry in entries {
        let entry = entry?;
        let index = match entry.file_name().to_str() {
            Some("media") => 0,
            Some("avatars") => 1,
            Some("stickers") => 2,
            Some("messages") => 3,
            _ => 4,
        };
        usage.sizes[index] += sizes(&entry.path())?;
    }
    usage.sharing = sharing(path);
    Ok(usage)
}

fn size(bytes: u64) -> String {
    glib::format_size_full(bytes, glib::FormatSizeFlags::IEC_UNITS).into()
}

fn render(container: &gtk::Box, usage: Usage) {
    let total = usage.sizes.iter().sum::<u64>();
    if let Some(stats) = usage.sharing {
        let fraction = if stats.total == 0 {
            0.0
        } else {
            stats.saved as f64 / stats.total as f64
        };
        let saved = i18n::tf(
            "storage_saved",
            &[
                ("size", &size(stats.saved)),
                ("percent", &format!("{:.1}", fraction * 100.0)),
            ],
        );
        container.append(
            &gtk::Label::builder()
                .xalign(0.0)
                .wrap(true)
                .css_classes(["heading"])
                .label(&saved)
                .build(),
        );
        let bar = gtk::ProgressBar::builder().fraction(fraction).build();
        bar.update_property(&[gtk::accessible::Property::Label(&saved)]);
        container.append(&bar);
        container.append(
            &gtk::Label::builder()
                .xalign(0.0)
                .wrap(true)
                .label(i18n::tf(
                    "storage_distinct",
                    &[
                        ("size", &size(stats.distinct)),
                        ("shared", &size(stats.shared)),
                    ],
                ))
                .build(),
        );
    }
    let header = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .css_classes(["heading"])
        .label(i18n::tf("storage_files", &[("size", &size(total))]))
        .build();
    container.append(&header);
    if total == 0 {
        return;
    }
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let chart = gtk::DrawingArea::builder()
        .content_width(80)
        .content_height(80)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .valign(gtk::Align::Center)
        .build();
    chart.set_draw_func(move |_, cr, width, height| {
        let mut angle = -TAU / 4.0;
        let radius = width.min(height) as f64 * 0.39;
        cr.set_line_width(radius * 0.42);
        for ((_, [r, g, b]), bytes) in CATEGORIES.iter().zip(usage.sizes) {
            let end = angle + TAU * bytes as f64 / total as f64;
            cr.set_source_rgb(*r, *g, *b);
            cr.arc(width as f64 / 2.0, height as f64 / 2.0, radius, angle, end);
            let _ = cr.stroke();
            angle = end;
        }
    });
    body.append(&chart);
    let legend = gtk::Box::new(gtk::Orientation::Vertical, 4);
    legend.set_hexpand(true);
    for ((key, [r, g, b]), bytes) in CATEGORIES.iter().zip(usage.sizes) {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let dot = gtk::DrawingArea::builder()
            .content_height(10)
            .content_width(10)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .valign(gtk::Align::Center)
            .build();
        let color = (*r, *g, *b);
        dot.set_draw_func(move |_, cr, _, _| {
            cr.set_source_rgb(color.0, color.1, color.2);
            cr.arc(5.0, 5.0, 4.0, 0.0, TAU);
            let _ = cr.fill();
        });
        line.append(&dot);
        let name = gtk::Label::builder()
            .label(i18n::t(key))
            .xalign(0.0)
            .wrap(true)
            .hexpand(true)
            .build();
        line.append(&name);
        let value = format!(
            "{}  ·  {:.1}%",
            size(bytes),
            bytes as f64 * 100.0 / total as f64
        );
        line.append(&gtk::Label::new(Some(&value)));
        legend.append(&line);
    }
    body.append(&legend);
    container.append(&body);
}

pub(super) fn add(page: &libadwaita::PreferencesPage, cache: std::path::PathBuf) -> Rc<dyn Fn()> {
    use libadwaita::prelude::*;
    let group = libadwaita::PreferencesGroup::builder()
        .title(i18n::t("storage_usage"))
        .build();
    let button = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(i18n::t("storage_refresh"))
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&i18n::t(
        "storage_refresh",
    ))]);
    group.set_header_suffix(Some(&button));
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .margin_bottom(8)
        .build();
    group.add(&content);
    page.add(&group);
    let generation = Rc::new(Cell::new(0u64));
    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        let version = generation.get() + 1;
        generation.set(version);
        let cache = cache.clone();
        let content = content.clone();
        let generation = generation.clone();
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || measure(&cache)).await;
            if generation.get() != version {
                return;
            }
            while let Some(child) = content.first_child() {
                content.remove(&child);
            }
            match result {
                Ok(Ok(usage)) => render(&content, usage),
                _ => content.append(&gtk::Label::new(Some(&i18n::t("storage_failed")))),
            }
        });
    });
    let mapped = refresh.clone();
    page.connect_map(move |_| mapped());
    let clicked = refresh.clone();
    button.connect_clicked(move |_| clicked());
    refresh
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn savings_count_only_repeated_extents_within_the_cache() {
        let sample =
            |line: &str| parse_sharing(&format!("Total Exclusive Set shared Filename\n{line}"));
        assert_eq!(
            sample("1000 300 200 /cache"),
            Some(Sharing {
                total: 1000,
                distinct: 500,
                shared: 200,
                saved: 500
            })
        );
        assert_eq!(sample("500 300 200 /cache").unwrap().saved, 0);
        assert_eq!(sample("0 0 0 /cache").unwrap().saved, 0);
        assert!(sample("90 60 50 /cache").is_none());
    }
    #[test]
    fn counts_nested_files_and_other_data_without_following_links() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        fs::create_dir_all(path.join("media/old")).unwrap();
        fs::write(path.join("media/old/photo"), [0; 40]).unwrap();
        fs::write(path.join("chats.json"), [0; 7]).unwrap();
        std::os::unix::fs::symlink(path, path.join("media/cycle")).unwrap();
        assert_eq!(measure(path).unwrap().sizes, [40, 0, 0, 0, 7]);
        assert_eq!(measure(&path.join("missing")).unwrap().sizes, [0; 5]);
    }
}
