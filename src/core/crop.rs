//! Logika crop non-destruktif dan preset ukuran cetak foto (Pas Foto & 2R–10R Jumbo).
//! Modul ini tidak boleh bergantung pada `egui`.

use serde::{Deserialize, Serialize};

use crate::core::document::MIN_LAYER_MM;

/// Batas minimum ukuran ter-normalisasi satu sisi crop (2% dari sisi foto).
pub const MIN_CROP_NORM: f64 = 0.02;

/// Area potong ter-normalisasi terhadap foto asli (`0.0..=1.0`).
/// Foto asli tidak pernah diubah; `CropRect::full()` berarti utuh tanpa potongan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl CropRect {
    /// Area utuh (tanpa crop).
    #[must_use]
    pub const fn full() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }

    /// Mengecek apakah area crop masih utuh (tidak terpotong).
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.x.abs() < 1e-6
            && self.y.abs() < 1e-6
            && (self.width - 1.0).abs() < 1e-6
            && (self.height - 1.0).abs() < 1e-6
    }

    /// Mengecek apakah nilai koordinat valid di dalam `[0.0, 1.0]`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.x >= -1e-6
            && self.y >= -1e-6
            && self.width >= MIN_CROP_NORM - 1e-6
            && self.height >= MIN_CROP_NORM - 1e-6
            && (self.x + self.width) <= 1.0 + 1e-6
            && (self.y + self.height) <= 1.0 + 1e-6
    }

    /// Menjepit koordinat agar selalu aman berada di dalam `[0.0, 1.0]`.
    #[must_use]
    pub fn clamped(self) -> Self {
        let width = self.width.clamp(MIN_CROP_NORM, 1.0);
        let height = self.height.clamp(MIN_CROP_NORM, 1.0);
        let x = self.x.clamp(0.0, (1.0 - width).max(0.0));
        let y = self.y.clamp(0.0, (1.0 - height).max(0.0));
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

impl Default for CropRect {
    fn default() -> Self {
        Self::full()
    }
}

/// Preset rasio dan ukuran cetak foto untuk Alat Crop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CropPreset {
    #[default]
    Free,
    Original,
    PasFoto2x3,
    PasFoto3x4,
    PasFoto4x6,
    R2,
    R3,
    R4,
    R5,
    R6,
    R8,
    R8Jumbo,
    R10,
    R10Jumbo,
}

impl CropPreset {
    /// Daftar preset umum (Bebas & Asli).
    #[must_use]
    pub const fn general_presets() -> &'static [Self] {
        &[Self::Free, Self::Original]
    }

    /// Daftar preset Pas Foto.
    #[must_use]
    pub const fn pas_foto_presets() -> &'static [Self] {
        &[Self::PasFoto2x3, Self::PasFoto3x4, Self::PasFoto4x6]
    }

    /// Daftar preset cetak foto Seri R (2R hingga 10R Jumbo).
    #[must_use]
    pub const fn r_series_presets() -> &'static [Self] {
        &[
            Self::R2,
            Self::R3,
            Self::R4,
            Self::R5,
            Self::R6,
            Self::R8,
            Self::R8Jumbo,
            Self::R10,
            Self::R10Jumbo,
        ]
    }

    /// Label singkat untuk tombol pilihan cepat (sesuai bahasa aktif).
    #[must_use]
    pub fn short_label(self) -> String {
        use crate::core::i18n::tr;
        match self {
            Self::Free => tr("crop.short.free"),
            Self::Original => tr("crop.short.original"),
            Self::PasFoto2x3 => "2×3 cm".to_owned(),
            Self::PasFoto3x4 => "3×4 cm".to_owned(),
            Self::PasFoto4x6 => "4×6 cm".to_owned(),
            Self::R2 => "2R".to_owned(),
            Self::R3 => "3R".to_owned(),
            Self::R4 => "4R".to_owned(),
            Self::R5 => "5R".to_owned(),
            Self::R6 => "6R".to_owned(),
            Self::R8 => "8R".to_owned(),
            Self::R8Jumbo => "8R Jumbo".to_owned(),
            Self::R10 => "10R".to_owned(),
            Self::R10Jumbo => "10R Jumbo".to_owned(),
        }
    }

    /// Label lengkap beserta ukuran cetak standar (mm) dalam orientasi potret (sesuai bahasa aktif).
    #[must_use]
    pub fn detailed_label(self) -> String {
        use crate::core::i18n::tr;
        match self {
            Self::Free => tr("crop.preset.free"),
            Self::Original => tr("crop.preset.original"),
            Self::PasFoto2x3 => format!("{} 2×3 cm (20 × 30 mm)", tr("crop.preset.id_prefix")),
            Self::PasFoto3x4 => format!("{} 3×4 cm (30 × 40 mm)", tr("crop.preset.id_prefix")),
            Self::PasFoto4x6 => format!("{} 4×6 cm (40 × 60 mm)", tr("crop.preset.id_prefix")),
            Self::R2 => "2R (60 × 90 mm)".to_owned(),
            Self::R3 => "3R (89 × 127 mm)".to_owned(),
            Self::R4 => "4R (102 × 152 mm)".to_owned(),
            Self::R5 => "5R (127 × 178 mm)".to_owned(),
            Self::R6 => "6R (152 × 203 mm)".to_owned(),
            Self::R8 => "8R (203 × 254 mm)".to_owned(),
            Self::R8Jumbo => "8R Jumbo (203 × 305 mm)".to_owned(),
            Self::R10 => "10R (254 × 305 mm)".to_owned(),
            Self::R10Jumbo => "10R Jumbo (254 × 381 mm)".to_owned(),
        }
    }

    /// Ukuran fisik standar dalam milimeter (orientasi potret: lebar <= tinggi).
    #[must_use]
    pub const fn base_size_mm(self) -> Option<(f64, f64)> {
        match self {
            Self::Free | Self::Original => None,
            Self::PasFoto2x3 => Some((20.0, 30.0)),
            Self::PasFoto3x4 => Some((30.0, 40.0)),
            Self::PasFoto4x6 => Some((40.0, 60.0)),
            Self::R2 => Some((60.0, 90.0)),
            Self::R3 => Some((89.0, 127.0)),
            Self::R4 => Some((102.0, 152.0)),
            Self::R5 => Some((127.0, 178.0)),
            Self::R6 => Some((152.0, 203.0)),
            Self::R8 => Some((203.0, 254.0)),
            Self::R8Jumbo => Some((203.0, 305.0)),
            Self::R10 => Some((254.0, 305.0)),
            Self::R10Jumbo => Some((254.0, 381.0)),
        }
    }

    /// Ukuran fisik dalam milimeter setelah mempertimbangkan orientasi (`landscape`).
    #[must_use]
    pub const fn size_mm(self, landscape: bool) -> Option<(f64, f64)> {
        match self.base_size_mm() {
            Some((w, h)) if landscape => Some((h, w)),
            Some((w, h)) => Some((w, h)),
            None => None,
        }
    }

    /// Rasio aspek fisik target (`lebar / tinggi`).
    /// Mengembalikan `None` untuk `Free`.
    #[must_use]
    pub fn target_aspect_ratio(self, landscape: bool, original_aspect: f64) -> Option<f64> {
        match self {
            Self::Free => None,
            Self::Original => {
                let safe = if original_aspect.is_finite() && original_aspect > 1e-6 {
                    original_aspect
                } else {
                    1.0
                };
                Some(if landscape { 1.0 / safe } else { safe })
            }
            _ => self.size_mm(landscape).map(|(w, h)| w / h),
        }
    }
}

/// Menghitung persegi foto penuh asli `(full_x, full_y, full_w, full_h)` dalam mm di kertas,
/// dari posisi/ukuran layer saat ini dan `crop` aktifnya.
#[must_use]
pub fn full_image_rect_mm(
    layer_x_mm: f64,
    layer_y_mm: f64,
    layer_w_mm: f64,
    layer_h_mm: f64,
    crop: CropRect,
) -> (f64, f64, f64, f64) {
    let safe_crop = crop.clamped();
    let full_w = (layer_w_mm / safe_crop.width).max(MIN_LAYER_MM);
    let full_h = (layer_h_mm / safe_crop.height).max(MIN_LAYER_MM);
    let full_x = layer_x_mm - safe_crop.x * full_w;
    let full_y = layer_y_mm - safe_crop.y * full_h;
    (full_x, full_y, full_w, full_h)
}

/// Menghitung `CropRect` terbesar yang sesuai dengan `target_aspect` (rasio fisik lebar/tinggi)
/// dipusatkan di sekitar `around` (atau di tengah foto penuh jika melebihi batas).
#[must_use]
pub fn fit_crop_rect_to_aspect(
    orig_w_px: u32,
    orig_h_px: u32,
    target_aspect: f64,
    around: CropRect,
) -> CropRect {
    let orig_aspect = f64::from(orig_w_px.max(1)) / f64::from(orig_h_px.max(1));
    if !target_aspect.is_finite() || target_aspect <= 1e-6 {
        return around.clamped();
    }

    // Di ruang normalisasi (0..1, 0..1), norm_w / norm_h = target_aspect / orig_aspect
    let norm_ratio = target_aspect / orig_aspect;
    let safe = around.clamped();
    let cx = safe.x + safe.width / 2.0;
    let cy = safe.y + safe.height / 2.0;

    // Coba jaga luasan kotak crop mendekati kotak sebelumnya, lalu jepit agar muat di 0..1
    let mut norm_w = safe.width;
    let mut norm_h = norm_w / norm_ratio;

    if norm_h > safe.height {
        norm_h = safe.height;
        norm_w = norm_h * norm_ratio;
    }

    // Jika terlalu kecil atau awalnya full, perluas maksimal di dalam 0..1
    if safe.is_full() {
        if norm_ratio >= 1.0 {
            norm_w = 1.0;
            norm_h = (1.0 / norm_ratio).clamp(MIN_CROP_NORM, 1.0);
        } else {
            norm_h = 1.0;
            norm_w = norm_ratio.clamp(MIN_CROP_NORM, 1.0);
        }
    }

    // Pastikan tetap berada di dalam 0..1 sambil menjaga rasio
    if norm_w > 1.0 {
        norm_w = 1.0;
        norm_h = norm_w / norm_ratio;
    }
    if norm_h > 1.0 {
        norm_h = 1.0;
        norm_w = norm_h * norm_ratio;
    }
    if norm_w < MIN_CROP_NORM {
        norm_w = MIN_CROP_NORM;
        norm_h = (norm_w / norm_ratio).min(1.0);
    }
    if norm_h < MIN_CROP_NORM {
        norm_h = MIN_CROP_NORM;
        norm_w = (norm_h * norm_ratio).min(1.0);
    }

    let x = (cx - norm_w / 2.0).clamp(0.0, (1.0 - norm_w).max(0.0));
    let y = (cy - norm_h / 2.0).clamp(0.0, (1.0 - norm_h).max(0.0));

    CropRect {
        x,
        y,
        width: norm_w,
        height: norm_h,
    }
}

/// Menghitung `CropRect` otomatis proporsional (mode Cover/Fill, terpusat) agar foto
/// ukuran `(img_w_px, img_h_px)` mengisi penuh bingkai placeholder `(slot_w_mm, slot_h_mm)`
/// tanpa gepeng/distorsi.
#[must_use]
pub fn compute_cover_crop_rect(
    img_w_px: u32,
    img_h_px: u32,
    slot_w_mm: f64,
    slot_h_mm: f64,
) -> CropRect {
    let target_aspect = slot_w_mm.max(MIN_LAYER_MM) / slot_h_mm.max(MIN_LAYER_MM);
    fit_crop_rect_to_aspect(img_w_px, img_h_px, target_aspect, CropRect::full())
}

/// Menghitung posisi & ukuran layer akhir `(x_mm, y_mm, width_mm, height_mm)` setelah crop diterapkan.
/// - Jika `preset_size_mm` bernilai `Some((pw, ph))` (pengguna mencentang "Sesuaikan ukuran cetak"),
///   ukuran layer langsung menjadi `(pw, ph)` dan dipusatkan pada pusat area crop baru.
/// - Jika `None`, posisi & ukuran mengikuti tepat persegi crop di atas foto penuh.
#[must_use]
pub fn compute_cropped_layer_rect_mm(
    full_rect_mm: (f64, f64, f64, f64),
    new_crop: CropRect,
    preset_size_mm: Option<(f64, f64)>,
) -> (f64, f64, f64, f64) {
    let (fx, fy, fw, fh) = full_rect_mm;
    let c = new_crop.clamped();
    let crop_x = fx + c.x * fw;
    let crop_y = fy + c.y * fh;
    let crop_w = (c.width * fw).max(MIN_LAYER_MM);
    let crop_h = (c.height * fh).max(MIN_LAYER_MM);

    if let Some((target_w, target_h)) = preset_size_mm {
        let cx = crop_x + crop_w / 2.0;
        let cy = crop_y + crop_h / 2.0;
        let final_w = target_w.max(MIN_LAYER_MM);
        let final_h = target_h.max(MIN_LAYER_MM);
        (cx - final_w / 2.0, cy - final_h / 2.0, final_w, final_h)
    } else {
        (crop_x, crop_y, crop_w, crop_h)
    }
}

/// Menghitung posisi & ukuran layer saat crop di-reset ke foto utuh (`CropRect::full()`),
/// mempertahankan pusat layer dan menyesuaikan rasio sesuai dimensi asli gambar.
#[must_use]
pub fn compute_reset_crop_rect_mm(
    layer_x_mm: f64,
    layer_y_mm: f64,
    layer_w_mm: f64,
    layer_h_mm: f64,
    current_crop: CropRect,
    orig_w_px: u32,
    orig_h_px: u32,
) -> (f64, f64, f64, f64) {
    let (fx, fy, fw, fh) =
        full_image_rect_mm(layer_x_mm, layer_y_mm, layer_w_mm, layer_h_mm, current_crop);
    let orig_aspect = f64::from(orig_w_px.max(1)) / f64::from(orig_h_px.max(1));
    // Pastikan rasio akhir sesuai foto asli dengan menjaga lebar penuh & pusat.
    let cx = fx + fw / 2.0;
    let cy = fy + fh / 2.0;
    let final_w = fw.max(MIN_LAYER_MM);
    let final_h = (final_w / orig_aspect).max(MIN_LAYER_MM);
    (cx - final_w / 2.0, cy - final_h / 2.0, final_w, final_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_preset_pas_foto_dan_seri_r_hingga_10r_jumbo_sesuai() {
        assert_eq!(CropPreset::PasFoto2x3.base_size_mm(), Some((20.0, 30.0)));
        assert_eq!(CropPreset::PasFoto3x4.base_size_mm(), Some((30.0, 40.0)));
        assert_eq!(CropPreset::PasFoto4x6.base_size_mm(), Some((40.0, 60.0)));
        assert_eq!(CropPreset::R2.base_size_mm(), Some((60.0, 90.0)));
        assert_eq!(CropPreset::R3.base_size_mm(), Some((89.0, 127.0)));
        assert_eq!(CropPreset::R4.base_size_mm(), Some((102.0, 152.0)));
        assert_eq!(CropPreset::R5.base_size_mm(), Some((127.0, 178.0)));
        assert_eq!(CropPreset::R6.base_size_mm(), Some((152.0, 203.0)));
        assert_eq!(CropPreset::R8.base_size_mm(), Some((203.0, 254.0)));
        assert_eq!(CropPreset::R8Jumbo.base_size_mm(), Some((203.0, 305.0)));
        assert_eq!(CropPreset::R10.base_size_mm(), Some((254.0, 305.0)));
        assert_eq!(CropPreset::R10Jumbo.base_size_mm(), Some((254.0, 381.0)));

        // Orientasi lanskap menukar lebar dan tinggi
        assert_eq!(CropPreset::R10Jumbo.size_mm(true), Some((381.0, 254.0)));
        assert_eq!(CropPreset::PasFoto3x4.size_mm(true), Some((40.0, 30.0)));
    }

    #[test]
    fn crop_rasio_3x4_pada_foto_persegi_menghasilkan_rasio_tepat() {
        // Foto asli 1000 x 1000 (rasio 1:1), target pas foto 3x4 (rasio 0.75)
        let crop = fit_crop_rect_to_aspect(1000, 1000, 0.75, CropRect::full());
        assert!((crop.height - 1.0).abs() < 1e-6);
        assert!((crop.width - 0.75).abs() < 1e-6);
        assert!((crop.x - 0.125).abs() < 1e-6);
        assert!(crop.y.abs() < 1e-6);
        assert!(crop.is_valid());
    }

    #[test]
    fn terapkan_crop_dengan_ukuran_cetak_preset_langsung_menjadi_30x40_mm() {
        let full = (10.0, 20.0, 80.0, 100.0);
        let crop = CropRect {
            x: 0.1,
            y: 0.1,
            width: 0.6,
            height: 0.6,
        };
        let (x, y, w, h) = compute_cropped_layer_rect_mm(full, crop, Some((30.0, 40.0)));
        assert!((w - 30.0).abs() < 1e-6);
        assert!((h - 40.0).abs() < 1e-6);
        // Pusat area crop di x = 10 + (0.1 + 0.3)*80 = 42, y = 20 + (0.1 + 0.3)*100 = 60
        assert!((x - (42.0 - 15.0)).abs() < 1e-6);
        assert!((y - (60.0 - 20.0)).abs() < 1e-6);
    }

    #[test]
    fn full_image_rect_bolak_balik_akurat() {
        let full = (15.0, 25.0, 100.0, 150.0);
        let crop = CropRect {
            x: 0.2,
            y: 0.1,
            width: 0.5,
            height: 0.6,
        };
        let (lx, ly, lw, lh) = compute_cropped_layer_rect_mm(full, crop, None);
        let (rx, ry, rw, rh) = full_image_rect_mm(lx, ly, lw, lh, crop);
        assert!((rx - full.0).abs() < 1e-6);
        assert!((ry - full.1).abs() < 1e-6);
        assert!((rw - full.2).abs() < 1e-6);
        assert!((rh - full.3).abs() < 1e-6);
    }

    #[test]
    fn cover_crop_placeholder_menjaga_rasio_proporsional_tanpa_gepeng() {
        // Foto lanskap 1600x900 masuk ke slot pas foto 3x4 cm (30x40 mm, rasio 0.75)
        let crop = compute_cover_crop_rect(1600, 900, 30.0, 40.0);
        let cropped_w_px = crop.width * 1600.0;
        let cropped_h_px = crop.height * 900.0;
        let actual_ratio = cropped_w_px / cropped_h_px;
        assert!((actual_ratio - 0.75).abs() < 1e-4);
        assert!((crop.x + crop.width / 2.0 - 0.5).abs() < 1e-4);
        assert!((crop.height - 1.0).abs() < 1e-4);
    }
}
