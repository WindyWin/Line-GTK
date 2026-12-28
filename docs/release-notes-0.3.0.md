# Line-GTK 0.3.0

## Highlights

- **Remind me later** from a message's right-click menu: in 1 hour, in 3 hours or tomorrow at 9:00. The notification opens the chat at that message.
- **Export a chat's saved history** to a .txt file laid out like LINE's own export, or to .csv for spreadsheets. Only messages saved on this computer are included.
- Received locations show as a card with an "Open in Google Maps" button.
- Sticker sets moved to a bottom strip with Recent and usage-based order, in a larger picker.
- GIF search results can be saved into a sticker set.
- The six standard reactions use LINE's own artwork.

## Fixes

- Toasts containing `<`, `>` or `&` are no longer dropped.

## Downloads

- `line-gtk-0.3.0-x86_64.flatpak`: recommended for most distributions.
- `line-gtk-0.3.0-x86_64.tar.gz`: prebuilt files, built on Ubuntu 24.04. It needs GTK 4.14+, Libadwaita 1.5+ and ffmpeg.

## Before you install

- This is an unofficial client. Using it may violate LINE's Terms of Service. Prefer a secondary account or device session.
- On first run the app downloads LINE's Chrome extension (about 5 MB) from Google's Chrome Web Store to get the reaction artwork. The bundled icons are used until then or if it fails.
- With plain LEGY, anyone who can see inside the TLS connection (an HTTPS-inspecting proxy, or malware on your machine) can read the authentication token and request details. See "Connection security" in the README.
- Custom LINE emoji reactions can fail to appear.
- Voice calls are experimental.

## Credits

The location card is ported from ToRoPaPa/Line-GTK, using code from TangerineNightmare/line-gtk-super and yu88569/Line-yux. The toast fix is ported from Smiffeed/Line-GTK.
