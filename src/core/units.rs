//! Konversi satuan antara milimeter (mm) dan piksel (px) berdasarkan DPI.

/// Jumlah milimeter dalam satu inci.
pub const MM_PER_INCH: f64 = 25.4;

/// Jumlah point tipografi dalam satu inci (standar cetak 72 pt = 1 inci).
pub const PT_PER_INCH: f64 = 72.0;

/// Resolusi cetak bawaan (300 DPI).
pub const DEFAULT_DPI: u32 = 300;

/// Batas minimum DPI yang didukung.
pub const MIN_DPI: u32 = 72;

/// Batas maksimum DPI yang didukung.
pub const MAX_DPI: u32 = 1200;

/// Mengonversi ukuran milimeter menjadi piksel dalam bentuk pecahan (`f64`).
/// Rumus: `piksel = mm / 25.4 * dpi`.
#[must_use]
pub fn mm_to_px_f64(mm: f64, dpi: u32) -> f64 {
    if !mm.is_finite() || dpi == 0 {
        return 0.0;
    }
    mm / MM_PER_INCH * f64::from(dpi)
}

/// Mengonversi ukuran milimeter menjadi piksel bulat terdekat (`u32`).
/// Nilai negatif atau tidak valid akan dikembalikan sebagai `0`.
#[must_use]
pub fn mm_to_px_rounded(mm: f64, dpi: u32) -> u32 {
    let px = mm_to_px_f64(mm, dpi);
    if !px.is_finite() || px <= 0.0 {
        return 0;
    }
    let rounded = px.round();
    if rounded >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        rounded as u32
    }
}

/// Mengonversi ukuran piksel menjadi milimeter (`f64`).
/// Rumus: `mm = piksel / dpi * 25.4`.
#[must_use]
pub fn px_to_mm(px: f64, dpi: u32) -> f64 {
    if !px.is_finite() || dpi == 0 {
        return 0.0;
    }
    px / f64::from(dpi) * MM_PER_INCH
}

/// Mengonversi ukuran huruf tipografi (`pt`) menjadi milimeter (`mm`).
/// Rumus: `mm = pt / 72.0 * 25.4`.
#[must_use]
pub fn pt_to_mm(pt: f64) -> f64 {
    if !pt.is_finite() || pt <= 0.0 {
        return 0.0;
    }
    pt / PT_PER_INCH * MM_PER_INCH
}

/// Mengonversi milimeter (`mm`) menjadi point PDF/tipografi (`pt`).
/// Rumus: `pt = mm / 25.4 * 72.0`.
#[must_use]
pub fn mm_to_pt(mm: f64) -> f64 {
    if !mm.is_finite() {
        return 0.0;
    }
    mm / MM_PER_INCH * PT_PER_INCH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satu_inci_sama_dengan_dpi_piksel() {
        let px = mm_to_px_f64(25.4, 300);
        assert!((px - 300.0).abs() < 1e-9);
        assert_eq!(mm_to_px_rounded(25.4, 300), 300);
    }

    #[test]
    fn ukuran_kertas_a4_pada_300_dpi() {
        // A4 = 210 x 297 mm -> 2480 x 3508 px pada 300 DPI
        assert_eq!(mm_to_px_rounded(210.0, 300), 2480);
        assert_eq!(mm_to_px_rounded(297.0, 300), 3508);
    }

    #[test]
    fn ukuran_kertas_letter_pada_300_dpi() {
        // Letter = 215.9 x 279.4 mm (8.5 x 11 inci) -> 2550 x 3300 px pada 300 DPI
        assert_eq!(mm_to_px_rounded(215.9, 300), 2550);
        assert_eq!(mm_to_px_rounded(279.4, 300), 3300);
    }

    #[test]
    fn konversi_bolak_balik_mm_dan_piksel() {
        let asli_mm = 148.0;
        let px = mm_to_px_f64(asli_mm, 300);
        let kembali_mm = px_to_mm(px, 300);
        assert!((kembali_mm - asli_mm).abs() < 1e-9);
    }

    #[test]
    fn nilai_nol_negatif_atau_dpi_nol_aman() {
        assert_eq!(mm_to_px_rounded(0.0, 300), 0);
        assert_eq!(mm_to_px_rounded(-10.0, 300), 0);
        assert_eq!(mm_to_px_rounded(100.0, 0), 0);
        assert_eq!(px_to_mm(100.0, 0), 0.0);
        assert_eq!(mm_to_px_rounded(f64::NAN, 300), 0);
    }

    #[test]
    fn tujuh_puluh_dua_pt_sama_dengan_satu_inci_mm() {
        assert!((pt_to_mm(72.0) - 25.4).abs() < 1e-9);
        assert!((mm_to_pt(25.4) - 72.0).abs() < 1e-9);
        assert_eq!(pt_to_mm(-5.0), 0.0);
    }
}
