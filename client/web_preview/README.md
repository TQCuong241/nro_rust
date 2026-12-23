# Chạy thử Ngọc Rồng Chill trên web

Bản thử dùng client Rust/WebAssembly, WebGL và cùng giao thức với bản PC. Gateway Node.js phục vụ trang web và chuyển kết nối `/game` đến một cổng TCP trên máy chạy gateway.

Từ thư mục `client`, build bằng PowerShell:

```powershell
rustup target add wasm32-unknown-unknown
./scripts/build_web_preview.ps1
```

Nếu đã chạy game server local ở cổng `14445`, mở gateway:

```powershell
node web_preview/gateway.mjs target/web-preview
```

Mở [http://127.0.0.1:8787](http://127.0.0.1:8787) trên cùng máy. Có thể chọn cổng game qua `NRO_PREVIEW_GAME_PORT` và cổng web qua `NRO_PREVIEW_HTTP_PORT` trước khi mở gateway.

Để thử với dữ liệu riêng, chạy lệnh sau trong thư mục `server`. Test này dùng kho tài khoản trong bộ nhớ và đọc tài nguyên game từ `data`. Nếu bộ catalog test nằm riêng, đặt `NRO_TEST_CATALOG_DIR` tới thư mục đó trước khi chạy.

```powershell
cargo test -p nro-server --test e2e_pipeline serve_browser_preview_fixture -- --ignored --exact --nocapture
```

Lấy số `NRO_PREVIEW_FIXTURE_PORT` mà terminal in ra và gán vào `NRO_PREVIEW_GAME_PORT` trong terminal mở gateway. Để dùng một cổng cố định, đặt cùng giá trị `NRO_PREVIEW_GAME_PORT` cho cả server test lẫn gateway. Dùng tài khoản test `previewplayer` với mật khẩu `previewpass`. Server test chạy 10 phút mặc định. Có thể đặt `NRO_PREVIEW_FIXTURE_SECONDS` trước khi chạy.

Tài nguyên nhận từ game server được giữ trong bộ nhớ của tab. Tải lại trang sẽ tải lại phần tài nguyên tải qua game. Gateway này lắng nghe ở `127.0.0.1` để chạy thử trên máy phát triển.
