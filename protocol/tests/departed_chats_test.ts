import { assertEquals } from "@std/assert";
import { createDepartedChats } from "../src/departed_chats.ts";

async function fixture() {
  const directory = await Deno.makeTempDir();
  let account = "u-self";
  const forgotten: string[] = [];
  const events: Record<string, unknown>[] = [];
  const runtime = {
    directory,
    selfMid: () => account,
    forget: (chatMid: string) => {
      forgotten.push(chatMid);
      return Promise.resolve();
    },
    emit: (event: string, payload: Record<string, unknown>) => {
      events.push({ event, ...payload });
    },
  };
  return {
    runtime,
    chats: createDepartedChats(runtime),
    forgotten,
    events,
    switchAccount: (mid: string) => account = mid,
    dispose: () => Deno.remove(directory, { recursive: true }),
  };
}
const gone = async (
  chats: ReturnType<typeof createDepartedChats>,
  members: string[] = [],
) => [...await chats.stillGone(members)];

Deno.test("leaving a chat drops it, tells the UI and survives a restart", async () => {
  const f = await fixture();
  try {
    await f.chats.leave("c-group");
    assertEquals(f.forgotten, ["c-group"]);
    assertEquals(f.events, [{
      event: "chat_removed",
      accountMid: "u-self",
      chatMid: "c-group",
    }]);
    assertEquals(await gone(createDepartedChats(f.runtime)), ["c-group"]);
  } finally {
    await f.dispose();
  }
});

Deno.test("joining again, even while the app was closed, brings the chat back", async () => {
  const f = await fixture();
  try {
    await f.chats.leave("c-one");
    await f.chats.leave("c-two");
    await f.chats.rejoin("c-one");
    assertEquals(await gone(f.chats), ["c-two"]);
    // The server's list of joined chats is the authority.
    assertEquals(await gone(f.chats, ["c-two"]), []);
    assertEquals(await gone(createDepartedChats(f.runtime)), []);
  } finally {
    await f.dispose();
  }
});

Deno.test("the leave notice does not recreate the chat, a new message does", async () => {
  const f = await fixture();
  try {
    assertEquals(await f.chats.admits("c-group", true), true);
    await f.chats.leave("c-group");
    assertEquals(await f.chats.admits("c-group", true), false);
    assertEquals(await f.chats.admits("c-group", false), true);
    assertEquals(await gone(f.chats), []);
  } finally {
    await f.dispose();
  }
});

Deno.test("left chats are kept separately for each account", async () => {
  const f = await fixture();
  try {
    await f.chats.leave("c-group");
    f.switchAccount("u-other");
    assertEquals(await gone(f.chats), []);
    assertEquals(await f.chats.admits("c-group", true), true);
    f.switchAccount("u-self");
    assertEquals(await gone(f.chats), ["c-group"]);
  } finally {
    await f.dispose();
  }
});
