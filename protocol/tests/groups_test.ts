import { assert, assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import { contactChatRow } from "../src/chat_rows.ts";
import {
  createGroupRefresh,
  fetchGroupProfiles,
  type GroupProfile,
  groupProfile,
  setGroupMuted,
} from "../src/groups.ts";
import { conversationMid } from "../src/messages.ts";

Deno.test("115グループを上限以下のバッチで取得し、名前と画像を保持する", async () => {
  const mids = Array.from({ length: 115 }, (_, i) => `c-group-${i}`);
  const batches: string[][] = [];
  const groups = await fetchGroupProfiles(
    {
      getAllChatMids: () =>
        Promise.resolve({ memberChatMids: mids, invitedChatMids: [] }),
      getChats: ({ chatMids, withMembers, withInvitees }) => {
        assert(chatMids.length <= 5);
        assertEquals(withMembers, false);
        assertEquals(withInvitees, false);
        batches.push(chatMids);
        return Promise.resolve(
          {
            chats: chatMids.map((mid) => ({
              chatMid: mid,
              chatName: `グループ${mid.slice(8)}`,
              picturePath: "/画像",
              notificationDisabled: true,
            })),
          } as never,
        );
      },
    },
    [mids[0], "u-friend"],
    () => {
      throw new Error("正常な取得が失敗しました");
    },
  );
  assertEquals(groups.length, 115);
  assertEquals(batches.length, 23);
  assertEquals(groups[0], {
    mid: mids[0],
    name: "グループ0",
    picturePath: "/画像",
    kind: "group",
    muted: true,
  });
});

Deno.test("一覧の取得失敗や退会済みグループが、正常なグループ名を巻き込まない", async () => {
  let failures = 0;
  const groups = await fetchGroupProfiles(
    {
      getAllChatMids: () => Promise.reject(new Error("一覧取得不可")),
      getChats: ({ chatMids }) => {
        if (chatMids.includes("c-removed")) {
          return Promise.reject(
            new Error("退会済み"),
          );
        }
        return Promise.resolve(
          {
            chats: chatMids.map((mid) => ({
              chatMid: mid,
              chatName: "取得できた名前",
            })),
          } as never,
        );
      },
    },
    ["c-good", "c-removed"],
    () => {
      failures++;
    },
  );
  assertEquals(groups.map((group) => group.name), ["取得できた名前"]);
  assertEquals(failures, 2);
  assertEquals(groupProfile({ chatMid: "u-friend", chatName: "個人" }), null);
});

Deno.test("グループの受信・送信を同じトークに振り分け、個人のDMと分ける", () => {
  assertEquals(
    conversationMid({ mine: false, from: "u-friend", to: "c-group" }),
    "c-group",
  );
  assertEquals(
    conversationMid({ mine: true, from: "u-self", to: "c-group" }),
    "c-group",
  );
  assertEquals(
    conversationMid({ mine: false, from: "u-friend", to: "u-self" }),
    "u-friend",
  );
  assertEquals(
    conversationMid({ mine: true, from: "u-self", to: "u-friend" }),
    "u-friend",
  );
});

Deno.test("group notification toggle sends the chat setting and propagates failure", async () => {
  const requests: unknown[] = [];
  const talk = {
    updateChat: (request: unknown) => {
      requests.push(request);
      return Promise.resolve({} as never);
    },
  };
  await setGroupMuted(talk, "c-group", true, 17);
  await setGroupMuted(talk, "c-group", false, 18);
  assertEquals(requests, [
    {
      request: {
        reqSeq: 17,
        chat: { chatMid: "c-group", notificationDisabled: true },
        updatedAttribute: "NOTIFICATION_SETTING",
      },
    },
    {
      request: {
        reqSeq: 18,
        chat: { chatMid: "c-group", notificationDisabled: false },
        updatedAttribute: "NOTIFICATION_SETTING",
      },
    },
  ]);
  await assertRejects(
    () =>
      setGroupMuted(
        { updateChat: () => Promise.reject(new Error("server rejected")) },
        "c-group",
        true,
        19,
      ),
    Error,
    "server rejected",
  );
});

function renameFixture(
  chatName: () => Promise<string>,
  picturePath?: string,
) {
  const cached: GroupProfile = {
    mid: "c-group",
    name: "Old name",
    picturePath: null,
    kind: "group",
    muted: false,
  };
  const contacts = new Map([[cached.mid, cached]]);
  let row = {
    ...contactChatRow(cached.mid, cached),
    lastActivity: 42,
    unread: 3,
    preview: "hello",
  };
  const client = {
    base: {
      talk: {
        getChat: async ({ chatMid }: { chatMid: string }) => ({
          chatMid,
          chatName: await chatName(),
          picturePath,
        }),
      },
    },
  } as unknown as Client;
  let active: Client | null = client;
  let upserts = 0;
  const avatars: string[] = [];
  return {
    refresh: createGroupRefresh({
      getClient: () => active,
      replaceAvatar: (_mid, picturePath) => {
        avatars.push(picturePath);
        return Promise.resolve();
      },
      remember: (profile) => {
        contacts.set(profile.mid, profile);
        return Promise.resolve();
      },
      // Same as the sidecar: the row is rebuilt from the cached contact.
      upsertChat: (mid) => {
        upserts++;
        row = { ...row, ...contactChatRow(mid, contacts.get(mid)!, row) };
        return Promise.resolve();
      },
    }),
    cachedName: () => contacts.get("c-group")!.name,
    row: () => row,
    upserts: () => upserts,
    avatars,
    switchAccount: () => {
      active = {} as Client;
    },
  };
}

Deno.test("a renamed group replaces the stale cached name and keeps chat activity", async () => {
  const f = renameFixture(() => Promise.resolve("New name"));
  await f.refresh("c-group", "renamed");
  assertEquals(f.cachedName(), "New name");
  assertEquals(f.row().name, "New name");
  assertEquals(f.row().lastActivity, 42);
  assertEquals(f.row().unread, 3);
  assertEquals(f.row().preview, "hello");
});

Deno.test("a failed or nameless group refresh keeps the old name", async () => {
  for (
    const chatName of [
      () => Promise.reject(new Error("offline")),
      () => Promise.resolve(""),
    ]
  ) {
    const f = renameFixture(chatName);
    await f.refresh("c-group", "renamed");
    assertEquals(f.cachedName(), "Old name");
    assertEquals(f.upserts(), 0);
  }
});

Deno.test("a group refresh that finishes after an account switch is dropped", async () => {
  const name = Promise.withResolvers<string>();
  const f = renameFixture(() => name.promise);
  const pending = f.refresh("c-group", "renamed");
  f.switchAccount();
  name.resolve("New name");
  await pending;
  assertEquals(f.cachedName(), "Old name");
  assertEquals(f.upserts(), 0);
});

Deno.test("a changed group picture is downloaded again", async () => {
  const f = renameFixture(() => Promise.resolve("Old name"), "/new-picture");
  await f.refresh("c-group", "picture_changed");
  assertEquals(f.row().picturePath, "/new-picture");
  assertEquals(f.avatars, ["/new-picture"]);
});

Deno.test("a rename does not download the group picture again", async () => {
  const f = renameFixture(() => Promise.resolve("New name"), "/picture");
  await f.refresh("c-group", "renamed");
  assertEquals(f.avatars, []);
});

Deno.test("a group refresh still in flight when the user leaves is dropped", async () => {
  const name = Promise.withResolvers<string>();
  const f = renameFixture(() => name.promise);
  const pending = f.refresh("c-group", "renamed");
  f.refresh.cancel("c-group");
  name.resolve("New name");
  await pending;
  assertEquals(f.upserts(), 0);
});
