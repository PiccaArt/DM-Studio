//! Struktur data Layer Teks dengan dukungan penuh font sistem real-time (bebas dari `egui`).

use serde::{Deserialize, Serialize};

use crate::core::document::MIN_LAYER_MM;
use crate::core::units::pt_to_mm;

/// Batas minimum dan maksimum ukuran huruf dalam point (pt).
pub const MIN_FONT_SIZE_PT: f32 = 6.0;
pub const MAX_FONT_SIZE_PT: f32 = 300.0;

/// Teks sampel bawaan saat menambahkan teks baru (gaya editor grafis profesional).
pub const DEFAULT_SAMPLE_TEXT: &str = "Lorem ipsum";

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

/// Format wire untuk deserialisasi agar proyek `.dmps` lama (yang memakai enum `TimesNewRoman` / `SegoeUi`
/// tanpa field `font_style`) tetap terbaca mulus 100% tanpa error.
#[derive(Debug, Deserialize)]
struct TextLayerDataWire {
    content: String,
    #[serde(default = "default_font_family")]
    font_family: String,
    #[serde(default)]
    font_style: Option<String>,
    font_size_pt: f32,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    alignment: TextAlign,
    #[serde(default = "default_text_color")]
    color: [u8; 4],
}

fn default_font_family() -> String {
    "Arial".to_owned()
}

const fn default_text_color() -> [u8; 4] {
    [20, 20, 20, 255]
}

fn map_legacy_family_name(raw: &str) -> String {
    match raw {
        "TimesNewRoman" => "Times New Roman".to_owned(),
        "SegoeUi" => "Segoe UI".to_owned(),
        other if other.trim().is_empty() => "Arial".to_owned(),
        other => other.trim().to_owned(),
    }
}

/// Data lengkap untuk sebuah Layer Teks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "TextLayerDataWire")]
pub struct TextLayerData {
    pub content: String,
    /// Nama keluarga font sistem (misal `"Arial"`, `"Segoe UI"`, `"Poppins"`).
    pub font_family: String,
    /// Nama variasi gaya asli yang didukung font (misal `"Regular"`, `"Black"`, `"Narrow Bold"`).
    pub font_style: String,
    pub font_size_pt: f32,
    /// Penanda ketebalan (disinkronkan otomatis dari `font_style` untuk estimasi & kompatibilitas).
    pub bold: bool,
    /// Penanda miring (disinkronkan otomatis dari `font_style` untuk estimasi & kompatibilitas).
    pub italic: bool,
    pub alignment: TextAlign,
    /// Warna RGBA8 (bawaan hitam pekat).
    pub color: [u8; 4],
}

impl From<TextLayerDataWire> for TextLayerData {
    fn from(w: TextLayerDataWire) -> Self {
        let font_family = map_legacy_family_name(&w.font_family);
        let font_style = match w.font_style {
            Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
            _ => match (w.bold, w.italic) {
                (true, true) => "Bold Italic".to_owned(),
                (true, false) => "Bold".to_owned(),
                (false, true) => "Italic".to_owned(),
                (false, false) => "Regular".to_owned(),
            },
        };
        Self {
            content: w.content,
            font_family,
            font_style,
            font_size_pt: w.font_size_pt,
            bold: w.bold,
            italic: w.italic,
            alignment: w.alignment,
            color: w.color,
        }
    }
}

impl Default for TextLayerData {
    fn default() -> Self {
        Self {
            content: DEFAULT_SAMPLE_TEXT.to_owned(),
            font_family: default_font_family(),
            font_style: "Regular".to_owned(),
            font_size_pt: 24.0,
            bold: false,
            italic: false,
            alignment: TextAlign::Center,
            color: default_text_color(),
        }
    }
}

impl TextLayerData {
    /// Mengatur keluarga font dan variasi gaya sekaligus menyinkronkan flag `bold` & `italic`.
    pub fn apply_font_face(&mut self, family: String, style: String, weight: u16, is_italic: bool) {
        self.font_family = family;
        self.font_style = style;
        self.bold = weight >= 600;
        self.italic = is_italic;
    }

    /// Menjepit ukuran font agar selalu valid.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        if !self.font_size_pt.is_finite() {
            self.font_size_pt = 24.0;
        }
        self.font_size_pt = self.font_size_pt.clamp(MIN_FONT_SIZE_PT, MAX_FONT_SIZE_PT);
        if self.font_family.trim().is_empty() {
            self.font_family = default_font_family();
        }
        if self.font_style.trim().is_empty() {
            self.font_style = "Regular".to_owned();
        }
        self
    }

    /// Ringkasan nama layer dari baris pertama isi teks.
    #[must_use]
    pub fn suggested_layer_name(&self) -> String {
        let fallback = crate::core::i18n::tr("layer.meta.text");
        let first_line = self
            .content
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or(&fallback);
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
    let style_low = text.font_style.to_ascii_lowercase();
    let is_heavy = text.bold
        || style_low.contains("bold")
        || style_low.contains("black")
        || style_low.contains("heavy");
    let char_w_mm = pt_to_mm(size_pt) * if is_heavy { 0.62 } else { 0.56 };

    let lines: Vec<&str> = if text.content.is_empty() {
        vec![DEFAULT_SAMPLE_TEXT]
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
    fn teks_sampel_bawaan_adalah_lorem_ipsum() {
        let def = TextLayerData::default();
        assert_eq!(def.content, "Lorem ipsum");
        assert_eq!(def.font_style, "Regular");
    }

    #[test]
    fn deserialisasi_proyek_lama_memetakan_enum_font_dan_gaya_dengan_benar() {
        let legacy_json = r#"{
            "content": "Studio Lama",
            "font_family": "TimesNewRoman",
            "font_size_pt": 28.0,
            "bold": true,
            "italic": true,
            "alignment": "Center",
            "color": [20, 20, 20, 255]
        }"#;
        let parsed: TextLayerData =
            serde_json::from_str(legacy_json).expect("deserialisasi format lama harus sukses");
        assert_eq!(parsed.font_family, "Times New Roman");
        assert_eq!(parsed.font_style, "Bold Italic");
        assert!(parsed.bold);
        assert!(parsed.italic);
    }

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
