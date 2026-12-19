import { assert, assertEquals, assertRejects } from "@std/assert";
import { Buffer } from "node:buffer";
import type { Client } from "@evex/linejs";
import { createRetainedUnsent } from "../src/retained_unsent.ts";
import { createUnsendService } from "../src/unsend.ts";
import { withReplyPreviews } from "../src/replies.ts";

type Json = Record<string, unknown>;
const KEY = Buffer.alloc(32, 7);
const message = (id = "100", time = 100): Json => ({
  id,
  from: "u-peer",
  to: "u-self",
  mine: false,
  text: "受信した本文\n🙂",
  createdTime: time,
  contentType: "NONE",
});

function fixture(
  dataDir: string,
  options: { enabled?: boolean; key?: Buffer | null } = {},
) {
  let account = "u-self";
  let on = options.enabled ?? true;
  let disk: Json | undefined;
  let diskRead: () => Promise<Json | undefined> = () => Promise.resolve(disk);
  const events: Json[] = [];
  const calls: unknown[] = [];
  const config = {
    dataDir,
    enabled: () => on,
    selfMid: () => account,
    cacheKey: options.key === undefined ? KEY : options.key,
    normType: (value: unknown) => String(value ?? "NONE").toUpperCase(),
    peekDisk: () => diskRead(),
  };
  const keep = createRetainedUnsent(config);
  const service = createUnsendService({
    dataDir,
    retained: keep,
    getClient: () =>
      ({
        base: {
          profile: { mid: account },
          getReqseq: () => Promise.resolve(7),
          talk: {
            unsendMessage: (args: unknown) => {
              calls.push(args);
              return Promise.resolve();
            },
          },
        },
      }) as unknown as Client,
    findMessage: () =>
      Promise.resolve({
        ...message("200"),
        from: account,
        to: "u-peer",
        mine: true,
      }),
    changed: () => Promise.resolve(),
    emit: (event: string, data: Json) => events.push({ event, ...data }),
  });
  const file = (value = account) => `${dataDir}/retained-unsent-${value}.json`;
  return {
    keep,
    service,
    events,
    calls,
    file,
    restart: () => createRetainedUnsent(config),
    setEnabled: (value: boolean) => (on = value),
    account: (value: string) => (account = value),
    disk: (value: Json | undefined) => (disk = value),
    diskRead: (value: typeof diskRead) => (diskRead = value),
    cancel: async (id = "100", chat = "u-peer") => {
      assert(service.handleOperation({ type: 65, param1: chat, param2: id }));
      await service.flush();
    },
    shown: async (chat = "u-peer", messages: Json[] = []) =>
      await keep.merge(account, chat, await service.mask(chat, messages), true),
  };
}

async function exists(path: string) {
  try {
    await Deno.stat(path);
    return true;
  } catch {
    return false;
  }
}

Deno.test("received text is kept with the marker, survives restart and server removal", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    const original = message();
    f.keep.observe("u-peer", [original]);
    await f.cancel();
    await f.cancel();
    assertEquals(f.events.length, 1);
    assertEquals(f.calls, []);
    assertEquals((f.events[0].retainedMessage as Json).text, original.text);
    assertEquals((f.events[0].retainedMessage as Json).unsentRetained, true);

    // The server no longer returns the message; the kept copy comes back.
    const [shown] = await f.shown("u-peer", []);
    assertEquals(shown.text, original.text);
    assertEquals(shown.unsentRetained, true);
    assertEquals(shown.unsentAccountMid, "u-self");
    assertEquals(shown.contentType, "NONE");

    const restarted = f.restart();
    assertEquals(
      (await restarted.get("u-self", "u-peer", "100"))?.text,
      original.text,
    );
    const restored = await restarted.merge("u-self", "u-peer", [
      message("99", 99),
    ], true);
    assertEquals(restored.map((m) => m.id), ["99", "100"]);
    if (Deno.build.os !== "windows") {
      assertEquals((await Deno.stat(f.file())).mode! & 0o777, 0o600);
    }
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("the kept file is encrypted with the message cache key", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    const raw = await Deno.readFile(f.file());
    assertEquals(new TextDecoder().decode(raw.subarray(0, 4)), "LGC1");
    assertEquals(new TextDecoder().decode(raw).includes("受信した本文"), false);
    assertEquals(
      (await f.restart().get("u-self", "u-peer", "100"))?.text,
      message().text,
    );
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("flag off: unsend removes the message and writes no retained copy", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir, { enabled: false });
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    assertEquals(f.events.length, 1);
    assertEquals(f.events[0].retainedMessage, undefined);
    assertEquals(
      (await f.service.mask("u-peer", [message()]))[0].contentType,
      "UNSENT",
    );
    assertEquals(await f.keep.get("u-self", "u-peer", "100"), undefined);
    assertEquals(await exists(f.file()), false);
    assertEquals(await exists(f.file("u-other")), false);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("turning the flag off stops new copies; stored copies stay put until the user clears them", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message("100", 100)]);
    await f.cancel("100");
    assertEquals(await exists(f.file()), true);
    const before = await Deno.readFile(f.file());

    f.setEnabled(false);
    f.keep.forget();
    f.keep.observe("u-peer", [message("101", 101)]);
    await f.cancel("101");
    assertEquals(
      await Deno.readFile(f.file()),
      before,
      "nothing new is written while off",
    );
    assertEquals(await f.keep.get("u-self", "u-peer", "100"), undefined);
    assertEquals((await f.shown()).some((m) => m.unsentRetained), false);

    f.setEnabled(true);
    assertEquals(
      (await f.keep.get("u-self", "u-peer", "100"))?.text,
      message().text,
    );
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("own unsends are never kept, even when the setting is on", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.service.unsend("u-peer", "200", 1);
    assertEquals(f.calls.length, 1);
    assertEquals(f.events[0].retainedMessage, undefined);
    assertEquals(await f.keep.get("u-self", "u-peer", "200"), undefined);
    assertEquals(await exists(f.file()), false);
    assertEquals(
      (await f.service.mask("u-peer", [{
        ...message("200"),
        from: "u-self",
        mine: true,
      }]))[0].contentType,
      "UNSENT",
    );
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("copies stay with their account and chat; another account never sees them", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    assertEquals(await f.keep.get("u-other", "u-peer", "100"), undefined);
    assertEquals(await f.keep.get("u-self", "u-other", "100"), undefined);
    assertEquals(await f.keep.merge("u-other", "u-peer", [], true), []);

    f.account("u-other");
    // Signed in as u-other, the merge reads only u-other's (empty) store.
    const foreign = (await f.keep.merge("u-other", "u-peer", [{
      ...message(),
      contentType: "UNSENT",
      text: "",
    }], true))[0];
    assertEquals(foreign.unsentRetained, undefined);
    assertEquals(foreign.text, "");
    f.account("u-self");
    assertEquals((await f.keep.merge("u-self", "u-peer", [], true)).length, 1);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("an account switch during capture writes nothing for either account", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    const gate = Promise.withResolvers<Json | undefined>();
    f.diskRead(() => gate.promise);
    f.service.handleOperation({ type: 65, param1: "u-peer", param2: "100" });
    await new Promise((r) => setTimeout(r, 20));
    f.account("u-other");
    gate.resolve(message());
    await f.service.flush();
    assertEquals(f.events, []);
    assertEquals(await exists(f.file()), false);
    assertEquals(await f.keep.get("u-other", "u-peer", "100"), undefined);
    assertEquals(await f.keep.get("u-self", "u-peer", "100"), undefined);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("photos, stickers, files and media are never kept", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    for (
      const [id, extra] of [
        ["101", {
          contentType: "IMAGE",
          imagePath: "/cached/photo.png",
          imageUrl: "https://example.invalid/x",
        }],
        ["102", {
          contentType: "STICKER",
          stickerId: "123",
          imagePath: "/cached/s.png",
        }],
        ["103", {
          contentType: "FILE",
          fileName: "a.pdf",
          filePath: "/cached/a.pdf",
        }],
        ["104", { contentType: "VIDEO", text: "" }],
        ["105", { decryptionFailed: true }],
        ["106", { mine: true }],
        ["107", { from: "u-self", to: "u-peer" }],
        ["108", { chatEvent: { type: "x" } }],
      ] as const
    ) {
      f.keep.observe("u-peer", [{ ...message(id), ...extra }]);
      await f.cancel(id);
      assertEquals(await f.keep.get("u-self", "u-peer", id), undefined, id);
    }
    assertEquals(f.calls.length, 0);
    assertEquals(await exists(f.file()), false);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("kept quotes are not copied; replies to a kept message show no quoted text", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    const original = {
      ...message(),
      replyTo: {
        messageId: "99",
        text: "保存コピーへ複製しない引用文",
        mine: true,
      },
    };
    f.keep.observe("u-peer", [original]);
    await f.cancel();
    const saved = JSON.stringify(
      await f.restart().get("u-self", "u-peer", "100"),
    );
    assertEquals(saved.includes("保存コピーへ複製しない引用文"), false);
    assertEquals(
      await Deno.readTextFile(f.file()).then(
        (t) => t.includes("保存コピーへ複製しない引用文"),
        () => false,
      ),
      false,
    );

    const [kept] = await f.shown();
    assertEquals(kept.replyTo, { messageId: "99" });
    const reply = withReplyPreviews([
      kept,
      {
        ...message("101", 101),
        from: "u-self",
        to: "u-peer",
        mine: true,
        replyTo: { messageId: "100" },
      },
    ]);
    assertEquals(reply[1].replyTo, {
      messageId: "100",
      text: "",
      from: "u-peer",
      mine: false,
      contentType: "UNAVAILABLE",
    });
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("cache clear removes every kept copy and does not bring the text back", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    await f.keep.clear();
    assertEquals(await f.keep.get("u-self", "u-peer", "100"), undefined);
    assertEquals(
      (await f.service.mask("u-peer", [message()]))[0].contentType,
      "UNSENT",
    );
    await assertRejects(() => Deno.stat(f.file()), Deno.errors.NotFound);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("clearing one account leaves the other account's copies alone", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    f.account("u-other");
    f.keep.observe("u-peer", [{ ...message("300", 300), to: "u-other" }]);
    await f.cancel("300");
    assertEquals(
      (await f.keep.get("u-other", "u-peer", "300"))?.text,
      message().text,
    );
    await f.keep.clearAccount("u-other");
    assertEquals(await f.keep.get("u-other", "u-peer", "300"), undefined);
    assertEquals(await exists(f.file("u-other")), false);
    f.account("u-self");
    assertEquals(
      (await f.keep.get("u-self", "u-peer", "100"))?.text,
      message().text,
    );
    await f.keep.clearAccount("u-self");
    assertEquals(await f.keep.get("u-self", "u-peer", "100"), undefined);
    assertEquals(await exists(f.file()), false);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("a damaged store is reported, not replaced", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const file = `${dir}/retained-unsent-u-self.json`;
    await Deno.writeTextFile(file, "broken");
    const f = fixture(dir);
    f.keep.observe("u-peer", [message()]);
    await f.cancel();
    assertEquals(await Deno.readTextFile(file), "broken");
    assertEquals(
      (await f.service.mask("u-peer", [message()]))[0].contentType,
      "UNSENT",
    );
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("group text is kept in its own group only", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("c-group", [{ ...message(), to: "c-group" }]);
    await f.cancel("100", "c-group");
    const kept = (await f.keep.merge("u-self", "c-group", [], true))[0];
    assertEquals(kept.text, message().text);
    assertEquals(await f.keep.merge("u-other", "c-group", [], true), []);
    assertEquals(await f.keep.merge("u-self", "c-other", [], true), []);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("older pages get only the kept copies inside their time window; the newest page also gets later ones", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    f.keep.observe("u-peer", [message("100", 100), message("300", 300)]);
    await f.cancel("100");
    await f.cancel("300");
    const older = await f.keep.merge("u-self", "u-peer", [
      message("50", 50),
      message("120", 120),
    ], false);
    assertEquals(older.map((m) => m.id), ["50", "100", "120"]);
    const latest = await f.keep.merge("u-self", "u-peer", [
      message("50", 50),
      message("120", 120),
    ], true);
    assertEquals(latest.map((m) => m.id), ["50", "100", "120", "300"]);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

const PHOTO = new Uint8Array([0xff, 0xd8, 0xff, ...new Array(64).fill(9)]);
const photo = (id = "100"): Json => ({
  ...message(id),
  contentType: "IMAGE",
  text: "[Image]",
});

async function photoFixture(dir: string) {
  const source = `${dir}/downloaded.jpg`;
  await Deno.writeFile(source, PHOTO);
  let downloaded: string | null = source;
  const keep = createRetainedUnsent({
    dataDir: dir,
    enabled: () => true,
    selfMid: () => "u-self",
    cacheKey: KEY,
    normType: (value: unknown) => String(value ?? "NONE").toUpperCase(),
    peekDisk: () => Promise.resolve(undefined),
    peekPhoto: () => Promise.resolve(downloaded),
  });
  return {
    keep,
    source,
    missing: () => downloaded = null,
    master: `${dir}/retained-unsent-photos-u-self/u-peer-100.bin`,
  };
}

Deno.test("a downloaded photo is kept encrypted and shown after the cache loses it", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = await photoFixture(dir);
    f.keep.observe("u-peer", [photo()]);
    const kept = (await f.keep.capture("u-self", "u-peer", "100"))!;
    assertEquals(kept.unsentRetained, true);
    assertEquals(kept.imagePath, kept.filePath);
    assert(String(kept.imagePath).endsWith(".full.jpg"));
    assert(!Buffer.from(await Deno.readFile(f.master)).includes(PHOTO));

    await Deno.remove(f.source);
    await f.keep.wipeViews();
    assert(!await exists(String(kept.imagePath)));
    const [shown] = await f.keep.merge("u-self", "u-peer", [], true);
    assertEquals(await Deno.readFile(String(shown.imagePath)), PHOTO);

    await f.keep.clearAccount("u-self");
    assert(!await exists(f.master));
    assert(!await exists(String(shown.imagePath)));
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("a photo that was never downloaded is not kept", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = await photoFixture(dir);
    f.missing();
    f.keep.observe("u-peer", [photo()]);
    assertEquals(
      await f.keep.capture("u-self", "u-peer", "100"),
      undefined,
    );
    assertEquals(await f.keep.has("u-self", "u-peer", "100"), false);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("clearing the media cache removes kept photos and leaves kept text", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = await photoFixture(dir);
    f.keep.observe("u-peer", [photo(), message("101", 101)]);
    await f.keep.capture("u-self", "u-peer", "100");
    await f.keep.capture("u-self", "u-peer", "101");
    await f.keep.clearPhotos();
    assert(!await exists(f.master));
    const shown = await f.keep.merge("u-self", "u-peer", [], true);
    assertEquals(shown.map((m) => m.id), ["101"]);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("offline unsend keeps cached messages when present and leaves uncached ones as UNSENT", async () => {
  const dir = await Deno.makeTempDir();
  try {
    const f = fixture(dir);
    const cached = message("100", 100);
    f.disk(cached);

    // Cached message unsent while offline is kept when server returns UNSENT.
    const serverMessages: Json[] = [
      { ...cached, text: "", contentType: "UNSENT" },
      { ...message("101", 101), text: "", contentType: "UNSENT" },
    ];
    await f.service.reconcile("u-peer", serverMessages, [cached]);
    const shown = await f.keep.merge(
      "u-self",
      "u-peer",
      await f.service.mask("u-peer", serverMessages),
      true,
    );
    assertEquals(shown[0].unsentRetained, true);
    assertEquals(shown[0].text, cached.text);
    // Message sent and unsent while offline (no cache) stays UNSENT, not (none).
    assertEquals(shown[1].unsentRetained, undefined);
    assertEquals(shown[1].contentType, "UNSENT");
    assertEquals(shown[1].text, "");
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});
