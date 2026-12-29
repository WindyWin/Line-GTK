import { assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import { createUserProfiles, isFriend } from "../src/user_profiles.ts";

function fixture() {
  const calls: string[] = [];
  const events: Record<string, unknown>[] = [];
  let fail = false;
  let release: (() => void) | null = null;
  let hold = false;
  let refuse = false;
  const requests: unknown[] = [];
  const added: string[] = [];
  const settings: unknown[] = [];
  const renamed: string[] = [];
  let refuseRename = false;
  const contact: Record<string, unknown> = {
    displayName: "表示名",
    displayNameOverridden: "",
    statusMessage: " こんにちは ",
    picturePath: "/pic",
  };
  const client = {
    base: {
      getReqseq: () => Promise.resolve(7),
      relation: {
        addFriendByMid: (options: unknown) => {
          requests.push(options);
          return refuse
            ? Promise.reject(new Error("ABUSE_BLOCK"))
            : Promise.resolve();
        },
      },
      talk: {
        updateContactSetting: (options: Record<string, unknown>) => {
          settings.push(options);
          if (refuseRename) return Promise.reject(new Error("INVALID"));
          contact.displayNameOverridden = options.value;
          return Promise.resolve();
        },
        getContact: async ({ mid }: { mid: string }) => {
          calls.push(mid);
          if (hold) await new Promise<void>((r) => (release = r));
          if (fail) throw new Error("boom");
          return { mid, ...contact };
        },
      },
    },
  } as unknown as Client;
  let current: Client | null = client;
  let account = "u-self";
  let time = 0;
  const service = createUserProfiles({
    getClient: () => current,
    selfMid: () => account,
    avatarPathFor: (mid) => Promise.resolve(`/avatar/${mid}.jpg`),
    kindOf: () => "dm",
    emit: (_event, payload) => events.push(payload),
    added: (mid) => {
      added.push(mid);
      return Promise.resolve();
    },
    renamed: (mid) => {
      renamed.push(mid);
      return Promise.resolve();
    },
    now: () => time,
  });
  return {
    service,
    calls,
    events,
    contact,
    requests,
    added,
    settings,
    renamed,
    setRefuseRename: (v: boolean) => (refuseRename = v),
    setRefuse: (v: boolean) => (refuse = v),
    setFail: (v: boolean) => (fail = v),
    setHold: (v: boolean) => (hold = v),
    release: () => release?.(),
    setAccount: (v: string) => (account = v),
    setClient: (v: Client | null) => (current = v),
    advance: (ms: number) => (time += ms),
  };
}

Deno.test("user profile rejects invalid mids", async () => {
  const f = fixture();
  for (const mid of ["", "c123", "u bad", "u/x", 5, null]) {
    await assertRejects(() => f.service.get(mid), Error, "invalid_user");
  }
  assertEquals(f.calls, []);
});

Deno.test("user profile prefers override and emits avatar", async () => {
  const f = fixture();
  assertEquals((await f.service.get("u-a")).name, "表示名");
  f.contact.displayNameOverridden = "あだ名";
  const profile = await f.service.get("u-b");
  assertEquals(profile.name, "あだ名");
  assertEquals(profile.statusMessage, "こんにちは");
  assertEquals(profile.avatarPath, "/avatar/u-b.jpg");
  assertEquals(f.events.at(-1), {
    mid: "u-b",
    avatarPath: "/avatar/u-b.jpg",
  });
  assertEquals((await f.service.get("u-self")).isSelf, true);
});

Deno.test("user profile caches, dedupes and honors force and ttl", async () => {
  const f = fixture();
  f.setHold(true);
  const a = f.service.get("u-a");
  const b = f.service.get("u-a");
  f.release();
  await Promise.all([a, b]);
  assertEquals(f.calls.length, 1);
  f.setHold(false);
  await f.service.get("u-a");
  assertEquals(f.calls.length, 1);
  await f.service.get("u-a", true);
  assertEquals(f.calls.length, 2);
  f.advance(600_001);
  await f.service.get("u-a");
  assertEquals(f.calls.length, 3);
});

Deno.test("user profile failure does not poison the cache", async () => {
  const f = fixture();
  f.setFail(true);
  await assertRejects(() => f.service.get("u-a"), Error, "boom");
  f.setFail(false);
  assertEquals((await f.service.get("u-a")).name, "表示名");
  assertEquals(f.calls.length, 2);
});

Deno.test("user profile cache is isolated per account", async () => {
  const f = fixture();
  await f.service.get("u-a");
  f.setAccount("u-other");
  await f.service.get("u-a");
  assertEquals(f.calls.length, 2);
  f.setClient(null);
  await assertRejects(() => f.service.get("u-a"), Error, "not_logged_in");
});

Deno.test("friendship is read from names and numbers", () => {
  assertEquals(isFriend({ status: "FRIEND" }), true);
  assertEquals(isFriend({ status: 2 }), true);
  assertEquals(isFriend({ status: "RECOMMEND" }), false);
  assertEquals(isFriend({ status: 0 }), false);
  assertEquals(isFriend({}), null);
});

Deno.test("adding a friend sends one request and gives them a chat", async () => {
  const f = fixture();
  f.contact.status = "UNSPECIFIED";
  assertEquals((await f.service.get("u-a")).isFriend, false);
  // LINE may still report the old state right after the request.
  assertEquals((await f.service.add("u-a", "c-group")).isFriend, true);
  assertEquals(f.requests, [{ mid: "u-a", trackingMetaHint: "c-group" }]);
  assertEquals(f.added, ["u-a"]);
  assertEquals((await f.service.get("u-a")).isFriend, true);

  for (const mid of ["u-self", "c-group", null]) {
    await assertRejects(() => f.service.add(mid), Error, "invalid_user");
  }
  assertEquals(f.requests.length, 1);
});

Deno.test("a refused friend request is reported, unless already friends", async () => {
  const f = fixture();
  f.setRefuse(true);
  f.contact.status = "UNSPECIFIED";
  await assertRejects(() => f.service.add("u-a"), Error, "friend_add_failed");
  assertEquals(f.added, []);
  assertEquals((await f.service.get("u-a")).isFriend, false);
  f.contact.status = "FRIEND";
  assertEquals((await f.service.add("u-a")).isFriend, true);
  assertEquals(f.added, ["u-a"]);
});

Deno.test("a profile tells the LINE name from this user's nickname", async () => {
  const f = fixture();
  const plain = await f.service.get("u-a");
  assertEquals(plain.name, "表示名");
  assertEquals(plain.lineName, "表示名");
  assertEquals(plain.nickname, "");
  f.contact.displayNameOverridden = " あだ名 ";
  const named = await f.service.get("u-a", true);
  assertEquals(named.name, "あだ名");
  assertEquals(named.lineName, "表示名");
  assertEquals(named.nickname, "あだ名");
});

Deno.test("renaming a friend sets and clears the nickname", async () => {
  const f = fixture();
  await f.service.get("u-a");
  const named = await f.service.rename("u-a", "  Lan   ở   Huế ");
  assertEquals(f.settings, [{
    reqSeq: 7,
    mid: "u-a",
    flag: "CONTACT_SETTING_DISPLAY_NAME_OVERRIDE",
    value: "Lan ở Huế",
  }]);
  assertEquals(named.name, "Lan ở Huế");
  assertEquals(named.nickname, "Lan ở Huế");
  assertEquals(f.renamed, ["u-a"]);
  // The cached profile was replaced, not served stale.
  assertEquals((await f.service.get("u-a")).name, "Lan ở Huế");

  const cleared = await f.service.rename("u-a", "");
  assertEquals(f.settings.length, 2);
  assertEquals(cleared.name, "表示名");
  assertEquals(cleared.nickname, "");
});

Deno.test("a nickname is checked before anything is sent", async () => {
  const f = fixture();
  for (const mid of ["u-self", "c-group", null]) {
    await assertRejects(
      () => f.service.rename(mid, "Lan"),
      Error,
      "invalid_user",
    );
  }
  await assertRejects(() => f.service.rename("u-a", 5), Error, "invalid");
  // Counted in characters, not bytes or UTF-16 units.
  const emoji = await f.service.rename("u-a", "😀".repeat(20));
  assertEquals(emoji.nickname, "😀".repeat(20));
  await assertRejects(
    () => f.service.rename("u-a", "a".repeat(21)),
    Error,
    "nickname_too_long",
  );
  assertEquals(f.settings.length, 1);
});

Deno.test("a refused nickname is reported and changes nothing", async () => {
  const f = fixture();
  f.setRefuseRename(true);
  await assertRejects(
    () => f.service.rename("u-a", "Lan"),
    Error,
    "nickname_failed",
  );
  assertEquals(f.renamed, []);
  assertEquals((await f.service.get("u-a")).name, "表示名");
});
