import { assertEquals } from "@std/assert";
import type { Client } from "@evex/linejs";
import { contactChatRow } from "../src/chat_rows.ts";
import {
  type ContactProfile,
  contactProfile,
  createContactRefresh,
  createSelfRefresh,
  friendName,
} from "../src/contacts.ts";
import { createListener, type ListenerRuntime } from "../src/listener.ts";

function fixture(getContact: () => Promise<Record<string, unknown>>) {
  const cached: ContactProfile = {
    name: "Old name",
    picturePath: "/old",
    kind: "dm",
    muted: false,
  };
  const contacts = new Map([["u-friend", cached]]);
  let row = {
    ...contactChatRow("u-friend", cached),
    contactOnly: false,
    lastActivity: 42,
    unread: 3,
    preview: "hello",
  };
  const client = { base: { talk: { getContact } } } as unknown as Client;
  let active: Client | null = client;
  let upserts = 0;
  const avatars: string[] = [];
  return {
    refresh: createContactRefresh({
      getClient: () => active,
      cached: (mid) => contacts.get(mid),
      remember: (mid, profile) => {
        contacts.set(mid, profile);
        return Promise.resolve();
      },
      upsertChat: (mid) => {
        upserts++;
        row = { ...row, ...contactChatRow(mid, contacts.get(mid)!, row) };
        return Promise.resolve();
      },
      replaceAvatar: (_mid, picturePath) => {
        avatars.push(picturePath);
        return Promise.resolve();
      },
    }),
    row: () => row,
    upserts: () => upserts,
    avatars,
    switchAccount: () => {
      active = {} as Client;
    },
  };
}

Deno.test("a friend's new name and picture replace the cached ones", async () => {
  const f = fixture(() =>
    Promise.resolve({ displayName: "New name", picturePath: "/new" })
  );
  await f.refresh("u-friend");
  assertEquals(f.row().name, "New name");
  assertEquals(f.row().picturePath, "/new");
  assertEquals(f.avatars, ["/new"]);
  assertEquals(f.row().lastActivity, 42);
  assertEquals(f.row().unread, 3);
  assertEquals(f.row().preview, "hello");
  assertEquals(f.row().contactOnly, false);
});

Deno.test("an alias set by this user wins over the friend's own name", async () => {
  const f = fixture(() =>
    Promise.resolve({
      displayName: "Their name",
      displayNameOverridden: "My alias",
    })
  );
  await f.refresh("u-friend");
  assertEquals(f.row().name, "My alias");
});

Deno.test("a failed or empty contact refresh keeps the old name", async () => {
  for (
    const getContact of [
      () => Promise.reject(new Error("offline")),
      () => Promise.resolve({ displayName: "" }),
    ]
  ) {
    const f = fixture(getContact);
    await f.refresh("u-friend");
    assertEquals(f.row().name, "Old name");
    assertEquals(f.upserts(), 0);
  }
});

Deno.test("a contact refresh that finishes after an account switch is dropped", async () => {
  const reply = Promise.withResolvers<Record<string, unknown>>();
  const f = fixture(() => reply.promise);
  const pending = f.refresh("u-friend");
  f.switchAccount();
  reply.resolve({ displayName: "New name" });
  await pending;
  assertEquals(f.row().name, "Old name");
  assertEquals(f.upserts(), 0);
});

Deno.test("a profile update operation refreshes the contact instead of reusing the cache", async () => {
  const handlers = new Map<string, (value: unknown) => void>();
  const client = {
    base: { profile: { mid: "u-self" } },
    on: (name: string, handler: (value: unknown) => void) =>
      handlers.set(name, handler),
    listen: () => {},
  } as unknown as Client;
  const calls: string[] = [];
  let listening = false;
  createListener(
    {
      getClient: () => client,
      isListening: () => listening,
      setListening: (next: boolean) => {
        listening = next;
      },
      emitEvent: () => {},
      handleReadReceipt: () => false,
      refreshContact: (mid: string) => {
        calls.push(`refresh ${mid}`);
      },
      upsertChatFromContact: (mid: string) => {
        calls.push(`upsert ${mid}`);
        return Promise.resolve();
      },
    } as unknown as ListenerRuntime,
  ).start();
  handlers.get("event")!({
    type: "NOTIFIED_UPDATE_PROFILE",
    param1: "u-friend",
  });
  handlers.get("event")!({ type: "NOTIFIED_ADD_CONTACT", param1: "u-new" });
  await Promise.resolve();
  assertEquals(calls, ["refresh u-friend", "upsert u-new"]);
});

Deno.test("reloading contacts keeps the alias this user set", () => {
  const contact = {
    displayName: "Their name",
    displayNameOverridden: "My alias",
    picturePath: "/p",
  };
  assertEquals(contactProfile("u-friend", contact).name, "My alias");
  assertEquals(contactProfile("u-friend", contact).picturePath, "/p");
  assertEquals(contactProfile("u-friend", {}).name, "u-friend");
  assertEquals(friendName({ mid: "u-friend", raw: { contact } }), "My alias");
});

Deno.test("alias and own profile edits from another device are picked up", () => {
  const handlers = new Map<string, (value: unknown) => void>();
  const client = {
    base: { profile: { mid: "u-self" } },
    on: (name: string, handler: (value: unknown) => void) =>
      handlers.set(name, handler),
    listen: () => {},
  } as unknown as Client;
  const calls: string[] = [];
  let listening = false;
  createListener(
    {
      getClient: () => client,
      isListening: () => listening,
      setListening: (next: boolean) => {
        listening = next;
      },
      emitEvent: () => {},
      handleReadReceipt: () => false,
      refreshMessageSender: (mid: string) => calls.push(`sender ${mid}`),
      refreshContact: (mid: string) => calls.push(`contact ${mid}`),
      refreshSelf: () => calls.push("self"),
      upsertChatFromContact: () => Promise.resolve(),
    } as unknown as ListenerRuntime,
  ).start();
  const send = (type: string | number, param1?: string) =>
    handlers.get("event")!({ type, param1 });
  send("UPDATE_CONTACT", "u-friend");
  send(49, "u-other");
  send("UPDATE_PROFILE", "1");
  send(1);
  assertEquals(calls, [
    "sender u-friend",
    "contact u-friend",
    "sender u-other",
    "contact u-other",
    "self",
    "self",
  ]);
});

function selfFixture(
  getMyProfile: () => Promise<Record<string, unknown>>,
) {
  const client = {
    base: { profile: { mid: "u-self", displayName: "Old me" } },
    getMyProfile,
  } as unknown as Client;
  let active: Client | null = client;
  const avatars: string[] = [];
  const events: Record<string, unknown>[] = [];
  return {
    refresh: createSelfRefresh({
      getClient: () => active,
      replaceAvatar: (mid, picturePath) => {
        avatars.push(`${mid} ${picturePath}`);
        return Promise.resolve();
      },
      describe: (profile) =>
        Promise.resolve({
          mid: profile.mid,
          displayName: profile.displayName,
        }),
      emit: (event, payload) => {
        events.push({ event, ...payload });
      },
    }),
    client,
    avatars,
    events,
    switchAccount: () => {
      active = {} as Client;
    },
  };
}

Deno.test("own profile changes reach the UI with the new picture", async () => {
  const f = selfFixture(() =>
    Promise.resolve({
      mid: "u-self",
      displayName: "New me",
      picturePath: "/new",
    })
  );
  await f.refresh();
  assertEquals(f.events, [{
    event: "self_profile",
    mid: "u-self",
    displayName: "New me",
  }]);
  assertEquals(f.avatars, ["u-self /new"]);
  assertEquals(f.client.base.profile?.displayName, "New me");
});

Deno.test("an own profile refresh is dropped when it fails or the account changes", async () => {
  const failed = selfFixture(() => Promise.reject(new Error("offline")));
  await failed.refresh();
  assertEquals(failed.events, []);

  const reply = Promise.withResolvers<Record<string, unknown>>();
  const switched = selfFixture(() => reply.promise);
  const pending = switched.refresh();
  switched.switchAccount();
  reply.resolve({ mid: "u-self", displayName: "New me" });
  await pending;
  assertEquals(switched.events, []);
});
