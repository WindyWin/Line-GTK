import { join } from "@std/path";
import { atomicWriteJson } from "./storage.ts";

// Chats this account left or was removed from. LINE can keep returning their
// message boxes, so removing the row once is not enough.

type Runtime = {
  directory: string;
  selfMid: () => string;
  /** Drop every cached copy of the chat's list entry. */
  forget: (chatMid: string) => Promise<void>;
  emit: (event: string, payload: Record<string, unknown>) => void;
};

export function createDepartedChats(runtime: Runtime) {
  let owner = "";
  let gone = new Set<string>();
  let queue: Promise<unknown> = Promise.resolve();
  const file = (account: string) =>
    join(runtime.directory, `departed-${account}.json`);

  async function read(account: string): Promise<Set<string>> {
    try {
      const raw = JSON.parse(await Deno.readTextFile(file(account)));
      return new Set(
        Array.isArray(raw) ? raw.filter((mid) => typeof mid === "string") : [],
      );
    } catch {
      return new Set();
    }
  }

  async function save(account: string) {
    try {
      await atomicWriteJson(file(account), [...gone]);
    } catch (error) {
      console.error("[departed-chats]", error);
    }
  }

  /** Changes run one at a time, against the account that asked for them. */
  function withAccount<T>(
    fallback: T,
    work: (account: string) => Promise<T>,
  ): Promise<T> {
    const account = runtime.selfMid();
    if (!account) return Promise.resolve(fallback);
    const run = queue.then(async () => {
      if (owner !== account) {
        gone = await read(account);
        owner = account;
      }
      return await work(account);
    });
    queue = run.catch(() => {});
    return run;
  }

  function leave(chatMid: string): Promise<void> {
    return withAccount(undefined, async (account) => {
      gone.add(chatMid);
      await save(account);
      // The caches and the UI now belong to whoever is signed in.
      if (runtime.selfMid() !== account) return;
      await runtime.forget(chatMid);
      if (runtime.selfMid() !== account) return;
      runtime.emit("chat_removed", { accountMid: account, chatMid });
    });
  }

  function rejoin(chatMid: string): Promise<void> {
    return withAccount(undefined, async (account) => {
      if (gone.delete(chatMid)) await save(account);
    });
  }

  /** Chats still left, after taking back any the server lists as joined. */
  function stillGone(memberMids: string[]): Promise<Set<string>> {
    return withAccount(new Set<string>(), async (account) => {
      const returned = memberMids.filter((mid) => gone.delete(mid));
      if (returned.length) await save(account);
      return new Set(gone);
    });
  }

  /**
   * Whether a message may put its chat on the list. The notice about leaving
   * arrives as a message too; any other message means this account is back.
   */
  function admits(chatMid: string, notice: boolean): Promise<boolean> {
    return withAccount(true, async (account) => {
      if (!gone.has(chatMid)) return true;
      if (notice) return false;
      gone.delete(chatMid);
      await save(account);
      return true;
    });
  }

  return { leave, rejoin, stillGone, admits };
}
