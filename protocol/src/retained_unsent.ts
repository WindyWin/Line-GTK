import { Buffer } from "node:buffer";
import { join } from "@std/path";
import { openCache, sealCache } from "./cache_crypto.ts";
import { replyMessageId } from "./replies.ts";
import { atomicWriteTextFile } from "./storage.ts";

type Json = Record<string, unknown>;
type Entry = { chatMid: string; message: Json };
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
};

const MAX_BYTES = 8 * 1024 * 1024;
const MAX_MESSAGES = 1000;
const MAX_OBSERVED = 2000;
const MAX_OBSERVED_BYTES = 8 * 1024 * 1024;
const MAX_MESSAGE_BYTES = 64 * 1024;
const TEXT_TYPES = ["NONE", "TEXT"];
const accountId = (value: string) => /^u[a-zA-Z0-9_-]{1,128}$/.test(value);
const chatId = (value: string) => /^[ucr][a-zA-Z0-9_-]{1,128}$/.test(value);
const STORE_NAME = /^retained-unsent-u[a-zA-Z0-9_-]{1,128}\.json$/;
const encoder = new TextEncoder();

/**
 * Only plain text received from another account qualifies. Photos, files,
 * stickers, calls and chat events are never retained.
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
    typeof message.text === "string" && message.text.length > 0 &&
    Number.isFinite(Number(message.createdTime)) &&
    Number(message.createdTime) > 0 &&
    message.decryptionFailed !== true &&
    !message.chatEvent &&
    !message.unsentRetained &&
    TEXT_TYPES.includes(normType(message.contentType)) &&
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
  const enabled = () => runtime.enabled();
  const isText = (message: Json, account: string, chat: string) =>
    retainable(message, account, chat, runtime.normType);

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
   * Keep the received text of an unsent message. Returns the visible copy, or
   * undefined when nothing qualifies (own messages, media, unknown content).
   */
  function capture(
    account: string,
    chat: string,
    id: string,
  ): Promise<Json | undefined> {
    const task = writes.catch(() => {}).then(async () => {
      if (
        !enabled() || sync() !== account || !chatId(chat) || !replyMessageId(id)
      ) {
        return;
      }
      const data = await load(account);
      const previous = data.messages.find((entry) =>
        entry.chatMid === chat && String(entry.message.id) === id
      );
      if (previous) return visible(previous.message, account);
      const message = observed.get(`${chat}:${id}`)?.message ??
        await runtime.peekDisk(account, chat, id);
      if (
        !enabled() || runtime.selfMid() !== account || !message ||
        String(message.id) !== id ||
        !isText(message, account, chat)
      ) return;
      const copy = snapshot(message, runtime.normType);
      if (bytes(copy) > MAX_MESSAGE_BYTES) return;
      const next: Data = {
        version: 1,
        accountMid: account,
        messages: [...data.messages, { chatMid: chat, message: copy }]
          .slice(-MAX_MESSAGES),
      };
      while (bytes(next) > MAX_BYTES) next.messages.shift();
      await store(account, next);
      loaded.set(account, Promise.resolve(next));
      return visible(copy, account);
    });
    writes = task;
    return task;
  }

  function visible(message: Json, account: string): Json {
    return {
      ...structuredClone(message),
      unsentRetained: true,
      unsentAccountMid: account,
      needsMedia: false,
    };
  }

  async function get(
    account: string,
    chat: string,
    id: string,
  ): Promise<Json | undefined> {
    if (!enabled()) return undefined;
    try {
      const data = await load(account);
      const entry = data.messages.find((entry) =>
        entry.chatMid === chat && String(entry.message.id) === id
      );
      return entry ? visible(entry.message, account) : undefined;
    } catch {
      console.error(
        "[retained-unsent] 保存済みの受信内容を読み込めませんでした。",
      );
      return undefined;
    }
  }

  /** True when this message is a kept copy, so it cannot be replied to or reacted to. */
  async function has(account: string, chat: string, id: string) {
    return (await get(account, chat, id)) !== undefined;
  }

  /** Put kept copies into a batch of history for the same chat and account. */
  async function merge(
    account: string,
    chat: string,
    messages: Json[],
    latest: boolean,
  ): Promise<Json[]> {
    if (!enabled() || !accountId(account)) return messages;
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
        merged.set(String(entry.message.id), visible(entry.message, account));
      }
      return [...merged.values()].sort((a, b) =>
        Number(a.createdTime) - Number(b.createdTime)
      );
    } catch {
      return messages;
    }
  }

  /** Forget in-memory state; called when the setting is turned off. */
  function forget() {
    forgetObserved();
  }

  /** Delete the kept copies of one account. */
  async function clearAccount(account: string) {
    const task = writes.catch(() => {}).then(async () => {
      if (!accountId(account)) return;
      forgetObserved();
      loaded.delete(account);
      try {
        await Deno.remove(path(account));
      } catch (error) {
        if (!(error instanceof Deno.errors.NotFound)) throw error;
      }
    });
    writes = task;
    await task;
  }

  /** Delete the kept copies of every account, as the cache clear does. */
  async function clear() {
    const task = writes.catch(() => {}).then(async () => {
      forgetObserved();
      loaded.clear();
      try {
        for await (const entry of Deno.readDir(runtime.dataDir)) {
          if (entry.isFile && STORE_NAME.test(entry.name)) {
            await Deno.remove(join(runtime.dataDir, entry.name));
          }
        }
      } catch (error) {
        if (!(error instanceof Deno.errors.NotFound)) throw error;
      }
    });
    writes = task;
    await task;
  }

  return {
    observe,
    capture,
    get,
    has,
    merge,
    forget,
    clearAccount,
    clear,
  };
}
