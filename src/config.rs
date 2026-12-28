use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::message_reminders::MessageReminder;

pub fn default_font_family(language: &str) -> &'static str {
    match language {
        "ja" => "Noto Sans CJK JP",
        "th" => "Noto Sans Thai",
        _ => "Noto Sans",
    }
}

// Missing fields in existing settings must retain the old default until normalization
// can choose a font using the saved language (rather than the new Vietnamese default).
fn legacy_font_family() -> String {
    "Noto Sans Thai".into()
}

pub const DEFAULT_MESSAGE_CACHE_LIMIT: u32 = 2000;
pub const DEFAULT_STICKER_PREVIEW_SIZE: i32 = 160;
/// Sticker hover preview sizes offered in Settings; 0 means off.
pub const STICKER_PREVIEW_SIZES: [i32; 4] = [0, 120, 160, 220];
pub const DEFAULT_AVATAR_REFRESH_HOURS: u32 = 24;
pub const MAX_AVATAR_REFRESH_HOURS: u32 = 720;
const MAX_MESSAGE_CACHE_LIMIT: u32 = 1_000_000;
/// Choices offered in Settings; 0 means unlimited.
pub const MESSAGE_CACHE_LIMITS: [u32; 4] = [2000, 5000, 10_000, 0];

/// The next preset above `current`, or unlimited once the presets run out.
pub fn next_message_cache_limit(current: u32) -> u32 {
    if current == 0 {
        return 0;
    }
    MESSAGE_CACHE_LIMITS
        .iter()
        .copied()
        .find(|&limit| limit > current)
        .unwrap_or(0)
}

fn deserialize_font_selection<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<FontSelection>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    // Damaged/future typography fields must not discard unrelated settings.
    Ok(serde_json::from_value(value).ok())
}

/// `None` in older settings is migrated using the former default-font behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontSelection {
    Automatic,
    System,
    Installed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 起動時に限り、保存セッションが使えなければキーストアの認証情報でログインする。
    pub startup_auto_login: bool,
    /// true: Enter sends and Shift+Enter inserts a newline.
    /// false: Ctrl+Enter sends and Enter inserts a newline.
    pub send_on_enter: bool,
    /// Keep the text of received messages that the sender unsends, on this
    /// computer, per account. Off by default; only messages received while it
    /// is on are kept.
    pub keep_received_unsent: bool,
    /// Files chosen from the picker or dropped onto the chat wait in the
    /// composer's attachment list for review instead of sending immediately.
    pub queue_selected_attachments: bool,
    /// A folder chosen in the attachment picker is packed into one `.zip`.
    /// Off adds the folder's files one by one instead.
    pub zip_attached_folders: bool,
    /// Desktop notifications show the message text and sticker or photo.
    /// Off shows only who wrote, with a generic line in place of the content.
    pub notification_preview: bool,
    /// Edge length of the sticker hover preview in pixels; 0 turns it off.
    pub sticker_preview_size: i32,
    /// While typing, suggest owned stickers whose keywords match the text.
    /// A suggestion is sent only when it is clicked. On by default.
    pub sticker_suggestions: bool,
    pub theme: String, // system | dark | light
    /// Independent from appearance mode; unknown IDs fall back at runtime.
    pub theme_set_id: String,
    /// Personal semantic overrides, independent of appearance mode.
    #[serde(deserialize_with = "crate::theme::deserialize_custom_colors")]
    pub custom_colors: crate::theme::CustomColors,
    pub chat_backgrounds: crate::theme::Backgrounds,
    pub custom_icons: crate::theme::icons::Icons,
    pub language: String, // vi | en | th | ja
    pub font_scale: f64,  // Text scale 0.60 .. 1.40 (1.0 = 100%)
    /// Any installed font family name, e.g. "Noto Sans", "Inter", "Sarasa Gothic"
    #[serde(default = "legacy_font_family")]
    pub font_family: String,
    /// Separate intent from the family name: an explicitly selected default
    /// family must survive language changes and settings reloads.
    #[serde(default, deserialize_with = "deserialize_font_selection")]
    pub font_selection: Option<FontSelection>,
    /// UI motion: page crossfades, message enter, hover easing. Off = instant.
    pub animations: bool,
    /// Cache retention: smart | day | week | month | forever
    pub cache_retention: String,
    pub avatar_refresh_hours: u32,
    /// Messages kept per chat on disk; 0 = unlimited.
    pub message_cache_limit: u32,
    pub notifications: bool,
    /// Play the desktop/system notification sound with alerts.
    pub notification_sound: bool,
    /// Notification sound gain for file-based fallbacks (0.0 .. 2.0).
    pub notification_sound_volume: f64,
    pub auto_mark_read: bool,
    /// このアプリからの既読通知を停止する。
    pub pause_read_receipts: bool,
    /// アカウントごとに既読通知を止めるトークID。
    pub read_receipts_paused_chats: BTreeMap<String, BTreeSet<String>>,
    /// Last opened chat mid (restored on launch).
    pub last_chat_mid: String,
    /// Last confirmed read message, isolated by account and chat.
    pub last_read_messages: BTreeMap<String, BTreeMap<String, String>>,
    /// アカウントごとの非表示トーク（トークID → 復元画面用の名前）。
    pub hidden_chats: BTreeMap<String, BTreeMap<String, String>>,
    /// このPCで一覧の上部に固定するトーク。アカウントごとに保存する。
    pub pinned_chats: BTreeMap<String, BTreeSet<String>>,
    /// PulseAudio / PipeWire source name, or empty / "default".
    pub audio_input: String,
    /// PulseAudio / PipeWire sink name, or empty / "default".
    pub audio_output: String,
    /// Call microphone gain (0.0 .. 2.5), 1.0 = unity.
    pub call_mic_volume: f64,
    /// Call speaker gain (0.0 .. 2.5), 1.0 = unity.
    pub call_spk_volume: f64,
    /// Chat list sidebar width in px (remembered across launches).
    pub sidebar_width: i32,
    /// Unlock experimental voice calls (unstable; off by default).
    pub experimental_calls: bool,
    /// Keep a StatusNotifierItem tray icon while running.
    pub tray_enabled: bool,
    /// Close window button hides to tray instead of quitting (requires tray).
    pub close_to_tray: bool,
    /// Start with the desktop session (XDG autostart entry / Background portal).
    pub autostart: bool,
    /// Autostarted instances stay in the tray instead of opening the window.
    pub autostart_hidden: bool,
    /// Show Discord Rich Presence while the app is running.
    pub discord_rpc: bool,
    /// Discord Application (Client) ID. Empty uses the built-in LINE GTK app ID.
    pub discord_rpc_client_id: String,
    /// Include the open chat name in Discord presence (privacy trade-off).
    pub discord_rpc_show_chat: bool,
    /// Show your LINE profile photo as the Discord small image.
    pub discord_rpc_show_avatar: bool,
    /// Show your LINE display name in Discord presence (details / avatar tooltip).
    pub discord_rpc_show_name: bool,
    /// Unix epoch seconds until which desktop notifications are muted (0 = not muted).
    pub notifications_muted_until: i64,
    /// When true, always show a Save dialog. When false, save into the type folder.
    pub download_ask_every_time: bool,
    /// Destination folders (empty = system Downloads). Absolute paths preferred.
    pub download_dir_image: String,
    pub download_dir_video: String,
    pub download_dir_audio: String,
    pub download_dir_file: String,
    /// "Remind me later" on messages, per account. Ids and times only.
    pub message_reminders: BTreeMap<String, Vec<MessageReminder>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            startup_auto_login: false,
            send_on_enter: true,
            keep_received_unsent: false,
            queue_selected_attachments: false,
            zip_attached_folders: true,
            notification_preview: true,
            sticker_preview_size: DEFAULT_STICKER_PREVIEW_SIZE,
            sticker_suggestions: true,
            theme: "system".into(),
            theme_set_id: crate::theme::DEFAULT_THEME_ID.into(),
            custom_colors: crate::theme::CustomColors::default(),
            chat_backgrounds: crate::theme::Backgrounds::default(),
            custom_icons: crate::theme::icons::Icons::default(),
            language: "vi".into(),
            font_scale: 1.0,
            font_family: default_font_family("vi").into(),
            font_selection: None,
            animations: true,
            cache_retention: "smart".into(),
            avatar_refresh_hours: DEFAULT_AVATAR_REFRESH_HOURS,
            message_cache_limit: DEFAULT_MESSAGE_CACHE_LIMIT,
            notifications: true,
            notification_sound: true,
            notification_sound_volume: 1.0,
            auto_mark_read: true,
            pause_read_receipts: false,
            read_receipts_paused_chats: BTreeMap::new(),
            last_chat_mid: String::new(),
            last_read_messages: BTreeMap::new(),
            hidden_chats: BTreeMap::new(),
            pinned_chats: BTreeMap::new(),
            audio_input: String::new(),
            audio_output: String::new(),
            call_mic_volume: 1.0,
            call_spk_volume: 1.0,
            sidebar_width: 320,
            experimental_calls: false,
            tray_enabled: true,
            close_to_tray: true,
            autostart: false,
            autostart_hidden: true,
            discord_rpc: false,
            discord_rpc_client_id: String::new(),
            discord_rpc_show_chat: false,
            discord_rpc_show_avatar: false,
            discord_rpc_show_name: false,
            notifications_muted_until: 0,
            download_ask_every_time: false,
            download_dir_image: String::new(),
            download_dir_video: String::new(),
            download_dir_audio: String::new(),
            download_dir_file: String::new(),
            message_reminders: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum ChatPreference {
    QueueAttachments(bool),
    ZipFolders(bool),
    NotificationPreview(bool),
    StickerPreviewSize(i32),
}

impl AppConfig {
    /// Saves one chat preference, restoring all of them if the write fails.
    pub fn set_chat_preference(
        &mut self,
        data_dir: &Path,
        preference: ChatPreference,
    ) -> std::io::Result<()> {
        let previous = (
            self.queue_selected_attachments,
            self.zip_attached_folders,
            self.notification_preview,
            self.sticker_preview_size,
        );
        match preference {
            ChatPreference::QueueAttachments(value) => self.queue_selected_attachments = value,
            ChatPreference::ZipFolders(value) => self.zip_attached_folders = value,
            ChatPreference::NotificationPreview(value) => self.notification_preview = value,
            ChatPreference::StickerPreviewSize(value) => {
                if !STICKER_PREVIEW_SIZES.contains(&value) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "invalid sticker preview size",
                    ));
                }
                self.sticker_preview_size = value;
            }
        }
        if let Err(error) = self.save_atomic(data_dir) {
            (
                self.queue_selected_attachments,
                self.zip_attached_folders,
                self.notification_preview,
                self.sticker_preview_size,
            ) = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn last_read_message(&self, account: &str, chat: &str) -> Option<&str> {
        self.last_read_messages
            .get(account)?
            .get(chat)
            .map(String::as_str)
    }

    pub fn set_last_read_message(
        &mut self,
        data_dir: &Path,
        account: &str,
        chat: &str,
        message: &str,
    ) -> std::io::Result<()> {
        let Some(id) = message.parse::<u128>().ok().filter(|id| *id > 0) else {
            return Ok(());
        };
        if account.is_empty()
            || chat.is_empty()
            || self
                .last_read_message(account, chat)
                .and_then(|previous| previous.parse::<u128>().ok())
                .is_some_and(|previous| previous >= id)
        {
            return Ok(());
        }
        let previous = self.last_read_messages.clone();
        self.last_read_messages
            .entry(account.into())
            .or_default()
            .insert(chat.into(), message.into());
        if let Err(error) = self.save_atomic(data_dir) {
            self.last_read_messages = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_send_on_enter(&mut self, data_dir: &Path, enabled: bool) -> std::io::Result<()> {
        let previous = self.send_on_enter;
        self.send_on_enter = enabled;
        if let Err(error) = self.save_atomic(data_dir) {
            self.send_on_enter = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Saves the keep-unsent setting, restoring the previous value if the write fails.
    pub fn set_keep_received_unsent(
        &mut self,
        data_dir: &Path,
        enabled: bool,
    ) -> std::io::Result<()> {
        let previous = self.keep_received_unsent;
        self.keep_received_unsent = enabled;
        if let Err(error) = self.save_atomic(data_dir) {
            self.keep_received_unsent = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Saves the sticker suggestion setting, restoring the previous value if the write fails.
    pub fn set_sticker_suggestions(
        &mut self,
        data_dir: &Path,
        enabled: bool,
    ) -> std::io::Result<()> {
        let previous = self.sticker_suggestions;
        self.sticker_suggestions = enabled;
        if let Err(error) = self.save_atomic(data_dir) {
            self.sticker_suggestions = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn message_reminders(&self, account: &str) -> &[MessageReminder] {
        self.message_reminders
            .get(account)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Adds or moves the reminder for one message, restoring the list if the
    /// write fails.
    pub fn set_message_reminder(
        &mut self,
        data_dir: &Path,
        account: &str,
        reminder: MessageReminder,
    ) -> std::io::Result<()> {
        if account.trim().is_empty() || !reminder.valid() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an account and a sent message are needed",
            ));
        }
        let previous = self.message_reminders.clone();
        crate::message_reminders::put(
            self.message_reminders.entry(account.into()).or_default(),
            reminder,
        );
        if let Err(error) = self.save_atomic(data_dir) {
            self.message_reminders = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Removes the reminder for one message. Returns whether there was one.
    pub fn remove_message_reminder(
        &mut self,
        data_dir: &Path,
        account: &str,
        chat_mid: &str,
        message_id: &str,
    ) -> std::io::Result<bool> {
        let previous = self.message_reminders.clone();
        let Some(reminders) = self.message_reminders.get_mut(account) else {
            return Ok(false);
        };
        if !crate::message_reminders::remove(reminders, chat_mid, message_id) {
            return Ok(false);
        }
        if reminders.is_empty() {
            self.message_reminders.remove(account);
        }
        if let Err(error) = self.save_atomic(data_dir) {
            self.message_reminders = previous;
            return Err(error);
        }
        Ok(true)
    }

    pub fn is_chat_pinned(&self, account: &str, mid: &str) -> bool {
        self.pinned_chats
            .get(account)
            .is_some_and(|chats| chats.contains(mid))
    }

    pub fn set_chat_pinned(
        &mut self,
        data_dir: &Path,
        account: &str,
        mid: &str,
        pinned: bool,
    ) -> std::io::Result<()> {
        if account.trim().is_empty() || mid.trim().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "アカウントとトークIDが必要です",
            ));
        }
        let previous = self.pinned_chats.clone();
        if pinned {
            self.pinned_chats
                .entry(account.into())
                .or_default()
                .insert(mid.into());
        } else if let Some(chats) = self.pinned_chats.get_mut(account) {
            chats.remove(mid);
            if chats.is_empty() {
                self.pinned_chats.remove(account);
            }
        }
        if let Err(error) = self.save_atomic(data_dir) {
            self.pinned_chats = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn is_chat_hidden(&self, account: &str, mid: &str) -> bool {
        self.hidden_chats
            .get(account)
            .is_some_and(|chats| chats.contains_key(mid))
    }

    pub fn set_chat_hidden(
        &mut self,
        data_dir: &Path,
        account: &str,
        mid: &str,
        name: Option<&str>,
    ) -> std::io::Result<()> {
        if account.trim().is_empty() || mid.trim().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "アカウントとトークIDが必要です",
            ));
        }
        let previous = self.hidden_chats.clone();
        let last_chat = self.last_chat_mid.clone();
        if let Some(name) = name {
            self.hidden_chats.entry(account.into()).or_default().insert(
                mid.into(),
                if name.trim().is_empty() { mid } else { name }.into(),
            );
            if self.last_chat_mid == mid {
                self.last_chat_mid.clear();
            }
        } else if let Some(chats) = self.hidden_chats.get_mut(account) {
            chats.remove(mid);
            if chats.is_empty() {
                self.hidden_chats.remove(account);
            }
        }
        if let Err(error) = self.save_atomic(data_dir) {
            self.hidden_chats = previous;
            self.last_chat_mid = last_chat;
            return Err(error);
        }
        Ok(())
    }

    pub fn can_mark_read(&self) -> bool {
        self.auto_mark_read && !self.pause_read_receipts
    }

    pub fn chat_read_receipts_paused(&self, account: &str, mid: &str) -> bool {
        self.read_receipts_paused_chats
            .get(account)
            .is_some_and(|chats| chats.contains(mid))
    }

    pub fn can_mark_chat_read(&self, account: &str, mid: &str) -> bool {
        !account.is_empty()
            && !mid.is_empty()
            && self.can_mark_read()
            && !self.chat_read_receipts_paused(account, mid)
    }

    pub fn set_chat_read_receipts_paused(
        &mut self,
        data_dir: &Path,
        account: &str,
        mid: &str,
        paused: bool,
    ) -> std::io::Result<()> {
        if account.trim().is_empty() || mid.trim().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "アカウントとトークIDが必要です",
            ));
        }
        let previous = self.read_receipts_paused_chats.clone();
        if paused {
            self.read_receipts_paused_chats
                .entry(account.into())
                .or_default()
                .insert(mid.into());
        } else if let Some(chats) = self.read_receipts_paused_chats.get_mut(account) {
            chats.remove(mid);
            if chats.is_empty() {
                self.read_receipts_paused_chats.remove(account);
            }
        }
        if let Err(error) = self.save_atomic(data_dir) {
            self.read_receipts_paused_chats = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_read_receipts_paused(
        &mut self,
        data_dir: &Path,
        paused: bool,
    ) -> std::io::Result<()> {
        let previous = self.pause_read_receipts;
        self.pause_read_receipts = paused;
        if let Err(error) = self.save_atomic(data_dir) {
            self.pause_read_receipts = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn font_selection(&self) -> FontSelection {
        self.font_selection.unwrap_or_else(|| {
            if self.font_family.is_empty() {
                FontSelection::System
            } else if self.font_family == default_font_family(&self.language)
                || self.font_family == legacy_font_family()
            {
                FontSelection::Automatic
            } else {
                FontSelection::Installed
            }
        })
    }

    pub fn effective_font_family(&self) -> &str {
        match self.font_selection() {
            FontSelection::Automatic => default_font_family(&self.language),
            FontSelection::System => "",
            FontSelection::Installed => &self.font_family,
        }
    }

    pub fn set_font_selection(&mut self, selection: FontSelection, family: &str) {
        self.font_selection = Some(selection);
        self.font_family = match selection {
            FontSelection::Automatic => default_font_family(&self.language).into(),
            FontSelection::System => String::new(),
            FontSelection::Installed => family.trim().into(),
        };
    }

    pub fn set_font(
        &mut self,
        data_dir: &Path,
        selection: FontSelection,
        family: &str,
    ) -> std::io::Result<()> {
        let previous = (self.font_selection, self.font_family.clone());
        self.set_font_selection(selection, family);
        if let Err(error) = self.save_atomic(data_dir) {
            (self.font_selection, self.font_family) = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_text_scale(&mut self, data_dir: &Path, scale: f64) -> std::io::Result<()> {
        let previous = self.font_scale;
        self.font_scale = finite_or(scale, 1.0).clamp(0.60, 1.40);
        if let Err(error) = self.save_atomic(data_dir) {
            self.font_scale = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_language(&mut self, language: &str) {
        let selection = self.font_selection();
        self.language = language.into();
        let family = self.font_family.clone();
        self.set_font_selection(selection, &family);
    }

    pub fn path(data_dir: &std::path::Path) -> PathBuf {
        data_dir.join("settings.json")
    }

    pub fn load(data_dir: &std::path::Path) -> Self {
        let path = Self::path(data_dir);
        let mut cfg = match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|error| {
                tracing::error!(?path, %error, "invalid settings; using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        cfg.normalize();
        cfg
    }

    pub fn save(&self, data_dir: &std::path::Path) {
        if let Err(error) = self.save_atomic(data_dir) {
            tracing::error!(?data_dir, %error, "failed to save settings");
        }
    }

    /// Select an immutable preset without replacing personal appearance components.
    pub fn set_theme_selection(
        &mut self,
        data_dir: &Path,
        selection: crate::theme::presets::Selection,
    ) -> std::io::Result<()> {
        let previous = (self.theme.clone(), self.theme_set_id.clone());
        self.theme = selection.mode().into();
        // Changing only the mode stays on the saved set being used.
        if selection.id() != crate::theme::DEFAULT_THEME_ID
            || !crate::theme::sets::valid_id(&self.theme_set_id)
        {
            self.theme_set_id = selection.id().into();
        }
        if let Err(error) = self.save_atomic(data_dir) {
            (self.theme, self.theme_set_id) = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Applying personal colors leaves the preset so the saved edit is visible.
    /// Retain preferences changed while the editor was open.
    pub fn set_custom_colors(
        &mut self,
        data_dir: &Path,
        colors: crate::theme::CustomColors,
    ) -> std::io::Result<()> {
        let previous = std::mem::replace(&mut self.custom_colors, colors);
        let previous_id = self.theme_set_id.clone();
        if crate::theme::presets::palette(&self.theme_set_id).is_some() {
            self.theme_set_id = crate::theme::DEFAULT_THEME_ID.into();
        }
        if let Err(error) = self.save_atomic(data_dir) {
            self.custom_colors = previous;
            self.theme_set_id = previous_id;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_chat_backgrounds(
        &mut self,
        data_dir: &Path,
        backgrounds: crate::theme::Backgrounds,
    ) -> std::io::Result<()> {
        let previous = std::mem::replace(&mut self.chat_backgrounds, backgrounds);
        if let Err(error) = self.save_atomic(data_dir) {
            self.chat_backgrounds = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn set_custom_icons(
        &mut self,
        data_dir: &Path,
        icons: crate::theme::icons::Icons,
    ) -> std::io::Result<()> {
        let previous = std::mem::replace(&mut self.custom_icons, icons);
        if let Err(error) = self.save_atomic(data_dir) {
            self.custom_icons = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Personal appearance as stored, ignoring any selected preset.
    pub fn personal_look(&self) -> crate::theme::sets::Look {
        use crate::theme::sets::Font;
        crate::theme::sets::Look {
            colors: self.custom_colors.clone(),
            backgrounds: self.chat_backgrounds.clone(),
            icons: self.custom_icons.clone(),
            font: match self.font_selection() {
                FontSelection::Automatic => Font::Automatic,
                FontSelection::System => Font::System,
                FontSelection::Installed => Font::Installed {
                    family: self.font_family.clone(),
                },
            },
        }
    }

    /// What is on screen: the personal appearance, with a selected preset's
    /// colors in its variant.
    pub fn visible_look(&self) -> (Option<crate::theme::sets::Mode>, crate::theme::sets::Look) {
        use crate::theme::{presets, sets::Mode};
        let mut look = self.personal_look();
        let mut mode = Mode::from_setting(&self.theme);
        if let (Some(palette), Some(dark)) = (
            presets::palette(&self.theme_set_id),
            presets::is_dark(&self.theme_set_id),
        ) {
            *look.colors.variant_mut(dark) = palette.clone();
            mode = Some(if dark { Mode::Dark } else { Mode::Light });
        }
        (mode, look)
    }

    fn replace_appearance(
        &mut self,
        data_dir: &Path,
        look: &crate::theme::sets::Look,
        mode: &str,
        theme_set_id: &str,
    ) -> std::io::Result<()> {
        use crate::theme::sets::Font;
        let previous = self.clone();
        self.theme = mode.into();
        self.theme_set_id = theme_set_id.into();
        self.custom_colors = look.colors.clone();
        self.chat_backgrounds = look.backgrounds.clone();
        self.custom_icons = look.icons.clone();
        match &look.font {
            Font::Automatic => self.set_font_selection(FontSelection::Automatic, ""),
            Font::System => self.set_font_selection(FontSelection::System, ""),
            Font::Installed { family } => self.set_font_selection(FontSelection::Installed, family),
        }
        if let Err(error) = self.save_atomic(data_dir) {
            *self = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Copy a saved set into the personal appearance, so the editors change a
    /// working copy and never the saved set. Text scale is not affected.
    pub fn use_theme_set(
        &mut self,
        data_dir: &Path,
        set: &crate::theme::sets::ThemeSet,
    ) -> std::io::Result<()> {
        let mode = set.mode.map(|mode| mode.setting().to_string());
        let mode = mode.unwrap_or_else(|| self.theme.clone());
        self.replace_appearance(data_dir, &set.look, &mode, &set.id)
    }

    /// Return to the built-in appearance.
    pub fn reset_appearance(&mut self, data_dir: &Path) -> std::io::Result<()> {
        self.replace_appearance(
            data_dir,
            &Default::default(),
            "system",
            crate::theme::DEFAULT_THEME_ID,
        )
    }

    /// Record which saved set the personal appearance belongs to.
    pub fn set_theme_set_id(&mut self, data_dir: &Path, id: &str) -> std::io::Result<()> {
        let previous = std::mem::replace(&mut self.theme_set_id, id.into());
        if let Err(error) = self.save_atomic(data_dir) {
            self.theme_set_id = previous;
            return Err(error);
        }
        Ok(())
    }

    fn save_atomic(&self, data_dir: &Path) -> std::io::Result<()> {
        ensure_private_dir(data_dir)?;
        let mut normalized = self.clone();
        normalized.normalize();
        let contents = serde_json::to_vec_pretty(&normalized)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let path = Self::path(data_dir);
        let temporary = data_dir.join(".settings.json.tmp");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(&contents)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
        }
        fs::rename(&temporary, &path)?;
        Ok(())
    }

    fn normalize(&mut self) {
        if !STICKER_PREVIEW_SIZES.contains(&self.sticker_preview_size) {
            self.sticker_preview_size = DEFAULT_STICKER_PREVIEW_SIZE;
        }
        if !matches!(self.theme.as_str(), "system" | "dark" | "light") {
            self.theme = "system".into();
        }
        if !matches!(self.language.as_str(), "vi" | "en" | "th" | "ja") {
            self.language = "vi".into();
        }
        let selection = self.font_selection();
        let family = self.font_family.clone();
        self.set_font_selection(selection, &family);
        if !matches!(
            self.cache_retention.as_str(),
            "smart" | "day" | "week" | "month" | "forever"
        ) {
            self.cache_retention = "smart".into();
        }
        self.avatar_refresh_hours = self.avatar_refresh_hours.clamp(1, MAX_AVATAR_REFRESH_HOURS);
        if self.message_cache_limit != 0 {
            self.message_cache_limit = self.message_cache_limit.clamp(100, MAX_MESSAGE_CACHE_LIMIT);
        }
        self.font_scale = finite_or(self.font_scale, 1.0).clamp(0.60, 1.40);
        self.notification_sound_volume =
            finite_or(self.notification_sound_volume, 1.0).clamp(0.0, 2.0);
        self.call_mic_volume = finite_or(self.call_mic_volume, 1.0).clamp(0.0, 2.5);
        self.call_spk_volume = finite_or(self.call_spk_volume, 1.0).clamp(0.0, 2.5);
        self.sidebar_width = self.sidebar_width.clamp(80, 520);
        self.notifications_muted_until = self.notifications_muted_until.max(0);
        self.read_receipts_paused_chats.retain(|account, chats| {
            chats.retain(|mid| !mid.trim().is_empty());
            !account.trim().is_empty() && !chats.is_empty()
        });
        self.hidden_chats.retain(|account, chats| {
            chats.retain(|mid, _| !mid.trim().is_empty());
            !account.trim().is_empty() && !chats.is_empty()
        });
        self.pinned_chats.retain(|account, chats| {
            chats.retain(|mid| !mid.trim().is_empty());
            !account.trim().is_empty() && !chats.is_empty()
        });
        self.message_reminders.retain(|account, reminders| {
            crate::message_reminders::tidy(reminders);
            !account.trim().is_empty() && !reminders.is_empty()
        });
    }

    /// Discord Application ID from settings, env, or the built-in default.
    pub fn discord_app_id(&self) -> String {
        let custom = self.discord_rpc_client_id.trim();
        if !custom.is_empty() {
            return custom.to_string();
        }
        if let Ok(env_id) = std::env::var("LINE_GTK_DISCORD_APP_ID") {
            let env_id = env_id.trim();
            if !env_id.is_empty() {
                return env_id.to_string();
            }
        }
        crate::discord_rpc::DEFAULT_APP_ID.trim().to_string()
    }

    pub fn system_downloads_dir() -> PathBuf {
        dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn resolve_download_dir(configured: &str) -> PathBuf {
        let trimmed = configured.trim();
        if trimmed.is_empty() {
            return Self::system_downloads_dir();
        }
        let p = PathBuf::from(trimmed);
        if p.is_absolute() {
            p
        } else if let Some(home) = dirs::home_dir() {
            home.join(trimmed.trim_start_matches("~/").trim_start_matches('/'))
        } else {
            p
        }
    }

    /// Folder used for saving a downloaded media type (IMAGE/VIDEO/AUDIO/FILE…).
    pub fn download_dir_for(&self, content_type: &str) -> PathBuf {
        let configured = match content_type.to_ascii_uppercase().as_str() {
            "IMAGE" | "STICKER" => &self.download_dir_image,
            "VIDEO" => &self.download_dir_video,
            "AUDIO" => &self.download_dir_audio,
            _ => &self.download_dir_file,
        };
        Self::resolve_download_dir(configured)
    }

    pub fn set_download_dir_for(&mut self, content_type: &str, path: String) {
        match content_type.to_ascii_uppercase().as_str() {
            "IMAGE" | "STICKER" => self.download_dir_image = path,
            "VIDEO" => self.download_dir_video = path,
            "AUDIO" => self.download_dir_audio = path,
            _ => self.download_dir_file = path,
        }
    }

    pub fn download_dir_display(configured: &str) -> String {
        if configured.trim().is_empty() {
            Self::system_downloads_dir().display().to_string()
        } else {
            Self::resolve_download_dir(configured).display().to_string()
        }
    }
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

pub fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn chat_preferences_default_for_old_files_and_persist() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"language":"ja","send_on_enter":false}"#).unwrap();
        assert_eq!(
            (
                config.queue_selected_attachments,
                config.zip_attached_folders,
                config.notification_preview,
                config.sticker_preview_size
            ),
            (false, true, true, 160)
        );
        let directory =
            std::env::temp_dir().join(format!("line-gtk-chat-preferences-{}", std::process::id()));
        for preference in [
            ChatPreference::QueueAttachments(true),
            ChatPreference::ZipFolders(false),
            ChatPreference::NotificationPreview(false),
            ChatPreference::StickerPreviewSize(220),
        ] {
            config.set_chat_preference(&directory, preference).unwrap();
        }
        let loaded = AppConfig::load(&directory);
        assert_eq!(
            (
                loaded.queue_selected_attachments,
                loaded.zip_attached_folders,
                loaded.notification_preview,
                loaded.sticker_preview_size
            ),
            (true, false, false, 220)
        );
        assert!(!loaded.send_on_enter);
        assert_eq!(loaded.language, "ja");
        assert!(
            config
                .set_chat_preference(&directory, ChatPreference::StickerPreviewSize(-1))
                .is_err()
        );
        assert_eq!(config.sticker_preview_size, 220);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn chat_preferences_roll_back_when_saving_fails() {
        let directory = std::env::temp_dir().join(format!(
            "line-gtk-chat-preferences-failure-{}",
            std::process::id()
        ));
        let mut config = AppConfig::default();
        config.save_atomic(&directory).unwrap();
        fs::create_dir(directory.join(".settings.json.tmp")).unwrap();
        for preference in [
            ChatPreference::QueueAttachments(true),
            ChatPreference::ZipFolders(false),
            ChatPreference::NotificationPreview(false),
            ChatPreference::StickerPreviewSize(0),
        ] {
            assert!(config.set_chat_preference(&directory, preference).is_err());
            assert_eq!(
                (
                    config.queue_selected_attachments,
                    config.zip_attached_folders,
                    config.notification_preview,
                    config.sticker_preview_size
                ),
                (false, true, true, 160)
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn keep_received_unsent_is_off_for_old_files_and_persists() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"language":"ja","send_on_enter":false}"#).unwrap();
        assert!(
            !config.keep_received_unsent,
            "old settings files keep nothing"
        );
        let directory =
            std::env::temp_dir().join(format!("line-gtk-keep-unsent-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for enabled in [true, false, true] {
            config
                .set_keep_received_unsent(&directory, enabled)
                .unwrap();
            let loaded = AppConfig::load(&directory);
            assert_eq!(loaded.keep_received_unsent, enabled);
            assert_eq!(loaded.language, "ja");
            assert!(!loaded.send_on_enter);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn keep_received_unsent_save_failure_restores_the_previous_value() {
        let directory = std::env::temp_dir().join(format!(
            "line-gtk-keep-unsent-failure-{}",
            std::process::id()
        ));
        let mut config = AppConfig::default();
        config.save_atomic(&directory).unwrap();
        fs::create_dir(directory.join(".settings.json.tmp")).unwrap();
        assert!(config.set_keep_received_unsent(&directory, true).is_err());
        assert!(!config.keep_received_unsent);
        assert!(!AppConfig::load(&directory).keep_received_unsent);
        config.keep_received_unsent = true;
        assert!(config.set_keep_received_unsent(&directory, false).is_err());
        assert!(config.keep_received_unsent);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn sticker_suggestions_default_on_for_old_files_and_persist() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"language":"ja","send_on_enter":false}"#).unwrap();
        assert!(
            config.sticker_suggestions,
            "old settings files get the default"
        );
        let directory =
            std::env::temp_dir().join(format!("line-gtk-sticker-suggest-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for enabled in [false, true, false] {
            config.set_sticker_suggestions(&directory, enabled).unwrap();
            let loaded = AppConfig::load(&directory);
            assert_eq!(loaded.sticker_suggestions, enabled);
            assert_eq!(loaded.language, "ja");
            assert!(!loaded.send_on_enter);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn sticker_suggestions_save_failure_restores_the_previous_value() {
        let directory = std::env::temp_dir().join(format!(
            "line-gtk-sticker-suggest-failure-{}",
            std::process::id()
        ));
        let mut config = AppConfig::default();
        config.save_atomic(&directory).unwrap();
        fs::create_dir(directory.join(".settings.json.tmp")).unwrap();
        assert!(config.sticker_suggestions);
        assert!(config.set_sticker_suggestions(&directory, false).is_err());
        assert!(config.sticker_suggestions);
        assert!(AppConfig::load(&directory).sticker_suggestions);
        config.sticker_suggestions = false;
        assert!(config.set_sticker_suggestions(&directory, true).is_err());
        assert!(!config.sticker_suggestions);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn invalid_sticker_preview_sizes_restore_the_normal_size() {
        for size in [-1, 1, 9999] {
            let mut config = AppConfig {
                sticker_preview_size: size,
                ..AppConfig::default()
            };
            config.normalize();
            assert_eq!(config.sticker_preview_size, 160);
        }
    }

    #[test]
    fn send_key_defaults_to_enter_persists_and_keeps_other_settings() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"language":"ja","pause_read_receipts":true}"#).unwrap();
        assert!(config.send_on_enter, "existing settings keep Enter-to-send");
        let directory =
            std::env::temp_dir().join(format!("line-gtk-send-key-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for enabled in [false, true] {
            config.set_send_on_enter(&directory, enabled).unwrap();
            let loaded = AppConfig::load(&directory);
            assert_eq!(loaded.send_on_enter, enabled);
            assert_eq!(loaded.language, "ja");
            assert!(loaded.pause_read_receipts);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn send_key_save_failure_keeps_the_previous_binding() {
        let directory =
            std::env::temp_dir().join(format!("line-gtk-send-key-failure-{}", std::process::id()));
        let mut config = AppConfig::default();
        config.save_atomic(&directory).unwrap();
        fs::create_dir(directory.join(".settings.json.tmp")).unwrap();
        assert!(config.set_send_on_enter(&directory, false).is_err());
        assert!(config.send_on_enter);
        assert!(AppConfig::load(&directory).send_on_enter);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn last_read_positions_persist_per_account_and_only_advance() {
        let dir =
            std::env::temp_dir().join(format!("line-gtk-read-position-{}", std::process::id()));
        let mut cfg: super::AppConfig = serde_json::from_str("{}").unwrap();
        assert!(cfg.last_read_message("self", "chat").is_none());
        cfg.set_last_read_message(&dir, "self", "chat", "9007199254740993")
            .unwrap();
        cfg.set_last_read_message(&dir, "self", "chat", "99")
            .unwrap();
        cfg.set_last_read_message(&dir, "other", "chat", "100")
            .unwrap();
        cfg.set_last_read_message(&dir, "self", "other-chat", "200")
            .unwrap();
        cfg.set_last_read_message(&dir, "self", "chat", "pending-1")
            .unwrap();
        let loaded = super::AppConfig::load(&dir);
        assert_eq!(
            loaded.last_read_message("self", "chat"),
            Some("9007199254740993")
        );
        assert_eq!(loaded.last_read_message("other", "chat"), Some("100"));
        assert_eq!(loaded.last_read_message("self", "other-chat"), Some("200"));
        let blocked = dir.join("not-a-directory");
        std::fs::write(&blocked, "file").unwrap();
        assert!(
            cfg.set_last_read_message(&blocked, "other", "chat", "101")
                .is_err()
        );
        assert_eq!(cfg.last_read_message("other", "chat"), Some("100"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::*;

    #[test]
    fn theme_presets_preserve_personal_settings_and_roll_back_failed_saves() {
        use crate::theme::presets::Selection;
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig {
            theme: "light".into(),
            language: "ja".into(),
            font_family: "Inter".into(),
            font_scale: 1.25,
            animations: false,
            ..AppConfig::default()
        };
        config.custom_colors.dark.text = Some(crate::theme::Color::parse("#abcdef").unwrap());
        config.chat_backgrounds.dark = crate::theme::Background::Solid {
            color: crate::theme::Color::parse("#123456").unwrap(),
        };
        config.normalize();
        let mut expected = serde_json::to_value(&config).unwrap();
        expected.as_object_mut().unwrap().remove("theme");
        expected.as_object_mut().unwrap().remove("theme_set_id");
        for selection in Selection::ALL {
            config.set_theme_selection(dir.path(), selection).unwrap();
            let loaded = AppConfig::load(dir.path());
            assert_eq!(loaded.theme, selection.mode());
            assert_eq!(loaded.theme_set_id, selection.id());
            let mut actual = serde_json::to_value(&loaded).unwrap();
            actual.as_object_mut().unwrap().remove("theme");
            actual.as_object_mut().unwrap().remove("theme_set_id");
            assert_eq!(actual, expected);
        }
        let saved = serde_json::to_value(&config).unwrap();
        fs::create_dir(dir.path().join(".settings.json.tmp")).unwrap();
        assert!(
            config
                .set_theme_selection(dir.path(), Selection::Light)
                .is_err()
        );
        assert_eq!(serde_json::to_value(&config).unwrap(), saved);
        assert_eq!(
            serde_json::to_value(AppConfig::load(dir.path())).unwrap(),
            saved
        );
        assert!(
            config
                .set_custom_colors(dir.path(), crate::theme::CustomColors::default())
                .is_err()
        );
        assert_eq!(serde_json::to_value(&config).unwrap(), saved);
        fs::remove_dir(dir.path().join(".settings.json.tmp")).unwrap();
        config
            .set_custom_colors(dir.path(), config.custom_colors.clone())
            .unwrap();
        assert_eq!(config.theme_set_id, crate::theme::DEFAULT_THEME_ID);
        config.theme_set_id = "unavailable-personal-set".into();
        config
            .set_custom_colors(dir.path(), config.custom_colors.clone())
            .unwrap();
        assert_eq!(
            AppConfig::load(dir.path()).theme_set_id,
            "unavailable-personal-set"
        );
    }

    #[test]
    fn theme_foundation_preserves_legacy_appearance_and_unknown_sets() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            AppConfig::path(dir.path()),
            r#"{"theme":"dark","language":"ja","font_family":"Inter","font_scale":1.25,"animations":false}"#,
        )
        .unwrap();
        let mut config = AppConfig::load(dir.path());
        assert_eq!(config.theme_set_id, crate::theme::DEFAULT_THEME_ID);
        assert_eq!(config.theme, "dark");
        assert_eq!(config.font_family, "Inter");
        assert_eq!(config.font_scale, 1.25);
        assert!(!config.animations);
        config.theme_set_id = "personal-unavailable".into();
        config.save_atomic(dir.path()).unwrap();
        let restored = AppConfig::load(dir.path());
        assert_eq!(restored.theme_set_id, "personal-unavailable");
        assert_eq!(restored.theme, "dark");
        assert_eq!(restored.language, "ja");
        assert_eq!(restored.font_family, "Inter");
        assert_eq!(restored.font_scale, 1.25);
        assert!(!restored.animations);
        assert_eq!(crate::theme::resolve(&restored.theme_set_id).id, "default");
    }

    #[test]
    fn damaged_custom_colors_preserve_unrelated_settings_and_valid_fields() {
        for damaged in [
            serde_json::Value::Null,
            serde_json::json!(42),
            serde_json::json!("broken"),
            serde_json::json!([]),
            serde_json::json!({
                "light": {"accent": "#123456", "text": "url(unsafe)", "border": 42},
                "dark": {"accent": "#abcdef"},
            }),
            serde_json::json!({"light": false, "dark": {"accent": "#abcdef"}}),
        ] {
            let value = serde_json::json!({
                "theme": "dark", "language": "ja", "font_family": "Inter",
                "font_scale": 1.25, "animations": false, "custom_colors": damaged,
            });
            let config: AppConfig = serde_json::from_value(value).unwrap();
            assert_eq!(config.theme, "dark");
            assert_eq!(config.language, "ja");
            assert_eq!(config.font_family, "Inter");
            assert_eq!(config.font_scale, 1.25);
            assert!(!config.animations);
            if damaged.is_object() {
                assert_eq!(config.custom_colors.dark.accent.unwrap().css(), "#abcdef");
                assert!(config.custom_colors.light.text.is_none());
                assert!(config.custom_colors.light.border.is_none());
                if damaged["light"].is_object() {
                    assert_eq!(config.custom_colors.light.accent.unwrap().css(), "#123456");
                } else {
                    assert!(config.custom_colors.light.is_empty());
                }
            } else {
                assert_eq!(config.custom_colors, crate::theme::CustomColors::default());
            }
        }
    }

    #[test]
    fn icons_commit_only_icons_and_rollback_failed_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig {
            theme: "dark".into(),
            language: "ja".into(),
            font_scale: 1.25,
            animations: false,
            ..AppConfig::default()
        };
        config.custom_colors.light.accent = Some(crate::theme::Color::parse("#123456").unwrap());
        config.chat_backgrounds.light = crate::theme::Background::Solid {
            color: crate::theme::Color::parse("#abcdef").unwrap(),
        };
        let icons = serde_json::from_value(
            serde_json::json!({"send":{"asset":"icon-test.png","rendering":"symbolic"}}),
        )
        .unwrap();
        config.set_custom_icons(dir.path(), icons).unwrap();
        let loaded = AppConfig::load(dir.path());
        assert_eq!(loaded.custom_icons, config.custom_icons);
        assert_eq!(loaded.custom_colors, config.custom_colors);
        assert_eq!(loaded.chat_backgrounds, config.chat_backgrounds);
        assert_eq!(loaded.theme, "dark");
        assert_eq!(loaded.language, "ja");
        assert_eq!(loaded.font_scale, 1.25);
        assert!(!loaded.animations);
        std::fs::create_dir(dir.path().join(".settings.json.tmp")).unwrap();
        assert!(
            config
                .set_custom_icons(dir.path(), crate::theme::icons::Icons::default())
                .is_err()
        );
        assert_eq!(config.custom_icons, loaded.custom_icons);
        assert_eq!(
            AppConfig::load(dir.path()).custom_icons,
            loaded.custom_icons
        );
    }

    #[test]
    fn backgrounds_preserve_preferences_and_rollback_failed_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig {
            theme: "dark".into(),
            language: "ja".into(),
            font_scale: 1.25,
            animations: false,
            ..AppConfig::default()
        };
        let backgrounds = serde_json::from_value(serde_json::json!({
            "light": {"kind": "solid", "color": "#123456"},
            "dark": {"kind": "image", "asset": "wallpaper-test.png", "fit": "tile", "dim": 200, "blur": 300}
        })).unwrap();
        config
            .set_chat_backgrounds(dir.path(), backgrounds)
            .unwrap();
        let loaded = AppConfig::load(dir.path());
        assert_eq!(loaded.theme, "dark");
        assert_eq!(loaded.language, "ja");
        assert_eq!(loaded.font_scale, 1.25);
        assert!(!loaded.animations);
        assert!(matches!(
            loaded.chat_backgrounds.dark,
            crate::theme::Background::Image {
                dim: 100,
                blur: crate::theme::backgrounds::MAX_PANEL_BLUR,
                ..
            }
        ));
        fs::create_dir(dir.path().join(".settings.json.tmp")).unwrap();
        let before = config.chat_backgrounds.clone();
        assert!(
            config
                .set_chat_backgrounds(dir.path(), crate::theme::Backgrounds::default())
                .is_err()
        );
        assert_eq!(config.chat_backgrounds, before);
        assert_eq!(
            AppConfig::load(dir.path()).chat_backgrounds,
            loaded.chat_backgrounds
        );
        let recovered:AppConfig=serde_json::from_value(serde_json::json!({"language":"ja","font_scale":1.25,"chat_backgrounds":{"light":{"kind":"image","asset":"../escape"},"dark":{"kind":"solid","color":"#112233"}}})).unwrap();
        assert_eq!(recovered.language, "ja");
        assert_eq!(
            recovered.chat_backgrounds.light,
            crate::theme::Background::Default
        );
        assert!(matches!(
            recovered.chat_backgrounds.dark,
            crate::theme::Background::Solid { .. }
        ));
    }
    #[test]
    fn custom_colors_save_only_palettes_and_roll_back_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig {
            theme: "dark".into(),
            language: "ja".into(),
            font_family: "Inter".into(),
            font_scale: 1.25,
            animations: false,
            ..AppConfig::default()
        };
        let colors = serde_json::from_value(serde_json::json!({
            "light": {"text": "#123456"}, "dark": {"text": "#abcdef"}
        }))
        .unwrap();
        config.set_custom_colors(dir.path(), colors).unwrap();
        let loaded = AppConfig::load(dir.path());
        assert_eq!(loaded.custom_colors, config.custom_colors);
        assert_eq!(loaded.theme, "dark");
        assert_eq!(loaded.language, "ja");
        assert_eq!(loaded.font_family, "Inter");
        assert_eq!(loaded.font_scale, 1.25);
        assert!(!loaded.animations);
        // Block staging after a valid file exists; neither disk nor memory may change.
        fs::create_dir(dir.path().join(".settings.json.tmp")).unwrap();
        assert!(
            config
                .set_custom_colors(dir.path(), crate::theme::CustomColors::default())
                .is_err()
        );
        assert_eq!(config.custom_colors, loaded.custom_colors);
        assert_eq!(
            AppConfig::load(dir.path()).custom_colors,
            loaded.custom_colors
        );
        assert_eq!(config.theme, "dark");
        assert_eq!(config.font_family, "Inter");
        assert_eq!(config.font_scale, 1.25);
    }

    #[test]
    fn typography_saves_are_atomic_and_restore_failed_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config
            .set_font(dir.path(), FontSelection::Installed, "Noto Sans")
            .unwrap();
        config.set_text_scale(dir.path(), 1.4).unwrap();
        let restored = AppConfig::load(dir.path());
        assert_eq!(restored.font_selection(), FontSelection::Installed);
        assert_eq!(restored.font_scale, 1.4);
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        assert!(
            config
                .set_font(&blocked, FontSelection::System, "")
                .is_err()
        );
        assert_eq!(config.font_family, "Noto Sans");
        assert_eq!(config.font_selection(), FontSelection::Installed);
        assert!(config.set_text_scale(&blocked, 0.6).is_err());
        assert_eq!(config.font_scale, 1.4);
        assert_eq!(AppConfig::load(dir.path()).font_scale, 1.4);
    }

    #[test]
    fn explicit_default_fonts_survive_language_changes_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        for (language, family) in [
            ("vi", "Noto Sans"),
            ("th", "Noto Sans Thai"),
            ("ja", "Noto Sans CJK JP"),
        ] {
            let mut config = AppConfig::default();
            config.set_language(language);
            config.set_font_selection(FontSelection::Installed, family);
            config.set_language("en");
            config.normalize();
            config.save_atomic(dir.path()).unwrap();
            let restored = AppConfig::load(dir.path());
            assert_eq!(restored.font_selection(), FontSelection::Installed);
            assert_eq!(restored.effective_font_family(), family);
        }
        let mut config = AppConfig::default();
        config.set_font_selection(FontSelection::Automatic, "");
        config.set_language("ja");
        assert_eq!(config.effective_font_family(), "Noto Sans CJK JP");
        config.set_font_selection(FontSelection::System, "");
        config.set_language("th");
        assert_eq!(config.effective_font_family(), "");
    }

    #[test]
    fn malformed_font_selection_preserves_other_settings_and_infers_legacy_intent() {
        for selection in [
            serde_json::json!("future"),
            serde_json::json!(42),
            serde_json::json!({"invalid":true}),
        ] {
            let mut config: AppConfig = serde_json::from_value(serde_json::json!({"font_selection": selection, "font_family": "Inter", "theme": "dark", "language": "ja", "font_scale": 1.25})).unwrap();
            config.normalize();
            assert_eq!(config.font_selection(), FontSelection::Installed);
            assert_eq!(config.effective_font_family(), "Inter");
            assert_eq!(config.theme, "dark");
            assert_eq!(config.font_scale, 1.25);
        }
    }

    #[test]
    fn japanese_font_follows_language_and_preserves_custom_fonts() {
        let mut cfg = AppConfig::default();
        cfg.set_language("ja");
        assert_eq!(cfg.font_family, "Noto Sans CJK JP");
        cfg.set_language("th");
        assert_eq!(cfg.font_family, "Noto Sans Thai");
        for family in ["Sarasa Gothic J", ""] {
            cfg.font_selection = None;
            cfg.font_family = family.into();
            cfg.set_language("ja");
            cfg.normalize();
            assert_eq!(cfg.font_family, family);
        }
        let mut old = AppConfig {
            language: "ja".into(),
            font_family: legacy_font_family(),
            ..AppConfig::default()
        };
        old.normalize();
        assert_eq!(old.font_family, "Noto Sans CJK JP");
    }

    #[test]
    fn vietnamese_font_follows_language_and_migrates_legacy_settings() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.font_family, "Noto Sans");
        for (language, family) in [
            ("th", "Noto Sans Thai"),
            ("vi", "Noto Sans"),
            ("ja", "Noto Sans CJK JP"),
            ("en", "Noto Sans"),
        ] {
            cfg.set_language(language);
            assert_eq!(cfg.font_family, family);

            for saved_font in [None, Some("Noto Sans Thai"), Some("Inter"), Some("")] {
                let mut saved = serde_json::json!({ "language": language });
                if let Some(font) = saved_font {
                    saved["font_family"] = font.into();
                }
                let mut restored: AppConfig = serde_json::from_value(saved).unwrap();
                restored.normalize();
                let expected = match saved_font {
                    Some("Inter") => "Inter",
                    Some("") => "",
                    _ => family,
                };
                assert_eq!(restored.font_family, expected, "{language}: {saved_font:?}");
            }
        }
        for font in ["Inter", ""] {
            cfg.font_selection = None;
            cfg.font_family = font.into();
            cfg.set_language("vi");
            cfg.normalize();
            assert_eq!(cfg.font_family, font);
        }
    }

    #[test]
    fn avatar_refresh_defaults_and_normalizes_hours() {
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.avatar_refresh_hours, 24);
        cfg.avatar_refresh_hours = 0;
        cfg.normalize();
        assert_eq!(cfg.avatar_refresh_hours, 1);
        cfg.avatar_refresh_hours = 1000;
        cfg.normalize();
        assert_eq!(cfg.avatar_refresh_hours, 720);
    }

    #[test]
    fn normalize_rejects_invalid_values() {
        let mut cfg = AppConfig {
            theme: "purple".into(),
            language: "xx".into(),
            cache_retention: "century".into(),
            font_scale: f64::NAN,
            notification_sound_volume: 99.0,
            call_mic_volume: -2.0,
            sidebar_width: 9_999,
            notifications_muted_until: -1,
            ..AppConfig::default()
        };
        cfg.normalize();
        assert_eq!(cfg.theme, "system");
        assert_eq!(cfg.language, "vi");
        assert_eq!(cfg.cache_retention, "smart");
        assert_eq!(cfg.font_scale, 1.0);
        assert_eq!(cfg.notification_sound_volume, 2.0);
        assert_eq!(cfg.call_mic_volume, 0.0);
        assert_eq!(cfg.sidebar_width, 520);
        assert_eq!(cfg.notifications_muted_until, 0);
    }

    #[test]
    fn message_cache_limit_is_normalized_and_stepped() {
        let mut cfg = AppConfig {
            message_cache_limit: 7,
            ..AppConfig::default()
        };
        cfg.normalize();
        assert_eq!(cfg.message_cache_limit, 100);
        cfg.message_cache_limit = u32::MAX;
        cfg.normalize();
        assert_eq!(cfg.message_cache_limit, 1_000_000);
        cfg.message_cache_limit = 0;
        cfg.normalize();
        assert_eq!(cfg.message_cache_limit, 0);
        assert_eq!(next_message_cache_limit(2000), 5000);
        assert_eq!(next_message_cache_limit(5000), 10_000);
        assert_eq!(next_message_cache_limit(10_000), 0);
        assert_eq!(next_message_cache_limit(3000), 5000);
        assert_eq!(next_message_cache_limit(0), 0);
    }

    #[test]
    fn normalize_preserves_japanese() {
        let mut cfg = AppConfig {
            language: "ja".into(),
            ..AppConfig::default()
        };
        cfg.normalize();
        assert_eq!(cfg.language, "ja");
    }

    #[test]
    fn read_pause_migrates_and_respects_auto_read() {
        let mut cfg: AppConfig = serde_json::from_str(r#"{"auto_mark_read":true}"#).unwrap();
        assert!(!cfg.pause_read_receipts);
        assert!(cfg.can_mark_read());
        cfg.pause_read_receipts = true;
        assert!(!cfg.can_mark_read());
        cfg.pause_read_receipts = false;
        cfg.auto_mark_read = false;
        assert!(!cfg.can_mark_read());
    }

    #[test]
    fn read_pause_persists_and_rolls_back_on_save_failure() {
        let dir = std::env::temp_dir().join(format!("line-gtk-read-pause-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = AppConfig::default();
        cfg.save_atomic(&dir).unwrap();
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(cfg.set_read_receipts_paused(&dir, true).is_err());
        assert!(!cfg.pause_read_receipts);
        assert!(!AppConfig::load(&dir).pause_read_receipts);
        fs::remove_dir(dir.join(".settings.json.tmp")).unwrap();
        cfg.set_read_receipts_paused(&dir, true).unwrap();
        assert!(AppConfig::load(&dir).pause_read_receipts);
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(cfg.set_read_receipts_paused(&dir, false).is_err());
        assert!(cfg.pause_read_receipts);
        assert!(AppConfig::load(&dir).pause_read_receipts);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn message_reminders_persist_per_account_and_failed_saves_roll_back() {
        use crate::message_reminders::MessageReminder;
        let dir = std::env::temp_dir().join(format!("line-gtk-reminders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let reminder = |id: &str, due_at: i64| MessageReminder {
            chat_mid: "u-friend".into(),
            message_id: id.into(),
            created_time: 1_700_000_000_000,
            due_at,
        };
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(cfg.message_reminders("u-self").is_empty());
        cfg.set_message_reminder(&dir, "u-self", reminder("100", 2_000))
            .unwrap();
        cfg.set_message_reminder(&dir, "u-self", reminder("100", 3_000))
            .unwrap();
        assert!(
            cfg.set_message_reminder(&dir, "u-self", reminder("local-1", 3_000))
                .is_err()
        );
        assert!(
            cfg.set_message_reminder(&dir, "", reminder("100", 3_000))
                .is_err()
        );
        let mut loaded = AppConfig::load(&dir);
        assert_eq!(
            loaded.message_reminders("u-self"),
            &[reminder("100", 3_000)]
        );
        assert!(loaded.message_reminders("u-other").is_empty());
        // Only ids and times are written, never message text.
        let raw = fs::read_to_string(AppConfig::path(&dir)).unwrap();
        assert!(raw.contains("\"message_reminders\""));
        assert!(!raw.contains("\"text\""));

        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            loaded
                .set_message_reminder(&dir, "u-self", reminder("200", 4_000))
                .is_err()
        );
        assert_eq!(loaded.message_reminders("u-self").len(), 1);
        assert!(
            loaded
                .remove_message_reminder(&dir, "u-self", "u-friend", "100")
                .is_err()
        );
        assert_eq!(loaded.message_reminders("u-self").len(), 1);
        fs::remove_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            !loaded
                .remove_message_reminder(&dir, "u-self", "u-friend", "999")
                .unwrap()
        );
        assert!(
            loaded
                .remove_message_reminder(&dir, "u-self", "u-friend", "100")
                .unwrap()
        );
        assert!(
            !AppConfig::load(&dir)
                .message_reminders
                .contains_key("u-self")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pinned_chats_persist_per_account_and_failed_saves_roll_back() {
        let dir = std::env::temp_dir().join(format!("line-gtk-pins-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(!cfg.is_chat_pinned("u-self", "u-friend"));
        cfg.last_chat_mid = "u-open".into();
        cfg.set_chat_pinned(&dir, "u-self", "u-friend", true)
            .unwrap();
        let mut loaded = AppConfig::load(&dir);
        assert!(loaded.is_chat_pinned("u-self", "u-friend"));
        assert!(!loaded.is_chat_pinned("u-other", "u-friend"));
        assert_eq!(loaded.last_chat_mid, "u-open");
        assert!(loaded.can_mark_read());
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            loaded
                .set_chat_pinned(&dir, "u-self", "u-friend", false)
                .is_err()
        );
        assert!(loaded.is_chat_pinned("u-self", "u-friend"));
        assert!(
            loaded
                .set_chat_pinned(&dir, "u-self", "u-new", true)
                .is_err()
        );
        assert!(!loaded.is_chat_pinned("u-self", "u-new"));
        fs::remove_dir(dir.join(".settings.json.tmp")).unwrap();
        loaded
            .set_chat_pinned(&dir, "u-self", "u-friend", false)
            .unwrap();
        assert!(!AppConfig::load(&dir).pinned_chats.contains_key("u-self"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hidden_chats_persist_per_account_without_changing_read_policy() {
        let dir = std::env::temp_dir().join(format!("line-gtk-hidden-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(cfg.hidden_chats.is_empty());
        cfg.last_chat_mid = "c-group".into();
        cfg.set_chat_hidden(&dir, "u-first", "c-group", Some("検証グループ"))
            .unwrap();
        let mut loaded = AppConfig::load(&dir);
        assert!(loaded.is_chat_hidden("u-first", "c-group"));
        assert!(!loaded.is_chat_hidden("u-second", "c-group"));
        assert_eq!(loaded.hidden_chats["u-first"]["c-group"], "検証グループ");
        assert!(loaded.last_chat_mid.is_empty());
        assert!(loaded.can_mark_read());
        loaded
            .set_chat_hidden(&dir, "u-second", "c-group", Some("別アカウント"))
            .unwrap();
        loaded
            .set_chat_hidden(&dir, "u-first", "c-group", None)
            .unwrap();
        let loaded = AppConfig::load(&dir);
        assert!(!loaded.is_chat_hidden("u-first", "c-group"));
        assert!(loaded.is_chat_hidden("u-second", "c-group"));
        assert!(!loaded.hidden_chats.contains_key("u-first"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hidden_chat_save_failure_restores_visibility_and_last_chat() {
        let dir =
            std::env::temp_dir().join(format!("line-gtk-hidden-failure-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = AppConfig {
            last_chat_mid: "u-friend".into(),
            ..AppConfig::default()
        };
        cfg.save_atomic(&dir).unwrap();
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            cfg.set_chat_hidden(&dir, "u-self", "u-friend", Some("友だち"))
                .is_err()
        );
        assert!(!cfg.is_chat_hidden("u-self", "u-friend"));
        assert_eq!(cfg.last_chat_mid, "u-friend");
        fs::remove_dir(dir.join(".settings.json.tmp")).unwrap();
        cfg.set_chat_hidden(&dir, "u-self", "u-friend", Some("友だち"))
            .unwrap();
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            cfg.set_chat_hidden(&dir, "u-self", "u-friend", None)
                .is_err()
        );
        assert!(cfg.is_chat_hidden("u-self", "u-friend"));
        assert!(AppConfig::load(&dir).is_chat_hidden("u-self", "u-friend"));
        assert!(cfg.set_chat_hidden(&dir, "", "u-friend", None).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn per_chat_read_pause_is_persistent_and_account_scoped() {
        let dir = std::env::temp_dir().join(format!("line-gtk-chat-read-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(cfg.can_mark_chat_read("u-self", "u-friend"));
        cfg.set_chat_read_receipts_paused(&dir, "u-self", "u-friend", true)
            .unwrap();
        let mut cfg = AppConfig::load(&dir);
        assert!(!cfg.can_mark_chat_read("u-self", "u-friend"));
        assert!(cfg.can_mark_chat_read("u-self", "u-other"));
        assert!(cfg.can_mark_chat_read("u-another-account", "u-friend"));
        assert!(!cfg.can_mark_chat_read("", "u-friend"));
        cfg.pause_read_receipts = true;
        assert!(!cfg.can_mark_chat_read("u-self", "u-other"));
        cfg.set_chat_read_receipts_paused(&dir, "u-self", "u-friend", false)
            .unwrap();
        assert!(!cfg.can_mark_chat_read("u-self", "u-friend"));
        cfg.pause_read_receipts = false;
        cfg.auto_mark_read = false;
        assert!(!cfg.can_mark_chat_read("u-self", "u-friend"));
        assert!(cfg.read_receipts_paused_chats.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn per_chat_read_pause_rolls_back_both_changes_on_save_failure() {
        let dir =
            std::env::temp_dir().join(format!("line-gtk-chat-read-failure-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = AppConfig::default();
        cfg.save_atomic(&dir).unwrap();
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            cfg.set_chat_read_receipts_paused(&dir, "u-self", "u-friend", true)
                .is_err()
        );
        assert!(!cfg.chat_read_receipts_paused("u-self", "u-friend"));
        fs::remove_dir(dir.join(".settings.json.tmp")).unwrap();
        cfg.set_chat_read_receipts_paused(&dir, "u-self", "u-friend", true)
            .unwrap();
        fs::create_dir(dir.join(".settings.json.tmp")).unwrap();
        assert!(
            cfg.set_chat_read_receipts_paused(&dir, "u-self", "u-friend", false)
                .is_err()
        );
        assert!(cfg.chat_read_receipts_paused("u-self", "u-friend"));
        assert!(AppConfig::load(&dir).chat_read_receipts_paused("u-self", "u-friend"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_is_atomic_and_private() {
        let dir = std::env::temp_dir().join(format!(
            "line-gtk-config-test-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("unnamed")
        ));
        let _ = fs::remove_dir_all(&dir);
        let cfg = AppConfig {
            language: "ja".into(),
            ..AppConfig::default()
        };
        cfg.save_atomic(&dir).expect("save settings");
        assert_eq!(AppConfig::load(&dir).language, cfg.language);
        assert!(!dir.join(".settings.json.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(AppConfig::path(&dir))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        fs::remove_dir_all(dir).expect("remove test directory");
    }
}
