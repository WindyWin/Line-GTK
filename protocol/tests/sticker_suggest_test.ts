// Based on yuki-kanemaru/Line-GTK f8a249b (protocol/tests/sticker_suggest_test.ts).
import { assertEquals } from "@std/assert";
import { join } from "@std/path";
import {
  buildFallbackTokenVariants,
  buildSuggestQueryVariants,
  createStickerSuggestService,
  hiraganaToKatakana,
  isSuggestableQuery,
  languagesForUi,
  packUsageBoost,
  parseDictionaryTsv,
  parsePackageSuggestTsv,
  rankStickerSuggestions,
  type StickerTagHit,
} from "../src/sticker_suggest.ts";
import type { OwnedStickerPackage } from "../src/stickers.ts";

const NO_USAGE: ReadonlyMap<string, number> = new Map();

Deno.test("hiraganaToKatakana converts hiragana while preserving kanji and symbols", () => {
  assertEquals(hiraganaToKatakana("眠いー"), "眠イー");
  assertEquals(hiraganaToKatakana("了解！"), "了解！");
  assertEquals(hiraganaToKatakana("ありがとう"), "アリガトウ");
});

Deno.test("buildSuggestQueryVariants handles punctuation, wave dash, elongated vowels, and laughs", () => {
  const keys = (s: string) => buildSuggestQueryVariants(s).map((v) => v.key);

  assertEquals(keys("了解！").includes("了解!"), true);
  assertEquals(keys("了解！").includes("了解"), true);

  assertEquals(keys("眠いー").includes("眠イ"), true);
  assertEquals(keys("眠いー").includes("眠い"), true);

  assertEquals(keys("おやすみ〜").includes("オヤスミ"), true);
  assertEquals(keys("おやすみ〜").includes("おやすみ"), true);

  assertEquals(keys("眠いいい").includes("眠イ"), true);
  assertEquals(keys("了解w").includes("了解"), true);

  // Multiline or overly long text should not trigger suggestions.
  assertEquals(buildSuggestQueryVariants("了解\n明日ね"), []);
  assertEquals(
    buildSuggestQueryVariants(
      "これは長すぎる文章なのでスタンプ候補を出さないテストです",
    ),
    [],
  );
});

Deno.test("isSuggestableQuery rejects blank, multiline, and long text", () => {
  assertEquals(isSuggestableQuery("了解"), true);
  assertEquals(isSuggestableQuery(""), false);
  assertEquals(isSuggestableQuery("   "), false);
  assertEquals(isSuggestableQuery("了解\n明日ね"), false);
  assertEquals(
    isSuggestableQuery(
      "これは二十五文字を超えるとても長い文章なので予測変換しない",
    ),
    false,
  );
});

function dictionary(): Map<string, string[]> {
  const wordToTags = new Map<string, string[]>();
  parseDictionaryTsv(
    [
      "了解\tc8",
      "了解!\tc28663",
      "眠イ\t12756,c57",
      "オヤスミ\t9576,c56",
    ].join("\n"),
    wordToTags,
  );
  return wordToTags;
}

function packHits(): Map<string, StickerTagHit[]> {
  const tagToStickers = new Map<string, StickerTagHit[]>();
  parsePackageSuggestTsv(
    "pkg1",
    [
      "c8\t1001-0.30,1002-0.35",
      "c28663\t1003-0.25",
      "c57\t1004-0.40",
      "c56\t1005-0.50",
    ].join("\n"),
    tagToStickers,
  );
  parsePackageSuggestTsv("unowned", "c8\t9999-0.99\n", tagToStickers);
  return tagToStickers;
}

Deno.test("rankStickerSuggestions merges dictionary hits, filters to owned packs, and ranks by weight", () => {
  const wordToTags = dictionary();
  const tagToStickers = packHits();
  const owned = new Map<string, OwnedStickerPackage>([
    ["pkg1", { id: "pkg1", version: "3", name: "My Pack" }],
  ]);

  // "了解！" matches c8 (1001, 1002, boost 0.92) and c28663 (1003, boost 1.0).
  // The unowned 9999 is excluded.
  const okHits = rankStickerSuggestions(
    "了解！",
    wordToTags,
    tagToStickers,
    owned,
    NO_USAGE,
    10,
  );
  assertEquals(okHits.map((h) => h.stickerId), ["1002", "1001", "1003"]);
  assertEquals(okHits[0].packName, "My Pack");
  assertEquals(okHits[0].version, "3");

  const sleepyHits = rankStickerSuggestions(
    "眠いー",
    wordToTags,
    tagToStickers,
    owned,
    NO_USAGE,
    10,
  );
  assertEquals(sleepyHits.map((h) => h.stickerId), ["1004"]);

  // "おやすみ〜" (wave dash U+301C) should match c56 (1005).
  const nightHits = rankStickerSuggestions(
    "おやすみ〜",
    wordToTags,
    tagToStickers,
    owned,
    NO_USAGE,
    10,
  );
  assertEquals(nightHits.map((h) => h.stickerId), ["1005"]);

  // Short phrase fallback on trailing token when full phrase has no hit.
  const phraseHits = rankStickerSuggestions(
    "あ、眠いー",
    wordToTags,
    tagToStickers,
    owned,
    NO_USAGE,
    10,
  );
  assertEquals(phraseHits.map((h) => h.stickerId), ["1004"]);
  assertEquals(buildFallbackTokenVariants("了解").length, 0);
});

Deno.test("rankStickerSuggestions ranks packs the account sends from higher on equal matches", () => {
  const wordToTags = dictionary();
  const tagToStickers = new Map<string, StickerTagHit[]>([
    ["c8", [
      { packageId: "pkgX", stickerId: "3001", weight: 0.5 },
      { packageId: "pkgY", stickerId: "4001", weight: 0.5 },
    ]],
  ]);
  const owned = new Map<string, OwnedStickerPackage>([
    ["pkgX", { id: "pkgX", version: "1", name: "X" }],
    ["pkgY", { id: "pkgY", version: "1", name: "Y" }],
  ]);
  const ids = (usage: ReadonlyMap<string, number>) =>
    rankStickerSuggestions("了解", wordToTags, tagToStickers, owned, usage, 10)
      .map((h) => h.stickerId);

  // Equal keyword weight: the tie goes to the lower sticker id without usage.
  assertEquals(ids(NO_USAGE), ["3001", "4001"]);
  assertEquals(ids(new Map([["pkgY", 9]])), ["4001", "3001"]);

  // A clearly better keyword match still outranks a heavily used pack.
  const strong = new Map<string, StickerTagHit[]>([
    ["c8", [
      { packageId: "pkgX", stickerId: "3001", weight: 0.9 },
      { packageId: "pkgY", stickerId: "4001", weight: 0.1 },
    ]],
  ]);
  const order = rankStickerSuggestions(
    "了解",
    wordToTags,
    strong,
    owned,
    new Map([["pkgY", 15]]),
    10,
  ).map((h) => h.stickerId);
  assertEquals(order, ["3001", "4001"]);
});

Deno.test("packUsageBoost grows with sends but starts at no boost", () => {
  assertEquals(packUsageBoost(0), 1);
  assertEquals(packUsageBoost(-3), 1);
  assertEquals(packUsageBoost(Number.NaN), 1);
  assertEquals(packUsageBoost(1) < packUsageBoost(2), true);
  assertEquals(packUsageBoost(2) < packUsageBoost(20), true);
});

Deno.test("languagesForUi picks appropriate dictionaries", () => {
  assertEquals(languagesForUi("ja"), ["ja", "en"]);
  assertEquals(languagesForUi("th"), ["th", "en"]);
  assertEquals(languagesForUi("en"), ["en", "ja"]);
});

// ---- Service tests: a temp cache seeded with fixtures, no network. ----

const PKG_A: OwnedStickerPackage = {
  id: "pkg-a",
  version: "1",
  name: "Pack A",
};
const PKG_B: OwnedStickerPackage = {
  id: "pkg-b",
  version: "1",
  name: "Pack B",
};

async function seedCache(dataDir: string): Promise<void> {
  const dir = join(dataDir, "cache", "sticker-suggest");
  await Deno.mkdir(dir, { recursive: true });
  await Deno.writeTextFile(join(dir, "dict-ja.tsv"), "了解\tc8\n");
  await Deno.writeTextFile(join(dir, "dict-en.tsv"), "ok\tc8\n");
  await Deno.writeTextFile(join(dir, "pack-pkg-a.tsv"), "c8\t1001-0.5\n");
  await Deno.writeTextFile(join(dir, "pack-pkg-b.tsv"), "c8\t2001-0.9\n");
  const resource = { version: "1", dataUrl: "/fixture" };
  await Deno.writeTextFile(
    join(dir, "meta.json"),
    JSON.stringify({
      syncedAt: Date.now(),
      dicts: { ja: resource, en: resource },
      packs: { "pkg-a": resource, "pkg-b": resource },
    }),
  );
}

/** A client stub for one account. Its requests fail, so a lookup cannot reach the network. */
function fakeClient(mid: string): never {
  return {
    base: {
      profile: { mid },
      request: { request: () => Promise.reject(new Error("offline")) },
    },
  } as never;
}

type Reply = { id: number | string | null; result: Record<string, unknown> };

function harness(options: {
  dataDir: string;
  active: () => unknown;
  owned: (mid: string) => Promise<OwnedStickerPackage[]>;
  replies: Reply[];
}) {
  return createStickerSuggestService({
    getClient: () => options.active() as never,
    dataDir: options.dataDir,
    getOwnedPackages: () => {
      // Read the account at call time, as the real service does.
      const mid = (options.active() as { base: { profile: { mid: string } } })
        .base.profile.mid;
      return options.owned(mid);
    },
    getPackUsage: () => new Map([["pkg-b", 9]]),
    ensureStickerStatic: (stickerId) => Promise.resolve(`/s/${stickerId}.png`),
    ok: (id, result) =>
      options.replies.push({ id, result: result as Record<string, unknown> }),
  });
}

function suggestedIds(reply: Reply | undefined): string[] {
  const list = (reply?.result.suggestions ?? []) as Array<
    { stickerId: string }
  >;
  return list.map((s) => s.stickerId);
}

Deno.test("a lookup for an account is answered from that account's owned packs only", async () => {
  Deno.env.set("LINE_GTK_LANG", "ja");
  const dir = await Deno.makeTempDir();
  await seedCache(dir);
  const replies: Reply[] = [];
  const clientA = fakeClient("account-a");
  const service = harness({
    dataDir: dir,
    active: () => clientA,
    owned: () => Promise.resolve([PKG_A]),
    replies,
  });
  await service.suggest(1, "了解", 8);
  assertEquals(replies[0].result.ready, true);
  assertEquals(suggestedIds(replies[0]), ["1001"]);
  await Deno.remove(dir, { recursive: true });
});

Deno.test("a query started for account A is discarded after switching to account B", async () => {
  Deno.env.set("LINE_GTK_LANG", "ja");
  const dir = await Deno.makeTempDir();
  await seedCache(dir);
  const clientA = fakeClient("account-a");
  const clientB = fakeClient("account-b");
  let active: unknown = clientA;
  let release!: () => void;
  const gateA = new Promise<void>((resolve) => (release = resolve));
  const replies: Reply[] = [];
  const service = harness({
    dataDir: dir,
    active: () => active,
    owned: async (mid) => {
      if (mid === "account-a") {
        await gateA;
        return [PKG_A];
      }
      return [PKG_B];
    },
    replies,
  });

  const pendingA = service.suggest(1, "了解", 8);
  // Account B becomes active while A's index is still being built.
  active = clientB;
  await service.suggest(2, "了解", 8);
  release();
  await pendingA;

  const stale = replies.find((r) => r.id === 1);
  assertEquals(stale?.result.stale, true);
  assertEquals(stale?.result.ready, false);
  assertEquals(suggestedIds(stale), []);

  // B sees only its own pack, never A's sticker 1001.
  const forB = replies.find((r) => r.id === 2);
  assertEquals(suggestedIds(forB), ["2001"]);
  await Deno.remove(dir, { recursive: true });
});

Deno.test("an older query never answers once a newer query has started", async () => {
  Deno.env.set("LINE_GTK_LANG", "ja");
  const dir = await Deno.makeTempDir();
  await seedCache(dir);
  const clientA = fakeClient("account-a");
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  const replies: Reply[] = [];
  const service = harness({
    dataDir: dir,
    active: () => clientA,
    owned: async () => {
      await gate;
      return [PKG_A];
    },
    replies,
  });

  const first = service.suggest(1, "了解", 8);
  const second = service.suggest(2, "了解", 8);
  release();
  await Promise.all([first, second]);

  assertEquals(replies.find((r) => r.id === 1)?.result.stale, true);
  assertEquals(suggestedIds(replies.find((r) => r.id === 2)), ["1001"]);
  await Deno.remove(dir, { recursive: true });
});

Deno.test("logout makes an in-flight lookup stale", async () => {
  Deno.env.set("LINE_GTK_LANG", "ja");
  const dir = await Deno.makeTempDir();
  await seedCache(dir);
  const clientA = fakeClient("account-a");
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  const replies: Reply[] = [];
  const service = harness({
    dataDir: dir,
    active: () => clientA,
    owned: async () => {
      await gate;
      return [PKG_A];
    },
    replies,
  });

  const pending = service.suggest(1, "了解", 8);
  service.reset();
  release();
  await pending;
  assertEquals(replies[0].result.stale, true);
  assertEquals(suggestedIds(replies[0]), []);
  await Deno.remove(dir, { recursive: true });
});

Deno.test("an unsuggestable query does no lookup and fetches no owned packs", async () => {
  Deno.env.set("LINE_GTK_LANG", "ja");
  const dir = await Deno.makeTempDir();
  await seedCache(dir);
  const clientA = fakeClient("account-a");
  let fetches = 0;
  const replies: Reply[] = [];
  const service = harness({
    dataDir: dir,
    active: () => clientA,
    owned: () => {
      fetches++;
      return Promise.resolve([PKG_A]);
    },
    replies,
  });
  await service.suggest(1, "   ", 8);
  await service.suggest(2, "了解\n明日", 8);
  assertEquals(fetches, 0);
  assertEquals(replies.map((r) => r.result.ready), [false, false]);
  await Deno.remove(dir, { recursive: true });
});

Deno.test("a missing client answers without a lookup", async () => {
  const dir = await Deno.makeTempDir();
  const replies: Reply[] = [];
  const service = harness({
    dataDir: dir,
    active: () => null,
    owned: () => Promise.resolve([PKG_A]),
    replies,
  });
  await service.suggest(1, "了解", 8);
  assertEquals(replies[0].result.ready, false);
  assertEquals(suggestedIds(replies[0]), []);
  await Deno.remove(dir, { recursive: true });
});
