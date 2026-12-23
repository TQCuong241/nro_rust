# Ngọc Rồng Chill — Client

Giữ hai thư mục `client` và `server` cạnh nhau. Cargo dùng các thư viện trong `../server/crates`. Chạy các lệnh dưới đây từ thư mục `client`.

## Windows

Cài Rust và Visual Studio Build Tools với thành phần Desktop development with C++. Để chơi thử trên máy này, chạy [TestLocal.bat](../server/TestLocal.bat) theo [hướng dẫn server](../server/README.md) rồi mở [RunClientLocal.bat](RunClientLocal.bat). Dùng [RunClientRust.bat](RunClientRust.bat) cho cấu hình thông thường. Cả hai sẽ biên dịch nếu chưa có bản chạy.

```powershell
cargo check --locked --all-targets
cargo build --locked --release --bin cuongbro-client
```

File chạy nằm trong `target/release`. Bộ tài nguyên trong `assets` và `bootstrap/client-shell.bin` được nhúng khi biên dịch. Chỉ cần dự án Unity gốc khi tạo lại gói tài nguyên bằng `tools/pack_bootstrap.py`.

## Các thành phần khác

- [Android](ANDROID_BUILD.md) dùng `scripts/build_android_apk.ps1`.
- [Web](web_preview/README.md) dùng `scripts/build_web_preview.ps1`.
- [Quản lý tài khoản](CuongBro_QLTK/) dùng Tauri. Chạy `cargo build --release --locked` từ `CuongBro_QLTK/src-tauri`.

## Kiểm thử ngoại tuyến

Dùng Python 3 để tạo danh mục từ file EJSON có sẵn. Các lệnh PowerShell này chạy trong thư mục `client` và không cần MongoDB.

```powershell
python ../server/scripts/export_test_catalog.py
$env:NRO_TEST_CATALOG_DIR = (Resolve-Path ../server/target/test-catalog).Path
cargo test --locked --all-targets
```
