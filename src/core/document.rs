//! Struktur dokumen cetak, preset kertas, orientasi, margin, dan layer.
//! Modul ini tidak boleh bergantung pada `egui`.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::core::color::ColorAdjustments;
use crate::core::crop::CropRect;
use crate::core::effects::LayerStyle;
use crate::core::image_asset::{ImageAsset, ImageAssetId};
use crate::core::polaroid::PolaroidFrame;
use crate::core::text::TextLayerData;
use crate::core::units::{DEFAULT_DPI, MAX_DPI, MIN_DPI, mm_to_px_rounded};

/// Ukuran sisi kertas minimum yang diizinkan (mm).
pub const MIN_PAPER_MM: f64 = 10.0;

/// Ukuran sisi kertas maksimum yang diizinkan (mm).
pub const MAX_PAPER_MM: f64 = 2000.0;

/// Ukuran sisi layer minimum yang diizinkan (mm).
pub const MIN_LAYER_MM: f64 = 2.0;

/// Preset ukuran kertas standar untuk cetak foto & percetakan (dalam milimeter, orientasi potret).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperPreset {
    // ISO Seri A
    A6,
    A5,
    A4,
    A3,
    A3Plus,
    A2,
    // ISO Seri B
    B5,
    B4,
    // Kantor / US / Folio
    Letter,
    Legal,
    F4,
    Tabloid,
    // Kertas Cetak Foto (Lab)
    Photo4R,
    Photo5R,
    Photo6R,
    Photo8R,
    Photo8RPlus,
    Photo10R,
    Photo10RJumbo,
    // Ukuran bebas
    Custom,
}

impl PaperPreset {
    /// Preset kertas ISO Seri A.
    #[must_use]
    pub const fn iso_a_presets() -> &'static [Self] {
        &[
            Self::A6,
            Self::A5,
            Self::A4,
            Self::A3,
            Self::A3Plus,
            Self::A2,
        ]
    }

    /// Preset kertas ISO Seri B.
    #[must_use]
    pub const fn iso_b_presets() -> &'static [Self] {
        &[Self::B5, Self::B4]
    }

    /// Preset kertas Kantor / US / Folio.
    #[must_use]
    pub const fn office_presets() -> &'static [Self] {
        &[Self::Letter, Self::Legal, Self::F4, Self::Tabloid]
    }

    /// Preset kertas cetak foto lab (4R hingga 10R Jumbo).
    #[must_use]
    pub const fn photo_lab_presets() -> &'static [Self] {
        &[
            Self::Photo4R,
            Self::Photo5R,
            Self::Photo6R,
            Self::Photo8R,
            Self::Photo8RPlus,
            Self::Photo10R,
            Self::Photo10RJumbo,
        ]
    }

    /// Label lengkap dalam Bahasa Indonesia.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::A6 => "A6 (105 × 148 mm)",
            Self::A5 => "A5 (148 × 210 mm)",
            Self::A4 => "A4 (210 × 297 mm)",
            Self::A3 => "A3 (297 × 420 mm)",
            Self::A3Plus => "A3+ / Super B (329 × 483 mm)",
            Self::A2 => "A2 (420 × 594 mm)",
            Self::B5 => "B5 (176 × 250 mm)",
            Self::B4 => "B4 (250 × 353 mm)",
            Self::Letter => "Letter (215,9 × 279,4 mm)",
            Self::Legal => "Legal (215,9 × 355,6 mm)",
            Self::F4 => "F4 / Folio (215 × 330 mm)",
            Self::Tabloid => "Tabloid (279,4 × 431,8 mm)",
            Self::Photo4R => "Foto 4R (102 × 152 mm)",
            Self::Photo5R => "Foto 5R (127 × 178 mm)",
            Self::Photo6R => "Foto 6R (152 × 203 mm)",
            Self::Photo8R => "Foto 8R (203 × 254 mm)",
            Self::Photo8RPlus => "Foto 8R+ / S8R (203 × 305 mm)",
            Self::Photo10R => "Foto 10R (254 × 305 mm)",
            Self::Photo10RJumbo => "Foto 10R Jumbo (254 × 381 mm)",
            Self::Custom => "Kustom (Ukuran sendiri)",
        }
    }

    /// Nama pendek preset untuk status bar / panel properti / dropdown.
    #[must_use]
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::A6 => "A6",
            Self::A5 => "A5",
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A3Plus => "A3+",
            Self::A2 => "A2",
            Self::B5 => "B5",
            Self::B4 => "B4",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
            Self::F4 => "F4/Folio",
            Self::Tabloid => "Tabloid",
            Self::Photo4R => "4R",
            Self::Photo5R => "5R",
            Self::Photo6R => "6R",
            Self::Photo8R => "8R",
            Self::Photo8RPlus => "8R+",
            Self::Photo10R => "10R",
            Self::Photo10RJumbo => "10R Jumbo",
            Self::Custom => "Kustom",
        }
    }

    /// Mengembalikan ukuran dasar `(lebar_mm, tinggi_mm)` dalam orientasi potret.
    /// Untuk `Custom`, mengembalikan `None`.
    #[must_use]
    pub const fn base_size_mm(self) -> Option<(f64, f64)> {
        match self {
            Self::A6 => Some((105.0, 148.0)),
            Self::A5 => Some((148.0, 210.0)),
            Self::A4 => Some((210.0, 297.0)),
            Self::A3 => Some((297.0, 420.0)),
            Self::A3Plus => Some((329.0, 483.0)),
            Self::A2 => Some((420.0, 594.0)),
            Self::B5 => Some((176.0, 250.0)),
            Self::B4 => Some((250.0, 353.0)),
            Self::Letter => Some((215.9, 279.4)),
            Self::Legal => Some((215.9, 355.6)),
            Self::F4 => Some((215.0, 330.0)),
            Self::Tabloid => Some((279.4, 431.8)),
            Self::Photo4R => Some((102.0, 152.0)),
            Self::Photo5R => Some((127.0, 178.0)),
            Self::Photo6R => Some((152.0, 203.0)),
            Self::Photo8R => Some((203.0, 254.0)),
            Self::Photo8RPlus => Some((203.0, 305.0)),
            Self::Photo10R => Some((254.0, 305.0)),
            Self::Photo10RJumbo => Some((254.0, 381.0)),
            Self::Custom => None,
        }
    }
}

/// Mode warna utama dokumen (ala CorelDRAW).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorMode {
    Cmyk,
    #[default]
    Rgb,
}

impl ColorMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cmyk => "CMYK",
            Self::Rgb => "RGB",
        }
    }
}

/// Profil warna RGB dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RgbProfile {
    #[default]
    SrgbIec61966,
    AdobeRgb1998,
    DisplayP3,
    ProPhotoRgb,
}

impl RgbProfile {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::SrgbIec61966,
            Self::AdobeRgb1998,
            Self::DisplayP3,
            Self::ProPhotoRgb,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SrgbIec61966 => "sRGB IEC61966-2.1",
            Self::AdobeRgb1998 => "Adobe RGB (1998)",
            Self::DisplayP3 => "Display P3",
            Self::ProPhotoRgb => "ProPhoto RGB",
        }
    }
}

/// Profil warna CMYK dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CmykProfile {
    #[default]
    GenericCmykOpen,
    UsWebCoatedSwopV2,
    CoatedFogra39,
    JapanColor2001Coated,
}

impl CmykProfile {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::GenericCmykOpen,
            Self::UsWebCoatedSwopV2,
            Self::CoatedFogra39,
            Self::JapanColor2001Coated,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GenericCmykOpen => "Generic CMYK (open)",
            Self::UsWebCoatedSwopV2 => "U.S. Web Coated (SWOP) v2",
            Self::CoatedFogra39 => "Coated FOGRA39 (ISO 12647-2)",
            Self::JapanColor2001Coated => "Japan Color 2001 Coated",
        }
    }
}

/// Profil warna Grayscale dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GrayscaleProfile {
    #[default]
    DotGain20,
    DotGain15,
    GrayGamma22,
}

impl GrayscaleProfile {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::DotGain20, Self::DotGain15, Self::GrayGamma22]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DotGain20 => "Dot Gain 20%",
            Self::DotGain15 => "Dot Gain 15%",
            Self::GrayGamma22 => "Gray Gamma 2.2",
        }
    }
}

/// Rendering intent profil warna dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RenderingIntent {
    #[default]
    RelativeColorimetric,
    Perceptual,
    Saturation,
    AbsoluteColorimetric,
}

impl RenderingIntent {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::RelativeColorimetric,
            Self::Perceptual,
            Self::Saturation,
            Self::AbsoluteColorimetric,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RelativeColorimetric => "Relative colorimetric",
            Self::Perceptual => "Perceptual",
            Self::Saturation => "Saturation",
            Self::AbsoluteColorimetric => "Absolute colorimetric",
        }
    }
}

/// Pengaturan profil warna lengkap dokumen (disimpan di proyek `.dmps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DocumentColorSettings {
    #[serde(default)]
    pub rgb_profile: RgbProfile,
    #[serde(default)]
    pub cmyk_profile: CmykProfile,
    #[serde(default)]
    pub grayscale_profile: GrayscaleProfile,
    #[serde(default)]
    pub rendering_intent: RenderingIntent,
}

/// Orientasi kertas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    Portrait,
    Landscape,
}

impl Orientation {
    /// Label Bahasa Indonesia.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Portrait => "Potret (Tegak)",
            Self::Landscape => "Lanskap (Mendatar)",
        }
    }
}

/// Margin kertas untuk keempat sisi dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MarginsMm {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl MarginsMm {
    /// Membuat margin seragam untuk keempat sisi.
    #[must_use]
    pub const fn uniform(mm: f64) -> Self {
        Self {
            top: mm,
            right: mm,
            bottom: mm,
            left: mm,
        }
    }

    /// Mengecek apakah keempat sisi memiliki nilai margin yang sama.
    #[must_use]
    pub fn is_uniform(&self) -> bool {
        (self.top - self.right).abs() < 1e-6
            && (self.top - self.bottom).abs() < 1e-6
            && (self.top - self.left).abs() < 1e-6
    }
}

impl Default for MarginsMm {
    fn default() -> Self {
        Self::uniform(5.0)
    }
}

/// Kesalahan validasi saat membuat atau mengubah dokumen maupun layer.
#[derive(Debug, Clone, PartialEq)]
pub enum DocumentError {
    InvalidWidth {
        value: f64,
    },
    InvalidHeight {
        value: f64,
    },
    InvalidDpi {
        value: u32,
    },
    NegativeMargin,
    MarginExceedsPaper {
        axis: &'static str,
        margin_sum_mm: f64,
        paper_mm: f64,
    },
    LayerNotFound,
    LayerLocked,
    InvalidLayerTransform,
    InvalidCrop,
    UnsupportedForLayerKind,
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWidth { value } => write!(
                f,
                "Lebar kertas tidak valid ({value:.1} mm). Harus antara {MIN_PAPER_MM:.0} mm dan {MAX_PAPER_MM:.0} mm."
            ),
            Self::InvalidHeight { value } => write!(
                f,
                "Tinggi kertas tidak valid ({value:.1} mm). Harus antara {MIN_PAPER_MM:.0} mm dan {MAX_PAPER_MM:.0} mm."
            ),
            Self::InvalidDpi { value } => write!(
                f,
                "DPI tidak valid ({value}). Harus antara {MIN_DPI} dan {MAX_DPI} DPI."
            ),
            Self::NegativeMargin => write!(f, "Nilai margin tidak boleh negatif atau tidak valid."),
            Self::MarginExceedsPaper {
                axis,
                margin_sum_mm,
                paper_mm,
            } => write!(
                f,
                "Total margin {axis} ({margin_sum_mm:.1} mm) harus lebih kecil dari ukuran kertas ({paper_mm:.1} mm)."
            ),
            Self::LayerNotFound => write!(f, "Layer yang dipilih tidak ditemukan."),
            Self::LayerLocked => write!(
                f,
                "Layer terkunci. Buka kunci terlebih dahulu untuk mengubahnya."
            ),
            Self::InvalidLayerTransform => write!(
                f,
                "Posisi atau ukuran layer tidak valid (minimal {MIN_LAYER_MM:.0} mm)."
            ),
            Self::InvalidCrop => write!(f, "Area crop tidak valid."),
            Self::UnsupportedForLayerKind => {
                write!(f, "Aksi ini tidak berlaku untuk jenis layer tersebut.")
            }
        }
    }
}

impl std::error::Error for DocumentError {}

/// Pengaturan kertas, resolusi, dan profil warna dokumen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentSettings {
    pub name: String,
    pub preset: PaperPreset,
    /// Lebar akhir kertas dalam mm (sudah sesuai orientasi).
    pub width_mm: f64,
    /// Tinggi akhir kertas dalam mm (sudah sesuai orientasi).
    pub height_mm: f64,
    pub orientation: Orientation,
    pub margins: MarginsMm,
    pub dpi: u32,
    #[serde(default)]
    pub color_mode: ColorMode,
    #[serde(default)]
    pub color_settings: DocumentColorSettings,
}

impl DocumentSettings {
    /// Membuat pengaturan baru dari preset kertas, orientasi, margin, dan DPI.
    #[must_use]
    pub fn from_preset(
        name: impl Into<String>,
        preset: PaperPreset,
        orientation: Orientation,
        margins: MarginsMm,
        dpi: u32,
    ) -> Self {
        let (base_w, base_h) = preset.base_size_mm().unwrap_or((210.0, 297.0));
        let (width_mm, height_mm) = match orientation {
            Orientation::Portrait => (base_w, base_h),
            Orientation::Landscape => (base_h, base_w),
        };
        Self {
            name: name.into(),
            preset,
            width_mm,
            height_mm,
            orientation,
            margins,
            dpi,
            color_mode: ColorMode::default(),
            color_settings: DocumentColorSettings::default(),
        }
    }

    /// Menerapkan preset kertas sambil mempertahankan orientasi aktif.
    pub fn apply_preset(&mut self, preset: PaperPreset) {
        self.preset = preset;
        if let Some((base_w, base_h)) = preset.base_size_mm() {
            let (w, h) = match self.orientation {
                Orientation::Portrait => (base_w, base_h),
                Orientation::Landscape => (base_h, base_w),
            };
            self.width_mm = w;
            self.height_mm = h;
        }
    }

    /// Mengubah orientasi dan menukar lebar & tinggi jika orientasi berubah.
    pub fn set_orientation(&mut self, orientation: Orientation) {
        if self.orientation != orientation {
            self.orientation = orientation;
            if let Some((base_w, base_h)) = self.preset.base_size_mm() {
                let (w, h) = match orientation {
                    Orientation::Portrait => (base_w, base_h),
                    Orientation::Landscape => (base_h, base_w),
                };
                self.width_mm = w;
                self.height_mm = h;
            } else {
                std::mem::swap(&mut self.width_mm, &mut self.height_mm);
            }
        }
    }

    /// Memeriksa validitas seluruh parameter dokumen.
    pub fn validate(&self) -> Result<(), DocumentError> {
        if !self.width_mm.is_finite()
            || self.width_mm < MIN_PAPER_MM
            || self.width_mm > MAX_PAPER_MM
        {
            return Err(DocumentError::InvalidWidth {
                value: self.width_mm,
            });
        }
        if !self.height_mm.is_finite()
            || self.height_mm < MIN_PAPER_MM
            || self.height_mm > MAX_PAPER_MM
        {
            return Err(DocumentError::InvalidHeight {
                value: self.height_mm,
            });
        }
        if self.dpi < MIN_DPI || self.dpi > MAX_DPI {
            return Err(DocumentError::InvalidDpi { value: self.dpi });
        }

        let m = self.margins;
        if !m.top.is_finite()
            || !m.right.is_finite()
            || !m.bottom.is_finite()
            || !m.left.is_finite()
            || m.top < 0.0
            || m.right < 0.0
            || m.bottom < 0.0
            || m.left < 0.0
        {
            return Err(DocumentError::NegativeMargin);
        }

        let horizontal_margin = m.left + m.right;
        if horizontal_margin >= self.width_mm {
            return Err(DocumentError::MarginExceedsPaper {
                axis: "kiri + kanan",
                margin_sum_mm: horizontal_margin,
                paper_mm: self.width_mm,
            });
        }

        let vertical_margin = m.top + m.bottom;
        if vertical_margin >= self.height_mm {
            return Err(DocumentError::MarginExceedsPaper {
                axis: "atas + bawah",
                margin_sum_mm: vertical_margin,
                paper_mm: self.height_mm,
            });
        }

        Ok(())
    }

    /// Mengembalikan ukuran piksel penuh dokumen `(lebar_px, tinggi_px)`.
    #[must_use]
    pub fn pixel_dimensions(&self) -> (u32, u32) {
        (
            mm_to_px_rounded(self.width_mm, self.dpi),
            mm_to_px_rounded(self.height_mm, self.dpi),
        )
    }
}

impl Default for DocumentSettings {
    fn default() -> Self {
        Self::from_preset(
            "Tanpa Judul 1",
            PaperPreset::A4,
            Orientation::Portrait,
            MarginsMm::default(),
            DEFAULT_DPI,
        )
    }
}

/// Area cetak di dalam margin, dalam satuan milimeter (asal `(0, 0)` di pojok kiri-atas kertas).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectMm {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Identitas unik untuk setiap layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LayerId(pub u64);

/// Mode pemilihan layer saat pengguna mengklik di kanvas atau panel Layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerSelectMode {
    /// Klik biasa: pilih 1 layer ini saja dan jadikan titik awal (anchor).
    Single,
    /// Ctrl + Klik: tambah / lepas 1 layer secara manual tanpa menghapus pilihan lain.
    Toggle,
    /// Shift + Klik: pilih rentang berurutan dari titik awal (anchor) hingga layer tujuan.
    Range,
    /// Ctrl + Shift + Klik: tambahkan rentang berurutan ke pilihan yang sudah ada.
    AdditiveRange,
}

impl LayerSelectMode {
    /// Menentukan mode seleksi standar (gaya Photoshop / Windows) dari modifier keyboard.
    #[must_use]
    pub const fn from_modifiers(ctrl: bool, shift: bool) -> Self {
        match (ctrl, shift) {
            (true, true) => Self::AdditiveRange,
            (true, false) => Self::Toggle,
            (false, true) => Self::Range,
            (false, false) => Self::Single,
        }
    }
}

/// Jenis isi layer (semua elemen yang ditempel ke kanvas menjadi layer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayerKind {
    Image {
        asset_id: ImageAssetId,
    },
    Text(TextLayerData),
    /// Bingkai slot foto siap pakai (drag & drop / isi foto langsung masuk pas ukuran).
    Placeholder {
        preset_label: String,
    },
}

/// Penanda warna label layer bergaya Photoshop (untuk pengelompokan visual di Panel Layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LayerLabelColor {
    #[default]
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Gray,
}

impl LayerLabelColor {
    /// Seluruh pilihan warna label layer secara berurutan ala Photoshop.
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Violet,
        Self::Gray,
    ];

    /// Kunci terjemahan i18n untuk nama warna label layer.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::None => "layer.color.none",
            Self::Red => "layer.color.red",
            Self::Orange => "layer.color.orange",
            Self::Yellow => "layer.color.yellow",
            Self::Green => "layer.color.green",
            Self::Blue => "layer.color.blue",
            Self::Violet => "layer.color.violet",
            Self::Gray => "layer.color.gray",
        }
    }
}

/// Satu layer di dalam dokumen. Posisi dan ukuran selalu disimpan dalam milimeter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    pub kind: LayerKind,
    pub visible: bool,
    pub locked: bool,
    pub keep_aspect_ratio: bool,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    #[serde(default)]
    pub crop: CropRect,
    #[serde(default)]
    pub color: ColorAdjustments,
    /// Rotasi non-destruktif kelipatan 90° searah jarum jam (`0` = 0°, `1` = 90°, `2` = 180°, `3` = 270°).
    #[serde(default)]
    pub rotation_quarter: u8,
    /// Balik horizontal non-destruktif (cermin kiri ↔ kanan).
    #[serde(default)]
    pub flip_h: bool,
    /// Balik vertikal non-destruktif (cermin atas ↔ bawah).
    #[serde(default)]
    pub flip_v: bool,
    /// Bingkai Polaroid non-destruktif opsional (berlaku untuk Placeholder maupun layer foto).
    #[serde(default)]
    pub polaroid: Option<PolaroidFrame>,
    /// Penanda warna label layer bergaya Photoshop (tersimpan di file proyek `.dmps`).
    #[serde(default)]
    pub label_color: LayerLabelColor,
    /// Gaya layer non-destruktif (**Blending Options**: Opacity, Corner Radius, Stroke, Drop Shadow, Outer Glow, Color Overlay).
    #[serde(default)]
    pub style: LayerStyle,
}

impl Layer {
    /// Memutar orientasi layer secara non-destruktif sebesar `quarter_cw * 90°` searah jarum jam
    /// sambil mempertahankan titik tengah layer di kertas (menukar lebar & tinggi jika 90°/270°).
    pub fn apply_rotate_quarter(&mut self, quarter_cw: u8) {
        let q = quarter_cw % 4;
        if q == 0 {
            return;
        }
        self.rotation_quarter = (self.rotation_quarter + q) % 4;
        if q % 2 == 1 {
            std::mem::swap(&mut self.flip_h, &mut self.flip_v);
            let cx = self.x_mm + self.width_mm / 2.0;
            let cy = self.y_mm + self.height_mm / 2.0;
            std::mem::swap(&mut self.width_mm, &mut self.height_mm);
            self.x_mm = cx - self.width_mm / 2.0;
            self.y_mm = cy - self.height_mm / 2.0;
        }
    }

    /// Membalik layer secara horizontal (kiri ↔ kanan) tanpa mengubah foto asli.
    pub fn apply_flip_h(&mut self) {
        self.flip_h = !self.flip_h;
    }

    /// Membalik layer secara vertikal (atas ↔ bawah) tanpa mengubah foto asli.
    pub fn apply_flip_v(&mut self) {
        self.flip_v = !self.flip_v;
    }

    /// Apakah layer ini sedang memiliki rotasi atau flip aktif.
    #[must_use]
    pub const fn has_orientation_transform(&self) -> bool {
        (self.rotation_quarter % 4) != 0 || self.flip_h || self.flip_v
    }

    /// Kunci cache orientasi untuk ekspor/cetak.
    #[must_use]
    pub const fn orientation_cache_key(&self) -> (u8, bool, bool) {
        (self.rotation_quarter % 4, self.flip_h, self.flip_v)
    }

    /// Mengecek apakah titik `(x_mm, y_mm)` berada di dalam batas persegi layer ini.
    #[must_use]
    pub fn contains_point_mm(&self, x_mm: f64, y_mm: f64) -> bool {
        x_mm >= self.x_mm
            && x_mm <= self.x_mm + self.width_mm
            && y_mm >= self.y_mm
            && y_mm <= self.y_mm + self.height_mm
    }

    /// Persegi area foto efektif `(x_mm, y_mm, width_mm, height_mm)`:
    /// jika layer memiliki bingkai Polaroid, mengembalikan jendela foto bagian dalam;
    /// selain itu mengembalikan batas penuh layer.
    #[must_use]
    pub fn effective_photo_rect_mm(&self) -> (f64, f64, f64, f64) {
        if let Some(frame) = &self.polaroid {
            frame.photo_window_mm(
                self.x_mm,
                self.y_mm,
                self.width_mm,
                self.height_mm,
                self.rotation_quarter,
            )
        } else {
            (self.x_mm, self.y_mm, self.width_mm, self.height_mm)
        }
    }

    /// Rasio aspek (`lebar / tinggi`) saat ini.
    #[must_use]
    pub fn aspect_ratio(&self) -> f64 {
        if self.height_mm > 1e-6 {
            self.width_mm / self.height_mm
        } else {
            1.0
        }
    }

    /// Mengembalikan `ImageAssetId` jika layer ini bertipe gambar.
    #[must_use]
    pub const fn image_asset_id(&self) -> Option<ImageAssetId> {
        match self.kind {
            LayerKind::Image { asset_id } => Some(asset_id),
            LayerKind::Text(_) | LayerKind::Placeholder { .. } => None,
        }
    }

    /// Mengembalikan referensi `TextLayerData` jika layer ini bertipe teks.
    #[must_use]
    pub const fn text_data(&self) -> Option<&TextLayerData> {
        match &self.kind {
            LayerKind::Text(data) => Some(data),
            LayerKind::Image { .. } | LayerKind::Placeholder { .. } => None,
        }
    }

    /// Mengecek apakah layer ini bertipe foto (bukan teks dan bukan placeholder kosong).
    #[must_use]
    pub const fn is_image(&self) -> bool {
        matches!(self.kind, LayerKind::Image { .. })
    }

    /// Mengecek apakah layer ini bertipe teks.
    #[must_use]
    pub const fn is_text(&self) -> bool {
        matches!(self.kind, LayerKind::Text(_))
    }

    /// Mengecek apakah layer ini bertipe bingkai Placeholder kosong.
    #[must_use]
    pub const fn is_placeholder(&self) -> bool {
        matches!(self.kind, LayerKind::Placeholder { .. })
    }

    /// Label preset jika layer ini adalah Placeholder.
    #[must_use]
    pub fn placeholder_label(&self) -> Option<&str> {
        match &self.kind {
            LayerKind::Placeholder { preset_label } => Some(preset_label.as_str()),
            _ => None,
        }
    }
}

/// Gaya garis potong cetak untuk membantu menggunting foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CutMarksStyle {
    /// Tanda garis kecil di keempat sudut setiap foto (standar percetakan).
    #[default]
    CornerMarks,
    /// Garis tipis penuh mengelilingi tepi setiap foto (praktis untuk gunting pas foto).
    FullOutline,
}

impl CutMarksStyle {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CornerMarks => "Tanda Sudut (Crop Marks)",
            Self::FullOutline => "Garis Kotak Tipis (Outline)",
        }
    }
}

/// Pengaturan garis potong yang ditampilkan di kanvas dan dicetak ke PDF.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CutMarksSettings {
    pub enabled: bool,
    pub style: CutMarksStyle,
    /// Panjang garis tanda sudut dalam milimeter.
    pub mark_length_mm: f64,
    /// Ketebalan garis potong dalam point PDF (bawaan 0.5 pt).
    pub line_width_pt: f32,
}

impl Default for CutMarksSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            style: CutMarksStyle::CornerMarks,
            mark_length_mm: 3.0,
            line_width_pt: 0.5,
        }
    }
}

/// Orientasi garis bantu (*Guideline*) di kanvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideOrientation {
    /// Garis mendatar (ditarik dari penggaris atas; posisinya adalah koordinat `Y` dalam mm).
    Horizontal,
    /// Garis tegak (ditarik dari penggaris kiri; posisinya adalah koordinat `X` dalam mm).
    Vertical,
}

/// Pengenal unik sebuah garis bantu (*Guideline*) di dalam dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GuideId(pub u64);

/// Satu garis bantu non-cetak (*Guideline*) bergaya Photoshop / CorelDRAW.
/// Posisi selalu disimpan dalam milimeter relatif terhadap pojok kiri-atas kertas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GuideLine {
    pub id: GuideId,
    pub orientation: GuideOrientation,
    pub position_mm: f64,
}

/// Target magnetis yang tertangkap saat pengguna menarik/menggeser Guideline di kanvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuideSnapTarget {
    #[default]
    None,
    /// Tepat di garis tengah kertas (`width_mm / 2` atau `height_mm / 2`) — berlaku untuk semua ukuran kertas!
    PaperCenter,
    /// Tepat di tepi batas margin cetak dokumen.
    MarginEdge,
    /// Tepat di tepi luar kertas (`0` atau `width_mm` / `height_mm`).
    PaperEdge,
}

/// Menghitung snap magnetis (*feel berhenti*) saat pengguna menarik atau menggeser Guideline:
/// - **Tengah kertas (`50%`)** mendapat prioritas utama dengan zona *detent* lebih kuat (`center_tol_mm`)
///   sehingga terasa jelas berhenti di tengah untuk semua ukuran kertas (A5, A4, A3, F4, Letter, 4R, Kustom).
/// - **Tepi margin & tepi kertas** juga tertangkap halus dengan `edge_tol_mm`.
#[must_use]
pub fn snap_guide_position_mm(
    raw_mm: f64,
    orientation: GuideOrientation,
    document: &Document,
    center_tol_mm: f64,
    edge_tol_mm: f64,
) -> (f64, GuideSnapTarget) {
    if !raw_mm.is_finite() {
        return (0.0, GuideSnapTarget::None);
    }
    let paper_span = match orientation {
        GuideOrientation::Vertical => document.width_mm(),
        GuideOrientation::Horizontal => document.height_mm(),
    };
    let center_mm = paper_span * 0.5;
    if center_tol_mm > 0.0 && (raw_mm - center_mm).abs() <= center_tol_mm {
        return (center_mm, GuideSnapTarget::PaperCenter);
    }

    if edge_tol_mm > 0.0 {
        let area = document.printable_area_mm();
        let (m_start, m_end) = match orientation {
            GuideOrientation::Vertical => (area.x, area.x + area.width),
            GuideOrientation::Horizontal => (area.y, area.y + area.height),
        };
        let candidates = [
            (m_start, GuideSnapTarget::MarginEdge),
            (m_end, GuideSnapTarget::MarginEdge),
            (0.0, GuideSnapTarget::PaperEdge),
            (paper_span, GuideSnapTarget::PaperEdge),
        ];
        let mut best: Option<(f64, f64, GuideSnapTarget)> = None;
        for (pos, target) in candidates {
            let dist = (raw_mm - pos).abs();
            if dist <= edge_tol_mm && best.is_none_or(|(d, _, _)| dist < d) {
                best = Some((dist, pos, target));
            }
        }
        if let Some((_, pos, target)) = best {
            return (pos, target);
        }
    }

    (raw_mm, GuideSnapTarget::None)
}

/// Menghitung koreksi tempel magnetis (*magnetic snap*) terhadap daftar guideline untuk sebuah persegi `(x, y, w, h)` dalam mm.
/// Mengembalikan `(snap_dx_mm, snap_dy_mm, snapped_vertical_guide, snapped_horizontal_guide)`.
#[must_use]
pub fn snap_rect_to_guides_mm(
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
    guides: &[GuideLine],
    tolerance_mm: f64,
) -> (f64, f64, Option<GuideId>, Option<GuideId>) {
    if guides.is_empty() || !tolerance_mm.is_finite() || tolerance_mm <= 0.0 {
        return (0.0, 0.0, None, None);
    }

    let x_edges = [x_mm, x_mm + w_mm * 0.5, x_mm + w_mm];
    let y_edges = [y_mm, y_mm + h_mm * 0.5, y_mm + h_mm];

    let mut best_dx = 0.0_f64;
    let mut best_x_dist = tolerance_mm;
    let mut best_v_guide: Option<GuideId> = None;

    let mut best_dy = 0.0_f64;
    let mut best_y_dist = tolerance_mm;
    let mut best_h_guide: Option<GuideId> = None;

    for guide in guides {
        match guide.orientation {
            GuideOrientation::Vertical => {
                for &edge in &x_edges {
                    let delta = guide.position_mm - edge;
                    let dist = delta.abs();
                    if dist <= best_x_dist {
                        best_x_dist = dist;
                        best_dx = delta;
                        best_v_guide = Some(guide.id);
                    }
                }
            }
            GuideOrientation::Horizontal => {
                for &edge in &y_edges {
                    let delta = guide.position_mm - edge;
                    let dist = delta.abs();
                    if dist <= best_y_dist {
                        best_y_dist = dist;
                        best_dy = delta;
                        best_h_guide = Some(guide.id);
                    }
                }
            }
        }
    }

    (best_dx, best_dy, best_v_guide, best_h_guide)
}

const fn default_next_id() -> u64 {
    1
}

/// Dokumen utama editor cetak foto.
/// Urutan `layers`: indeks `0` paling bawah, indeks terakhir paling atas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub settings: DocumentSettings,
    #[serde(default)]
    pub cut_marks: CutMarksSettings,
    #[serde(default)]
    pub guides: Vec<GuideLine>,
    pub layers: Vec<Layer>,
    pub assets: HashMap<ImageAssetId, ImageAsset>,
    next_layer_id: u64,
    next_asset_id: u64,
    #[serde(default = "default_next_id")]
    next_guide_id: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            settings: DocumentSettings::default(),
            cut_marks: CutMarksSettings::default(),
            guides: Vec::new(),
            layers: Vec::new(),
            assets: HashMap::new(),
            next_layer_id: 1,
            next_asset_id: 1,
            next_guide_id: 1,
        }
    }
}

impl Document {
    /// Membuat dokumen baru yang sudah tervalidasi.
    pub fn new(mut settings: DocumentSettings) -> Result<Self, DocumentError> {
        settings.validate()?;
        if settings.name.trim().is_empty() {
            settings.name = "Tanpa Judul".to_owned();
        }
        Ok(Self {
            settings,
            cut_marks: CutMarksSettings::default(),
            guides: Vec::new(),
            layers: Vec::new(),
            assets: HashMap::new(),
            next_layer_id: 1,
            next_asset_id: 1,
            next_guide_id: 1,
        })
    }

    /// Membangun ulang `Document` dari komponen yang dimuat dari file proyek `.dmstudio`,
    /// sambil otomatis menyinkronkan penghitung ID unik berikutnya.
    pub fn from_loaded_parts(
        mut settings: DocumentSettings,
        cut_marks: CutMarksSettings,
        guides: Vec<GuideLine>,
        layers: Vec<Layer>,
        assets: HashMap<ImageAssetId, ImageAsset>,
    ) -> Result<Self, DocumentError> {
        settings.validate()?;
        if settings.name.trim().is_empty() {
            settings.name = "Proyek".to_owned();
        }
        let next_layer_id = layers.iter().map(|l| l.id.0).max().unwrap_or(0) + 1;
        let next_asset_id = assets.keys().map(|id| id.0).max().unwrap_or(0) + 1;
        let next_guide_id = guides.iter().map(|g| g.id.0).max().unwrap_or(0) + 1;
        Ok(Self {
            settings,
            cut_marks,
            guides,
            layers,
            assets,
            next_layer_id,
            next_asset_id,
            next_guide_id,
        })
    }

    /// Mengalokasikan `GuideId` baru yang unik.
    pub fn alloc_guide_id(&mut self) -> GuideId {
        let id = GuideId(self.next_guide_id);
        self.next_guide_id += 1;
        id
    }

    /// Mencari garis bantu berdasarkan ID.
    #[must_use]
    pub fn guide_by_id(&self, id: GuideId) -> Option<&GuideLine> {
        self.guides.iter().find(|g| g.id == id)
    }

    /// Mencari garis bantu secara mutable berdasarkan ID.
    pub fn guide_by_id_mut(&mut self, id: GuideId) -> Option<&mut GuideLine> {
        self.guides.iter_mut().find(|g| g.id == id)
    }

    /// Mengalokasikan `LayerId` baru yang unik.
    pub fn alloc_layer_id(&mut self) -> LayerId {
        let id = LayerId(self.next_layer_id);
        self.next_layer_id += 1;
        id
    }

    /// Mengalokasikan `ImageAssetId` baru yang unik.
    pub fn alloc_asset_id(&mut self) -> ImageAssetId {
        let id = ImageAssetId(self.next_asset_id);
        self.next_asset_id += 1;
        id
    }

    /// Mencari layer berdasarkan ID.
    #[must_use]
    pub fn layer_by_id(&self, id: LayerId) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    /// Mencari layer secara mutable berdasarkan ID.
    pub fn layer_by_id_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }

    /// Mencari indeks layer berdasarkan ID.
    #[must_use]
    pub fn layer_index(&self, id: LayerId) -> Option<usize> {
        self.layers.iter().position(|layer| layer.id == id)
    }

    /// Mengembalikan daftar `LayerId` secara berurutan dari `from` sampai `to` (inklusif),
    /// baik arah naik maupun turun, dengan `to` selalu berada di posisi terakhir agar
    /// menjadi layer aktif utama. Jika `only_visible` bernilai `true`, layer tersembunyi dilewati.
    #[must_use]
    pub fn layer_range_ids(&self, from: LayerId, to: LayerId, only_visible: bool) -> Vec<LayerId> {
        let Some(to_idx) = self.layer_index(to) else {
            return Vec::new();
        };
        let Some(from_idx) = self.layer_index(from) else {
            return if !only_visible || self.layers[to_idx].visible {
                vec![to]
            } else {
                Vec::new()
            };
        };

        if from_idx <= to_idx {
            self.layers[from_idx..=to_idx]
                .iter()
                .filter(|l| !only_visible || l.visible)
                .map(|l| l.id)
                .collect()
        } else {
            self.layers[to_idx..=from_idx]
                .iter()
                .rev()
                .filter(|l| !only_visible || l.visible)
                .map(|l| l.id)
                .collect()
        }
    }

    /// Mengembalikan aset gambar berdasarkan ID.
    #[must_use]
    pub fn asset_by_id(&self, id: ImageAssetId) -> Option<&ImageAsset> {
        self.assets.get(&id)
    }

    /// Mencari layer teratas yang terlihat pada koordinat `(x_mm, y_mm)`.
    #[must_use]
    pub fn hit_test_layer(&self, x_mm: f64, y_mm: f64) -> Option<LayerId> {
        self.layers
            .iter()
            .rev()
            .find(|layer| layer.visible && layer.contains_point_mm(x_mm, y_mm))
            .map(|layer| layer.id)
    }

    /// Mencari bingkai Placeholder teratas yang terlihat & tidak terkunci pada koordinat `(x_mm, y_mm)`.
    #[must_use]
    pub fn hit_test_placeholder(&self, x_mm: f64, y_mm: f64) -> Option<LayerId> {
        self.layers
            .iter()
            .rev()
            .find(|layer| {
                layer.visible
                    && !layer.locked
                    && layer.is_placeholder()
                    && layer.contains_point_mm(x_mm, y_mm)
            })
            .map(|layer| layer.id)
    }

    /// Mencari semua layer yang terlihat & tidak terkunci yang bersinggungan dengan
    /// persegi seleksi marquee `(min_x..max_x, min_y..max_y)` dalam milimeter.
    #[must_use]
    pub fn layers_intersecting_rect_mm(
        &self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
    ) -> Vec<LayerId> {
        let rx1 = min_x.min(max_x);
        let ry1 = min_y.min(max_y);
        let rx2 = min_x.max(max_x);
        let ry2 = min_y.max(max_y);

        self.layers
            .iter()
            .filter(|layer| {
                layer.visible
                    && !layer.locked
                    && layer.x_mm < rx2
                    && (layer.x_mm + layer.width_mm) > rx1
                    && layer.y_mm < ry2
                    && (layer.y_mm + layer.height_mm) > ry1
            })
            .map(|layer| layer.id)
            .collect()
    }

    /// Lebar kertas dalam milimeter.
    #[must_use]
    pub fn width_mm(&self) -> f64 {
        self.settings.width_mm
    }

    /// Tinggi kertas dalam milimeter.
    #[must_use]
    pub fn height_mm(&self) -> f64 {
        self.settings.height_mm
    }

    /// Ukuran penuh dokumen dalam piksel pada DPI saat ini.
    #[must_use]
    pub fn pixel_dimensions(&self) -> (u32, u32) {
        self.settings.pixel_dimensions()
    }

    /// Area cetak (di dalam batas margin) dalam milimeter.
    #[must_use]
    pub fn printable_area_mm(&self) -> RectMm {
        let m = self.settings.margins;
        RectMm {
            x: m.left,
            y: m.top,
            width: (self.settings.width_mm - m.left - m.right).max(0.0),
            height: (self.settings.height_mm - m.top - m.bottom).max(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_kertas_sesuai_spesifikasi() {
        assert_eq!(PaperPreset::A6.base_size_mm(), Some((105.0, 148.0)));
        assert_eq!(PaperPreset::A5.base_size_mm(), Some((148.0, 210.0)));
        assert_eq!(PaperPreset::A4.base_size_mm(), Some((210.0, 297.0)));
        assert_eq!(PaperPreset::A3.base_size_mm(), Some((297.0, 420.0)));
        assert_eq!(PaperPreset::A3Plus.base_size_mm(), Some((329.0, 483.0)));
        assert_eq!(PaperPreset::A2.base_size_mm(), Some((420.0, 594.0)));
        assert_eq!(PaperPreset::B5.base_size_mm(), Some((176.0, 250.0)));
        assert_eq!(PaperPreset::B4.base_size_mm(), Some((250.0, 353.0)));
        assert_eq!(PaperPreset::Letter.base_size_mm(), Some((215.9, 279.4)));
        assert_eq!(PaperPreset::Legal.base_size_mm(), Some((215.9, 355.6)));
        assert_eq!(PaperPreset::F4.base_size_mm(), Some((215.0, 330.0)));
        assert_eq!(PaperPreset::Tabloid.base_size_mm(), Some((279.4, 431.8)));
        assert_eq!(PaperPreset::Photo4R.base_size_mm(), Some((102.0, 152.0)));
        assert_eq!(
            PaperPreset::Photo10RJumbo.base_size_mm(),
            Some((254.0, 381.0))
        );
        assert_eq!(PaperPreset::Custom.base_size_mm(), None);
    }

    #[test]
    fn orientasi_lanskap_menukar_lebar_dan_tinggi() {
        let mut settings = DocumentSettings::from_preset(
            "Uji",
            PaperPreset::A4,
            Orientation::Portrait,
            MarginsMm::uniform(10.0),
            300,
        );
        assert_eq!(settings.width_mm, 210.0);
        assert_eq!(settings.height_mm, 297.0);

        settings.set_orientation(Orientation::Landscape);
        assert_eq!(settings.width_mm, 297.0);
        assert_eq!(settings.height_mm, 210.0);
    }

    #[test]
    fn validasi_menolak_margin_melebihi_kertas() {
        let settings = DocumentSettings::from_preset(
            "Margin Berlebih",
            PaperPreset::A5,
            Orientation::Portrait,
            MarginsMm::uniform(80.0),
            300,
        );
        let hasil = Document::new(settings);
        assert!(matches!(
            hasil,
            Err(DocumentError::MarginExceedsPaper { .. })
        ));
    }

    #[test]
    fn validasi_menolak_dpi_di_luar_batas() {
        let settings = DocumentSettings::from_preset(
            "DPI Salah",
            PaperPreset::A4,
            Orientation::Portrait,
            MarginsMm::uniform(5.0),
            50,
        );
        assert!(matches!(
            Document::new(settings),
            Err(DocumentError::InvalidDpi { value: 50 })
        ));
    }

    #[test]
    fn area_cetak_menghitung_margin_dengan_benar() {
        let settings = DocumentSettings::from_preset(
            "A4 Margin",
            PaperPreset::A4,
            Orientation::Portrait,
            MarginsMm {
                top: 10.0,
                right: 15.0,
                bottom: 20.0,
                left: 5.0,
            },
            300,
        );
        let doc = Document::new(settings).expect("pengaturan valid harus sukses");
        let area = doc.printable_area_mm();
        assert!((area.x - 5.0).abs() < 1e-9);
        assert!((area.y - 10.0).abs() < 1e-9);
        assert!((area.width - 190.0).abs() < 1e-9);
        assert!((area.height - 267.0).abs() < 1e-9);
    }

    #[test]
    fn seleksi_rentang_layer_mendukung_arah_maju_mundur_dan_filter_visibilitas() {
        let mut doc = Document::default();
        let ids: Vec<LayerId> = (1..=4)
            .map(|i| {
                let id = doc.alloc_layer_id();
                let layer = Layer {
                    id,
                    name: format!("Foto {i}"),
                    kind: LayerKind::Placeholder {
                        preset_label: "3x4".to_owned(),
                    },
                    visible: i != 3,
                    locked: false,
                    keep_aspect_ratio: true,
                    x_mm: 10.0 * f64::from(i),
                    y_mm: 10.0,
                    width_mm: 30.0,
                    height_mm: 40.0,
                    crop: CropRect::full(),
                    color: ColorAdjustments::neutral(),
                    rotation_quarter: 0,
                    flip_h: false,
                    flip_v: false,
                    polaroid: None,
                    label_color: LayerLabelColor::None,
                    style: LayerStyle::default(),
                };
                doc.layers.push(layer);
                id
            })
            .collect();

        // Arah maju (1 -> 4) di panel Layer (semua layer termasuk tersembunyi)
        assert_eq!(doc.layer_range_ids(ids[0], ids[3], false), ids);

        // Arah mundur (4 -> 1): urutan dibalik, target (ids[0]) tetap di akhir sebagai aktif utama
        assert_eq!(
            doc.layer_range_ids(ids[3], ids[0], false),
            vec![ids[3], ids[2], ids[1], ids[0]]
        );

        // Di kanvas (only_visible = true): layer tersembunyi (ids[2]) dilewati
        assert_eq!(
            doc.layer_range_ids(ids[0], ids[3], true),
            vec![ids[0], ids[1], ids[3]]
        );

        // Anchor tidak valid -> fallback ke layer target saja
        assert_eq!(
            doc.layer_range_ids(LayerId(999), ids[1], false),
            vec![ids[1]]
        );

        // Pemetaan modifier Ctrl & Shift
        assert_eq!(
            LayerSelectMode::from_modifiers(false, false),
            LayerSelectMode::Single
        );
        assert_eq!(
            LayerSelectMode::from_modifiers(true, false),
            LayerSelectMode::Toggle
        );
        assert_eq!(
            LayerSelectMode::from_modifiers(false, true),
            LayerSelectMode::Range
        );
        assert_eq!(
            LayerSelectMode::from_modifiers(true, true),
            LayerSelectMode::AdditiveRange
        );
    }

    #[test]
    fn magnetic_snap_ke_guideline_tepi_dan_tengah_akurat() {
        let guides = vec![
            GuideLine {
                id: GuideId(1),
                orientation: GuideOrientation::Vertical,
                position_mm: 50.0,
            },
            GuideLine {
                id: GuideId(2),
                orientation: GuideOrientation::Horizontal,
                position_mm: 100.0,
            },
        ];
        // Tepi kiri di 48.8 mm (selisih +1.2 mm <= 2.0 mm), tepi tengah Y di 101.0 mm (selisih -1.0 mm <= 2.0 mm)
        let (dx, dy, vg, hg) = snap_rect_to_guides_mm(48.8, 81.0, 30.0, 40.0, &guides, 2.0);
        assert!((dx - 1.2).abs() < 1e-9);
        assert!((dy + 1.0).abs() < 1e-9);
        assert_eq!(vg, Some(GuideId(1)));
        assert_eq!(hg, Some(GuideId(2)));

        // Di luar toleransi -> tidak menempel
        let (dx2, dy2, vg2, hg2) = snap_rect_to_guides_mm(10.0, 10.0, 20.0, 20.0, &guides, 2.0);
        assert_eq!(dx2, 0.0);
        assert_eq!(dy2, 0.0);
        assert_eq!(vg2, None);
        assert_eq!(hg2, None);
    }

    #[test]
    fn snap_guideline_ke_tengah_semua_ukuran_kertas_akurat() {
        // A4 Portrait (210 x 297 mm) -> tengah X = 105.0 mm, tengah Y = 148.5 mm (14.85 cm)
        let doc_a4 = Document::default();
        let (sy, ty) =
            snap_guide_position_mm(147.2, GuideOrientation::Horizontal, &doc_a4, 2.5, 1.2);
        assert!((sy - 148.5).abs() < 1e-9);
        assert_eq!(ty, GuideSnapTarget::PaperCenter);

        let (sx, tx) = snap_guide_position_mm(106.4, GuideOrientation::Vertical, &doc_a4, 2.5, 1.2);
        assert!((sx - 105.0).abs() < 1e-9);
        assert_eq!(tx, GuideSnapTarget::PaperCenter);

        // F4 / Folio (215 x 330 mm) -> tengah X = 107.5 mm, tengah Y = 165.0 mm
        let mut settings_f4 = DocumentSettings::default();
        settings_f4.apply_preset(PaperPreset::F4);
        let doc_f4 = Document::new(settings_f4).expect("dokumen F4 valid");
        let (f4_y, f4_ty) =
            snap_guide_position_mm(163.8, GuideOrientation::Horizontal, &doc_f4, 2.5, 1.2);
        assert!((f4_y - 165.0).abs() < 1e-9);
        assert_eq!(f4_ty, GuideSnapTarget::PaperCenter);

        // Kertas Kustom (123 x 456 mm) -> tengah X = 61.5 mm, tengah Y = 228.0 mm
        let settings_custom = DocumentSettings {
            preset: PaperPreset::Custom,
            width_mm: 123.0,
            height_mm: 456.0,
            ..Default::default()
        };
        let doc_custom = Document::new(settings_custom).expect("dokumen kustom valid");
        let (cx, ctx) =
            snap_guide_position_mm(60.5, GuideOrientation::Vertical, &doc_custom, 2.5, 1.2);
        assert!((cx - 61.5).abs() < 1e-9);
        assert_eq!(ctx, GuideSnapTarget::PaperCenter);
    }
}
