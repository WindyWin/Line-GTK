import { assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import { createProfileVideo } from "../src/profile_video.ts";

const MP4 = new TextEncoder().encode("\0\0\0\x18ftypisom-video");

function fixture(workDir: string) {
  const urls: string[] = [];
  const headers: unknown[] = [];
  let picturePath = "/hash-one";
  let reply = () => new Response(MP4);
  const client = {
    getMyProfile: () => Promise.resolve({ picturePath }),
  } as unknown as Client;
  let current: Client | null = client;
  const service = createProfileVideo({
    getClient: () => current,
    selfMid: () => "u-self",
    pictureOf: (mid) => Promise.resolve(`/picture-of-${mid}`),
    workDir,
    fetchPublic: (url, init) => {
      urls.push(String(url));
      headers.push(init?.headers);
      return Promise.resolve(reply());
    },
  });
  return {
    service,
    urls,
    headers,
    setPicture: (v: string) => (picturePath = v),
    setReply: (v: () => Response) => (reply = v),
    logout: () => (current = null),
  };
}

async function withDir(work: (dir: string) => Promise<void>) {
  const dir = await Deno.makeTempDir();
  try {
    await work(dir);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
}

Deno.test("video picture is downloaded once for each picture", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    const first = await f.service.get();
    assertEquals(await Deno.readFile(first.videoPath!), MP4);
    assertEquals((await f.service.get()).videoPath, first.videoPath);
    assertEquals(f.urls, ["https://profile.line-scdn.net/hash-one/vp"]);
    assertEquals(f.headers, [undefined]);

    f.setPicture("/hash-two");
    const next = await f.service.get();
    assertEquals(next.videoPath === first.videoPath, false);
    assertEquals(f.urls.length, 2);
  }));

Deno.test("a still picture has no video", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.setReply(() => new Response(null, { status: 404 }));
    assertEquals((await f.service.get()).videoPath, null);
    // Anything that is not a video is not kept.
    f.setReply(() => new Response("<html></html>"));
    assertEquals((await f.service.get()).videoPath, null);
    f.setPicture("");
    assertEquals((await f.service.get()).videoPath, null);
    assertEquals(f.urls.length, 2);
  }));

Deno.test("video picture needs a signed-in account", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.logout();
    await assertRejects(
      () => f.service.get(),
      Error,
      "my_profile_not_logged_in",
    );
  }));

Deno.test("someone else's video picture comes from their own picture", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    const video = await f.service.get("u-friend");
    assertEquals(await Deno.readFile(video.videoPath!), MP4);
    assertEquals(f.urls, [
      "https://profile.line-scdn.net/picture-of-u-friend/vp",
    ]);
    await assertRejects(
      () => f.service.get("c-group"),
      Error,
      "user_profile_invalid_user",
    );
  }));
