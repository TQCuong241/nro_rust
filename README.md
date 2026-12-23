# Ngọc Rồng Chill · Rust

Chạy game, server và web tài khoản trên **một máy Windows 10/11 64-bit**. Mã nguồn trên GitHub kèm database mẫu, bản đồ, icon và hiệu ứng. Lần chạy đầu, server tự tải [gói res x1–x4 từ VPS](http://161.248.147.204:8082/res.zip) rồi lưu lại trên máy. Bạn tự tạo tài khoản để chơi, không cần thuê VPS hay cấu hình IP công cộng.

**[Tải mã nguồn ZIP](https://github.com/TQCuong241/nro_rust/archive/refs/heads/main.zip)** · [Cài đặt lần đầu](#1-cài-đặt-lần-đầu) · [Vào game](#3-chạy-server-và-vào-game) · [Xử lý lỗi](#6-xử-lý-lỗi)

> **Đã cài đủ công cụ?** Giải nén toàn bộ dự án → mở `server\TestLocal.bat` → đợi `All services started successfully` → [đăng ký tài khoản](http://127.0.0.1:8081/register) → mở `client\RunClientLocal.bat` → chọn **Đổi tài khoản** và đăng nhập. Các đường dẫn `127.0.0.1` chỉ hoạt động khi server đang chạy trên máy bạn.

## 1. Cài đặt lần đầu

Cần Internet trong lần chạy đầu để tải gói res (khoảng 53 MiB) và các thư viện Rust. Nên để trống ít nhất 15 GB cho mã nguồn, tài nguyên và các file sinh ra khi biên dịch, ngoài dung lượng cài các công cụ.

| Cần cài | Lựa chọn khi cài |
| --- | --- |
| [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) | Trong Visual Studio Installer, chọn **Desktop development with C++**, gồm MSVC x64/x86 và Windows 10 hoặc 11 SDK. Máy đã có Visual Studio thì vào **Modify** để thêm thành phần này. |
| [Rustup](https://rustup.rs/) | Tải `rustup-init.exe` cho Windows x64 và dùng lựa chọn mặc định **MSVC**. Rustup cài cả Rust và Cargo. |
| [MongoDB Community Server](https://www.mongodb.com/try/download/community) | Chọn Windows x64, tải bản MSI và cài `mongod.exe`. Script tự chạy một MongoDB cục bộ ở cổng `27018`. Dịch vụ mặc định ở `27017` có thể giữ nguyên. |
| [MongoDB Shell](https://www.mongodb.com/try/download/shell) | Cài riêng `mongosh.exe` cho Windows x64. Chọn thêm vào PATH nếu trình cài đặt có tùy chọn này. MongoDB Compass là công cụ đồ họa, vẫn cần cài Shell. |

Đóng các cửa sổ dòng lệnh cũ. Mở **PowerShell** mới và kiểm tra.

```powershell
rustup --version
cargo --version
mongosh --version
```

Server dùng Rust `1.97.1` theo [rust-toolchain.toml](server/rust-toolchain.toml). Rustup sẽ tải phiên bản này khi chạy lần đầu trong `server`. Client cần Rust từ `1.97`. Nếu máy đã cài Rust từ trước và phiên bản quá cũ, chạy `rustup update stable`.

## 2. Tải và mở đúng thư mục

**Cách dùng ZIP.** Nhấn **Code → Download ZIP** ở nhánh `main` hoặc dùng nút tải ở đầu trang. Chọn **Extract All** và đợi giải nén xong. Dự án có hơn 76.000 file tài nguyên nên bước này có thể mất vài phút. Nên chọn đường dẫn ngắn, dễ ghi, ví dụ `C:\Games\nro_rust-main`. Tránh ký tự `!` trong đường dẫn vì script Windows dùng delayed expansion.

**Cách dùng Git.** Nếu đã cài [Git for Windows](https://git-scm.com/downloads/win), chạy trong PowerShell.

```powershell
git clone --depth 1 https://github.com/TQCuong241/nro_rust.git
cd nro_rust
```

Mở thư mục chứa cả `server` và `client`. Không chạy file bên trong cửa sổ xem ZIP. Giữ hai thư mục cạnh nhau vì client dùng thư viện Rust trong `server\crates`.

```text
nro_rust/
├── README.md
├── server/
│   ├── TestLocal.bat
│   ├── DownloadRes.bat
│   ├── res-source.json
│   ├── NroChill.bat
│   ├── crates/
│   ├── data/
│   │   ├── res/              (x1–x4, tự tạo ở lần chạy đầu)
│   │   ├── update_data/
│   │   └── ...               (map, icon, mob, hiệu ứng)
│   └── test-data/game.ejson
└── client/
    ├── RunClientLocal.bat
    ├── assets/
    ├── bootstrap/
    └── src/
```

Các lệnh PowerShell bên dưới đều bắt đầu từ thư mục này. Trong File Explorer, bấm vào thanh địa chỉ, gõ `powershell` và nhấn Enter để mở PowerShell đúng chỗ.

### Tải res riêng hoặc dùng bản có sẵn

Bạn có thể bỏ qua phần này nếu dùng `TestLocal.bat`. Để **chỉ tải res** mà chưa chạy MongoDB hay biên dịch, mở `server\DownloadRes.bat`. Lệnh `.\server\DownloadRes.bat verify` kiểm tra bộ file trong `server\data\res` mà không dùng mạng.

Nguồn chính là [res.zip trên VPS](http://161.248.147.204:8082/res.zip). Vì link IP dùng HTTP, hãy để script tải và kiểm tra dung lượng cùng mã SHA-256 từ [cấu hình trên GitHub](server/res-source.json) trước khi giải nén. Nếu VPS không phản hồi hoặc ZIP không khớp, script tự chuyển sang [bản dự phòng trên GitHub](https://github.com/TQCuong241/nro_rust/archive/refs/tags/res-8022162.zip). Cả hai nguồn đều phải qua bước kiểm tra nội dung của 4.058 file.

Nếu đã có ZIP hoặc thư mục chứa trực tiếp `x1` đến `x4`, chọn một đường dẫn trên máy rồi chạy trong PowerShell. Script sẽ sao chép hoặc giải nén vào dự án và kiểm tra SHA-256.

```powershell
$env:NRO_RES_SOURCE = 'D:\Game\res.zip'
.\server\DownloadRes.bat
```

Để lưu đường dẫn qua nhiều lần chạy, sao chép [res-source.json](server/res-source.json) thành `server\res-source.local.json` rồi đổi giá trị `source` thành đường dẫn như `D:/Game/res` hoặc link HTTPS tải trực tiếp. Xem [cách đóng gói và dùng res trên VPS](server/README.md#chia-sẻ-res-từ-vps).

## 3. Chạy server và vào game

Bạn không cần nhập database bằng tay. Nếu máy đã chạy MongoDB ở cổng `27018`, kiểm tra đó có phải phiên demo của dự án này trước khi mở server. Script sẽ dùng lại phiên MongoDB ở cổng đó nếu có cùng cấu hình replica set.

1. **Mở `server\TestLocal.bat`.** Script kiểm tra và tải res nếu thiếu, khởi động MongoDB, nạp dữ liệu khi database thử nghiệm còn trống rồi biên dịch bản Release. Lần đầu có thể mất nhiều phút. Các dòng `Compiling` là tiến trình bình thường.
2. **Giữ cửa sổ server mở.** Chờ `All services started successfully`. Trình duyệt có thể mở trang quản trị trước khi server sẵn sàng. Bạn có thể đóng tab quản trị nếu chỉ muốn chơi.
3. **Tạo tài khoản** tại [http://127.0.0.1:8081/register](http://127.0.0.1:8081/register). Dùng tên 5–20 ký tự gồm chữ cái không dấu và chữ số. Mật khẩu dài 8–64 ký tự ASCII, không chứa khoảng trắng. Nhập lại mật khẩu và chọn **Tạo tài khoản**. Dùng mật khẩu riêng cho bản thử nghiệm.
4. **Mở `client\RunClientLocal.bat`.** Lần đầu script sẽ biên dịch client. Chờ game tải tài nguyên. Chọn **Đổi tài khoản**, nhập tài khoản vừa đăng ký rồi nhấn **OK** hoặc Enter.
5. **Tạo nhân vật lần đầu.** Nhập tên chưa có người dùng, dài 5–15 ký tự, ví dụ `chienbinh01`. Chọn dân tộc và kiểu tóc rồi nhấn **Tạo mới**. Khi thấy nhân vật đứng trong bản đồ, bạn đã vào game.
6. **Lần sau** chỉ cần mở lại `server\TestLocal.bat`, chờ server sẵn sàng rồi mở `client\RunClientLocal.bat`. Đăng nhập bằng tài khoản cũ để chơi tiếp.

Có thể chạy bằng PowerShell thay cho nhấp đúp. Mở hai cửa sổ tại thư mục gốc và chạy lần lượt.

**Cửa sổ 1 — server**

```powershell
.\server\TestLocal.bat
```

**Cửa sổ 2 — client**, sau khi server đã sẵn sàng

```powershell
.\client\RunClientLocal.bat
```

> Chơi thử lần đầu bằng đúng hai file trên. `NroChill.bat` mở menu vận hành với database mặc định `nrochill`. `RunClientRust.bat` dùng cấu hình kết nối thông thường. Nút **Về Online** trên màn hình game có nghĩa là bạn đang ở chế độ local.

## 4. Cổng kết nối, dữ liệu và cách tắt

| Thành phần | Địa chỉ mặc định | Cách sử dụng |
| --- | --- | --- |
| Game | `127.0.0.1:14445` | Client local tự kết nối. |
| Web tài khoản | [127.0.0.1:8081/register](http://127.0.0.1:8081/register) | Tạo tài khoản chơi game. [Kiểm tra web](http://127.0.0.1:8081/healthz). |
| Web quản trị | [127.0.0.1:8080](http://127.0.0.1:8080) | Tùy chọn. Khi được hỏi, lấy token của phiên hiện tại từ `server\data\runtime\admin_token.txt`. Giữ kín file này. |
| MongoDB | `127.0.0.1:27018` | Replica set `nro-rs`, database `nrochill_demo`. |

**Tắt sau khi chơi.** Thoát nhân vật và đóng client trước. Trong cửa sổ server đang hiện `Monitoring processes`, nhấn **Q** để dừng game server và hai trang web. Khi thấy `Press any key`, nhấn một phím để đóng cửa sổ. MongoDB vẫn chạy và được sử dụng lại ở lần mở sau.

**Giữ tiến trình chơi.** [File mẫu](server/test-data/game.ejson) có 29 bảng game cùng hai bảng `accounts` và `players` trống. Tài khoản và nhân vật của bạn được lưu trong MongoDB. Khi script tự khởi động MongoDB, thư mục dữ liệu là `server\data\mongo-runtime`. Không xóa thư mục này để sửa lỗi hay chép đè bằng dữ liệu từ máy khác.

## 5. Kiểm tra, sao lưu và cập nhật

**Kiểm tra riêng server.** Lệnh sau có thể khởi tạo MongoDB và biên dịch bản debug. Nếu thấy `check ok` thì server đọc được tài nguyên và database. Lệnh kết thúc sau khi kiểm tra, chưa mở game hay hai trang web.

```powershell
.\server\TestLocal.bat check
```

**Sao lưu trước khi cập nhật.** Thoát game và dừng server. Giữ MongoDB đang chạy. Nếu MongoDB đã tắt, chạy lệnh `check` bên trên trước. Trong một cửa sổ PowerShell riêng, chạy các lệnh sau rồi đóng cửa sổ đó.

```powershell
$env:NRO_MONGODB_URI = 'mongodb://127.0.0.1:27018/?replicaSet=nro-rs'
$env:NRO_MONGODB_DATABASE = 'nrochill_demo'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\server\scripts\backup_mongodb.ps1
```

Khi PowerShell hiện `[Backup] Saved snapshot`, kiểm tra file `.ejson` mới trong `server\backups`. Bản sao lưu có thể chứa tài khoản và tiến trình cá nhân. Hãy lưu riêng, không đăng công khai.

**Lấy mã mới.** Nếu dùng Git, chạy `git pull --ff-only` tại thư mục gốc rồi chuyển đến bước cập nhật dữ liệu. Nếu tải ZIP, giải nén bản mới vào thư mục riêng. Giữ nguyên bản cũ và bản sao lưu cho đến khi đăng nhập lại thành công.

**Khôi phục nhân vật khi đổi thư mục hoặc đổi máy (tùy chọn).** Thực hiện trước lần chạy `TestLocal.bat` đầu tiên ở thư mục mới. Nếu chuyển thư mục trên cùng máy, hãy khởi động lại Windows sau khi sao lưu để MongoDB của bản cũ dừng hẳn. Mở PowerShell tại thư mục mới, thay đường dẫn ví dụ bằng đường dẫn đến bản sao lưu của bạn rồi chạy cả khối lệnh sau.

```powershell
& {
    $backup = (Resolve-Path -LiteralPath 'C:\Backups\mongodb-cu.ejson' -ErrorAction Stop).Path
    $env:NRO_MONGODB_URI = 'mongodb://127.0.0.1:27018/?replicaSet=nro-rs'
    $env:NRO_MONGODB_DATABASE = 'nrochill_demo'
    if (Get-NetTCPConnection -State Listen -LocalPort 27018 -ErrorAction SilentlyContinue) {
        throw 'Cổng 27018 đang được sử dụng.'
    }
    if (Test-Path -LiteralPath '.\server\data\mongo-runtime') {
        throw 'Thư mục này đã có dữ liệu MongoDB.'
    }
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\server\scripts\start_mongodb.ps1
    if ($LASTEXITCODE -ne 0) { throw 'Không khởi động được MongoDB.' }
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\server\scripts\restore_mongodb.ps1 -BackupFile $backup
    if ($LASTEXITCODE -ne 0) { throw 'Khôi phục thất bại.' }
}
```

Chỉ tiếp tục khi thấy `[Restore] Restored` và tên database `nrochill_demo`. Nếu cổng đang bận, thư mục đã có dữ liệu hoặc script báo `skipping restore`, dừng lại để kiểm tra. Giữ nguyên dữ liệu hiện có và không thêm `-Force`.

**Cập nhật dữ liệu và biên dịch lại client** sau khi có mã mới. Mở PowerShell tại thư mục gốc của phiên bản muốn chạy.

```powershell
.\server\TestLocal.bat update
cargo build --locked --release --manifest-path .\client\Cargo.toml --bin cuongbro-client
```

Lệnh `update` cập nhật 28 bảng game theo ID, giữ tài khoản, nhân vật và cấu hình sự kiện hiện có. Dữ liệu bạn đã chỉnh trong các bảng như vật phẩm, cửa hàng và bản đồ có thể bị thay thế. Server tự build lại khi mở. File `RunClientLocal.bat` chỉ build nếu chưa có file chạy, nên sau khi sửa mã client hãy chạy lại lệnh `cargo build` ở trên.

## 6. Xử lý lỗi

Nếu cửa sổ tự đóng, chạy lại file `.bat` từ PowerShell để đọc dòng lỗi đầu tiên. Nhật ký nằm trong `server\logs\nro-server.log` và `server\logs\mongodb.log`.

| Hiện tượng | Cách xử lý |
| --- | --- |
| Không nhận lệnh `cargo` hoặc `rustup` | Cài Rustup, mở PowerShell mới và kiểm tra `cargo --version`. |
| Thiếu `link.exe` hoặc Windows SDK | Mở Visual Studio Installer → **Modify** → **Desktop development with C++**. Kiểm tra MSVC và Windows SDK. Có thể chạy lại từ **Developer PowerShell for VS 2022**. |
| Cargo báo lỗi tải thư viện hoặc toolchain | Kiểm tra kết nối mạng. Từ thư mục `server`, chạy `rustup toolchain install 1.97.1 --profile minimal --component clippy --component rustfmt` rồi thử lại. |
| Thiếu `mongod.exe` hoặc `mongosh.exe` | Kiểm tra cả Community Server và MongoDB Shell. Có thể chỉ định hai đường dẫn theo mẫu bên dưới. |
| Không tải được res hoặc báo `Wrong or damaged res pack` | Kiểm tra nguồn trong `res-source.json` hoặc file cấu hình riêng. Dừng server, đổi tên thư mục `server\data\res` cũ để sao lưu rồi chạy `server\DownloadRes.bat`. Giữ nguyên các thư mục dữ liệu khác. |
| `Missing`, không tìm thấy `data`, `Cargo.toml` hoặc `client-shell.bin` | Giải nén đủ cả hai thư mục. Kiểm tra `server\data\update_data\part`, `server\test-data\game.ejson` và `client\bootstrap\client-shell.bin`. |
| `Unexpected replica set` hoặc cổng đang bận | Kiểm tra các cổng bằng lệnh bên dưới. Đóng đúng phiên thử nghiệm cũ. Nếu cổng `27018` đang thuộc một MongoDB khác, kiểm tra cấu hình của nó trước khi tiếp tục. |
| Chỉ thấy trang hỏi token | Đây là trang quản trị. Đăng ký ở cổng **8081**, không dùng token để đăng nhập game. |
| Web không mở hoặc game không kết nối | Chờ server khởi động xong, thử `/healthz` ở cổng 8081. Mở đúng `RunClientLocal.bat`. Nếu chỉ chạy `check`, mở lại `TestLocal.bat` không kèm tham số. |
| Cảnh báo thiếu `downloads` | Đây là nơi đặt bộ cài PC/APK cho trang tải xuống. Bạn vẫn có thể chơi bằng client build từ mã nguồn. |

**Chỉ định MongoDB thủ công.** Thay các đường dẫn ví dụ bằng vị trí thật của hai file `.exe` trên máy. Chạy trong cùng cửa sổ PowerShell.

```powershell
$env:NRO_MONGOD_PATH = 'C:\Program Files\MongoDB\Server\9.0\bin\mongod.exe'
$env:NRO_MONGOSH_PATH = "$env:LOCALAPPDATA\Programs\mongosh\mongosh.exe"
.\server\TestLocal.bat
```

**Xem tiến trình đang dùng cổng.** Cột `OwningProcess` là PID để đối chiếu trong Task Manager. Không tắt tiến trình lạ hoặc xóa file khóa MongoDB.

```powershell
Get-NetTCPConnection -State Listen |
    Where-Object { $_.LocalPort -in 14445, 8081, 8080, 27018 } |
    Select-Object LocalAddress, LocalPort, OwningProcess
```

## 7. Tài liệu cho người phát triển

- [Server, dữ liệu và cấu hình](server/README.md)
- [Client PC và kiểm thử ngoại tuyến](client/README.md)
- [Build APK Android](client/ANDROID_BUILD.md)
- [Chạy thử bản web](client/web_preview/README.md)

Các bước trong hướng dẫn này dành cho máy cá nhân. Không cần mở cổng ra Internet, cài Android SDK hay Node.js để chơi bản PC local.
