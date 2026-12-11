import type { Client } from "@evex/linejs";

// PUSH requests server heartbeats every 30 seconds, even in quiet chats.
// Leave room for delayed heartbeats and the pusher's own reconnect loop.
const RECEIVER_TIMEOUT_MS = 90_000;
// The monotonic clock stops during a system suspend while the wall clock
// keeps going. A larger difference means the machine slept: the connection
// is gone and operations were missed, so reconnect at once instead of
// waiting for the heartbeat timeout to elapse in awake time.
const SUSPEND_GAP_MS = 30_000;

export function createReceiverWatchdog(
  client: Client,
  now = () => performance.now(),
  wallNow = () => Date.now(),
) {
  let lastActivity = now();
  let lastMono = lastActivity;
  let lastWall = wallNow();
  let suspended = false;
  const observe = ({ type }: { type: string }) => {
    if (type === "[LEGY/PUSH] readByte") lastActivity = now();
  };
  client.base.on("log", observe);

  return {
    stalled: () => {
      const mono = now();
      const wall = wallNow();
      if ((wall - lastWall) - (mono - lastMono) >= SUSPEND_GAP_MS) {
        suspended = true;
      }
      lastMono = mono;
      lastWall = wall;
      return suspended ||
        mono - lastActivity >= RECEIVER_TIMEOUT_MS ||
        !client.base.push.opStream.stream.locked;
    },
    stop: () => client.base.off("log", observe),
  };
}
