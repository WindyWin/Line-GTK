# Custom colors

Milestone 2 adds personal light and dark palettes under Settings → Appearance → Custom colors. It does not introduce named theme sets, backgrounds, fonts, or icon overrides. Mode, typography, and animations retain their existing settings.

## Editing and saving

Each field accepts an opaque `#RRGGBB` color or an empty value for its built-in color. A color chooser and reset button accompany each field. Advanced colors include secondary text, borders, selection, focus, links, errors, and success. Reset all clears both variants in the draft.

Editing changes the draft and sample field swatches. Preview applies the draft to existing and newly opened app-owned windows and temporarily switches to the edited light/dark variant. Preview never writes `AppConfig`. Apply saves only the palettes, retaining mode, fonts, language, and other settings changed while the editor was open. Successful Apply restores the saved appearance mode and closes the editor.

Cancel, Escape, closing, hiding, or destroying the editor restores the latest saved colors and mode. Restoration runs once per editor, so finalizing a previously closed editor cannot undo a newer preview. A save failure rolls back the in-memory palette and runtime appearance, leaves the draft open, and displays an error beside the action buttons. Invalid entries disable Preview and Apply and show a visible error there too.

The sample combines a selected sidebar row, incoming/outgoing bubbles, a reply, a link, a timestamp, and an inactive composer. The real conversation updates without rebuilding message rows or clearing drafts. Narrow layouts retain full action labels; reset and the grouped Cancel/Preview/Apply actions wrap when necessary. Mode help sits above the selector so the selected mode remains visible at 420px in all four languages.

## Persistence and fallback

`settings.json` contains a `custom_colors` object independent of `theme` and `theme_set_id`:

```json
{
  "theme": "system",
  "theme_set_id": "default",
  "custom_colors": {
    "light": {
      "accent": "#26724b",
      "on_accent": "#ffffff",
      "conversation": "#edf5fb",
      "text": "#123456"
    },
    "dark": {
      "accent": "#8dd9ae",
      "on_accent": "#102a1b",
      "conversation": "#152036",
      "text": "#eef3ff"
    }
  }
}
```

Supported roles are `accent`, `on_accent`, `window`, `sidebar`, `header`, `conversation`, `incoming`, `on_incoming`, `outgoing`, `on_outgoing`, `text`, `secondary`, `border`, `selection`, `on_selection`, `focus`, `link`, `error`, and `success`.

Invalid individual colors fall back independently; malformed variants or a malformed colors object fall back to empty built-in palettes without discarding unrelated settings. An absent light/dark variant uses its own built-in appearance, never the opposite custom palette. An entirely empty active variant unloads custom CSS. The built-in conversation gradient remains when its surface is omitted. During a custom palette, the omitted sidebar surface is an opaque built-in window color so its measured contrast matches the rendered background.

Saving uses the existing private-directory, atomic settings writer. It restores the previous in-memory palette if staging or replacement fails.

## Runtime and accessibility

The runtime reuses one provider per layer: base at application priority, palette at +5, fonts at +10, and motion at +25. One StyleManager subscription reloads palette CSS on effective light/dark and high-contrast changes. CSS uses private named colors and `.line-theme` selectors; app-owned auxiliary windows opt into that scope. Native file dialogs remain system-owned. Sidebar lists stay transparent so their surface does not obscure the sidebar color.

Pango foreground attributes and TextBuffer foreground tags also follow runtime changes. Weak widget bindings are deduplicated and pruned; resetting restores the original label attributes and built-in tag color. CSS deliberately targets bubble text classes so photo/video badges, drawing swatches, QR codes, avatars, stickers, and media content retain their rendering. Unread counts, the new-message marker, and reaction check marks use accent/on-accent; missed-call titles/icons use the error role. Recording indicators retain their intentional destructive red and text/icon cues.

High contrast suspends custom CSS and inline overrides and uses the system palette. The draft remains editable and contrast feedback explains the suspension. The editor uses APIs available with GTK 4.14 and Libadwaita 1.5.

Feedback targets 4.5:1 for ordinary text pairs and 3:1 for focus against app surfaces. Bubble replies and links use the bubble text color and links remain underlined. When editing an inactive variant, feedback asks for Preview before measuring its built-in fallbacks. The built-in conversation gradient uses a conservative minimum, including a 1:1 result if foreground luminance lies between the gradient endpoints. Low contrast is advisory and does not prevent saving. These calculations do not certify every state or external image overlay.

## Validation

Current-tree verification on 2026-12-09:

- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `cargo test --all-targets --all-features`: 233 passed, 51 display fixtures ignored. The suite was run outside the filesystem sandbox because the existing image-loader test needs its D-Bus helper.
- Strict Clippy reaches the existing unrelated `clippy::let_and_return` at `src/ui/sticker_library/tests.rs:114`. `cargo clippy --all-targets --all-features -- -D warnings -A clippy::let_and_return` passes. Cargo also reports its pre-existing redundant homepage manifest warning.
- Isolated GTK fixtures for editor transactions, high-contrast/ordinary runtime behavior, all four 420px localizations, and provider/inline binding reuse pass. The high-contrast fixture also passes explicitly with `ADW_DEBUG_HIGH_CONTRAST=1`.
- The restored-tree Deno check passed all 447 sidecar tests; no protocol code changed during this milestone.

The GTK transaction fixture checks actual `widget.color()` changes in already-open/new windows, temporary mode switching, cancellation, destruction, stale-editor finalization, save failure, latest-config restoration, config reload, per-field/whole reset, invalid input, contrast feedback, and unchanged conversation rows, draft text, and scroll position. The runtime fixture parses generated CSS and verifies provider identity, one binding per widget/tag, dead-binding pruning, and restoration of Pango foreground attributes and tag colors. Actual GTK color assertions also verify unread/reaction/missed-call role colors while media duration badges and recording indicators retain their built-in foregrounds. Config tests cover malformed objects/variants/fields and atomic staging failure with unrelated settings preserved.

Screenshots are checked into [screenshots/custom-colors](screenshots/custom-colors): editor and live conversation light/dark, invalid/error/contrast states, high contrast, and English/Japanese/Vietnamese/Thai at 420px. These are synthetic isolated-compositor fixtures, not a live LINE account. Minimum-version distributions and desktop high-contrast settings beyond Libadwaita's debug override have not been manually exercised. Image overlay contrast and content rendering have source-level preservation checks; no new media-overlay screenshot certification is claimed.
