# Line-GTK

Line-GTK is a community-maintained fork of [MidnightTale/Line-GTK](https://github.com/MidnightTale/Line-GTK), the original unofficial native LINE client for Linux. It uses GTK4/Libadwaita and a Deno protocol sidecar powered by [linejs](https://github.com/evex-dev/linejs).

Thanks to the upstream contributors and to [shirafukayayoi/Line-GTK](https://github.com/shirafukayayoi/Line-GTK) and [yuki-kanemaru/Line-GTK](https://github.com/yuki-kanemaru/Line-GTK) for the work incorporated here. See the [integration notes](docs/fork-shirafukayayoi.md) and [porting roadmap](docs/yuki-fork-port-roadmap.md).

English · [Tiếng Việt](README.vi.md) · [日本語](README.ja.md)

## Preview

The first preview uses the maintainer’s appearance settings. Chats and attachments in these screenshots are fictional.

![Main window with the maintainer’s Catppuccin Mocha theme and wallpaper](docs/screenshots/readme/theme-hero.png)

![Chat list and group conversation with read receipts paused](docs/screenshots/readme/conversation.png)

![Grouped images in a dark-mode conversation](docs/screenshots/readme/photo-grid.png)

![Global search results for chats, friends, and messages](docs/screenshots/readme/global-search.png)

### Themes

Choose a preset or customize your own look under **Settings → Appearance**. [Theme sets guide](docs/theme-sets.md)

![Main window with the Catppuccin Latte preset](docs/screenshots/readme/theme-catppuccin-latte.png)

![Chat with an illustrated twilight wallpaper, panel blur, custom bubble colors, and a star-shaped Send icon](docs/screenshots/readme/theme-wallpaper-blur.png)

![Theme sets gallery with light and dark previews of the saved Blue Hour set](docs/screenshots/readme/theme-sets.png)

## Features

**Sign-in and account**

- [x] QR login as an additional device; email and password login with phone verification when needed
- [x] Optional automatic sign-in at startup, with credentials stored in the OS keyring
- [x] Session restore, launch at login, optional start hidden in the tray, and logout
- [x] Letter Sealing decryption, encryption-key import from the phone, group-key recovery, and key re-request from a failed message
- [x] Message cache encryption when a keyring key is available, plus per-chat limits and cleanup warnings
- [x] Edit your own display name, status message, profile picture (including video), and cover image

**Chats and messages**

- [x] 1:1, group, and multi-person chats, official accounts, friends list, add friend by LINE ID, and user profiles
- [x] Text, photos, videos, voice messages, files, and stickers. Received Flex messages and supported links display as cards.
- [x] Photos sent together appear as one grid, as in LINE; right-click a photo to reply to, react to, forward, or save it
- [x] Quoted replies, jump to the original message, jump to the last read message, and older-history paging by scrolling
- [x] Copy a whole message or select part of it; unsend your own messages and apply unsends from other devices
- [x] Six standard LINE reactions and a list of who reacted. Custom LINE emoji reactions are unreliable. [Known issue](#working-on)
- [x] LINE's own artwork for those six, downloaded once from LINE's Chrome extension (about 5 MB, from Google's Chrome Web Store) and cached; the bundled icons show until then or if it fails
- [x] Group mentions with an @ picker, @all, mention notifications, and mentioned-member profiles
- [x] Unicode emoji input and sending owned LINE emoji inline, with still-image display for received LINE emoji
- [x] Native LINE text polls: view, vote, and create with multiple choice, anonymous votes, member-added options, and a closing date
- [x] In-chat message search over saved history, 50 results per page, with jump to the message
- [x] One search for chats, friends and messages in every chat (Ctrl+K; saved history, grouped by chat, hidden chats left out)
- [x] Export a chat's saved history to a .txt file laid out like LINE's own export, or to a .csv for spreadsheets, from the conversation menu (**Export history…**); photos, stickers and files become placeholders such as [Photo], and only messages saved on this computer are included
- [x] Chat filters, name/preview search, pinning, hiding, blocking, muting, and per-account persistence
- [x] Read indicators and group reader lists, global or per-contact read-receipt pauses, mark read up to now, and unread sync from other devices
- [x] Drafts, photo and video attachment previews, paste and drag-and-drop, and messages queued while reconnecting
- [x] Choose Enter or Ctrl+Enter to send from the main composer and optionally review picked or dropped attachments before sending
- [x] Optionally keep received text and already downloaded photos when the sender unsends them
- [x] Picking several files at once, and attaching a folder as one .zip (right-click the attach button or press Ctrl+Shift+O)
- [x] "Open With LINE GTK" from a file manager: pick a chat, and the files wait as attachments until you press Send
- [x] Forward a text, sticker, photo, video, or file from its right-click menu: pick a chat, and text or attachments wait in the composer until you press Send (a sticker is sent as soon as you pick)
- [x] Remind me later from a message's right-click menu (in 1 hour, in 3 hours, or tomorrow at 9:00): a desktop notification opens the chat at that message, and reminders due while the app was closed show at the next sign-in
- [x] [Safer text sends](docs/messaging-m0.md): unknown outcomes remain visible; check the destination before resending, with no automatic replay after timeouts

**Stickers and emoji**

- [x] Sticker picker with account-owned packs, creators' packs from LINE STORE, and personal PNG/APNG packs
- [x] Sticker import with per-file validation, progress, cancellation, retry, rename, remove, and restore of older packs
- [x] Size and background editing, GIF conversion, optimization (resolution, frame rate, palette), and animated hover previews
- [x] Suggestions from owned sticker packs while typing and GIF/meme search via KLIPY or GIPHY with your own API key

**Groups, media, and files**

- [x] Named group notices for invitations, joins, leaves, removals, renames, and picture changes
- [x] Group member list with search, pending invitations, profiles, and inviting up to 100 friends
- [x] Group sender names in bubbles, quotes, and notification titles
- [x] Conversation albums and original photo saving; shared media browser for photos, videos, links, and files
- [x] Image viewer with zoom and drawing, video player, PDF/text/Markdown previews, and open/show-in-folder actions
- [x] Download folders, ask-every-time saving, file-name collision handling, and download progress
- [x] Call-history cards for incoming, outgoing, missed, and unanswered calls, with separate group-call labels

**Desktop, recovery, and appearance**

- [x] Desktop notifications with sender/group titles, sticker images, mention titles, sound, volume, and per-chat mute
- [x] [Reply from notifications](docs/notification-replies.md) in a separate composer, preserving the active chat and its draft
- [x] System tray with recent chats, unread badge, mute timers, close-to-tray, and autostart
- [x] Unread count on the dock/taskbar icon (KDE Plasma, Ubuntu Dock, Dash to Dock, Plank), which asks for attention on an unread mention
- [x] Resume after sleep and network recovery, reconnect retries, stalled-receiver detection, and cached chats at startup
- [x] Discord Rich Presence, adjustable text and UI sizes, animations, and Vietnamese (default), Thai, English, and Japanese UI
- [x] Custom colors, chat wallpapers with panel blur, interface icons, installed fonts, Catppuccin presets, and [theme sets](docs/theme-sets.md) you can save, import, and export
- [x] Cache retention, per-chat message limits, granular cache clearing, diagnostics, and protocol-engine restart
- [x] Experimental 1:1 voice calls with an opt-in setting and QR login

### Keyboard shortcuts

Press **F1** or choose **Keyboard Shortcuts** from the conversation menu to see the full list. Use **Ctrl+K** to search chats, friends and messages, and **Enter** to open the first match. **Alt+Up/Down** switches between visible chats, **Alt+Shift+Up/Down** jumps to the previous or next chat with unread messages, **Ctrl+L** focuses the message composer, and **Alt+End** jumps to the latest messages.

Press **Esc** to dismiss the open poll, GIF browser, sticker picker, or other conversation panel and return to the chat.

### Current limits

- Stable voice calls, video calls, group calls, and screen sharing are unavailable.
- The app supports one signed-in account at a time. Chat backups and account migration are unavailable.
- Albums are read-only. Album video and animated LINE emoji playback are unavailable.

### Read receipts and unread state

Turn on **Do not mark as read** at the top of the window to stop read receipts from this app. The setting survives restarts, and unread badges remain. Turning it off does not mark everything read at once: receipts resume through normal activity, such as opening a chat. In an already open chat at the latest messages, clicking the conversation or composer, typing, or scrolling may send a receipt. Reading older history, the global pause, or a per-contact pause prevents this. Receipts already sent or sent by other devices are unaffected.

To pause one contact, right-click their chat and choose **Do not mark this friend as read**. Their avatar gains an eye-off mark. Opening the chat or receiving messages leaves them unread. Use the same menu to resume; resuming alone sends nothing. Per-contact settings are stored per account. Resuming a contact has no effect while the global pause is on or automatic read receipts are off.

Use **Mark read up to here** at the top of a chat or in its context menu to mark only messages received so far. Pause settings stay on, so later messages remain unread. Only a successfully sent range updates the unread count; new messages arriving during the request or a failed request cannot incorrectly clear it. Read notifications from another device update the chat, open conversation, and tray even while local receipts are paused. This synchronization never sends a receipt and checks the server when needed to avoid clearing newer unread messages.

### Messages and chat controls

Click the arrow beside a message or choose **Reply** from its context menu to quote it. Cancel with × or Esc; switching chats clears the quote. Use the smile button or **React** menu to pick one of six standard reactions. Click a reaction chip to toggle yours. Right-click or long-press it to see who reacted. The picker also offers custom LINE emoji reactions, which can fail to appear here or on other devices.

Open a conversation and click the search icon or press **Ctrl+F** to search saved message text and file names. Results appear newest first, with 50 per page; select one to jump to it in the conversation. Search covers history saved on this computer, so load older messages first if they are missing. Press **Esc** to close search.

To search everything at once, press **Ctrl+K** or click the search icon beside **Chats**. Matching chats and friends appear as you type; messages from every chat follow, grouped by chat with the newest match first. Use **All**, **Chats**, **Friends** or **Messages** to narrow the results; **Ctrl+Shift+F** opens the search on **Messages**. Select a match to jump to it, or select a chat's heading to open it with its own search already filled in. Hidden chats are left out, and only history saved on this computer is searched. The sidebar's chat filter is still there to narrow the chat list.

Right-click a contact chat and confirm **Block** to block that person on LINE. Unblock from the same menu or **Settings → Features → Blocked users**. History remains, the list shows a blocked mark, and the one-to-one composer and send requests are disabled. Their group messages still appear. The server block list refreshes at startup, on resume, and after changes from another device. A failed request retains the last confirmed state. Blocking does not change read-pause settings or send a read receipt. Group behavior follows [LINE's help](https://help2.line.me/line/smartphone?contentId=200002013&lang=ja).

Right-click a friend chat to pin or unpin it. Pinned chats appear first; each group remains sorted by recency. Search, category, and hidden-chat filters still apply. Pins are stored per account on this computer, and pinning sends no read receipt. Right-click a chat to hide it from this computer's chat list, search results, and recent tray chats. Restore it under **Settings → Features → Hidden chats**. History is retained, and hiding or restoring sends no receipt. Hiding the open chat clears the selection. Hidden state persists through new messages and restarts per account, but does not sync to other devices; notification settings are independent.

Use **Unsend** on one of your messages and confirm to request removal on LINE. The app replaces its content only after LINE confirms success; a failure leaves the original. LINE decides eligibility and time limits and shows its standard notice to recipients. Unsend events from other devices are stored per account, so reloading history or restarting does not restore removed content. Already downloaded photos and files are not deleted.

Under **Settings → Features → Keep messages the sender unsent** (off by default), the app can keep the text and photos of messages others send you and then unsend, on this computer only and per account. Only messages received after the switch is turned on are kept; earlier ones cannot be recovered. A kept message stays blurred in its chat with an **Unsent by sender** label until you reveal it. Replying and reacting are disabled for kept messages. Chat previews and notifications still show the normal unsent text. A photo is kept only if it finished downloading before the unsend; the kept copy is encrypted like the message cache, with a temporary readable copy while it is shown. Videos, voice messages, files, and stickers are not kept. Clearing the message cache deletes kept copies, and clearing the media cache deletes kept photos. When a message is not kept, the log records why, without its content. Turning the switch off stops keeping at once and asks whether to delete the copies already kept; deleting is the default.

The sticker picker supports account-owned LINE packs, creators’ packs downloaded from LINE STORE, and personal PNG collections. Choose **From LINE STORE**, browse creators’ packs in your browser or paste a pack link/ID, then choose **Preview pack → Download**. Downloads show progress, can be cancelled, and retain completed images; **Retry missing images** fetches unavailable items again. Owned packs use native LINE stickers; downloaded artwork is labelled **Sends as photos**. Owned collections load their grids when selected, including packs beyond the former 12-pack limit.

While you type in the composer, the app can suggest owned LINE stickers whose keywords match your text, shown in a row above the composer. This is on by default and can be turned off under **Settings → Features → Sticker suggestions while typing**. A suggestion is sent only when you click it, and the text you typed stays in the composer. The keyword data comes from LINE for your owned packs and is cached on this computer, per account for the index. Packs you send from more often rank higher. Stickers from the custom sticker library and personal PNG packs are not suggested, because they have no keywords.

Choose **Import PNG files** to review up to 100 PNG or APNG files and add selected files to a named new or existing personal pack. Each file must be at most 10 MiB and 2048 × 2048 pixels. The app saves private copies, so moving or deleting source files does not break the pack. Identical content is deduplicated; different files with the same name remain separate. Corrupt or unsupported files produce per-file errors. Animated PNGs are limited to 240 frames, 30 seconds, and 32 million decoded canvas pixels. Personal images default to **Original size**, with background removal off.

Click an image to send it using its saved settings, or choose **Edit** (also available by right-click or Shift+F10) to preview size and background changes. Downloaded store images keep the previous **Large** / **Auto-remove background** defaults. Settings are independent for each account, pack, and image. Flat-background removal preserves enclosed artwork; LINE controls the final photo presentation. Rename packs, add PNGs to personal packs, or remove library images/packs without changing source files or sent messages. The picker renders 60 items per page and shows cached hover previews.

Animated creators’ packs download their APNG artwork, with static fallback when animation is unavailable. Store previews, imported-file previews, and picker hover previews can play cached animation; the global animation setting applies. Imported animations are converted to GIF on send, using the existing animated IMAGE transport. Choose **Optimize image** on an item to compare file sizes, optionally resize its longest side (96–1024 px, preserving aspect ratio without upscaling), and adjust GIF frame rate (5–30 fps) and palette (32–256 colors). New animations default to **128 px, 10 fps, and 64 colors** for smaller downloads. Existing saved settings are kept; **Small GIF** applies and previews the lightweight preset. Static images keep their original dimensions by default and use lossless PNG compression; GIF conversion can increase file size and uses binary transparency. Preview before saving or sending. Settings persist per image, originals stay intact, and generated files are cached separately. Reimport a previously downloaded static pack’s link to retrieve its animated artwork.

Saved image packs and originals persist outside the clearable sticker cache. Thumbnails, review previews, and send derivatives remain cache data. **Restore previous image packs** explicitly adopts the older shared library into the current account and migrates saved image settings. See [the implementation plan and validation notes](docs/custom-sticker-library-plan.md).

The composer emoji picker inserts Unicode emoji using the system emoji font (`noto-fonts-emoji` on Arch). It also inserts emoji from your owned LINE packs into the message for sending inline. Received LINE emoji display as still images, with alternative text when an image is unavailable. Quotes and chat previews use alternative text as well.

### GIF and meme search

The **GIF** button beside the sticker button searches KLIPY (GIFs and memes) or GIPHY (GIFs and stickers) with your own API key, which the app stores in Secret Service. Search terms and your IP address go to the provider. Selecting a result stages it as an attachment until you press Send. **Google Images** opens your browser so you can copy an image and paste it into the composer.

### Groups, notifications, and recovery

Group invitation, join, leave, and removal events appear as named notices, including events involving multiple members. Names load in the background. Events received by this computer are stored per account and interleaved with messages by time after reopening or restarting. Limits are 500 events per chat and 5,000 per account; clearing the message cache removes them. Notices cannot be replied to and their IDs are never used for read receipts. Historical group events are unavailable from the message history API, so events missed while the app was closed or disconnected appear only if LINE redelivers them. Group and multi-person bubbles show sender names, including members who are not friends, and update names and quoted sender names after background lookup.

Open **⋮ → Conversation settings**, or right-click a chat and choose **Conversation settings**. Group chats show searchable members and pending invitations; click a member to view their profile. **Invite friends** lets you select up to 100 friends and send LINE invitations. The picker excludes current members, people already invited, and official accounts, and rechecks eligibility before sending. Refresh to see membership changes from other devices. Opening settings from the chat list does not open the conversation or mark it read. Pin, hide, notification, and shared-content shortcuts are also available. Invitation links, QR invitations, member removal, and group renaming are not implemented.

Group notifications show **Sender (Group)** for text, photos, and stickers. Name lookup waits up to 1.2 seconds, then uses a distinct temporary member label if needed and silently updates the same notification later. Sticker notifications show a still image when the notification server supports body images. Image lookup also waits up to 1.2 seconds; a text notification may appear first and be silently updated. A dismissed notification does not reopen. Other servers use an image hint and sticker icon, with text as fallback. Notification images are transparent PNGs up to 200 × 100 pixels and are removed with the sticker cache. Clicking a notification opens the chat; mute settings still apply.

On resume from sleep, the app reconnects its receive stream after two seconds using the saved session, refreshes the chat list and latest 80 messages of the open chat, and merges them without duplicates. Drafts, quotes, scroll position, hidden and pinned chats, and read-pause settings remain. Refresh itself sends no receipt. Pending outgoing bubbles merge after sending finishes. If disconnected, the current view remains and retries occur after 3, 10, and 30 seconds. A **Retry** action appears if needed, and recovery also runs when the network returns. The app uses logind resume notifications, with periodic timing as fallback. Chat previews update when messages load; background loading processes two chats at a time and falls back to **Tap to open** when the latest message is unavailable.

### Media and albums

Click a video thumbnail's play button for a viewer with playback, position, elapsed and total time, and volume controls. Replay after completion, save the video itself, or stop playback by closing the viewer. Playback requires a GTK media backend and suitable codecs. If it fails, use **Retry**, **Open in another app**, or download. If LINE no longer provides the original, the app shows an error instead of saving its thumbnail as a video. Album videos are outside the current feature set.

Use **Album** at the top of a chat to open its albums, or **All chats** for the full list. With no chat selected, the full list appears by default. Open a photo for a larger view and save its original from the photo or image viewer. Existing download location and dialog settings apply; normal saving does not overwrite a same-named file. Originals load 12 at a time, with up to three concurrent downloads, and are reused from the media cache. JPEG, PNG, GIF, and WebP are supported up to 50 MB per original. Album videos are marked unsupported; creating albums or adding and deleting photos is unavailable. Use **Retry** after a failed download or refresh stale album information.

## Requirements

Email login authenticates this client as an additional PC device and may require a phone verification code. Normally the app restores a session using PC credentials. Enable **Save login details and sign in automatically at startup** to save email and password in the OS keyring after successful login. You can add, change, or delete them under **Settings → Account → Automatic sign-in at startup**.

Automatic sign-in runs once at startup. It prefers a saved session and tries email login only if that session is missing or invalid. Temporary network errors do not trigger password login, and a later disconnection caused by login from another PC does not trigger automatic re-login. Required phone verification is shown; incorrect credentials return to manual login. Credentials are stored in a Secret Service-compatible keyring, such as GNOME Keyring, never in config files or command arguments. A keyring failure disables automatic sign-in or returns to manual login. Unlocking the keyring may be required. Removing credentials or logging out disables automatic sign-in and deletes saved credentials. Use QR login for the experimental voice-call feature.

| Dependency | Notes |
| --- | --- |
| Rust | Stable toolchain |
| GTK4 + Libadwaita | GTK4 4.14+ and Libadwaita 1.5+; `pacman -S gtk4 libadwaita` on Arch |
| Deno | Deno 2; build-time protocol compiler; source runs use `deno` or `DENO` |
| Python 3 | Dependency verification and package smoke tests |
| ffmpeg / ffprobe | Voice recording and video thumbnails |
| libsecret (`secret-tool`) + Secret Service | Required for automatic email sign-in |
| Optional | `pdftoppm`, `pdftotext` for PDF previews |

Wayland and X11 both work. Testing has mainly been on Arch-based desktops.

## Install from source

Download the Flatpak (recommended) or the prebuilt `.tar.gz` from [GitHub Releases](https://github.com/WindyWin/Line-GTK/releases), then install the Flatpak with `flatpak install --user ./line-gtk-0.3.0-x86_64.flatpak`. This fork publishes no AUR package; the AUR package `line-gtk` is a third-party build of the upstream project. To build from source, use the requirements above.

Vietnamese and English use `Noto Sans` by default, including as fallback for custom chat and composer fonts. Install `noto-fonts` on Arch Linux. Existing Vietnamese settings using the old `Noto Sans Thai` default migrate automatically. Selecting Japanese uses `Noto Sans CJK JP` with the default font. Install `noto-fonts-cjk` on Arch Linux for Japanese.

```bash
git clone https://github.com/WindyWin/Line-GTK.git
cd Line-GTK
cargo build --release
./scripts/build-sidecar.sh
LINE_GTK_ROOT="$PWD" ./target/release/line-gtk
```

The first sidecar build needs GitHub, npm, and the Deno compiler runtime. It prepares checksum-pinned sources in `protocol/vendor/deps`. After caching dependencies, you can build with `DENO_OFFLINE=1 ./scripts/build-sidecar.sh`. See the [protocol dependency notes](docs/protocol-reliability.md).

On x86-64, you can build your own Flatpak with `./packaging/make-flatpak.sh` after installing Flatpak and Flatpak Builder. See the [local packaging instructions](packaging/README.md#flatpak-bundle).

## Connection security

Since 2026-11-18, Line-GTK defaults to plain LEGY over HTTPS. The app connects directly to LINE at `legy.line-apps.com` using TLS, which protects the connection in transit. This drops the additional LEGY encryption layer because LINE’s encrypted gateway began returning HTTP 404. Letter Sealing is a separate end-to-end encryption layer for supported messages and is unaffected by this setting. See [the transport setting](protocol/src/connection.ts) and [the gateway report](https://github.com/evex-dev/linejs/issues/280).

With plain LEGY, anyone who can inspect the contents of the TLS connection can read the authentication token and request details. This includes a corporate or school proxy that inspects HTTPS using its own trusted root certificate, or malware on your machine that can inspect the connection.

To restore linejs’s automatic mode, quit Line-GTK and start it with the compiled sidecar as follows. Use `true` to force encrypted LEGY for supported requests. If the encrypted gateway still fails, unset the variable or set it to `false` to return to the default.

```bash
LINE_GTK_LEGY_ENCRYPTED=auto LINE_GTK_ROOT="$PWD" ./target/release/line-gtk
```

## Development checks

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
deno task --config protocol/deno.json check
```

## Working on

- Scheduled text messages are planned. The code for call-event handling, keeping unsent messages, and suggestions from owned sticker packs has landed. Live LINE checks for all three are still listed in the roadmap. [Porting progress](docs/yuki-fork-port-roadmap.md#progress)
- Custom LINE emoji reactions can fail to display here or on other devices after sending. The cause is still unconfirmed.
- A local `food-polls` branch adds scheduled dish polls. This work has yet to be published or integrated.
- An original app icon is under review. [PR #7](https://github.com/WindyWin/Line-GTK/pull/7)

## Message decryption and group information

If an earlier login saved the wrong encryption key, use the key refresh button under **Settings → Account** or on a decryption-failed bubble to reauthorize with a phone QR scan. Existing private keys are kept, and the correct key generation is retrieved from the phone. Group information loads in batches; names and images are stored for later launches.

## Warning

This is an unofficial client. Using it may violate LINE's Terms of Service. Prefer a secondary account or device session. LINE login or encryption changes may break the client.

## Acknowledgments

Protocol and end-to-end encryption access LINE through [linejs](https://github.com/evex-dev/linejs) by [evex-dev](https://github.com/evex-dev). This app is a GTK frontend around that library and is not affiliated with LINE Corporation or evex-dev.

## License

[GPL-3.0-or-later](LICENSE)
