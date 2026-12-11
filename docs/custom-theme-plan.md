# Custom theme sets: implementation plan

Status: foundation implemented on 2026-12-08; custom colors (milestone 2) implemented and validated in the isolated `feat/custom-theme-colors` worktree on 2026-12-09. Chat backgrounds (milestone 3) are implemented and validated in the isolated `feat/custom-theme-backgrounds` worktree. Typography (milestone 4) is implemented and validated in the isolated `feat/custom-theme-fonts` worktree. Interface icons (milestone 5) are implemented and validated in the isolated `feat/custom-theme-icons` worktree. Built-in Catppuccin Latte/Mocha/Frappé presets and saved sets with import/export (milestone 6) are implemented and validated in the isolated `feat/theme-presets` worktree; milestone 7 remains proposed. See [theme-foundation.md](theme-foundation.md), [theme-colors.md](theme-colors.md), [theme-backgrounds.md](theme-backgrounds.md), [theme-fonts.md](theme-fonts.md), [theme-icons.md](theme-icons.md), [theme-presets.md](theme-presets.md), and [theme-sets.md](theme-sets.md) for scope, validation, screenshots, and remaining limits.

Build customization step by step, ending with named, reusable sets containing colors, backgrounds, fonts, and interface icons. Each milestone below should be independently reviewable.

## Current implementation

| Area | Existing behavior | Gap |
| --- | --- | --- |
| Appearance mode | `src/config.rs::apply_theme` sets Libadwaita System/Dark/Light. `src/ui/settings.rs` saves changes immediately. | No custom palette or theme identity. Keep mode separate from theme-set selection. |
| Colors and layout | `src/ui/shell.rs::load_css` contains the application CSS. Most colors use Adwaita named colors; conversation background is an accent-tinted gradient; outgoing bubbles mix accent and window colors. | No app-owned semantic palette. Some surfaces have literal colors; drawing swatches have intentional content colors. |
| Fonts | Searchable installed-family chooser, Automatic/System choices, multilingual sample, missing-font feedback, and independent 60–140% text scale. `.line-theme` windows and their popovers share typography while preserving text hierarchy. | Bundled fonts and separate message fonts remain outside this milestone. |
| Icons | Typed semantic registry, live weak widget bindings, transactional translated editor, validated owned PNG/SVG imports, symbolic/full-color entries and per-key fallback for composer/navigation/chat/media controls. | Saved sets/import-export and remaining feature-specific controls are later scope. |
| Backgrounds | Conversation gradient plus transparent message list/scroll surfaces. | No wallpaper model, picker, storage, or rendering settings. |
| Persistence | `AppConfig` reads `settings.json`, normalizes values, and has atomic saving internally. | No theme manifests, asset ownership, migration, or recoverable theme application. Current appearance handlers call a save method that only logs failures. |
| Motion | Separate reusable motion CSS provider and animation setting. | Theme changes must preserve the user's animation preference. |

The repository targets GTK 4.14 and Libadwaita 1.5 through Cargo features. Keep the first implementation compatible with those minimums; verify any new APIs against them. This is frontend work and needs no sidecar request/event additions.

## Proposed behavior and boundaries

- Appearance offers a theme-set picker plus the independent System/Light/Dark mode.
- A set contains optional light/dark palettes, one background configuration per variant, font preferences, and semantic icon overrides. Omitted values inherit the built-in appearance.
- First delivery applies locally across the application, shared across account changes like existing appearance preferences. Per-conversation appearance is a later milestone and must be account-scoped.
- Editing uses a draft with Preview, Apply, Cancel, and Reset. Selecting or editing a draft must not overwrite the last saved set. Cancel restores all previewed components.
- The built-in set is always available. Missing/corrupt assets fall back individually; an invalid manifest falls back to the built-in set with an understandable message.
- App controls and surfaces are themeable. Message photos, stickers, avatars, reaction artwork, drawing colors, QR codes, desktop launcher/tray identity, and system-owned file dialogs retain their own meaning and rendering.
- Start with installed fonts and static local images. Bundled fonts, animated wallpapers, downloadable catalogs, and arbitrary user CSS are later possibilities, outside the initial format.

## Architecture

Proposed module split (names can follow repository conventions during implementation):

- `src/theme.rs` and `src/theme/`: serializable model, defaults, validation, resolution, and asset storage.
- `src/ui/theme.rs`: owns reusable CSS providers, observes appearance-mode changes, applies resolved values, and notifies icon/background consumers.
- `src/ui/theme_icons.rs`: semantic icon keys, built-in fallbacks, widget bindings, and updates for existing controls.
- `src/ui/settings/appearance.rs`: appearance editor and preview, extracted from the large settings module.
- `assets/styles/base.css`: existing structural/component CSS extracted from `shell.rs` without changing the initial appearance.
- `assets/themes/default/`: built-in theme metadata/assets when named sets are introduced.
- `<data_dir>/themes/<theme-id>/`: durable manifests and copied assets, outside clearable media/sticker caches.

Use typed fields and generate controlled GTK CSS. Start with semantic roles such as window/sidebar/header/chat surfaces, primary/secondary text, borders, accent/on-accent, incoming/outgoing bubble pairs, selection, focus, and status colors. Derive hover/pressed/disabled styles from these roles. Avoid replacing every literal color mechanically.

Resolution order: built-in defaults → selected set's active light/dark variant → current editor draft during preview. An omitted variant inherits the built-in variant, not the opposite palette. System mode follows the effective dark setting and updates while the app is running. High-contrast mode should use a tested accessible palette and suppress decorative wallpaper where needed.

Keep explicit CSS provider ordering: structural CSS, theme colors, typography, then the existing motion layer. Document the numeric priorities and avoid adding a provider on every edit. Retain scoped app selectors and explicitly include app-owned auxiliary windows.

Persist `theme_set_id` separately from the existing `theme` mode. Use versioned manifests with stable IDs independent of display names. Do not silently move existing font settings into a set: migrate once into a personal set while preserving the user's language/default-font behavior. Treat font scale as a user accessibility preference outside the set so choosing a theme does not shrink the UI unexpectedly; a set may suggest a family. Explicit custom families survive language changes, while an automatic family follows the language.

## Delivery checklist

### 1. Theme foundation, preserving the current appearance

- [x] Inventory CSS roles and icon call sites, including login, settings, popovers, media viewers, and call windows.
- [x] Extract the inline CSS and introduce the theme runtime with one built-in set.
- [x] Introduce typed models, schema versioning, defaults, and deterministic resolution.
- [x] Define provider ordering and reuse. The built-in set uses Adwaita's existing dark/high-contrast updates; explicit observers are deferred until custom palette resolution needs them.
- [x] Add persistence migration without resetting existing mode, family, scale, or animation settings.
- [x] Add regression fixtures and baseline screenshots for the current light/dark UI.

Done when the extracted default looks the same, old settings load unchanged, and repeated application does not accumulate providers or handlers.

### 2. Custom colors

- [x] Replace appearance-related colors with semantic roles, retaining intentional content colors.
- [x] Add light/dark palette editing for accent, surfaces, bubble pairs, and text first; keep secondary controls in an advanced section.
- [x] Preview sidebar, incoming/outgoing messages, timestamps, links, reply previews, selected rows, and composer together.
- [x] Add per-field reset, whole-palette reset, validation, and contrast feedback for text/background pairs.
- [x] Preserve visible keyboard focus and non-color status cues. Target at least 4.5:1 for ordinary text; test dimmed text and image overlays separately.
- [x] Make Apply report persistence errors and restore the previous appearance if saving fails.

Implemented: switching mode, previewing, canceling, applying, config reload, and already-open/new windows are covered by isolated GTK fixtures. The editor translates all fields and feedback in four languages and preserves full action/mode labels at 420px. Text contrast and focus targets are advisory; media overlay colors are preserved by scoped selectors, with no new overlay-contrast certification. Validation and desktop/minimum-version limits are recorded in [theme-colors.md](theme-colors.md).

### 3. Chat background

- [x] Add None/default, solid color, and static image choices; start with PNG/JPEG/WebP.
- [x] Copy selected images into theme-owned durable storage so moving the original does not break a set.
- [x] Add cover/contain/tile options and an overlay/dimming control; allow light/dark variants.
- [x] Place the background behind the message viewport, keeping header and composer readable. Prototype CSS rendering versus a dedicated picture/drawing layer on GTK 4.14 before choosing.
- [x] Keep opacity local to the background layer, never the entire message container.
- [x] Bound file bytes and decoded dimensions, handle unsupported/corrupt files, and load/decode without blocking interaction.
- [x] Ensure decorative layers do not intercept scrolling, selection, context menus, or drag-and-drop.

Implemented: independent variants, owned bounded static images, JPEG orientation, asynchronous validation/decoding, transactional editor, high-contrast suppression and viewport-only rendering are covered by unit and isolated GTK fixtures. Older-page loading preserves exact positions; resize adds no drift compared with the built-in GTK behavior and retains the reading message. Missing/corrupt assets fall back cleanly. Canceled/replaced copies are retained until safe reference-aware cleanup is available. See [theme-backgrounds.md](theme-backgrounds.md) for validation, screenshots and limits.

### 4. Typography

- [x] Replace free-text-only entry with an installed-font chooser and multilingual sample; retain automatic/system selection.
- [x] Apply typography consistently across app-owned windows while preserving heading, caption, and monospace distinctions.
- [x] Label the existing scale accurately as text scale, unless a separate full-layout scaling implementation is intentionally added.
- [x] Preserve Vietnamese, Thai, Japanese, and emoji fallback behavior; show missing-font fallback clearly.
- [x] Verify that runtime font changes invalidate message measurements and preserve a sensible visible-message anchor in the virtual list.

Implemented: explicit selection intent survives language changes and reload; inherited typography covers app-owned windows and popovers without erasing headings, captions, or monospace. Atomic saves restore failed changes. Isolated GTK fixtures cover four-language 420px settings at both limits, live menus/auxiliary windows, desktop font-size updates, and multilingual virtual-list measurement/reading anchors. See [theme-fonts.md](theme-fonts.md) for validation, screenshots, migration details, and limits.

### 5. Custom interface icons

- [x] Introduce semantic keys, beginning with composer send/attachment/sticker/emoji/mention/poll/voice, then navigation and chat actions.
- [x] Route icon creation and state changes through the registry; cover dynamic mute/play/stop and selected/disabled states.
- [x] Support bounded local PNG and supported SVG assets. Specify symbolic tinting versus full-color rendering per icon entry.
- [x] Validate assets before use, reject external resource dependencies, and fall back per missing/invalid icon.
- [x] Update existing widgets on theme changes without rebuilding conversations or losing drafts.
- [x] Keep button size, accessible names, tooltips, and keyboard behavior independent of artwork.

Implemented: partial icon sets, live existing/new widgets, dynamic mute/play/pause/stop, preserved drafts/rows/accessible controls, owned bounded PNG and restricted self-contained SVG assets, transactional apply/cancel/reset/rollback and all four translated 420px editors are covered by unit and isolated GTK fixtures. Symbolic tinting is verified by rendered pixels and high-contrast fixtures pass. Reset clears active paintables and restores the original icon names. See [theme-icons.md](theme-icons.md) for supported keys/SVG features, validation, screenshots and remaining limits.

### 6. Saved sets and import/export

- [x] Add create/duplicate/rename/delete and a gallery with honest previews of each set.
- [x] Save a draft as a new set or explicitly update the current personal set; keep the built-in set immutable.
- [x] Specify a portable package containing a versioned manifest and relative assets; exclude account data and machine-specific absolute paths.
- [x] Stage and validate imports before installation. Bound archive/file sizes and reject path traversal, escaping symlinks, unsupported schema versions, and external asset URLs.
- [x] Resolve duplicate IDs with an explicit replace-or-copy flow. Keep the previous working revision until replacement succeeds.
- [x] Apply manifest/config changes atomically where possible and roll back partial failures; delete assets only after no saved set or active preview references them.
- [x] Document the format and include one example set with both light and dark variants.

Done when a set can be exported, imported into a fresh data directory, applied, and reset with matching visuals. Missing installed fonts use the documented fallback.

Implemented: a gallery with previews of saved and built-in sets, copy-on-use so edits never change a saved set until explicitly updated, a single-file `.linetheme` JSON package with embedded assets (no archive paths to traverse), staged validation, replace-or-copy conflicts, atomic writes with rollback, startup cleanup of unreferenced files, and an example set. Built-in Catppuccin presets keep personal appearance untouched. See [theme-sets.md](theme-sets.md) and [theme-presets.md](theme-presets.md).

### 7. Optional later extensions

- [ ] Per-conversation wallpaper with explicit account/conversation keys and a clear reset-to-global action.
- [ ] Separate message-font preference if users need it beyond global typography.
- [ ] Bundled font files after reviewing registration, unloading, portability, and distribution licenses.
- [ ] More visual controls, such as bubble radius or density, only after checking virtual-list measurement and accessibility.

## Validation for implementation PRs

Use unit tests for migration, resolution, invalid values, asset paths, fallback, and persistence rollback. Use the existing isolated GTK fixture runner for runtime switching, preview cancellation, existing-window updates, repeated apply/reset, wallpaper interactions, and message viewport stability. Add screenshots in light/dark mode and at narrow widths, including high contrast and multilingual text. Translate new UI strings in all four files in `assets/lang/`.

Run the repository-required formatting, Clippy, Rust tests, and Deno checks before submitting implementation PRs; run affected GTK fixtures through `scripts/test-gtk-fixtures.sh`. Verify installed/package asset discovery as well as source-tree launch when adding CSS/theme assets. Prefer embedding static base CSS with `include_str!` so its availability does not depend on runtime paths.

Recommended first PR: milestone 1 only. Recommended first user-facing customization PR: milestone 2. This makes later backgrounds and icon sets use the same save, preview, reset, and fallback behavior.

Review limits: the original plan used source inspection of the working tree, including existing uncommitted changes. Foundation validation now includes isolated GTK fixtures and light/dark screenshot review; details and remaining baseline issues are recorded in [theme-foundation.md](theme-foundation.md). High-contrast desktop behavior and actual minimum-version distributions have not been manually exercised.
