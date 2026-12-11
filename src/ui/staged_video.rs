//! Preview of a video waiting in the composer's attachment list: first frame,
//! play badge and length, opening the player large before anything is sent.

use super::*;
use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

#[derive(Clone)]
struct Frame {
    png: Vec<u8>,
    duration_ms: Option<u64>,
}

thread_local! {
    /// Keyed by path, size and modification time so a replaced file is re-read.
    static FRAMES: RefCell<HashMap<String, Option<Frame>>> = RefCell::default();
}

pub(super) fn button(state: &AppState, path: &Path) -> gtk::Button {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .width_request(112)
        .height_request(80)
        .alternative_text(crate::i18n::t("preview_video"))
        .css_classes(["line-video-thumb"])
        .build();
    let overlay = gtk::Overlay::builder()
        .child(&picture)
        .css_classes(["line-video-wrap", "line-video-staged"])
        .build();
    let play_badge = gtk::Image::builder()
        .icon_name("media-playback-start-symbolic")
        .pixel_size(20)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .can_target(false)
        .css_classes(["line-video-play-badge", "line-video-staged-badge"])
        .build();
    super::theme_icons::image(&play_badge, crate::theme::icons::Key::Play);
    overlay.add_overlay(&play_badge);
    let length = gtk::Label::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .visible(false)
        .can_target(false)
        .css_classes(["caption", "line-video-staged-length"])
        .build();
    overlay.add_overlay(&length);

    let open_label = crate::i18n::t("attachment_preview_open_video");
    let button = gtk::Button::builder()
        .child(&overlay)
        .tooltip_text(&open_label)
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&open_label)]);
    let s = state.clone();
    let full_path = path.to_string_lossy().into_owned();
    let file_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    button.connect_clicked(move |_| {
        super::media::open_attachment_preview(&s, &full_path, "VIDEO", &file_name);
    });

    let apply = {
        let picture = picture.clone();
        move |frame: &Frame| {
            if let Ok(pixbuf) = Pixbuf::from_read(Cursor::new(frame.png.clone())) {
                picture.set_paintable(Some(&gdk::Texture::for_pixbuf(&pixbuf)));
            }
            if let Some(ms) = frame.duration_ms {
                length.set_text(&clock(ms));
                length.set_visible(true);
            }
        }
    };
    let key = cache_key(path);
    if let Some(frame) = FRAMES.with(|frames| frames.borrow().get(&key).cloned()) {
        if let Some(frame) = frame {
            apply(&frame);
        }
        return button;
    }
    // ffmpeg/ffprobe can take a moment on large files: keep them off the GTK thread.
    let (tx, rx) = async_channel::bounded(1);
    let source = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send_blocking(load(&source));
    });
    glib::spawn_future_local(async move {
        let Ok(frame) = rx.recv().await else {
            return;
        };
        FRAMES.with(|frames| {
            let mut frames = frames.borrow_mut();
            if frames.len() >= 32 {
                frames.clear();
            }
            frames.insert(key, frame.clone());
        });
        if let Some(frame) = frame {
            apply(&frame);
        }
    });
    button
}

fn cache_key(path: &Path) -> String {
    let (len, modified) = std::fs::metadata(path)
        .map(|meta| {
            let secs = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs());
            (meta.len(), secs)
        })
        .unwrap_or_default();
    format!("{}|{len}|{modified}", path.display())
}

fn load(path: &Path) -> Option<Frame> {
    let png = extract_frame(path)?;
    Some(Frame {
        png,
        duration_ms: ffprobe_duration_ms(path),
    })
}

/// First usable frame as PNG, at most 224px wide. Seeks a second in to skip
/// black intros, and falls back to the very first frame for shorter clips.
fn extract_frame(path: &Path) -> Option<Vec<u8>> {
    for seek in ["1", "0"] {
        let out = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-ss", seek, "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=224:-2",
                "-f",
                "image2pipe",
                "-vcodec",
                "png",
                "-",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if out.status.success() && !out.stdout.is_empty() {
            return Some(out.stdout);
        }
    }
    None
}

fn clock(ms: u64) -> String {
    let secs = ms.div_ceil(1000);
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rounds_up_and_adds_hours_only_when_needed() {
        assert_eq!(clock(500), "0:01");
        assert_eq!(clock(59_000), "0:59");
        assert_eq!(clock(61_200), "1:02");
        assert_eq!(clock(3_600_000), "1:00:00");
        assert_eq!(clock(3_725_000), "1:02:05");
    }

    #[test]
    fn frame_comes_from_clips_shorter_than_the_seek_offset() {
        let dir =
            std::env::temp_dir().join(format!("line-gtk-staged-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("short.mp4");
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=0.5:size=320x240:rate=10")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&clip)
            .status();
        if !made.is_ok_and(|status| status.success()) {
            eprintln!("skipped: ffmpeg cannot build the fixture");
            return;
        }
        let png = extract_frame(&clip).expect("frame from a half-second clip");
        let frame = image::load_from_memory(&png).unwrap();
        assert_eq!((frame.width(), frame.height()), (224, 168));
        assert!(extract_frame(&dir.join("missing.mp4")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
