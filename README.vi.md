# Line-GTK

Line-GTK là bản fork do cộng đồng duy trì của [MidnightTale/Line-GTK](https://github.com/MidnightTale/Line-GTK), ứng dụng LINE không chính thức dành cho Linux. Ứng dụng dùng GTK4/Libadwaita cho giao diện và [linejs](https://github.com/evex-dev/linejs) trong tiến trình giao thức Deno.

Cảm ơn những người đóng góp cho dự án gốc và hai bản fork [shirafukayayoi/Line-GTK](https://github.com/shirafukayayoi/Line-GTK) và [yuki-kanemaru/Line-GTK](https://github.com/yuki-kanemaru/Line-GTK) đã cung cấp các tính năng được tích hợp ở đây. Xem [ghi chú tích hợp](docs/fork-shirafukayayoi.md) và [lộ trình chuyển tính năng](docs/yuki-fork-port-roadmap.md).

[English](README.md) · Tiếng Việt · [日本語](README.ja.md)

## Xem trước

Ảnh đầu tiên dùng thiết lập giao diện của người duy trì dự án. Nội dung trò chuyện và tệp đính kèm trong các ảnh đều là dữ liệu hư cấu.

![Cửa sổ chính với giao diện Catppuccin Mocha và hình nền của người duy trì dự án](docs/screenshots/readme/theme-hero.png)

![Danh sách trò chuyện và nhóm chat đang tạm dừng gửi trạng thái đã đọc](docs/screenshots/readme/conversation.png)

![Ảnh gửi cùng lượt hiển thị theo lưới trong cuộc trò chuyện ở chế độ tối](docs/screenshots/readme/photo-grid.png)

![Kết quả tìm kiếm chung gồm cuộc trò chuyện, bạn bè và tin nhắn](docs/screenshots/readme/global-search.png)

### Giao diện

Chọn giao diện có sẵn hoặc tự tùy chỉnh trong **Cài đặt → Giao diện**. [Hướng dẫn dùng bộ giao diện](docs/theme-sets.md)

![Cửa sổ chính với giao diện Catppuccin Latte](docs/screenshots/readme/theme-catppuccin-latte.png)

![Cuộc trò chuyện với hình nền chạng vạng, hiệu ứng làm mờ các vùng giao diện, màu bong bóng tùy chỉnh và biểu tượng Gửi hình ngôi sao](docs/screenshots/readme/theme-wallpaper-blur.png)

![Danh sách bộ giao diện với bản xem trước sáng và tối của bộ Blue Hour đã lưu](docs/screenshots/readme/theme-sets.png)

## Tính năng

**Đăng nhập và tài khoản**

- [x] Đăng nhập QR như thiết bị bổ sung; đăng nhập email và mật khẩu, xác minh trên điện thoại khi cần
- [x] Tự động đăng nhập khi khởi động (tùy chọn), lưu thông tin trong kho khóa hệ điều hành
- [x] Khôi phục phiên, chạy khi đăng nhập, tùy chọn khởi động ẩn trong khay, và đăng xuất
- [x] Giải mã Letter Sealing, nhập khóa mã hóa từ điện thoại, khôi phục khóa nhóm và yêu cầu lại khóa từ tin lỗi
- [x] Mã hóa bộ nhớ đệm tin nhắn khi có khóa trong kho khóa hệ điều hành, giới hạn theo cuộc trò chuyện và cảnh báo dọn bớt
- [x] Sửa tên hiển thị, trạng thái, ảnh đại diện (hỗ trợ video) và ảnh bìa của mình

**Trò chuyện và tin nhắn**

- [x] Trò chuyện 1:1, nhóm, nhiều người, tài khoản chính thức; danh sách bạn bè, thêm bạn bằng LINE ID và hồ sơ người dùng
- [x] Văn bản, ảnh, video, tin nhắn thoại, tệp và sticker. Tin nhắn Flex nhận được và liên kết có hỗ trợ xem trước hiển thị dưới dạng thẻ.
- [x] Nhiều ảnh gửi cùng lúc hiện thành một lưới như trên LINE; nhấp chuột phải vào một ảnh để trả lời, thả cảm xúc, chuyển tiếp hoặc lưu ảnh đó
- [x] Trả lời trích dẫn, mở tin gốc, nhảy đến tin đã đọc cuối và tải lịch sử cũ khi cuộn
- [x] Sao chép toàn bộ hoặc một phần tin nhắn; thu hồi tin đã gửi và áp dụng thu hồi từ thiết bị khác
- [x] Sáu biểu cảm LINE chuẩn và danh sách người đã biểu cảm. Biểu cảm bằng emoji LINE chưa hoạt động ổn định. [Lỗi đã biết](#đang-thực-hiện)
- [x] Nhắc tên thành viên nhóm bằng @, @all, thông báo khi được nhắc và mở hồ sơ người được nhắc
- [x] Chèn emoji Unicode, gửi emoji LINE đã sở hữu trong nội dung tin nhắn và hiển thị emoji LINE nhận được dưới dạng ảnh tĩnh
- [x] Sáu biểu cảm chuẩn dùng hình của chính LINE, tải một lần từ tiện ích Chrome của LINE (khoảng 5 MB, qua Cửa hàng Chrome trực tuyến của Google) rồi lưu lại; khi chưa tải được thì hiện icon đi kèm app
- [x] Poll LINE gốc: xem, bình chọn và tạo poll văn bản với nhiều lựa chọn, ẩn danh, cho thành viên thêm lựa chọn và hạn chót
- [x] Tìm tin nhắn trong cuộc trò chuyện trên lịch sử đã lưu, 50 kết quả mỗi trang, nhảy đến tin
- [x] Một ô tìm chung cho chat, bạn bè và tin nhắn trong mọi cuộc trò chuyện (Ctrl+K; lịch sử đã lưu, gom theo cuộc trò chuyện, bỏ qua cuộc trò chuyện đã ẩn)
- [x] Xuất lịch sử đã lưu của một cuộc trò chuyện ra tệp .txt có bố cục giống bản xuất của LINE, hoặc tệp .csv để mở bằng bảng tính, từ menu cuộc trò chuyện (**Xuất lịch sử…**); ảnh, nhãn dán và tệp được ghi thành [Ảnh], [Nhãn dán], [Tệp], và chỉ gồm tin đã lưu trên máy này
- [x] Lọc cuộc trò chuyện, tìm theo tên/bản xem trước, ghim, ẩn, chặn, tắt tiếng và lưu theo tài khoản
- [x] Hiển thị trạng thái đã đọc và danh sách người đã đọc trong nhóm, tạm dừng đã đọc toàn cục hoặc theo liên hệ, đánh dấu đã đọc đến hiện tại và đồng bộ chưa đọc từ thiết bị khác
- [x] Bản nháp, xem trước ảnh và video đính kèm, dán, kéo thả và xếp tin nhắn chờ khi mất kết nối
- [x] Chọn Enter hoặc Ctrl+Enter để gửi từ ô soạn chính, có tùy chọn xem lại tệp đã chọn hoặc kéo thả trước khi gửi
- [x] Tùy chọn giữ văn bản và ảnh đã tải của tin nhắn người gửi thu hồi
- [x] Chọn nhiều tệp một lần, và đính kèm thư mục dưới dạng một tệp .zip (bấm chuột phải vào nút đính kèm hoặc nhấn Ctrl+Shift+O)
- [x] "Mở bằng LINE GTK" từ trình quản lý tệp: chọn cuộc trò chuyện, tệp nằm chờ trong phần đính kèm đến khi bạn bấm Gửi
- [x] Chuyển tiếp chữ, nhãn dán, ảnh, video hay tệp từ menu chuột phải: chọn cuộc trò chuyện, chữ hoặc tệp nằm chờ trong ô soạn tin đến khi bạn bấm Gửi (nhãn dán được gửi ngay khi chọn)
- [x] Nhắc tôi sau từ menu chuột phải của tin nhắn (sau 1 giờ, sau 3 giờ hoặc 9:00 sáng mai): thông báo trên màn hình mở đúng cuộc trò chuyện tại tin đó, lời nhắc đến hạn lúc app đang tắt sẽ hiện ở lần đăng nhập sau
- [x] [Gửi văn bản an toàn hơn](docs/messaging-m0.md): hiện **Chưa xác định** khi chưa rõ kết quả; kiểm tra đích trước khi gửi lại, không tự gửi lại sau timeout

**Sticker và emoji**

- [x] Bộ chọn sticker với bộ đã sở hữu, bộ của nhà sáng tạo từ LINE STORE và bộ PNG/APNG cá nhân
- [x] Nhập sticker với kiểm tra từng tệp, tiến trình, hủy, thử lại, đổi tên, xóa và khôi phục bộ cũ
- [x] Chỉnh kích thước và nền, chuyển GIF, tối ưu (độ phân giải, khung hình, bảng màu) và xem trước động khi rê chuột
- [x] Gợi ý sticker đã sở hữu khi gõ và tìm GIF/meme qua KLIPY hoặc GIPHY bằng khóa API của bạn

**Nhóm, media và tệp**

- [x] Thông báo nhóm có tên cho mời, tham gia, rời, xóa thành viên, đổi tên và đổi ảnh nhóm
- [x] Danh sách thành viên nhóm có tìm kiếm, lời mời đang chờ, hồ sơ và mời tối đa 100 bạn
- [x] Tên người gửi trong bong bóng nhóm, trích dẫn và tiêu đề thông báo
- [x] Album cuộc trò chuyện và lưu ảnh gốc; trình duyệt media chung cho ảnh, video, liên kết và tệp
- [x] Trình xem ảnh có thu phóng và vẽ, trình phát video, xem trước PDF/văn bản/Markdown, mở tệp và mở thư mục
- [x] Thư mục tải xuống, hỏi mỗi lần lưu, xử lý trùng tên và tiến trình tải
- [x] Thẻ lịch sử cuộc gọi đến, đi, nhỡ và không trả lời, có nhãn riêng cho cuộc gọi nhóm

**Desktop, khôi phục và giao diện**

- [x] Thông báo desktop với tên người gửi/nhóm, ảnh sticker, tiêu đề nhắc tên, âm thanh, âm lượng và tắt tiếng theo cuộc trò chuyện
- [x] [Trả lời từ thông báo](docs/notification-replies.md) bằng hộp soạn riêng, giữ nguyên cuộc trò chuyện và bản nháp đang mở
- [x] Khay hệ thống với cuộc trò chuyện gần đây, huy hiệu chưa đọc, hẹn giờ tắt tiếng, thu nhỏ vào khay và tự chạy khi đăng nhập
- [x] Số tin chưa đọc trên biểu tượng dock/thanh tác vụ (KDE Plasma, Ubuntu Dock, Dash to Dock, Plank), biểu tượng báo hiệu khi có tin nhắc tên chưa đọc
- [x] Khôi phục sau ngủ/mất mạng, thử lại kết nối, phát hiện luồng nhận bị treo và khôi phục cuộc trò chuyện đã lưu khi khởi động
- [x] Discord Rich Presence, chỉnh cỡ chữ và giao diện, hiệu ứng động, hỗ trợ tiếng Việt (mặc định), Thái, Anh và Nhật
- [x] Tùy chỉnh màu sắc, hình nền trò chuyện với hiệu ứng làm mờ các vùng giao diện, biểu tượng và phông chữ đã cài. Có sẵn các chủ đề Catppuccin và hỗ trợ lưu, nhập, xuất [bộ giao diện](docs/theme-sets.md).
- [x] Giữ bộ nhớ đệm, giới hạn tin nhắn mỗi cuộc trò chuyện, xóa cache theo phần, chẩn đoán và khởi động lại tiến trình giao thức
- [x] Gọi thoại 1:1 thử nghiệm sau khi bật tùy chọn; cần đăng nhập QR và có thể không ổn định

### Phím tắt

Nhấn **F1** hoặc chọn **Phím tắt** trong menu cuộc trò chuyện để xem danh sách đầy đủ. **Ctrl+K** mở tìm kiếm, **Enter** mở kết quả đầu tiên. **Alt+↑/↓** chuyển giữa các cuộc trò chuyện đang hiển thị và **Alt+Shift+↑/↓** chuyển đến cuộc trò chuyện chưa đọc trước hoặc sau. **Ctrl+L** đưa con trỏ vào ô soạn tin, **Alt+End** nhảy đến tin mới nhất và **Esc** đóng bảng đang mở để trở về cuộc trò chuyện.

### Giới hạn hiện tại

- Chưa có gọi thoại ổn định, gọi video, gọi nhóm và chia sẻ màn hình.
- Ứng dụng hỗ trợ một tài khoản đăng nhập tại một thời điểm. Chưa có sao lưu trò chuyện và chuyển tài khoản sang thiết bị khác.
- Album chỉ để xem. Chưa hỗ trợ video trong album và phát emoji LINE động.

### Thông báo đã đọc và trạng thái chưa đọc

Bật **Không đánh dấu đã đọc** ở đầu cửa sổ để ứng dụng ngừng gửi thông báo đã đọc. Thiết lập được giữ sau khi khởi động lại và huy hiệu chưa đọc vẫn hiển thị. Tắt thiết lập này không đánh dấu tất cả là đã đọc ngay; thao tác thông thường như mở cuộc trò chuyện sẽ tiếp tục gửi thông báo. Với cuộc trò chuyện đang mở ở phần tin mới nhất, nhấp vào nội dung hoặc ô nhập, gõ phím hay cuộn có thể gửi thông báo đã đọc. Việc đọc lịch sử cũ, bật tạm dừng toàn cục hoặc tạm dừng theo liên hệ sẽ ngăn thao tác này. Thiết lập không ảnh hưởng đến trạng thái đã đọc trước đó hoặc từ thiết bị khác.

Để tạm dừng cho một người, nhấp chuột phải vào cuộc trò chuyện và chọn **Không đánh dấu đã đọc cho người bạn này**. Ảnh đại diện sẽ có biểu tượng che mắt. Mở cuộc trò chuyện hoặc nhận tin mới vẫn giữ trạng thái chưa đọc. Dùng cùng menu để bật lại; riêng thao tác bật lại không gửi thông báo đã đọc. Thiết lập được lưu theo tài khoản. Việc bật lại cho một người không có tác dụng khi tạm dừng toàn cục đang bật hoặc tự động đánh dấu đã đọc đang tắt.

Dùng **Đánh dấu đã đọc đến đây** ở đầu cuộc trò chuyện hoặc trong menu chuột phải để chỉ đánh dấu những tin đã nhận đến thời điểm đó. Thiết lập tạm dừng vẫn giữ nguyên nên tin mới tiếp tục chưa đọc. Chỉ phạm vi gửi thành công mới được đồng bộ; tin đến trong lúc gửi hoặc yêu cầu thất bại không xóa nhầm số chưa đọc. Thông báo đã đọc từ thiết bị khác vẫn cập nhật huy hiệu, cuộc trò chuyện đang mở và khay hệ thống. Đồng bộ này không gửi thêm thông báo đã đọc và kiểm tra số chưa đọc trên máy chủ khi cần để tránh xóa nhầm tin mới.

### Tin nhắn và quản lý cuộc trò chuyện

Nhấn mũi tên cạnh tin nhắn hoặc chọn **Trả lời** trong menu chuột phải để trích dẫn. Hủy bằng × hoặc Esc; chuyển sang cuộc trò chuyện khác cũng xóa trích dẫn. Nút mặt cười hoặc mục **Biểu cảm** cho phép chọn sáu biểu cảm chuẩn. Nhấn biểu cảm cạnh tin nhắn để thêm hoặc gỡ. Nhấp chuột phải hoặc nhấn giữ để xem ai đã dùng. Bộ chọn có cả biểu cảm bằng emoji LINE, nhưng chúng có thể không hiện trong ứng dụng này hoặc trên thiết bị khác.

Trong cuộc trò chuyện, nhấn **Ctrl+F** hoặc chọn biểu tượng tìm kiếm để tìm nội dung và tên tệp đã lưu trên máy. Kết quả xếp từ mới đến cũ, mỗi trang 50 mục. Chọn kết quả để nhảy đến tin nhắn.

Để tìm mọi thứ cùng lúc, nhấn **Ctrl+K** hoặc biểu tượng tìm kiếm cạnh **Trò chuyện**. Chat và bạn bè khớp hiện ngay khi gõ; tin nhắn từ mọi cuộc trò chuyện hiện sau, gom theo cuộc trò chuyện, cuộc có tin khớp mới nhất đứng đầu. Dùng **Tất cả**, **Chat**, **Bạn bè** hoặc **Tin nhắn** để thu hẹp kết quả; **Ctrl+Shift+F** mở thẳng phần **Tin nhắn**. Chọn một tin để nhảy đến tin đó, hoặc chọn tên cuộc trò chuyện trong phần tin nhắn để mở nó với ô tìm kiếm đã điền sẵn. Cuộc trò chuyện đã ẩn không được tìm, và chỉ tìm trong lịch sử đã lưu trên máy này.

Nhấp chuột phải vào cuộc trò chuyện riêng và xác nhận **Chặn** để chặn người đó trên LINE. Bỏ chặn ở cùng menu hoặc **Cài đặt → Tính năng → Người dùng bị chặn**. Lịch sử được giữ lại, danh sách có dấu chặn, và ô nhập cùng yêu cầu gửi trong cuộc trò chuyện riêng bị vô hiệu hóa. Tin nhắn của người đó trong nhóm vẫn hiển thị. Danh sách chặn trên máy chủ được làm mới khi khởi động, sau khi máy thức dậy và khi thiết bị khác thay đổi; nếu yêu cầu lỗi, trạng thái đã xác nhận trước đó được giữ. Chặn không thay đổi thiết lập đã đọc. Cách xử lý trong nhóm theo [trợ giúp LINE](https://help2.line.me/line/smartphone?contentId=200002013&lang=ja).

Nhấp chuột phải để ghim hoặc bỏ ghim cuộc trò chuyện với bạn bè. Mục ghim nằm trên cùng; trong mỗi nhóm, cuộc trò chuyện vẫn sắp theo thời gian mới nhất. Bộ lọc tìm kiếm, danh mục và ẩn vẫn áp dụng. Ghim được lưu theo tài khoản trên máy này và không gửi thông báo đã đọc. Nhấp chuột phải để ẩn cuộc trò chuyện khỏi danh sách, kết quả tìm kiếm và mục gần đây trong khay. Khôi phục tại **Cài đặt → Tính năng → Cuộc trò chuyện đã ẩn**. Lịch sử không bị xóa; ẩn hoặc khôi phục không đánh dấu đã đọc. Nếu ẩn cuộc trò chuyện đang mở, lựa chọn được bỏ mà không mở cuộc khác. Trạng thái ẩn vẫn còn sau tin mới và khởi động lại, nhưng không đồng bộ sang thiết bị khác; thiết lập thông báo độc lập.

Chọn **Thu hồi** trên tin đã gửi và xác nhận để yêu cầu LINE thu hồi. Nội dung chỉ được thay bằng thông báo thu hồi sau khi LINE xác nhận thành công; nếu thất bại, tin gốc được giữ. LINE quyết định giới hạn thời gian và điều kiện, và hiển thị thông báo chuẩn cho người nhận. Sự kiện thu hồi từ thiết bị khác cũng được áp dụng và lưu ID theo tài khoản để tải lại lịch sử hoặc khởi động lại không khôi phục nội dung. Ảnh và tệp đã tải về máy không bị xóa.

Bạn có thể giữ nội dung người gửi đã thu hồi bằng **Cài đặt → Tính năng → Giữ tin nhắn người khác đã thu hồi** (mặc định tắt). Tùy chọn chỉ áp dụng cho văn bản nhận được và ảnh đã tải xong sau khi bật. Nội dung đã giữ được làm mờ trong cuộc trò chuyện cho đến khi bạn chọn xem.

Bộ chọn sticker có bản xem trước khi rê chuột, với kích thước có thể chỉnh trong cài đặt và hỗ trợ phát ảnh động đã lưu trong bộ nhớ đệm. Bộ chọn emoji trong ô soạn tin chèn emoji Unicode bằng phông hệ thống (`noto-fonts-emoji` trên Arch) hoặc emoji từ bộ LINE bạn sở hữu để gửi trong nội dung tin nhắn. Emoji LINE nhận được hiển thị dưới dạng ảnh tĩnh. Khi không tải được ảnh, ứng dụng hiển thị văn bản thay thế. Phần trích dẫn và bản xem trước cũng dùng văn bản thay thế.

Trong bộ chọn sticker, dùng **Từ LINE STORE** để xem trước và tải bộ của nhà sáng tạo qua liên kết hoặc ID. **Nhập tệp PNG** cho phép xem trước, chọn ảnh và lưu vào bộ mới hoặc bộ cá nhân hiện có (tối đa 100 tệp mỗi lần, 10 MiB và 2048 × 2048 pixel mỗi ảnh; PNG và APNG). Ứng dụng lưu bản sao riêng theo tài khoản, nên di chuyển tệp gốc hoặc xóa bộ nhớ đệm không làm mất bộ ảnh. Có thể đổi tên, thêm ảnh, chỉnh kích thước/nền và xóa ảnh hoặc bộ. Bộ LINE đã sở hữu gửi sticker gốc; ảnh nhập gửi dưới dạng ảnh thông thường. Ảnh cá nhân mặc định giữ nguyên kích thước và nền.

Ảnh APNG động được giữ nguyên bản gốc và chuyển sang GIF khi gửi. Chọn **Tối ưu ảnh** để xem dung lượng trước/sau, tùy chọn giảm kích thước, tốc độ khung hình và số màu GIF. Ảnh tĩnh dùng nén PNG không mất dữ liệu; thiết lập được lưu cho từng ảnh. GIF có thể lớn hơn bản APNG và không giữ được mức trong suốt trung gian.

Sticker động chưa lưu thiết lập mặc định dùng **128 px, 10 fps, 64 màu** để giảm dung lượng bên nhận. Với ảnh đã có thiết lập cũ, chọn **GIF nhẹ** để xem trước cấu hình này rồi lưu hoặc gửi. Có thể giảm tiếp xuống 96 px, 5–8 fps hoặc 32 màu; ảnh tĩnh vẫn giữ kích thước gốc theo mặc định.

### Tìm GIF và meme

Nút **GIF** cạnh nút sticker tìm GIF và meme trên KLIPY hoặc GIF và sticker trên GIPHY bằng khóa API của bạn. Ứng dụng lưu khóa trong Secret Service. Từ khóa tìm kiếm và địa chỉ IP của bạn được gửi đến nhà cung cấp. Kết quả bạn chọn nằm trong phần đính kèm cho đến khi bấm Gửi. **Google Hình ảnh** mở trình duyệt để bạn sao chép ảnh và dán vào ô soạn tin.

### Nhóm, thông báo và khôi phục kết nối

Các sự kiện mời, tham gia, rời và xóa thành viên nhóm hiển thị thành dòng thông báo có tên, kể cả khi liên quan nhiều người. Tên được tải nền. Sự kiện máy này nhận được lưu theo tài khoản và hiển thị cùng tin nhắn theo thời gian sau khi mở lại hoặc khởi động lại. Giới hạn là 500 sự kiện mỗi cuộc trò chuyện và 5.000 mỗi tài khoản; xóa bộ nhớ đệm tin nhắn cũng xóa chúng. Không thể trả lời dòng thông báo và ID sự kiện không được dùng để gửi trạng thái đã đọc. API lịch sử không cung cấp sự kiện nhóm cũ; sự kiện bị lỡ khi ứng dụng đóng hoặc ngắt kết nối chỉ xuất hiện nếu LINE gửi lại. Bong bóng nhóm và trò chuyện nhiều người hiển thị tên người gửi, kể cả người chưa kết bạn, và cập nhật tên cùng tên trong trích dẫn sau khi tra cứu nền.

Thông báo nhóm hiển thị **Người gửi (Tên nhóm)** cho văn bản, ảnh và sticker. Việc tra tên đợi tối đa 1,2 giây; nếu cần, ứng dụng hiển thị tên tạm để phân biệt thành viên rồi âm thầm cập nhật cùng thông báo. Thông báo sticker hiển thị ảnh tĩnh nếu máy chủ thông báo hỗ trợ ảnh trong nội dung. Ảnh cũng được đợi tối đa 1,2 giây; có thể hiện thông báo chữ trước rồi cập nhật âm thầm. Thông báo đã đóng không bật lại khi ảnh đến muộn. Máy chủ khác dùng gợi ý ảnh và biểu tượng sticker, với chữ dự phòng. Ảnh thông báo là PNG trong suốt tối đa 200 × 100 px và bị xóa cùng bộ nhớ đệm sticker. Nhấp thông báo mở cuộc trò chuyện; thiết lập tắt tiếng vẫn áp dụng.

Sau khi máy thức dậy, ứng dụng đợi hai giây rồi kết nối lại luồng nhận bằng phiên đã lưu, làm mới danh sách và 80 tin gần nhất của cuộc trò chuyện đang mở, rồi hợp nhất không trùng lặp. Bản nháp, trích dẫn, vị trí cuộn, mục ẩn/ghim và thiết lập tạm dừng đã đọc được giữ. Chỉ làm mới không gửi trạng thái đã đọc. Tin đang gửi được hợp nhất sau khi gửi xong. Nếu chưa kết nối được, giao diện hiện có vẫn giữ và ứng dụng thử lại sau 3, 10 và 30 giây. Sau đó có nút **Thử lại**; mạng trở lại cũng kích hoạt khôi phục. Ứng dụng dùng thông báo thức dậy của logind, với kiểm tra khoảng cách thời gian định kỳ làm phương án dự phòng. Bản xem trước trò chuyện được cập nhật khi tải tin; tải nền tối đa hai cuộc cùng lúc và trở về **Nhấn để mở** nếu không lấy được tin mới nhất.

### Media và album

Nhấn nút phát trên ảnh thu nhỏ video để mở trình xem có điều khiển phát/tạm dừng, vị trí, thời gian và âm lượng. Có thể phát lại sau khi kết thúc, lưu video gốc hoặc đóng để dừng. Cần backend media GTK và codec phù hợp. Nếu không phát được, dùng **Thử lại**, **Mở bằng ứng dụng khác** hoặc tải xuống. Nếu bản gốc trên LINE đã hết hạn, ứng dụng báo lỗi thay vì lưu ảnh thu nhỏ như video. Video trong album chưa được hỗ trợ.

Dùng **Album** ở đầu cuộc trò chuyện để mở album của nó, hoặc **Tất cả cuộc trò chuyện** để xem toàn bộ. Khi chưa chọn cuộc trò chuyện, danh sách tổng hiện mặc định. Mở ảnh để phóng to và lưu bản gốc từ ảnh hoặc trình xem. Vị trí lưu và hộp thoại theo thiết lập tải ảnh hiện có; lưu thông thường không ghi đè tệp trùng tên. Ảnh gốc được tải từng đợt 12 ảnh, tối đa ba lượt đồng thời, và dùng lại từ bộ nhớ đệm. Hỗ trợ JPEG, PNG, GIF, WebP; tối đa 50 MB mỗi ảnh. Video trong album được đánh dấu chưa hỗ trợ; chưa thể tạo album hoặc thêm/xóa ảnh. Dùng **Thử lại** khi tải lỗi hoặc làm mới thông tin album đã cũ.

## Yêu cầu

Đăng nhập email xác thực ứng dụng như thiết bị PC bổ sung và có thể cần nhập mã xác minh trên điện thoại. Thông thường ứng dụng khôi phục phiên bằng thông tin xác thực PC. Bật **Lưu thông tin đăng nhập và tự động đăng nhập khi khởi động** để lưu email và mật khẩu vào kho khóa hệ điều hành sau khi đăng nhập thành công. Có thể thêm, đổi hoặc xóa tại **Cài đặt → Tài khoản → Tự động đăng nhập khi khởi động**.

Tự động đăng nhập chỉ chạy một lần khi khởi động. Ứng dụng ưu tiên phiên đã lưu và chỉ thử email khi phiên thiếu hoặc hết hiệu lực. Lỗi mạng tạm thời không kích hoạt đăng nhập bằng mật khẩu; bị ngắt sau khi đăng nhập từ PC khác cũng không tự đăng nhập lại. Mã xác minh trên điện thoại sẽ được hiển thị khi cần; sai thông tin đăng nhập đưa về màn hình đăng nhập thủ công. Email và mật khẩu được lưu trong kho khóa tương thích Secret Service như GNOME Keyring, không nằm trong tệp cấu hình hoặc tham số dòng lệnh. Nếu lưu hoặc đọc kho khóa thất bại, tự động đăng nhập bị tắt hoặc chuyển sang thủ công. Có thể cần mở khóa kho khóa. Xóa thông tin hoặc đăng xuất thủ công sẽ tắt tự động đăng nhập và xóa thông tin đã lưu. Tính năng gọi thoại thử nghiệm yêu cầu đăng nhập QR.

| Phụ thuộc | Ghi chú |
| --- | --- |
| Rust | Bản stable |
| GTK4 + Libadwaita | GTK4 4.14+ và Libadwaita 1.5+; trên Arch: `pacman -S gtk4 libadwaita` |
| Deno | Deno 2; biên dịch giao thức khi build; chạy từ mã nguồn dùng `deno` hoặc `DENO` |
| Python 3 | Kiểm tra phụ thuộc và gói |
| ffmpeg / ffprobe | Ghi âm và ảnh thu nhỏ video |
| libsecret (`secret-tool`) + Secret Service | Cần cho tự động đăng nhập email |
| Tùy chọn | `pdftoppm`, `pdftotext` để xem trước PDF |

Ứng dụng chạy trên Wayland và X11; chủ yếu được thử trên các desktop dựa trên Arch.

## Cài đặt từ mã nguồn

Tải Flatpak (khuyên dùng) hoặc gói `.tar.gz` dựng sẵn tại [GitHub Releases](https://github.com/WindyWin/Line-GTK/releases), rồi cài Flatpak bằng `flatpak install --user ./line-gtk-0.3.0-x86_64.flatpak`. Bản fork này không phát hành gói AUR; gói `line-gtk` trên AUR do bên thứ ba đóng gói từ dự án gốc. Nếu biên dịch từ mã nguồn, hãy chuẩn bị các công cụ ở trên.

Tiếng Việt và tiếng Anh mặc định dùng `Noto Sans`, kể cả phông dự phòng khi chọn phông tùy chỉnh cho cuộc trò chuyện và ô soạn tin. Trên Arch, cài `noto-fonts`. Thiết lập tiếng Việt cũ dùng `Noto Sans Thai` được chuyển tự động. Khi chọn tiếng Nhật với phông mặc định, ứng dụng dùng `Noto Sans CJK JP`. Trên Arch, cài `noto-fonts-cjk` cho tiếng Nhật.

```bash
git clone https://github.com/WindyWin/Line-GTK.git
cd Line-GTK
cargo build --release
./scripts/build-sidecar.sh
LINE_GTK_ROOT="$PWD" ./target/release/line-gtk
```

Lần đầu biên dịch tiến trình giao thức cần GitHub, npm và bộ chạy cho trình biên dịch Deno. Mã nguồn của các thư viện được ghim phiên bản và kiểm tra bằng checksum trước khi đưa vào `protocol/vendor/deps`. Khi đã lưu phụ thuộc vào bộ nhớ đệm, có thể dùng `DENO_OFFLINE=1 ./scripts/build-sidecar.sh`. Xem [ghi chú về thư viện giao thức](docs/protocol-reliability.md).

Trên x86-64, có thể tự tạo gói Flatpak bằng `./packaging/make-flatpak.sh` sau khi cài Flatpak và Flatpak Builder. Xem [hướng dẫn đóng gói cục bộ](packaging/README.md#flatpak-bundle).

## Bảo mật kết nối

Từ 2026-11-18, Line-GTK mặc định dùng LEGY không bọc mã hóa riêng, qua HTTPS. Ứng dụng kết nối trực tiếp đến LINE tại `legy.line-apps.com`, và TLS bảo vệ dữ liệu trên đường truyền. Lớp mã hóa bổ sung của LEGY được tắt vì cổng mã hóa của LINE bắt đầu trả lỗi HTTP 404. Letter Sealing là lớp mã hóa đầu cuối riêng cho các tin nhắn có hỗ trợ và không bị ảnh hưởng. Xem [thiết lập kết nối](protocol/src/connection.ts) và [báo cáo lỗi cổng kết nối](https://github.com/evex-dev/linejs/issues/280).

Khi dùng LEGY không bọc mã hóa riêng, bất kỳ ai xem được nội dung bên trong kết nối TLS đều có thể đọc mã thông báo xác thực và chi tiết yêu cầu. Ví dụ, proxy của công ty hoặc trường học có thể kiểm tra lưu lượng HTTPS bằng chứng chỉ gốc riêng mà máy bạn tin cậy. Phần mềm độc hại trên máy cũng có thể đọc được dữ liệu này nếu xem được nội dung kết nối.

Để dùng lại chế độ tự động của linejs, thoát Line-GTK rồi chạy lệnh dưới đây với tiến trình giao thức đã biên dịch. Dùng `true` để buộc mã hóa LEGY cho các yêu cầu có hỗ trợ. Nếu cổng mã hóa vẫn lỗi, bỏ biến này hoặc đặt thành `false` để trở về mặc định.

```bash
LINE_GTK_LEGY_ENCRYPTED=auto LINE_GTK_ROOT="$PWD" ./target/release/line-gtk
```

## Kiểm tra khi phát triển

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
deno task --config protocol/deno.json check
```

## Đang thực hiện

- Gửi tin nhắn văn bản theo lịch nằm trong kế hoạch. Mã xử lý sự kiện cuộc gọi, giữ tin nhắn đã thu hồi và gợi ý sticker đã sở hữu đã được tích hợp. Cả ba phần vẫn cần thử trên LINE thật theo lộ trình. [Tiến độ chuyển tính năng](docs/yuki-fork-port-roadmap.md#progress)
- Biểu cảm bằng emoji LINE có thể không hiện trong ứng dụng này hoặc trên thiết bị khác sau khi gửi. Chưa xác định nguyên nhân.
- Nhánh cục bộ `food-polls` bổ sung tính năng lên lịch bình chọn món ăn. Phần này chưa được công bố hoặc tích hợp.
- Biểu tượng ứng dụng mới đang được xem xét. [PR #7](https://github.com/WindyWin/Line-GTK/pull/7)

## Giải mã tin nhắn và thông tin nhóm

Nếu lần đăng nhập trước lưu sai khóa mã hóa, dùng nút làm mới khóa tại **Cài đặt → Tài khoản** hoặc trên bong bóng báo lỗi giải mã để xác thực lại bằng QR trên điện thoại. Khóa riêng đã lưu được giữ và thế hệ khóa đúng được lấy từ điện thoại. Thông tin nhóm được tải theo từng đợt; tên và ảnh được lưu để hiển thị sau khi khởi động lại.

## Cảnh báo

Đây là ứng dụng không chính thức. Việc sử dụng có thể vi phạm Điều khoản dịch vụ của LINE. Nên dùng tài khoản phụ hoặc phiên thiết bị bổ sung. Thay đổi đăng nhập hay mã hóa của LINE có thể khiến ứng dụng ngừng hoạt động.

## Ghi nhận

Giao thức và mã hóa đầu cuối truy cập LINE qua [linejs](https://github.com/evex-dev/linejs) của [evex-dev](https://github.com/evex-dev). Ứng dụng này là giao diện GTK dùng thư viện đó và không liên kết với LINE Corporation hay evex-dev.

## Giấy phép

[GPL-3.0-or-later](LICENSE)
