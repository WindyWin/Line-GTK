# External GIF browser: implementation plan

Status: implemented 2026-12-07, with the decisions below. The sections after them are the original 2026-11-27 proposal, kept as background.

## As built

- Providers are KLIPY (GIFs, memes) and GIPHY (GIFs, stickers), each with a key the user creates. Keys are stored in the Secret Service.
- Provider delivery was **not** approved. The project owner chose to download and upload the chosen file anyway, accepting that a provider may revoke a user's key.
- Everything is in the GTK process (`src/gif_catalog.rs`, `src/ui/gif_picker.rs`), not the sidecar: no new RPCs or Deno permissions.
- Result tiles animate when the animation setting is on. Pages of 24 load while scrolling, up to 20. Only tiles on or near the screen keep decoded frames; up to 32 MiB of downloaded previews stay in memory.
- Choosing a tile stages it as a draft attachment; there is no separate preview step.
- Google Images is a browser link only.
- Not done: share and analytics events (no `customer_id` is sent), and `Retry-After` handling.
- Unverified: search with a real key (including KLIPY's pagination field) and delivery to a LINE recipient.

## Intended behavior

Browse an external GIF catalog inside Line-GTK, preview a result, add it to the current conversation's attachment draft, and send it with the existing Send action. Deliver the selected animation as a GIF image message through LINE.

Assumption: “external GIF browse” means an in-app picker backed by an external catalog. Opening a provider website in the system browser is a separate, smaller option.

First delivery includes one provider, trending/search, paged results, selection preview, adding one GIF at a time to an attachment draft, download cancellation, and useful unavailable/error states. Defer favorites, persistent search history, multiple providers, arbitrary pasted URLs, GIF creation, and video-to-GIF conversion.

## Provider feasibility comes first

Provider facts checked on 2026-11-27:

| Provider | Finding | Planning decision |
| --- | --- | --- |
| Tenor | Google ended new API integrations on January 13, 2026 and decommissioned the API on June 30, 2026. | Exclude from a new integration. [Google's announcement](https://support.google.com/tenor/answer/10455265?hl=en) |
| GIPHY | Documents search/trending, required attribution, and a 100-call/hour beta key. Its integration rules prohibit caching assets, responses, or media URLs, and prohibit proxying. Production upgrades involve review and pricing discussion. | Evaluate first, but do not assume the ordinary API permits our local-file and LINE-upload flow. [API documentation](https://developers.giphy.com/docs/api/) |
| KLIPY | Standard integrations load media directly. Its requirements prohibit mirroring/rehosting/retaining copies without written approval and require approval before developing a custom caching layer. | Alternative only after confirming an approved delivery architecture. [Integration requirements](https://docs.klipy.com/gifs-api/gifs-view-trigger-api) |

The existing sender copies files into local media storage, uploads bytes to LINE, and keeps outgoing media for chat rendering. The inference from these documented restrictions is that neither candidate is established as suitable for this flow under its standard integration rules. A working search endpoint alone does not settle delivery feasibility.

Before building a real provider adapter, establish permission and technical requirements for transient preview files, draft copies, uploading to LINE, sent-message retention, attribution, and any required event reporting. Confirm desktop/open-source distribution, credential provisioning, quotas, and any cost. Record the supported architecture here. No provider contact, account creation, or purchase is part of this planning task.

Build the picker and service contract against synthetic fixtures while this is unresolved. If neither provider supports the required flow, reconsider the provider or offer a system-browser discovery entry alongside the existing user-selected local-file attachment flow. Do not silently replace a requested animated attachment with a text link.

## Existing code to reuse

| Code | Existing behavior and integration constraint |
| --- | --- |
| `src/ui/shell.rs`, `src/ui/mod.rs` | Composer attachment/sticker controls and signal wiring. Add discovery beside the existing sticker picker entry. |
| `src/ui/sticker_library.rs` | Native picker/dialog conventions, originating composer scope, weak widget references, and stale-result checks. Keep external GIF code in its own module. |
| `src/ui/composer_drafts.rs` | Per-conversation attachment drafts, account isolation, explicit sending, removal, and draft generation. Stage the downloaded GIF with a captured `Scope`. |
| `src/ui/composer_media.rs` | `try_send_local_media_path` prepares an optimistic bubble and invokes `send_media`. It reads the current chat at send time, so asynchronous GIF callbacks must stage into the captured draft rather than call this directly. |
| `src/ui/media.rs`, `src/sticker_anim.rs` | GIF type detection, asynchronous preview decoding, animation preference, and bounded decoder concurrency. Preserve original animation bytes for sending. |
| `protocol/src/outgoing_media.ts` | Recognizes `gif`, uses `image/gif`, maps it to `IMAGE`, and handles encrypted media with animated metadata. Reuse this transport. |
| `src/protocol.rs`, `src/sidecar.rs`, `protocol/src/main.ts` | Shared result models, RPC wrappers/timeouts, and sidecar command routing. Extend together. |
| `protocol/tests/sticker_image_send_test.ts` | Existing image/GIF transport and encrypted-send fixtures; extend coverage with a real multiframe GIF. |

The existing draft thumbnail can remain still. Animate the selected preview and the sent bubble according to the application animation preference. Verify recipient animation separately from local rendering.

## Picker interaction

1. Add a **Browse GIFs** entry at the top of the sticker picker. It closes the popover and opens a native Libadwaita dialog titled **GIFs**, with the originating conversation name visible. This avoids another always-visible composer button.
2. Focus a visibly labeled search field. An empty query shows trending results. Debounce typing by about 350 ms, suppress stale responses, and use an explicit **Load more** action. Start with 24 items per request and a bounded rendered result window.
3. Show a responsive thumbnail grid with reserved image space, provider attribution, and accessible result titles. Tiles use still previews initially; selecting one shows the larger animation, dimensions, and file size when known. Activating a tile selects it.
4. **Add GIF** downloads the sendable GIF rendition, shows progress and Cancel, validates it, and stages the file in the captured conversation draft. Close the picker after successful staging and focus the composer. Disable repeated activation while the download is running.
5. The existing attachment strip shows the GIF with Remove available. The normal **Send** action sends it. Preserve existing draft text, mentions, and reply selection; adding a GIF does not send or clear them. Existing attachment/text delivery remains separate messages, without introducing a caption feature.
6. If the conversation changes before staging completes, cancel the picker operation and require reopening it in the new conversation. Logout, session recovery, closing the dialog, or cache clearing invalidate pending work. A late callback must never attach to a different conversation or a reopened picker.

Keep search, attribution, and the primary action visible while results scroll. Use the current GTK/Libadwaita theme, wrapping labels, and a layout that fits narrow windows. Provide keyboard selection, visible focus, Escape to close, focus restoration, and accessible labels. Respect the animation setting and animate only the selected preview.

Show distinct loading, no-results, offline, unconfigured-provider, rate-limited, download-failed, and unsupported-media states. Keep results on a recoverable error. Honor provider retry timing and offer explicit Retry. Translate all visible strings in `assets/lang/{eng,ja,vie,thai}.json`.

## Service and RPC design

Add `src/ui/gif_picker.rs` and a sidecar-owned `protocol/src/gif_catalog.ts`, with one small provider adapter after feasibility is established. Provider HTTP requests originate in the user's local sidecar process. Do not add an application-hosted proxy or pass LINE credentials to a GIF service.

Proposed application RPCs:

| Method | Input | Result |
| --- | --- | --- |
| `browse_gifs` | Query, locale, optional opaque cursor, picker generation | Account/picker identity, ordered cards, optional next cursor, attribution |
| `preview_gif` | Opaque result token, `still` or `animated` rendition, picker generation | Validated preview path and media metadata |
| `prepare_external_gif` | Opaque result token, picker generation | Draft-owned `.gif` path, verified dimensions, size, and digest |
| `cancel_gif_request` | Originating RPC request ID | Whether pending work was cancelled |

`preview_gif` covers both grid stills and the selected animation through a bounded rendition selector. Cards include a token, provider item ID, title, provider source link, dimensions, optional advertised size, and availability of a GIF rendition. Tokens resolve to validated provider metadata inside the sidecar; the UI cannot substitute an arbitrary URL or filesystem path. Bind cursors/tokens to the account/session, picker, query, locale, and configured content rating, with expiration.

Keep API results in memory for the open picker only where permitted; do not persist queries or catalog metadata by default. Preserve provider order. Any provider-specific filtering, attribution, media handling, and event reporting must follow the approved integration. Use opaque provider identifiers when needed; never derive tracking identifiers from LINE account/chat IDs or message content. Explain search-query disclosure in provider setup. Only search-field text goes to catalog search.

Final result fields must match between Rust and TypeScript. Use the existing request lifecycle for completion, timeouts, and errors. If download progress needs a new `gif_download_progress` event, include request ID, account identity, picker generation, and received/total bytes; unknown total size remains indeterminate. Do not add a second independent job identity.

### Download and file ownership

The following local-file design applies only after the chosen provider permits it:

- Fetch HTTPS URLs supplied by the selected provider through a dedicated unauthenticated HTTP client. Validate the exact media-host allowlist, scheme, port, URL credentials, and each redirect target; bound redirects. Keep provider query parameters intact and redact URLs/keys from diagnostics.
- Stream to a private temporary file. Enforce actual received-byte limits even when `Content-Length` is absent or incorrect; check HTTP status and content type, then GIF signature, dimensions, frame count, duration, and decoded-memory budget. Reject HTML, truncated images, and renamed MP4/WebP files. Never treat a thumbnail as the sendable original.
- Start with application limits of 10 MiB per selected GIF, 2048 pixels per axis, 240 frames, 30 seconds, and a 64 MiB decoded-frame budget. These are proposed application limits, not LINE limits. Validate them against the existing decoder and representative GIFs before implementation freezes them.
- Prefer a provider-supplied GIF rendition within those limits. Preserve its bytes and animation; defer transcoding. Keep oversized or unsupported selections visible with a reason rather than changing their format silently.
- Bound work to three media transfers and existing decoder concurrency. Decode off the GTK main thread. Cancel queued and in-flight preview work when the query/page/selection changes. Picker previews and prepared draft files have separate ownership.
- Atomically publish validated files. Transfer ownership of a prepared file to the originating draft only after the GTK scope check succeeds; release it if staging is rejected. Closing the picker must leave an already-staged GIF usable. Removal/account reset/cache clearing releases draft ownership, while active uploads retain their own snapshot until completion.
- Capture account/session and cache generations at job start, and recheck immediately before file publication and UI acceptance. Cancel/drain work before cache deletion. Restart removes abandoned staging files. Keep catalog-preview cleanup separate from sent-message media retention under the approved provider policy.

Provider credentials need an explicit distribution decision: an approved application key or locally configured user key. Keep user keys in Secret Service and pass them through the local process configuration without logging them. A desktop binary cannot keep an embedded application key secret. If new environment variables are used, update the sidecar compile allowlist and packaging documentation together.

## Delivery sequence

1. **Settle provider delivery.** Record approved search, preview, LINE upload, retention, attribution, reporting, key distribution, and quota behavior. Exit: one provider supports the intended end-to-end flow with known operational requirements.
2. **Define the contract with fixtures.** Add the service boundary and deterministic synthetic catalog/media fixtures. This can proceed independently of provider approval. Exit: search pagination, request cancellation, invalid media, and account/session transitions have testable behavior.
3. **Build the picker and draft handoff.** Wire the sticker-picker entry, GTK dialog, search/results/preview, and Add GIF using mock responses. Exit: keyboard use works, draft contents survive, no message sends before Send, and stale results cannot retarget an attachment.
4. **Connect the approved provider.** Implement bounded HTTP/media handling, credential setup, attribution, and required reporting. Exit: a selected real GIF becomes a valid draft attachment through the established provider flow.
5. **Verify LINE delivery and package.** Reuse the existing sender, run regression checks and sidecar build, and manually verify animation on official clients using an explicitly authorized test conversation. Record any differences between direct and group delivery before calling compatibility complete.

No vendor edits are expected. Prefer the existing fetch, file, image, and GTK facilities; any new dependency must use the repository's dependency scripts and pinned verification process.

## Acceptance and validation

- **Catalog:** empty/trending and Unicode search; correct locale/rating; stable provider order; pagination with duplicate or stalled cursors; empty pages; 401/403, 429 and Retry-After; malformed JSON; expired tokens; no GIF rendition; and unavailable credentials.
- **Media:** a real multiframe GIF; known/unknown length; streamed overflow; HTML with misleading headers; corrupt/truncated GIF; excessive dimensions/frames/duration/memory; invalid redirects; cancellation; partial-file cleanup; atomic-write failure; and no credentials on media requests.
- **Scope and lifecycle:** older search arriving last; selection changing during download; closing/reopening the picker; switching chat A → B → A; account change; logout/recovery; draft cancellation; and cache clearing during validation/publication. Assert no unintended send, stale file publication, or cross-account file reuse.
- **Draft and delivery:** add/remove/send GIF while preserving existing text, mentions, and reply selection; repeated Add activation; upload failure recovery; GIF bytes and MIME; `IMAGE` content type; encrypted animated metadata; and no automatic resend after an uncertain upload timeout.
- **GTK:** keyboard-only search/select/add/remove/send, focus restoration, accessible labels, light/dark themes, narrow windows, animation disabled, bounded live widgets/decodes/transfers, and translated errors. Capture screenshots when implemented.
- **Implementation checks:** Rust formatting, Clippy, Rust tests, Deno format/lint/type/tests, release build, sidecar compile/startup smoke check, and dependency verification if dependencies change. Keep fixture-backed checks separate from live provider and recipient-client results.

This planning change has no runtime implementation or live-message validation. The first unresolved implementation decision is a provider-approved delivery path that supports uploading the selected GIF to LINE.
