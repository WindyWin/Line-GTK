import type { Client } from "@evex/linejs";

export function friendName(user: { mid: string; raw: unknown }): string {
  const raw = user.raw as { contact?: unknown };
  return contactName(raw.contact) ?? user.mid;
}

export function contactKind(
  contact: unknown,
  previousKind?: string,
): "bot" | "dm" {
  const raw = contact && typeof contact === "object"
    ? contact as Record<string, unknown>
    : {};
  // 追加方法の列挙値だけでなく、公式アカウントの能力フラグも確認する。
  const type = String(raw.type ?? "").toUpperCase();
  const attributes = Number(raw.attributes ?? 0);
  return previousKind === "bot" || type === "8" || type.includes("BOT") ||
      raw.capableBuddy === true ||
      (Number.isSafeInteger(attributes) && attributes >= 0 &&
        (attributes & 32) !== 0)
    ? "bot"
    : "dm";
}

export function profileUrl(picturePath?: string | null): string | null {
  if (!picturePath) return null;
  if (picturePath.startsWith("http")) return picturePath;
  return `https://profile.line-scdn.net${
    picturePath.startsWith("/") ? "" : "/"
  }${picturePath}`;
}

export function picturePathOf(
  profile: Record<string, unknown> | null | undefined,
): string | null {
  if (!profile) return null;
  const candidates: unknown[] = [
    profile.picturePath,
    profile.pictureStatus,
    (profile as { picture?: { path?: string } }).picture?.path,
    (profile as { raw?: { contact?: { picturePath?: string } } }).raw?.contact
      ?.picturePath,
  ];
  for (const raw of candidates) {
    if (typeof raw === "string" && raw.trim()) return raw.trim();
  }
  return null;
}

export type ContactProfile = {
  name: string;
  picturePath: string | null;
  kind: string;
  muted: boolean;
};

type RefreshRuntime = {
  getClient: () => Client | null;
  cached: (mid: string) => ContactProfile | undefined;
  remember: (mid: string, profile: ContactProfile) => Promise<void>;
  upsertChat: (mid: string) => Promise<void>;
  replaceAvatar: (mid: string, picturePath: string) => Promise<void>;
};

/** The alias this user gave a contact wins over the contact's own name. */
export function contactName(contact: unknown): string | null {
  const raw = contact && typeof contact === "object"
    ? contact as Record<string, unknown>
    : {};
  for (const name of [raw.displayNameOverridden, raw.displayName]) {
    if (typeof name === "string" && name.trim()) return name.trim();
  }
  return null;
}

/** The cached form of a contact as LINE returns it. */
export function contactProfile(
  mid: string,
  contact: unknown,
  previousKind?: string,
): ContactProfile {
  const raw = contact && typeof contact === "object"
    ? contact as Record<string, unknown>
    : {};
  return {
    name: contactName(contact) ?? mid,
    picturePath: typeof raw.picturePath === "string" ? raw.picturePath : null,
    kind: contactKind(contact, previousKind),
    muted: !!raw.notificationDisabled,
  };
}

type SelfRuntime = {
  getClient: () => Client | null;
  replaceAvatar: (mid: string, picturePath: string) => Promise<void>;
  /** Saves the profile for the next start and returns what the UI shows. */
  describe: (
    profile: Awaited<ReturnType<Client["getMyProfile"]>>,
  ) => Promise<Record<string, unknown>>;
  emit: (event: string, payload: Record<string, unknown>) => void;
};

/** Re-reads this account's profile after it was edited on another device. */
export function createSelfRefresh(runtime: SelfRuntime) {
  return async (): Promise<void> => {
    const client = runtime.getClient();
    if (!client) return;
    try {
      const profile = await client.getMyProfile();
      if (runtime.getClient() !== client) return;
      if (client.base.profile) Object.assign(client.base.profile, profile);
      const picturePath = picturePathOf(
        profile as unknown as Record<string, unknown>,
      );
      if (picturePath) await runtime.replaceAvatar(profile.mid, picturePath);
      if (runtime.getClient() !== client) return;
      const payload = await runtime.describe(profile);
      if (runtime.getClient() === client) {
        runtime.emit("self_profile", payload);
      }
    } catch {
      console.error("[profile] 変更されたプロフィールを取得できませんでした。");
    }
  };
}

/** Re-reads a changed contact, bypassing the cached name and picture. */
export function createContactRefresh(runtime: RefreshRuntime) {
  return async (mid: string): Promise<void> => {
    const client = runtime.getClient();
    if (!client || !mid.startsWith("u")) return;
    try {
      const contact = await client.base.talk.getContact({ mid });
      const name = contactName(contact);
      if (runtime.getClient() !== client || !name) return;
      const previous = runtime.cached(mid);
      const picturePath = contact.picturePath || previous?.picturePath || null;
      await runtime.remember(mid, {
        name,
        picturePath,
        kind: contactKind(contact, previous?.kind),
        muted: !!(contact as { notificationDisabled?: boolean })
          .notificationDisabled,
      });
      await runtime.upsertChat(mid);
      if (picturePath && runtime.getClient() === client) {
        await runtime.replaceAvatar(mid, picturePath);
      }
    } catch {
      console.error("[contacts] 変更された連絡先を取得できませんでした。");
    }
  };
}
