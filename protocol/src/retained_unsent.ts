import { Buffer } from "node:buffer";
import { join } from "@std/path";
import { openBytes, openCache, sealBytes, sealCache } from "./cache_crypto.ts";
import { replyMessageId } from "./replies.ts";
import { atomicWriteTextFile } from "./storage.ts";

type Json = Record<string, unknown>;
/** `photoBytes` is the size of the kept photo; text entries have none. */
type Entry = { chatMid: string; message: Json; photoBytes?: number };
type Data = { version: number; accountMid: string; messages: Entry[] };
type Runtime = {
  dataDir: string;
  /** The live "keep received unsent messages" setting. Off means no retention. */
  enabled: () => boolean;
  selfMid: () => string;
  /** Same key as the message cache; null stores plaintext, as the cache does. */
  cacheKey: Buffer | null;
  normType: (value: unknown) => string;
  peekDisk: (
    account: string,
    chat: string,
    id: string,
  ) => Promise<Json | undefined>;
  /** The already downloaded file of a photo message; absent means never kept. */
  peekPhoto?: (id: string) => Promise<string | null>;
};

const MAX_BYTES = 8 * 1024 * 1024;
const MAX_MESSAGES = 1000;
const MAX_OBSERVED = 2000;
const MAX_OBSERVED_BYTES = 8 * 1024 * 1024;
const MAX_MESSAGE_BYTES = 64 * 1024;
const MAX_PHOTO_BYTES = 20 * 1024 * 1024;
const MAX_PHOTO_TOTAL_BYTES = 256 * 1024 * 1024;
const TEXT_TYPES = ["NONE", "TEXT"];
const PHOTO_TYPE = "IMAGE";
/** Decrypted copies for the UI to draw; safe to delete at any time. */
const VIEW_DIR = "retained-unsent-view";
const accountId = (value: string) => /^u[a-zA-Z0-9_-]{1,128}$/.test(value);
const chatId = (value: string) => /^[ucr][a-zA-Z0-9_-]{1,128}$/.test(value);
const STORE_NAME = /^retained-unsent-u[a-zA-Z0-9_-]{1,128}\.json$/;
const PHOTO_DIR = /^retained-unsent-photos-u[a-zA-Z0-9_-]{1,128}$/;
const encoder = new TextEncoder();

function imageExtension(data: Uint8Array): string | null {
  const starts = (...head: number[]) =>
    head.every((byte, index) => data[index] === byte);
  if (starts(0xff, 0xd8, 0xff)) return "jpg";
  if (starts(0x89, 0x50, 0x4e, 0x47)) return "png";
  if (starts(0x47, 0x49, 0x46)) return "gif";
  return starts(0x52, 0x49, 0x46, 0x46) && data[8] === 0x57 && data[9] === 0x45
    ? "webp"
    : null;
}

async function removeTree(path: string) {
  try {
    await Deno.remove(path, { recursive: true });
  } catch (error) {
    if (!(error instanceof Deno.errors.NotFound)) throw error;
  }
}

/**
 * Only plain text and photos received from another account qualify. Videos,
 * voice messages, files, stickers, calls and chat events are never retained.
 */
function retainable(
  message: Json,
  account: string,
  chat: string,
  normType: (value: unknown) => string,
): boolean {
  const from = String(message.from ?? "");
  const to = String(message.to ?? "");
  return accountId(account) && chatId(chat) && accountId(from) &&
    from !== account &&
    message.mine === false &&
    !!replyMessageId(message.id) &&
    typeof message.text === "string" &&
    (message.text.length > 0 || normType(message.contentType) === PHOTO_TYPE) &&
    Number.isFinite(Number(message.createdTime)) &&
    Number(message.createdTime) > 0 &&
    message.decryptionFailed !== true &&
    !message.chatEvent &&
    !message.unsentRetained &&
    [...TEXT_TYPES, PHOTO_TYPE].includes(normType(message.contentType)) &&
    (/^[cr]/.test(chat) ? to === chat : from === chat && to === account);
}

/** Only the text and identifiers are kept; the quoted text is looked up again. */
function snapshot(message: Json, normType: (value: unknown) => string): Json {
  const quote = message.replyTo && typeof message.replyTo === "object"
    ? replyMessageId((message.replyTo as Json).messageId)
    : null;
  return {
    id: String(message.id),
    from: String(message.from),
    to: String(message.to),
    mine: false,
    text: String(message.text),
    createdTime: Number(message.createdTime),
    contentType: normType(message.contentType),
    replyTo: quote ? { messageId: quote } : null,
  };
}

function bytes(value: unknown): number {
  return encoder.encode(JSON.stringify(value)).length;
}

export function createRetainedUnsent(runtime: Runtime) {
  const loaded = new Map<string, Promise<Data>>();
  const observed = new Map<string, { message: Json; bytes: number }>();
  let observedBytes = 0;
  let owner = "";
  let writes: Promise<unknown> = Promise.resolve();
  const fileName = (account: string) => `retained-unsent-${account}.json`;
  const path = (account: string) => join(runtime.dataDir, fileName(account));
  const photoDir = (account: string) =>
    join(runtime.dataDir, `retained-unsent-photos-${account}`);
  const photoName = (chat: string, id: unknown) => `${chat}-${id}`;
  const photoPath = (account: string, chat: string, id: unknown) =>
    join(photoDir(account), `${photoName(chat, id)}.bin`);
  const isPhoto = (message: Json) =>
    runtime.normType(message.contentType) === PHOTO_TYPE;
  const enabled = () => runtime.enabled();
  const isText = (message: Json, account: string, chat: string) =>
    retainable(message, account, chat, runtime.normType);

  /** Run after earlier reads and writes, so a clear is never undone by one. */
  function serial<T>(work: () => Promise<T>): Promise<T> {
    const task = writes.catch(() => {}).then(work);
    writes = task;
    return task;
  }

  /** Drop what was observed when the signed-in account changes. */
  function sync() {
    const account = runtime.selfMid();
    if (owner !== account) {
      owner = account;
      observed.clear();
      observedBytes = 0;
    }
    return account;
  }

  function forgetObserved() {
    observed.clear();
    observedBytes = 0;
  }

  async function load(account: string): Promise<Data> {
    if (!accountId(account)) throw new Error("retained_unsent_invalid_account");
    let task = loaded.get(account);
    if (!task) {
      task = (async () => {
        try {
          const file = path(account);
          if ((await Deno.stat(file)).size > MAX_BYTES) {
            throw new Error("retained_unsent_too_large");
          }
          const raw = openCache(
            await Deno.readFile(file),
            runtime.cacheKey,
            fileName(account),
          );
          const data = JSON.parse(raw) as Data;
          const seen = new Set<string>();
          if (
            data.version !== 1 || data.accountMid !== account ||
            !Array.isArray(data.messages) ||
            data.messages.length > MAX_MESSAGES ||
            data.messages.some((entry) => {
              if (
                !entry || !entry.message || typeof entry.message !== "object" ||
                typeof entry.chatMid !== "string" ||
                !isText(entry.message, account, entry.chatMid)
              ) return true;
              const key = `${entry.chatMid}:${entry.message.id}`;
              if (seen.has(key)) return true;
              seen.add(key);
              return false;
            })
          ) throw new Error("retained_unsent_invalid_store");
          return data;
        } catch (error) {
          if (error instanceof Deno.errors.NotFound) {
            return { version: 1, accountMid: account, messages: [] };
          }
          throw error;
        }
      })();
      loaded.set(account, task);
      // A broken file is not replaced; the next call reports it again.
      task.catch(() => loaded.delete(account));
    }
    return await task;
  }

  async function store(account: string, data: Data) {
    const name = fileName(account);
    await atomicWriteTextFile(
      join(runtime.dataDir, name),
      sealCache(JSON.stringify(data), runtime.cacheKey, name),
    );
  }

  /** Remember received text seen on screen or live, so a later unsend can keep it. */
  function observe(chat: string | undefined, messages: Json[]) {
    if (!enabled()) {
      forgetObserved();
      return;
    }
    const account = sync();
    if (!accountId(account)) return;
    for (const message of messages) {
      const mid = chat ??
        (/^[cr]/.test(String(message.to))
          ? String(message.to)
          : String(message.from));
      if (!isText(message, account, mid) || message.unsentRetained === true) {
        continue;
      }
      const copy = snapshot(message, runtime.normType);
      const size = bytes(copy);
      if (size > MAX_MESSAGE_BYTES) continue;
      const key = `${mid}:${message.id}`;
      observedBytes -= observed.get(key)?.bytes ?? 0;
      observed.delete(key);
      observed.set(key, { message: copy, bytes: size });
      observedBytes += size;
      while (
        observed.size > MAX_OBSERVED || observedBytes > MAX_OBSERVED_BYTES
      ) {
        const first = observed.keys().next().value!;
        observedBytes -= observed.get(first)!.bytes;
        observed.delete(first);
      }
    }
  }

  /**
   * Keep the received text or photo of an unsent message. Returns the visible
   * copy, or undefined when nothing qualifies (own messages, other media,
   * unknown content). The log says why, without any message content.
   */
  function capture(
    account: string,
    chat: string,
    id: string,
    options?: { fallback?: Json; quietIfMissing?: boolean },
  ): Promise<Json | undefined> {
    return serial(async () => {
      if (
        !enabled() || sync() !== account || !chatId(chat) || !replyMessageId(id)
      ) {
        return;
      }
      const skip = (reason: string) => {
        console.error(`[retained-unsent] not kept id=${id}: ${reason}`);
        return undefined;
      };
      const data = await load(account);
      const previous = data.messages.find((entry) =>
        entry.chatMid === chat && String(entry.message.id) === id
      );
      if (previous) return await visible(previous, account);
      const message = observed.get(`${chat}:${id}`)?.message ??
        await runtime.peekDisk(account, chat, id) ??
        options?.fallback;
      if (!enabled() || runtime.selfMid() !== account) return;
      if (!message || String(message.id) !== id) {
        return options?.quietIfMissing
          ? undefined
          : skip("message was never received here");
      }
      if (!isText(message, account, chat)) {
        return skip(
          message.mine === true || message.from === account
            ? "own message"
            : `unsupported content type=${
              runtime.normType(message.contentType)
            }`,
        );
      }
      const copy = snapshot(message, runtime.normType);
      if (bytes(copy) > MAX_MESSAGE_BYTES) return skip("text too large");
      const entry: Entry = { chatMid: chat, message: copy };
      if (isPhoto(copy)) {
        const source = await runtime.peekPhoto?.(id);
        if (!source) return skip("photo was not downloaded yet");
        const size = (await Deno.stat(source)).size;
        if (size > MAX_PHOTO_BYTES) return skip("photo too large");
        const photo = await Deno.readFile(source);
        if (!imageExtension(photo)) return skip("photo file is not an image");
        if (!enabled() || runtime.selfMid() !== account) return;
        const name = photoName(chat, id);
        await atomicWriteTextFile(
          photoPath(account, chat, id),
          sealBytes(photo, runtime.cacheKey, name),
        );
        entry.photoBytes = photo.length;
      }
      const messages = [...data.messages, entry];
      const dropped = messages.splice(
        0,
        Math.max(0, messages.length - MAX_MESSAGES),
      );
      let photoTotal = messages.reduce(
        (sum, item) => sum + (item.photoBytes ?? 0),
        0,
      );
      while (photoTotal > MAX_PHOTO_TOTAL_BYTES) {
        const index = messages.findIndex((item) => item.photoBytes);
        photoTotal -= messages[index].photoBytes!;
        dropped.push(...messages.splice(index, 1));
      }
      const next: Data = { version: 1, accountMid: account, messages };
      while (bytes(next) > MAX_BYTES) dropped.push(next.messages.shift()!);
      await store(account, next);
      loaded.set(account, Promise.resolve(next));
      await removePhotos(account, dropped);
      return await visible(entry, account);
    });
  }

  async function removePhotos(account: string, entries: Entry[]) {
    for (const { chatMid, message } of entries) {
      if (!isPhoto(message)) continue;
      await removeTree(photoPath(account, chatMid, message.id));
    }
  }

  /** The decrypted file the UI draws, created again whenever it is missing. */
  async function view(account: string, chat: string, id: unknown) {
    const name = photoName(chat, id);
    const photo = openBytes(
      await Deno.readFile(photoPath(account, chat, id)),
      runtime.cacheKey,
      name,
    );
    const extension = imageExtension(photo);
    if (!extension) throw new Error("retained_unsent_invalid_photo");
    // ".full." tells the viewer this is the best copy there is.
    const path = join(
      runtime.dataDir,
      VIEW_DIR,
      account,
      `${name}.full.${extension}`,
    );
    try {
      if ((await Deno.stat(path)).size === photo.length) return path;
    } catch (error) {
      if (!(error instanceof Deno.errors.NotFound)) throw error;
    }
    await atomicWriteTextFile(path, photo);
    return path;
  }

  /** Undefined when a kept photo can no longer be read. */
  async function visible(
    { chatMid, message }: Entry,
    account: string,
  ): Promise<Json | undefined> {
    const copy: Json = {
      ...structuredClone(message),
      unsentRetained: true,
      unsentAccountMid: account,
      needsMedia: false,
    };
    if (!isPhoto(message)) return copy;
    try {
      const path = await view(account, chatMid, message.id);
      return { ...copy, imagePath: path, filePath: path };
    } catch {
      console.error(
        `[retained-unsent] kept photo is unreadable id=${message.id}`,
      );
      return undefined;
    }
  }

  async function find(account: string, chat: string, id: string) {
    if (!enabled()) return undefined;
    try {
      const data = await load(account);
      return data.messages.find((entry) =>
        entry.chatMid === chat && String(entry.message.id) === id
      );
    } catch {
      console.error(
        "[retained-unsent] 保存済みの受信内容を読み込めませんでした。",
      );
      return undefined;
    }
  }

  function get(
    account: string,
    chat: string,
    id: string,
  ): Promise<Json | undefined> {
    return serial(async () => {
      const entry = await find(account, chat, id);
      return entry ? await visible(entry, account) : undefined;
    });
  }

  /** True when this message is a kept copy, so it cannot be replied to or reacted to. */
  async function has(account: string, chat: string, id: string) {
    return (await find(account, chat, id)) !== undefined;
  }

  /** Put kept copies into a batch of history for the same chat and account. */
  function merge(
    account: string,
    chat: string,
    messages: Json[],
    latest: boolean,
  ): Promise<Json[]> {
    if (!enabled() || !accountId(account)) return Promise.resolve(messages);
    return serial(() => mergeNow(account, chat, messages, latest));
  }

  async function mergeNow(
    account: string,
    chat: string,
    messages: Json[],
    latest: boolean,
  ): Promise<Json[]> {
    try {
      const data = await load(account);
      const times = messages.map((m) => Number(m.createdTime)).filter((n) =>
        Number.isFinite(n) && n > 0
      );
      if (!latest && !times.length) return messages;
      const lower = times.length ? Math.min(...times) : 0;
      const upper = times.length ? Math.max(...times) : Infinity;
      const retained = data.messages.filter((entry) =>
        entry.chatMid === chat &&
        Number(entry.message.createdTime) >= lower &&
        (latest || Number(entry.message.createdTime) <= upper)
      );
      if (!retained.length) return messages;
      const merged = new Map(
        messages.map((message) => [String(message.id), message]),
      );
      for (const entry of retained) {
        const copy = await visible(entry, account);
        if (copy) merged.set(String(entry.message.id), copy);
      }
      return [...merged.values()].sort((a, b) =>
        Number(a.createdTime) - Number(b.createdTime)
      );
    } catch {
      return messages;
    }
  }

  /** Delete the decrypted photo files; they are made again when shown. */
  function wipeViews() {
    return serial(() => removeTree(join(runtime.dataDir, VIEW_DIR)));
  }

  /** Forget in-memory state; called when the setting is turned off. */
  async function forget() {
    forgetObserved();
    await wipeViews();
  }

  /** Delete the kept copies of one account. */
  function clearAccount(account: string) {
    return serial(async () => {
      if (!accountId(account)) return;
      forgetObserved();
      loaded.delete(account);
      await removeTree(path(account));
      await removeTree(photoDir(account));
      await removeTree(join(runtime.dataDir, VIEW_DIR, account));
    });
  }

  /** Delete the kept photos of every account, as the media cache clear does. */
  function clearPhotos() {
    return serial(async () => {
      forgetObserved();
      loaded.clear();
      try {
        for await (const entry of Deno.readDir(runtime.dataDir)) {
          if (!entry.isFile || !STORE_NAME.test(entry.name)) continue;
          const account = entry.name.slice("retained-unsent-".length, -5);
          const data = await load(account).catch(() => undefined);
          if (!data?.messages.some((item) => isPhoto(item.message))) continue;
          await store(account, {
            ...data,
            messages: data.messages.filter((item) => !isPhoto(item.message)),
          });
          loaded.delete(account);
        }
        await removeAllPhotos();
      } catch (error) {
        if (!(error instanceof Deno.errors.NotFound)) throw error;
      }
    });
  }

  async function removeAllPhotos() {
    for await (const entry of Deno.readDir(runtime.dataDir)) {
      if (entry.isDirectory && PHOTO_DIR.test(entry.name)) {
        await removeTree(join(runtime.dataDir, entry.name));
      }
    }
    await removeTree(join(runtime.dataDir, VIEW_DIR));
  }

  /** Delete the kept copies of every account, as the cache clear does. */
  function clear() {
    return serial(async () => {
      forgetObserved();
      loaded.clear();
      try {
        for await (const entry of Deno.readDir(runtime.dataDir)) {
          if (entry.isFile && STORE_NAME.test(entry.name)) {
            await Deno.remove(join(runtime.dataDir, entry.name));
          }
        }
        await removeAllPhotos();
      } catch (error) {
        if (!(error instanceof Deno.errors.NotFound)) throw error;
      }
    });
  }

  return {
    observe,
    capture,
    get,
    has,
    merge,
    forget,
    wipeViews,
    clearAccount,
    clearPhotos,
    clear,
  };
}
