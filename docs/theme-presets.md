# Theme presets

**Settings → Appearance → Theme** now offers System, Dark, Light, Catppuccin Latte, Catppuccin Mocha and Catppuccin Frappé in one selector. The choice applies and saves immediately. The settings group explains that presets change colors only, translated into English, Vietnamese, Thai and Japanese.

## Behavior and persistence

- System, Light and Dark keep the previous behavior: they set the Libadwaita color scheme and use the personal palette from **Custom colors**, if any.
- Catppuccin presets are immutable built-in palettes (`src/theme/presets.rs`). Selecting one writes `theme_set_id` (`catppuccin-latte`, `catppuccin-mocha` or `catppuccin-frappe`) and the flavor's mode: `light` for Latte, `dark` for Mocha and Frappé. Personal colors, backgrounds, fonts, text scale, icons and animation preferences are not touched and return unchanged when switching back.
- Each flavor's own variant wins over a contradictory hand-edited `theme`: Latte always renders light, Mocha and Frappé always dark. Unknown IDs keep the previous fallback: the saved ID is preserved and rendering uses the built-in theme with the saved mode.
- Saving is atomic. If it fails, the previous mode and ID are restored in memory, on disk and on screen, the selector returns to the previous choice, and a toast reports the error.
- Applying **Custom colors** while a preset is selected switches back to the built-in theme with personal colors, so the saved edit is visible. Preview shows personal colors temporarily; Cancel and closing restore the preset. The color editor explains this, and the Theme selector refreshes when the editor closes.
- In **Chat backgrounds**, previewing the selected preset's own variant keeps the preset; previewing the other variant temporarily uses personal colors for that variant (for example, a dark preview from Latte). Closing the editor restores the saved appearance.
- Stock Libadwaita controls follow the palette too. On Libadwaita 1.6+, explicit Accent, On accent and Focus colors are scoped to app windows as `--accent-bg-color`, `--accent-fg-color` and `--accent-color`, so switches, checks, dropdown selections and `.accent` text use Mauve instead of the desktop accent. The focus ring is drawn only on the focused widget (`:focus:focus-visible`), not on every container around it; entry and spin-row rings, which Adwaita draws at half opacity, use the solid Focus color. Libadwaita 1.5 keeps the desktop accent on those stock controls.
- High contrast suppresses preset palettes, as it does personal palettes, and uses Adwaita's accessible colors.

## Palette mapping

Values come from the official Catppuccin palette. Roles map as follows: accent, selection and focus → Mauve; window and conversation → Base; sidebar and header → Mantle; incoming/outgoing bubbles → Surface 0/Surface 1 in Mocha and Frappé, Crust/Surface 0 in Latte (Latte's Text on Surface 1 is only 4.39:1); border → Surface 2; text and bubble text → Text; secondary text → Subtext 1; link → Blue; error → Red; success → Green; text on accent/selection → Base. The open conversation in the chat list uses its own **Active conversation** role: Mantle tinted 28% toward Mauve (20% in Latte, where Text on a 28% tint is 4.44:1) with ordinary Text, like the built-in theme's soft selection, instead of a solid Mauve block. Personal palettes get the same role under **Custom colors → Advanced**; left empty, it is the sidebar tinted 28% toward the accent. Latte's Blue link on Base is 4.34:1; links keep their underline as a non-color cue. A unit test requires every role to be set, at least 4.5:1 contrast for every text/background pair, and at least 3:1 for focus against the window.

## Validation

- Unit tests: preset completeness and contrast, legacy mode/ID round trips, runtime resolution including high contrast and unknown IDs, preservation of all other preferences across every selection, and rollback of failed theme/color saves.
- `scripts/test-gtk-fixtures.sh theme_presets`: both isolated Wayland fixtures pass. They cover live rendering in open conversations, four-language 420px settings, color-editor preview/cancel/apply, background-editor variant preview, contradictory reloaded modes for Latte and Frappé, a dark background preview from Latte, failed saves, and synchronization of the selector after the color editor closes.
- `ADW_DEBUG_HIGH_CONTRAST=1 scripts/test-gtk-fixtures.sh theme_presets_live`: passes and captures high-contrast screenshots. The transaction fixture asserts exact Catppuccin colors, so it is expected to fail under high contrast.
- The other theme fixtures (`fixture_theme_runtime`, `fixture_custom_icons`, colors, backgrounds, fonts and viewport stability) still pass. `fixture_picker_and_import_dialogs` (sticker library) also fails on the unchanged base commit and is unrelated. The narrow-settings fixture now remaps the window after setting its 420px default size, because a size requested after mapping was occasionally ignored under load; it passed four consecutive runs.
- `cargo fmt --all -- --check`, strict Clippy, `cargo test --all-targets --all-features` and the Deno checks pass. The pre-existing `clippy::let_and_return` in `src/ui/sticker_library/tests.rs` was fixed so strict Clippy is clean.

Presets are a step toward milestone 6: they are not editable, exportable or duplicable. Saved personal sets, a preview gallery and import/export remain future work.

## Screenshots

- Settings at 420px: [English](screenshots/theme-presets/settings-en-420.png), [Vietnamese](screenshots/theme-presets/settings-vi-420.png), [Thai](screenshots/theme-presets/settings-th-420.png), [Japanese](screenshots/theme-presets/settings-ja-420.png); [Light](screenshots/theme-presets/settings-light-420.png), [Dark](screenshots/theme-presets/settings-dark-420.png), [Latte](screenshots/theme-presets/settings-latte-420.png), [Mocha](screenshots/theme-presets/settings-mocha-420.png), [Frappé](screenshots/theme-presets/settings-frappe-420.png).
- Conversations: [Light](screenshots/theme-presets/conversation-light.png), [Dark](screenshots/theme-presets/conversation-dark.png), [Latte](screenshots/theme-presets/conversation-latte.png), [Mocha](screenshots/theme-presets/conversation-mocha.png), [Frappé](screenshots/theme-presets/conversation-frappe.png).
- Stock controls (`fixture_theme_presets_stock_controls`): [Latte](screenshots/theme-presets/controls-latte.png), [Mocha](screenshots/theme-presets/controls-mocha.png), [Frappé](screenshots/theme-presets/controls-frappe.png); focused entry: [Latte](screenshots/theme-presets/controls-latte-entry.png), [Mocha](screenshots/theme-presets/controls-mocha-entry.png), [Frappé](screenshots/theme-presets/controls-frappe-entry.png).
- High contrast: [Latte conversation](screenshots/theme-presets/high-contrast/conversation-latte.png), [Mocha conversation](screenshots/theme-presets/high-contrast/conversation-mocha.png), [settings](screenshots/theme-presets/high-contrast/settings-en-420.png).
