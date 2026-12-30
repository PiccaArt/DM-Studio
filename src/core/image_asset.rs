//! Pengelolaan aset gambar asli dan preview diperkecil (bebas dari `egui`).
//! Foto asli tidak pernah dimodifikasi.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::core::color::ColorAdjustments;
use crate::core::crop::CropRect;
use crate::core::document::RectMm;
use crate::core::units::px_to_mm;

/// Batas maksimum sisi terpanjang (piksel) untuk gambar preview di kanvas.
pub const MAX_PREVIEW_SIDE_PX: u32 = 1024;

/// Ekstensi file gambar yang didukung untuk impor, drag & drop, dan clipboard File Explorer.
pub const SUPPORTED_IMAGE_EXTENSIONS: &[&str] =
    &["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff"];

/// Identitas unik untuk setiap aset gambar dalam dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageAssetId(pub u64);

/// Sumber asli gambar: file dari disk atau PNG tertanam (misalnya hasil tempel clipboard).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageOrigin {
    /// Merujuk ke file foto asli di disk (file asli tidak pernah diubah).
    FilePath(PathBuf),
    /// Data PNG penuh hasil tempel clipboard, ikut disimpan di file proyek.
    EmbeddedPng(Arc<Vec<u8>>),
}

/// Gambar RGBA8 yang sudah diperkecil untuk tampilan preview ringan di kanvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

/// Aset gambar yang tersimpan di dalam dokumen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageAsset {
    pub id: ImageAssetId,
    pub origin: ImageOrigin,
    pub original_width_px: u32,
    pub original_height_px: u32,
    /// Potongan non-destruktif bawaan aset (diatur lewat Editor Aset di Panel Foto).
    #[serde(default)]
    pub default_crop: CropRect,
    /// Penyesuaian warna non-destruktif bawaan aset (diatur lewat Editor Aset di Panel Foto).
    #[serde(default)]
    pub default_color: ColorAdjustments,
    #[serde(skip)]
    pub preview: Option<PreviewImage>,
}

impl ImageAsset {
    /// Nama tampil ramah pengguna untuk kartu Panel Foto & Aset.
    #[must_use]
    pub fn display_name(&self) -> String {
        use crate::core::i18n::tr;
        match &self.origin {
            ImageOrigin::FilePath(path) => path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.trim().is_empty())
                .map_or_else(
                    || format!("{} #{}", tr("layer.default.photo"), self.id.0),
                    str::to_owned,
                ),
            ImageOrigin::EmbeddedPng(_) => {
                format!("{} #{}", tr("layer.default.clipboard"), self.id.0)
            }
        }
    }
}

/// Hasil pemuatan satu gambar dari thread latar belakang, siap dijadikan layer.
#[derive(Debug, Clone)]
pub struct LoadedImageData {
    pub suggested_name: String,
    pub origin: ImageOrigin,
    pub original_width_px: u32,
    pub original_height_px: u32,
    pub preview: PreviewImage,
}

/// Mengecek apakah path file memiliki ekstensi gambar yang didukung.
#[must_use]
pub fn is_supported_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_IMAGE_EXTENSIONS.contains(&lower.as_str())
}

/// Membuat gambar preview diperkecil (maks. `MAX_PREVIEW_SIDE_PX` pada sisi terpanjang).
#[must_use]
pub fn build_preview_rgba(img: &DynamicImage) -> PreviewImage {
    let orig_w = img.width().max(1);
    let orig_h = img.height().max(1);

    let preview_rgba = if orig_w > MAX_PREVIEW_SIDE_PX || orig_h > MAX_PREVIEW_SIDE_PX {
        img.resize(
            MAX_PREVIEW_SIDE_PX,
            MAX_PREVIEW_SIDE_PX,
            FilterType::Triangle,
        )
        .to_rgba8()
    } else {
        img.to_rgba8()
    };

    PreviewImage {
        width: preview_rgba.width(),
        height: preview_rgba.height(),
        rgba: Arc::new(preview_rgba.into_raw()),
    }
}

/// Membaca file gambar dari disk tanpa mengubah file asli, lalu membuat preview diperkecil.
pub fn load_image_from_file(path: &Path) -> Result<LoadedImageData, String> {
    if !path.is_file() {
        return Err(format!("File tidak ditemukan: {}", path.display()));
    }
    if !is_supported_image_path(path) {
        return Err(format!(
            "Format file tidak didukung: {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("tidak dikenal")
        ));
    }

    let reader = image::ImageReader::open(path)
        .map_err(|err| format!("Gagal membuka \"{}\": {err}", path.display()))?
        .with_guessed_format()
        .map_err(|err| format!("Gagal mengenali format \"{}\": {err}", path.display()))?;

    let decoded = reader
        .decode()
        .map_err(|err| format!("Gagal membaca gambar \"{}\": {err}", path.display()))?;

    let original_width_px = decoded.width();
    let original_height_px = decoded.height();
    if original_width_px == 0 || original_height_px == 0 {
        return Err(format!("Ukuran gambar kosong: {}", path.display()));
    }

    let preview = build_preview_rgba(&decoded);
    let suggested_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Foto")
        .to_owned();

    Ok(LoadedImageData {
        suggested_name,
        origin: ImageOrigin::FilePath(path.to_path_buf()),
        original_width_px,
        original_height_px,
        preview,
    })
}

/// Mengonversi piksel RGBA8 dari clipboard menjadi aset tertanam PNG + preview diperkecil.
pub fn load_image_from_rgba_bytes(
    width: usize,
    height: usize,
    rgba_bytes: Vec<u8>,
    suggested_name: String,
) -> Result<LoadedImageData, String> {
    let w_u32 =
        u32::try_from(width).map_err(|_| "Lebar gambar clipboard terlalu besar.".to_owned())?;
    let h_u32 =
        u32::try_from(height).map_err(|_| "Tinggi gambar clipboard terlalu besar.".to_owned())?;
    if w_u32 == 0 || h_u32 == 0 {
        return Err("Gambar clipboard berukuran kosong.".to_owned());
    }

    let rgba_img = RgbaImage::from_raw(w_u32, h_u32, rgba_bytes)
        .ok_or_else(|| "Data piksel gambar dari clipboard tidak valid.".to_owned())?;

    let dynamic = DynamicImage::ImageRgba8(rgba_img);
    let preview = build_preview_rgba(&dynamic);

    // Simpan salinan penuh sebagai PNG tertanam agar ikut tersimpan di file proyek.
    let mut png_bytes = Vec::new();
    dynamic
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|err| format!("Gagal menyimpan data gambar clipboard: {err}"))?;

    Ok(LoadedImageData {
        suggested_name,
        origin: ImageOrigin::EmbeddedPng(Arc::new(png_bytes)),
        original_width_px: w_u32,
        original_height_px: h_u32,
        preview,
    })
}

/// Menghitung posisi dan ukuran awal `(x_mm, y_mm, width_mm, height_mm)` untuk foto baru:
/// - Ukuran awal dihitung dari piksel ÷ DPI dokumen.
/// - Jika melebihi area cetak (di dalam margin), otomatis diperkecil proporsional agar muat.
/// - Jika `anchor_center_mm` diberikan (misalnya titik drop), layer dipusatkan di titik itu
///   (tetap dijaga dalam batas kertas); jika `None`, dipusatkan tepat di tengah kertas.
#[must_use]
pub fn compute_initial_layer_rect_mm(
    img_w_px: u32,
    img_h_px: u32,
    doc_width_mm: f64,
    doc_height_mm: f64,
    printable_area: RectMm,
    dpi: u32,
    anchor_center_mm: Option<(f64, f64)>,
) -> (f64, f64, f64, f64) {
    let natural_w = px_to_mm(f64::from(img_w_px.max(1)), dpi).max(5.0);
    let natural_h = px_to_mm(f64::from(img_h_px.max(1)), dpi).max(5.0);

    let max_w = if printable_area.width > 5.0 {
        printable_area.width
    } else {
        doc_width_mm.max(10.0)
    };
    let max_h = if printable_area.height > 5.0 {
        printable_area.height
    } else {
        doc_height_mm.max(10.0)
    };

    let scale = (max_w / natural_w).min(max_h / natural_h).min(1.0);
    let final_w = (natural_w * scale).max(5.0);
    let final_h = (natural_h * scale).max(5.0);

    let (cx, cy) = match anchor_center_mm {
        Some((ax, ay)) if ax >= 0.0 && ax <= doc_width_mm && ay >= 0.0 && ay <= doc_height_mm => {
            (ax, ay)
        }
        _ => (doc_width_mm / 2.0, doc_height_mm / 2.0),
    };

    let mut x = cx - final_w / 2.0;
    let mut y = cy - final_h / 2.0;

    // Jika memakai titik drop, jaga agar layer tidak keluar jauh dari kertas.
    if anchor_center_mm.is_some() {
        let max_x = (doc_width_mm - final_w).max(0.0);
        let max_y = (doc_height_mm - final_h).max(0.0);
        x = x.clamp(0.0, max_x);
        y = y.clamp(0.0, max_y);
    }

    (x, y, final_w, final_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ekstensi_gambar_dikenali_tanpa_peka_huruf_besar() {
        assert!(is_supported_image_path(Path::new("foto.JPG")));
        assert!(is_supported_image_path(Path::new("scan.png")));
        assert!(is_supported_image_path(Path::new("wa.webp")));
        assert!(!is_supported_image_path(Path::new("dokumen.pdf")));
        assert!(!is_supported_image_path(Path::new("catatan.txt")));
    }

    #[test]
    fn foto_kecil_tetap_ukuran_asli_di_tengah_kertas() {
        // 600 x 900 px pada 300 DPI = 50.8 x 76.2 mm (muat di A4 210x297 mm)
        let area = RectMm {
            x: 5.0,
            y: 5.0,
            width: 200.0,
            height: 287.0,
        };
        let (x, y, w, h) = compute_initial_layer_rect_mm(600, 900, 210.0, 297.0, area, 300, None);
        assert!((w - 50.8).abs() < 1e-6);
        assert!((h - 76.2).abs() < 1e-6);
        assert!((x - (210.0 - 50.8) / 2.0).abs() < 1e-6);
        assert!((y - (297.0 - 76.2) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn foto_besar_diperkecil_proporsional_agar_muat_di_margin() {
        // 6000 x 3000 px (rasio 2:1) pada 300 DPI = 508 x 254 mm -> harus muat di lebar 200 mm
        let area = RectMm {
            x: 5.0,
            y: 5.0,
            width: 200.0,
            height: 287.0,
        };
        let (x, y, w, h) = compute_initial_layer_rect_mm(6000, 3000, 210.0, 297.0, area, 300, None);
        assert!((w - 200.0).abs() < 1e-6);
        assert!((h - 100.0).abs() < 1e-6);
        assert!((x - 5.0).abs() < 1e-6);
        assert!((y - (297.0 - 100.0) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn preview_mengecilkan_gambar_besar_tanpa_mengubah_rasio() {
        let besar = DynamicImage::new_rgba8(2048, 1024);
        let preview = build_preview_rgba(&besar);
        assert_eq!(preview.width, MAX_PREVIEW_SIDE_PX);
        assert_eq!(preview.height, MAX_PREVIEW_SIDE_PX / 2);
    }
}
