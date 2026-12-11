# Roadmap: sửa các lỗi dữ liệu cũ sau event của LINE

Lập ngày 2026-12-10. Lỗi chung: LINE gửi event báo có thay đổi, app nhận được nhưng vẫn hiển thị dữ liệu trong cache.

Các bước 1–6 được tìm ra bằng **đọc code, chưa tái hiện**. Việc đầu tiên của mỗi bước là viết test đỏ để xác nhận lỗi.

## Tiến độ

- [x] Bước 0: đổi tên và đổi ảnh nhóm (sidecar + UI)
- [x] Bước 1: bạn bè đổi tên, đổi ảnh (sidecar)
- [x] Bước 2: tắt/bật thông báo nhóm từ thiết bị khác (sidecar + UI)
- [x] Bước 3: ảnh nhóm đổi lúc app tắt hoặc mất mạng (sidecar)
- [x] Bước 4: thành viên vào/ra khi đang mở nhóm (UI)
- [x] Bước 5: rời, bị kick, vào nhóm từ thiết bị khác (sidecar + protocol + UI)
- [x] Bước 6: tên gợi nhớ và hồ sơ của mình (sidecar + UI)

## Cách làm mỗi bước

1. Viết test, chạy và thấy nó fail đúng lý do.
2. Sửa tối thiểu cho test pass.
3. Chạy đủ bộ kiểm tra:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all-targets --all-features
   deno task --config protocol/deno.json check
   ```
4. Test GTK bị `#[ignore]` thì chạy headless: bật `gtk4-broadwayd :7`, rồi chạy `GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 cargo test <tên_test> -- --ignored --test-threads=1` với các thư mục `XDG_*` tạm.
5. Build lại (`./scripts/build-sidecar.sh`, `cargo build --release`) và thử thật bằng điện thoại.
6. Xong thì đánh dấu `[x]` ở phần Tiến độ.

## Bước 0: đổi tên và đổi ảnh nhóm (xong)

- `chat_events.ts` gọi `groupChanged` khi nhận `renamed` hoặc `picture_changed`.
- `createGroupRefresh` (`groups.ts`) lấy lại thông tin nhóm, bỏ qua cache.
- `refreshAvatar` (`media_cache.ts`) có tham số `replace` để tải đè ảnh đã cache.
- `chats.rs` cập nhật tiêu đề của chat đang mở.

Test tự động đã pass. Chưa thử đổi tên và đổi ảnh thật trên LINE, chưa commit.

## Bước 1: bạn bè đổi tên, đổi ảnh

**Triệu chứng:** danh sách chat vẫn hiện tên cũ đến khi cache danh bạ hết hạn.

**Nguyên nhân:** `listener.ts` nhận `NOTIFIED_UPDATE_PROFILE` và gọi `upsertChatFromContact`, nhưng `resolveContactInfo` (`main.ts`) trả luôn tên trong `contactIndex`.

**Cách sửa:**
- Thêm hàm refresh cho contact giống `createGroupRefresh`: gọi `getContact`, ghi đè `contactIndex`, rồi `upsertChatFromContact`.
- Lấy tên theo thứ tự `displayNameOverridden`, rồi `displayName`, để không ghi đè tên gợi nhớ.
- Tải lại avatar với `replace = true`.

**Test:**
- Event đổi hồ sơ thay được tên đã cache, giữ nguyên `unread`, `preview`, `lastActivity`.
- Có tên gợi nhớ thì vẫn hiện tên gợi nhớ.
- Fetch lỗi thì giữ tên cũ; đổi tài khoản giữa chừng thì bỏ kết quả.

## Bước 2: tắt/bật thông báo nhóm từ thiết bị khác

**Triệu chứng:** tắt thông báo trên điện thoại nhưng máy tính vẫn báo (và ngược lại) đến khi tải lại danh sách chat.

**Nguyên nhân:**
- `UPDATE_CHAT` với attribute `8` (`NOTIFICATION_SETTING`) bị xếp vào `updated`, không tải lại nhóm.
- `upsert_chat_row` (`chats.rs`) không cập nhật `muted`.

**Cách sửa:**
- Trong `chat_events.ts`, attribute `8` cũng gọi `groupChanged`. Thêm giá trị tương ứng vào `GroupChange`.
- Trong `upsert_chat_row`, cập nhật `cur.muted` và gọi `update_mute_btn` nếu là chat đang mở.
- Dòng chat mới tạo trong `upsertChatFromMessage` chưa có `muted`, Rust sẽ đọc thành `false`. Phải điền `muted` ở đó, nếu không tin nhắn mới có thể bật lại thông báo trên UI.

**Test:**
- Sidecar: operation attribute `8` yêu cầu refresh đúng một lần.
- GTK: `chat_upsert` với `muted: true` đổi trạng thái chat và nút mute; tin nhắn mới không làm mất mute.

**Cân nhắc thêm:** mỗi lần mute hiện còn tạo một dòng "nhóm đã cập nhật" trong chat. Kiểm tra app LINE chính thức có hiện dòng này không.

## Bước 3: ảnh nhóm đổi lúc app tắt hoặc mất mạng

**Triệu chứng:** ảnh cũ mãi, đến khi xóa cache avatar.

**Nguyên nhân:** `loadAvatar` (`media_cache.ts`) trả luôn file đã cache với mọi mid không bắt đầu bằng `u`.

**Cách sửa:** lưu `picturePath` nguồn cạnh file avatar. Với nhóm, nếu `picturePath` mới khác giá trị đã lưu thì tải lại. Không nên chỉ so với cache danh sách chat: nếu tải ảnh lỗi thì lần sau không còn thấy khác biệt.

**Test** (`avatar_cache_test.ts`):
- Cùng `picturePath` thì không tải.
- Khác `picturePath` thì tải đè.
- Tải lỗi thì giữ ảnh cũ và lần sau thử lại.
- Ảnh cache từ bản cũ (chưa lưu nguồn) được tải lại đúng một lần.

## Bước 4: thành viên vào/ra khi đang mở nhóm

**Triệu chứng:** số thành viên và danh sách @mention cũ đến khi chuyển sang chat khác.

**Nguyên nhân:** `mentions.rs` chỉ tải thành viên một lần mỗi lần mở chat; `group_member_count` chỉ cập nhật khi mở hộp thoại thành viên.

**Cách sửa:** trong nhánh `ProtocolEvent::ChatEvent` (`events.rs`), với `joined`, `left`, `removed` của chat đang mở:
- Gọi `mentions::reset_lookup` (giữ được mention đang soạn).
- Xóa hoặc tải lại `group_member_count`.

Đặt trước đoạn `return` sớm của `history::is_detached`, để đang xem lịch sử cũ vẫn được cập nhật.

**Test:** GTK: sau event `joined`, danh sách thành viên đã cache bị xóa, nội dung đang soạn và mention giữ nguyên.

## Bước 5: rời, bị kick, vào nhóm từ thiết bị khác

**Triệu chứng:** nhóm đã rời vẫn còn trong danh sách; nhóm mới chưa hiện đến khi có tin nhắn.

**Nguyên nhân:** các event này chỉ tạo dòng thông báo trong chat, không sửa danh sách chat.

**Cách sửa:**
- Mình rời (`left` của chính mình) hoặc bị kick (`removed` có mid của mình trong `targetMids`): thêm event mới `chat_removed` ở sidecar, `src/protocol.rs` và `src/sidecar.rs`; UI xóa dòng, và đóng chat nếu đang mở.
- Mình tạo hoặc vào nhóm: refresh nhóm để tạo dòng mới.
- Xóa nhóm khỏi cả `chatCache` trên đĩa, để mở lại app không hiện lại.

**Test:**
- Người khác rời nhóm thì không xóa chat.
- Mình rời hoặc bị kick thì xóa đúng một chat.
- Event của tài khoản cũ bị bỏ qua sau khi đổi tài khoản.

**Quyết định trước khi làm:** nhóm đã rời nên biến mất ngay, hay giữ lại để đọc lịch sử?

## Bước 6: tên gợi nhớ và hồ sơ của mình

**Triệu chứng:** đặt tên gợi nhớ cho bạn bè, hoặc đổi hồ sơ của mình trên điện thoại, app không cập nhật.

**Nguyên nhân:**
- `listener.ts` không xử lý `UPDATE_CONTACT` (49) và `UPDATE_PROFILE` (1).
- `refreshContactIndex` (`main.ts`) và `friendName` (`contacts.ts`) chỉ lấy `displayName`, nên tên gợi nhớ có thể không hiện trong danh sách chat kể cả sau khi tải lại.

**Cách sửa:**
- `UPDATE_CONTACT`: dùng lại hàm refresh contact ở bước 1.
- `UPDATE_PROFILE`: tải lại hồ sơ của mình và gửi cho UI.
- Ưu tiên `displayNameOverridden` ở mọi chỗ lấy tên.

**Cần xác nhận trước:** log một operation thật để biết `param1`, `param2` của hai event này.

**Test:** tên gợi nhớ vẫn giữ sau `refreshContactIndex`; mỗi event gọi refresh đúng đối tượng.
