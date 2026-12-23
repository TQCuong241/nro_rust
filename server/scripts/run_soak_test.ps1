<#
.SYNOPSIS
    Chạy Soak Test (2-8 giờ hoặc tùy chọn) cho Ngoc Rong Chill Rust Server.
.DESCRIPTION
    Tập lệnh chạy kiểm tra độ ổn định tải cao (Soak Test):
    - Khởi tạo harness server với cấu hình đầy đủ (TCP mã hóa, logic tick, autosave)
    - Chạy kết hợp các nhóm client:
        + Active gameplay clients (di chuyển, chat liên tục)
        + Reconnect storm (kết nối, handshake, login, ngắt kết nối dồn dập)
        + Slow clients (đọc dữ liệu chậm để tạo backpressure trên socket buffer)
    - Thu thập và in metric trực tiếp định kỳ (ticks, overrun, dropped packets, autosave)
    - Tự động báo cáo kết quả và mã thoát khi hoàn tất hoặc ngắt bằng Ctrl+C.
.PARAMETER Hours
    Thời lượng chạy tính bằng giờ (mặc định 2, ví dụ: 2, 4, 8).
.PARAMETER Seconds
    Ghi đè thời lượng tính bằng giây (dùng để smoke test nhanh, ví dụ: 30, 60).
.PARAMETER ActiveClients
    Số client gameplay hoạt động liên tục (mặc định: 20).
.PARAMETER ReconnectWorkers
    Số worker chạy reconnect storm (mặc định: 6).
.PARAMETER SlowClients
    Số client đọc chậm giả lập backpressure (mặc định: 4).
.EXAMPLE
    .\scripts\run_soak_test.ps1 -Hours 2
    .\scripts\run_soak_test.ps1 -Hours 8
    .\scripts\run_soak_test.ps1 -Seconds 60
#>

param (
    [double]$Hours = 2.0,
    [int]$Seconds = 0,
    [int]$ActiveClients = 20,
    [int]$ReconnectWorkers = 6,
    [int]$SlowClients = 4,
    [int]$ReportInterval = 10
)

$ErrorActionPreference = "Stop"

Write-Host "================================================================================" -ForegroundColor Cyan
Write-Host "  Chuan bi chay Soak Test: Ngoc Rong Chill Rust Server" -ForegroundColor Cyan
Write-Host "================================================================================" -ForegroundColor Cyan

$ArgsList = @("run", "--release", "--bin", "soak_runner", "--")

if ($Seconds -gt 0) {
    $ArgsList += @("--seconds", $Seconds)
    Write-Host "  Thoi luong:       $Seconds giay (Smoke Test)" -ForegroundColor Yellow
} else {
    $ArgsList += @("--hours", $Hours)
    Write-Host "  Thoi luong:       $Hours gio" -ForegroundColor Yellow
}

$ArgsList += @("--active-clients", $ActiveClients)
$ArgsList += @("--reconnect-workers", $ReconnectWorkers)
$ArgsList += @("--slow-clients", $SlowClients)
$ArgsList += @("--report-interval", $ReportInterval)

Write-Host "  Active Clients:   $ActiveClients"
Write-Host "  Reconnect Storm:  $ReconnectWorkers workers"
Write-Host "  Slow Clients:     $SlowClients"
Write-Host "  Report Interval:  $ReportInterval s"
Write-Host "================================================================================" -ForegroundColor Cyan
Write-Host "  Dang build va khoi dong soak runner..." -ForegroundColor Green

& cargo @ArgsList
$ExitCode = $LASTEXITCODE

if ($ExitCode -eq 0) {
    Write-Host "`n  [SUCCESS] Soak test hoan tat thanh cong khong co loi!" -ForegroundColor Green
} else {
    Write-Host "`n  [FAILURE] Soak test that bai hoac bi ngat voi exit code $ExitCode" -ForegroundColor Red
}

exit $ExitCode
