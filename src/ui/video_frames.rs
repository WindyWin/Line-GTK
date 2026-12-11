//! Short silent videos (profile pictures and covers), played the way animated
//! stickers are: ffmpeg unpacks the frames and a timer shows them in turn. No
//! media player is involved, because GStreamer (1.28) can crash the whole app
//! when a looping player is destroyed.

use super::*;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

const FPS: u32 = 15;
/// Frames stay in memory, so only this much of a longer video is kept.
const MAX_SECONDS: u32 = 6;

/// A picture that can loop a video. It stops, and frees the frames, when the
/// picture leaves the screen for good.
#[derive(Clone, Default)]
pub(super) struct Clip {
    picture: glib::WeakRef<gtk::Picture>,
    /// The file being played. The timer of any other one ends itself.
    playing: Rc<RefCell<Option<Rc<str>>>>,
}

impl Clip {
    pub(super) fn new(picture: &gtk::Picture) -> Self {
        let clip = Clip {
            picture: picture.downgrade(),
            playing: Rc::default(),
        };
        let closed = clip.clone();
        picture.connect_unrealize(move |_| closed.stop());
        clip
    }

    pub(super) fn picture(&self) -> Option<gtk::Picture> {
        self.picture.upgrade()
    }

    pub(super) fn path(&self) -> Option<String> {
        self.playing.borrow().as_deref().map(str::to_string)
    }

    /// Stop on the frame that is showing.
    pub(super) fn stop(&self) {
        self.playing.take();
    }

    fn is_playing(&self, path: &Rc<str>) -> bool {
        self.playing
            .borrow()
            .as_ref()
            .is_some_and(|playing| Rc::ptr_eq(playing, path))
    }

    /// Loop the video, cropped to fill `width` by `height` pixels. The picture
    /// is shown once the first frame is ready, and left alone if there is none.
    pub(super) fn play(&self, path: &str, width: i32, height: i32) {
        self.stop();
        // The screen may have been closed while the file was on its way.
        if self.picture().and_then(|picture| picture.root()).is_none() {
            return;
        }
        let path: Rc<str> = path.into();
        *self.playing.borrow_mut() = Some(path.clone());
        let (sender, receiver) = async_channel::bounded(1);
        let file = path.to_string();
        std::thread::spawn(move || {
            let _ = sender.send_blocking(decode(&file, width, height));
        });
        let clip = self.clone();
        glib::spawn_future_local(async move {
            let frames = receiver.recv().await.unwrap_or_default();
            if !clip.is_playing(&path) {
                return;
            }
            let textures: Vec<gdk::Texture> = frames
                .into_iter()
                .map(|rgba| {
                    gdk::MemoryTexture::new(
                        width,
                        height,
                        gdk::MemoryFormat::R8g8b8a8,
                        &glib::Bytes::from_owned(rgba),
                        width as usize * 4,
                    )
                    .upcast()
                })
                .collect();
            let (Some(picture), Some(first)) = (clip.picture(), textures.first()) else {
                clip.stop();
                return;
            };
            picture.set_paintable(Some(first));
            picture.set_visible(true);
            let mut next = 0;
            glib::timeout_add_local(Duration::from_secs(1) / FPS, move || {
                let Some(picture) = clip.picture().filter(|_| clip.is_playing(&path)) else {
                    return glib::ControlFlow::Break;
                };
                // Nothing to draw while the window is hidden.
                if picture.is_mapped() {
                    next = (next + 1) % textures.len();
                    picture.set_paintable(Some(&textures[next]));
                }
                glib::ControlFlow::Continue
            });
        });
    }
}

/// The video's frames as RGBA, or none if ffmpeg cannot read it.
fn decode(path: &str, width: i32, height: i32) -> Vec<Vec<u8>> {
    let filter = format!(
        "fps={FPS},scale={width}:{height}:force_original_aspect_ratio=increase,\
         crop={width}:{height}"
    );
    let child = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-threads", "2", "-i"])
        .arg(path)
        .args(["-an", "-vf", &filter, "-frames:v"])
        .arg((FPS * MAX_SECONDS).to_string())
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    let mut frames = Vec::new();
    if let Some(mut output) = child.stdout.take() {
        loop {
            let mut frame = vec![0; width as usize * height as usize * 4];
            if output.read_exact(&mut frame).is_err() {
                break;
            }
            frames.push(frame);
        }
    }
    let _ = child.wait();
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_becomes_frames_of_the_asked_size() {
        let dir =
            std::env::temp_dir().join(format!("line-gtk-video-frames-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("long.mp4");
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=8:size=160x120:rate=10")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&video)
            .status();
        if !made.is_ok_and(|status| status.success()) {
            eprintln!("skipped: ffmpeg cannot build the fixture");
            return;
        }
        let frames = decode(video.to_str().unwrap(), 36, 64);
        // Eight seconds are cut to the limit.
        assert_eq!(frames.len(), (FPS * MAX_SECONDS) as usize);
        assert!(frames.iter().all(|frame| frame.len() == 36 * 64 * 4));
        assert!(decode(dir.join("missing.mp4").to_str().unwrap(), 36, 64).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
