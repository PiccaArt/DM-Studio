//! Model bingkai cetak **Polaroid** non-destruktif berbasis milimeter.
//! Modul ini tidak boleh bergantung pada `egui`.

use serde::{Deserialize, Serialize};

use crate::core::document::MIN_LAYER_MM;
use crate::core::text::TextAlign;

/// Ketebalan garis tepi tipis luar default (mm) untuk membantu pemotongan bingkai putih di kertas putih.
pub const POLAROID_OUTER_BORDER_MM: f64 = 0.15;

/// Warna garis tepi tipis luar Polaroid (abu-abu halus agar tidak mengganggu estetika cetak).
pub const POLAROID_OUTER_BORDER_RGBA: [u8; 4] = [184, 189, 198, 255];

/// Daftar warna kertas Polaroid cepat (nama kunci i18n, warna kertas RGBA, warna teks kontras RGBA).
pub const POLAROID_COLOR_SWATCHES: [(&str, [u8; 4], [u8; 4]); 6] = [
    (
        "polaroid.color.white",
        [255, 255, 255, 255],
        [42, 42, 46, 255],
    ),
    (
        "polaroid.color.cream",
        [246, 241, 227, 255],
        [58, 50, 42, 255],
    ),
    (
        "polaroid.color.black",
        [28, 28, 32, 255],
        [238, 238, 242, 255],
    ),
    (
        "polaroid.color.pink",
        [249, 228, 233, 255],
        [74, 48, 56, 255],
    ),
    (
        "polaroid.color.blue",
        [226, 238, 249, 255],
        [40, 56, 74, 255],
    ),
    (
        "polaroid.color.sage",
        [228, 240, 231, 255],
        [42, 60, 48, 255],
    ),
];

fn default_frame_color() -> [u8; 4] {
    [255, 255, 255, 255]
}

fn default_outer_border() -> bool {
    true
}

fn default_caption_font() -> String {
    "Segoe UI".to_owned()
}

fn default_caption_size_pt() -> f32 {
    9.0
}

fn default_caption_color() -> [u8; 4] {
    [42, 42, 46, 255]
}

fn default_base_w() -> f64 {
    60.0
}

fn default_base_h() -> f64 {
    90.0
}

/// Preset ukuran cetak Polaroid standar studio dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PolaroidPreset {
    /// Polaroid 2R Studio Indonesia (`60 × 90 mm`, jendela foto `50 × 65 mm`).
    #[default]
    Polaroid2R,
    /// Fujifilm Instax Mini (`54 × 86 mm`, jendela foto `46 × 62 mm`).
    InstaxMini,
    /// Fujifilm Instax Square (`72 × 86 mm`, jendela foto `62 × 62 mm`).
    InstaxSquare,
    /// Fujifilm Instax Wide (`108 × 86 mm`, jendela foto `99 × 62 mm`).
    InstaxWide,
    /// Polaroid Klasik 600 (`88 × 107 mm`, jendela foto `79 × 79 mm`).
    PolaroidClassic,
    /// Ukuran & lebar bingkai bebas dalam milimeter.
    Custom,
}

impl PolaroidPreset {
    pub const ALL: [Self; 6] = [
        Self::Polaroid2R,
        Self::InstaxMini,
        Self::InstaxSquare,
        Self::InstaxWide,
        Self::PolaroidClassic,
        Self::Custom,
    ];

    /// Ukuran kertas luar baku `(lebar_mm, tinggi_mm)`.
    #[must_use]
    pub const fn outer_size_mm(self) -> (f64, f64) {
        match self {
            Self::Polaroid2R => (60.0, 90.0),
            Self::InstaxMini => (54.0, 86.0),
            Self::InstaxSquare => (72.0, 86.0),
            Self::InstaxWide => (108.0, 86.0),
            Self::PolaroidClassic => (88.0, 107.0),
            Self::Custom => (60.0, 90.0),
        }
    }

    /// Margin bingkai baku `(atas_mm, samping_mm, dagu_bawah_mm)`.
    #[must_use]
    pub const fn borders_mm(self) -> (f64, f64, f64) {
        match self {
            Self::Polaroid2R => (5.0, 5.0, 20.0),
            Self::InstaxMini => (4.0, 4.0, 20.0),
            Self::InstaxSquare => (5.0, 5.0, 19.0),
            Self::InstaxWide => (4.5, 4.5, 19.5),
            Self::PolaroidClassic => (4.5, 4.5, 23.5),
            Self::Custom => (5.0, 5.0, 20.0),
        }
    }

    /// Ukuran jendela foto bagian dalam `(lebar_mm, tinggi_mm)`.
    #[cfg(test)]
    #[must_use]
    pub fn inner_window_size_mm(self) -> (f64, f64) {
        let (ow, oh) = self.outer_size_mm();
        let (top, side, bottom) = self.borders_mm();
        (
            (ow - side * 2.0).max(MIN_LAYER_MM),
            (oh - top - bottom).max(MIN_LAYER_MM),
        )
    }

    /// Label singkat sesuai bahasa aktif (mis. `Polaroid 2R`, `Instax Mini`).
    #[must_use]
    pub fn short_label(self) -> String {
        use crate::core::i18n::tr;
        match self {
            Self::Polaroid2R => tr("polaroid.preset.2r"),
            Self::InstaxMini => tr("polaroid.preset.instax_mini"),
            Self::InstaxSquare => tr("polaroid.preset.instax_square"),
            Self::InstaxWide => tr("polaroid.preset.instax_wide"),
            Self::PolaroidClassic => tr("polaroid.preset.classic"),
            Self::Custom => tr("polaroid.preset.custom"),
        }
    }

    /// Label lengkap beserta ukuran luar (mm).
    #[must_use]
    pub fn detailed_label(self) -> String {
        if self == Self::Custom {
            self.short_label()
        } else {
            let (w, h) = self.outer_size_mm();
            format!("{} ({:.0} × {:.0} mm)", self.short_label(), w, h)
        }
    }
}

/// Konfigurasi bingkai Polaroid non-destruktif yang dapat menempel pada Layer foto maupun Placeholder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolaroidFrame {
    #[serde(default)]
    pub preset: PolaroidPreset,
    #[serde(default = "default_base_w")]
    pub base_width_mm: f64,
    #[serde(default = "default_base_h")]
    pub base_height_mm: f64,
    #[serde(default)]
    pub border_top_mm: f64,
    #[serde(default)]
    pub border_side_mm: f64,
    #[serde(default)]
    pub border_bottom_mm: f64,
    #[serde(default = "default_frame_color")]
    pub frame_color: [u8; 4],
    #[serde(default = "default_outer_border")]
    pub outer_border: bool,
    #[serde(default)]
    pub caption: String,
    #[serde(default = "default_caption_font")]
    pub caption_font_family: String,
    #[serde(default = "default_caption_size_pt")]
    pub caption_font_size_pt: f32,
    #[serde(default = "default_caption_color")]
    pub caption_color: [u8; 4],
    #[serde(default)]
    pub caption_align: TextAlign,
}

impl Default for PolaroidFrame {
    fn default() -> Self {
        Self::from_preset(PolaroidPreset::Polaroid2R)
    }
}

impl PolaroidFrame {
    /// Membangun bingkai Polaroid baku dari salah satu preset studio.
    #[must_use]
    pub fn from_preset(preset: PolaroidPreset) -> Self {
        let (bw, bh) = preset.outer_size_mm();
        let (top, side, bottom) = preset.borders_mm();
        Self {
            preset,
            base_width_mm: bw,
            base_height_mm: bh,
            border_top_mm: top,
            border_side_mm: side,
            border_bottom_mm: bottom,
            frame_color: default_frame_color(),
            outer_border: true,
            caption: String::new(),
            caption_font_family: default_caption_font(),
            caption_font_size_pt: default_caption_size_pt(),
            caption_color: default_caption_color(),
            caption_align: TextAlign::Center,
        }
    }

    /// Menjepit parameter agar selalu aman dan jendela foto tidak pernah nol/negatif.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.base_width_mm = if self.base_width_mm.is_finite() {
            self.base_width_mm.clamp(20.0, 500.0)
        } else {
            60.0
        };
        self.base_height_mm = if self.base_height_mm.is_finite() {
            self.base_height_mm.clamp(20.0, 500.0)
        } else {
            90.0
        };
        let max_side = (self.base_width_mm * 0.35).max(1.0);
        self.border_side_mm = if self.border_side_mm.is_finite() {
            self.border_side_mm.clamp(0.5, max_side)
        } else {
            4.5
        };
        let max_top = (self.base_height_mm * 0.30).max(1.0);
        self.border_top_mm = if self.border_top_mm.is_finite() {
            self.border_top_mm.clamp(0.5, max_top)
        } else {
            4.5
        };
        let max_bottom = (self.base_height_mm - self.border_top_mm - 10.0).max(2.0);
        self.border_bottom_mm = if self.border_bottom_mm.is_finite() {
            self.border_bottom_mm.clamp(1.0, max_bottom)
        } else {
            19.0
        };
        self.caption_font_size_pt = if self.caption_font_size_pt.is_finite() {
            self.caption_font_size_pt.clamp(5.0, 48.0)
        } else {
            9.0
        };
        self
    }

    /// Proporsi margin ter-normalisasi `(side_frac, top_frac, bottom_frac)` terhadap ukuran kartu.
    fn normalized_margins(&self) -> (f64, f64, f64) {
        let bw = self.base_width_mm.max(MIN_LAYER_MM);
        let bh = self.base_height_mm.max(MIN_LAYER_MM);
        let side_f = (self.border_side_mm / bw).clamp(0.01, 0.38);
        let top_f = (self.border_top_mm / bh).clamp(0.01, 0.35);
        let bottom_f = (self.border_bottom_mm / bh).clamp(0.02, (0.82 - top_f).max(0.02));
        (side_f, top_f, bottom_f)
    }

    /// Menghitung persegi jendela foto bagian dalam `(wx, wy, ww, wh)` dalam mm di atas kertas,
    /// otomatis mengikuti ukuran layer saat ini serta rotasi `rotation_quarter` (`0..=3`).
    #[must_use]
    pub fn photo_window_mm(
        &self,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        rotation_quarter: u8,
    ) -> (f64, f64, f64, f64) {
        let (side_f, top_f, bottom_f) = self.normalized_margins();
        let w = width_mm.max(MIN_LAYER_MM);
        let h = height_mm.max(MIN_LAYER_MM);

        match rotation_quarter % 4 {
            // 90° CW: atas ke kanan, dagu bawah ke kiri
            1 => {
                let wx = x_mm + bottom_f * w;
                let wy = y_mm + side_f * h;
                let ww = ((1.0 - top_f - bottom_f) * w).max(MIN_LAYER_MM);
                let wh = ((1.0 - side_f * 2.0) * h).max(MIN_LAYER_MM);
                (wx, wy, ww, wh)
            }
            // 180°: dagu bawah pindah ke atas
            2 => {
                let wx = x_mm + side_f * w;
                let wy = y_mm + bottom_f * h;
                let ww = ((1.0 - side_f * 2.0) * w).max(MIN_LAYER_MM);
                let wh = ((1.0 - top_f - bottom_f) * h).max(MIN_LAYER_MM);
                (wx, wy, ww, wh)
            }
            // 270° CW: atas ke kiri, dagu bawah ke kanan
            3 => {
                let wx = x_mm + top_f * w;
                let wy = y_mm + side_f * h;
                let ww = ((1.0 - top_f - bottom_f) * w).max(MIN_LAYER_MM);
                let wh = ((1.0 - side_f * 2.0) * h).max(MIN_LAYER_MM);
                (wx, wy, ww, wh)
            }
            // 0°: standar tegak (dagu di bawah)
            _ => {
                let wx = x_mm + side_f * w;
                let wy = y_mm + top_f * h;
                let ww = ((1.0 - side_f * 2.0) * w).max(MIN_LAYER_MM);
                let wh = ((1.0 - top_f - bottom_f) * h).max(MIN_LAYER_MM);
                (wx, wy, ww, wh)
            }
        }
    }

    /// Menghitung persegi area dagu bawah `(cx, cy, cw, ch)` dalam mm untuk caption Polaroid.
    #[must_use]
    pub fn caption_rect_mm(
        &self,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        rotation_quarter: u8,
    ) -> (f64, f64, f64, f64) {
        let (side_f, _top_f, bottom_f) = self.normalized_margins();
        let w = width_mm.max(MIN_LAYER_MM);
        let h = height_mm.max(MIN_LAYER_MM);

        match rotation_quarter % 4 {
            1 => (
                x_mm,
                y_mm + side_f * h,
                (bottom_f * w).max(1.0),
                ((1.0 - side_f * 2.0) * h).max(1.0),
            ),
            2 => (
                x_mm + side_f * w,
                y_mm,
                ((1.0 - side_f * 2.0) * w).max(1.0),
                (bottom_f * h).max(1.0),
            ),
            3 => (
                x_mm + (1.0 - bottom_f) * w,
                y_mm + side_f * h,
                (bottom_f * w).max(1.0),
                ((1.0 - side_f * 2.0) * h).max(1.0),
            ),
            _ => (
                x_mm + side_f * w,
                y_mm + (1.0 - bottom_f) * h,
                ((1.0 - side_f * 2.0) * w).max(1.0),
                (bottom_f * h).max(1.0),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_preset_polaroid_menghasilkan_jendela_foto_presisi_mm() {
        let (w2r, h2r) = PolaroidPreset::Polaroid2R.inner_window_size_mm();
        assert!((w2r - 50.0).abs() < 1e-6);
        assert!((h2r - 65.0).abs() < 1e-6);

        let (wmini, hmini) = PolaroidPreset::InstaxMini.inner_window_size_mm();
        assert!((wmini - 46.0).abs() < 1e-6);
        assert!((hmini - 62.0).abs() < 1e-6);

        let (wsq, hsq) = PolaroidPreset::InstaxSquare.inner_window_size_mm();
        assert!((wsq - 62.0).abs() < 1e-6);
        assert!((hsq - 62.0).abs() < 1e-6);

        let (wwide, hwide) = PolaroidPreset::InstaxWide.inner_window_size_mm();
        assert!((wwide - 99.0).abs() < 1e-6);
        assert!((hwide - 62.0).abs() < 1e-6);

        let (wcl, hcl) = PolaroidPreset::PolaroidClassic.inner_window_size_mm();
        assert!((wcl - 79.0).abs() < 1e-6);
        assert!((hcl - 79.0).abs() < 1e-6);
    }

    #[test]
    fn jendela_foto_dan_dagu_mengikuti_rotasi_90_derajat() {
        let frame = PolaroidFrame::from_preset(PolaroidPreset::InstaxMini);

        // Tegak 0° (54 × 86 mm di posisi 10, 20)
        let (wx0, wy0, ww0, wh0) = frame.photo_window_mm(10.0, 20.0, 54.0, 86.0, 0);
        assert!((wx0 - 14.0).abs() < 1e-6);
        assert!((wy0 - 24.0).abs() < 1e-6);
        assert!((ww0 - 46.0).abs() < 1e-6);
        assert!((wh0 - 62.0).abs() < 1e-6);

        // Putar 90° CW (86 × 54 mm -> dagu 20 mm pindah ke kiri, jendela jadi 62 × 46 mm)
        let (wx1, wy1, ww1, wh1) = frame.photo_window_mm(10.0, 20.0, 86.0, 54.0, 1);
        assert!((wx1 - 30.0).abs() < 1e-6);
        assert!((wy1 - 24.0).abs() < 1e-6);
        assert!((ww1 - 62.0).abs() < 1e-6);
        assert!((wh1 - 46.0).abs() < 1e-6);
    }

    #[test]
    fn serialisasi_polaroid_bolak_balik_akurat() {
        let mut frame = PolaroidFrame::from_preset(PolaroidPreset::PolaroidClassic);
        frame.caption = "Bali 2026".to_owned();
        frame.frame_color = [246, 241, 227, 255];
        let json = serde_json::to_string(&frame).expect("serialisasi harus sukses");
        let parsed: PolaroidFrame =
            serde_json::from_str(&json).expect("deserialisasi harus sukses");
        assert_eq!(parsed, frame);
    }
}
