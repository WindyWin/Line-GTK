import type { Client } from "@evex/linejs";

export type UserProfile = {
  mid: string;
  name: string;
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
  now?: () => number;
};

const TTL_MS = 600_000;
const MAX_ENTRIES = 500;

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
    const profile: UserProfile = {
      mid,
      name: text(contact.displayNameOverridden) || text(contact.displayName) ||
        mid,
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

  return { get, forget, add };
}
