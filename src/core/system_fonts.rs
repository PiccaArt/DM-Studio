//! Pemindai Font Sistem Real-Time (bebas `egui`, 0 dependensi tambahan).
//!
//! Memindai folder font Windows (`C:\Windows\Fonts` dan `%LOCALAPPDATA%\Microsoft\Windows\Fonts`)
//! secara super cepat dengan membaca hanya header OpenType/TrueType (`name` & `OS/2`),
//! mendukung `.ttf`, `.otf`, serta `.ttc` (*TrueType Collection*), dan mengelompokkan
//! setiap keluarga font beserta seluruh gaya aslinya (*Regular*, *Italic*, *Bold*, *Black*,
//! *Light*, *Semibold*, *Narrow*, *Condensed*, dsb.) seperti di Photoshop.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// Satu variasi gaya font yang terpasang di sistem (misal `Arial` → `Black`, `Narrow Bold`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontFace {
    /// Nama keluarga tipografi (Name ID 16, fallback Name ID 1), misal `"Segoe UI"`, `"Arial"`.
    pub family: String,
    /// Nama gaya asli yang didukung font (Name ID 17, fallback Name ID 2), misal `"Regular"`, `"Black"`, `"Narrow Italic"`.
    pub style: String,
    /// Nama keluarga GDI Windows (Name ID 1) untuk `CreateFontW` saat mencetak.
    pub gdi_family: String,
    /// Path file `.ttf` / `.otf` / `.ttc` di disk.
    pub path: PathBuf,
    /// Indeks face di dalam `.ttc` (`0` untuk `.ttf` / `.otf` tunggal).
    pub face_index: u32,
    /// Ketebalan OpenType `usWeightClass` (`100`..=`900`; `400` = Regular, `700` = Bold, `900` = Black).
    pub weight: u16,
    /// Apakah variasi ini miring (*Italic* / *Oblique*).
    pub is_italic: bool,
}

impl SystemFontFace {
    /// Kunci cache unik untuk `egui` & ekspor PDF.
    #[must_use]
    pub fn cache_key(&self) -> String {
        format!("sysfont::{}::{}", self.family, self.style)
    }
}

/// Satu keluarga font beserta seluruh variasi gaya yang terpasang di komputer.
#[derive(Debug, Clone)]
pub struct SystemFontFamily {
    pub name: String,
    pub faces: Vec<SystemFontFace>,
}

impl SystemFontFamily {
    /// Memilih gaya bawaan terbaik untuk keluarga ini (prioritas `Regular`, lalu bobot 400 non-italic, lalu item pertama).
    #[must_use]
    pub fn default_style(&self) -> &str {
        if let Some(f) = self
            .faces
            .iter()
            .find(|f| f.style.eq_ignore_ascii_case("Regular"))
        {
            return &f.style;
        }
        if let Some(f) = self.faces.iter().find(|f| f.weight == 400 && !f.is_italic) {
            return &f.style;
        }
        self.faces
            .first()
            .map(|f| f.style.as_str())
            .unwrap_or("Regular")
    }
}

/// Katalog lengkap seluruh font yang terpasang di sistem.
#[derive(Debug, Clone, Default)]
pub struct SystemFontCatalog {
    pub families: Vec<SystemFontFamily>,
}

impl SystemFontCatalog {
    /// Mencari keluarga font berdasarkan nama (tidak peka huruf besar/kecil).
    #[must_use]
    pub fn find_family(&self, family_name: &str) -> Option<&SystemFontFamily> {
        self.families
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(family_name))
    }

    /// Mencari face font yang paling cocok untuk `(family_name, style_name)`.
    #[must_use]
    pub fn resolve_face(&self, family_name: &str, style_name: &str) -> Option<&SystemFontFace> {
        let fam = self
            .find_family(family_name)
            .or_else(|| self.find_family("Arial"))
            .or_else(|| self.find_family("Segoe UI"))
            .or_else(|| self.families.first())?;

        // 1. Cocok persis nama style (mis. "Black", "Narrow Bold", "Semibold Italic")
        if let Some(exact) = fam
            .faces
            .iter()
            .find(|f| f.style.eq_ignore_ascii_case(style_name))
        {
            return Some(exact);
        }

        // 2. Fallback cerdas jika style tidak ada di keluarga ini: pilih default_style keluarga
        let def_style = fam.default_style();
        fam.faces
            .iter()
            .find(|f| f.style.eq_ignore_ascii_case(def_style))
            .or_else(|| fam.faces.first())
    }

    /// Memindai seluruh folder font sistem secara real-time.
    #[must_use]
    pub fn scan_system() -> Self {
        let dirs = system_font_directories();
        Self::scan_directories(&dirs)
    }

    /// Memindai daftar direktori font tertentu (berguna juga untuk pengujian).
    #[must_use]
    pub fn scan_directories(dirs: &[PathBuf]) -> Self {
        // Key lowercased family name -> (Display Family Name, Vec<SystemFontFace>)
        let mut grouped: BTreeMap<String, (String, Vec<SystemFontFace>)> = BTreeMap::new();

        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if !matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc" | "otc"
                ) {
                    continue;
                }

                for face in inspect_font_file(&path) {
                    // Lewati font vertikal CJK internal Windows yang berawalan '@'
                    if face.family.starts_with('@') || face.family.is_empty() {
                        continue;
                    }
                    let key = face.family.to_ascii_lowercase();
                    let entry = grouped
                        .entry(key)
                        .or_insert_with(|| (face.family.clone(), Vec::new()));
                    let dup = entry
                        .1
                        .iter()
                        .any(|existing| existing.style.eq_ignore_ascii_case(&face.style));
                    if !dup {
                        entry.1.push(face);
                    }
                }
            }
        }

        let mut families: Vec<SystemFontFamily> = grouped
            .into_values()
            .map(|(name, mut faces)| {
                faces.sort_by(|a, b| {
                    let a_narrow = is_width_variant(&a.style);
                    let b_narrow = is_width_variant(&b.style);
                    a_narrow
                        .cmp(&b_narrow)
                        .then_with(|| a.weight.cmp(&b.weight))
                        .then_with(|| a.is_italic.cmp(&b.is_italic))
                        .then_with(|| {
                            a.style
                                .to_ascii_lowercase()
                                .cmp(&b.style.to_ascii_lowercase())
                        })
                });
                SystemFontFamily { name, faces }
            })
            .collect();

        families.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });

        Self { families }
    }
}

fn is_width_variant(style: &str) -> bool {
    let low = style.to_ascii_lowercase();
    low.contains("narrow")
        || low.contains("condensed")
        || low.contains("compressed")
        || low.contains("extended")
        || low.contains("expanded")
}

/// Mengembalikan folder font resmi sistem + folder font user Windows.
#[must_use]
pub fn system_font_directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let user_fonts = PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts");
            if user_fonts.is_dir() {
                dirs.push(user_fonts);
            }
        }
    }
    #[cfg(not(windows))]
    {
        for p in [
            "/usr/share/fonts",
            "/usr/local/share/fonts",
            "/Library/Fonts",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_dir() {
                dirs.push(pb);
            }
        }
    }
    dirs
}

/// Cache global katalog font sistem (dipindai otomatis sekali, bisa di-rescan kapan saja).
static GLOBAL_CATALOG: RwLock<Option<Arc<SystemFontCatalog>>> = RwLock::new(None);

/// Mengembalikan katalog font sistem saat ini (memindai otomatis saat panggilan pertama).
#[must_use]
pub fn system_font_catalog() -> Arc<SystemFontCatalog> {
    if let Ok(guard) = GLOBAL_CATALOG.read()
        && let Some(cat) = guard.as_ref()
    {
        return Arc::clone(cat);
    }
    let scanned = Arc::new(SystemFontCatalog::scan_system());
    if let Ok(mut guard) = GLOBAL_CATALOG.write() {
        *guard = Some(Arc::clone(&scanned));
    }
    scanned
}

/// Memindai ulang folder font sistem secara real-time (jika pengguna baru meng-install font baru).
pub fn rescan_system_fonts() -> Arc<SystemFontCatalog> {
    let scanned = Arc::new(SystemFontCatalog::scan_system());
    if let Ok(mut guard) = GLOBAL_CATALOG.write() {
        *guard = Some(Arc::clone(&scanned));
    }
    scanned
}

// =============================================================================
// PARSER RINGAN OPENTYPE / TRUETYPE (`name` + `OS/2` + `.ttc`) — 0 CRATE BARU
// =============================================================================

fn inspect_font_file(path: &Path) -> Vec<SystemFontFace> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let mut magic = [0_u8; 4];
    if file.read_exact(&mut magic).is_err() {
        return Vec::new();
    }

    if &magic == b"ttcf" {
        let mut ttc_hdr = [0_u8; 8];
        if file.read_exact(&mut ttc_hdr).is_err() {
            return Vec::new();
        }
        let num_fonts =
            u32::from_be_bytes([ttc_hdr[4], ttc_hdr[5], ttc_hdr[6], ttc_hdr[7]]).min(64);
        let mut offsets = Vec::with_capacity(num_fonts as usize);
        let mut buf = [0_u8; 4];
        for _ in 0..num_fonts {
            if file.read_exact(&mut buf).is_err() {
                break;
            }
            offsets.push(u32::from_be_bytes(buf));
        }

        let mut faces = Vec::new();
        for (idx, offset) in offsets.into_iter().enumerate() {
            if let Some(face) = inspect_sfnt_at(&mut file, u64::from(offset), path, idx as u32) {
                faces.push(face);
            }
        }
        faces
    } else if is_valid_sfnt_magic(&magic) {
        inspect_sfnt_at(&mut file, 0, path, 0).into_iter().collect()
    } else {
        Vec::new()
    }
}

const fn is_valid_sfnt_magic(magic: &[u8; 4]) -> bool {
    matches!(
        magic,
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1"
    )
}

fn inspect_sfnt_at(
    file: &mut File,
    dir_offset: u64,
    path: &Path,
    face_index: u32,
) -> Option<SystemFontFace> {
    file.seek(SeekFrom::Start(dir_offset)).ok()?;
    let mut header = [0_u8; 12];
    file.read_exact(&mut header).ok()?;
    let magic = [header[0], header[1], header[2], header[3]];
    if !is_valid_sfnt_magic(&magic) {
        return None;
    }

    let num_tables = u16::from_be_bytes([header[4], header[5]]).min(128) as usize;
    let mut dir_bytes = vec![0_u8; num_tables * 16];
    file.read_exact(&mut dir_bytes).ok()?;

    let mut name_table: Option<(u32, u32)> = None;
    let mut os2_table: Option<(u32, u32)> = None;

    for chunk in dir_bytes.as_chunks::<16>().0 {
        let tag = &chunk[0..4];
        let offset = u32::from_be_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        let length = u32::from_be_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
        if tag == b"name" {
            name_table = Some((offset, length));
        } else if tag == b"OS/2" {
            os2_table = Some((offset, length));
        }
    }

    let (name_off, name_len) = name_table?;
    // Lindungi dari file korup dengan batas aman 512 KB untuk tabel `name`
    if !(6..=512 * 1024).contains(&name_len) {
        return None;
    }
    let mut name_bytes = vec![0_u8; name_len as usize];
    file.seek(SeekFrom::Start(u64::from(name_off))).ok()?;
    file.read_exact(&mut name_bytes).ok()?;

    let names = parse_name_table(&name_bytes)?;

    let (mut weight, mut is_italic) = (400_u16, false);
    if let Some((os2_off, os2_len)) = os2_table
        && os2_len >= 64
        && file.seek(SeekFrom::Start(u64::from(os2_off))).is_ok()
    {
        let mut os2_buf = [0_u8; 64];
        if file.read_exact(&mut os2_buf).is_ok() {
            let w = u16::from_be_bytes([os2_buf[4], os2_buf[5]]);
            if (100..=1000).contains(&w) {
                weight = w;
            }
            let fs_sel = u16::from_be_bytes([os2_buf[62], os2_buf[63]]);
            is_italic = (fs_sel & 0x0001) != 0 || (fs_sel & 0x0200) != 0;
        }
    }

    let gdi_family = names
        .family_legacy
        .clone()
        .or_else(|| names.family_preferred.clone())?;
    let mut family = names.family_preferred.unwrap_or_else(|| gdi_family.clone());
    let mut style = names
        .subfamily_preferred
        .or(names.subfamily_legacy)
        .unwrap_or_else(|| "Regular".to_owned());

    // Normalisasi keluarga Windows yang memisahkan variasi seperti "Arial Narrow" / "Arial Black"
    // bila file lama tidak mengisi Name ID 16/17: biarkan tetap rapi & jujur sesuai metadata font!
    family = family.trim().to_owned();
    style = style.trim().to_owned();
    if style.is_empty() {
        style = "Regular".to_owned();
    }

    // Sinkronkan tanda italic & bobot bila `OS/2` tidak terisi lengkap
    let style_low = style.to_ascii_lowercase();
    if style_low.contains("italic") || style_low.contains("oblique") {
        is_italic = true;
    }
    if weight == 400 {
        if style_low.contains("black") || style_low.contains("heavy") {
            weight = 900;
        } else if style_low.contains("extrabold") || style_low.contains("ultrabold") {
            weight = 800;
        } else if style_low.contains("semibold") || style_low.contains("demibold") {
            weight = 600;
        } else if style_low.contains("bold") {
            weight = 700;
        } else if style_low.contains("medium") {
            weight = 500;
        } else if style_low.contains("light") {
            weight = 300;
        } else if style_low.contains("thin") || style_low.contains("hairline") {
            weight = 100;
        }
    }

    Some(SystemFontFace {
        family,
        style,
        gdi_family: gdi_family.trim().to_owned(),
        path: path.to_path_buf(),
        face_index,
        weight,
        is_italic,
    })
}

struct ParsedFontNames {
    family_legacy: Option<String>,
    subfamily_legacy: Option<String>,
    family_preferred: Option<String>,
    subfamily_preferred: Option<String>,
}

fn parse_name_table(data: &[u8]) -> Option<ParsedFontNames> {
    if data.len() < 6 {
        return None;
    }
    let count = u16::from_be_bytes([data[2], data[3]]) as usize;
    let string_offset = u16::from_be_bytes([data[4], data[5]]) as usize;
    if string_offset > data.len() {
        return None;
    }

    let mut best: [(u8, Option<String>); 4] = [
        (0, None), // 0 -> Name ID 1
        (0, None), // 1 -> Name ID 2
        (0, None), // 2 -> Name ID 16
        (0, None), // 3 -> Name ID 17
    ];

    for i in 0..count {
        let rec = 6 + i * 12;
        if rec + 12 > data.len() {
            break;
        }
        let platform_id = u16::from_be_bytes([data[rec], data[rec + 1]]);
        let encoding_id = u16::from_be_bytes([data[rec + 2], data[rec + 3]]);
        let language_id = u16::from_be_bytes([data[rec + 4], data[rec + 5]]);
        let name_id = u16::from_be_bytes([data[rec + 6], data[rec + 7]]);
        let length = u16::from_be_bytes([data[rec + 8], data[rec + 9]]) as usize;
        let offset = u16::from_be_bytes([data[rec + 10], data[rec + 11]]) as usize;

        let slot = match name_id {
            1 => 0,
            2 => 1,
            16 => 2,
            17 => 3,
            _ => continue,
        };

        let priority = match (platform_id, encoding_id, language_id) {
            (3, 1 | 10, 0x0409) => 5, // Windows Unicode English US (terbaik)
            (3, 1 | 10, _) => 4,      // Windows Unicode bahasa lain
            (0, _, _) => 3,           // Unicode platform
            (1, 0, 0) => 2,           // Mac Roman English
            (1, 0, _) => 1,
            _ => 0,
        };
        if priority <= best[slot].0 {
            continue;
        }

        let start = string_offset.checked_add(offset)?;
        let end = start.checked_add(length)?;
        if end > data.len() {
            continue;
        }
        let raw = &data[start..end];
        let decoded = if platform_id == 3 || platform_id == 0 {
            decode_utf16_be(raw)
        } else {
            raw.iter().map(|&b| char::from(b)).collect::<String>()
        };
        let trimmed = decoded.trim().to_owned();
        if !trimmed.is_empty() {
            best[slot] = (priority, Some(trimmed));
        }
    }

    Some(ParsedFontNames {
        family_legacy: best[0].1.take(),
        subfamily_legacy: best[1].1.take(),
        family_preferred: best[2].1.take(),
        subfamily_preferred: best[3].1.take(),
    })
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_be_bytes(c))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pemindai_font_sistem_menemukan_font_windows_dan_gaya_aslinya() {
        let catalog = SystemFontCatalog::scan_system();
        assert!(
            !catalog.families.is_empty(),
            "minimal harus menemukan font sistem Windows"
        );

        // Di Windows, Segoe UI atau Arial selalu tersedia beserta beberapa gaya aslinya
        let segoe_or_arial = catalog
            .find_family("Segoe UI")
            .or_else(|| catalog.find_family("Arial"));
        let fam = segoe_or_arial.expect("Segoe UI atau Arial harus terdeteksi di Windows");
        assert!(
            fam.faces.len() >= 2,
            "font {} harus mendeteksi lebih dari 1 variasi style, ditemukan: {:?}",
            fam.name,
            fam.faces.iter().map(|f| &f.style).collect::<Vec<_>>()
        );
    }
}
