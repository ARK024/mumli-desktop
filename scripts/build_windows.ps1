# بناء نسخة مُملي المحمولة لويندوز (Portable ZIP)
# الاستخدام:  powershell -ExecutionPolicy Bypass -File scripts\build_windows.ps1 -Version 1.1.0
#
# المتطلبات على جهازك:
#   - Python 3.10+  (https://python.org — ضع علامة "Add to PATH")
#   - (اختياري) Rust + llvm-mingw لإعادة بناء tinyasr.dll من المصدر

param(
    [string]$Version = "1.1.0",
    [switch]$SkipEngine
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
Write-Host "==> مجلد المشروع: $Root" -ForegroundColor Cyan

# ---------- 1. بيئة افتراضية + التبعيات ----------
$Py = Join-Path $Root ".venv\Scripts\python.exe"
if (-not (Test-Path $Py)) {
    Write-Host "==> إنشاء بيئة افتراضية…" -ForegroundColor Cyan
    python -m venv .venv
    if (-not (Test-Path $Py)) { throw "تعذّر إنشاء البيئة الافتراضية — تأكد من تثبيت Python" }
}
& $Py -m pip install --upgrade pip --quiet
Write-Host "==> تثبيت التبعيات…" -ForegroundColor Cyan
& $Py -m pip install -r requirements.txt

# ---------- 2. النماذج ----------
Write-Host "==> النماذج…" -ForegroundColor Cyan
& $Py scripts\fetch_models.py
if ($LASTEXITCODE -ne 0) { throw "فشل تنزيل النماذج" }

# ---------- 3. مكتبة المحرّك (tinyasr.dll) ----------
$Dll = Join-Path $Root "engine\tinyasr.dll"
if (-not $SkipEngine -and -not (Test-Path $Dll)) {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Write-Host "==> بناء tinyasr.dll من المصدر…" -ForegroundColor Cyan
        Push-Location (Join-Path $Root "engine-src")
        cargo build --release --features c-api
        Pop-Location
        $Built = Join-Path $Root "engine-src\target\release\tinyasr.dll"
        if (Test-Path $Built) {
            New-Item -ItemType Directory -Force -Path (Join-Path $Root "engine") | Out-Null
            Copy-Item $Built $Dll -Force
        }
    } else {
        Write-Warning "لا يوجد cargo — سأبحث عن tinyasr.dll في engine-src\target"
    }
}
if (-not (Test-Path $Dll)) {
    Write-Warning "engine\tinyasr.dll غير موجود — سيُنشأ zip بدون المحرّك!"
}

# ---------- 4. التغليف ----------
Write-Host "==> التغليف بـ PyInstaller…" -ForegroundColor Cyan
& $Py scripts\build_portable.py --target windows --version $Version
if ($LASTEXITCODE -ne 0) { throw "فشل البناء" }

Write-Host ""
Write-Host "✅ تم. النسخة المحمولة في: dist\mumli-desktop" -ForegroundColor Green
Write-Host "   الحزمة الكاملة: release\mumli-desktop-$Version-windows.zip" -ForegroundColor Green
Write-Host "   حزمة التحديث (بلا نماذج): dist\mumli-desktop-$Version-windows-app.zip" -ForegroundColor Green
