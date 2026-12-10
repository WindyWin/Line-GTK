# Interface icons

Milestone 5 adds **Settings → Appearance → Interface icons**. Choose an action, import a local image, and select Symbolic or Full color. Preview updates existing controls; Apply saves atomically; Cancel and closing the editor restore saved icons. Reset this action and Reset all edit the draft until Preview or Apply. The editor and all new feedback are translated into English, Vietnamese, Thai, and Japanese.

## Scope and persistence

The semantic registry in `src/ui/theme_icons.rs` binds weak references to existing images and buttons. It updates artwork without replacing conversations, message rows, text buffers, actions, keyboard shortcuts, or button state. It preserves icon dimensions, labels, tooltips, selected state, sensitivity and focus. Labeled Adwaita buttons and menus retain their text content. Compact filter controls explicitly detach their icon binding when returning to a text label.

Supported keys:

| Area | Keys |
| --- | --- |
| Composer | `send`, `attachment`, `sticker`, `emoji`, `mention`, `poll`, `voice`, `cancel_recording`, `reply`, `close` |
| Navigation | `settings`, `friends`, `search`, `filter`, `read_pause`, `clear` |
| Conversation | `call`, `mute`, `unmute`, `mark_read`, `last_read`, `more`, `jump_down` |
| Media | `play`, `pause`, `stop` |

`mute` shows the audible state and offers Mute; `unmute` shows the muted state and offers Unmute. Voice playback switches between Play and Stop; video playback switches between Play and Pause, with Play again for replay. Loading/error artwork retains its existing meaning. New controls resolve the active overrides as soon as they bind. Ordinary conversation-menu rows reuse the registered semantic key where applicable.

The optional `custom_icons` object in `settings.json` maps a key to `{ "asset": "icon-….png", "rendering": "symbolic" }` or `"full_color"`. Unknown keys and invalid entries are ignored individually. A missing/corrupt asset falls back independently, while the editor explains the unavailable saved artwork. Built-in fallbacks retain their original icon names and source/package discovery.

Only icons are committed or restored by this editor. Changes made to colors, background, appearance mode, typography, text scale or animation preferences while it is open remain intact. Failed saves restore the previous icon preferences and rendering; the draft remains available for retry. Immutable copies are stored under `<data_dir>/themes/personal/icons/`, outside account/media caches. Moving or deleting the selected source does not affect an imported icon. Unreferenced copies are retained until reference-aware cleanup is implemented with saved sets.

## Assets and rendering

- PNG: up to 1 MiB and 512 × 512 pixels, fully decoded under explicit allocation/dimension limits. Animated PNG is rejected.
- SVG: up to 256 KiB; one UTF-8 SVG root, up to 1,024 elements and 32 levels. Supported content is groups, paths, rectangles, circles, ellipses, lines, polylines and polygons with bounded numeric geometry, transforms, and inline fill/stroke presentation attributes. Colors support hex, `currentColor`, `none`, transparency and basic named colors. All seven bundled composer SVGs are supported, including compact adjacent decimal path coordinates.
- GLib's maintained GMarkup parser first checks XML well-formedness. The restricted dialect then rejects XML declarations, DTDs/entities, comments, scripts, text, CSS/style attributes, links/references, extra namespaces, embedded images, and external resources. The same validated UTF-8 bytes are passed to the SVG renderer. Numeric coordinates/exponents are bounded; supplied width/height cannot exceed 512 pixels. Unsupported SVG features produce an import error.
- Accepted SVGs are rasterized to at most 128 pixels on their longest edge, preserving aspect ratio. All imports are normalized to static PNG before publication, then revalidated on runtime load. Existing SVG renderers use the system image-loader service; no new Cargo dependency is introduced.
- Input files must be bounded regular local files. Symlinks, including replaced managed-asset symlinks, are rejected. Managed filenames cannot escape the icon directory. Private theme directories and immutable temporary-file publication follow the background asset pattern.
- Validation, decoding and copying run on workers, with one shared decoder budget. Runtime generations reject stale results and stop obsolete load batches. GTK paintables are created on the main thread. Reset discards active paintables and explicitly clears GTK's cached button name before restoring its original icon.

Symbolic rendering uses the artwork's alpha mask and GTK's current foreground color, including light/dark/high-contrast updates. This works for PNG and rasterized SVG, irrespective of their source RGB colors. Full color preserves RGBA content and aspect ratio. GTK continues to provide normal disabled/selected/focus behavior. Custom full-color artwork can have poor contrast; users can choose Symbolic or reset the action.

App/tray/launcher identity, avatars, reactions, message photos, stickers, drawing content, system file dialogs, call-window controls, and unrelated feature-specific icons keep their existing artwork. The registry can be extended by adding a typed key and binding its control; this milestone starts with the composer and main navigation/conversation/media controls above.

## Validation

- Four asset unit tests cover damaged entries, path traversal, symlinks, file/decoded-size bounds, APNG, missing/corrupt files, SVG external dependencies, malformed XML, invalid encoding declarations, bounded geometry/complexity, all bundled SVGs, compact paths, source deletion and rectangular aspect ratios.
- A config regression verifies round trips, preservation of other appearance preferences, and rollback when atomic saving fails.
- `scripts/test-gtk-fixtures.sh fixture_custom_icons`: all three isolated Wayland fixtures pass. Coverage includes live/new controls, unchanged message rows/drafts/tooltips/button states, partial sets, dynamic mute/play/stop, missing/corrupt assets, generation races, full-color vs symbolic pixel output, dead-reference pruning, per-editor transactions and save-failure recovery. Four-language settings are captured at 420px with readable selected values and a 2×2 action footer.
- `ADW_DEBUG_HIGH_CONTRAST=1 scripts/test-gtk-fixtures.sh fixture_custom_icons_states`: passes, including narrow translated editors and light/dark symbolic states under high contrast.
- `cargo fmt --all -- --check` and `git diff --check`: pass. Strict Clippy reports only the pre-existing `clippy::let_and_return` in `src/ui/sticker_library/tests.rs`; the icon code has no new findings.

The asset tests need the local image-loader D-Bus service and were run outside the filesystem sandbox. Minimum GTK 4.14/Libadwaita 1.5 compatibility uses the existing Cargo feature baseline and has not been exercised on an actual minimum-version distribution. SVG is intentionally a documented subset rather than arbitrary SVG/CSS support. Generated PNGs provide predictable bounded rendering but do not preserve source vectors for future export.

## Screenshots

- [English editor at 420px](screenshots/custom-icons/settings-en-420.png), [Vietnamese](screenshots/custom-icons/settings-vi-420.png), [Thai](screenshots/custom-icons/settings-th-420.png), [Japanese](screenshots/custom-icons/settings-ja-420.png).
- [Light conversation with custom artwork](screenshots/custom-icons/conversation-light-custom.png), [dark](screenshots/custom-icons/conversation-dark-custom.png), [preview](screenshots/custom-icons/conversation-light-preview.png), and [reset](screenshots/custom-icons/conversation-reset.png).
- [Selected, disabled and Stop states](screenshots/custom-icons/selected-disabled-stop.png).
- [High-contrast editor](screenshots/custom-icons/high-contrast/settings-en-420.png), [Japanese](screenshots/custom-icons/high-contrast/settings-ja-420.png), [conversation](screenshots/custom-icons/high-contrast/conversation-dark-custom.png), and [selected/disabled states](screenshots/custom-icons/high-contrast/selected-disabled-stop.png).
