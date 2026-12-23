import { assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import {
  coverObjectId,
  coverVideoId,
  createProfileCover,
} from "../src/profile_cover.ts";

const JPEG = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]);
const MP4 = new TextEncoder().encode("\0\0\0\x18ftypisom-video");

function fixture(workDir: string) {
  const urls: string[] = [];
  const publicHeaders: unknown[] = [];
  const lookupMids: unknown[] = [];
  let reply: unknown = {
    code: 0,
    result: { coverObsInfo: { objectId: "c1" } },
  };
  let privateStatus = 200;
  const client = {
    base: {
      channel: {
        approveChannelAndIssueChannelToken: () =>
          Promise.resolve({ channelAccessToken: "channel-token" }),
      },
      request: {
        userAgent: "ua",
        systemType: "app",
        getHeader: () => ({ "x-line-access": "secret" }),
      },
      obs: { prefix: "https://obs.invalid/" },
      fetch: (url: string, init: { headers: Record<string, string> }) => {
        urls.push(url);
        if (url.includes(".json")) {
          lookupMids.push(init.headers["x-line-mid"]);
          return Promise.resolve(Response.json(reply));
        }
        const file = url.includes("/myhome/vc/") ? MP4 : JPEG;
        return Promise.resolve(
          new Response(privateStatus === 200 ? file : null, {
            status: privateStatus,
          }),
        );
      },
    },
  } as unknown as Client;
  let current: Client | null = client;
  const service = createProfileCover({
    getClient: () => current,
    selfMid: () => "u-self",
    workDir,
    fetchPublic: (url, init) => {
      urls.push(String(url));
      publicHeaders.push(init?.headers);
      return Promise.resolve(new Response(JPEG));
    },
  });
  return {
    service,
    urls,
    publicHeaders,
    lookupMids,
    setReply: (v: unknown) => (reply = v),
    setPrivateStatus: (v: number) => (privateStatus = v),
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

Deno.test("cover id is read from the known reply shapes", () => {
  assertEquals(coverObjectId({ result: { objectId: "a1" } }), "a1");
  assertEquals(coverObjectId({ result: { coverObjectId: "b2" } }), "b2");
  assertEquals(
    coverObjectId({ result: { homeInfo: { objectId: "c3" } } }),
    "c3",
  );
  assertEquals(coverObjectId({ result: { objectId: "../secret" } }), null);
  assertEquals(coverObjectId({ result: null }), null);
  assertEquals(coverObjectId("nonsense"), null);
});

Deno.test("cover is downloaded and kept for the next time", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    const first = await f.service.get();
    assertEquals(await Deno.readFile(first.coverPath!), JPEG);
    assertEquals(f.urls.at(-1), "https://obs.invalid/r/myhome/c/c1");
    // A later failure keeps showing the stored copy.
    f.setReply({ code: 500 });
    assertEquals((await f.service.get()).coverPath, first.coverPath);
  }));

Deno.test("public cover address is tried without session headers", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.setPrivateStatus(404);
    const result = await f.service.get();
    assertEquals(await Deno.readFile(result.coverPath!), JPEG);
    assertEquals(f.publicHeaders, [undefined]);
  }));

Deno.test("an account without a readable cover has none", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.setReply({ code: 0, result: {} });
    assertEquals((await f.service.get()).coverPath, null);
    f.logout();
    await assertRejects(
      () => f.service.get(),
      Error,
      "my_profile_not_logged_in",
    );
  }));

Deno.test("a video cover is downloaded once", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.setReply({
      code: 0,
      result: {
        coverObsInfo: { objectId: "c1" },
        videoCoverObsInfo: { objectId: "v1" },
      },
    });
    const first = await f.service.video();
    assertEquals(await Deno.readFile(first.videoPath!), MP4);
    assertEquals(f.urls.at(-1), "https://obs.invalid/r/myhome/vc/v1");
    assertEquals((await f.service.video()).videoPath, first.videoPath);
    const downloads = f.urls.filter((url) => url.includes("/myhome/vc/"));
    assertEquals(downloads.length, 1);
  }));

Deno.test("a picture cover has no video", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    assertEquals((await f.service.video()).videoPath, null);
    assertEquals(
      coverVideoId({ result: { videoCoverObsInfo: { objectId: "../x" } } }),
      null,
    );
  }));

Deno.test("someone else's cover is asked for as the signed-in user", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    f.setReply({
      code: 0,
      result: {
        coverObsInfo: { objectId: "c9" },
        videoCoverObsInfo: { objectId: "v9" },
      },
    });
    const [cover, video] = await Promise.all([
      f.service.get("u-friend"),
      f.service.video("u-friend"),
    ]);
    assertEquals(cover.mid, "u-friend");
    assertEquals(await Deno.readFile(cover.coverPath!), JPEG);
    assertEquals(await Deno.readFile(video.videoPath!), MP4);
    // Both share one lookup, for the friend but in the user's own name.
    const lookups = f.urls.filter((url) => url.includes(".json"));
    assertEquals(lookups.length, 1);
    assertEquals(lookups[0].endsWith("homeId=u-friend"), true);
    assertEquals(f.lookupMids, ["u-self"]);
    // The same cover is not downloaded again.
    await f.service.get("u-friend");
    assertEquals(f.urls.filter((url) => url.endsWith("/c/c9")).length, 1);
    // One person's cover never stands in for another's.
    f.setReply({ code: 500 });
    assertEquals((await f.service.get("u-other")).coverPath, null);
    assertEquals((await f.service.get()).coverPath, null);
  }));

Deno.test("covers are only looked up for users", () =>
  withDir(async (dir) => {
    const f = fixture(dir);
    for (const mid of ["../u", "c-group", null]) {
      await assertRejects(
        () => f.service.get(mid),
        Error,
        "user_profile_invalid_user",
      );
    }
    assertEquals(f.urls, []);
  }));
