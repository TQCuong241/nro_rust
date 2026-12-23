# Ngọc Rồng Chill — Client

Giữ hai thư mục `client` và `server` cạnh nhau. Cargo dùng các thư viện trong `../server/crates`. Chạy các lệnh dưới đây từ thư mục `client`.

## Windows

Cài Rust và Visual Studio Build Tools với thành phần Desktop development with C++. Chạy [RunClientRust.bat](RunClientRust.bat) để mở game hoặc [RunClientLocal.bat](RunClientLocal.bat) để thử với server tại `127.0.0.1:14445`. Cả hai sẽ biên dịch nếu chưa có bản chạy.

```powershell
cargo check --locked --all-targets
cargo build --locked --release --bin cuongbro-client
```

File chạy nằm trong `target/release`. Bộ tài nguyên trong `assets` và `bootstrap/client-shell.bin` được nhúng khi biên dịch. Chỉ cần dự án Unity gốc khi tạo lại gói tài nguyên bằng `tools/pack_bootstrap.py`.

## Các thành phần khác

- [Android](ANDROID_BUILD.md) dùng `scripts/build_android_apk.ps1`.
- [Web](web_preview/README.md) dùng `scripts/build_web_preview.ps1`.
- [Quản lý tài khoản](CuongBro_QLTK/) dùng Tauri. Chạy `cargo build --release --locked` từ `CuongBro_QLTK/src-tauri`.

Một số bài kiểm thử cần tài nguyên trong `../server/data` và danh mục vật phẩm ngoại tuyến. Đặt `NRO_TEST_CATALOG_DIR` trỏ tới thư mục chứa `item_template.json` cùng các bảng liên quan trước khi chạy `cargo test --locked --all-targets`.
