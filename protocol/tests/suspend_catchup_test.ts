import { assertEquals } from "@std/assert";
import { appendLive, mergeDelta, reachesCursor } from "../src/message_delta.ts";
import { createHistoryContinuity } from "../src/history_continuity.ts";
import { mergeMessages } from "../src/message_history.ts";

type Json = Record<string, unknown>;
const msg = (n: number): Json => ({ id: String(n), createdTime: n * 1000 });
const range = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => msg(from + i));
const ids = (list: Json[]) => list.map((m) => m.id);

// The machine sleeps after chat history 1..5 was verified. Messages 6..19
// arrive on another device; the receiver misses them. After resume only
// message 20 is delivered live, and it becomes the chat's newest cursor.
function resumeWithMissedMessages() {
  const continuity = createHistoryContinuity();
  continuity.confirm("u1");
  let stored = range(1, 5);
  continuity.reset(); // receive stream restarted after the suspend
  stored = appendLive(stored, continuity.liveEntry("u1", msg(20)));
  return { continuity, stored, cursor: "20" };
}

Deno.test("after a suspend, opening the chat does not trust a live tail", () => {
  const { stored, cursor } = resumeWithMissedMessages();
  assertEquals(reachesCursor(stored, cursor), false);
});

Deno.test("after a suspend, a small server batch fills the missed messages", () => {
  const { stored } = resumeWithMissedMessages();
  const merged = mergeDelta(stored, range(1, 20), 50);
  assertEquals(ids(merged!), ids(range(1, 20)));
  assertEquals(merged!.some((m) => m.liveUnverified), false);
  assertEquals(reachesCursor(merged!, "20"), true);
});

Deno.test("after a suspend, a batch touching only the live message is not a join", () => {
  const { stored } = resumeWithMissedMessages();
  // The 20 newest server messages are 1..20 only when fewer were missed;
  // with 30 missed the batch starts after the stored part.
  const longGap = appendLive(range(1, 5), {
    ...msg(36),
    liveUnverified: true,
  });
  assertEquals(mergeDelta(longGap, range(17, 36), 50), null);
  assertEquals(mergeDelta(stored, range(17, 20), 50), null);
});

Deno.test("after a suspend, a full page leaves no hidden hole", () => {
  const stored = appendLive(range(1, 5), { ...msg(80), liveUnverified: true });
  // The page overlaps the verified part: the gap is filled.
  assertEquals(ids(mergeMessages(stored, range(3, 80))), ids(range(1, 80)));
  // The page reaches only the live message: older history is dropped
  // instead of being joined across a gap.
  assertEquals(ids(mergeMessages(stored, range(31, 80))), ids(range(31, 80)));
});

Deno.test("live messages stay trusted while the receiver is uninterrupted", () => {
  const continuity = createHistoryContinuity();
  assertEquals(continuity.liveEntry("u1", msg(1)).liveUnverified, true);
  continuity.confirm("u1");
  assertEquals(continuity.liveEntry("u1", msg(2)).liveUnverified, undefined);
  assertEquals(continuity.liveEntry("u2", msg(3)).liveUnverified, true);
  continuity.reset();
  assertEquals(continuity.liveEntry("u1", msg(4)).liveUnverified, true);
});
