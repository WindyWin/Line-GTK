import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import { DECRYPTION_FAILED } from "./e2ee_guard.ts";
import { atomicWriteJson } from "./storage.ts";
import { replyMessageId } from "./replies.ts";

type Json = Record<string, unknown>;
type Index = Record<string, string>;
type Runtime = {
  getClient: () => Client | null;
  dataDir: string;
  findMessage: (
    chatMid: string,
    id: string,
    createdTime: number,
  ) => Promise<Json | undefined>;
  loadCachedMessages?: (
    account: string,
    chatMid: string,
  ) => Promise<Json[]>;
  onServerUnsent?: (chatMid: string, id: string) => Promise<void>;
  changed: (chatMid: string, id: string) => Promise<void>;
  emit: (event: string, payload: Json) => void;
  /** Keeps received text when the setting is on; absent means never kept. */
  retained?: {
    capture: (
      account: string,
      chatMid: string,
      id: string,
      options?: { fallback?: Json; quietIfMissing?: boolean },
    ) => Promise<Json | undefined>;
  };
};
const chat = (mid: string) => /^[ucr][a-zA-Z0-9_-]{1,128}$/.test(mid);
const accountOf = (client: Client | null) =>
  String(client?.base.profile?.mid ?? "");
const CONTENT_METADATA_KEYS = [
  "FLEX_JSON",
  "REPLACE",
  "LOC_KEY",
  "ORGCONTP",
  "STKID",
  "STKPKGID",
  "FILE_NAME",
  "FILENAME",
  "PREVIEW_URL",
  "DOWNLOAD_URL",
] as const;

/**
 * LINE clears a message's payload on the server when it is unsent: contentType
 * becomes NONE with empty text, no E2EE chunks, no location, and no attachment
 * or rich metadata.
 */
export function isServerUnsentMessage(
  raw: {
    id?: unknown;
    contentType?: unknown;
    text?: unknown;
    chunks?: unknown;
    location?: unknown;
    hasContent?: unknown;
    contentMetadata?: Record<string, unknown>;
  },
  normType: (value: unknown) => string,
  resolvedText = "",
): boolean {
  if (!replyMessageId(raw.id)) return false;
  if (normType(raw.contentType) !== "NONE") return false;
  if (resolvedText.length > 0) return false;
  if (typeof raw.text === "string" && raw.text.length > 0) return false;
  if (Array.isArray(raw.chunks) && raw.chunks.length > 0) return false;
  if (raw.location != null || raw.hasContent === true) return false;
  const meta = raw.contentMetadata;
  if (meta && typeof meta === "object") {
    if (meta[DECRYPTION_FAILED] === "1") return false;
    if (CONTENT_METADATA_KEYS.some((key) => Boolean(meta[key]))) return false;
  }
  return true;
}

export function unsendOperation(
  op: { type?: string | number; param1?: string; param2?: string },
) {
  if (
    !["64", "65", "DESTROY_MESSAGE", "NOTIFIED_DESTROY_MESSAGE"].includes(
      String(op.type),
    )
  ) return null;
  const chatMid = String(op.param1 ?? "");
  const id = replyMessageId(op.param2);
  return chat(chatMid) && id ? { chatMid, id } : null;
}

export function unsentMessage(message: Json): Json {
  return {
    id: message.id,
    from: message.from,
    to: message.to,
    mine: message.mine,
    createdTime: message.createdTime,
    contentType: "UNSENT",
    text: "",
  };
}

export function createUnsendService(runtime: Runtime) {
  const loaded = new Map<string, Promise<Index>>();
  const pending = new Map<string, Promise<Json>>();
  const operations = new Set<Promise<void>>();
  let writes = Promise.resolve();
  const path = (account: string) =>
    join(runtime.dataDir, `unsent-${account}.json`);
  function load(account: string): Promise<Index> {
    if (!/^u[a-zA-Z0-9_-]{1,128}$/.test(account)) {
      return Promise.reject(new Error("not_logged_in"));
    }
    let result = loaded.get(account);
    if (!result) {
      result = (async () => {
        try {
          const raw = JSON.parse(await Deno.readTextFile(path(account)));
          if (
            raw.version !== 1 || !raw.messages ||
            typeof raw.messages !== "object" || Array.isArray(raw.messages)
          ) throw new Error("unsend_invalid_index");
          const entries = Object.entries(raw.messages);
          if (
            entries.some(([id, mid]) =>
              !replyMessageId(id) || typeof mid !== "string" || !chat(mid)
            )
          ) throw new Error("unsend_invalid_index");
          return Object.fromEntries(entries) as Index;
        } catch (error) {
          if (error instanceof Deno.errors.NotFound) return {};
          loaded.delete(account);
          throw error;
        }
      })();
      loaded.set(account, result);
    }
    return result;
  }

  async function record(account: string, chatMid: string, id: string) {
    const index = await load(account);
    if (index[id] === chatMid) return;
    index[id] = chatMid;
    // Received text is kept in its own per-account file only when the setting
    // is on. Own messages are never kept: capture ignores them.
    const retainedMessage = await runtime.retained?.capture(
      account,
      chatMid,
      id,
    ).catch((error) => {
      console.error("[retained-unsent] 受信内容の保存に失敗しました。", error);
      return undefined;
    });
    // 元の本文を記録せず、取消済みのIDだけをアカウント別に保持する。
    const snapshot = { version: 1, messages: { ...index } };
    writes = writes.then(() => atomicWriteJson(path(account), snapshot)).catch((
      error,
    ) => console.error("[unsend cache]", error));
    if (accountOf(runtime.getClient()) === account) {
      runtime.emit("message_unsent", {
        accountMid: account,
        chatMid,
        messageId: id,
        ...(retainedMessage ? { retainedMessage } : {}),
      });
      await runtime.changed(chatMid, id).catch((error) =>
        console.error("[unsend preview]", error)
      );
    }
    await writes;
  }

  async function mask(chatMid: string, messages: Json[]): Promise<Json[]> {
    const account = accountOf(runtime.getClient());
    if (!account) return messages;
    const index = await load(account);
    if (accountOf(runtime.getClient()) !== account) return [];
    return messages.map((message) => {
      if (index[String(message.id)] === chatMid) return unsentMessage(message);
      const quote = message.replyTo as Json | undefined;
      return quote && index[String(quote.messageId)] === chatMid
        ? {
          ...message,
          replyTo: { ...quote, text: "", contentType: "UNAVAILABLE" },
        }
        : message;
    });
  }

  function unsend(
    chatMid: string,
    value: unknown,
    createdTime: number,
  ): Promise<Json> {
    const client = runtime.getClient();
    const account = accountOf(client);
    const id = replyMessageId(value);
    if (!client || !account || !chat(chatMid) || !id) {
      return Promise.reject(new Error("unsend_invalid_message"));
    }
    const key = `${account}:${chatMid}:${id}`;
    if (pending.has(key)) return pending.get(key)!;
    const task = (async () => {
      const index = await load(account);
      if (index[id] === chatMid) return { unsent: true };
      const message = await runtime.findMessage(chatMid, id, createdTime);
      if (
        !message || String(message.id) !== id || message.from !== account ||
        message.to !== chatMid || message.chatEvent ||
        ["CALL", "CHAT_EVENT", "UNSENT"].includes(
          String(message.contentType).toUpperCase(),
        )
      ) throw new Error("unsend_not_own_message");
      if (accountOf(runtime.getClient()) !== account) {
        throw new Error("unsend_session_changed");
      }
      const sequence = client.base.getReqseq;
      const seq = typeof sequence === "function"
        ? await sequence.call(client.base)
        : await sequence;
      if (accountOf(runtime.getClient()) !== account) {
        throw new Error("unsend_session_changed");
      }
      await client.base.talk.unsendMessage({ seq, messageId: id });
      await record(account, chatMid, id);
      return { unsent: true };
    })().finally(() => {
      if (pending.get(key) === task) pending.delete(key);
    });
    pending.set(key, task);
    return task;
  }

  async function reconcile(
    chatMid: string,
    serverMessages: Json[],
    cachedMessages?: Json[],
  ) {
    const account = accountOf(runtime.getClient());
    if (!account || !chat(chatMid)) return;
    const unsentIds = serverMessages
      .filter((message) =>
        String(message.contentType ?? "").toUpperCase() === "UNSENT"
      )
      .map((message) => replyMessageId(message.id))
      .filter((id): id is string => id !== null);
    if (!unsentIds.length) return;
    const index = await load(account);
    if (accountOf(runtime.getClient()) !== account) return;
    const fresh = [...new Set(unsentIds)].filter((id) => index[id] !== chatMid);
    if (!fresh.length) return;
    const memoryById = new Map(
      (cachedMessages ?? []).map((message) => [String(message.id), message]),
    );
    const missingInMemory = fresh.some((id) => !memoryById.has(id));
    const disk = missingInMemory
      ? await runtime.loadCachedMessages?.(account, chatMid) ?? []
      : [];
    if (accountOf(runtime.getClient()) !== account) return;
    const localById = new Map(
      [...disk, ...(cachedMessages ?? [])].map((message) => [
        String(message.id),
        message,
      ]),
    );
    let dirty = false;
    for (const id of fresh) {
      const prior = localById.get(id);
      const hadLocal = Boolean(
        prior &&
          String(prior.contentType ?? "").toUpperCase() !== "UNSENT" &&
          prior.decryptionFailed !== true &&
          !(String(prior.contentType ?? "NONE").toUpperCase() === "NONE" &&
            !prior.text),
      );
      const retainedMessage = await runtime.retained?.capture(
        account,
        chatMid,
        id,
        { fallback: hadLocal ? prior : undefined, quietIfMissing: true },
      ).catch((error) => {
        console.error(
          "[retained-unsent] 受信内容の保存に失敗しました。",
          error,
        );
        return undefined;
      });
      if (accountOf(runtime.getClient()) !== account) return;
      if (!hadLocal && !retainedMessage) continue;
      index[id] = chatMid;
      dirty = true;
      await runtime.onServerUnsent?.(chatMid, id).catch((error) =>
        console.error("[unsend preview]", error)
      );
    }
    if (!dirty) return;
    const snapshot = { version: 1, messages: { ...index } };
    writes = writes.then(() => atomicWriteJson(path(account), snapshot)).catch((
      error,
    ) => console.error("[unsend cache]", error));
    await writes;
  }

  function handleOperation(op: Parameters<typeof unsendOperation>[0]) {
    const target = unsendOperation(op);
    const account = accountOf(runtime.getClient());
    if (!target || !account) return false;
    const task = record(account, target.chatMid, target.id);
    operations.add(task);
    void task.catch((error) => console.error("[unsend operation]", error))
      .finally(() => operations.delete(task));
    return true;
  }
  async function flush() {
    while (operations.size) await Promise.allSettled([...operations]);
    await Promise.all(loaded.values());
    await writes;
  }
  return { unsend, mask, reconcile, handleOperation, flush };
}
