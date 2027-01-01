//! Modul pemeriksa & pengunduh pembaruan otomatis DM Studio lewat GitHub Releases.
//! Seluruh proses jaringan & ekstraksi berjalan di thread terpisah tanpa bergantung pada `egui`.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};

use serde::Deserialize;

/// Versi aplikasi saat ini (diambil otomatis dari `Cargo.toml`).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Halaman Releases resmi di GitHub (untuk unduh manual / cadangan).
pub const RELEASES_PAGE_URL: &str = "https://github.com/PiccaArt/DM-Studio/releases";
/// Endpoint API GitHub untuk rilis terbaru.
pub const LATEST_API_URL: &str = "https://api.github.com/repos/PiccaArt/DM-Studio/releases/latest";

/// Mode pemasangan DM Studio saat ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// Terpasang lewat Inno Setup (`unins000.exe` ada di folder aplikasi).
    Installed,
    /// Versi Portable (folder langsung berisi `DM Studio.exe` tanpa uninstaller).
    Portable,
    /// Sedang dijalankan dari folder build development (`cargo run` / `target\debug`).
    DevBuild,
}

/// Jenis paket pembaruan yang dipilih dari aset GitHub Releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePackageKind {
    /// Installer Windows Inno Setup (`DM-Studio-vX.Y.Z-Setup-x64.exe`).
    InstallerExe,
    /// Arsip Portable ZIP (`DM-Studio-vX.Y.Z-Portable-x64.zip`).
    PortableZip,
}

/// Satu berkas aset pada sebuah GitHub Release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Informasi rilis terbaru dari GitHub Releases API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    /// Mengembalikan nomor versi bersih tanpa awalan `v` (mis. `"5.0.7"`).
    #[must_use]
    pub fn clean_version(&self) -> String {
        self.tag_name
            .trim()
            .trim_start_matches(['v', 'V', '.'])
            .to_owned()
    }

    /// Memilih aset unduhan paling cocok sesuai mode instalasi saat ini.
    #[must_use]
    pub fn select_best_asset(
        &self,
        mode: InstallMode,
    ) -> Option<(&ReleaseAsset, UpdatePackageKind)> {
        let find_installer = || {
            self.assets
                .iter()
                .find(|a| {
                    let lower = a.name.to_ascii_lowercase();
                    lower.contains("setup") && lower.ends_with(".exe")
                })
                .map(|a| (a, UpdatePackageKind::InstallerExe))
        };
        let find_portable = || {
            self.assets
                .iter()
                .find(|a| {
                    let lower = a.name.to_ascii_lowercase();
                    lower.contains("portable") && lower.ends_with(".zip")
                })
                .map(|a| (a, UpdatePackageKind::PortableZip))
        };

        match mode {
            InstallMode::Installed => find_installer().or_else(find_portable),
            InstallMode::Portable | InstallMode::DevBuild => {
                find_portable().or_else(find_installer)
            }
        }
    }
}

/// Hasil pengecekan pembaruan dari internet.
#[derive(Debug, Clone)]
pub enum CheckOutcome {
    /// Aplikasi sudah memakai versi terbaru.
    UpToDate {
        current_version: String,
        latest_version: String,
    },
    /// Tersedia rilis baru di GitHub Releases.
    UpdateAvailable {
        current_version: String,
        release: Box<ReleaseInfo>,
    },
}

/// Paket pembaruan yang sudah selesai diunduh & diverifikasi di folder sementara.
#[derive(Debug, Clone)]
pub struct DownloadedUpdate {
    pub package_kind: UpdatePackageKind,
    pub file_path: PathBuf,
    pub extracted_dir: Option<PathBuf>,
}

/// Peristiwa dari worker latar belakang menuju UI.
#[derive(Debug)]
pub enum UpdateEvent {
    CheckFinished {
        silent: bool,
        result: Result<CheckOutcome, String>,
    },
    DownloadFinished(Result<DownloadedUpdate, String>),
    DownloadCancelled,
}

/// Bagian identitas pre-release SemVer (mis. `rc-1` -> `[Text("rc"), Num(1)]`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum PrePart {
    Num(u32),
    Text(String),
}

impl Ord for PrePart {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Num(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PrePart {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Representasi versi SemVer lengkap dengan dukungan label pre-release (mis. `5.0.6-rc-1`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u32,
    minor: u32,
    patch: u32,
    prerelease: Vec<PrePart>,
}

impl Ord for ParsedVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let base =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if base != Ordering::Equal {
            return base;
        }
        // Sesuai SemVer 2.0: rilis stabil (tanpa pre-release) lebih baru dari pre-release pada nomor sama.
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.prerelease.cmp(&other.prerelease),
        }
    }
}

impl PartialOrd for ParsedVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_full_version(raw: &str) -> Option<ParsedVersion> {
    let cleaned = raw
        .trim()
        .trim_start_matches(['v', 'V', '.'])
        .split(['+', ' '])
        .next()?;
    let (core, pre_str) = match cleaned.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (cleaned, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let prerelease = pre_str
        .map(|s| {
            s.split(['.', '-'])
                .filter(|seg| !seg.is_empty())
                .map(|seg| {
                    seg.parse::<u32>()
                        .map_or_else(|_| PrePart::Text(seg.to_ascii_lowercase()), PrePart::Num)
                })
                .collect()
        })
        .unwrap_or_default();
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Mengurai nomor inti SemVer (mis. `"v5.0.6"`, `"5.0.10"`, `"v5.0.6-rc-1"`) menjadi `(major, minor, patch)`.
#[cfg(test)]
#[must_use]
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let v = parse_full_version(raw)?;
    Some((v.major, v.minor, v.patch))
}

/// Mengembalikan `true` jika `latest` secara SemVer (termasuk pre-release `-rc-1` vs `-rc-2`) lebih baru dari `current`.
#[must_use]
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_full_version(current), parse_full_version(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Mendeteksi apakah aplikasi berjalan sebagai instalasi Windows, Portable, atau DevBuild (`cargo run`).
#[must_use]
pub fn detect_install_mode() -> InstallMode {
    let Ok(exe_path) = std::env::current_exe() else {
        return InstallMode::Portable;
    };
    classify_install_mode(&exe_path)
}

/// Fungsi murni (dapat diuji unit test) untuk mengklasifikasikan mode instalasi dari path executable.
#[must_use]
pub fn classify_install_mode(exe_path: &Path) -> InstallMode {
    let lower = exe_path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("\\target\\debug\\")
        || lower.contains("\\target\\release\\")
        || lower.contains("/target/debug/")
        || lower.contains("/target/release/")
    {
        return InstallMode::DevBuild;
    }

    if let Some(dir) = exe_path.parent()
        && (dir.join("unins000.exe").exists() || dir.join("unins001.exe").exists())
    {
        return InstallMode::Installed;
    }

    InstallMode::Portable
}

/// Format ukuran byte manusiawi (mis. `"11.4 MB"`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Pengelola thread pengecekan & pengunduhan pembaruan non-blocking.
pub struct UpdateManager {
    check_rx: Option<Receiver<UpdateEvent>>,
    download_rx: Option<Receiver<UpdateEvent>>,
    downloaded_bytes: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
}

impl Default for UpdateManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            check_rx: None,
            download_rx: None,
            downloaded_bytes: Arc::new(AtomicU64::new(0)),
            total_bytes: Arc::new(AtomicU64::new(0)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Apakah sedang memeriksa pembaruan di latar belakang.
    #[must_use]
    pub fn is_checking(&self) -> bool {
        self.check_rx.is_some()
    }

    /// Apakah sedang mengunduh paket pembaruan di latar belakang.
    #[must_use]
    pub fn is_downloading(&self) -> bool {
        self.download_rx.is_some()
    }

    /// Progres unduhan saat ini `(sudah_diunduh_byte, total_byte)`.
    #[must_use]
    pub fn download_progress(&self) -> (u64, u64) {
        (
            self.downloaded_bytes.load(Ordering::Relaxed),
            self.total_bytes.load(Ordering::Relaxed),
        )
    }

    /// Memulai pengecekan rilis terbaru GitHub pada thread terpisah.
    pub fn start_check(&mut self, silent: bool) {
        if self.check_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.check_rx = Some(rx);
        std::thread::spawn(move || {
            let result = fetch_latest_release_sync();
            let _ = tx.send(UpdateEvent::CheckFinished { silent, result });
        });
    }

    /// Memulai pengunduhan paket pembaruan pada thread terpisah dengan pelaporan progres & batal.
    pub fn start_download(
        &mut self,
        release: ReleaseInfo,
        mode: InstallMode,
    ) -> Result<(), String> {
        if self.download_rx.is_some() {
            return Ok(());
        }
        let Some((asset, kind)) = release.select_best_asset(mode) else {
            return Err(
                "Berkas installer atau portable tidak ditemukan pada rilis GitHub ini.".to_owned(),
            );
        };
        let asset_name = sanitize_asset_filename(&asset.name);
        let download_url = asset.browser_download_url.clone();
        let expected_size = asset.size;
        let version = release.clean_version();

        self.downloaded_bytes.store(0, Ordering::Relaxed);
        self.total_bytes.store(expected_size, Ordering::Relaxed);
        self.cancel_flag.store(false, Ordering::Relaxed);

        let downloaded = Arc::clone(&self.downloaded_bytes);
        let total = Arc::clone(&self.total_bytes);
        let cancel = Arc::clone(&self.cancel_flag);
        let (tx, rx) = mpsc::channel();
        self.download_rx = Some(rx);

        std::thread::spawn(move || {
            let res = download_and_prepare_sync(
                &download_url,
                &asset_name,
                &version,
                kind,
                expected_size,
                &downloaded,
                &total,
                &cancel,
            );
            let event = match res {
                Ok(pkg) => UpdateEvent::DownloadFinished(Ok(pkg)),
                Err(DownloadErr::Cancelled) => UpdateEvent::DownloadCancelled,
                Err(DownloadErr::Failed(msg)) => UpdateEvent::DownloadFinished(Err(msg)),
            };
            let _ = tx.send(event);
        });

        Ok(())
    }

    /// Membatalkan proses unduhan yang sedang berlangsung.
    pub fn cancel_download(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    /// Mengambil peristiwa baru dari thread latar belakang tanpa memblokir frame UI.
    pub fn poll(&mut self) -> Option<UpdateEvent> {
        if let Some(rx) = &self.check_rx {
            match rx.try_recv() {
                Ok(ev) => {
                    self.check_rx = None;
                    return Some(ev);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.check_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.download_rx {
            match rx.try_recv() {
                Ok(ev) => {
                    self.download_rx = None;
                    return Some(ev);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.download_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        None
    }
}

enum DownloadErr {
    Cancelled,
    Failed(String),
}

fn sanitize_asset_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        "DM-Studio-Update.bin".to_owned()
    } else {
        cleaned
    }
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("DM-Studio-Update")
}

fn fetch_latest_release_sync() -> Result<CheckOutcome, String> {
    let bytes = http_get_bytes(LATEST_API_URL)?;
    let release: ReleaseInfo = serde_json::from_slice(&bytes)
        .map_err(|err| format!("Format respons GitHub Releases tidak valid: {err}"))?;
    let latest_clean = release.clean_version();
    if is_newer_version(CURRENT_VERSION, &latest_clean) {
        Ok(CheckOutcome::UpdateAvailable {
            current_version: CURRENT_VERSION.to_owned(),
            release: Box::new(release),
        })
    } else {
        Ok(CheckOutcome::UpToDate {
            current_version: CURRENT_VERSION.to_owned(),
            latest_version: latest_clean,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn download_and_prepare_sync(
    url: &str,
    asset_name: &str,
    version: &str,
    package_kind: UpdatePackageKind,
    expected_size: u64,
    downloaded_bytes: &AtomicU64,
    total_bytes: &AtomicU64,
    cancel_flag: &AtomicBool,
) -> Result<DownloadedUpdate, DownloadErr> {
    let dir = update_temp_dir();
    fs::create_dir_all(&dir)
        .map_err(|err| DownloadErr::Failed(format!("Gagal membuat folder sementara: {err}")))?;

    let target_file = dir.join(asset_name);
    let _ = fs::remove_file(&target_file);

    http_download_to_file(
        url,
        &target_file,
        expected_size,
        downloaded_bytes,
        total_bytes,
        cancel_flag,
    )?;

    let extracted_dir = if package_kind == UpdatePackageKind::PortableZip {
        let extract_root = dir.join(format!("extracted-v{version}"));
        let _ = fs::remove_dir_all(&extract_root);
        fs::create_dir_all(&extract_root).map_err(|err| {
            DownloadErr::Failed(format!("Gagal menyiapkan folder ekstrak: {err}"))
        })?;
        extract_portable_zip(&target_file, &extract_root).map_err(DownloadErr::Failed)?;
        Some(extract_root)
    } else {
        None
    };

    Ok(DownloadedUpdate {
        package_kind,
        file_path: target_file,
        extracted_dir,
    })
}

fn extract_portable_zip(zip_path: &Path, out_dir: &Path) -> Result<(), String> {
    let file =
        File::open(zip_path).map_err(|err| format!("Gagal membuka arsip pembaruan ZIP: {err}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|err| format!("Arsip pembaruan ZIP rusak atau tidak lengkap: {err}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|err| format!("Gagal membaca isi arsip ZIP: {err}"))?;
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let dest = out_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&dest)
                .map_err(|err| format!("Gagal membuat folder ekstrak: {err}"))?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("Gagal membuat folder induk ekstrak: {err}"))?;
            }
            let mut out_file = File::create(&dest)
                .map_err(|err| format!("Gagal menulis berkas hasil ekstrak: {err}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|err| format!("Gagal menyalin isi arsip ZIP: {err}"))?;
        }
    }
    Ok(())
}

/// Meluncurkan skrip pembaruan di latar belakang yang menunggu DM Studio menutup diri,
/// lalu memasang versi baru dan otomatis menjalankan ulang DM Studio.
pub fn launch_update_and_relaunch(downloaded: &DownloadedUpdate) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let current_exe = std::env::current_exe()
            .map_err(|err| format!("Gagal mengetahui lokasi aplikasi saat ini: {err}"))?;
        if classify_install_mode(&current_exe) == InstallMode::DevBuild {
            return Err(
                "Mode pengembangan (cargo run) terdeteksi. Pemasangan otomatis hanya dijalankan pada versi rilis DM Studio.exe."
                    .to_owned(),
            );
        }
        let app_dir = current_exe
            .parent()
            .ok_or_else(|| "Folder aplikasi tidak ditemukan.".to_owned())?;
        let pid = std::process::id();

        let escape_ps = |p: &Path| -> String { p.to_string_lossy().replace('\'', "''") };

        let script_path = update_temp_dir().join("apply_update.ps1");
        let app_exe_ps = escape_ps(&current_exe);
        let script_ps = escape_ps(&script_path);

        let script_body = match downloaded.package_kind {
            UpdatePackageKind::InstallerExe => {
                let installer_ps = escape_ps(&downloaded.file_path);
                format!(
                    r#"$ErrorActionPreference = 'SilentlyContinue'
Wait-Process -Id {pid} -Timeout 25
Start-Sleep -Milliseconds 350
$p = Start-Process -FilePath '{installer_ps}' -ArgumentList '/SILENT','/CLOSEAPPLICATIONS','/FORCECLOSEAPPLICATIONS','/NORESTART','/SP-' -Wait -PassThru
Start-Sleep -Milliseconds 400
if (Test-Path '{app_exe_ps}') {{
    Start-Process -FilePath '{app_exe_ps}'
}}
Remove-Item -LiteralPath '{installer_ps}' -Force
Remove-Item -LiteralPath '{script_ps}' -Force
"#
                )
            }
            UpdatePackageKind::PortableZip => {
                let Some(extracted) = &downloaded.extracted_dir else {
                    return Err("Folder ekstrak portable tidak tersedia.".to_owned());
                };
                let src_ps = escape_ps(extracted);
                let dst_ps = escape_ps(app_dir);
                let zip_ps = escape_ps(&downloaded.file_path);
                format!(
                    r#"$ErrorActionPreference = 'SilentlyContinue'
Wait-Process -Id {pid} -Timeout 25
Start-Sleep -Milliseconds 400
Get-ChildItem -LiteralPath '{src_ps}' -Force | ForEach-Object {{
    Copy-Item -LiteralPath $_.FullName -Destination '{dst_ps}' -Recurse -Force
}}
Start-Sleep -Milliseconds 300
if (Test-Path '{app_exe_ps}') {{
    Start-Process -FilePath '{app_exe_ps}'
}}
Remove-Item -LiteralPath '{src_ps}' -Recurse -Force
Remove-Item -LiteralPath '{zip_ps}' -Force
Remove-Item -LiteralPath '{script_ps}' -Force
"#
                )
            }
        };

        let mut f = File::create(&script_path)
            .map_err(|err| format!("Gagal menyiapkan skrip pembaruan: {err}"))?;
        // Tulis BOM UTF-8 agar Windows PowerShell 5.1 membaca path Unicode dengan akurat
        f.write_all(&[0xEF, 0xBB, 0xBF])
            .and_then(|()| f.write_all(script_body.as_bytes()))
            .map_err(|err| format!("Gagal menulis skrip pembaruan: {err}"))?;
        drop(f);

        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| format!("Gagal menjalankan proses pembaruan: {err}"))?;

        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = downloaded;
        Err("Pembaruan otomatis hanya didukung di Windows.".to_owned())
    }
}

/// Membuka tautan HTTPS (mis. halaman GitHub Releases) di peramban bawaan Windows.
pub fn open_url_in_browser(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

// =============================================================================
// Lapisan HTTP/HTTPS Ringan via Windows WinHTTP (0 crate tambahan)
// =============================================================================

#[cfg(windows)]
mod winhttp_client {
    use super::{CURRENT_VERSION, DownloadErr};
    use std::ffi::c_void;
    use std::fs::{self, File};
    use std::io::{BufWriter, Write};
    use std::path::Path;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use windows_sys::Win32::Networking::WinHttp::{
        URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS, WINHTTP_QUERY_CONTENT_LENGTH,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders,
        WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    /// Nilai konstan WinHTTP untuk skema HTTPS (`INTERNET_SCHEME_HTTPS = 2`).
    const WINHTTP_SCHEME_HTTPS: i32 = 2;

    struct Handle(*mut c_void);
    impl Handle {
        fn new(raw: *mut c_void, ctx: &str) -> Result<Self, String> {
            if raw.is_null() {
                Err(format!("{ctx} (WinHTTP gagal membuka koneksi)."))
            } else {
                Ok(Self(raw))
            }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Handle valid dibuat oleh WinHTTP dan hanya ditutup sekali di Drop.
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct ParsedUrl {
        host: Vec<u16>,
        path_and_query: Vec<u16>,
        port: u16,
        is_https: bool,
    }

    fn parse_url(url: &str) -> Result<ParsedUrl, String> {
        let wide = to_wide(url);
        let mut host_buf = vec![0u16; 256];
        let mut path_buf = vec![0u16; 2048];
        let mut extra_buf = vec![0u16; 1024];

        let mut comps = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            lpszScheme: ptr::null_mut(),
            dwSchemeLength: 0,
            nScheme: 0,
            lpszHostName: host_buf.as_mut_ptr(),
            dwHostNameLength: host_buf.len() as u32,
            nPort: 0,
            lpszUserName: ptr::null_mut(),
            dwUserNameLength: 0,
            lpszPassword: ptr::null_mut(),
            dwPasswordLength: 0,
            lpszUrlPath: path_buf.as_mut_ptr(),
            dwUrlPathLength: path_buf.len() as u32,
            lpszExtraInfo: extra_buf.as_mut_ptr(),
            dwExtraInfoLength: extra_buf.len() as u32,
        };

        // SAFETY: Buffer host/path/extra valid dengan ukuran sesuai yang diteruskan ke WinHttpCrackUrl.
        let ok = unsafe { WinHttpCrackUrl(wide.as_ptr(), 0, 0, &mut comps) };
        if ok == 0 {
            return Err("URL pembaruan tidak valid.".to_owned());
        }

        let host_len = comps.dwHostNameLength as usize;
        host_buf.truncate(host_len);
        host_buf.push(0);

        let path_len = comps.dwUrlPathLength as usize;
        let extra_len = comps.dwExtraInfoLength as usize;
        let mut full_path = Vec::with_capacity(path_len + extra_len + 1);
        full_path.extend_from_slice(&path_buf[..path_len]);
        full_path.extend_from_slice(&extra_buf[..extra_len]);
        if full_path.is_empty() {
            full_path.push('/' as u16);
        }
        full_path.push(0);

        Ok(ParsedUrl {
            host: host_buf,
            path_and_query: full_path,
            port: comps.nPort,
            is_https: comps.nScheme == WINHTTP_SCHEME_HTTPS,
        })
    }

    fn open_get_request(
        url: &str,
        accept_header: &str,
        receive_timeout_ms: i32,
    ) -> Result<(Handle, Handle, Handle, Option<u64>), String> {
        let parsed = parse_url(url)?;
        let ua = to_wide(&format!("DM-Studio/{CURRENT_VERSION}"));

        // SAFETY: String wide berakhir null, parameter sesuai spesifikasi WinHttpOpen.
        let mut session_raw = unsafe {
            WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        if session_raw.is_null() {
            // Fallback untuk Windows lama yang belum mendukung AUTOMATIC_PROXY
            // SAFETY: Sama seperti di atas dengan mode proxy default.
            session_raw = unsafe {
                WinHttpOpen(
                    ua.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    ptr::null(),
                    ptr::null(),
                    0,
                )
            };
        }
        let session = Handle::new(session_raw, "Tidak dapat memulai koneksi internet")?;

        // SAFETY: Handle sesi valid.
        unsafe {
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, receive_timeout_ms);
        }

        // SAFETY: Handle sesi & host null-terminated valid.
        let conn_raw = unsafe { WinHttpConnect(session.0, parsed.host.as_ptr(), parsed.port, 0) };
        let conn = Handle::new(conn_raw, "Gagal terhubung ke server GitHub")?;

        let verb = to_wide("GET");
        let flags = if parsed.is_https {
            WINHTTP_FLAG_SECURE
        } else {
            0
        };
        // SAFETY: Handle koneksi & string null-terminated valid.
        let req_raw = unsafe {
            WinHttpOpenRequest(
                conn.0,
                verb.as_ptr(),
                parsed.path_and_query.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
            )
        };
        let req = Handle::new(req_raw, "Gagal menyiapkan permintaan HTTP")?;

        // Izinkan redirect HTTPS otomatis (penting untuk GitHub Releases -> objects.githubusercontent.com)
        let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        // SAFETY: Ukuran parameter u32 sesuai dengan WINHTTP_OPTION_REDIRECT_POLICY.
        unsafe {
            WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&redirect_policy as *const u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
        }

        let headers = to_wide(accept_header);
        // SAFETY: Header wide null-terminated valid.
        unsafe {
            WinHttpAddRequestHeaders(req.0, headers.as_ptr(), u32::MAX, WINHTTP_ADDREQ_FLAG_ADD);
        }

        // SAFETY: Handle permintaan valid.
        let sent = unsafe { WinHttpSendRequest(req.0, ptr::null(), 0, ptr::null(), 0, 0, 0) };
        if sent == 0 {
            return Err(
                "Tidak dapat terhubung ke GitHub. Periksa koneksi internet Anda.".to_owned(),
            );
        }

        // SAFETY: Permintaan sudah dikirim.
        let recv = unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) };
        if recv == 0 {
            return Err("Server GitHub tidak merespons tepat waktu.".to_owned());
        }

        let mut status_code: u32 = 0;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        // SAFETY: Buffer u32 sesuai untuk WINHTTP_QUERY_FLAG_NUMBER.
        let got_status = unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                (&mut status_code as *mut u32).cast::<c_void>(),
                &mut status_size,
                ptr::null_mut(),
            )
        };
        if got_status == 0 || !(200..300).contains(&status_code) {
            return Err(match status_code {
                404 => "Belum ada rilis publik yang ditemukan di GitHub.".to_owned(),
                403 => "Batas permintaan API GitHub tercapai. Coba lagi beberapa menit lagi."
                    .to_owned(),
                code => format!("Server GitHub mengembalikan kode HTTP {code}."),
            });
        }

        let content_len = query_content_length(req.0);
        Ok((session, conn, req, content_len))
    }

    fn query_content_length(req: *mut c_void) -> Option<u64> {
        let mut buf = vec![0u16; 64];
        let mut buf_bytes = (buf.len() * 2) as u32;
        // SAFETY: Buffer wide cukup besar untuk header angka Content-Length.
        let ok = unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_CONTENT_LENGTH,
                ptr::null(),
                buf.as_mut_ptr().cast::<c_void>(),
                &mut buf_bytes,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        let len_u16 = (buf_bytes as usize) / 2;
        let s = String::from_utf16_lossy(&buf[..len_u16]);
        s.trim().parse::<u64>().ok()
    }

    pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
        let (_session, _conn, req, _) = open_get_request(
            url,
            "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
            20_000,
        )?;
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 16 * 1024];

        loop {
            let mut avail: u32 = 0;
            // SAFETY: Handle respons valid.
            if unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) } == 0 {
                return Err("Gagal membaca data respons dari GitHub.".to_owned());
            }
            if avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(chunk.len()) as u32;
            let mut read_now: u32 = 0;
            // SAFETY: `to_read <= chunk.len()`.
            if unsafe {
                WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast::<c_void>(),
                    to_read,
                    &mut read_now,
                )
            } == 0
            {
                return Err("Koneksi terputus saat membaca data rilis.".to_owned());
            }
            if read_now == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read_now as usize]);
            if body.len() > 4 * 1024 * 1024 {
                return Err("Respons API terlalu besar.".to_owned());
            }
        }
        Ok(body)
    }

    pub fn download_to_file(
        url: &str,
        target: &Path,
        expected_size: u64,
        downloaded_bytes: &AtomicU64,
        total_bytes: &AtomicU64,
        cancel_flag: &AtomicBool,
    ) -> Result<(), DownloadErr> {
        let (_session, _conn, req, header_len) =
            open_get_request(url, "Accept: application/octet-stream\r\n", 60_000)
                .map_err(DownloadErr::Failed)?;

        if let Some(len) = header_len.filter(|&n| n > 0) {
            total_bytes.store(len, Ordering::Relaxed);
        } else if expected_size > 0 {
            total_bytes.store(expected_size, Ordering::Relaxed);
        }

        let file = File::create(target)
            .map_err(|err| DownloadErr::Failed(format!("Gagal membuat berkas unduhan: {err}")))?;
        let mut writer = BufWriter::new(file);
        let mut buf = vec![0u8; 32 * 1024];
        let mut received: u64 = 0;

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                drop(writer);
                let _ = fs::remove_file(target);
                return Err(DownloadErr::Cancelled);
            }

            let mut read_now: u32 = 0;
            // SAFETY: Buffer `buf` valid dengan ukuran `buf.len()`.
            let ok = unsafe {
                WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr().cast::<c_void>(),
                    buf.len() as u32,
                    &mut read_now,
                )
            };
            if ok == 0 {
                drop(writer);
                let _ = fs::remove_file(target);
                return Err(DownloadErr::Failed(
                    "Koneksi terputus saat mengunduh paket pembaruan.".to_owned(),
                ));
            }
            if read_now == 0 {
                break;
            }
            writer.write_all(&buf[..read_now as usize]).map_err(|err| {
                DownloadErr::Failed(format!("Gagal menulis berkas unduhan: {err}"))
            })?;
            received += u64::from(read_now);
            downloaded_bytes.store(received, Ordering::Relaxed);
        }

        writer.flush().map_err(|err| {
            DownloadErr::Failed(format!("Gagal menyelesaikan penyimpanan unduhan: {err}"))
        })?;

        if received == 0 {
            let _ = fs::remove_file(target);
            return Err(DownloadErr::Failed(
                "Berkas pembaruan yang diunduh kosong.".to_owned(),
            ));
        }

        Ok(())
    }
}

fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        winhttp_client::get_bytes(url)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Pemeriksaan pembaruan hanya didukung di Windows.".to_owned())
    }
}

fn http_download_to_file(
    url: &str,
    target: &Path,
    expected_size: u64,
    downloaded_bytes: &AtomicU64,
    total_bytes: &AtomicU64,
    cancel_flag: &AtomicBool,
) -> Result<(), DownloadErr> {
    #[cfg(windows)]
    {
        winhttp_client::download_to_file(
            url,
            target,
            expected_size,
            downloaded_bytes,
            total_bytes,
            cancel_flag,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (
            url,
            target,
            expected_size,
            downloaded_bytes,
            total_bytes,
            cancel_flag,
        );
        Err(DownloadErr::Failed(
            "Unduhan pembaruan hanya didukung di Windows.".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pembandingan_versi_semver_akurat_untuk_berbagai_format() {
        assert_eq!(parse_semver("v5.0.6"), Some((5, 0, 6)));
        assert_eq!(parse_semver("v.5.0.10"), Some((5, 0, 10)));
        assert_eq!(parse_semver("5.1.0-beta.1"), Some((5, 1, 0)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version("5.0.6", "v5.0.7"));
        assert!(is_newer_version("5.0.6", "v5.0.10"));
        assert!(is_newer_version("5.0.9", "v5.1.0"));
        assert!(is_newer_version("5.9.9", "v6.0.0"));

        // Dukungan pre-release (-rc-1 -> -rc-2 -> -rc-10 -> rilis stabil)
        assert!(is_newer_version("5.0.6-rc-1", "v5.0.6-rc-2"));
        assert!(is_newer_version("5.0.6-rc-2", "v5.0.6-rc-10"));
        assert!(is_newer_version("5.0.6-rc-1", "v5.0.6"));
        assert!(is_newer_version("5.0.6-rc-1", "v5.0.7-rc-1"));
        assert!(is_newer_version("5.0.6-rc-1", "v5.0.7"));
        assert!(!is_newer_version("5.0.6-rc-1", "v5.0.6-rc-1"));
        assert!(!is_newer_version("5.0.6-rc-2", "v5.0.6-rc-1"));
        assert!(!is_newer_version("5.0.6", "v5.0.6-rc-1"));

        assert!(!is_newer_version("5.0.6", "v5.0.6"));
        assert!(!is_newer_version("5.0.6", "v5.0.5"));
        assert!(!is_newer_version("5.1.0", "v5.0.9"));
    }

    #[test]
    fn pemilihan_aset_installer_dan_portable_sesuai_mode() {
        let json = r#"{
            "tag_name": "v5.0.7",
            "name": "DM Studio v5.0.7",
            "body": "Perbaikan fitur cetak & update otomatis.",
            "html_url": "https://github.com/PiccaArt/DM-Studio/releases/tag/v5.0.7",
            "published_at": "2027-01-01T00:00:00Z",
            "assets": [
                {
                    "name": "DM-Studio-v5.0.7-Portable-x64.zip",
                    "browser_download_url": "https://example.com/portable.zip",
                    "size": 10000000
                },
                {
                    "name": "DM-Studio-v5.0.7-Setup-x64.exe",
                    "browser_download_url": "https://example.com/setup.exe",
                    "size": 8500000
                }
            ]
        }"#;
        let release: ReleaseInfo = serde_json::from_str(json).expect("JSON rilis harus valid");
        assert_eq!(release.clean_version(), "5.0.7");

        let (asset_inst, kind_inst) = release
            .select_best_asset(InstallMode::Installed)
            .expect("aset installer harus ditemukan");
        assert_eq!(kind_inst, UpdatePackageKind::InstallerExe);
        assert!(asset_inst.name.ends_with("Setup-x64.exe"));

        let (asset_port, kind_port) = release
            .select_best_asset(InstallMode::Portable)
            .expect("aset portable harus ditemukan");
        assert_eq!(kind_port, UpdatePackageKind::PortableZip);
        assert!(asset_port.name.ends_with("Portable-x64.zip"));
    }

    #[test]
    fn klasifikasi_mode_instalasi_deteksi_dev_build() {
        assert_eq!(
            classify_install_mode(Path::new(
                r"D:\project DM STUDIO\target\debug\dm_studio.exe"
            )),
            InstallMode::DevBuild
        );
        assert_eq!(
            classify_install_mode(Path::new(r"D:\Portable\DM Studio\DM Studio.exe")),
            InstallMode::Portable
        );
    }
}
