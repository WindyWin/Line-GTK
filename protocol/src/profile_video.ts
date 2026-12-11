import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import { picturePathOf, profileUrl } from "./contacts.ts";

// LINE keeps a video profile picture next to its still frame, at
// "<picture>/vp". A still picture simply has nothing there.

const MAX_BYTES = 30 * 1024 * 1024;
const TIMEOUT_MS = 20_000;

type Runtime = {
  getClient: () => Client | null;
  selfMid: () => string;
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

  /** A local copy of the signed-in user's video picture, if they have one. */
  async function get() {
    const client = runtime.getClient();
    const mid = runtime.selfMid();
    if (!client || !mid) throw new Error("my_profile_not_logged_in");
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== mid) {
        throw new Error("my_profile_not_logged_in");
      }
    };
    const profile = await client.getMyProfile();
    check();
    const url = profileUrl(
      picturePathOf(profile as unknown as Record<string, unknown>),
    );
    if (!url) return { accountMid: mid, videoPath: null };
    // The address changes with every new picture, so a copy never goes stale.
    const path = join(runtime.workDir, `my-video-${await digest(url)}.mp4`);
    if (await Deno.stat(path).then((s) => s.isFile, () => false)) {
      return { accountMid: mid, videoPath: path };
    }
    const bytes = await download(`${url}/vp`);
    check();
    if (!bytes) return { accountMid: mid, videoPath: null };
    await Deno.mkdir(runtime.workDir, { recursive: true });
    await Deno.writeFile(`${path}.tmp`, bytes);
    await Deno.rename(`${path}.tmp`, path);
    return { accountMid: mid, videoPath: path };
  }

  return { get };
}
