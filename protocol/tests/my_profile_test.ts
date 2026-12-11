import { assert, assertEquals, assertRejects } from "@std/assert";
import { join } from "@std/path";
import { Buffer } from "node:buffer";
import type { Client } from "@evex/linejs";
import {
  CLIP_MAX_MS,
  clipRange,
  createMyProfile,
  probeMedia,
} from "../src/my_profile.ts";

type Upload = { url: string; params: Record<string, string>; size: number };

function fixture(workDir: string, stickers: Record<string, string> = {}) {
  const uploads: Upload[] = [];
  const updates: unknown[] = [];
  const changes: [string, boolean][] = [];
  let status = 201;
  const client = {
    getMyProfile: () =>
      Promise.resolve({ displayName: "Me", statusMessage: "hi" }),
    updateMyProfile: (change: unknown) => {
      updates.push(change);
      return Promise.resolve();
    },
    base: {
      profile: { displayName: "Me" },
      obs: { prefix: "https://obs.invalid/" },
      request: { getHeader: () => ({}) },
      fetch: (url: string, init: RequestInit) => {
        const headers = init.headers as Record<string, string>;
        uploads.push({
          url,
          params: JSON.parse(
            Buffer.from(headers["X-Obs-Params"], "base64").toString(),
          ),
          size: (init.body as Blob).size,
        });
        return Promise.resolve(new Response(null, { status }));
      },
    },
  } as unknown as Client;
  let current: Client | null = client;
  const service = createMyProfile({
    getClient: () => current,
    selfMid: () => "u-self",
    workDir,
    stickerImage: (id) => Promise.resolve(stickers[id] ?? null),
    changed: (mid, jpeg) => {
      changes.push([mid, jpeg !== null]);
      return Promise.resolve();
    },
  });
  return {
    service,
    client,
    uploads,
    updates,
    changes,
    setStatus: (v: number) => (status = v),
    logout: () => (current = null),
  };
}

async function make(path: string, args: string[]) {
  const { success } = await new Deno.Command("ffmpeg", {
    args: ["-y", "-v", "error", ...args, path],
  }).output();
  assert(success, `ffmpeg could not create ${path}`);
}

const source = (spec: string) => ["-f", "lavfi", "-i", spec];

async function videoInfo(path: string) {
  const output = await new Deno.Command("ffprobe", {
    args: [
      "-v",
      "error",
      "-show_entries",
      "stream=width,height,codec_name:format=duration",
      "-of",
      "json",
      path,
    ],
  }).output();
  return JSON.parse(new TextDecoder().decode(output.stdout));
}

async function withDir(work: (dir: string) => Promise<void>) {
  const dir = await Deno.makeTempDir();
  try {
    await work(dir);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
}

Deno.test("clip range stays under six seconds and repeats short loops", () => {
  assertEquals(clipRange(20_000, 4_000), {
    startMs: 4_000,
    durationMs: CLIP_MAX_MS,
    loops: 1,
  });
  // A start near the end is pulled back so the clip keeps its full length.
  assertEquals(clipRange(8_000, 7_500).startMs, 8_000 - CLIP_MAX_MS);
  assertEquals(clipRange(3_000, 1_000), {
    startMs: 0,
    durationMs: 3_000,
    loops: 1,
  });
  assertEquals(clipRange(600, 0), {
    startMs: 0,
    durationMs: 2_400,
    loops: 4,
  });
  assertEquals(clipRange(20_000, NaN).startMs, 0);
});

Deno.test("profile update validates and sends only changed fields", async () => {
  const f = fixture("/nonexistent");
  await assertRejects(
    () => f.service.update({ displayName: "  " }),
    Error,
    "my_profile_name_invalid",
  );
  await assertRejects(
    () => f.service.update({ displayName: "x".repeat(21) }),
    Error,
    "my_profile_name_invalid",
  );
  await assertRejects(
    () => f.service.update({ statusMessage: "x".repeat(501) }),
    Error,
    "my_profile_status_invalid",
  );
  await assertRejects(
    () => f.service.update({}),
    Error,
    "my_profile_nothing_to_change",
  );
  assertEquals(f.updates, []);
  await f.service.update({ statusMessage: "" });
  await f.service.update({ displayName: " Tên mới " });
  assertEquals(f.updates, [
    { statusMessage: "" },
    { displayName: "Tên mới" },
  ]);
  assertEquals(f.client.base.profile?.displayName, "Tên mới");
});

Deno.test("still picture is cropped square and uploaded once", () =>
  withDir(async (dir) => {
    const input = join(dir, "photo.png");
    await make(input, [...source("color=red:s=900x300"), "-frames:v", "1"]);
    const f = fixture(join(dir, "work"));
    const ready = await f.service.prepare({ path: input });
    assertEquals(ready.kind, "image");
    assertEquals(ready.videoPath, null);
    const info = await videoInfo(ready.imagePath);
    assertEquals([info.streams[0].width, info.streams[0].height], [640, 640]);
    assertEquals(f.uploads, []);
    await f.service.apply(ready.token);
    assertEquals(f.uploads.map((u) => u.url), [
      "https://obs.invalid/r/talk/p/u-self",
    ]);
    assertEquals(f.uploads[0].params.cat, undefined);
    assertEquals(f.changes, [["u-self", true]]);
    await assertRejects(
      () => f.service.apply(ready.token),
      Error,
      "my_profile_preview_expired",
    );
  }));

Deno.test("long video is trimmed and uploaded before its still", () =>
  withDir(async (dir) => {
    const input = join(dir, "clip.mp4");
    await make(input, [...source("testsrc=s=320x240:r=25:d=9"), "-an"]);
    const f = fixture(join(dir, "work"));
    const ready = await f.service.prepare({ path: input, startMs: 2_000 });
    assertEquals(ready.kind, "video");
    assertEquals(ready.startMs, 2_000);
    const info = await videoInfo(ready.videoPath!);
    assertEquals(info.streams.length, 1);
    assertEquals(info.streams[0].codec_name, "h264");
    assert(Number(info.format.duration) < 6);
    await f.service.apply(ready.token);
    assertEquals(
      f.uploads.map((u) => [u.url, u.params.type, u.params.cat]),
      [
        ["https://obs.invalid/r/talk/vp/u-self", "video", "vp.mp4"],
        ["https://obs.invalid/r/talk/p/u-self", "image", "vp.mp4"],
      ],
    );
  }));

for (const format of ["gif", "apng"]) {
  Deno.test(`short ${format} sticker becomes a looped video`, () =>
    withDir(async (dir) => {
      const input = join(dir, format === "gif" ? "s.gif" : "s.png");
      await make(input, [
        ...source("testsrc=s=200x180:r=10:d=0.8"),
        "-f",
        format,
        ...(format === "apng" ? ["-plays", "0"] : []),
      ]);
      assert((await probeMedia(input)).animated);
      const f = fixture(join(dir, "work"));
      const ready = await f.service.prepare({ path: input, fit: "contain" });
      assertEquals(ready.kind, "video");
      const info = await videoInfo(ready.videoPath!);
      const seconds = Number(info.format.duration);
      assert(seconds >= 1.8 && seconds < 6, `${seconds}`);
    }));
}

Deno.test("rejected upload is reported and can be retried", () =>
  withDir(async (dir) => {
    const input = join(dir, "photo.png");
    await make(input, [...source("color=blue:s=64x64"), "-frames:v", "1"]);
    const f = fixture(join(dir, "work"));
    const ready = await f.service.prepare({ path: input });
    f.setStatus(403);
    await assertRejects(
      () => f.service.apply(ready.token),
      Error,
      "my_profile_upload_failed",
    );
    assertEquals(f.changes, []);
    f.setStatus(201);
    await f.service.apply(ready.token);
    assertEquals(f.changes.length, 1);
  }));

Deno.test("a LINE sticker is resolved to its local file", () =>
  withDir(async (dir) => {
    const input = join(dir, "sticker.png");
    await make(input, [...source("color=green:s=120x100"), "-frames:v", "1"]);
    const f = fixture(join(dir, "work"), { "123": input });
    const ready = await f.service.prepare({ stickerId: "123", fit: "contain" });
    assertEquals(ready.kind, "image");
    await assertRejects(
      () => f.service.prepare({ stickerId: "999" }),
      Error,
      "my_profile_sticker_unavailable",
    );
  }));

Deno.test("unreadable files and signed-out sessions are refused", () =>
  withDir(async (dir) => {
    const input = join(dir, "broken.png");
    await Deno.writeTextFile(input, "not an image");
    const f = fixture(join(dir, "work"));
    await assertRejects(
      () => f.service.prepare({ path: input }),
      Error,
      "my_profile_media_invalid",
    );
    await assertRejects(
      () => f.service.prepare({ path: "https://example.invalid/a.png" }),
      Error,
      "my_profile_media_invalid",
    );
    f.logout();
    await assertRejects(
      () => f.service.prepare({ path: input }),
      Error,
      "my_profile_not_logged_in",
    );
  }));
