import { assertEquals } from "@std/assert";
import { join } from "@std/path";
import type { Client } from "@evex/linejs";
import { policyFor } from "../src/cache_policy.ts";
import {
  createStickerService,
  DEFAULT_STICKER_SCORING,
  orderStickerSets,
  type StickerScoringParams,
} from "../src/stickers.ts";
import { libraryFixture } from "./fixtures/sticker_library.ts";
import { createHash } from "node:crypto";

const DAY = 24 * 60 * 60 * 1000;
const T0 = 1_700_000_000_000;

function msg(
  id: string,
  from: string,
  stickerId: string,
  packageId: string,
  createdTime: number,
) {
  return {
    id,
    from,
    contentType: "STICKER",
    stickerId,
    stickerPackageId: packageId,
    createdTime,
  };
}

async function fixture() {
  const f = await libraryFixture();
  const owned = ["3", "2", "1", "4"];
  const rejected = new Set<string>();
  const errors: string[] = [];
  const sentIds: string[] = [];
  // Each read of the clock moves time on, so recency ties cannot happen.
  let tick = T0;
  const now = () => (tick += 1000);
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
          ) => {
            if (rejected.has(contentMetadata.STKPKGID)) {
              return Promise.reject(new Error("send failed"));
            }
            const id = `sent-${sentIds.length + 1}`;
            sentIds.push(id);
            return Promise.resolve({ id });
          },
        },
      },
    } as unknown as Client;
  }
  let client = clientFor("u-one");
  const policy = policyFor("smart");
  const currentMid = () =>
    (client.base.profile as unknown as { mid: string }).mid;

  function service(scoring?: StickerScoringParams) {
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
      now,
      scoring,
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
      observe: (messages: Record<string, unknown>[]) =>
        stickers.observeMessages(currentMid(), messages),
      usage: () => Object.fromEntries(stickers.getPackUsage(currentMid())),
      sendImage: (key: string, id: string) =>
        stickers.recordLibrarySend(currentMid(), key, id),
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
    sentIds,
    service,
    switchAccount: (mid: string) => {
      f.switchAccount(mid);
      client = clientFor(mid);
    },
  };
}

Deno.test("owned packs rank by usage and recency, including repeat sends of one sticker", async () => {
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

Deno.test("version 1 index keeps per-account counts and adopts the global Recent once", async () => {
  const f = await fixture();
  try {
    await Deno.writeTextFile(
      join(f.dataDir, "stickers-index.json"),
      JSON.stringify({
        recent: [{ stickerId: "21", packageId: "2", at: 1 }],
        packUsage: {
          "u-one": [{ packageId: "2", count: 4 }],
          "u-two": [{ packageId: "1", count: 2 }],
        },
      }),
    );
    const stickers = f.service();
    await stickers.load();
    assertEquals(await stickers.list(), {
      owned: ["2", "3", "1", "4"],
      recent: ["21"],
    });
    f.switchAccount("u-two");
    assertEquals(await stickers.list(), {
      owned: ["1", "3", "2", "4"],
      recent: undefined,
    });
    f.switchAccount("u-one");
    assertEquals((await stickers.list()).recent, ["21"]);
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("own send, its echo, history reloads and restarts count a message once", async () => {
  const f = await fixture();
  try {
    const stickers = f.service();
    await stickers.load();
    await stickers.send("1", "11");
    const echo = msg(f.sentIds[0], "u-one", "11", "1", T0 + 500);
    await stickers.observe([echo]);
    await stickers.observe([echo]);
    assertEquals(stickers.usage(), { "1": 1 });

    const restarted = f.service();
    await restarted.load();
    await restarted.observe([echo]);
    assertEquals(restarted.usage(), { "1": 1 });
    assertEquals((await restarted.list()).recent, ["11"]);
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("other devices' own stickers merge into Recent by message time, one row per sticker", async () => {
  const f = await fixture();
  try {
    const stickers = f.service();
    await stickers.load();
    await stickers.observe([
      msg("m-1", "u-one", "31", "3", 1000),
      msg("m-2", "u-one", "21", "2", 5000),
      msg("m-3", "u-one", "11", "1", 3000),
      msg("m-4", "u-two", "41", "4", 9000),
    ]);
    await stickers.observe([msg("m-2", "u-one", "21", "2", 5000)]);
    assertEquals((await stickers.list()).recent, ["21", "11", "31"]);
    assertEquals(stickers.usage(), { "3": 1, "2": 1, "1": 1 });

    await stickers.send("2", "21");
    assertEquals((await stickers.list()).recent, ["21", "11", "31"]);
    assertEquals(stickers.usage(), { "3": 1, "2": 2, "1": 1 });
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("Recent and counts stay with the account that sent them", async () => {
  const f = await fixture();
  try {
    const stickers = f.service();
    await stickers.load();
    await stickers.send("1", "11");

    f.switchAccount("u-two");
    assertEquals(await stickers.list(), { owned: f.owned, recent: undefined });
    await stickers.observe([msg("m-other", "u-one", "21", "2", 5000)]);
    assertEquals(stickers.usage(), {});
    await stickers.observe([msg("m-two", "u-two", "22", "2", 6000)]);
    assertEquals(stickers.usage(), { "2": 1 });
    assertEquals((await stickers.list()).recent, ["22"]);

    f.switchAccount("u-one");
    assertEquals((await stickers.list()).recent, ["11"]);
    assertEquals(stickers.usage(), { "1": 1 });
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});

Deno.test("recent use beats old heavy use with default weights", () => {
  const now = T0 + 100 * DAY;
  const order = orderStickerSets(
    [
      { id: "heavy", count: 100, lastUsedAt: now - 60 * DAY },
      { id: "light", count: 1, lastUsedAt: now },
    ],
    now,
  );
  assertEquals(order, ["light", "heavy"]);
});

Deno.test("heavy use beats a single recent send when the weights say so", () => {
  const now = T0 + 100 * DAY;
  const stats = [
    { id: "heavy", count: 100, lastUsedAt: now - 60 * DAY },
    { id: "light", count: 1, lastUsedAt: now },
  ];
  const usageFirst: StickerScoringParams = {
    usageWeight: 1,
    recencyWeight: 0.1,
    recencyHalfLifeMs: 14 * DAY,
  };
  assertEquals(orderStickerSets(stats, now, usageFirst), ["heavy", "light"]);
});

Deno.test("changing the scoring params changes the set order", () => {
  const now = T0 + 100 * DAY;
  const stats = [
    { id: "heavy", count: 100, lastUsedAt: now - 60 * DAY },
    { id: "light", count: 1, lastUsedAt: now },
  ];
  assertEquals(orderStickerSets(stats, now, DEFAULT_STICKER_SCORING), [
    "light",
    "heavy",
  ]);
  assertEquals(
    orderStickerSets(stats, now, {
      usageWeight: 1,
      recencyWeight: 0,
      recencyHalfLifeMs: DAY,
    }),
    ["heavy", "light"],
  );
  assertEquals(
    orderStickerSets(stats, now, {
      usageWeight: 0,
      recencyWeight: 1,
      recencyHalfLifeMs: DAY,
    }),
    ["light", "heavy"],
  );
});

Deno.test("never-used sets keep their listing order", () => {
  const now = T0;
  assertEquals(
    orderStickerSets(
      [
        { id: "a", count: 0, lastUsedAt: 0 },
        { id: "b", count: 0, lastUsedAt: 0 },
        { id: "c", count: 2, lastUsedAt: now },
      ],
      now,
    ),
    ["c", "a", "b"],
  );
});

Deno.test("sent library images count for their set and appear in Recent", async () => {
  const f = await fixture();
  try {
    const imported = await f.library.importPngs(
      "1",
      [await f.source("mine.png")],
      "Mine",
    );
    const item = imported.packs[0].stickers[0];
    const stickers = f.service();
    await stickers.load();
    await stickers.sendImage(item.optionKey, "m-image");
    await stickers.sendImage(item.optionKey, "m-image");
    const foreign = createHash("sha256").update("u-two").digest("hex");
    await stickers.sendImage(
      `${foreign}/${item.packageId}/${item.stickerId}`,
      "m-foreign",
    );

    assertEquals(stickers.usage(), { [item.packageId]: 1 });
    const listed = await stickers.list();
    assertEquals(listed.recent, [item.stickerId]);
    assertEquals(listed.owned[0], item.packageId);

    // A removed image leaves Recent.
    await f.library.update(item.packageId, "remove_pack", "");
    assertEquals((await stickers.list()).recent, undefined);
  } finally {
    await Deno.remove(f.root, { recursive: true });
  }
});
