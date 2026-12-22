import { assertEquals, assertRejects } from "@std/assert";
import type { Client } from "@evex/linejs";
import { BaseClient } from "@evex/linejs/base";
import { join } from "@std/path";
import {
  AuthStore,
  isAppTypeMismatchError,
  loginInit,
  restoreSessionWithFallback,
} from "../src/auth.ts";

Deno.test("auth lifecycle uses private files", async () => {
  const directory = await Deno.makeTempDir({ prefix: "line-gtk-auth-" });
  try {
    const store = new AuthStore(directory);
    assertEquals(await store.loadToken(), null);
    await store.save("secret-token", "ANDROIDSECONDARY");
    assertEquals(await store.loadToken(), "secret-token");
    assertEquals(await store.loadDevice(), "ANDROIDSECONDARY");
    if (Deno.build.os !== "windows") {
      assertEquals((await Deno.stat(store.tokenPath)).mode! & 0o777, 0o600);
    }
    await store.clear();
    assertEquals(await store.loadToken(), null);
  } finally {
    await Deno.remove(directory, { recursive: true });
  }
});

const mismatch = () =>
  new Error(
    `Request internal failed, getProfile(/S4) -> ${
      JSON.stringify({
        code: "AUTHENTICATION_FAILED",
        reason: "ApplicationType mismatch",
      })
    }`,
  );

async function withStorage(run: (storagePath: string) => Promise<void>) {
  const directory = await Deno.makeTempDir({ prefix: "line-gtk-auth-fb-" });
  try {
    await run(join(directory, "storage.json"));
  } finally {
    await Deno.remove(directory, { recursive: true });
  }
}

Deno.test("ApplicationType mismatch retries once as the other secondary device", async () => {
  await withStorage(async (storagePath) => {
    for (
      const [start, expected] of [
        ["DESKTOPWIN", "ANDROIDSECONDARY"],
        ["ANDROIDSECONDARY", "DESKTOPWIN"],
      ] as const
    ) {
      const tried: string[] = [];
      const restored = await restoreSessionWithFallback(
        "fixture-token",
        start,
        storagePath,
        "26.6.2",
        (token, init) => {
          tried.push(init.device as string);
          if (init.device === start) return Promise.reject(mismatch());
          return Promise.resolve({ authToken: token } as Client);
        },
      );
      assertEquals(tried, [start, expected]);
      assertEquals(restored.device, expected);
      assertEquals(restored.client.authToken, "fixture-token");
    }
  });
});

Deno.test("other login errors are not retried with another device", async () => {
  await withStorage(async (storagePath) => {
    let calls = 0;
    await assertRejects(
      () =>
        restoreSessionWithFallback(
          "fixture-token",
          "DESKTOPWIN",
          storagePath,
          "26.6.2",
          () => {
            calls++;
            return Promise.reject(new Error("NOT_AUTHORIZED_DEVICE"));
          },
        ),
      Error,
      "NOT_AUTHORIZED_DEVICE",
    );
    assertEquals(calls, 1);
  });
});

Deno.test("a failed fallback reports the original mismatch error", async () => {
  await withStorage(async (storagePath) => {
    const tried: string[] = [];
    const error = await assertRejects(
      () =>
        restoreSessionWithFallback(
          "fixture-token",
          "DESKTOPWIN",
          storagePath,
          "26.6.2",
          (_token, init) => {
            tried.push(init.device as string);
            return Promise.reject(
              init.device === "DESKTOPWIN"
                ? mismatch()
                : new Error("NOT_AUTHORIZED_DEVICE"),
            );
          },
        ),
      Error,
    );
    assertEquals(tried, ["DESKTOPWIN", "ANDROIDSECONDARY"]);
    assertEquals(isAppTypeMismatchError(error), true);
  });
});

Deno.test("an ANDROID session has no fallback device", async () => {
  await withStorage(async (storagePath) => {
    let calls = 0;
    await assertRejects(
      () =>
        restoreSessionWithFallback(
          "fixture-token",
          "ANDROID",
          storagePath,
          "26.6.2",
          () => {
            calls++;
            return Promise.reject(mismatch());
          },
        ),
      Error,
      "ApplicationType mismatch",
    );
    assertEquals(calls, 1);
  });
});

Deno.test("PC sessions report a LINE version that supports custom reactions", () => {
  const base = new BaseClient(loginInit("DESKTOPWIN", "26.6.2"));
  const [device, version] = base.request.systemType.split("\t");
  assertEquals(device, "DESKTOPWIN");
  const [major, minor] = version.split(".").map(Number);
  // LINE for Windows/Mac needs 9.9.0 or later.
  assertEquals(major > 9 || (major === 9 && minor >= 9), true, version);
});
