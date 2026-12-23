# Ngọc Rồng Chill — Server

Thư mục `crates` chứa mã Rust của server game, web tài khoản, web quản trị và các thư viện dùng chung với [client](../client/). Chạy các lệnh sau trong thư mục `server` với Rustup và bộ công cụ C++ cho nền tảng đang dùng.

```powershell
cargo check --workspace --all-targets --locked
cargo build --release --locked -p nro-server
```

## Chạy trên Windows

1. Chuẩn bị tài nguyên game trong `data/`, gồm map, mob, icon, hiệu ứng và dữ liệu cập nhật. Dùng MongoDB riêng với dữ liệu game phù hợp. Cấu hình mặc định dùng replica set `nro-rs` trên `127.0.0.1:27018`.
2. Kiểm tra `config.json` và `server.properties`. Dùng biến môi trường `NRO_MONGODB_URI` cho địa chỉ kết nối có thông tin xác thực.
3. Chạy [NroChill.bat](NroChill.bat) và chọn mục 1 để mở game server cùng hai web. Lệnh `NroChill.bat --help` liệt kê các chế độ chạy.

Kho mã nguồn không kèm dữ liệu vận hành, tài khoản, bản sao MongoDB hay bộ cài. Các bài kiểm thử trong `crates/*/testdata` dùng dữ liệu mẫu. Các bài kiểm thử cần danh mục ngoại tuyến có thể đọc từ `NRO_TEST_CATALOG_DIR`.

Để phục vụ client web, chạy `scripts/build_web_preview.ps1` bên phía client. Web tài khoản tìm bản build ở `../client/target/web-preview` khi chưa có thư mục `web_client`. Các gói tải xuống cho người chơi đặt riêng trong `downloads/`.
