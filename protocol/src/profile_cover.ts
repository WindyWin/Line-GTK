import type { Client } from "@evex/linejs";
import { join } from "@std/path";

// The cover (background) of the signed-in user's profile: a picture, and for a
// video cover also the video, with the picture as its still. LINE documents no
// API for it, so any failure just means there is nothing to show.

const HOME_CHANNEL_ID = "1341209850";
const GATEWAY = "https://gw.line.naver.jp";
const PICTURE_MAX_BYTES = 15 * 1024 * 1024;
const VIDEO_MAX_BYTES = 60 * 1024 * 1024;
const TIMEOUT_MS = 8_000;
const VIDEO_TIMEOUT_MS = 45_000;

type Runtime = {
  getClient: () => Client | null;
  selfMid: () => string;
  workDir: string;
  fetchPublic?: typeof fetch;
};

type Json = Record<string, unknown>;

function object(value: unknown): Json {
  return value && typeof value === "object" ? value as Json : {};
}

/** Ids end up in URLs and file names, so nothing else gets through. */
function objectId(...candidates: unknown[]): string | null {
  for (const id of candidates) {
    if (typeof id === "string" && /^[A-Za-z0-9_-]{1,256}$/.test(id)) return id;
  }
  return null;
}

export function coverObjectId(reply: unknown): string | null {
  const result = object(object(reply).result);
  return objectId(
    object(result.coverObsInfo).objectId,
    object(result.homeInfo).objectId,
    result.coverObjectId,
    result.objectId,
  );
}

export function coverVideoId(reply: unknown): string | null {
  const result = object(object(reply).result);
  return objectId(
    object(result.videoCoverObsInfo).objectId,
    result.videoCoverObjectId,
  );
}

function isPicture(bytes: Uint8Array) {
  return (bytes[0] === 0xff && bytes[1] === 0xd8) ||
    (bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e);
}

function isMp4(bytes: Uint8Array) {
  return new TextDecoder().decode(bytes.subarray(4, 8)) === "ftyp";
}

const PICTURE = {
  namespace: "c",
  maxBytes: PICTURE_MAX_BYTES,
  timeoutMs: TIMEOUT_MS,
  matches: isPicture,
};
const VIDEO = {
  namespace: "vc",
  maxBytes: VIDEO_MAX_BYTES,
  timeoutMs: VIDEO_TIMEOUT_MS,
  matches: isMp4,
};

async function exists(path: string) {
  return await Deno.stat(path).then((s) => s.isFile, () => false);
}

async function store(path: string, bytes: Uint8Array) {
  await Deno.writeFile(`${path}.tmp`, bytes);
  await Deno.rename(`${path}.tmp`, path);
}

export function createProfileCover(runtime: Runtime) {
  const fetchPublic = runtime.fetchPublic ?? fetch;

  async function lookup(client: Client, mid: string) {
    const { channelAccessToken } = await client.base.channel
      .approveChannelAndIssueChannelToken({ channelId: HOME_CHANNEL_ID });
    const headers = {
      accept: "application/json",
      "user-agent": client.base.request.userAgent,
      "x-line-application": client.base.request.systemType,
      "x-line-mid": mid,
      "x-line-channeltoken": channelAccessToken ?? "",
      "x-line-bdbtemplateversion": "v1",
      "x-lhm": "GET",
    };
    for (
      const [path, query] of [
        ["/hm/api/v1/home/cover.json", `homeId=${mid}`],
        ["/ma/api/v1/userpopup/getDetail.json", `userMid=${mid}`],
      ]
    ) {
      try {
        const response = await client.base.fetch(
          `${GATEWAY}${path}?${query}`,
          { headers, signal: AbortSignal.timeout(TIMEOUT_MS) },
        );
        const reply = await response.json();
        const id = coverObjectId(reply);
        const videoId = coverVideoId(reply);
        if (id || videoId) {
          return { id, videoId, channelToken: channelAccessToken ?? "" };
        }
        // Field names only, enough to adjust the parser.
        console.error(
          "[profile cover] no cover in reply",
          path,
          response.status,
          object(reply).code,
          Object.keys(object(object(reply).result)),
        );
      } catch (error) {
        console.error("[profile cover]", path, error);
      }
    }
    return null;
  }

  async function download(
    client: Client,
    mid: string,
    id: string,
    channelToken: string,
    kind: typeof PICTURE,
  ) {
    const signal = () => AbortSignal.timeout(kind.timeoutMs);
    const object = `myhome/${kind.namespace}`;
    for (
      const attempt of [
        () =>
          client.base.fetch(`${client.base.obs.prefix}r/${object}/${id}`, {
            headers: {
              ...client.base.request.getHeader("GET"),
              "x-line-channeltoken": channelToken,
            },
            signal: signal(),
          }),
        // The public address carries no session headers.
        () =>
          fetchPublic(
            `https://obs.line-scdn.net/${object}/download.nhn?userid=${mid}&oid=${id}`,
            { signal: signal() },
          ),
      ]
    ) {
      try {
        const response = await attempt();
        if (!response.ok) {
          await response.body?.cancel();
          console.error("[profile cover] download", response.status);
          continue;
        }
        const bytes = new Uint8Array(await response.arrayBuffer());
        if (bytes.length <= kind.maxBytes && kind.matches(bytes)) return bytes;
      } catch (error) {
        console.error("[profile cover] download", error);
      }
    }
    return null;
  }

  function session() {
    const client = runtime.getClient();
    const mid = runtime.selfMid();
    if (!client || !mid) throw new Error("my_profile_not_logged_in");
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== mid) {
        throw new Error("my_profile_not_logged_in");
      }
    };
    return { client, mid, check };
  }

  /** A local copy of the cover; the previous copy when LINE can't be asked. */
  async function get() {
    const { client, mid, check } = session();
    let bytes: Uint8Array | null = null;
    try {
      const found = await lookup(client, mid);
      check();
      if (found?.id) {
        bytes = await download(
          client,
          mid,
          found.id,
          found.channelToken,
          PICTURE,
        );
      }
    } catch (error) {
      console.error("[profile cover]", error);
    }
    check();
    const path = join(runtime.workDir, `my-cover-${mid}.jpg`);
    if (bytes) {
      await Deno.mkdir(runtime.workDir, { recursive: true });
      await store(path, bytes);
    }
    return {
      accountMid: mid,
      coverPath: await exists(path) ? path : null,
    };
  }

  /**
   * A local copy of the cover video, if the cover is one. Asked for on its own
   * so that the picture does not wait for it.
   */
  async function video() {
    const { client, mid, check } = session();
    const none = { accountMid: mid, videoPath: null };
    try {
      const found = await lookup(client, mid);
      check();
      if (!found?.videoId) return none;
      // A new video gets a new id, so a copy never goes stale.
      const path = join(runtime.workDir, `my-cover-video-${found.videoId}.mp4`);
      if (!await exists(path)) {
        const bytes = await download(
          client,
          mid,
          found.videoId,
          found.channelToken,
          VIDEO,
        );
        check();
        if (!bytes) return none;
        await Deno.mkdir(runtime.workDir, { recursive: true });
        await store(path, bytes);
      }
      return { accountMid: mid, videoPath: path };
    } catch (error) {
      check();
      console.error("[profile cover] video", error);
      return none;
    }
  }

  return { get, video };
}
