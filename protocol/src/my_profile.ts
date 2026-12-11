import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import { Buffer } from "node:buffer";

// The signed-in user's own profile: name, status message and picture.
// A picture is prepared locally first, so the user confirms exactly what will
// be uploaded.

export const NAME_MAX = 20;
export const STATUS_MAX = 500;
/** LINE's video pictures are shorter than six seconds. */
export const CLIP_MAX_MS = 5_900;
/** Short sticker animations are repeated until they last at least this long. */
const CLIP_MIN_MS = 2_000;
const EDGE = 640;
const SOURCE_MAX_BYTES = 200 * 1024 * 1024;
const VIDEO_MAX_BYTES = 20 * 1024 * 1024;
const FFMPEG_TIMEOUT_MS = 90_000;
/** Local files only: playlist-like inputs must not make ffmpeg fetch URLs. */
const LOCAL_ONLY = ["-protocol_whitelist", "file"];

export type PreparedAvatar = {
  token: string;
  kind: "image" | "video";
  imagePath: string;
  videoPath: string | null;
  /** Length of the chosen file, 0 for a still image. */
  sourceDurationMs: number;
  startMs: number;
  durationMs: number;
};

type Runtime = {
  getClient: () => Client | null;
  selfMid: () => string;
  workDir: string;
  /** Local file of a LINE sticker, animated when the sticker moves. */
  stickerImage: (stickerId: string) => Promise<string | null>;
  /**
   * Refresh local copies after a change. `jpeg` is the new picture, shown at
   * once because the CDN can lag behind the upload.
   */
  changed: (mid: string, jpeg: Uint8Array | null) => Promise<void>;
};

type Media = { animated: boolean; frames: number; durationMs: number };

async function tool(name: "ffmpeg" | "ffprobe", args: string[]) {
  try {
    const output = await new Deno.Command(name, {
      args,
      stdin: "null",
      stdout: "piped",
      stderr: "null",
      signal: AbortSignal.timeout(FFMPEG_TIMEOUT_MS),
    }).output();
    if (!output.success) throw new Error("my_profile_media_invalid");
    return new TextDecoder().decode(output.stdout);
  } catch (error) {
    if (error instanceof Deno.errors.NotFound) {
      throw new Error("my_profile_ffmpeg_missing");
    }
    throw new Error("my_profile_media_invalid");
  }
}

async function probe(path: string, entries: string) {
  return JSON.parse(
    await tool("ffprobe", [
      "-v",
      "error",
      ...LOCAL_ONLY,
      "-select_streams",
      "v:0",
      "-count_packets",
      "-show_entries",
      entries,
      "-of",
      "json",
      path,
    ]),
  ) as {
    streams?: { nb_read_packets?: string; duration?: string }[];
    format?: { duration?: string };
    packets?: { duration_time?: string }[];
  };
}

export async function probeMedia(path: string): Promise<Media> {
  const info = await probe(
    path,
    "stream=nb_read_packets,duration:format=duration",
  );
  const stream = info.streams?.[0];
  if (!stream) throw new Error("my_profile_media_invalid");
  const frames = Number(stream.nb_read_packets) || 1;
  if (frames <= 1) return { animated: false, frames, durationMs: 0 };
  let seconds = Number(stream.duration) || Number(info.format?.duration) || 0;
  if (!seconds) {
    // APNG stickers only record a length per frame.
    const { packets } = await probe(path, "packet=duration_time");
    seconds = (packets ?? []).reduce(
      (sum, packet) => sum + (Number(packet.duration_time) || 0),
      0,
    );
  }
  return { animated: true, frames, durationMs: Math.round(seconds * 1000) };
}

/** Square picture on white, so transparent stickers stay readable. */
function squareFilter(
  fit: "cover" | "contain",
  repeat?: { loops: number; frames: number },
): string {
  const scale = fit === "cover"
    ? `scale=${EDGE}:${EDGE}:force_original_aspect_ratio=increase,crop=${EDGE}:${EDGE}`
    : `scale=${EDGE}:${EDGE}:force_original_aspect_ratio=decrease`;
  return `color=c=white:s=${EDGE}x${EDGE}:r=30[bg];` +
    `[0:v]${
      repeat && repeat.loops > 1
        ? `loop=loop=${repeat.loops - 1}:size=${repeat.frames}:start=0,`
        : ""
    }${scale},setsar=1[fg];` +
    `[bg][fg]overlay=(W-w)/2:(H-h)/2:shortest=1,format=yuv420p[out]`;
}

export function clipRange(sourceMs: number, requestedStartMs: number) {
  if (sourceMs <= 0) return { startMs: 0, durationMs: CLIP_MAX_MS, loops: 1 };
  if (sourceMs < CLIP_MIN_MS) {
    const loops = Math.ceil(CLIP_MIN_MS / sourceMs);
    return {
      startMs: 0,
      durationMs: Math.min(sourceMs * loops, CLIP_MAX_MS),
      loops,
    };
  }
  const durationMs = Math.min(sourceMs, CLIP_MAX_MS);
  const startMs = Math.min(
    Math.max(0, Math.round(requestedStartMs) || 0),
    sourceMs - durationMs,
  );
  return { startMs, durationMs, loops: 1 };
}

export function createMyProfile(runtime: Runtime) {
  let prepared: (PreparedAvatar & { mid: string }) | null = null;
  let busy = false;

  function session() {
    const client = runtime.getClient();
    const mid = runtime.selfMid();
    if (!client || !mid) throw new Error("my_profile_not_logged_in");
    return { client, mid };
  }

  function check(client: Client, mid: string) {
    if (runtime.getClient() !== client || runtime.selfMid() !== mid) {
      throw new Error("my_profile_not_logged_in");
    }
  }

  async function exclusive<T>(work: () => Promise<T>): Promise<T> {
    if (busy) throw new Error("my_profile_busy");
    busy = true;
    try {
      return await work();
    } finally {
      busy = false;
    }
  }

  async function discard() {
    const old = prepared;
    prepared = null;
    for (const path of [old?.imagePath, old?.videoPath]) {
      if (path) await Deno.remove(path).catch(() => {});
    }
  }

  async function notify(mid: string, jpeg: Uint8Array | null) {
    try {
      await runtime.changed(mid, jpeg);
    } catch (error) {
      // LINE already accepted the change; local copies refresh later.
      console.error("[my profile refresh]", error);
    }
  }

  async function get() {
    const { client, mid } = session();
    const profile = await client.getMyProfile();
    check(client, mid);
    return {
      accountMid: mid,
      displayName: profile.displayName ?? "",
      statusMessage: profile.statusMessage ?? "",
    };
  }

  function update(input: { displayName?: unknown; statusMessage?: unknown }) {
    return exclusive(async () => {
      const { client, mid } = session();
      const change: { displayName?: string; statusMessage?: string } = {};
      if (typeof input.displayName === "string") {
        const name = input.displayName.trim();
        if (!name || [...name].length > NAME_MAX) {
          throw new Error("my_profile_name_invalid");
        }
        change.displayName = name;
      }
      if (typeof input.statusMessage === "string") {
        const status = input.statusMessage.trim();
        if ([...status].length > STATUS_MAX) {
          throw new Error("my_profile_status_invalid");
        }
        change.statusMessage = status;
      }
      if (Object.keys(change).length === 0) {
        throw new Error("my_profile_nothing_to_change");
      }
      await client.updateMyProfile(change);
      check(client, mid);
      // Later payloads are built from this cached copy.
      if (client.base.profile) Object.assign(client.base.profile, change);
      await notify(mid, null);
      return { accountMid: mid, ...change };
    });
  }

  async function sourcePath(input: { path?: unknown; stickerId?: unknown }) {
    const stickerId = String(input.stickerId ?? "");
    if (!/^\d{1,20}$/.test(stickerId)) return String(input.path ?? "");
    const path = await runtime.stickerImage(stickerId);
    if (!path) throw new Error("my_profile_sticker_unavailable");
    return path;
  }

  function prepare(
    input: {
      path?: unknown;
      stickerId?: unknown;
      startMs?: unknown;
      fit?: unknown;
    },
  ): Promise<PreparedAvatar> {
    return exclusive(async () => {
      const { client, mid } = session();
      const path = await sourcePath(input);
      const stat = await Deno.stat(path).catch(() => null);
      if (!path.startsWith("/") || !stat?.isFile) {
        throw new Error("my_profile_media_invalid");
      }
      if (stat.size > SOURCE_MAX_BYTES) {
        throw new Error("my_profile_media_too_large");
      }
      const media = await probeMedia(path);
      const fit = input.fit === "contain" ? "contain" : "cover";
      await discard();
      await Deno.mkdir(runtime.workDir, { recursive: true });
      const token = crypto.randomUUID();
      const imagePath = join(runtime.workDir, `my-avatar-${token}.jpg`);
      let videoPath: string | null = null;
      let range = { startMs: 0, durationMs: 0, loops: 1 };
      try {
        if (media.animated) {
          range = clipRange(media.durationMs, Number(input.startMs));
          videoPath = join(runtime.workDir, `my-avatar-${token}.mp4`);
          await tool("ffmpeg", [
            "-y",
            "-v",
            "error",
            ...LOCAL_ONLY,
            "-ss",
            (range.startMs / 1000).toFixed(3),
            "-i",
            path,
            "-filter_complex",
            squareFilter(fit, { loops: range.loops, frames: media.frames }),
            "-map",
            "[out]",
            "-t",
            (range.durationMs / 1000).toFixed(3),
            "-an",
            "-c:v",
            "libx264",
            "-profile:v",
            "main",
            "-crf",
            "23",
            "-maxrate",
            "2M",
            "-bufsize",
            "4M",
            "-movflags",
            "+faststart",
            videoPath,
          ]);
          if ((await Deno.stat(videoPath)).size > VIDEO_MAX_BYTES) {
            throw new Error("my_profile_media_too_large");
          }
        }
        // The still shown wherever the video is not playing.
        await tool("ffmpeg", [
          "-y",
          "-v",
          "error",
          ...LOCAL_ONLY,
          "-i",
          videoPath ?? path,
          ...(videoPath
            ? []
            : ["-filter_complex", squareFilter(fit), "-map", "[out]"]),
          "-frames:v",
          "1",
          "-q:v",
          "2",
          imagePath,
        ]);
        check(client, mid);
      } catch (error) {
        await Deno.remove(imagePath).catch(() => {});
        if (videoPath) await Deno.remove(videoPath).catch(() => {});
        throw error;
      }
      const result: PreparedAvatar = {
        token,
        kind: videoPath ? "video" : "image",
        imagePath,
        videoPath,
        sourceDurationMs: media.durationMs,
        startMs: range.startMs,
        durationMs: range.durationMs,
      };
      prepared = { ...result, mid };
      return result;
    });
  }

  async function post(
    client: Client,
    obsPath: string,
    data: Uint8Array,
    params: Record<string, string>,
  ) {
    const headers: Record<string, string> = {
      ...client.base.request.getHeader("POST"),
      "content-type": "application/octet-stream",
      "X-Obs-Params": Buffer.from(JSON.stringify(params)).toString("base64"),
    };
    const response = await client.base.fetch(
      `${client.base.obs.prefix}r/${obsPath}`,
      { method: "POST", headers, body: new Blob([data as BlobPart]) },
    );
    await response.body?.cancel();
    if (!response.ok) {
      console.error("[my profile upload]", obsPath, response.status);
      throw new Error("my_profile_upload_failed");
    }
  }

  function apply(token: unknown) {
    return exclusive(async () => {
      const { client, mid } = session();
      const ready = prepared;
      if (!ready || ready.token !== token || ready.mid !== mid) {
        throw new Error("my_profile_preview_expired");
      }
      const jpeg = await Deno.readFile(ready.imagePath);
      const still = { oid: mid, ver: "2.0", type: "image", name: "avatar.jpg" };
      if (ready.videoPath) {
        const video = await Deno.readFile(ready.videoPath);
        check(client, mid);
        // Video first, then its still tagged as belonging to the video.
        await post(client, `talk/vp/${mid}`, video, {
          oid: mid,
          ver: "2.0",
          type: "video",
          cat: "vp.mp4",
          name: "avatar.mp4",
        });
        check(client, mid);
        await post(client, `talk/p/${mid}`, jpeg, { ...still, cat: "vp.mp4" });
      } else {
        check(client, mid);
        await post(client, `talk/p/${mid}`, jpeg, still);
      }
      check(client, mid);
      await notify(mid, jpeg);
      await discard();
      return { accountMid: mid, kind: ready.kind };
    });
  }

  return { get, update, prepare, apply, discard };
}
