//! Sistem multi-bahasa (i18n) berbasis file `.ini` eksternal (`lang/ID.ini`, `lang/EN.ini`,
//! `lang/KR.ini`, `lang/CHN.ini`) dengan cadangan tertanam di dalam executable.
//! Modul ini tidak boleh bergantung pada `egui`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

const EMBEDDED_ID_INI: &str = include_str!("../../lang/ID.ini");
const EMBEDDED_EN_INI: &str = include_str!("../../lang/EN.ini");
const EMBEDDED_KR_INI: &str = include_str!("../../lang/KR.ini");
const EMBEDDED_CHN_INI: &str = include_str!("../../lang/CHN.ini");

/// Daftar bahasa antarmuka yang didukung DM Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    Id,
    En,
    Kr,
    Chn,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Id, Self::En, Self::Kr, Self::Chn];

    /// Nama file `.ini` di dalam folder `lang/`.
    #[must_use]
    pub const fn ini_filename(self) -> &'static str {
        match self {
            Self::Id => "ID.ini",
            Self::En => "EN.ini",
            Self::Kr => "KR.ini",
            Self::Chn => "CHN.ini",
        }
    }

    /// Kode singkat bahasa (`ID`, `EN`, `KR`, `CHN`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Id => "ID",
            Self::En => "EN",
            Self::Kr => "KR",
            Self::Chn => "CHN",
        }
    }

    /// Label asli untuk pemilih bahasa di menu & Welcome Screen.
    #[must_use]
    pub const fn native_label(self) -> &'static str {
        match self {
            Self::Id => "Bahasa Indonesia (ID)",
            Self::En => "English (EN)",
            Self::Kr => "한국어 (KR)",
            Self::Chn => "简体中文 (CHN)",
        }
    }

    /// Isi `.ini` bawaan yang tertanam di dalam biner sebagai cadangan aman.
    #[must_use]
    const fn embedded_ini(self) -> &'static str {
        match self {
            Self::Id => EMBEDDED_ID_INI,
            Self::En => EMBEDDED_EN_INI,
            Self::Kr => EMBEDDED_KR_INI,
            Self::Chn => EMBEDDED_CHN_INI,
        }
    }
}

#[derive(Debug, Clone)]
struct I18nState {
    language: Language,
    fallback_id: HashMap<String, String>,
    active_map: HashMap<String, String>,
}

impl I18nState {
    fn new(language: Language) -> Self {
        let fallback_id = load_language_map(Language::Id);
        let active_map = if language == Language::Id {
            fallback_id.clone()
        } else {
            load_language_map(language)
        };
        Self {
            language,
            fallback_id,
            active_map,
        }
    }

    fn reload(&mut self, language: Language) {
        self.language = language;
        self.fallback_id = load_language_map(Language::Id);
        self.active_map = if language == Language::Id {
            self.fallback_id.clone()
        } else {
            load_language_map(language)
        };
    }

    fn get(&self, key: &str) -> String {
        if let Some(val) = self.active_map.get(key) {
            return val.clone();
        }
        if let Some(val) = self.fallback_id.get(key) {
            return val.clone();
        }
        key.to_owned()
    }
}

static GLOBAL_I18N: OnceLock<RwLock<I18nState>> = OnceLock::new();

fn global_state() -> &'static RwLock<I18nState> {
    GLOBAL_I18N.get_or_init(|| RwLock::new(I18nState::new(Language::Id)))
}

/// Mengubah bahasa aktif secara langsung (memuat ulang file `lang/<CODE>.ini` jika tersedia di disk).
pub fn set_language(language: Language) {
    if let Ok(mut guard) = global_state().write() {
        guard.reload(language);
    }
}

/// Mengembalikan bahasa yang sedang aktif.
#[must_use]
pub fn current_language() -> Language {
    global_state()
        .read()
        .map_or(Language::Id, |guard| guard.language)
}

/// Mengambil teks terjemahan untuk `key` pada bahasa aktif (otomatis fallback ke `ID.ini`).
#[must_use]
pub fn tr(key: &str) -> String {
    global_state()
        .read()
        .map_or_else(|_| key.to_owned(), |guard| guard.get(key))
}

/// Memuat peta terjemahan dari file eksternal `lang/<CODE>.ini` bila ada,
/// lalu melengkapinya dengan cadangan tertanam agar tidak pernah ada kunci yang hilang.
#[must_use]
pub fn load_language_map(language: Language) -> HashMap<String, String> {
    let mut map = parse_ini(language.embedded_ini());

    // Cari `lang/<CODE>.ini` di samping executable terlebih dulu, lalu di direktori kerja saat ini.
    for candidate in external_ini_candidates(language) {
        if let Ok(content) = std::fs::read_to_string(&candidate) {
            for (k, v) in parse_ini(&content) {
                map.insert(k, v);
            }
            break;
        }
    }

    map
}

fn external_ini_candidates(language: Language) -> Vec<PathBuf> {
    let filename = language.ini_filename();
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("lang").join(filename));
    }
    candidates.push(PathBuf::from("lang").join(filename));
    candidates
}

/// Mem-parse isi file `.ini` sederhana (`kunci = nilai`, mengabaikan komentar `;`/`#` dan header `[Section]`).
#[must_use]
pub fn parse_ini(source: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw_line in source.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty()
            || line.starts_with(';')
            || line.starts_with('#')
            || (line.starts_with('[') && line.ends_with(']'))
        {
            continue;
        }
        if let Some((raw_key, raw_val)) = line.split_once('=') {
            let key = raw_key.trim();
            if key.is_empty() {
                continue;
            }
            let val = raw_val.trim().replace("\\n", "\n");
            map.insert(key.to_owned(), val);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ini_mengabaikan_komentar_section_dan_mendukung_newline() {
        let sample = "\
; Komentar
[Menu]
menu.file = File
about.dev = PT. Diamond\\nSemarang
# Komentar lain
";
        let map = parse_ini(sample);
        assert_eq!(map.get("menu.file").map(String::as_str), Some("File"));
        assert_eq!(
            map.get("about.dev").map(String::as_str),
            Some("PT. Diamond\nSemarang")
        );
    }

    #[test]
    fn semua_file_bahasa_memiliki_seluruh_kunci_dari_id_ini() {
        let id_map = parse_ini(Language::Id.embedded_ini());
        assert!(!id_map.is_empty());
        for lang in [Language::En, Language::Kr, Language::Chn] {
            let map = parse_ini(lang.embedded_ini());
            for key in id_map.keys() {
                assert!(
                    map.contains_key(key),
                    "Kunci `{key}` belum ada di {}",
                    lang.ini_filename()
                );
            }
        }
    }

    #[test]
    fn ganti_bahasa_mengembalikan_terjemahan_tepat() {
        set_language(Language::En);
        assert_eq!(tr("menu.file"), "File");
        assert_eq!(tr("common.apply"), "Apply");

        set_language(Language::Kr);
        assert_eq!(tr("menu.file"), "파일");
        assert_eq!(tr("common.apply"), "적용");

        set_language(Language::Chn);
        assert_eq!(tr("menu.file"), "文件");
        assert_eq!(tr("common.apply"), "应用");

        // Kembalikan ke default ID agar test lain tetap konsisten
        set_language(Language::Id);
        assert_eq!(tr("common.apply"), "Terapkan");
    }
}
