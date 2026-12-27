import type { Client } from "@evex/linejs";
import { createHash } from "node:crypto";
import { join } from "@std/path";
import { atomicWriteTextFile } from "./storage.ts";
import type { CachePolicy } from "./cache_policy.ts";
import { stickerPackageId } from "./sticker_import.ts";
import type { createStickerLibrary } from "./sticker_library.ts";

type Json = Record<string, unknown>;

export type OwnedStickerPackage = { id: string; version: string; name: string };

export type StickerRuntime = {
  getClient: () => Client | null;
  library: ReturnType<typeof createStickerLibrary>;
  dataDir: string;
  stickerDir: string;
  refreshCachePolicy: () => Promise<CachePolicy>;
  cachePolicy: () => CachePolicy;
  cacheUrl: (url: string, dest: string) => Promise<string | null>;
  existingImage: (path: string) => Promise<string | null>;
  sentMessagePayload: (
    sent:
      | { id?: unknown; createdTime?: unknown; contentType?: unknown }
      | null
      | undefined,
    chatMid: string,
    text: string,
  ) => Json;
  invalidateMessages: (chatMid: string) => void;
  invalidateChats: () => void;
  touchChatPreviewFromMessage: (message: Json) => void;
  ok: (id: number | string | null, result?: unknown) => void;
  fail: (id: number | string | null, error: string) => void;
  /** Injectable clock, for tests. */
  now?: () => number;
  scoring?: StickerScoringParams;
};

/** Recent keeps this many stickers per account. */
export const RECENT_LIMIT = 200;
const COUNTED_LIMIT = 5000;
const RECENT_VIEW_LIMIT = 24;

/** Weights and half-life for ordering sticker sets; injected so tests can vary them. */
export type StickerScoringParams = {
  usageWeight: number;
  recencyWeight: number;
  recencyHalfLifeMs: number;
};

export const DEFAULT_STICKER_SCORING: StickerScoringParams = {
  usageWeight: 0.5,
  recencyWeight: 0.5,
  recencyHalfLifeMs: 14 * 24 * 60 * 60 * 1000,
};

export type StickerSetStat = { id: string; count: number; lastUsedAt: number };

/**
 * Score of one set. Zero when never used. Otherwise: usage is the log-scaled
 * count relative to the busiest set, and recency halves every half-life.
 */
export function stickerSetScore(
  stat: { count: number; lastUsedAt: number },
  maxCount: number,
  now: number,
  params: StickerScoringParams = DEFAULT_STICKER_SCORING,
): number {
  if (stat.count <= 0 || maxCount <= 0) return 0;
  const usage = Math.log1p(stat.count) / Math.log1p(maxCount);
  const halfLife = Math.max(1, params.recencyHalfLifeMs);
  const recency = stat.lastUsedAt > 0
    ? Math.pow(0.5, Math.max(0, now - stat.lastUsedAt) / halfLife)
    : 0;
  return params.usageWeight * usage + params.recencyWeight * recency;
}

/**
 * Set ids, highest score first. Ties go to the more recent use, then to the
 * input order, so never-used sets keep their listing order.
 */
export function orderStickerSets(
  stats: StickerSetStat[],
  now: number,
  params: StickerScoringParams = DEFAULT_STICKER_SCORING,
): string[] {
  const maxCount = Math.max(0, ...stats.map((s) => s.count));
  return stats
    .map((stat, index) => ({
      id: stat.id,
      index,
      score: stickerSetScore(stat, maxCount, now, params),
      // Never-used sets keep their listing order, whatever a legacy list says.
      lastUsedAt: stat.count > 0 ? stat.lastUsedAt : 0,
    }))
    .sort((a, b) =>
      b.score - a.score || b.lastUsedAt - a.lastUsedAt || a.index - b.index
    )
    .map((x) => x.id);
}

export function createStickerService(runtime: StickerRuntime) {
  const {
    dataDir,
    stickerDir,
    refreshCachePolicy,
    cachePolicy,
    cacheUrl,
    existingImage,
    sentMessagePayload,
    invalidateMessages,
    invalidateChats,
    touchChatPreviewFromMessage,
    ok,
    fail,
  } = runtime;

  function stickerUrls(stkId: string): string[] {
    return [
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/android/sticker.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/iPhone/sticker@2x.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/ANDROID/sticker.png`,
    ];
  }

  /** APNG animated stickers (mobile plays these; static PNG is the fallback). */
  function stickerAnimationUrls(stkId: string): string[] {
    return [
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/android/sticker_animation.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/ANDROID/sticker_animation.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/sticker/${stkId}/iPhone/sticker_animation@2x.png`,
    ];
  }

  type StickerEntry = {
    stickerId: string;
    packageId: string;
    version?: string;
    at: number;
  };
  type PackUse = { packageId: string; count: number; lastAt: number };
  type AccountState = {
    /** Newest first by the message's own time. */
    recent: StickerEntry[];
    usage: PackUse[];
    /** Message ids already counted, so a message seen again is not counted twice. */
    counted: Set<string>;
  };

  const stickerIndexPath = join(dataDir, "stickers-index.json");
  const accounts = new Map<string, AccountState>();
  /** Recent list from before lists were kept per account; the first account to use it adopts it. */
  let legacyRecent: StickerEntry[] | null = null;
  let legacyClaimed = false;
  let indexWrite = Promise.resolve();
  const clock = () => runtime.now?.() ?? Date.now();
  const scoring = runtime.scoring ?? DEFAULT_STICKER_SCORING;

  function parseEntries(value: unknown): StickerEntry[] {
    if (!Array.isArray(value)) return [];
    return value
      .filter((x) => x && x.stickerId && x.packageId)
      .slice(0, RECENT_LIMIT)
      .map((x) => ({
        stickerId: String(x.stickerId),
        packageId: String(x.packageId),
        version: x.version ? String(x.version) : undefined,
        at: Number(x.at ?? 0) || 0,
      }))
      .sort((a, b) => b.at - a.at);
  }

  function parseUsage(value: unknown): PackUse[] {
    if (!Array.isArray(value)) return [];
    return value
      .filter((pack) =>
        typeof pack?.packageId === "string" &&
        Number.isSafeInteger(pack.count) && pack.count > 0
      )
      .map((pack) => ({
        packageId: String(pack.packageId),
        count: Number(pack.count),
        lastAt: Number(pack.lastAt ?? 0) || 0,
      }));
  }

  async function loadStickerIndex() {
    accounts.clear();
    legacyRecent = null;
    try {
      const raw = JSON.parse(await Deno.readTextFile(stickerIndexPath));
      if (raw?.version === 2) {
        for (const [mid, state] of Object.entries(raw.accounts ?? {})) {
          if (!mid || !state || typeof state !== "object") continue;
          const s = state as Json;
          accounts.set(mid, {
            recent: parseEntries(s.recent),
            usage: parseUsage(s.usage),
            counted: new Set(
              Array.isArray(s.counted)
                ? s.counted.map(String).slice(-COUNTED_LIMIT)
                : [],
            ),
          });
        }
        const pending = parseEntries(raw.legacyRecent);
        legacyRecent = pending.length ? pending : null;
      } else {
        // Version 1: one global Recent list (older still: a bare array) and
        // per-account send counts with no timestamps.
        const recent = parseEntries(Array.isArray(raw) ? raw : raw?.recent);
        legacyRecent = recent.length ? recent : null;
        for (const [mid, packs] of Object.entries(raw?.packUsage ?? {})) {
          if (!mid || !Array.isArray(packs)) continue;
          accounts.set(mid, {
            recent: [],
            usage: parseUsage(packs),
            counted: new Set(),
          });
        }
      }
    } catch { /* missing or unreadable index */ }
  }

  function saveStickerIndex(): Promise<void> {
    const snapshot = JSON.stringify({
      version: 2,
      accounts: Object.fromEntries(
        [...accounts].map(([mid, s]) => [
          mid,
          { recent: s.recent, usage: s.usage, counted: [...s.counted] },
        ]),
      ),
      legacyRecent: legacyRecent ?? [],
    });
    // Concurrent sends must commit their snapshots in order.
    indexWrite = indexWrite.then(async () => {
      try {
        await atomicWriteTextFile(stickerIndexPath, snapshot);
      } catch (e) {
        console.error("[stickers-index]", e);
      }
    });
    return indexWrite;
  }

  function emptyAccount(): AccountState {
    return { recent: [], usage: [], counted: new Set() };
  }

  function account(mid: string): AccountState {
    if (!mid) return emptyAccount();
    let state = accounts.get(mid);
    if (!state) {
      state = emptyAccount();
      accounts.set(mid, state);
    }
    if (legacyRecent) {
      for (const entry of [...legacyRecent].reverse()) {
        state.recent = insertRecent(state.recent, entry);
      }
      legacyRecent = null;
      legacyClaimed = true;
    }
    return state;
  }

  /** Put one use into a Recent list: one row per sticker, placed by its time. */
  function insertRecent(
    recent: StickerEntry[],
    entry: StickerEntry,
  ): StickerEntry[] {
    const key = `${entry.packageId}:${entry.stickerId}`;
    const prev = recent.find((e) => `${e.packageId}:${e.stickerId}` === key);
    const at = Math.max(entry.at, prev?.at ?? 0);
    const rest = recent.filter((e) => e !== prev);
    let index = rest.findIndex((e) => e.at <= at);
    if (index < 0) index = rest.length;
    rest.splice(index, 0, {
      stickerId: entry.stickerId,
      packageId: entry.packageId,
      version: entry.version || prev?.version || undefined,
      at,
    });
    if (rest.length > RECENT_LIMIT) rest.length = RECENT_LIMIT;
    return rest;
  }

  /**
   * Count one sticker message sent by this account. Keyed by the LINE message
   * id, so an echo of our own send, a history reload, or a second device all
   * count once. `at` is the message's own time.
   */
  function recordUse(
    accountMid: string,
    use: {
      messageId?: string;
      stickerId: string;
      packageId: string;
      version?: string;
      at: number;
    },
  ): boolean {
    if (!accountMid || !use.stickerId || !use.packageId) return false;
    const state = account(accountMid);
    if (use.messageId) {
      if (state.counted.has(use.messageId)) return false;
      state.counted.add(use.messageId);
      if (state.counted.size > COUNTED_LIMIT) {
        state.counted.delete(state.counted.values().next().value!);
      }
    }
    state.recent = insertRecent(state.recent, {
      stickerId: use.stickerId,
      packageId: use.packageId,
      version: use.version,
      at: use.at,
    });
    const usage = state.usage.find((p) => p.packageId === use.packageId);
    if (usage) {
      usage.count += 1;
      usage.lastAt = Math.max(usage.lastAt, use.at);
    } else {
      state.usage.push({ packageId: use.packageId, count: 1, lastAt: use.at });
    }
    return true;
  }

  function commitUse(
    accountMid: string,
    use: Parameters<typeof recordUse>[1],
  ): Promise<void> {
    return recordUse(accountMid, use) ? saveStickerIndex() : Promise.resolve();
  }

  /**
   * Live and loaded messages: this account's own STICKER messages, whichever
   * device sent them. Other people's messages are ignored.
   */
  function observeMessages(
    accountMid: string,
    messages: Json[],
  ): Promise<void> {
    if (!accountMid) return Promise.resolve();
    let changed = false;
    for (const m of messages) {
      if (String(m?.contentType ?? "").toUpperCase() !== "STICKER") continue;
      if (String(m.from ?? "") !== accountMid) continue;
      const id = String(m.id ?? "");
      const at = Number(m.createdTime);
      if (!id || !Number.isFinite(at) || at <= 0) continue;
      changed = recordUse(accountMid, {
        messageId: id,
        stickerId: String(m.stickerId ?? ""),
        packageId: String(m.stickerPackageId ?? ""),
        at,
      }) || changed;
    }
    return changed ? saveStickerIndex() : Promise.resolve();
  }

  /**
   * A library image sent as media. `optionKey` is the library's
   * `accountHash/packId/itemId`; another account's key is ignored.
   */
  function recordLibrarySend(
    accountMid: string,
    optionKey: string,
    messageId: string,
  ): Promise<void> {
    const [owner, packageId, stickerId] = optionKey.split("/");
    if (owner !== createHash("sha256").update(accountMid).digest("hex")) {
      return Promise.resolve();
    }
    return commitUse(accountMid, {
      messageId,
      stickerId,
      packageId,
      at: clock(),
    });
  }

  function forgetSticker(
    accountMid: string,
    stickerId: string,
    packageId?: string,
  ) {
    const state = account(accountMid);
    state.recent = state.recent.filter((s) =>
      !(s.stickerId === stickerId && (!packageId || s.packageId === packageId))
    );
    return saveStickerIndex();
  }

  function usageCount(state: AccountState, packageId: string): number {
    return state.usage.find((p) => p.packageId === packageId)?.count ?? 0;
  }

  /** Last use of a set: the usage record, or else its newest Recent entry. */
  function lastUsedAt(state: AccountState, packageId: string): number {
    let last = state.usage.find((p) => p.packageId === packageId)?.lastAt ?? 0;
    for (const e of state.recent) {
      if (e.packageId === packageId && e.at > last) last = e.at;
    }
    return last;
  }

  type OwnedPackage = OwnedStickerPackage;
  let ownedPackagesCache: {
    client: Client;
    at: number;
    packages: OwnedPackage[];
  } | null = null;

  let ownedUnavailable = false;

  async function fetchOwnedPackages(): Promise<OwnedPackage[]> {
    const check = runtime.library.guard();
    const client = runtime.getClient();
    if (!client) return [];
    await refreshCachePolicy();
    check();
    if (
      ownedPackagesCache && ownedPackagesCache.client === client &&
      Date.now() - ownedPackagesCache.at < cachePolicy().ownedPack
    ) {
      return ownedPackagesCache.packages;
    }
    try {
      const { ShopService } = await import("@linegtk/shop");
      const shop = new ShopService(client.base as never);
      const packages: OwnedPackage[] = [];
      const seen = new Set<string>();
      let offset = 0;
      while (true) {
        const res = await shop.getOwnedProductSummaries({
          shopId: "stickershop",
          offset,
          limit: 80,
          locale: Deno.env.get("LINE_GTK_LANG") === "ja"
            ? { language: "ja", country: "JP" }
            : { language: "en", country: "TH" },
        } as never) as Record<string, unknown>;
        if (runtime.getClient() !== client) {
          throw new Error("sticker_library_session_changed");
        }
        check();
        const list = (res.productList ?? res["1"] ?? []) as Record<
          string,
          unknown
        >[];
        let added = 0;
        for (const p of list) {
          const id = stickerPackageId(String(p.id ?? p["1"] ?? ""));
          if (!id || seen.has(id)) continue;
          seen.add(id);
          added++;
          packages.push({
            id,
            version: String(p.latestVersion ?? p["21"] ?? "1"),
            name: String(p.name ?? p["11"] ?? id),
          });
        }
        const total = Number(res.totalSize ?? res["3"]);
        offset += list.length;
        if (
          !list.length || (Number.isFinite(total) && offset >= total) ||
          (!Number.isFinite(total) && list.length < 80)
        ) break;
        if (!added) throw new Error("sticker_owned_pagination_stalled");
      }
      ownedUnavailable = false;
      ownedPackagesCache = { client, at: Date.now(), packages };
      return packages;
    } catch (e) {
      check();
      ownedUnavailable = true;
      console.error("[owned stickers]", e);
      return ownedPackagesCache?.client === client
        ? ownedPackagesCache.packages
        : [];
    }
  }

  async function stickersForOwnedPackage(
    pkg: OwnedPackage,
    limit = 40,
  ): Promise<{
    name: string;
    version: string;
    stickers: StickerEntry[];
  }> {
    try {
      const url =
        `https://stickershop.line-scdn.net/stickershop/v1/product/${pkg.id}/android/productInfo.meta`;
      const r = await fetch(url);
      if (!r.ok) {
        return { name: pkg.name || pkg.id, version: pkg.version, stickers: [] };
      }
      const meta = await r.json() as {
        stickers?: { id?: number | string }[];
        title?: Record<string, string> | string;
        version?: number | string;
      };
      const lang = (Deno.env.get("LINE_GTK_LANG") || "th").toLowerCase();
      const preferEn = lang === "en" || lang === "eng";
      const preferJa = lang === "ja" || lang === "ja-jp" || lang === "ja_jp";
      let name = pkg.name || pkg.id;
      if (typeof meta.title === "string" && meta.title.trim()) {
        name = meta.title.trim();
      } else if (meta.title && typeof meta.title === "object") {
        name = String(
          (preferJa
            ? meta.title.ja
            : preferEn
            ? meta.title.en
            : meta.title.th || meta.title.en || meta.title.ja) ||
            meta.title.en ||
            meta.title.ja ||
            name,
        );
      }
      const version = String(meta.version ?? pkg.version ?? "1");
      const stickers = (Array.isArray(meta.stickers) ? meta.stickers : [])
        .slice(0, limit)
        .map((s) => ({
          stickerId: String(s.id ?? ""),
          packageId: pkg.id,
          version,
          at: 0,
        }))
        .filter((s) => stickerPackageId(s.stickerId) === s.stickerId);
      return { name, version, stickers };
    } catch (e) {
      console.error("[sticker pack meta]", pkg.id, e);
      return { name: pkg.name || pkg.id, version: pkg.version, stickers: [] };
    }
  }

  function packIconUrls(packageId: string): string[] {
    return [
      `https://stickershop.line-scdn.net/stickershop/v1/product/${packageId}/android/main.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/product/${packageId}/ANDROID/main.png`,
      `https://stickershop.line-scdn.net/stickershop/v1/product/${packageId}/android/tab_on.png`,
    ];
  }

  async function ensurePackIcon(packageId: string): Promise<string | null> {
    const dest = join(stickerDir, `pack-${packageId}.png`);
    const existing = await existingImage(dest);
    if (existing) return existing;
    for (const url of packIconUrls(packageId)) {
      const path = await cacheUrl(url, dest);
      if (path) return path;
    }
    return null;
  }

  async function ensureStickerAnimation(
    stickerId: string,
  ): Promise<string | null> {
    await refreshCachePolicy();
    const animDest = join(stickerDir, `${stickerId}.anim.png`);
    const missDest = join(stickerDir, `${stickerId}.anim.miss`);
    const hit = await existingImage(animDest);
    if (hit) return hit;
    try {
      const st = await Deno.stat(missDest);
      const missTtl = cachePolicy().animMiss;
      const age = Date.now() - Number(st.mtime?.getTime?.() ?? 0);
      if (missTtl === 0 || age < missTtl) {
        return null;
      }
      await Deno.remove(missDest);
    } catch {
      /* not marked missing yet */
    }
    for (const url of stickerAnimationUrls(stickerId)) {
      const path = await cacheUrl(url, animDest);
      if (path) return path;
    }
    try {
      await atomicWriteTextFile(missDest, "");
    } catch (error) {
      console.error("[sticker-animation-miss-cache]", error);
    }
    return null;
  }

  async function ensureStickerStatic(
    stickerId: string,
  ): Promise<string | null> {
    const dest = join(stickerDir, `${stickerId}.png`);
    const existing = await existingImage(dest);
    if (existing) return existing;
    for (const url of stickerUrls(stickerId)) {
      const path = await cacheUrl(url, dest);
      if (path) return path;
    }
    return null;
  }

  /** Prefer APNG when the pack is animated; otherwise static PNG. */
  async function ensureStickerImage(stickerId: string): Promise<string | null> {
    const anim = await ensureStickerAnimation(stickerId);
    if (anim) return anim;
    return await ensureStickerStatic(stickerId);
  }

  async function doListStickers(
    id: number | string | null,
    importPack?: string,
  ) {
    const client = runtime.getClient();
    if (!client) {
      fail(id, "not_logged_in");
      return;
    }
    const check = runtime.library.guard();
    const library = importPack !== undefined
      ? await runtime.library.importStore(String(id), importPack)
      : await runtime.library.list();
    const ownedPkgs = [...await fetchOwnedPackages()];
    const ownedPkgIds = new Set(ownedPkgs.map((p) => p.id));
    const versionByPkg = new Map(ownedPkgs.map((p) => [p.id, p.version]));
    const state = account(String(library.accountMid ?? ""));

    // Personal and owned sets share one list ordered by usage. Sets that have
    // never been used keep this listing order.
    type SetSource = { id: string; pack?: Json; owned?: OwnedPackage };
    const sets: SetSource[] = [
      ...(library.packs as unknown as Json[]).map((pack) => ({
        id: String(pack.id),
        pack,
      })),
      ...ownedPkgs.map((owned) => ({ id: owned.id, owned })),
    ];
    const orderedIndexes = orderStickerSets(
      sets.map((set, index) => ({
        id: String(index),
        count: usageCount(state, set.id),
        lastUsedAt: lastUsedAt(state, set.id),
      })),
      clock(),
      scoring,
    ).map(Number);

    // Recent is ordered purely by time; it lists owned packs and the images
    // still in the library.
    const libraryItems = new Map(
      (library.packs as unknown as Json[]).flatMap((pack) =>
        ((pack.stickers as Json[]) ?? []).map((
          item,
        ) => [`${item.packageId}:${item.stickerId}`, item] as const)
      ),
    );
    const recentEntries: StickerEntry[] = [];
    for (const s of state.recent) {
      if (
        !ownedPkgIds.has(s.packageId) &&
        !libraryItems.get(`${s.packageId}:${s.stickerId}`)?.imagePath
      ) continue;
      recentEntries.push({
        ...s,
        version: s.version || versionByPkg.get(s.packageId),
      });
      if (recentEntries.length >= RECENT_VIEW_LIMIT) break;
    }

    const packs: Json[] = [];
    if (recentEntries.length) {
      const stickers: Json[] = [];
      for (const s of recentEntries) {
        const item = libraryItems.get(`${s.packageId}:${s.stickerId}`);
        if (item) {
          stickers.push(item);
          continue;
        }
        stickers.push({
          stickerId: s.stickerId,
          packageId: s.packageId,
          version: s.version ?? null,
          imagePath: await ensureStickerStatic(s.stickerId),
        });
      }
      packs.push({
        id: "__recent__",
        name: "Recent",
        version: null,
        iconPath: stickers[0]?.imagePath ?? null,
        recent: true,
        stickers,
      });
    }

    // Owned collections only list; each grid is fetched when selected.
    const ownedAt = orderedIndexes.filter((i) => sets[i].owned);
    const icons = await Promise.all(
      ownedAt.map((i) => ensurePackIcon(sets[i].owned!.id).catch(() => null)),
    );
    const iconAt = new Map(ownedAt.map((setIndex, n) => [setIndex, icons[n]]));
    for (const index of orderedIndexes) {
      const set = sets[index];
      if (set.pack) {
        packs.push(set.pack);
      } else if (set.owned) {
        packs.push({
          id: set.owned.id,
          name: set.owned.name || set.owned.id,
          version: set.owned.version,
          iconPath: iconAt.get(index) ?? null,
          lazy: true,
          stickers: [],
        });
      }
    }
    if (runtime.getClient() !== client) {
      throw new Error("sticker_library_session_changed");
    }

    if (legacyClaimed) {
      legacyClaimed = false;
      await saveStickerIndex();
    }
    check();
    ok(id, {
      ...library,
      packs,
      // Keep flat list for older UI paths (unused once chooser migrates).
      stickers: packs.flatMap((p) =>
        ((p.stickers as Json[]) ?? []).map((s) => ({
          ...s,
          recent: p.id === "__recent__",
        }))
      ),
      ownedPackages: ownedPkgs.length,
      ownedUnavailable,
    });
  }

  async function ownedPack(id: number | string | null, packageId: string) {
    const check = runtime.library.guard();
    const client = runtime.getClient();
    const pkg = (await fetchOwnedPackages()).find((p) => p.id === packageId);
    if (!pkg) {
      fail(id, "sticker_not_owned");
      return;
    }
    const detail = await stickersForOwnedPackage(pkg, 2000);
    if (!detail.stickers.length) {
      fail(id, "sticker_import_unavailable");
      return;
    }
    const stickers = [];
    for (let offset = 0; offset < detail.stickers.length; offset += 3) {
      stickers.push(
        ...await Promise.all(
          detail.stickers.slice(offset, offset + 3).map(async (s) => ({
            ...s,
            imagePath: await ensureStickerStatic(s.stickerId),
          })),
        ),
      );
      if (runtime.getClient() !== client) {
        throw new Error("sticker_library_session_changed");
      }
    }
    const iconPath = await ensurePackIcon(packageId);
    check();
    ok(id, {
      id: packageId,
      name: detail.name,
      stickers,
      iconPath,
    });
  }

  async function doSendSticker(
    id: number | string | null,
    chatMid: string,
    stickerId: string,
    packageId: string,
    version?: string,
  ) {
    const client = runtime.getClient();
    if (!client) {
      fail(id, "not_logged_in");
      return;
    }
    if (!chatMid || !stickerId || !packageId) {
      fail(id, "missing_sticker");
      return;
    }
    const accountMid = client.base.profile?.mid ?? "";

    // Prefer version from owned-pack cache when caller omitted it.
    let stkVer = version?.trim() || "";
    if (!stkVer) {
      const owned = await fetchOwnedPackages();
      stkVer = owned.find((p) => p.id === packageId)?.version || "1";
    }

    const meta: Record<string, string> = {
      STKID: stickerId,
      STKPKGID: packageId,
      STKVER: stkVer,
    };

    let sent:
      | { id?: unknown; createdTime?: unknown; contentType?: unknown }
      | null = null;
    try {
      // Stickers are sent as contentType+metadata (not E2EE text chunks).
      sent = await client.base.talk.sendMessage({
        to: chatMid,
        contentType: "STICKER",
        contentMetadata: meta,
        e2ee: false,
      }) as unknown as typeof sent;
    } catch (e1) {
      try {
        sent = await client.base.talk.sendMessage({
          to: chatMid,
          contentType: "STICKER",
          contentMetadata: meta,
        }) as unknown as typeof sent;
      } catch (e2) {
        const raw = e2 instanceof Error
          ? e2.message
          : e1 instanceof Error
          ? e1.message
          : String(e1);
        if (
          raw.includes("USER_NOT_STICKER_OWNER") || raw.includes("not owned")
        ) {
          ownedPackagesCache = null;
          await forgetSticker(accountMid, stickerId, packageId);
          fail(id, "sticker_not_owned");
          return;
        }
        fail(id, raw);
        return;
      }
    }

    const sentMessage = sent as {
      id?: unknown;
      createdTime?: unknown;
    } | null;
    const sentAt = Number(sentMessage?.createdTime);
    await commitUse(accountMid, {
      messageId: sentMessage?.id != null ? String(sentMessage.id) : undefined,
      stickerId,
      packageId,
      version: stkVer,
      at: Number.isFinite(sentAt) && sentAt > 0 ? sentAt : clock(),
    });
    const imagePath = await ensureStickerImage(stickerId);
    invalidateMessages(chatMid);
    invalidateChats();
    const message = {
      ...sentMessagePayload(sent, chatMid, "[Sticker]"),
      contentType: "STICKER",
      stickerId,
      stickerPackageId: packageId,
      imagePath,
      imageUrl: stickerUrls(stickerId)[0],
      needsMedia: !imagePath,
    };
    touchChatPreviewFromMessage(message);
    ok(id, { message });
  }

  return {
    loadIndex: loadStickerIndex,
    ensureAnimation: ensureStickerAnimation,
    ensureStatic: ensureStickerStatic,
    ensureImage: ensureStickerImage,
    animationUrl: (stickerId: string) => stickerAnimationUrls(stickerId)[0],
    list: doListStickers,
    ownedPack,
    send: doSendSticker,
    getOwnedPackages: fetchOwnedPackages,
    /** Successful sends per owned pack for one account, keyed by package id. */
    getPackUsage: (accountMid: string): ReadonlyMap<string, number> =>
      new Map(
        (accounts.get(accountMid)?.usage ?? []).map((pack) => [
          pack.packageId,
          pack.count,
        ]),
      ),
    observeMessages,
    recordLibrarySend,
    resetOwnedCache: () => {
      ownedPackagesCache = null;
    },
  };
}
