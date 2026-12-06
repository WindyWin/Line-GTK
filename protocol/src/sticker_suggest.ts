// Based on yuki-kanemaru/Line-GTK f8a249b (protocol/src/sticker_suggest.ts),
// adapted to per-account indexes and per-account send counts.
import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import type { OwnedStickerPackage } from "./stickers.ts";
import { atomicWriteTextFile } from "./storage.ts";

const SUGGEST_CDN_HOST = "https://obs.line-scdn.net";
const SYNC_TTL_MS = 12 * 60 * 60 * 1000;
const RETRY_AFTER_MS = 60 * 1000;
const MAX_QUERY_CHARS = 24;
const MAX_FALLBACK_TOKEN_QUERY_CHARS = 16;
const DEFAULT_LIMIT = 16;
const MAX_LIMIT = 32;

const TRAILING_DECOR_RE = /[!！?？。、.,…・~〜～ー\-−―っッ♪♫☆★♡♥❤✨\s]+$/gu;
const TRAILING_LAUGH_RE = /(?:笑|[wｗ])+$/gu;
const TRAILING_SMALL_KANA_RE = /[ぁぃぅぇぉァィゥェォっッ]+$/gu;

export type StickerTagHit = {
  packageId: string;
  stickerId: string;
  weight: number;
};

export type RankedStickerSuggestion = {
  stickerId: string;
  packageId: string;
  version: string | null;
  packName: string;
  score: number;
};

export type QueryVariant = {
  key: string;
  boost: number;
};

type SuggestMetaResource = {
  version: string;
  dataUrl: string;
};

type SuggestMetaFile = {
  syncedAt: number;
  dicts: Record<string, SuggestMetaResource>;
  packs: Record<string, SuggestMetaResource>;
};

export type StickerSuggestRuntime = {
  getClient: () => Client | null;
  dataDir: string;
  getOwnedPackages: () => Promise<OwnedStickerPackage[]>;
  /** Send counts per owned pack for one account, keyed by package id. */
  getPackUsage: (accountMid: string) => ReadonlyMap<string, number>;
  ensureStickerStatic: (stickerId: string) => Promise<string | null>;
  ok: (id: number | string | null, result?: unknown) => void;
};

export function hiraganaToKatakana(text: string): string {
  return text.replace(
    /[ぁ-ゖ]/g,
    (ch) => String.fromCharCode(ch.charCodeAt(0) + 0x60),
  );
}

function collapseTrailingRepeatedKana(text: string): string {
  return text.replace(/([ぁ-ゖァ-ヶー])\1+$/u, "$1");
}

function normalizeBase(text: string): string {
  return text
    .normalize("NFKC")
    .replace(/〜|～/g, "~")
    .trim()
    .toLowerCase();
}

function addQueryPair(
  out: Map<string, number>,
  raw: string,
  boost: number,
  kataBoost: number,
) {
  const trimmed = raw.trim();
  if (!trimmed) return;
  out.set(trimmed, Math.max(out.get(trimmed) ?? 0, boost));
  const kata = hiraganaToKatakana(trimmed);
  if (kata && kata !== trimmed) {
    out.set(kata, Math.max(out.get(kata) ?? 0, kataBoost));
  }
}

/** True when the text is short enough and on one line, so a lookup may run. */
export function isSuggestableQuery(input: string): boolean {
  if (!input.trim() || input.includes("\n") || input.includes("\r")) {
    return false;
  }
  return Array.from(input.trim()).length <= MAX_QUERY_CHARS;
}

export function buildSuggestQueryVariants(input: string): QueryVariant[] {
  if (!input || input.includes("\n") || input.includes("\r")) return [];
  const base = normalizeBase(input);
  if (!base || Array.from(base).length > MAX_QUERY_CHARS) return [];

  const out = new Map<string, number>();
  addQueryPair(out, base, 1.0, 0.98);

  const stripped = base.replace(TRAILING_DECOR_RE, "").trim();
  if (stripped && stripped !== base) {
    addQueryPair(out, stripped, 0.92, 0.9);
  }

  const laughStripped = (stripped || base)
    .replace(TRAILING_LAUGH_RE, "")
    .replace(TRAILING_DECOR_RE, "")
    .trim();
  if (laughStripped && laughStripped !== base && laughStripped !== stripped) {
    addQueryPair(out, laughStripped, 0.88, 0.86);
  }

  const collapsed = collapseTrailingRepeatedKana(stripped || base);
  if (collapsed && collapsed !== base && collapsed !== stripped) {
    addQueryPair(out, collapsed, 0.86, 0.84);
  }

  const smallStripped = collapsed.replace(TRAILING_SMALL_KANA_RE, "").trim();
  if (
    smallStripped &&
    Array.from(smallStripped).length >= 2 &&
    smallStripped !== collapsed
  ) {
    addQueryPair(out, smallStripped, 0.82, 0.8);
  }

  return [...out.entries()]
    .map(([key, boost]) => ({ key, boost }))
    .sort((a, b) => b.boost - a.boost);
}

export function buildFallbackTokenVariants(input: string): QueryVariant[] {
  const base = normalizeBase(input);
  if (!base || Array.from(base).length > MAX_FALLBACK_TOKEN_QUERY_CHARS) {
    return [];
  }
  const parts = base.split(/[\s、,]+/u).filter(Boolean);
  if (parts.length < 2) return [];
  const last = parts[parts.length - 1];
  if (Array.from(last).length < 2) return [];
  return buildSuggestQueryVariants(last).map((v) => ({
    key: v.key,
    boost: v.boost * 0.72,
  }));
}

export function parseDictionaryTsv(
  text: string,
  target: Map<string, string[]>,
): void {
  for (const rawLine of text.split("\n")) {
    const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    const tab = line.indexOf("\t");
    if (tab <= 0) continue;
    const key = line.slice(0, tab);
    const rawTags = line.slice(tab + 1);
    if (!rawTags) continue;
    const tags = rawTags.split(",").filter(Boolean);
    if (!tags.length) continue;
    const existing = target.get(key);
    if (!existing) {
      target.set(key, tags);
    } else {
      for (const tag of tags) {
        if (!existing.includes(tag)) existing.push(tag);
      }
    }
  }
}

export function parsePackageSuggestTsv(
  packageId: string,
  text: string,
  target: Map<string, StickerTagHit[]>,
): void {
  for (const rawLine of text.split("\n")) {
    const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    const tab = line.indexOf("\t");
    if (tab <= 0) continue;
    const tag = line.slice(0, tab);
    const body = line.slice(tab + 1);
    if (!body) continue;
    let bucket = target.get(tag);
    if (!bucket) {
      bucket = [];
      target.set(tag, bucket);
    }
    for (const item of body.split(",")) {
      const dash = item.indexOf("-");
      if (dash <= 0) continue;
      const stickerId = item.slice(0, dash).trim();
      const weight = Number(item.slice(dash + 1));
      if (!stickerId || !Number.isFinite(weight) || weight <= 0) continue;
      bucket.push({ packageId, stickerId, weight });
    }
  }
}

/**
 * Multiplier for a pack the account has sent stickers from. Grows with the
 * send count on a log scale, so frequent packs win ties but a clearly better
 * keyword match still wins: 1 send gives 1.2, 7 sends 1.6, 15 sends 1.8.
 */
export function packUsageBoost(sendCount: number): number {
  const count = Number.isFinite(sendCount) && sendCount > 0 ? sendCount : 0;
  return 1 + 0.2 * Math.log2(1 + count);
}

export function rankStickerSuggestions(
  input: string,
  wordToTags: ReadonlyMap<string, string[]>,
  tagToStickers: ReadonlyMap<string, StickerTagHit[]>,
  ownedById: ReadonlyMap<string, OwnedStickerPackage>,
  packUsage: ReadonlyMap<string, number>,
  limit = DEFAULT_LIMIT,
): RankedStickerSuggestion[] {
  const maxItems = Math.max(1, Math.min(MAX_LIMIT, Math.floor(limit)));
  const collect = (variants: QueryVariant[]) => {
    const tagBoost = new Map<string, number>();
    for (const variant of variants) {
      const tags = wordToTags.get(variant.key);
      if (!tags) continue;
      for (const tag of tags) {
        tagBoost.set(tag, Math.max(tagBoost.get(tag) ?? 0, variant.boost));
      }
    }
    if (!tagBoost.size) return [];

    const bySticker = new Map<
      string,
      { packageId: string; stickerId: string; score: number }
    >();
    for (const [tag, boost] of tagBoost.entries()) {
      const hits = tagToStickers.get(tag);
      if (!hits) continue;
      for (const hit of hits) {
        // Only packs this account owns can be suggested.
        if (!ownedById.has(hit.packageId)) continue;
        const prev = bySticker.get(hit.stickerId);
        const add = hit.weight * boost;
        if (prev) {
          prev.score += add;
        } else {
          bySticker.set(hit.stickerId, {
            packageId: hit.packageId,
            stickerId: hit.stickerId,
            score: add,
          });
        }
      }
    }

    const ranked: RankedStickerSuggestion[] = [];
    for (const item of bySticker.values()) {
      const pkg = ownedById.get(item.packageId);
      ranked.push({
        stickerId: item.stickerId,
        packageId: item.packageId,
        version: pkg?.version ?? null,
        packName: pkg?.name || item.packageId,
        score: item.score * packUsageBoost(packUsage.get(item.packageId) ?? 0),
      });
    }
    ranked.sort((a, b) =>
      b.score - a.score || a.stickerId.localeCompare(b.stickerId)
    );
    return ranked.slice(0, maxItems);
  };

  const primary = collect(buildSuggestQueryVariants(input));
  if (primary.length > 0) return primary;
  return collect(buildFallbackTokenVariants(input));
}

function readUiLanguage(): string {
  try {
    return (Deno.env.get("LINE_GTK_LANG") || "ja").toLowerCase();
  } catch {
    return "ja";
  }
}

export function languagesForUi(lang: string): string[] {
  const norm = lang.toLowerCase();
  if (norm === "th") return ["th", "en"];
  if (norm === "en" || norm === "eng") return ["en", "ja"];
  return ["ja", "en"];
}

function resolveSuggestUrl(dataUrl: string): string | null {
  const trimmed = dataUrl.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith("https://")) return trimmed;
  if (trimmed.startsWith("/")) return `${SUGGEST_CDN_HOST}${trimmed}`;
  return null;
}

async function runPool<T, R>(
  items: readonly T[],
  concurrency: number,
  worker: (item: T) => Promise<R>,
): Promise<R[]> {
  const results = new Array<R>(items.length);
  let cursor = 0;
  const runners = Array.from(
    { length: Math.min(concurrency, items.length) },
    async () => {
      while (cursor < items.length) {
        const index = cursor++;
        results[index] = await worker(items[index]);
      }
    },
  );
  await Promise.all(runners);
  return results;
}

const yieldToEventLoop = () =>
  new Promise<void>((resolve) => setTimeout(resolve, 0));

/** Keyword index for one account and UI language. Built lazily, never shared. */
type AccountIndex = {
  key: string;
  accountMid: string;
  client: Client;
  languages: string[];
  building: boolean;
  loaded: boolean;
  builtAt: number;
  syncedAt: number;
  wordToTags: Map<string, string[]>;
  tagToStickers: Map<string, StickerTagHit[]>;
  ownedById: Map<string, OwnedStickerPackage>;
  ready: Promise<boolean>;
};

export function createStickerSuggestService(runtime: StickerSuggestRuntime) {
  const suggestDir = join(runtime.dataDir, "cache", "sticker-suggest");
  const metaPath = join(suggestDir, "meta.json");

  let current: AccountIndex | null = null;
  // Only the newest request may answer; older ones are stale by definition.
  let latestRequest = 0;

  async function readMeta(): Promise<SuggestMetaFile> {
    try {
      const parsed = JSON.parse(await Deno.readTextFile(metaPath)) as Partial<
        SuggestMetaFile
      >;
      return {
        syncedAt: Number(parsed.syncedAt ?? 0),
        dicts: parsed.dicts && typeof parsed.dicts === "object"
          ? parsed.dicts
          : {},
        packs: parsed.packs && typeof parsed.packs === "object"
          ? parsed.packs
          : {},
      };
    } catch {
      return { syncedAt: 0, dicts: {}, packs: {} };
    }
  }

  async function writeMeta(meta: SuggestMetaFile): Promise<void> {
    await Deno.mkdir(suggestDir, { recursive: true });
    await atomicWriteTextFile(metaPath, JSON.stringify(meta, null, 2));
  }

  async function readTextIfExists(path: string): Promise<string | null> {
    try {
      return await Deno.readTextFile(path);
    } catch {
      return null;
    }
  }

  async function downloadTsv(
    dataUrl: string,
    destPath: string,
  ): Promise<string | null> {
    const url = resolveSuggestUrl(dataUrl);
    if (!url) return null;
    try {
      const resp = await fetch(url);
      if (!resp.ok) return null;
      const text = await resp.text();
      if (!text.trim()) return null;
      await Deno.mkdir(suggestDir, { recursive: true });
      await atomicWriteTextFile(destPath, text);
      return text;
    } catch (e) {
      console.error("[sticker-suggest] download failed:", url, e);
      return null;
    }
  }

  /** Reads the cached TSVs into `state`. Returns false when no dictionary is cached. */
  async function loadFromDisk(
    state: AccountIndex,
    owned: OwnedStickerPackage[],
  ): Promise<boolean> {
    const words = new Map<string, string[]>();
    let anyDict = false;
    for (const lang of state.languages) {
      const text = await readTextIfExists(join(suggestDir, `dict-${lang}.tsv`));
      if (text) {
        parseDictionaryTsv(text, words);
        anyDict = true;
      }
      await yieldToEventLoop();
    }
    if (!anyDict) return false;

    // Only owned packages are read, so another account's packs never enter this index.
    const tags = new Map<string, StickerTagHit[]>();
    for (const pkg of owned) {
      const text = await readTextIfExists(
        join(suggestDir, `pack-${pkg.id}.tsv`),
      );
      if (text) parsePackageSuggestTsv(pkg.id, text, tags);
      await yieldToEventLoop();
    }
    if (current !== state) return false;
    state.wordToTags = words;
    state.tagToStickers = tags;
    state.ownedById = new Map(owned.map((p) => [p.id, p]));
    return true;
  }

  async function syncWithServer(
    state: AccountIndex,
    owned: OwnedStickerPackage[],
    meta: SuggestMetaFile,
  ): Promise<void> {
    const { client } = state;
    const { ShopService } = await import("@linegtk/shop");
    const shop = new ShopService(client.base as never);

    // 1. Fetch dictionary settings and update the dictionaries for our languages.
    try {
      const dictRes = await (client.base as never as {
        request: {
          request: (
            args: unknown,
            method: string,
            proto: number,
            auth: boolean,
            path: string,
          ) => Promise<Record<string, unknown>>;
        };
      }).request.request(
        // Thrift: getSuggestDictionarySetting_args { 2: req (empty struct) }
        [[12, 2, []]],
        "getSuggestDictionarySetting",
        4,
        true,
        "/TSHOP4",
      );
      const settings = (dictRes.results ?? []) as Array<
        Record<string, unknown>
      >;
      for (const lang of state.languages) {
        if (current !== state) return;
        const entry = settings.find((s) =>
          String(s.language ?? "").toLowerCase() === lang.toLowerCase()
        );
        const res = entry?.suggestResource as
          | { dataUrl?: unknown; version?: unknown }
          | undefined;
        const dataUrl = typeof res?.dataUrl === "string" ? res.dataUrl : "";
        const version = String(res?.version ?? "");
        if (!dataUrl) continue;
        const dest = join(suggestDir, `dict-${lang}.tsv`);
        const cached = meta.dicts[lang];
        const exists = (await readTextIfExists(dest)) !== null;
        if (
          !exists || !cached || cached.version !== version ||
          cached.dataUrl !== dataUrl
        ) {
          const downloaded = await downloadTsv(dataUrl, dest);
          if (downloaded) {
            meta.dicts[lang] = { version, dataUrl };
          }
        }
      }
    } catch (e) {
      console.error("[sticker-suggest] getSuggestDictionarySetting failed:", e);
    }

    // 2. Fetch suggest resources for the owned packages in chunks of 50.
    const resourceByPkg = new Map<string, SuggestMetaResource>();
    for (let i = 0; i < owned.length; i += 50) {
      if (current !== state) return;
      const chunk = owned.slice(i, i + 50).map((p) => p.id);
      if (!chunk.length) continue;
      try {
        const resV2 = await shop.getSuggestResourcesV2({
          req: { productType: 1, productIds: chunk },
        } as never) as {
          suggestResources?: Record<
            string,
            { dataUrl?: unknown; version?: unknown }
          >;
        };
        const map = resV2?.suggestResources ?? {};
        for (const [pkgId, info] of Object.entries(map)) {
          const dataUrl = typeof info?.dataUrl === "string" ? info.dataUrl : "";
          const version = String(info?.version ?? "");
          if (dataUrl) {
            resourceByPkg.set(pkgId, { version, dataUrl });
          }
        }
      } catch (e) {
        console.error("[sticker-suggest] getSuggestResourcesV2 failed:", e);
      }
    }

    const toFetch: Array<{ pkgId: string; res: SuggestMetaResource }> = [];
    for (const [pkgId, res] of resourceByPkg.entries()) {
      const cached = meta.packs[pkgId];
      const dest = join(suggestDir, `pack-${pkgId}.tsv`);
      const exists = (await readTextIfExists(dest)) !== null;
      if (
        !exists || !cached || cached.version !== res.version ||
        cached.dataUrl !== res.dataUrl
      ) {
        toFetch.push({ pkgId, res });
      }
    }

    if (toFetch.length > 0) {
      await runPool(toFetch, 8, async ({ pkgId, res }) => {
        if (current !== state) return;
        const dest = join(suggestDir, `pack-${pkgId}.tsv`);
        const downloaded = await downloadTsv(res.dataUrl, dest);
        if (downloaded) {
          meta.packs[pkgId] = res;
        }
      });
    }

    if (current !== state) return;
    meta.syncedAt = Date.now();
    try {
      await writeMeta(meta);
    } catch (e) {
      console.error("[sticker-suggest] writeMeta failed:", e);
    }
  }

  async function build(state: AccountIndex): Promise<boolean> {
    let loaded = false;
    try {
      // Synchronous first call: the owned list is cached in stickers.ts per client.
      const owned = await runtime.getOwnedPackages();
      if (current !== state || !owned.length) return false;
      const meta = await readMeta();
      loaded = await loadFromDisk(state, owned);
      const missingLang = state.languages.some((l) => !meta.dicts[l]);
      const missingPack = owned.some((p) => !meta.packs[p.id]);
      const stale = Date.now() - meta.syncedAt >= SYNC_TTL_MS;
      if (!loaded || missingLang || missingPack || stale) {
        await syncWithServer(state, owned, meta);
        if (current !== state) return false;
        loaded = await loadFromDisk(state, owned);
        state.syncedAt = meta.syncedAt;
      } else {
        state.syncedAt = meta.syncedAt;
      }
    } catch (e) {
      console.error("[sticker-suggest] build failed:", e);
    } finally {
      state.building = false;
      state.builtAt = Date.now();
      state.loaded = loaded && current === state;
    }
    return state.loaded;
  }

  /** The index for this client's account and UI language, starting a build if needed. */
  function indexFor(client: Client): AccountIndex | null {
    const accountMid = client.base.profile?.mid ?? "";
    if (!accountMid) return null;
    const languages = languagesForUi(readUiLanguage());
    const key = `${accountMid}|${languages.join(",")}`;
    const now = Date.now();
    if (current && current.client === client && current.key === key) {
      if (current.building) return current;
      if (current.loaded && now - current.syncedAt < SYNC_TTL_MS) {
        return current;
      }
      if (!current.loaded && now - current.builtAt < RETRY_AFTER_MS) {
        return current;
      }
    }
    const state: AccountIndex = {
      key,
      accountMid,
      client,
      languages,
      building: true,
      loaded: false,
      builtAt: 0,
      syncedAt: 0,
      wordToTags: new Map(),
      tagToStickers: new Map(),
      ownedById: new Map(),
      ready: Promise.resolve(false),
    };
    current = state;
    state.ready = build(state);
    return state;
  }

  function preload(): void {
    const client = runtime.getClient();
    if (client) void indexFor(client)?.ready;
  }

  /** Drops the index on logout, so nothing from the old account can answer. */
  function reset(): void {
    current = null;
    latestRequest++;
  }

  async function doSuggestStickers(
    id: number | string | null,
    query: string,
    limit?: number,
  ): Promise<void> {
    const seq = ++latestRequest;
    const client = runtime.getClient();
    const answer = (
      result: { ready: boolean; stale?: boolean; suggestions: unknown[] },
    ) => runtime.ok(id, { query, ...result });
    if (!client || !isSuggestableQuery(query)) {
      answer({ ready: false, suggestions: [] });
      return;
    }

    const state = indexFor(client);
    if (!state) {
      answer({ ready: false, suggestions: [] });
      return;
    }
    const loaded = await state.ready;
    // A different account, a logout, or a newer query makes this answer stale.
    const isStale = () =>
      seq !== latestRequest || runtime.getClient() !== client ||
      current !== state;
    if (isStale()) {
      answer({ ready: false, stale: true, suggestions: [] });
      return;
    }
    if (!loaded) {
      answer({ ready: false, suggestions: [] });
      return;
    }

    const ranked = rankStickerSuggestions(
      query,
      state.wordToTags,
      state.tagToStickers,
      state.ownedById,
      runtime.getPackUsage(state.accountMid),
      limit ?? DEFAULT_LIMIT,
    );
    const found = await runPool(ranked, 6, async (item) => ({
      stickerId: item.stickerId,
      packageId: item.packageId,
      version: item.version,
      packName: item.packName,
      imagePath: await runtime.ensureStickerStatic(item.stickerId),
    }));
    if (isStale()) {
      answer({ ready: false, stale: true, suggestions: [] });
      return;
    }
    answer({
      ready: true,
      suggestions: found.filter((s) => !!s.imagePath),
    });
  }

  return {
    preload,
    reset,
    suggest: doSuggestStickers,
  };
}
