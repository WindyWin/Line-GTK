import { assertEquals } from "@std/assert";
import type { Client } from "@evex/linejs";
import { createMediaCache } from "../src/media_cache.ts";
import { createMessageView } from "../src/message_view.ts";
import { createOutgoingMedia } from "../src/outgoing_media.ts";

Deno.test("reopened image history restores GIF originals beside saved thumbnails", async () => {
  const dir = await Deno.makeTempDir();
  const gif = Uint8Array.fromBase64(
    "R0lGODlhCAAIAPAAAP8AAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQAFAAAACwAAAAACAAIAAACB4SPqcvtXQAAIfkEABQAAAAsAAAAAAgACACAAAD/AAAAAgeEj6nL7V0AADs=",
  );
  const still = Uint8Array.fromBase64(
    "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAIAQMAAAD+wSzIAAAAA1BMVEUAgACc+aWRAAAAC0lEQVQI12NgQAUAABAAAaHFIcEAAAAASUVORK5CYII=",
  );
  const openCache = () =>
    createMediaCache({
      getClient: () => null,
      avatarRefreshMs: () => 0,
      avatarDir: dir,
      mediaDir: dir,
      thumbMax: 320,
      thumbBytes: 256_000,
      previewMaxEdge: 512,
      refetchMessageData: () => Promise.resolve(null),
    });
  try {
    const beforeRestart = openCache();
    const original = await beforeRestart.writeFullImage("1", gif, "image/png");
    assertEquals(original, beforeRestart.fullDest("1", "gif"));
    const legacy = beforeRestart.mediaDest("2");
    await Deno.writeFile(legacy, gif);
    const stillOriginal = await beforeRestart.writeFullImage("4", still);
    for (const id of ["1", "2", "3", "4"]) {
      await beforeRestart.writeImageFile(beforeRestart.thumbDest(id), still);
    }
    const cache = openCache();
    const view = createMessageView({
      ...cache,
      normType: String,
      stickerDir: dir,
    });
    const [normal, older, preview, photo] = await view.forUiMessages(
      ["1", "2", "3", "4"].map((id) => ({ id, contentType: "IMAGE" })),
    );
    assertEquals(normal.imagePath, original);
    assertEquals(normal.filePath, original);
    assertEquals(older.imagePath, cache.fullDest("2"));
    assertEquals(older.filePath, older.imagePath);
    assertEquals(preview.imagePath, cache.thumbDest("3"));
    assertEquals(preview.filePath, undefined);
    assertEquals(photo.imagePath, cache.thumbDest("4"));
    assertEquals(photo.filePath, stillOriginal);

    const downloads: string[] = [];
    const requests: Array<{ id: string; allowOlder?: boolean }> = [];
    const errors: string[] = [];
    const outgoing = createOutgoingMedia({
      ...cache,
      getClient: () => ({}) as Client,
      mediaDir: dir,
      normType: String,
      refetchMessageData: (_chat, id, opts) => {
        requests.push({ id, allowOlder: opts?.allowOlder });
        return Promise.resolve({ buf: gif, mime: "image/gif" });
      },
      getCachedMessages: () => [normal, older, preview, photo],
      getBoxCursor: () => undefined,
      isMineFrom: () => false,
      invalidateMessages() {},
      invalidateChats() {},
      sentMessagePayload: () => ({}),
      touchChatPreviewFromMessage() {},
      emitEvent() {},
      ok: (_id, result) => downloads.push((result as { path: string }).path),
      fail: (_id, error) => errors.push(error),
    });
    await outgoing.downloadMedia(1, "c-chat", "1", "IMAGE");
    await outgoing.downloadMedia(2, "c-chat", "3", "IMAGE");
    assertEquals(errors, []);
    assertEquals(requests, [{ id: "3", allowOlder: true }]);
    assertEquals(downloads, [original, cache.fullDest("3", "gif")]);
    assertEquals(await Deno.readFile(downloads[1]), gif);
  } finally {
    await Deno.remove(dir, { recursive: true });
  }
});

Deno.test("日本語のプレビューと実行中の言語切り替え", () => {
  const previous = Deno.env.get("LINE_GTK_LANG");
  const view = createMessageView({
    normType: (value) => String(value ?? "NONE"),
    existingFullImage: () => Promise.resolve(null),
    existingImage: () => Promise.resolve(null),
    mediaDest: () => "",
    thumbDest: () => "",
    isValidAudioFile: () => Promise.resolve(false),
    uiMediaPath: () => Promise.resolve(null),
    stickerDir: "",
  });
  try {
    Deno.env.set("LINE_GTK_LANG", "ja");
    assertEquals(
      view.previewLine({ mine: true, contentType: "IMAGE" }),
      "自分: 写真",
    );
    assertEquals(
      view.previewLine({ mine: false, contentType: "STICKER" }),
      "相手: スタンプ",
    );
    assertEquals(
      view.previewBody({ contentType: "AUDIO" }),
      "ボイスメッセージ",
    );
    assertEquals(
      view.previewBody({ text: "日本語のメッセージ", contentType: "NONE" }),
      "日本語のメッセージ",
    );
    Deno.env.set("LINE_GTK_LANG", "vi");
    assertEquals(
      view.previewLine({ mine: true, contentType: "IMAGE" }),
      "Bạn: Ảnh",
    );
    assertEquals(
      view.previewBody({ contentType: "UNSENT" }),
      "Tin nhắn đã được thu hồi",
    );
    Deno.env.set("LINE_GTK_LANG", "en");
    assertEquals(
      view.previewLine({ mine: true, contentType: "IMAGE" }),
      "You: Photo",
    );
    assertEquals(
      view.previewLine({ contentType: "CHATEVENT", text: "[CHATEVENT]" }),
      "Group information updated",
    );
    Deno.env.set("LINE_GTK_LANG", "th");
    assertEquals(
      view.previewLine({ mine: true, contentType: "IMAGE" }),
      "คุณ: รูปภาพ",
    );
  } finally {
    if (previous === undefined) Deno.env.delete("LINE_GTK_LANG");
    else Deno.env.set("LINE_GTK_LANG", previous);
  }
});

Deno.test("cached history placeholders become system rows without message actions", async () => {
  const view = createMessageView({
    normType: (value) => String(value ?? "NONE"),
    existingFullImage: () => Promise.resolve(null),
    existingImage: () => Promise.resolve(null),
    mediaDest: () => "",
    thumbDest: () => "",
    isValidAudioFile: () => Promise.resolve(false),
    uiMediaPath: () => Promise.resolve(null),
    stickerDir: "",
  });
  const [notice] = await view.forUiMessages([{
    id: "123",
    contentType: "CHATEVENT",
    text: "[CHATEVENT]",
    mine: true,
    replyTo: { messageId: "12" },
    reactions: [{ kind: "NICE" }],
  }]);
  assertEquals(notice.contentType, "CHAT_EVENT");
  assertEquals(notice.chatEvent, {
    kind: "unknown",
    actorMid: "",
    targetMids: [],
  });
  assertEquals(notice.text, "");
  assertEquals(notice.mine, false);
  assertEquals(notice.replyTo, null);
  assertEquals(notice.reactions, []);
});

Deno.test("LINE poll flex card uses box text for generic 'action' labels", () => {
  const view = createMessageView({
    normType: (value) => String(value ?? "NONE"),
    existingFullImage: () => Promise.resolve(null),
    existingImage: () => Promise.resolve(null),
    mediaDest: () => "",
    thumbDest: () => "",
    isValidAudioFile: () => Promise.resolve(false),
    uiMediaPath: () => Promise.resolve(null),
    stickerDir: "",
  });
  const uri = "https://liff.line.me/1477715170-Pl2JnXpR/view/1?chatId=C1";
  const flex = view.extractFlex({
    ALT_TEXT: "[Cuộc thăm dò ý kiến] Test",
    FLEX_JSON: JSON.stringify({
      type: "bubble",
      body: {
        type: "box",
        layout: "vertical",
        contents: [
          { type: "text", text: "[Cuộc thăm dò ý kiến] Test" },
          {
            type: "box",
            layout: "vertical",
            contents: [{ type: "text", text: "Bầu chọn ngay" }],
            action: { type: "uri", label: "action", uri },
          },
          {
            type: "box",
            layout: "horizontal",
            contents: [{
              type: "box",
              layout: "horizontal",
              contents: [
                { type: "image", url: "https://x/y.png" },
                { type: "text", text: "Cuộc thăm dò ý kiến" },
              ],
            }],
            action: { type: "uri", label: "action", uri: uri + "&b" },
          },
        ],
      },
    }),
  }) as { actions: { label: string; kind: string }[] };
  assertEquals(flex.actions.map((a) => a.label), [
    "Bầu chọn ngay",
    "Cuộc thăm dò ý kiến",
  ]);
  assertEquals(flex.actions.map((a) => a.kind), ["uri", "uri"]);
});
