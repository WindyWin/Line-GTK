# Chat backgrounds

Milestone 3 adds independent light and dark conversation backgrounds under Settings → Appearance → Chat background. Each variant offers the built-in background, an opaque `#RRGGBB` solid color, or a static local PNG, JPEG or WebP. This milestone has no protocol or packaging changes and uses the existing GTK 4.14 / Libadwaita 1.5 baseline.

## Editing

The editor keeps a draft. Editing, choosing an image, changing fit/dimming, and Reset all do not change saved settings. Preview applies both draft variants and temporarily selects the edited mode. The editor's conversation sample uses the same renderer as the real conversation. Cover fills/crops centrally; Contain centers the complete image over the conversation surface; Tile repeats at image-pixel size. Dimming adds black over the background viewport only (0–100%). Reset all clears both draft variants; Apply saves that reset.

Apply writes only `chat_backgrounds`, retaining other preferences changed while the editor was open. It restores the saved appearance mode and closes on success. A save failure rolls back memory/runtime, keeps the draft open, and displays an error beside the actions. Cancel, Escape, hiding, destruction and closing restore the latest saved background/mode once. An older closed editor cannot undo a newer preview when finalized later.

Image selection/import errors are visible. Incomplete Image variants block Preview/Apply even when editing the other variant. Saved images are checked off the GTK thread; missing/damaged assets show a replacement hint while the built-in conversation surface remains usable. That health check never overwrites color text or its validation error. High contrast suppresses custom backgrounds and has a persistent editor notice. All controls and feedback are translated into English, Vietnamese, Thai and Japanese.

## Storage and limits

`settings.json` stores the global appearance preference independently of palettes and mode:

```json
{
  "chat_backgrounds": {
    "light": { "kind": "image", "asset": "wallpaper-example.png", "fit": "cover", "dim": 20 },
    "dark": { "kind": "solid", "color": "#163047" }
  }
}
```

Omitted/damaged variants independently fall back to `{ "kind": "default" }`; invalid asset names cannot escape the managed folder. Dimming values from settings are clamped to 100. Managed images are immutable copies under `<data_dir>/themes/personal/backgrounds/`, outside media/sticker caches. Deleting or moving the source leaves the background intact. Imports decode/validate before publishing a private, synced temporary copy to its final unique filename.

Only regular files are accepted; direct source/managed-asset symlinks are rejected. Input is bounded to 12 MiB, 4096 pixels per edge and 12 million pixels. Decoder limits are configured before pixel decoding, including a 96 MiB decoder allocation limit. Dimension/pixel limits also bound orientation/conversion intermediates; 96 MiB is not a whole-process memory cap. Animated PNG/WebP are rejected. JPEG EXIF orientation is honored. Format is detected from bytes rather than the filename. Cairo receives premultiplied native ARGB32 pixels.

Import, saved-asset checks and runtime decoding run on workers and share one decoder lock, including their source reads. Runtime changes coalesce to one outstanding load plus the latest requested configuration. Generation checks discard stale runtime results; editor imports additionally use weak draft/widget references and invalidate on variant changes, reset or close.

**Current storage limit:** copied assets from canceled, replaced, failed-save or stale imports are retained. There is no asset garbage collector in this milestone. This avoids deleting a file that a saved setting or another preview may still reference. Removing unused files safely is deferred to saved-set reference tracking in milestone 6; repeated imports can grow the durable directory.

## Rendering and interaction

The rendering choice follows a source/API comparison, not a separate runnable CSS prototype. A CSS `url()` background would delegate image loading/decoding outside the bounded worker path. A dedicated drawing layer gives explicit Cover/Contain/Tile geometry, shares the editor/conversation renderer and keeps image dimensions independent of content measurement.

A non-targetable, non-focusable drawing area sits behind the measured message stack in a GTK Overlay. Its natural minimum is zero; the stack remains the measured child. The layer covers only the message viewport, independently of the message list's virtual height. Header, composer, upload and reply controls keep their surfaces. Dimming never changes the opacity of messages or media.

Sender names, timestamps and send/read status have transparent backgrounds. For busy wallpapers, enable **Text shadow for names, times and status** in the background editor. Light and dark modes remember this setting independently. Empty, loading and history notices keep their opaque backgrounds. Incoming Adwaita cards can be translucent in dark mode; wallpaper-active incoming bubbles composite that tint over an opaque window surface. Explicit opaque incoming palette colors still take precedence. Photos, stickers, avatars, reaction artwork and other message content retain their original rendering.

## Validation

Validated on the current development desktop dependencies, using isolated Wayland KWin/Cairo GTK fixtures:

- `cargo fmt --all -- --check`: passed.
- `cargo test --all-targets --all-features`: 238 passed, 57 GTK fixtures ignored; the image-loader test requires local D-Bus access outside the command sandbox.
- Strict Clippy reports the pre-existing `clippy::let_and_return` in `src/ui/sticker_library/tests.rs:114`. `cargo clippy --all-targets --all-features -- -D warnings -A clippy::let_and_return` passed with no other lint allowances.
- `deno task --config protocol/deno.json check`: 447 passed, 0 failed (run by the primary reviewer; protocol untouched).
- The existing custom-color transaction/localization, theme runtime and older-page frame fixtures passed.
- Six wallpaper fixtures passed, plus a separate `ADW_DEBUG_HIGH_CONTRAST=1` wallpaper fixture. Coverage includes transactional saves/rollback/reload, missing/corrupt/source-deleted assets, stale import/reset completion, repeated preview/cancel/finalization, both modes, image fits/dimming, hit-testing into real messages, non-targetable decoration, swatch synchronization, independent variants, asynchronous health-check/error preservation and four-language 420px layouts.
- Frame-by-frame older-page loading with far-end trimming retains exact message positions. Applying wallpaper preserves row identity, list measurement, scroll position and composer drafts. Height/width resize is compared against the built-in background: GTK can move rows when the viewport height changes or text reflows; wallpaper adds no movement and retains the middle reading message. This is not a claim that all rows keep an absolute y coordinate through every resize.
- After the opacity fix, the wallpaper transaction fixture passed again. Its rendered PNG assertion verifies alpha 255 inside a dark incoming bubble over an undimmed bright image and exact `#123456` pixels when a custom incoming palette is applied.
- Unit coverage includes independent damaged-variant recovery, safe asset names, size/dimension/pixel limits, animation rejection, JPEG orientation, premultiplication, durable copies and atomic-save rollback.

Screenshots in [screenshots/custom-backgrounds](screenshots/custom-backgrounds/) include light Cover/Contain/Tile, dark solid and undimmed image backgrounds, editor sample and image controls, save/import errors, all four narrow localizations, high contrast and the resized history viewport. The bright image fixture is a deterministic pattern designed to reveal translucent surfaces and unprotected text.

Actual minimum-version distributions and a physical desktop high-contrast toggle have not been exercised. The isolated high-contrast environment and current GTK dependencies provide the recorded evidence. No changes were made to media recoloring, icon overrides, named sets, per-chat appearance, animation support or automatic asset cleanup.
