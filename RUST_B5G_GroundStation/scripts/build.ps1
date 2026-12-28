# B5G_GroundStation：建置 Windows x86_64 與 ARM64 單機版，組成可攜包 dist\
# 用法：pwsh -File scripts\build.ps1 [-NoDem]
#   -NoDem：不複製 DEM（內政部 DTM 需另外放進 data\dem\moi20；Copernicus 執行時會自動下載）
# 需求：Rust stable、VS2022 Build Tools；ARM64 主機另需 LLVM clang（ring 編譯用）
param([switch]$NoDem)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$llvm = 'C:\Program Files\LLVM\bin'
if ((Test-Path "$llvm\clang.exe") -and -not ($env:PATH -split ';' -contains $llvm)) { $env:PATH = "$env:PATH;$llvm" }

$targets = @(
    @{ triple = 'x86_64-pc-windows-msvc';  name = 'B5G_GroundStation-x64.exe' },
    @{ triple = 'aarch64-pc-windows-msvc'; name = 'B5G_GroundStation-arm64.exe' }
)
foreach ($t in $targets) { rustup target add $t.triple | Out-Null }

New-Item -ItemType Directory -Force dist | Out-Null
foreach ($t in $targets) {
    Write-Host "== 建置 $($t.triple) ==" -ForegroundColor Cyan
    cargo build --release --target $t.triple
    if ($LASTEXITCODE -ne 0) { throw "建置失敗：$($t.triple)" }
    Copy-Item "target\$($t.triple)\release\B5G_GroundStation.exe" "dist\$($t.name)" -Force
}

@'
@echo off
chcp 65001 >nul
cd /d "%~dp0"
if /I "%PROCESSOR_ARCHITECTURE%"=="ARM64" (set EXE=B5G_GroundStation-arm64.exe) else (set EXE=B5G_GroundStation-x64.exe)
"%EXE%" %*
pause
'@ -replace "`n", "`r`n" | Set-Content -Encoding ascii dist\B5G_GroundStation.bat

# 資料目錄：只放 DEM（設定、TLE、AGI 由程式第一次執行時建立／下載）
New-Item -ItemType Directory -Force dist\data\dem\moi20, dist\data\dem\copernicus | Out-Null
if (-not $NoDem) {
    Copy-Item data\dem\moi20\*.zip dist\data\dem\moi20\ -Force
    Copy-Item data\dem\copernicus\*.tif, data\dem\copernicus\*.none dist\data\dem\copernicus\ -Force -ErrorAction SilentlyContinue
}
Copy-Item README.md dist\README.md -Force

Get-ChildItem dist -File | Format-Table Name, @{n='MB';e={[math]::Round($_.Length/1MB,1)}}
$dem = (Get-ChildItem dist\data -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
Write-Host ("DEM {0:N0} MB。完成：dist\B5G_GroundStation.bat 啟動（資料目錄 dist\data）。" -f $dem) -ForegroundColor Green
