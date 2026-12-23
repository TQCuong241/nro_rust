# Ngọc Rồng Chill — Server

## Chơi thử trên Windows

Tải cả `server` và [client](../client/) về cùng một chỗ. Cài [Rustup](https://rustup.rs/), Visual Studio Build Tools với **Desktop development with C++**, [MongoDB Community Server](https://www.mongodb.com/try/download/community) và [MongoDB Shell](https://www.mongodb.com/try/download/shell). Mở lại cửa sổ dòng lệnh sau khi cài.

1. Nhấp đúp [TestLocal.bat](TestLocal.bat) trong `server`. Lần đầu Cargo cần Internet để tải thư viện và biên dịch. Giữ cửa sổ này mở.
2. Khi thấy `All services started successfully`, đăng ký tài khoản mới tại [web tài khoản](http://127.0.0.1:8081/register).
3. Mở [RunClientLocal.bat](../client/RunClientLocal.bat) trong `client` rồi đăng nhập. Game dùng `127.0.0.1:14445`. Web quản trị dùng cổng `8080`.

[Tài nguyên](data/) gồm `res` từ x1 đến x4, `update_data`, bản đồ, quái, icon và hiệu ứng. [Database mẫu](test-data/game.ejson) có 29 bảng dữ liệu game cùng hai bảng `accounts` và `players` trống. Mỗi người tự tạo tài khoản trên máy của mình.

### Khởi tạo và cập nhật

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
