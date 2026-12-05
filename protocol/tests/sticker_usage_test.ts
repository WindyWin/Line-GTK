import { assertEquals } from "@std/assert";
import { join } from "@std/path";
import type { Client } from "@evex/linejs";
import { policyFor } from "../src/cache_policy.ts";
import { createStickerService } from "../src/stickers.ts";
import { libraryFixture } from "./fixtures/sticker_library.ts";

async function fixture() {
  const f = await libraryFixture();
  const owned = ["3", "2", "1", "4"];
  const rejected = new Set<string>();
  const errors: string[] = [];
  function clientFor(mid: string): Client {
    return {
      base: {
        profile: { mid },
        request: {
          request: () =>
            Promise.resolve({ productList: owned.map((id) => ({ id })) }),
        },
        talk: {
          sendMessage: (
            { contentMetadata }: { contentMetadata: Record<string, string> },
          ) =>
            rejected.has(contentMetadata.STKPKGID)
              ? Promise.reject(new Error("send failed"))
              : Promise.resolve({ id: "sent" }),
        },
      },
    } as unknown as Client;
  }
  let client = clientFor("u-one");
  const policy = policyFor("smart");

  function service() {
    let packs: { id: string; stickers: { stickerId: string }[] }[] = [];
    const stickers = createStickerService({
      getClient: () => client,
      library: f.library,
      dataDir: f.dataDir,
      stickerDir: f.stickerDir,
      refreshCachePolicy: () => Promise.resolve(policy),
      cachePolicy: () => policy,
      existingImage: (path) => Promise.resolve(path),
      cacheUrl: () => Promise.resolve(null),
      sentMessagePayload: () => ({}),
      invalidateMessages() {},
      invalidateChats() {},
      touchChatPreviewFromMessage() {},
      ok: (_id, result) => {
        if (result && typeof result === "object" && "packs" in result) {
          packs = (result as { packs: typeof packs }).packs;
        }
      },
      fail: (_id, error) => errors.push(error),
    });
    return {
      load: stickers.loadIndex,
      send: (pack: string, sticker: string) =>
        stickers.send(null, "c-chat", sticker, pack, "1"),
      list: async () => {
        await stickers.list(null);
        return {
          owned: packs.filter((pack) => pack.id !== "__recent__").map((pack) =>
            pack.id
          ),
          recent: packs.find((pack) => pack.id === "__recent__")?.stickers.map(
            (item) => item.stickerId,
          ),
        };
      },
    };
  }
  return {
    ...f,
    owned,
    rejected,
    errors,
    service,
    switchAccount: (mid: string) => {
      f.switchAccount(mid);
      client = clientFor(mid);
    },
  };
}

Deno.test("owned packs rank by successful sends, including repeat sends of one sticker", async () => {
  const f = await fixture();
  try {
    const stickers = f.service();
    for (let i = 0; i < 3; i++) await stickers.send("1", "11");
    await stickers.send("2", "21");
    await stickers.send("2", "22");
    f.rejected.add("3");
    await stickers.send("3", "31");

    assertEquals(f.errors, ["send failed"]);
    assertEquals(await stickers.list(), {
      owned: ["1", "2", "3", "4"],
      recent: ["22", "21", "11"],
    });

    await stickers.send("2", "21");
    assertEquals((await stickers.list()).owned, ["2", "1", "3", "4"]);
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("owned pack usage survives concurrent sends and stays with the sending account", async () => {
  const f = await fixture();
  try {
    const stickers = f.service();
    await Promise.all([
      stickers.send("1", "11"),
      stickers.send("1", "11"),
      stickers.send("2", "21"),
    ]);

    const restarted = f.service();
    await restarted.load();
    assertEquals((await restarted.list()).owned, ["1", "2", "3", "4"]);
    f.switchAccount("u-two");
    assertEquals((await restarted.list()).owned, f.owned);
    await restarted.send("2", "21");
    assertEquals((await restarted.list()).owned, ["2", "3", "1", "4"]);
    f.switchAccount("u-one");
    assertEquals((await restarted.list()).owned, ["1", "2", "3", "4"]);
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("legacy sticker history remains available when pack send counts start tracking", async () => {
  const f = await fixture();
  try {
    await Deno.writeTextFile(
      join(f.dataDir, "stickers-index.json"),
      JSON.stringify([{ stickerId: "21", packageId: "2", at: 1 }]),
    );
    const stickers = f.service();
    await stickers.load();
    assertEquals(await stickers.list(), { owned: f.owned, recent: ["21"] });
    await stickers.send("1", "11");

    const restarted = f.service();
    await restarted.load();
    assertEquals(await restarted.list(), {
      owned: ["1", "3", "2", "4"],
      recent: ["11", "21"],
    });
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});
