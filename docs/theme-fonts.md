# Typography

Milestone 4 replaces the family-name entry with a searchable list of installed Pango families, Automatic and System default choices, a multilingual sample, and missing-font feedback. Text scale remains an independent 60–140% accessibility preference. Family changes never reset it. All new interface strings are translated into English, Vietnamese, Thai, and Japanese.

## Selection and persistence

- Automatic follows the interface language: Noto Sans for Vietnamese/English, Noto Sans Thai for Thai, and Noto Sans CJK JP for Japanese.
- System default uses the desktop's family. Scale multiplies the desktop's font size for every choice.
- Installed keeps the chosen family even if it matches the language's automatic default. Changing languages and restarting preserve that explicit choice.
- Missing families stay selected and saved. Settings explains that a fallback is rendering the text. A family can become available again after installation/restart.

The optional `font_selection` field records `automatic`, `system`, or `installed`, separately from `font_family`. Older settings infer their former behavior once on normalization: an empty family means System, a former default means Automatic, and another family means Installed. Older versions did not record explicit intent for default families, so that historical ambiguity cannot be recovered. New explicit selections have no such ambiguity. Unknown or damaged selection fields infer the old behavior without discarding unrelated settings.

These controls apply and save immediately, matching the existing font preferences. `set_font` and `set_text_scale` write atomically and restore prior values on failure; the controls and an error toast reflect the restored values. Palette/background editor transactions remain independent. No account or protocol format changes are needed.

## Scope and hierarchy

The reusable typography provider stays at application priority +10, after base CSS (+0) and colors (+5), and before motion (+25). `.line-theme` explicitly covers app-owned main/login, settings, media, call, and auxiliary windows. Its popovers get the same desktop-derived absolute size, preventing popup style roots from reverting to the desktop size or multiplying scale twice. Native file dialogs remain system-owned.

Family and size inherit from those roots. No broad label/entry/textview font-size rule overrides heading, caption, or component `em` sizes. Monospace descendants retain their own family. The custom-family chain includes Noto Sans, Thai, Japanese, and emoji families before generic sans-serif; Pango/fontconfig handles missing glyphs. System default retains desktop fallback behavior. This relies on installed fonts and does not bundle or download fonts.

One lazy settings subscription recomputes the applied size when the desktop font changes. Repeated changes reuse the CSS provider and subscription. Font names are CSS-string escaped, including control characters.

Each virtual message list registers a weak observer. Before CSS changes, it anchors GTK on a fully visible message. Afterwards it queues every owned row, including detached offscreen rows, and the list for measurement. Rows are rebound with their current inherited style when revisited. Message models, ids, text selection, and drafts are retained. A reading message remains visible across large scale/family changes; an offscreen row is measured when it returns to view.

## Validation

- `cargo fmt --all -- --check` and `git diff --check`.
- `cargo clippy --all-targets --all-features -- -D warnings`: new typography code passes; the full command reports a pre-existing `clippy::let_and_return` in `src/ui/sticker_library/tests.rs:104`.
- `cargo test --all-targets --all-features`: 243 passed, 60 ignored. The image loader needs D-Bus, so the suite was rerun outside the filesystem sandbox after its sandboxed run failed in the existing sticker PNG test.
- `deno task --config protocol/deno.json check`: 447 passed, including vendor verification, format, lint, and type checks.
- `scripts/test-gtk-fixtures.sh 'fixture_typography\|fixture_theme_runtime'`: all four fixtures pass. Isolated KWin/Wayland fixtures validate installed/missing/system/automatic selection, search, all four languages at 420px and both scale limits, save/reload, rollback and control restoration, chooser lifecycle, heading/caption/monospace hierarchy, entries/textviews, existing/later windows, popover scaling, live desktop size changes, and virtual-list measurements/reading anchors.

`ADW_DEBUG_HIGH_CONTRAST=1 scripts/test-gtk-fixtures.sh fixture_typography_scope` also passes, preserving multilingual hierarchy, monospace, popover scaling, and live desktop-size updates in high contrast.

The installed-family test uses local Pango enumeration. Minimum GTK 4.14/Libadwaita 1.5 compatibility uses only APIs within the existing Cargo feature baseline; it was not tested on an actual minimum-version distribution. Exact glyph coverage depends on installed fonts. An intentional 60% text preference can make captions small; hierarchy remains proportional. This scales text, while icon sizes and layout spacing retain their existing values and controls grow naturally to fit text.

The existing sticker-menu lint is retained outside the scope of this milestone. A temporary behavior-preserving removal of that binding confirmed Clippy passes with the typography changes; the unrelated cleanup was reverted.

## Screenshots

- [English settings at 60%](screenshots/custom-fonts/settings-en-60.png), [140%](screenshots/custom-fonts/settings-en-140.png), and [dark 140%](screenshots/custom-fonts/settings-en-dark-140.png).
- [Vietnamese settings at 140%](screenshots/custom-fonts/settings-vi-140.png), [Thai at 140%](screenshots/custom-fonts/settings-th-140.png), and [Japanese at 140%](screenshots/custom-fonts/settings-ja-140.png).
- [Multilingual conversation at 140%](screenshots/custom-fonts/conversation-multilingual-140.png).
- [Hierarchy at 60%](screenshots/custom-fonts/hierarchy-60.png), [dark hierarchy at 140%](screenshots/custom-fonts/hierarchy-dark-140.png), and [high contrast at 140%](screenshots/custom-fonts/hierarchy-high-contrast-140.png).
