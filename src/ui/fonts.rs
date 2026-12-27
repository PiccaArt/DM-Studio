//! Memuat font antarmuka profesional (Segoe UI ala Photoshop Windows + Consolas monospace),
//! font ikon `egui-phosphor`, serta font sistem Windows untuk Alat Teks.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};

use crate::core::text::TextFontFamily;

/// Mendaftarkan font UI (`Segoe UI` + `Consolas`), font ikon `egui-phosphor`,
/// dan font sistem Windows untuk Alat Teks ke `egui::Context`.
/// Aman jika ada file font yang tidak ditemukan (otomatis memakai fallback bawaan).
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windows_fonts_dir = Path::new(r"C:\Windows\Fonts");

    // 1. Font antarmuka utama: Segoe UI (font standar Photoshop Windows)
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

    // 3. Tambahkan font ikon `egui-phosphor` sebagai fallback setelah font teks utama
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // 3b. Font cadangan CJK bawaan Windows agar bahasa Korea (KR) & Mandarin (CHN) tampil tajam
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

    // 4. Daftarkan keluarga font untuk Alat Teks di kanvas
    for &family in TextFontFamily::all() {
        for bold in [false, true] {
            for italic in [false, true] {
                let key = family.font_family_key(bold, italic);
                let mut chain = Vec::new();

                if let Some(bytes) = load_first_available_font(
                    windows_fonts_dir,
                    family.windows_ttf_candidates(bold, italic),
                ) {
                    fonts
                        .font_data
                        .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                    chain.push(key.to_owned());
                }

                for fallback in &default_proportional {
                    if !chain.contains(fallback) {
                        chain.push(fallback.clone());
                    }
                }

                fonts.families.insert(FontFamily::Name(key.into()), chain);
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// Mengembalikan `egui::FontId` sesuai keluarga font, gaya tebal/miring, dan ukuran layar (pt).
#[must_use]
pub fn text_font_id(
    family: TextFontFamily,
    bold: bool,
    italic: bool,
    size_screen_pt: f32,
) -> FontId {
    let key = family.font_family_key(bold, italic);
    FontId::new(size_screen_pt.max(4.0), FontFamily::Name(key.into()))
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
