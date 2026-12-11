type Json = Record<string, unknown>;

/**
 * Which chats' stored history is known to be continuous with the live stream.
 *
 * A chat is confirmed once its history was checked against the server while
 * the current receive stream was running. When that stream restarts (a
 * suspend, network loss or reconnect) the receiver may have missed messages,
 * so live messages appended afterwards are marked `liveUnverified` until the
 * history is checked again. The mark is stored on disk with the message, so
 * a gap behind it survives restarts and is still detected later.
 */
export function createHistoryContinuity() {
  const confirmed = new Set<string>();
  return {
    /** The receive stream restarted: anything may have been missed. */
    reset: () => confirmed.clear(),
    /** History of the chat was just checked against the server. */
    confirm: (chatMid: string) => confirmed.add(chatMid),
    forget: (chatMid: string) => confirmed.delete(chatMid),
    /** The live message as it should be stored. */
    liveEntry: (chatMid: string, message: Json): Json =>
      confirmed.has(chatMid) ? message : { ...message, liveUnverified: true },
  };
}
