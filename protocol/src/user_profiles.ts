import type { Client } from "@evex/linejs";

export type UserProfile = {
  mid: string;
  /** The name shown here: this user's nickname for them, or else their own. */
  name: string;
  /** The name they gave themselves on LINE. */
  lineName: string;
  /** The nickname this user gave them, or "" when there is none. */
  nickname: string;
  statusMessage: string;
  picturePath: string | null;
  avatarPath: string | null;
  kind: string;
  isSelf: boolean;
  /** Unknown for official accounts and when LINE leaves it out. */
  isFriend: boolean | null;
};

type Runtime = {
  getClient: () => Client | null;
  selfMid: () => string;
  avatarPathFor: (
    mid: string,
    picturePath?: string | null,
    picturePathIsCurrent?: boolean,
  ) => Promise<string | null>;
  kindOf: (contact: unknown) => string;
  emit: (event: string, payload: Record<string, unknown>) => void;
  /** Called once a new friend is on LINE, to give them a chat. */
  added?: (mid: string) => Promise<void>;
  /** Called once a nickname changed, to show it everywhere. */
  renamed?: (mid: string) => Promise<void>;
  now?: () => number;
};

const TTL_MS = 600_000;
const MAX_ENTRIES = 500;
/** LINE's own apps stop a nickname at 20 characters. */
export const MAX_NICKNAME_CHARS = 20;

export function isProfileMid(value: unknown): value is string {
  return typeof value === "string" && /^u[a-zA-Z0-9_-]{1,128}$/.test(value);
}

function text(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

/** The two "blocked" and "recommended" states carry the friendship too. */
export function isFriend(contact: unknown): boolean | null {
  const status = (contact as { status?: unknown } | null)?.status;
  if (status === undefined || status === null) return null;
  return ["FRIEND", "FRIEND_BLOCKED", "1", "2"].includes(String(status));
}

export function createUserProfiles(runtime: Runtime) {
  const now = runtime.now ?? Date.now;
  let owner: Client | null = null;
  let ownerMid = "";
  const cache = new Map<string, { profile: UserProfile; until: number }>();
  const inflight = new Map<string, Promise<UserProfile>>();

  function sync() {
    const client = runtime.getClient();
    const mid = runtime.selfMid();
    if (client !== owner || mid !== ownerMid) {
      owner = client;
      ownerMid = mid;
      cache.clear();
      inflight.clear();
    }
    if (!client || !mid) throw new Error("user_profile_not_logged_in");
    return { client, self: mid };
  }

  async function load(
    client: Client,
    self: string,
    mid: string,
  ): Promise<UserProfile> {
    const contact = await client.base.talk.getContact({ mid });
    const picturePath = contact.picturePath || null;
    const kind = runtime.kindOf(contact);
    const lineName = text(contact.displayName);
    const nickname = text(contact.displayNameOverridden);
    const profile: UserProfile = {
      mid,
      name: nickname || lineName || mid,
      lineName,
      nickname,
      statusMessage: text(contact.statusMessage),
      picturePath,
      avatarPath: null,
      kind,
      isSelf: mid === self,
      isFriend: kind === "bot" ? null : isFriend(contact),
    };
    try {
      profile.avatarPath = await runtime.avatarPathFor(mid, picturePath, true);
    } catch {
      profile.avatarPath = null;
    }
    if (
      profile.avatarPath && runtime.getClient() === client &&
      runtime.selfMid() === self
    ) {
      runtime.emit("avatar_ready", { mid, avatarPath: profile.avatarPath });
    }
    return profile;
  }

  async function get(mid: unknown, force = false): Promise<UserProfile> {
    if (!isProfileMid(mid)) throw new Error("user_profile_invalid_user");
    const { client, self } = sync();
    if (!force) {
      const hit = cache.get(mid);
      if (hit && hit.until > now()) return hit.profile;
      const pending = inflight.get(mid);
      if (pending) return await pending;
    }
    const task = load(client, self, mid).then((profile) => {
      if (owner === client && ownerMid === self) {
        cache.delete(mid);
        cache.set(mid, { profile, until: now() + TTL_MS });
        while (cache.size > MAX_ENTRIES) {
          cache.delete(cache.keys().next().value!);
        }
      }
      return profile;
    }).finally(() => {
      if (inflight.get(mid) === task) inflight.delete(mid);
    });
    inflight.set(mid, task);
    return await task;
  }

  /** Drop a cached profile after it was changed here. */
  function forget(mid: string) {
    cache.delete(mid);
    inflight.delete(mid);
  }

  /** Add someone as a friend; `chatMid` is the group they were found in. */
  async function add(mid: unknown, chatMid?: unknown): Promise<UserProfile> {
    if (!isProfileMid(mid)) throw new Error("user_profile_invalid_user");
    const { client, self } = sync();
    if (mid === self) throw new Error("user_profile_invalid_user");
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== self) {
        throw new Error("user_profile_not_logged_in");
      }
    };
    const group = typeof chatMid === "string" &&
        /^[cr][a-zA-Z0-9_-]{1,128}$/.test(chatMid)
      ? chatMid
      : undefined;
    let failed = false;
    try {
      await client.base.relation.addFriendByMid({
        mid,
        trackingMetaHint: group,
      });
    } catch (error) {
      console.error("[add friend]", error);
      failed = true;
    }
    check();
    // LINE also refuses someone who was added on another device meanwhile.
    const profile = await get(mid, true).catch(() => null);
    check();
    if (failed && !profile?.isFriend) throw new Error("friend_add_failed");
    await runtime.added?.(mid);
    check();
    if (!profile) throw new Error("user_profile_failed");
    // LINE can take a moment to report the new state.
    profile.isFriend = true;
    return profile;
  }

  /**
   * Give someone a nickname that only this user sees, as LINE's own apps
   * do; an empty name goes back to the one they chose. Ported from
   * yu88569/Line-GTK@85c7a8a and @614e4ca, through linejs's
   * `CONTACT_SETTING_DISPLAY_NAME_OVERRIDE`.
   */
  async function rename(mid: unknown, name: unknown): Promise<UserProfile> {
    if (!isProfileMid(mid)) throw new Error("user_profile_invalid_user");
    if (typeof name !== "string") throw new Error("nickname_invalid");
    const nickname = name.trim().replace(/\s+/g, " ");
    if ([...nickname].length > MAX_NICKNAME_CHARS) {
      throw new Error("nickname_too_long");
    }
    const { client, self } = sync();
    if (mid === self) throw new Error("user_profile_invalid_user");
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== self) {
        throw new Error("user_profile_not_logged_in");
      }
    };
    try {
      await client.base.talk.updateContactSetting({
        reqSeq: await client.base.getReqseq(),
        mid,
        flag: "CONTACT_SETTING_DISPLAY_NAME_OVERRIDE",
        value: nickname,
      });
    } catch (error) {
      console.error("[rename contact]", error);
      throw new Error("nickname_failed");
    }
    check();
    forget(mid);
    await runtime.renamed?.(mid);
    check();
    const profile = await get(mid, true);
    // LINE can take a moment to report the new name.
    profile.nickname = nickname;
    profile.name = nickname || profile.lineName || mid;
    return profile;
  }

  return { get, forget, add, rename };
}
