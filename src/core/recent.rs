//! Pengelolaan daftar dokumen terbaru (*Recent documents*) dan preferensi Welcome Screen
//! (disimpan otomatis sebagai JSON di `%APPDATA%\DM Studio\recent_documents.json`).
//! Modul ini tidak boleh bergantung pada `egui`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::i18n::Language;
use crate::core::units::DisplayUnit;

/// Mode tema antarmuka DM Studio (Gelap Obsidian atau Terang Studio).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    /// Membalik tema Gelap ↔ Terang.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Jumlah maksimal dokumen terbaru yang disimpan di daftar Welcome Screen.
pub const MAX_RECENT_DOCUMENTS: usize = 15;

const fn default_true() -> bool {
    true
}

/// Satu entri proyek `.dmps` di daftar Dokumen Terbaru.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProjectEntry {
    pub path: PathBuf,
    pub file_name: String,
    pub location: String,
    pub size_bytes: u64,
    pub last_edited_label: String,
}

impl RecentProjectEntry {
    /// Membangun entri dari path file proyek dengan membaca metadata ukuran & tanggal ubah.
    #[must_use]
    pub fn from_path(path: &Path) -> Self {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Proyek.dmps")
            .to_owned();
        let location = path
            .parent()
            .map(|p| p.display().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "-".to_owned());

        let (size_bytes, last_edited_label) = match std::fs::metadata(path) {
            Ok(meta) => {
                let sz = meta.len();
                let ts = meta
                    .modified()
                    .ok()
                    .map(format_system_time_local)
                    .unwrap_or_else(|| "-".to_owned());
                (sz, ts)
            }
            Err(_) => (0, "-".to_owned()),
        };

        Self {
            path: path.to_path_buf(),
            file_name,
            location,
            size_bytes,
            last_edited_label,
        }
    }

    /// Memperbarui ukuran file dan tanggal terakhir diubah dari disk.
    pub fn refresh_from_disk(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.path) {
            self.size_bytes = meta.len();
            if let Ok(modified) = meta.modified() {
                self.last_edited_label = format_system_time_local(modified);
            }
        }
    }
}

/// Sisi tempel (*Dock*) panel modular untuk penyimpanan JSON workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedDockSide {
    Left,
    Right,
}

/// Posisi tersimpan satu kotak panel modular (menempel di Dock atau melayang bebas dalam piksel bulat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPanelPlacement {
    Docked { side: SavedDockSide, order: usize },
    Floating { x: i32, y: i32, w: i32, h: i32 },
}

/// Keadaan tersimpan satu panel modular berdasarkan kunci nama stabilnya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPanelState {
    pub id: String,
    pub visible: bool,
    pub collapsed: bool,
    pub placement: SavedPanelPlacement,
    pub last_dock_side: SavedDockSide,
}

/// Tata letak workspace buatan pengguna yang otomatis disimpan & dipulihkan saat aplikasi dibuka lagi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkspaceLayout {
    pub toolbar_two_columns: bool,
    /// Lebar tersimpan sidebar Dock Kiri dalam piksel (opsional, kompatibel mundur).
    #[serde(default)]
    pub left_dock_width: Option<i32>,
    /// Lebar tersimpan sidebar Dock Kanan dalam piksel (opsional, kompatibel mundur).
    #[serde(default)]
    pub right_dock_width: Option<i32>,
    pub panels: Vec<SavedPanelState>,
}

/// Penyimpanan riwayat proyek terbaru, bahasa antarmuka, tata letak workspace, serta preferensi Welcome Screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentStore {
    /// Jika `true`, Welcome Screen otomatis ditampilkan saat aplikasi dibuka.
    /// Jika `false` (di-uncek pengguna), aplikasi langsung terbuka tanpa Welcome Screen.
    #[serde(default = "default_true")]
    pub show_welcome_on_startup: bool,
    /// Jika `true`, aplikasi memeriksa pembaruan GitHub Releases secara diam-diam saat dibuka.
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Bahasa antarmuka aktif (`ID`, `EN`, `KR`, `CHN`).
    #[serde(default)]
    pub language: Language,
    /// Tema antarmuka aktif (`Dark` atau `Light`).
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Satuan pengukuran global aktif (`mm`, `cm`, `m`).
    #[serde(default)]
    pub display_unit: DisplayUnit,
    /// Tata letak panel modular terakhir yang ditata pengguna (opsional, kompatibel mundur).
    #[serde(default)]
    pub workspace_layout: Option<SavedWorkspaceLayout>,
    #[serde(default)]
    pub entries: Vec<RecentProjectEntry>,
}

impl Default for RecentStore {
    fn default() -> Self {
        Self {
            show_welcome_on_startup: true,
            auto_check_updates: true,
            language: Language::Id,
            theme_mode: ThemeMode::Dark,
            display_unit: DisplayUnit::Mm,
            workspace_layout: None,
            entries: Vec::new(),
        }
    }
}

impl RecentStore {
    /// Path file konfigurasi standar (`%APPDATA%\DM Studio\recent_documents.json`).
    #[must_use]
    pub fn default_store_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.trim().is_empty()
        {
            return PathBuf::from(appdata)
                .join("DM Studio")
                .join("recent_documents.json");
        }
        PathBuf::from("dm_studio_recent.json")
    }

    /// Memuat riwayat & preferensi dari lokasi default (aman jika file belum ada / rusak).
    #[must_use]
    pub fn load_default() -> Self {
        let path = Self::default_store_path();
        let mut store = Self::load_from_file(&path).unwrap_or_default();
        store.refresh_metadata();
        store
    }

    /// Menyimpan riwayat & preferensi ke lokasi default.
    pub fn save_default(&self) {
        let path = Self::default_store_path();
        let _ = self.save_to_file(&path);
    }

    /// Memuat dari file JSON tertentu.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|err| format!("Gagal membaca daftar dokumen terbaru: {err}"))?;
        serde_json::from_slice(&bytes)
            .map_err(|err| format!("Format daftar dokumen terbaru tidak valid: {err}"))
    }

    /// Menyimpan ke file JSON tertentu (otomatis membuat folder induk bila belum ada).
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::to_vec_pretty(self)
            .map_err(|err| format!("Gagal menyusun data dokumen terbaru: {err}"))?;
        std::fs::write(path, json)
            .map_err(|err| format!("Gagal menyimpan daftar dokumen terbaru: {err}"))
    }

    /// Mencatat file proyek yang baru dibuka/disimpan ke urutan paling atas (tanpa duplikat).
    pub fn record_path(&mut self, path: &Path) {
        let entry = RecentProjectEntry::from_path(path);
        self.entries.retain(|e| !paths_equal(&e.path, path));
        self.entries.insert(0, entry);
        self.entries.truncate(MAX_RECENT_DOCUMENTS);
    }

    /// Menghapus satu path tertentu dari daftar (misalnya jika file sudah dipindah/dihapus).
    pub fn remove_path(&mut self, path: &Path) {
        self.entries.retain(|e| !paths_equal(&e.path, path));
    }

    /// Mengosongkan seluruh daftar dokumen terbaru.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Memperbarui ukuran dan tanggal ubah seluruh entri dari disk.
    pub fn refresh_metadata(&mut self) {
        for entry in &mut self.entries {
            entry.refresh_from_disk();
        }
    }
}

/// Membandingkan dua path secara tidak peka huruf besar/kecil di Windows.
#[must_use]
fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

/// Memformat ukuran byte menjadi teks ramah baca (`B`, `KB`, `MB`, `GB`).
#[must_use]
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    if bytes == 0 {
        return "-".to_owned();
    }
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.0} KB", (b / KB).max(1.0))
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Memformat `SystemTime` menjadi `YYYY-MM-DD HH:MM` dalam waktu lokal Windows.
#[must_use]
pub fn format_system_time_local(time: SystemTime) -> String {
    let Ok(dur) = time.duration_since(UNIX_EPOCH) else {
        return "-".to_owned();
    };
    let utc_secs = dur.as_secs() as i64;
    let offset_secs = local_utc_offset_seconds();
    format_unix_timestamp(utc_secs + offset_secs)
}

/// Memformat detik sejak 1970-01-01 menjadi `YYYY-MM-DD HH:MM` (algoritma Gregorian Howard Hinnant).
#[must_use]
pub fn format_unix_timestamp(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

/// Membaca selisih zona waktu lokal Windows (dalam detik dari UTC) melalui Registry Windows.
#[cfg(windows)]
fn local_utc_offset_seconds() -> i64 {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey: Vec<u16> = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "ActiveTimeBias\0".encode_utf16().collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: pointer string UTF-16 null-terminated dan output `hkey` lokal valid.
    let opened =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if opened != 0 || hkey.is_null() {
        return 0;
    }

    let mut reg_type: u32 = 0;
    let mut bias_minutes: i32 = 0;
    let mut data_len: u32 = std::mem::size_of::<i32>() as u32;
    // SAFETY: `hkey` valid dari `RegOpenKeyExW`, buffer `bias_minutes` berukuran tepat 4 byte.
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            (&mut bias_minutes as *mut i32).cast::<u8>(),
            &mut data_len,
        )
    };
    // SAFETY: menutup handle registry yang telah dibuka.
    unsafe {
        RegCloseKey(hkey);
    }

    if queried == 0 && reg_type == REG_DWORD {
        // ActiveTimeBias adalah (UTC - Local) dalam menit, jadi (Local - UTC) = -bias_minutes * 60
        -i64::from(bias_minutes) * 60
    } else {
        0
    }
}

#[cfg(not(windows))]
fn local_utc_offset_seconds() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_ukuran_file_akurat() {
        assert_eq!(format_file_size(0), "-");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(910 * 1024), "910 KB");
        assert_eq!(format_file_size(2 * 1024 * 1024 + 512 * 1024), "2.5 MB");
    }

    #[test]
    fn format_tanggal_unix_tepat() {
        // 2023-02-05 13:17 UTC
        assert_eq!(format_unix_timestamp(1_675_603_020), "2023-02-05 13:17");
    }

    #[test]
    fn recent_store_menghindari_duplikat_dan_membatasi_jumlah() {
        let mut store = RecentStore::default();
        assert!(store.show_welcome_on_startup);

        for i in 0..20 {
            store.record_path(Path::new(&format!("D:\\Proyek\\doc_{i}.dmps")));
        }
        assert_eq!(store.entries.len(), MAX_RECENT_DOCUMENTS);
        assert_eq!(store.entries[0].file_name, "doc_19.dmps");

        // Catat ulang item lama -> naik ke urutan paling atas tanpa duplikat
        store.record_path(Path::new("D:\\Proyek\\doc_10.dmps"));
        assert_eq!(store.entries.len(), MAX_RECENT_DOCUMENTS);
        assert_eq!(store.entries[0].file_name, "doc_10.dmps");

        // Bersihkan daftar
        store.clear();
        assert!(store.entries.is_empty());
    }

    #[test]
    fn simpan_dan_muat_preferensi_welcome_screen_berhasil() {
        let tmp = std::env::temp_dir().join("dm_studio_test_recent_store.json");
        let saved_ws = SavedWorkspaceLayout {
            toolbar_two_columns: false,
            left_dock_width: Some(224),
            right_dock_width: Some(252),
            panels: vec![SavedPanelState {
                id: "transformations".to_owned(),
                visible: true,
                collapsed: false,
                placement: SavedPanelPlacement::Floating {
                    x: 120,
                    y: 90,
                    w: 280,
                    h: 320,
                },
                last_dock_side: SavedDockSide::Right,
            }],
        };
        let mut store = RecentStore {
            show_welcome_on_startup: false,
            auto_check_updates: false,
            language: Language::En,
            theme_mode: ThemeMode::Light,
            display_unit: DisplayUnit::Cm,
            workspace_layout: Some(saved_ws.clone()),
            entries: Vec::new(),
        };
        store.record_path(Path::new("D:\\Studio\\pas_foto.dmps"));

        store.save_to_file(&tmp).expect("simpan JSON harus sukses");
        let loaded = RecentStore::load_from_file(&tmp).expect("muat JSON harus sukses");
        let _ = std::fs::remove_file(&tmp);

        assert!(!loaded.show_welcome_on_startup);
        assert_eq!(loaded.language, Language::En);
        assert_eq!(loaded.theme_mode, ThemeMode::Light);
        assert_eq!(loaded.display_unit, DisplayUnit::Cm);
        assert_eq!(loaded.workspace_layout, Some(saved_ws));
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].file_name, "pas_foto.dmps");
    }
}
