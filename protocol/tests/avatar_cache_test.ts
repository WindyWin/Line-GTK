import { assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import { join } from "@std/path";
import { avatarRefreshMs, DAY_MS } from "../src/cache_policy.ts";
import { createMediaCache } from "../src/media_cache.ts";

// The cache checks the JPEG signature before replacing the previous file.
function jpeg(value: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(64).fill(value);
  bytes.set([0xff, 0xd8, 0xff]);
  return bytes;
}

async function fixture() {
  const dir = await Deno.makeTempDir();
  const mid = "u-contact";
  const path = join(dir, `${mid}.jpg`);
  let interval = DAY_MS;
  const lookups: string[] = [];
  const client = {
    base: {
      talk: {
        getContact: ({ mid }: { mid: string }) => {
          lookups.push(mid);
          return Promise.resolve({ picturePath: "/current" });
        },
      },
    },
  } as unknown as Client;
  const cache = createMediaCache({
    getClient: () => client,
    avatarRefreshMs: () => interval,
    avatarDir: dir,
    mediaDir: dir,
    thumbMax: 440,
    thumbBytes: 220_000,
    previewMaxEdge: 512,
    refetchMessageData: () => Promise.resolve(null),
  });
  await Deno.writeFile(path, jpeg(1));
  return {
    cache,
    lookups,
    mid,
    path,
    async setAge(hours: number) {
      const time = new Date(Date.now() - hours * 3_600_000);
      await Deno.utime(path, time, time);
    },
    setInterval(hours: number) {
      interval = avatarRefreshMs(hours);
    },
    dispose: () => Deno.remove(dir, { recursive: true }),
  };
}

Deno.test("expired legacy avatars fetch the current photo once and honor interval changes", async () => {
  const f = await fixture();
  const realFetch = globalThis.fetch;
  const requests: string[] = [];
  globalThis.fetch = (url) => {
    requests.push(String(url));
    return Promise.resolve(
      new Response(jpeg(2), {
        headers: { "content-type": "image/jpeg" },
      }),
    );
  };
  try {
    await f.setAge(23);
    assertEquals(await f.cache.refreshAvatar(f.mid, "/previous"), {
      path: f.path,
      refreshed: false,
    });
    assertEquals(requests, []);
    assertEquals(f.lookups, []);
    assertEquals(await Deno.readFile(f.path), jpeg(1));

    f.setInterval(6);
    const refresh = () => f.cache.refreshAvatar(f.mid, "/previous");
    const results = await Promise.all([refresh(), refresh()]);
    assertEquals(results, Array(2).fill({ path: f.path, refreshed: true }));
    assertEquals(f.lookups, [f.mid]);
    assertEquals(requests, ["https://profile.line-scdn.net/current"]);
    assertEquals(await Deno.readFile(f.path), jpeg(2));

    assertEquals((await refresh()).refreshed, false);
    assertEquals(requests.length, 1);
  } finally {
    globalThis.fetch = realFetch;
    await f.dispose();
  }
});

Deno.test("failed avatar refresh preserves the saved photo and remains retryable", async () => {
  const f = await fixture();
  const realFetch = globalThis.fetch;
  try {
    await f.setAge(25);
    const before = (await Deno.stat(f.path)).mtime;
    globalThis.fetch = () =>
      Promise.resolve(new Response(jpeg(3).slice(0, 16)));
    const refresh = () => f.cache.refreshAvatar(f.mid, "/fresh-profile", true);
    assertEquals(await refresh(), { path: f.path, refreshed: false });
    assertEquals(await Deno.readFile(f.path), jpeg(1));
    assertEquals((await Deno.stat(f.path)).mtime, before);

    globalThis.fetch = () => Promise.resolve(new Response(jpeg(3)));
    assertEquals(await refresh(), { path: f.path, refreshed: true });
    assertEquals(f.lookups, []);
    assertEquals(await Deno.readFile(f.path), jpeg(3));
  } finally {
    globalThis.fetch = realFetch;
    await f.dispose();
  }
});

Deno.test("clearing avatars waits for writes already in progress", async () => {
  const f = await fixture();
  const realFetch = globalThis.fetch;
  const requested = Promise.withResolvers<void>();
  const response = Promise.withResolvers<Response>();
  globalThis.fetch = () => {
    requested.resolve();
    return response.promise;
  };
  try {
    await f.setAge(25);
    const download = f.cache.refreshAvatar(f.mid, "/previous");
    await requested.promise;
    const clear = f.cache.clearAvatars(() => Deno.remove(f.path));
    response.resolve(new Response(jpeg(4)));
    await Promise.all([download, clear]);
    await assertRejects(() => Deno.stat(f.path), Deno.errors.NotFound);
  } finally {
    globalThis.fetch = realFetch;
    await f.dispose();
  }
});

Deno.test("a cached group photo is downloaded again when its picture path changes", async () => {
  const f = await fixture();
  const realFetch = globalThis.fetch;
  const requests: string[] = [];
  let photo = 2;
  let online = true;
  globalThis.fetch = (url) => {
    requests.push(String(url));
    return Promise.resolve(
      online ? new Response(jpeg(photo)) : new Response("", { status: 500 }),
    );
  };
  try {
    const path = join(f.path, "..", "c-group.jpg");
    await Deno.writeFile(path, jpeg(1));
    const refresh = (picturePath: string | null, replace = false) =>
      f.cache.refreshAvatar("c-group", picturePath, replace, replace);

    // Saved by an earlier version without its source path: fetched once.
    assertEquals(await refresh("/first"), { path, refreshed: true });
    assertEquals(await refresh("/first"), { path, refreshed: false });
    assertEquals(requests.length, 1);

    // Changed while the app was closed.
    photo = 3;
    assertEquals(await refresh("/second"), { path, refreshed: true });
    assertEquals(await Deno.readFile(path), jpeg(3));

    // A failed download keeps the old photo and is retried next time.
    online = false;
    assertEquals(await refresh("/third"), { path, refreshed: false });
    assertEquals(await Deno.readFile(path), jpeg(3));
    online = true;
    photo = 4;
    assertEquals(await refresh("/third"), { path, refreshed: true });
    assertEquals(await Deno.readFile(path), jpeg(4));

    // Without a path there is nothing to compare, so the photo stays.
    assertEquals(await refresh(null), { path, refreshed: false });
    assertEquals(requests.length, 4);

    // A live change event downloads even when the path looks the same.
    assertEquals(await refresh("/third", true), { path, refreshed: true });
    assertEquals(requests.length, 5);
  } finally {
    globalThis.fetch = realFetch;
    await f.dispose();
  }
});
