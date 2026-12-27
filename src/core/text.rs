//! Struktur data Layer Teks dan pilihan font (bebas dari `egui`).

use serde::{Deserialize, Serialize};

use crate::core::document::MIN_LAYER_MM;
use crate::core::units::pt_to_mm;

/// Batas minimum dan maksimum ukuran huruf dalam point (pt).
pub const MIN_FONT_SIZE_PT: f32 = 6.0;
pub const MAX_FONT_SIZE_PT: f32 = 300.0;

/// Pilihan keluarga font standar yang tersedia di Windows (dengan fallback aman).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TextFontFamily {
    #[default]
    Arial,
    TimesNewRoman,
    SegoeUi,
    Georgia,
    Consolas,
}

impl TextFontFamily {
    /// Seluruh pilihan font untuk ditampilkan di Bar Opsi Alat Teks.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Arial,
            Self::TimesNewRoman,
            Self::SegoeUi,
            Self::Georgia,
            Self::Consolas,
        ]
    }

    /// Nama font yang ramah pengguna.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Arial => "Arial (Sans)",
            Self::TimesNewRoman => "Times New Roman (Serif)",
            Self::SegoeUi => "Segoe UI (Modern)",
            Self::Georgia => "Georgia (Klasik)",
            Self::Consolas => "Consolas (Mono)",
        }
    }

    /// Nama kunci registrasi font unik berdasarkan kombinasi gaya (tebal/miring).
    #[must_use]
    pub const fn font_family_key(self, bold: bool, italic: bool) -> &'static str {
        match (self, bold, italic) {
            (Self::Arial, false, false) => "font_arial",
            (Self::Arial, true, false) => "font_arial_b",
            (Self::Arial, false, true) => "font_arial_i",
            (Self::Arial, true, true) => "font_arial_bi",
            (Self::TimesNewRoman, false, false) => "font_times",
            (Self::TimesNewRoman, true, false) => "font_times_b",
            (Self::TimesNewRoman, false, true) => "font_times_i",
            (Self::TimesNewRoman, true, true) => "font_times_bi",
            (Self::SegoeUi, false, false) => "font_segoe",
            (Self::SegoeUi, true, false) => "font_segoe_b",
            (Self::SegoeUi, false, true) => "font_segoe_i",
            (Self::SegoeUi, true, true) => "font_segoe_bi",
            (Self::Georgia, false, false) => "font_georgia",
            (Self::Georgia, true, false) => "font_georgia_b",
            (Self::Georgia, false, true) => "font_georgia_i",
            (Self::Georgia, true, true) => "font_georgia_bi",
            (Self::Consolas, false, false) => "font_consolas",
            (Self::Consolas, true, false) => "font_consolas_b",
            (Self::Consolas, false, true) => "font_consolas_i",
            (Self::Consolas, true, true) => "font_consolas_bi",
        }
    }

    /// Nama font standar untuk Windows GDI (`CreateFontW`).
    #[must_use]
    pub const fn windows_gdi_face_name(self) -> &'static str {
        match self {
            Self::Arial => "Arial",
            Self::TimesNewRoman => "Times New Roman",
            Self::SegoeUi => "Segoe UI",
            Self::Georgia => "Georgia",
            Self::Consolas => "Consolas",
        }
    }

    /// Daftar kandidat nama file TTF di folder `C:\Windows\Fonts`.
    #[must_use]
    pub const fn windows_ttf_candidates(self, bold: bool, italic: bool) -> &'static [&'static str] {
        match (self, bold, italic) {
            (Self::Arial, false, false) => &["arial.ttf"],
            (Self::Arial, true, false) => &["arialbd.ttf", "arial.ttf"],
            (Self::Arial, false, true) => &["ariali.ttf", "arial.ttf"],
            (Self::Arial, true, true) => &["arialbi.ttf", "arialbd.ttf", "arial.ttf"],
            (Self::TimesNewRoman, false, false) => &["times.ttf"],
            (Self::TimesNewRoman, true, false) => &["timesbd.ttf", "times.ttf"],
            (Self::TimesNewRoman, false, true) => &["timesi.ttf", "times.ttf"],
            (Self::TimesNewRoman, true, true) => &["timesbi.ttf", "timesbd.ttf", "times.ttf"],
            (Self::SegoeUi, false, false) => &["segoeui.ttf"],
            (Self::SegoeUi, true, false) => &["segoeuib.ttf", "segoeui.ttf"],
            (Self::SegoeUi, false, true) => &["segoeuii.ttf", "segoeui.ttf"],
            (Self::SegoeUi, true, true) => &["segoeuiz.ttf", "segoeuib.ttf", "segoeui.ttf"],
            (Self::Georgia, false, false) => &["georgia.ttf"],
            (Self::Georgia, true, false) => &["georgiab.ttf", "georgia.ttf"],
            (Self::Georgia, false, true) => &["georgiai.ttf", "georgia.ttf"],
            (Self::Georgia, true, true) => &["georgiaz.ttf", "georgiab.ttf", "georgia.ttf"],
            (Self::Consolas, false, false) => &["consola.ttf"],
            (Self::Consolas, true, false) => &["consolab.ttf", "consola.ttf"],
            (Self::Consolas, false, true) => &["consolai.ttf", "consola.ttf"],
            (Self::Consolas, true, true) => &["consolaz.ttf", "consolab.ttf", "consola.ttf"],
        }
    }
}

/// Perataan paragraf teks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Rata Kiri",
            Self::Center => "Rata Tengah",
            Self::Right => "Rata Kanan",
        }
    }
}

/// Data lengkap untuk sebuah Layer Teks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayerData {
    pub content: String,
    pub font_family: TextFontFamily,
    pub font_size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub alignment: TextAlign,
    /// Warna RGBA8 (bawaan hitam pekat).
    pub color: [u8; 4],
}

impl Default for TextLayerData {
    fn default() -> Self {
        Self {
            content: "Teks Baru".to_owned(),
            font_family: TextFontFamily::Arial,
            font_size_pt: 24.0,
            bold: false,
            italic: false,
            alignment: TextAlign::Center,
            color: [20, 20, 20, 255],
        }
    }
}

impl TextLayerData {
    /// Menjepit ukuran font agar selalu valid.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        if !self.font_size_pt.is_finite() {
            self.font_size_pt = 24.0;
        }
        self.font_size_pt = self.font_size_pt.clamp(MIN_FONT_SIZE_PT, MAX_FONT_SIZE_PT);
        self
    }

    /// Ringkasan nama layer dari baris pertama isi teks.
    #[must_use]
    pub fn suggested_layer_name(&self) -> String {
        let first_line = self
            .content
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("Teks");
        let mut short: String = first_line.chars().take(24).collect();
        if first_line.chars().count() > 24 {
            short.push('…');
        }
        short
    }
}

/// Memperkirakan ukuran kotak `(lebar_mm, tinggi_mm)` yang nyaman untuk isi teks.
#[must_use]
pub fn estimate_text_box_mm(text: &TextLayerData) -> (f64, f64) {
    let size_pt = f64::from(text.font_size_pt.clamp(MIN_FONT_SIZE_PT, MAX_FONT_SIZE_PT));
    let line_h_mm = pt_to_mm(size_pt) * 1.32;
    let char_w_mm = pt_to_mm(size_pt) * if text.bold { 0.62 } else { 0.56 };

    let lines: Vec<&str> = if text.content.is_empty() {
        vec!["Teks"]
    } else {
        text.content.lines().collect()
    };
    let line_count = lines.len().max(1);
    let max_chars = lines
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(4)
        .max(2);

    let width_mm = (max_chars as f64 * char_w_mm + pt_to_mm(size_pt) * 0.8).max(MIN_LAYER_MM * 4.0);
    let height_mm =
        (line_count as f64 * line_h_mm + pt_to_mm(size_pt) * 0.35).max(MIN_LAYER_MM * 2.0);
    (width_mm, height_mm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimasi_kotak_teks_membesar_untuk_multi_baris() {
        let satu_baris = TextLayerData {
            content: "Nama Lengkap".to_owned(),
            font_size_pt: 24.0,
            ..Default::default()
        };
        let dua_baris = TextLayerData {
            content: "Nama Lengkap\nNIM 123456".to_owned(),
            font_size_pt: 24.0,
            ..Default::default()
        };
        let (w1, h1) = estimate_text_box_mm(&satu_baris);
        let (w2, h2) = estimate_text_box_mm(&dua_baris);
        assert!(w1 > 10.0);
        assert!(h2 > h1);
        assert!((w1 - w2).abs() < 1e-6);
    }

    #[test]
    fn nama_layer_diambil_dari_baris_pertama_dan_dipotong_rapi() {
        let t = TextLayerData {
            content: "\n  Halo Dunia Cetak Foto Yang Sangat Panjang Sekali  \nBaris 2".to_owned(),
            ..Default::default()
        };
        let nama = t.suggested_layer_name();
        assert!(nama.starts_with("Halo Dunia"));
        assert!(nama.ends_with('…'));
    }
}
