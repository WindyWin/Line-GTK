# Line-GTK 0.2.0

First release of the community-maintained fork of [MidnightTale/Line-GTK](https://github.com/MidnightTale/Line-GTK), following upstream 0.1.2.

## Highlights

- **QR login works again.** LINE's encrypted gateway has returned HTTP 404 since 2026-11-18, so the app now uses plain LEGY over HTTPS by default.
- One search for chats, friends and messages (Ctrl+K), with keyboard navigation.
- Custom colors, chat wallpapers, interface icons, fonts, Catppuccin presets and shareable theme sets.
- Forward messages, photo grids, native polls, read indicators and profile editing.
- Japanese, Thai, English and Vietnamese interface.
- New original icons for the six standard reactions.

## Downloads

- `line-gtk-0.2.0-x86_64.flatpak`: recommended for most distributions.
- `line-gtk-0.2.0-x86_64.tar.gz`: prebuilt files, built on Ubuntu 24.04. It needs GTK 4.14+, Libadwaita 1.5+ and ffmpeg.

## Before you install

- This is an unofficial client. Using it may violate LINE's Terms of Service. Prefer a secondary account or device session.
- With plain LEGY, anyone who can see inside the TLS connection (an HTTPS-inspecting proxy, or malware on your machine) can read the authentication token and request details. See "Connection security" in the README.
- Custom LINE emoji reactions can fail to appear.
- Voice calls are experimental.

## Credits

Thanks to MidnightTale, shirafukayayoi, yuki-kanemaru and the [linejs](https://github.com/evex-dev/linejs) authors.
