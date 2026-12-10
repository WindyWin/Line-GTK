# Theme foundation

The first theme milestone moves styling ownership into `src/ui/theme.rs` while preserving the existing appearance. It does not add a custom-theme editor yet.

## Runtime and persistence

- `assets/styles/base.css` and `motion.css` contain the exact CSS formerly embedded in `shell.rs` and `config.rs`. Both are compiled into the binary, so installed builds need no additional runtime asset paths.
- One thread-local runtime owns the base, font, and motion providers. Providers are registered lazily only when a display exists, and reused for subsequent application calls. The application uses one GTK display.
- Provider priorities are application, application + 10 for fonts, and application + 25 for motion. Application + 5 is reserved for the later palette layer.
- `src/theme.rs` parses the embedded schema-v1 default manifest and resolves unavailable set IDs to that default. It also converts the legacy appearance-mode string into a typed mode.
- `settings.json` gains `theme_set_id`, defaulting to `default` for old settings. Unknown IDs survive save/load so a missing set does not erase the user's selection. This milestone only renders the built-in set.
- Existing family, text scale, language, mode, and animation settings retain their behavior. There is no personal-manifest migration until editable sets exist.
- Adwaita named colors already update with effective dark/high-contrast changes. The default set therefore needs no new signal handlers. Add palette resolution observers when custom palettes are implemented; avoid duplicate subscriptions.

## Styling inventory for the next milestones

| Surface | Current selectors/source | Follow-up |
| --- | --- | --- |
| Main shell/sidebar | `.line-shell`, `.line-sidebar`, chat/friend rows in base CSS | Semantic surface, text, selection, border, and focus colors |
| Conversation | `.line-conversation`, `.line-chat-bar`, `.line-msg-scroll`, `.line-msg-list` | Palette roles and wallpaper behind the viewport |
| Messages | `.line-bubble-in/out`, `.line-msg-time/status`, reply/link/reaction selectors | Explicit readable foreground/background pairs |
| Composer | `.line-composer-*`, `shell.rs` button construction | Semantic icon keys and palette roles |
| Login | `.line-login-*`, `login.rs` | App theme coverage; preserve QR contrast and image contents |
| Preferences/dialogs | `settings.rs` and feature-specific windows, mostly Adwaita widgets | Explicit app-owned scope before expanding font selectors |
| Calls | `.line-call-*`, `call_window.rs` | Audit deliberate dark surface styling and dynamic mute/deafen icons |
| Media/editor | Video, gallery, drawing, sticker editor selectors | Preserve content colors and drawing swatches; theme control surfaces separately |

Typography milestone 4 now targets `.line-theme` windows and their popover roots, with inherited heading/caption/monospace distinctions. See [theme-fonts.md](theme-fonts.md). Motion still uses the existing `.line-anim` gates and preference.

Icon registration remains in `ui/mod.rs`. Composer icons are bundled in `assets/icons/conversation/`; most other controls use system symbolic names. Dynamic icon changes also occur in `chats.rs`, `chat_filter.rs`, `messages.rs`, `video.rs`, and `call_window.rs`. Milestone 5 now provides live semantic bindings for the composer, main navigation/chat actions and voice/video states; see [theme-icons.md](theme-icons.md). Call-window and other feature-specific artwork remain outside that initial registry scope. App/tray identity, avatars, reactions, and message artwork are separate from interface icon replacement.

## Review and validation

The implementation branch starts from snapshot `cb2b4b5`, which includes pre-existing working-tree changes. Review theme work relative to that snapshot, not the original master commit.

Regression coverage includes legacy settings migration and unavailable-ID round trips, manifest validation and resolution, repeated provider application, effective light/dark mode changes, embedded CSS parsing, and conversation draft/row/scroll preservation. The conversation fixture captures light/dark screenshots for visual review.

Custom palettes, backgrounds, typography and interface icons are now implemented with their documented editing/persistence behavior. Saved sets, import/export, and a user-facing missing-set message remain later milestones. An unavailable ID currently logs a warning and renders the built-in theme.

Validation completed on 2026-12-08:

- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `cargo test --all-targets --all-features`: 229 passed, 48 display-dependent tests ignored. Used this worktree's own build directory and D-Bus access for the image-loader test.
- `deno task --config protocol/deno.json check`: passed, including 447 tests.
- `scripts/test-gtk-fixtures.sh 'fixture_theme_runtime\|fixture_conversation_dates_and_composer'`: both fixtures passed (runtime fixture rerun after recording pre-existing CSS diagnostics).
- Reviewed [light](screenshots/theme-foundation/conversation-light.png) and [dark/narrow](screenshots/theme-foundation/conversation-dark.png) screenshots. Composer controls fit; the narrow view scrolls the message viewport. Draft, cursor, row identity, and scroll position survive repeated application.
- Verified extracted base and motion CSS byte-for-byte against snapshot `cb2b4b5`.
- Strict Clippy is blocked by the unchanged `clippy::let_and_return` finding in `src/ui/sticker_library/tests.rs`. Rerunning with only that lint allowed (`-D warnings -A clippy::let_and_return`) passes. Cargo also emits its pre-existing redundant-homepage metadata warning.

The preserved base CSS contains unsupported `margin-start`, `margin-end`, `overflow`, and `max-width` declarations. GTK already ignored them before extraction. The parser fixture permits these known diagnostic types and rejects unexpected diagnostics; motion CSS parses without errors. Clean up or replace those declarations in a separately reviewed layout change. Actual high-contrast desktop behavior and minimum-version distribution builds remain unverified.
