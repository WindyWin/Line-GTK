import type { Client } from "@evex/linejs";

type GroupApi = Pick<Client["base"]["talk"], "getChats" | "getAllChatMids">;
type GroupMuteApi = Pick<Client["base"]["talk"], "updateChat">;

export async function setGroupMuted(
  talk: GroupMuteApi,
  mid: string,
  muted: boolean,
  reqSeq: number,
): Promise<void> {
  await talk.updateChat({
    request: {
      reqSeq,
      chat: { chatMid: mid, notificationDisabled: muted },
      updatedAttribute: "NOTIFICATION_SETTING",
    },
  });
}
export type GroupProfile = {
  mid: string;
  name: string;
  picturePath: string | null;
  kind: "group";
  muted: boolean;
};

export function groupProfile(raw: {
  chatMid?: string;
  chatName?: string;
  picturePath?: string;
  notificationDisabled?: boolean;
}): GroupProfile | null {
  const mid = raw.chatMid ?? "";
  if (!mid.startsWith("c")) return null;
  return {
    mid,
    name: raw.chatName?.trim() ? raw.chatName : mid,
    picturePath: raw.picturePath || null,
    kind: "group",
    muted: !!raw.notificationDisabled,
  };
}

export async function fetchGroupProfiles(
  talk: GroupApi,
  recentMids: string[],
  onFailure: () => void,
  onMembers?: (mids: string[]) => void,
): Promise<GroupProfile[]> {
  const mids = new Set(recentMids.filter((mid) => mid.startsWith("c")));
  try {
    const joined = await talk.getAllChatMids({
      request: { withMemberChats: true },
      syncReason: "INTERNAL",
    });
    onMembers?.(joined.memberChatMids ?? []);
    for (const mid of joined.memberChatMids ?? []) {
      if (mid.startsWith("c")) mids.add(mid);
    }
  } catch {
    // 全件の一覧が取れなくても、最近のトークの名前を解決する。
    onFailure();
  }

  const profiles: GroupProfile[] = [];
  const readBatch = async (chatMids: string[]) => {
    const result = await talk.getChats({
      chatMids,
      withMembers: false,
      withInvitees: false,
    });
    for (const raw of result.chats ?? []) {
      const profile = groupProfile(raw);
      if (profile) profiles.push(profile);
    }
  };
  const ids = [...mids];
  // 大量のIDを一度に渡すと全件失敗するため、小分けにして取得する。
  for (let index = 0; index < ids.length; index += 5) {
    const batch = ids.slice(index, index + 5);
    try {
      await readBatch(batch);
    } catch {
      onFailure();
      // 退会済みなどの1件が、同じバッチの正常なグループを巻き込まないようにする。
      for (const mid of batch) {
        try {
          await readBatch([mid]);
        } catch { /* 次のグループへ進む */ }
      }
    }
  }
  return profiles;
}

export type GroupChange =
  | "renamed"
  | "picture_changed"
  | "notification_changed"
  | "joined";

type RefreshRuntime = {
  getClient: () => Client | null;
  remember: (profile: GroupProfile) => Promise<void>;
  upsertChat: (mid: string) => Promise<void>;
  replaceAvatar: (mid: string, picturePath: string) => Promise<void>;
};

/** Re-reads a changed group, bypassing the cached name and picture. */
export function createGroupRefresh(runtime: RefreshRuntime) {
  const cancelled = new Map<string, number>();
  async function refresh(mid: string, change: GroupChange): Promise<void> {
    const departures = cancelled.get(mid);
    const client = runtime.getClient();
    if (!client) return;
    try {
      const profile = groupProfile(
        await client.base.talk.getChat({
          chatMid: mid,
          withMembers: false,
          withInvitees: false,
        }),
      );
      if (
        runtime.getClient() !== client || cancelled.get(mid) !== departures ||
        !profile
      ) return;
      // A name equal to the MID is the placeholder for a missing name.
      if (profile.name !== mid) {
        await runtime.remember(profile);
        await runtime.upsertChat(mid);
      }
      if (
        change === "picture_changed" && profile.picturePath &&
        runtime.getClient() === client
      ) {
        await runtime.replaceAvatar(mid, profile.picturePath);
      }
    } catch {
      console.error("[groups] 変更されたグループ情報を取得できませんでした。");
    }
  }
  return Object.assign(refresh, {
    /** The user left, so a refresh still in flight must not restore the chat. */
    cancel(mid: string) {
      cancelled.set(mid, (cancelled.get(mid) ?? 0) + 1);
    },
  });
}
