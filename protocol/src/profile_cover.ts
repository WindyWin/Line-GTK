import type { Client } from "@evex/linejs";
import { dirname, join } from "@std/path";
import { isProfileMid } from "./user_profiles.ts";

// The cover (background) of a profile, the signed-in user's or someone else's:
// a picture, and for a video cover also the video, with the picture as its
// still. LINE documents no API for it, so any failure just means there is
// nothing to show.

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
  await Deno.mkdir(dirname(path), { recursive: true });
  // The same cover can be asked for twice at once.
  const temporary = `${path}.${crypto.randomUUID()}.tmp`;
  await Deno.writeFile(temporary, bytes);
  await Deno.rename(temporary, path);
}

export function createProfileCover(runtime: Runtime) {
  const fetchPublic = runtime.fetchPublic ?? fetch;

  type Found = { id: string | null; videoId: string | null; token: string };
  let lookups = new Map<string, Promise<Found | null>>();
  let lookupClient: Client | null = null;

  /** The picture and the video are asked for together; look them up once. */
  function lookup(client: Client, self: string, mid: string) {
    if (lookupClient !== client) {
      lookupClient = client;
      lookups = new Map();
    }
    const running = lookups;
    const pending = running.get(mid);
    if (pending) return pending;
    const task = find(client, self, mid).finally(() => running.delete(mid));
    running.set(mid, task);
    return task;
  }

  async function find(
    client: Client,
    self: string,
    mid: string,
  ): Promise<Found | null> {
    const { channelAccessToken } = await client.base.channel
      .approveChannelAndIssueChannelToken({ channelId: HOME_CHANNEL_ID });
    const headers = {
      accept: "application/json",
      "user-agent": client.base.request.userAgent,
      "x-line-application": client.base.request.systemType,
      "x-line-mid": self,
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
          return { id, videoId, token: channelAccessToken ?? "" };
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

  function session(target: unknown) {
    const client = runtime.getClient();
    const self = runtime.selfMid();
    if (!client || !self) throw new Error("my_profile_not_logged_in");
    const check = () => {
      if (runtime.getClient() !== client || runtime.selfMid() !== self) {
        throw new Error("my_profile_not_logged_in");
      }
    };
    if (target !== undefined && !isProfileMid(target)) {
      throw new Error("user_profile_invalid_user");
    }
    return { client, self, mid: target ?? self, check };
  }

  /**
   * A local copy of the cover of `target`, or of the signed-in user. Their own
   * previous copy is kept for when LINE can't be asked.
   */
  async function get(target?: unknown) {
    const { client, self, mid, check } = session(target);
    const own = mid === self;
    let path = own ? join(runtime.workDir, `my-cover-${mid}.jpg`) : null;
    try {
      const found = await lookup(client, self, mid);
      check();
      if (found?.id) {
        // A new cover gets a new id, so someone else's copy never goes stale.
        const next = path ?? join(runtime.workDir, `cover-${found.id}.jpg`);
        if (own || !await exists(next)) {
          const bytes = await download(
            client,
            mid,
            found.id,
            found.token,
            PICTURE,
          );
          check();
          if (bytes) await store(next, bytes);
        }
        path = next;
      }
    } catch (error) {
      console.error("[profile cover]", error);
    }
    check();
    return {
      accountMid: self,
      mid,
      coverPath: path && await exists(path) ? path : null,
    };
  }

  /**
   * A local copy of the cover video, if the cover is one. Asked for on its own
   * so that the picture does not wait for it.
   */
  async function video(target?: unknown) {
    const { client, self, mid, check } = session(target);
    const none = { accountMid: self, mid, videoPath: null };
    try {
      const found = await lookup(client, self, mid);
      check();
      if (!found?.videoId) return none;
      // A new video gets a new id, so a copy never goes stale.
      const prefix = mid === self ? "my-cover-video" : "cover-video";
      const path = join(runtime.workDir, `${prefix}-${found.videoId}.mp4`);
      if (!await exists(path)) {
        const bytes = await download(
          client,
          mid,
          found.videoId,
          found.token,
          VIDEO,
        );
        check();
        if (!bytes) return none;
        await store(path, bytes);
      }
      return { accountMid: self, mid, videoPath: path };
    } catch (error) {
      check();
      console.error("[profile cover] video", error);
      return none;
    }
  }

  return { get, video };
}
