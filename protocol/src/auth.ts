import { dirname, join } from "@std/path";
import type { loginWithAuthToken } from "@evex/linejs";
import { loginWithTokenKeys } from "./key_login.ts";
import { FileStorage } from "@evex/linejs/storage";
import { createLineFetch } from "./connection.ts";
import {
  ensurePrivateDir,
  readPrivateTextFile,
  writePrivateTextFile,
} from "./storage.ts";

export type LineDevice = "ANDROID" | "ANDROIDSECONDARY" | "DESKTOPWIN";

/**
 * LINE for Windows version sent for DESKTOPWIN sessions. linejs defaults to
 * 9.7.0, but LINE supports custom emoji reactions on PC only from 9.9.0:
 * https://help.line.me/line/desktop/?contentId=20020725
 */
export const DESKTOP_VERSION = "26.0.2.3828";

// セッションの機種と同じ設定で復元する。PCにはAndroidのバージョンを渡さない。
export function loginInit(device: LineDevice, androidVersion: string) {
  return device === "DESKTOPWIN"
    ? { device, version: DESKTOP_VERSION }
    : { device, version: androidVersion };
}

export async function createAuthStorage(path: string) {
  await ensurePrivateDir(dirname(path));
  const storage = new FileStorage(path);
  if (Deno.build.os !== "windows") await Deno.chmod(path, 0o600);
  return storage;
}

export async function restoreSession(
  token: string,
  device: LineDevice,
  storagePath: string,
  androidVersion: string,
  authenticate: typeof loginWithAuthToken = loginWithTokenKeys,
  fetcher: ReturnType<typeof createLineFetch> = createLineFetch(),
) {
  return await authenticate(token, {
    ...loginInit(device, androidVersion),
    storage: await createAuthStorage(storagePath),
    fetch: fetcher,
  });
}

export function isAppTypeMismatchError(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error);
  return message.includes("ApplicationType mismatch");
}

function fallbackDeviceFor(device: LineDevice): LineDevice | null {
  if (device === "DESKTOPWIN") return "ANDROIDSECONDARY";
  if (device === "ANDROIDSECONDARY") return "DESKTOPWIN";
  return null;
}

/**
 * A login that failed part way can leave the refresh token and
 * `auth-device.txt` disagreeing about the device type. LINE then answers
 * "ApplicationType mismatch", so retry once as the other secondary device.
 * Any other error, or a failed retry, surfaces the original error unchanged.
 */
export async function restoreSessionWithFallback(
  token: string,
  device: LineDevice,
  storagePath: string,
  androidVersion: string,
  authenticate: typeof loginWithAuthToken = loginWithTokenKeys,
  fetcher?: ReturnType<typeof createLineFetch>,
): Promise<{
  client: Awaited<ReturnType<typeof loginWithAuthToken>>;
  device: LineDevice;
}> {
  const restore = (as: LineDevice) =>
    restoreSession(
      token,
      as,
      storagePath,
      androidVersion,
      authenticate,
      fetcher,
    );
  try {
    return { client: await restore(device), device };
  } catch (error) {
    const fallback = fallbackDeviceFor(device);
    if (!fallback || !isAppTypeMismatchError(error)) throw error;
    try {
      return { client: await restore(fallback), device: fallback };
    } catch {
      throw error;
    }
  }
}

export class AuthStore {
  readonly tokenPath: string;
  readonly devicePath: string;

  constructor(dataDir: string) {
    this.tokenPath = join(dataDir, "auth-token.txt");
    this.devicePath = join(dataDir, "auth-device.txt");
  }

  async save(token: string, device: LineDevice): Promise<void> {
    await writePrivateTextFile(this.tokenPath, token);
    await writePrivateTextFile(this.devicePath, device);
  }

  async loadToken(): Promise<string | null> {
    try {
      const token = (await readPrivateTextFile(this.tokenPath)).trim();
      return token || null;
    } catch {
      return null;
    }
  }

  async loadDevice(): Promise<LineDevice> {
    try {
      const device = (await readPrivateTextFile(this.devicePath)).trim();
      if (
        device === "ANDROID" || device === "ANDROIDSECONDARY" ||
        device === "DESKTOPWIN"
      ) {
        return device;
      }
    } catch { /* missing */ }
    return "DESKTOPWIN";
  }

  async clear(): Promise<void> {
    for (const path of [this.tokenPath, this.devicePath]) {
      try {
        await Deno.remove(path);
      } catch (error) {
        if (!(error instanceof Deno.errors.NotFound)) throw error;
      }
    }
  }
}
