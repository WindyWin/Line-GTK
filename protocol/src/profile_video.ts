import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import { picturePathOf, profileUrl } from "./contacts.ts";
import { isProfileMid } from "./user_profiles.ts";

// LINE keeps a video profile picture next to its still frame, at
// "<picture>/vp". A still picture simply has nothing there.

const MAX_BYTES = 30 * 1024 * 1024;
const TIMEOUT_MS = 20_000;

type Runtime = {
  getClient: () => Client | null;
  selfMid: () => string;
  /** The current picture of someone else. */
  pictureOf: (mid: string) => Promise<string | null>;
  workDir: string;
  fetchPublic?: typeof fetch;
};

function isMp4(bytes: Uint8Array) {
  return new TextDecoder().decode(bytes.subarray(4, 8)) === "ftyp";
}

async function digest(text: string) {
  const hash = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(text),
  );
  return Array.from(new Uint8Array(hash).slice(0, 12))
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

export function createProfileVideo(runtime: Runtime) {
  const fetchPublic = runtime.fetchPublic ?? fetch;

  async function download(url: string) {
    try {
      // A public address: no session headers are sent.
      const response = await fetchPublic(url, {
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
      if (!response.ok) {
        await response.body?.cancel();
        if (response.status !== 404) {
          console.error("[profile video] download", response.status);
        }
        return null;
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      return bytes.length <= MAX_BYTES && isMp4(bytes) ? bytes : null;
    } catch (error) {
      console.error("[profile video] download", error);
      return null;
    }
  }

  /**
   * A local copy of the video picture of `target`, or of the signed-in user,
   * if they have one.
   */
  async function get(target?: unknown) {
    const client = runtime.getClient();
    const self = runtime.selfMid();
    if (!client || !self) throw new Error("my_profile_not_logged_in");
    if (target !== undefined && !isProfileMid(target)) {
      throw new Error("user_profile_invalid_user");
    }
    const mid = target ?? self;
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== self) {
        throw new Error("my_profile_not_logged_in");
      }
    };
    const picture = mid === self
      ? picturePathOf(
        await client.getMyProfile() as unknown as Record<string, unknown>,
      )
      : await runtime.pictureOf(mid);
    check();
    const none = { accountMid: self, mid, videoPath: null };
    const url = profileUrl(picture);
    if (!url) return none;
    // The address changes with every new picture, so a copy never goes stale.
    const prefix = mid === self ? "my-video" : "profile-video";
    const path = join(runtime.workDir, `${prefix}-${await digest(url)}.mp4`);
    if (await Deno.stat(path).then((s) => s.isFile, () => false)) {
      return { accountMid: self, mid, videoPath: path };
    }
    const bytes = await download(`${url}/vp`);
    check();
    if (!bytes) return none;
    await Deno.mkdir(runtime.workDir, { recursive: true });
    const temporary = `${path}.${crypto.randomUUID()}.tmp`;
    await Deno.writeFile(temporary, bytes);
    await Deno.rename(temporary, path);
    return { accountMid: self, mid, videoPath: path };
  }

  return { get };
}
