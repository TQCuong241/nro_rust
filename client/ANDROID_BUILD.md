# Hướng dẫn chế độ Mobile & Build Android APK

## 1. Test chế độ Mobile ngay trên PC (Windows)
Bạn có thể bật/tắt **Chế độ Mobile (Analog + Nút Đánh + Đổi mục tiêu + Bàn phím ảo)** theo 3 cách:
- Mở **Chức Năng → Cấu hình → `[x] Chế độ Mobile (Cảm ứng)`**
- Mở **Bảng Mod (`M`) → `Giao diện: Mobile (Analog + Cảm ứng)`**
- Gõ lệnh chat: `mb` hoặc `mobile`

Chế độ sẽ được tự động lưu vào `rms_cache/mobile_mode.txt`. Trên Android/iOS, chế độ Mobile được **tự động bật mặc định**.

## 2. Build file Android `.apk`
Yêu cầu máy đã cài **Android SDK + NDK** (qua Android Studio hoặc Android Command-line Tools) và **JDK 17+**.

Chạy script dựng sẵn trong PowerShell:

```powershell
# Build debug APK
.\scripts\build_android_apk.ps1

# Build release APK tối ưu
.\scripts\build_android_apk.ps1 -Release

# Build release và cài trực tiếp lên điện thoại đang cắm USB (adb)
.\scripts\build_android_apk.ps1 -Release -Install
```

File APK release nằm tại `target/android-artifacts/release/apk/NroChill.apk`.

Khi ký APK, nhập mật khẩu của keystore trong cửa sổ dòng lệnh. Nếu chạy tự động và mật khẩu của khóa trùng với mật khẩu keystore, có thể cấp biến môi trường `NRO_ANDROID_KEYSTORE_PASSWORD` từ kho bí mật của CI. Giữ riêng keystore trong `~/.android/nrochill_android.keystore` để ký các bản cập nhật.
