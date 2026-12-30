//! Memuat font antarmuka profesional (`Segoe UI` + `Consolas` + `egui-phosphor` + fallback CJK)
//! serta pemuat font sistem *on-demand* (lazy) untuk Alat Teks agar ratusan font Windows
//! (`.ttf`, `.otf`, `.ttc`) dapat dipakai secara real-time tanpa memperlambat startup.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};

use crate::core::system_fonts::system_font_catalog;

/// Nama keluarga font untuk varian ikon padat (`egui-phosphor` Fill).
pub const PHOSPHOR_FILL_FAMILY: &str = "phosphor_fill";

/// Mengembalikan `FontId` untuk merender ikon `egui-phosphor` varian **Fill** (padat & tajam).
#[must_use]
pub fn phosphor_fill_font_id(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(PHOSPHOR_FILL_FAMILY.into()))
}

struct FontRegistry {
    defs: FontDefinitions,
    default_proportional: Vec<String>,
    loaded_keys: HashSet<String>,
}

static FONT_REGISTRY: Mutex<Option<FontRegistry>> = Mutex::new(None);

/// Mendaftarkan font UI (`Segoe UI` + `Consolas`), font ikon `egui-phosphor`,
/// serta font cadangan CJK ke `egui::Context`. Font Alat Teks dimuat otomatis *on-demand*
/// ketika dipilih atau dirender di kanvas.
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windows_fonts_dir = Path::new(r"C:\Windows\Fonts");

    // 1. Font antarmuka utama: Segoe UI
    if let Some(ui_bytes) = load_first_available_font(
        windows_fonts_dir,
        &["segoeui.ttf", "arial.ttf", "tahoma.ttf"],
    ) {
        fonts.font_data.insert(
            "ui_segoe".to_owned(),
            Arc::new(FontData::from_owned(ui_bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui_segoe".to_owned());
    }

    // 2. Font angka & koordinat sejajar: Consolas
    if let Some(mono_bytes) =
        load_first_available_font(windows_fonts_dir, &["consola.ttf", "lucon.ttf"])
    {
        fonts.font_data.insert(
            "ui_consolas".to_owned(),
            Arc::new(FontData::from_owned(mono_bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "ui_consolas".to_owned());
    }

    // 3. Tambahkan font ikon `egui-phosphor` (Regular untuk umum + Fill terpisah untuk tombol khusus)
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        PHOSPHOR_FILL_FAMILY,
        egui_phosphor::Variant::Fill.font_bytes(),
    );

    // 4. Font cadangan CJK bawaan Windows agar bahasa Korea (KR) & Mandarin (CHN) tampil tajam
    if let Some(kr_bytes) = load_first_available_font(windows_fonts_dir, &["malgun.ttf"]) {
        fonts.font_data.insert(
            "ui_cjk_kr".to_owned(),
            Arc::new(FontData::from_owned(kr_bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("ui_cjk_kr".to_owned());
    }
    if let Some(cn_bytes) =
        load_first_available_font(windows_fonts_dir, &["msyh.ttc", "simhei.ttf", "simsun.ttc"])
    {
        fonts.font_data.insert(
            "ui_cjk_cn".to_owned(),
            Arc::new(FontData::from_owned(cn_bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("ui_cjk_cn".to_owned());
    }

    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    ctx.set_fonts(fonts.clone());

    if let Ok(mut guard) = FONT_REGISTRY.lock() {
        *guard = Some(FontRegistry {
            defs: fonts,
            default_proportional,
            loaded_keys: HashSet::new(),
        });
    }

    // Pindai katalog font sistem secara cepat di awal agar dropdown langsung siap
    let _ = system_font_catalog();
}

/// Memastikan font sistem `(family, style)` sudah terdaftar di `egui::Context` (dimuat sekali saja
/// secara *on-demand*) lalu mengembalikan `egui::FontId` untuk dirender pada ukuran `size_screen_pt`.
#[must_use]
pub fn text_font_id(ctx: &egui::Context, family: &str, style: &str, size_screen_pt: f32) -> FontId {
    let size = size_screen_pt.max(4.0);
    let catalog = system_font_catalog();
    let Some(face) = catalog.resolve_face(family, style) else {
        return FontId::proportional(size);
    };

    let key = face.cache_key();

    if let Ok(mut guard) = FONT_REGISTRY.lock()
        && let Some(reg) = guard.as_mut()
    {
        if !reg.loaded_keys.contains(&key) {
            let mut chain = Vec::new();
            if let Ok(bytes) = std::fs::read(&face.path) {
                let mut fd = FontData::from_owned(bytes);
                fd.index = face.face_index;
                reg.defs.font_data.insert(key.clone(), Arc::new(fd));
                chain.push(key.clone());
            }
            for fallback in &reg.default_proportional {
                if !chain.contains(fallback) {
                    chain.push(fallback.clone());
                }
            }
            reg.defs
                .families
                .insert(FontFamily::Name(Arc::from(key.as_str())), chain);
            reg.loaded_keys.insert(key.clone());
            ctx.set_fonts(reg.defs.clone());
        }
        return FontId::new(size, FontFamily::Name(Arc::from(key.as_str())));
    }

    FontId::proportional(size)
}

/// Batas ukuran file font (12 MB) untuk pratinjau otomatis saat menggulir dropdown
/// agar daftar ratusan font Windows tetap ringan & lancar di 60 FPS.
const DROPDOWN_AUTO_LOAD_MAX_BYTES: u64 = 12 * 1024 * 1024;

/// Memuat sekumpulan font yang sedang tampak di dropdown secara *batch* (maksimal 1 kali
/// `ctx.set_fonts` per frame) agar pratinjau huruf nyata di daftar font terasa instan.
pub fn ensure_fonts_loaded_batch(ctx: &egui::Context, requests: &[(&str, &str)]) {
    if requests.is_empty() {
        return;
    }
    let catalog = system_font_catalog();
    let Ok(mut guard) = FONT_REGISTRY.lock() else {
        return;
    };
    let Some(reg) = guard.as_mut() else {
        return;
    };

    let mut changed = false;
    for &(family, style) in requests {
        let Some(face) = catalog.resolve_face(family, style) else {
            continue;
        };
        let key = face.cache_key();
        if reg.loaded_keys.contains(&key) {
            continue;
        }
        // Lewati file CJK raksasa saat scroll pasif; tetap dimuat saat diklik/dipilih
        if let Ok(meta) = std::fs::metadata(&face.path)
            && meta.len() > DROPDOWN_AUTO_LOAD_MAX_BYTES
        {
            continue;
        }
        let mut chain = Vec::new();
        if let Ok(bytes) = std::fs::read(&face.path) {
            let mut fd = FontData::from_owned(bytes);
            fd.index = face.face_index;
            reg.defs.font_data.insert(key.clone(), Arc::new(fd));
            chain.push(key.clone());
        }
        for fallback in &reg.default_proportional {
            if !chain.contains(fallback) {
                chain.push(fallback.clone());
            }
        }
        reg.defs
            .families
            .insert(FontFamily::Name(Arc::from(key.as_str())), chain);
        reg.loaded_keys.insert(key);
        changed = true;
    }

    if changed {
        ctx.set_fonts(reg.defs.clone());
    }
}

/// Mengembalikan `FontId` untuk baris dropdown font: memakai bentuk huruf asli bila sudah dimuat,
/// atau `FontId::proportional` bila belum/dilewati karena ukuran file terlalu besar.
#[must_use]
pub fn dropdown_preview_font_id(family: &str, style: &str, size_screen_pt: f32) -> FontId {
    let size = size_screen_pt.max(4.0);
    let catalog = system_font_catalog();
    let Some(face) = catalog.resolve_face(family, style) else {
        return FontId::proportional(size);
    };
    let key = face.cache_key();
    if let Ok(guard) = FONT_REGISTRY.lock()
        && let Some(reg) = guard.as_ref()
        && reg.loaded_keys.contains(&key)
    {
        return FontId::new(size, FontFamily::Name(Arc::from(key.as_str())));
    }
    FontId::proportional(size)
}

fn load_first_available_font(dir: &Path, candidates: &[&str]) -> Option<Vec<u8>> {
    for filename in candidates {
        let full_path = dir.join(filename);
        if let Ok(bytes) = std::fs::read(&full_path) {
            return Some(bytes);
        }
    }
    None
}
