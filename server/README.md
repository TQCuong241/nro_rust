# Ngọc Rồng Chill — Server

## Chơi thử trên Windows

Tải cả `server` và [client](../client/) về cùng một chỗ. Cài [Rustup](https://rustup.rs/), Visual Studio Build Tools với **Desktop development with C++**, [MongoDB Community Server](https://www.mongodb.com/try/download/community) và [MongoDB Shell](https://www.mongodb.com/try/download/shell). Mở lại cửa sổ dòng lệnh sau khi cài.

1. Nhấp đúp [TestLocal.bat](TestLocal.bat) trong `server`. Lần đầu máy cần Internet để tải res và thư viện Rust. Giữ cửa sổ này mở.
2. Khi thấy `All services started successfully`, đăng ký tài khoản mới tại [web tài khoản](http://127.0.0.1:8081/register).
3. Mở [RunClientLocal.bat](../client/RunClientLocal.bat) trong `client` rồi đăng nhập. Game dùng `127.0.0.1:14445`. Web quản trị dùng cổng `8080`.

[Thư mục data](data/) có `update_data`, bản đồ, quái, icon và hiệu ứng. [Gói res x1–x4](http://161.248.147.204:8082/res.zip) được tải từ VPS. [Database mẫu](test-data/game.ejson) có 29 bảng dữ liệu game cùng hai bảng `accounts` và `players` trống. Mỗi người tự tạo tài khoản trên máy của mình.

## Nguồn tải res

[res-source.json](res-source.json) đặt VPS làm nguồn chính và GitHub làm nguồn dự phòng. Link IP hiện dùng HTTP. Script chỉ nhận ZIP qua HTTP từ đúng URL đã cấu hình, từ chối chuyển hướng và kiểm tra `archiveBytes` cùng `archiveSha256` trước khi giải nén. Nếu tải lỗi hoặc ZIP không khớp, script thử lại từ `fallback` qua HTTPS. Sau khi giải nén, script kiểm tra `counts` và `sha256` của nội dung trước khi cài đặt.

Các lệnh dưới đây chạy trong thư mục `server`. [DownloadRes.bat](DownloadRes.bat) dùng Windows PowerShell 5.1. Bạn có thể chạy nó trước khi cài Rust hoặc MongoDB.

| Lệnh | Tác dụng |
| --- | --- |
| `.\DownloadRes.bat` | Kiểm tra `data\res`, tải hoặc sao chép những file còn thiếu. |
| `.\DownloadRes.bat verify` | Kiểm tra số file và SHA-256 của bộ res đã cài, không dùng mạng. |
| `.\DownloadRes.bat pack` | Đóng gói bốn thư mục `x1` đến `x4` thành `downloads\res.zip` để chia sẻ. |

`TestLocal.bat`, `NroChill.bat start`, `NroChill.bat vps` và `SetupNewServer.bat` tự kiểm tra res. Nếu chạy trực tiếp bằng Cargo, hãy chạy `.\DownloadRes.bat` trước. Bộ mặc định có 4.058 file. Script kiểm tra bản tải trong thư mục tạm trước khi đưa vào `data\res`. Nếu phát hiện file cũ đã được sửa, script dừng để tránh ghi đè.

**Lưu đường dẫn riêng cho một máy.** Sao chép [res-source.json](res-source.json) thành `res-source.local.json`, giữ `counts` và `sha256` của đúng phiên bản rồi sửa trường `source`. Ví dụ hợp lệ gồm `D:/Game/res`, `D:/Game/res.zip` và URL HTTPS tải thẳng ZIP. File cấu hình riêng được Git bỏ qua. Biến môi trường `NRO_RES_SOURCE` có ưu tiên cao hơn trường `source`. Khi đã cài đúng bộ res, script không cần kết nối đến nguồn.

## Chia sẻ res từ VPS

VPS hiện tại cung cấp ZIP tĩnh tại [đường dẫn tải res](http://161.248.147.204:8082/res.zip). Để cập nhật, tạo gói mới, đối chiếu mã kiểm tra rồi thay ZIP trên máy chủ. Khi thay đổi file ZIP, cập nhật `archiveBytes` và `archiveSha256` trong [res-source.json](res-source.json) theo kết quả lệnh `pack`. Nếu thay đổi nội dung, cập nhật cả `counts`, `sha256` và bản dự phòng tương ứng. Giữ bản cũ cho đến khi thử thành công trên máy mới.

### Dùng máy chủ HTTPS riêng

1. Trên VPS Windows đã có res, đặt bốn thư mục `x1`, `x2`, `x3`, `x4` trong `server\data\res`. Chạy `.\DownloadRes.bat pack` từ PowerShell ở `server`. Nếu res nằm ở nơi khác, dùng lệnh bên dưới với đường dẫn thật.
2. Kiểm tra `downloads\res.zip` trước khi chia sẻ. Chỉ đặt ZIP này ở nơi công khai. Không chia sẻ thư mục `data`, file token, bản sao lưu hoặc thông tin đăng nhập VPS.
3. Nếu dùng web tài khoản của phiên bản này, biên dịch lại `account_web`, khởi động lại web và dùng đường dẫn `/download/res` trên tên miền HTTPS của bạn. Web chỉ phục vụ file `res.zip` trong thư mục tải xuống (mặc định là `server\downloads`). Nếu đã đổi `NRO_ACCOUNT_WEB_DOWNLOAD_DIR`, hãy đặt ZIP trong thư mục đó. Bạn cũng có thể đặt ZIP trên một máy chủ HTTPS tĩnh.
4. Để mọi người dùng nguồn mới, sửa trường `source` trong `res-source.json` thành URL công khai. Nếu nội dung khác bộ mặc định, thay cả `counts` và `sha256` bằng kết quả lệnh `pack`. Mã kiểm tra dựa trên đường dẫn và nội dung file nên việc nén lại không làm thay đổi mã này.
5. Thử `.\DownloadRes.bat` và `.\DownloadRes.bat verify` trên bản mã nguồn mới trước khi công bố. Để đổi bộ res trên máy đã cài, dừng server rồi đổi tên thư mục cũ để sao lưu trước khi chạy lại.

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\res.ps1 -Pack -Source 'D:\Game\res'
```

Lệnh `pack` giữ nguyên ZIP cũ nếu file đã tồn tại. Di chuyển bản cũ sang nơi lưu riêng trước khi đóng gói bản mới. Để quay về nguồn GitHub mặc định, dùng lại [cấu hình gốc](res-source.json) và bỏ cấu hình riêng trên máy.

## Khởi tạo và cập nhật database

`TestLocal.bat` dùng riêng database `nrochill_demo` trên MongoDB cục bộ ở cổng `27018`, replica set `nro-rs`. Script chỉ khởi tạo khi database trống. Các lần chạy sau sẽ giữ tiến trình đã lưu. Nếu cổng này đang chạy MongoDB khác, kiểm tra cấu hình trước khi khởi động.

Chạy các lệnh sau trong PowerShell từ thư mục `server`.

| Lệnh | Tác dụng |
| --- | --- |
| `.\TestLocal.bat check` | Khởi tạo nếu cần và kiểm tra tài nguyên cùng database, không mở game hay web. |
| `.\TestLocal.bat update` | Cập nhật 28 bảng game theo ID sau khi tải bản mới. Giữ tài khoản, nhân vật và cấu hình sự kiện hiện có. |

Tắt game server trước khi chạy `update`. Lệnh này có thể thay đổi các vật phẩm, cửa hàng hoặc bản đồ bạn đã tự chỉnh trong database thử nghiệm.

## Biên dịch và vận hành riêng

Thư mục `crates` chứa mã Rust của server game, web tài khoản, web quản trị và các thư viện dùng chung với [client](../client/). Chạy các lệnh sau trong thư mục `server` với Rustup và bộ công cụ C++ cho nền tảng đang dùng.

```powershell
cargo check --workspace --all-targets --locked
cargo build --release --locked -p nro-server
```

[NroChill.bat](NroChill.bat) dùng cấu hình server riêng, mặc định là database `nrochill`. Kiểm tra `config.json` và `server.properties` trước khi chạy. Dùng biến môi trường `NRO_MONGODB_URI` cho địa chỉ kết nối có thông tin xác thực. Giữ thư mục MongoDB, token và bản sao lưu trên máy của bạn.

Để kiểm thử ngoại tuyến, xem [hướng dẫn tạo danh mục từ dữ liệu mẫu](../client/README.md#kiểm-thử-ngoại-tuyến).

Để phục vụ client web, chạy `scripts/build_web_preview.ps1` bên phía client. Web tài khoản tìm bản build ở `../client/target/web-preview` khi chưa có thư mục `web_client`. Các gói tải xuống cho người chơi đặt riêng trong `downloads/`.
