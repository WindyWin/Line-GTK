import { assertEquals } from "@std/assert";
import {
  avatarRefreshMs,
  DAY_MS,
  FOREVER_MS,
  policyFor,
} from "../src/cache_policy.ts";

Deno.test("avatar refresh defaults to 24 hours and supports custom settings", () => {
  assertEquals(avatarRefreshMs(undefined), DAY_MS);
  assertEquals(avatarRefreshMs("6"), DAY_MS);
  assertEquals(avatarRefreshMs(6), 6 * 3_600_000);
  assertEquals(avatarRefreshMs(0), 3_600_000);
  assertEquals(avatarRefreshMs(1000), 30 * DAY_MS);
});

Deno.test("cache policies preserve retention guarantees", () => {
  assertEquals(policyFor("day").diskMsg, DAY_MS);
  assertEquals(policyFor("forever").diskChat, FOREVER_MS);
  assertEquals(policyFor("forever").animMiss, 0);
  assertEquals(policyFor("invalid"), policyFor("smart"));
});
