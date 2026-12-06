# Roadmap: porting features from yuki-kanemaru/Line-GTK

Survey date: **2026-12-05**. Source: [yuki-kanemaru/Line-GTK](https://github.com/yuki-kanemaru/Line-GTK), which carries the same history as the shirafukayayoi fork described in [fork-shirafukayayoi.md](fork-shirafukayayoi.md). We integrated that fork's `personal/features` up to `0907007`. This roadmap covers what landed after that point, up to `ae62832` (2026-11-30).

`personal/features` contains every other feature branch of the fork, so it is the only branch to port from. The other 50 branches either have no commits missing from our `master`, or carry a subset of `personal/features`.

```bash
git remote add yuki https://github.com/yuki-kanemaru/Line-GTK.git   # already added locally
git fetch yuki
git log --reverse --format='%h %cs %s' 0907007..yuki/personal/features
```

## How to port

Our code diverged after `0907007` (drafts, reactions, history paging and read receipts were reimplemented here), so most commits will not `git cherry-pick` cleanly. Treat each commit as a reference: read it with `git show <sha>`, then reimplement against our modules.

For every phase:

- Add the request/event to both `src/protocol.rs` and the sidecar, and keep them in step.
- Their commits update `eng.json`, `ja.json` and `thai.json` only. Also add every new key to `assets/lang/vie.json` (our default language).
- Port their sidecar tests from `protocol/tests/` and add Rust tests for account isolation and message ordering where the feature touches them.
- Run the full check list from `AGENTS.md` (`cargo fmt`, `clippy -D warnings`, `cargo test`, `deno task check`, `./scripts/build-sidecar.sh`) and verify the GTK interaction by hand.
- Commit in English, one feature per commit, and credit the original author in the body (`Based on shirafukayayoi/Line-GTK <sha>`).

## Phases

Ordered by value against risk. Small, self-contained fixes first.

### Phase 1: Sidecar exits when the GUI closes

| | |
| --- | --- |
| Source | `47a0127` |
| Size | ~35 lines, `protocol/src/main.ts` only |
| Problem | Our stdin loop at the end of `protocol/src/main.ts` has no shutdown path. When the GUI exits, the sidecar can linger and keep LINE's online state alive through `/PUSH` or noop polling. |
| Work | Wrap the `for await (Deno.stdin.readable)` loop in `try/finally`. In `finally`: stop stdout writes, cancel background work (receiver, avatar sweep, retries), retire the active client, then `Deno.exit(0)`. Map their `cancelBackgroundWork`/`retireClient` to our equivalents. |
| Test | Launch the app, quit it, and confirm no `line-gtk-sidecar`/`deno` process remains (`pgrep -a deno`). Also confirm the tray "Quit" path. |

### Phase 2: Recover from "ApplicationType mismatch" on login

| | |
| --- | --- |
| Source | `d13c941` (only the mismatch half; we already default to plain LEGY in `fb5b141`) |
| Size | ~80 lines in `protocol/src/auth.ts` plus tests |
| Work | Add `isAppTypeMismatchError()` and `fallbackDeviceFor(device)`. When session restore fails with that error, retry once with the fallback device profile and persist the profile that worked. |
| Test | Port the cases from their `protocol/tests/auth_test.ts`. Make sure a failed fallback still reports the original error and does not wipe credentials. |

### Phase 3: Calls

Four related commits. Port in this order because each builds on the previous one.

| Step | Source | Work |
| --- | --- | --- |
| 3a | `3de1f8d` | In `protocol/src/calls.ts`, restore the caller MID and call type (voice/video/group) correctly for incoming and cancelled video and group calls. Port the 153 lines of `calls_test.ts`. |
| 3b | `392d815` | Detect when the call was answered or ended on another device, emit an event, and close the incoming-call window (`src/ui/calls.rs`, `call_window.rs`) and its desktop notification (`src/desktop_notify.rs`). Touches `listener.ts`; check it against our `receiver_watchdog.ts` and `connection_recovery.ts`. |
| 3c | `849e89f` (prerequisite: group call labels, which we did not have after all), then `ae62832` | Treat a group call invitation as a group call invite, not a one-to-one ring. Updates `call_history.ts`, `message_view.ts`, `src/ui/call_history.rs` and notification text. Needs new translation keys. |
| 3d | `4d8111e` | Show the contact's avatar picture and a volume icon in the call window. Ours shows a text label (`call_window.rs`). Reuse our avatar cache (`src/ui/avatars.rs`) and initials fallback (`715e299`). |

Test: needs real calls from a phone. Check voice, video, group, cancelled-before-answer, and answered-on-phone. Calls sit behind `experimental_calls`; keep it that way.

### Phase 4: Chat preferences in Settings

| | |
| --- | --- |
| Source | `8899440` (send key), `f556753` (three preferences) |
| Size | ~400 lines across `config.rs`, `settings.rs`, `composer.rs`, `notifications.rs`, `sticker_preview.rs` |

New config fields:

| Field | Default | Behavior |
| --- | --- | --- |
| `send_on_enter` | `true` | `true`: Enter sends, Shift+Enter inserts a newline (our current behavior). `false`: Ctrl+Enter sends, Enter inserts a newline. Update the key handler in `src/ui/composer.rs`, keep the IME-composition guard, and apply the same rule to the notification-reply composer (`notification_reply.rs`). |
| `queue_selected_attachments` | `false` | When on, files picked or pasted go to the staged list for review instead of sending immediately. Maps onto our existing `composer_drafts::stage`. |
| `notification_preview` | `true` | When off, desktop notifications show the sender only, not the message text. Apply in `src/ui/notifications.rs`, including reply highlights (`c938900`). |
| `sticker_preview_size` | current size | Size of the sticker hover preview in `src/ui/sticker_preview.rs`. |

Also port `b49b133`: open a staged photo in a view-only image viewer. Done: the thumbnail in the attachment list opens a viewer with Draw, send-edited-copy and Download hidden.

Ported notes: the send-key preference applies to the main composer only. The notification-reply dialog keeps Ctrl+Enter, because it has its own key handler and a plain-Enter intercept there would break IME commits. Review-before-sending applies to the file picker and drops; paste already waited for confirmation.

### Phase 5: Keep messages the other person unsent

| | |
| --- | --- |
| Source | `0f546a4`, `3a83efa`, `2b253a6` |
| Size | ~900 lines: new `protocol/src/retained_unsent.ts` with tests, changes to `unsend.ts`, `history.ts`, `replies.ts`, and `src/ui/unsend.rs`, `messages.rs` |
| Work | When a received message is unsent by its sender, keep the local copy and show it with an "unsent" marker instead of removing it. Our own unsends still disappear. Store retained copies per account and encrypt them like the rest of the message cache. |
| Watch out | `3a83efa` fixes two bugs in the first version: quotes being duplicated into the saved copy, and messages leaking between accounts during an account switch. Port all three commits together. Check interaction with `state.unsent_ids`, reply quotes (`replies.rs`, `9ecac18`), shared media filtering and our bounded history storage. |
| Decision | **Approved, behind a setting that is off by default.** This keeps content the sender chose to remove, so nothing is retained until the user turns it on. Upstream marked it "personal" and had no such switch. |

Setting design:

| Item | Behavior |
| --- | --- |
| Config field | `keep_received_unsent: bool` in `src/config.rs`, default `false`. Add it to the Settings page in `src/ui/settings.rs` with a short explanation, and translations in `eng`, `vie`, `ja` and `thai`. |
| Off (default) | Behavior is unchanged from today. A received message that is unsent is shown as unsent and its text is not stored anywhere new. Nothing from `retained_unsent.ts` runs. |
| Turning on | Applies to messages received **after** the switch. It cannot recover messages that were already unsent. The sidecar needs the flag at startup and on change, so add a sidecar request for it in `src/protocol.rs` and `protocol/src/commands.ts`. |
| Turning off | Stop retaining new messages immediately. Ask whether to also delete the copies already kept (default: delete), since the user chose to stop holding them. |
| Per account | Store the retained copies per account, and apply the setting per account if our other chat preferences are per account. Never show one account's retained text under another (the `3a83efa` fix). |
| Marker | A retained message shows a visible "unsent by sender" label so it is never mistaken for a normal message. |
| Tests | Sidecar: with the flag off, an unsend event removes the message and writes no retained copy. With the flag on, the copy is kept and survives restart. Flipping the flag does not change already stored messages in the wrong direction. Rust: the Settings switch round-trips through `config.rs`. |

### Phase 6: Scheduled messages

| | |
| --- | --- |
| Source | `4d0de13` (store), `600fbc0` (pre-send checks), `ed6baa4` (UI), `164657b` (save draft before opening) |
| Size | ~1,700 lines: `src/scheduled.rs`, `protocol/src/scheduled_send.ts`, `src/ui/scheduled_replies.rs` |
| Work | Schedule a text message for a date and time, list pending ones per chat, edit or cancel them. Store per account in a private file (their `src/private_file.rs` from `8b4ad2a`). Before sending, the sidecar re-checks that the item has not expired and still belongs to the signed-in account, so a resend cannot happen after a restart or account switch. |
| Adapt | Their UI reads drafts from their `src/writing.rs`. Ours lives in `src/ui/composer_drafts.rs`; wire to that. Route sends through our guarded send path (`cd27f77`, uncertain-outcome tracking) instead of their direct call. |
| Open questions | What happens to items due while the app is closed (send late, or mark expired)? Upstream marks them expired; keep that unless decided otherwise. |

### Phase 7: Sticker suggestions while typing

| | |
| --- | --- |
| Source | `f8a249b` |
| Size | ~1,400 lines: `protocol/src/sticker_suggest.ts` (671), `src/ui/sticker_suggest.rs` (412), plus tests |
| Work | While typing, match keywords against stickers in packs the account owns and show a row of suggestions above the composer; clicking one sends it. Toggle in Settings. |
| Adapt | Merge with our sticker stack: rank suggestions with our per-account send counts (`0587ce4`) and include stickers from the custom sticker library where they have keywords. Make sure it does not fight the mention picker for the same key events (`mentions.rs`). |

## Already covered here; do not port

| Their commits | Our equivalent |
| --- | --- |
| `845d810`, `7e4caaa` multiline input, Ctrl+Enter | Multiline composer in `src/ui/composer.rs`; send-key choice comes in Phase 4 |
| `369e724`, `367ec8d`, `74119e6` older history paging, scroll fixes | `a84947a`, `2d52733`, `fe26f32` |
| `8b4ad2a`, `b7e0e22`, `4b958fd` per-account drafts, restore after failed send | `5a41a7a`, `cd27f77` (`composer_drafts.rs`) |
| `97edb39` search in chat | `4a3e2bf` (`message_search.rs`) |
| `d61ec06`, `8b4c43a` reader names on hover | `3fb6692` (`read_details.rs`) |
| `bc4bd34` … `78de0c6` reactions, LINE emoji reactions | `3f04c99`, `c6b53c1`, `be04e82` (`reactions.rs`) |
| `3d313d1` paste images and files into a queue | `composer_media.rs` and `composer_drafts::stage` |
| `54bd001` Deno formatting | Not applicable |

## Progress

| Phase | Status | PR |
| --- | --- | --- |
| 1. Sidecar shutdown | Done (`364c40c`) | |
| 2. Login mismatch recovery | Done (`e07b042`) | |
| 3. Calls | Code done, needs a live call test: 3a `684b5a8`, 3b `3a25f10`, 3d `30c88f1`, 3c `ff06961` + `776794f` | |
| 4. Chat preferences | Done (staged-photo viewer: see the latest commit); send key `883e446`, other three `04eaa89` | |
| 5. Keep unsent received messages (setting, off by default; text only) | Code done, needs a live unsend test: store `30b3897`, sidecar wiring `76d9d80`, setting and label `7a05e1f`, README | |
| 6. Scheduled messages | Not started | |
| 7. Sticker suggestions | Code done, needs a live test with owned packs: setting `162ff3f`, sidecar `01b4b27`, composer row `a12fceb`; build allowlist fix `8c4fd8a` | |
