# Theme sets

**Settings → Appearance → Theme sets** saves complete looks under a name, switches between them and moves them between machines as single `.linetheme` files.

## What a set contains

Light and dark colors, one chat background per variant (with its text-shadow choice), interface icons and the font preference. A set may also fix the appearance mode (light or dark) it was saved in; one saved under **System** keeps whatever mode is current. Text size and animations are personal accessibility preferences and are never part of a set.

## Using the gallery

- **Save as new set** captures what is on screen, including the colors of a selected Catppuccin preset. With a preset selected the set is only saved, because switching to it would overwrite the personal colors the preset is hiding.
- **Use** copies a set into the current appearance. The color, background, icon and font editors then change that working copy; the saved set changes only through **Update “name”**.
- If the current appearance is not held by any set, **Use** (and returning to **Default**) asks before replacing it.
- Each card previews both variants from the set's own data and lists what the set changes, including a warning when its font is not installed.
- Saved sets can be renamed, duplicated, exported and deleted. Deleting a set does not change what is on screen.
- Built-in themes (Default, Catppuccin Latte, Mocha, Frappé) can be used and duplicated but not changed. Using a Catppuccin preset keeps the personal appearance, as the Theme selector does. **Default** resets colors, backgrounds, icons, font and mode.

## Package format

A package is one UTF-8 JSON document. Schema version 1:

```jsonc
{
  "format": "line-gtk-theme",
  "schema_version": 1,
  "id": "set-example-sakura",          // "set-" + letters, digits and hyphens; at most 64 bytes
  "name": "Sakura",                    // at most 60 characters
  "mode": "dark",                      // optional: "light" or "dark"
  "font": { "selection": "automatic" },// or "system", or "installed" with "family"
  "colors": {
    "light": { "accent": "#a8275c" },  // any subset of roles, "#RRGGBB"
    "dark": {}
  },
  "backgrounds": {
    "light": { "kind": "image", "asset": "wallpaper-sakura-light.png", "fit": "tile", "dim": 0 },
    "dark": { "kind": "solid", "color": "#24171e" },
    "light_text_shadow": false,
    "dark_text_shadow": false
  },
  "icons": {
    "send": { "asset": "icon-paper-plane.png", "rendering": "symbolic" }
  },
  "assets": {                          // base64 file contents, keyed by the names above
    "wallpaper-sakura-light.png": "iVBORw0KGgo…",
    "icon-paper-plane.png": "iVBORw0KGgo…"
  }
}
```

Color roles are the fields of `Palette` in `src/theme/colors.rs`; icon keys are listed in [theme-icons.md](theme-icons.md). Omitted values inherit the built-in appearance. Wallpaper names start with `wallpaper-` and end in `.png`, `.jpg` or `.webp`; icon names start with `icon-` and end in `.png`. Packages carry no file paths or account data. A font is referenced by family name only; if it is not installed, the usual font fallback applies and the choice is kept.

[`assets/themes/examples/sakura.linetheme`](../assets/themes/examples/sakura.linetheme) is a complete example with light and dark colors and tiled wallpapers.

## Import safety

A package is validated completely before anything is installed:

- The file must be a regular file (not a symlink) of at most 72 MiB.
- A newer `schema_version` is rejected with a message asking to update.
- The ID and every asset reference must match the patterns above, so paths and URLs reject the package.
- Each embedded file passes the same size, dimension and format checks as a file chosen in the background or icon editor, in a temporary staging folder, and gets a new local name.
- Invalid color values and unknown icon keys are dropped individually, as when loading settings.

If a set with the same ID exists, the user chooses **Replace**, **Keep both** or cancel. A replacement writes the new files first and renames the manifest into place last; on failure the previous revision is untouched.

## Storage and cleanup

Saved manifests are `<data_dir>/themes/sets/<id>.json`, written atomically. Wallpapers and icons stay in `<data_dir>/themes/personal/`, shared by settings and sets, and are never modified. At startup, files older than a day that neither `settings.json` nor any set mentions are deleted. If any of those documents cannot be read, nothing is deleted.

`theme_set_id` in settings records which saved set the current appearance came from. An older build treats it as an unknown ID and renders the personal appearance, which is the same thing.

## Validation

- Unit tests (`src/theme/sets_tests.rs`): create/rename/duplicate/delete, damaged manifests, export and import into a fresh data directory, replace/copy with rollback, hostile and unsupported packages, cleanup, failed saves, and the example package including 4.5:1 text contrast in both variants.
- `scripts/test-gtk-fixtures.sh theme_sets`: the real gallery for save, use, update, confirmation, rename, delete and failed saves; export, all three conflict answers, import into a fresh directory with a pixel comparison of the conversation (window corners and overlay scrollbar excluded), and reset; four languages at 420px.
- Existing theme, color, background, icon, typography and viewport fixtures still pass.

The native file chooser dialogs are not automated; the fixtures call the import and export actions with paths.

## Screenshots

- Gallery at 420px: [English](screenshots/theme-sets/gallery-en-420.png), [Vietnamese](screenshots/theme-sets/gallery-vi-420.png), [Thai](screenshots/theme-sets/gallery-th-420.png), [Japanese](screenshots/theme-sets/gallery-ja-420.png).
- Example set applied: [light](screenshots/theme-sets/conversation-sakura-light.png), [dark](screenshots/theme-sets/conversation-sakura-dark.png).
