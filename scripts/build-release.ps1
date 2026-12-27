<#
.SYNOPSIS
    Skrip 1-klik untuk mem-build DM Studio Release (tanpa CMD), paket Portable ZIP,
    dan Installer Windows (jika Inno Setup 6 terpasang).
#>
param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

# Gunakan toolchain Rust di Drive D jika ada (untuk PC pemilik proyek)
if (Test-Path "D:\Rust\.cargo") { $env:CARGO_HOME = "D:\Rust\.cargo" }
if (Test-Path "D:\Rust\.rustup") { $env:RUSTUP_HOME = "D:\Rust\.rustup" }

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    # Baca versi dari Cargo.toml
    $cargoToml = Get-Content "Cargo.toml" -Raw
    if ($cargoToml -match 'version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "5.0.1"
    }

    Write-Host "=== DM Studio v$Version Release Build ===" -ForegroundColor Cyan

    if (-not $SkipTests) {
        Write-Host "[1/4] Menjalankan cargo test..." -ForegroundColor Yellow
        cargo test
        if ($LASTEXITCODE -ne 0) { throw "cargo test gagal!" }
    } else {
        Write-Host "[1/4] Melewati cargo test (-SkipTests)." -ForegroundColor DarkGray
    }

    Write-Host "[2/4] Mem-build release binary (tanpa jendela CMD)..." -ForegroundColor Yellow
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release gagal!" }

    $SrcExe = Join-Path $RepoRoot "target\release\dm_studio.exe"
    if (-not (Test-Path $SrcExe)) {
        throw "File biner rilis tidak ditemukan: $SrcExe"
    }

    # Siapkan folder dist/staging & dist/DM-Studio-v<Version>-Portable
    $DistDir = Join-Path $RepoRoot "dist"
    $StagingDir = Join-Path $DistDir "staging"
    $PortableDir = Join-Path $DistDir "DM-Studio-v$Version-Portable"
    $PortableZip = Join-Path $DistDir "DM-Studio-v$Version-Portable-x64.zip"

    if (Test-Path $StagingDir) { Remove-Item -Recurse -Force $StagingDir }
    if (Test-Path $PortableDir) { Remove-Item -Recurse -Force $PortableDir }
    if (Test-Path $PortableZip) { Remove-Item -Force $PortableZip }

    New-Item -ItemType Directory -Force -Path $StagingDir | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $PortableDir "lang") | Out-Null

    Copy-Item $SrcExe (Join-Path $StagingDir "DM Studio.exe")
    Copy-Item $SrcExe (Join-Path $PortableDir "DM Studio.exe")
    Copy-Item (Join-Path $RepoRoot "lang\*.ini") (Join-Path $PortableDir "lang\")
    if (Test-Path (Join-Path $RepoRoot "THIRD_PARTY_LICENSES.txt")) {
        Copy-Item (Join-Path $RepoRoot "THIRD_PARTY_LICENSES.txt") $PortableDir
    }

    Write-Host "[3/4] Mengemas Portable ZIP..." -ForegroundColor Yellow
    Compress-Archive -Path "$PortableDir\*" -DestinationPath $PortableZip -CompressionLevel Optimal
    Write-Host "  -> $PortableZip" -ForegroundColor Green

    Write-Host "[4/4] Mengecek Inno Setup 6 untuk Installer Setup.exe..." -ForegroundColor Yellow
    $isccCmd = Get-Command iscc -ErrorAction SilentlyContinue
    $isccPath = if ($isccCmd) {
        $isccCmd.Source
    } elseif (Test-Path "C:\Program Files (x86)\Inno Setup 6\ISCC.exe") {
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    } elseif (Test-Path "C:\Program Files\Inno Setup 6\ISCC.exe") {
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    } else {
        $null
    }

    if ($isccPath) {
        & $isccPath "/DMyAppVersion=$Version" (Join-Path $RepoRoot "installer\dm_studio.iss")
        if ($LASTEXITCODE -ne 0) { throw "Inno Setup gagal membuat installer!" }
        Write-Host "  -> dist\DM-Studio-v$Version-Setup-x64.exe" -ForegroundColor Green
    } else {
        Write-Host "  Inno Setup 6 belum terpasang lokal (Setup.exe otomatis dibuat oleh GitHub Actions)." -ForegroundColor DarkYellow
        Write-Host "  Untuk build Setup.exe lokal: winget install JRSoftware.InnoSetup" -ForegroundColor DarkGray
    }

    Write-Host ""
    Write-Host "SELESAI! Hasil siap pakai ada di folder: $DistDir" -ForegroundColor Green
    Write-Host "  - Aplikasi siap klik ganda : dist\DM-Studio-v$Version-Portable\DM Studio.exe"
    Write-Host "  - Paket Portable ZIP       : dist\DM-Studio-v$Version-Portable-x64.zip"
}
finally {
    Pop-Location
}
