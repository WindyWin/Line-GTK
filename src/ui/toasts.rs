//! Toasts that show their text exactly as written.
//!
//! AdwToast parses its title as Pango markup by default. Error text, file
//! paths and chat names can hold `<`, `>` or `&` (a server error such as
//! `body=<>`, a folder called `Tom & Jerry`), and then markup parsing fails
//! and the toast is dropped with only a GTK warning on the terminal.
//!
//! Ported from Smiffeed/Line-GTK@5c1b68f (Smiffeed), widened from the one
//! `toast()` helper to every toast in the app.

/// A toast whose title is plain text, never markup.
pub(crate) fn plain(text: &str) -> libadwaita::Toast {
    let toast = libadwaita::Toast::new(text);
    toast.set_use_markup(false);
    toast
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every toast is made through `plain`, so new code cannot bring back a
    /// toast that markup parsing silently drops.
    #[test]
    fn every_toast_is_built_as_plain_text() {
        fn scan(dir: &Path, offenders: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(&path, offenders);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !path.ends_with("ui/toasts.rs")
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    if source.contains("Toast::new(") {
                        offenders.push(path.display().to_string());
                    }
                }
            }
        }
        let mut offenders = Vec::new();
        scan(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut offenders,
        );
        assert!(
            offenders.is_empty(),
            "use crate::ui::toasts::plain instead of Toast::new in {offenders:?}"
        );
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn fixture_markup_characters_stay_as_text() {
        libadwaita::init().unwrap();
        for text in ["body=<>", "Tom & Jerry", "<b>not bold</b>"] {
            let toast = super::plain(text);
            assert!(!toast.uses_markup());
            assert_eq!(toast.title().as_deref(), Some(text));
        }
    }
}
