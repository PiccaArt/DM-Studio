//! Konversi satuan antara milimeter (mm), sentimeter (cm), meter (m), dan piksel (px) berdasarkan DPI.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// Jumlah milimeter dalam satu inci.
pub const MM_PER_INCH: f64 = 25.4;

/// Satuan tampilan & input global untuk seluruh ruang kerja DM Studio.
/// Catatan wajib: posisi dan ukuran internal dokumen SELALU disimpan dalam milimeter (`mm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayUnit {
    #[default]
    Mm,
    Cm,
    M,
}

impl DisplayUnit {
    pub const ALL: [Self; 3] = [Self::Mm, Self::Cm, Self::M];

    /// Mengembalikan jumlah milimeter dalam 1 satuan ini (`mm = 1`, `cm = 10`, `m = 1000`).
    #[must_use]
    pub const fn mm_per_unit(self) -> f64 {
        match self {
            Self::Mm => 1.0,
            Self::Cm => 10.0,
            Self::M => 1000.0,
        }
    }

    /// Mengonversi nilai dari milimeter ke satuan tampilan aktif.
    #[must_use]
    #[allow(clippy::wrong_self_convention)]
    pub fn from_mm(self, mm: f64) -> f64 {
        if !mm.is_finite() {
            return 0.0;
        }
        mm / self.mm_per_unit()
    }

    /// Mengonversi nilai dari satuan tampilan aktif kembali ke milimeter.
    #[must_use]
    pub fn to_mm(self, val: f64) -> f64 {
        if !val.is_finite() {
            return 0.0;
        }
        val * self.mm_per_unit()
    }

    /// Label singkat untuk pojok penggaris & lencana (`"mm"`, `"cm"`, `"m"`).
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
        }
    }

    /// Akhiran untuk input `DragValue` (`" mm"`, `" cm"`, `" m"`).
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Mm => " mm",
            Self::Cm => " cm",
            Self::M => " m",
        }
    }

    /// Kunci terjemahan nama lengkap satuan di file `lang/*.ini`.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Mm => "unit.millimeters",
            Self::Cm => "unit.centimeters",
            Self::M => "unit.meters",
        }
    }

    /// Jumlah angka desimal baku untuk tampilan presisi.
    #[must_use]
    pub const fn decimals(self) -> usize {
        match self {
            Self::Mm => 1,
            Self::Cm => 2,
            Self::M => 3,
        }
    }

    /// Kecepatan seret (`DragValue::speed`) yang nyaman sesuai skala satuan.
    #[must_use]
    pub const fn drag_speed(self) -> f64 {
        match self {
            Self::Mm => 0.5,
            Self::Cm => 0.05,
            Self::M => 0.002,
        }
    }

    /// Memutar ke satuan berikutnya (`mm -> cm -> m -> mm`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Mm => Self::Cm,
            Self::Cm => Self::M,
            Self::M => Self::Mm,
        }
    }

    /// Memformat satu ukuran milimeter menjadi teks lengkap dengan satuan aktif (mis. `"21.00 cm"`).
    #[must_use]
    pub fn format_value(self, mm: f64) -> String {
        let v = self.from_mm(mm);
        match self {
            Self::Mm => format!("{v:.1} mm"),
            Self::Cm => format!("{v:.2} cm"),
            Self::M => format!("{v:.3} m"),
        }
    }

    /// Memformat pasangan ukuran `(lebar_mm, tinggi_mm)` (mis. `"3.00 × 4.00 cm"`).
    #[must_use]
    pub fn format_dims(self, w_mm: f64, h_mm: f64) -> String {
        let w = self.from_mm(w_mm);
        let h = self.from_mm(h_mm);
        match self {
            Self::Mm => format!("{w:.1} × {h:.1} mm"),
            Self::Cm => format!("{w:.2} × {h:.2} cm"),
            Self::M => format!("{w:.3} × {h:.3} m"),
        }
    }

    /// Memformat pasangan ukuran secara ringkas tanpa nol berlebih (mis. `"5×7 cm"`, `"50×70 mm"`).
    #[must_use]
    pub fn format_compact_dims(self, w_mm: f64, h_mm: f64) -> String {
        let w = format_trimmed(self.from_mm(w_mm), self.decimals());
        let h = format_trimmed(self.from_mm(h_mm), self.decimals());
        format!("{w}×{h} {}", self.short_label())
    }

    const fn to_u8(self) -> u8 {
        match self {
            Self::Mm => 0,
            Self::Cm => 1,
            Self::M => 2,
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Cm,
            2 => Self::M,
            _ => Self::Mm,
        }
    }
}

fn format_trimmed(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

static CURRENT_DISPLAY_UNIT: AtomicU8 = AtomicU8::new(0);

/// Membaca satuan tampilan global aktif saat ini (lock-free).
#[inline]
#[must_use]
pub fn current_display_unit() -> DisplayUnit {
    DisplayUnit::from_u8(CURRENT_DISPLAY_UNIT.load(Ordering::Relaxed))
}

/// Mengubah satuan tampilan global aktif saat ini.
#[inline]
pub fn set_display_unit(unit: DisplayUnit) {
    CURRENT_DISPLAY_UNIT.store(unit.to_u8(), Ordering::Relaxed);
}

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

    #[test]
    fn konversi_satuan_global_mm_cm_meter_akurat() {
        assert!((DisplayUnit::Mm.from_mm(210.0) - 210.0).abs() < 1e-9);
        assert!((DisplayUnit::Cm.from_mm(210.0) - 21.0).abs() < 1e-9);
        assert!((DisplayUnit::M.from_mm(210.0) - 0.21).abs() < 1e-9);

        assert!((DisplayUnit::Cm.to_mm(3.5) - 35.0).abs() < 1e-9);
        assert!((DisplayUnit::M.to_mm(1.25) - 1250.0).abs() < 1e-9);

        assert_eq!(DisplayUnit::Mm.format_value(30.0), "30.0 mm");
        assert_eq!(DisplayUnit::Cm.format_value(30.0), "3.00 cm");
        assert_eq!(DisplayUnit::M.format_value(30.0), "0.030 m");

        assert_eq!(DisplayUnit::Cm.format_compact_dims(50.0, 75.0), "5×7.5 cm");
        assert_eq!(DisplayUnit::M.format_compact_dims(500.0, 1000.0), "0.5×1 m");
        assert_eq!(DisplayUnit::Mm.next(), DisplayUnit::Cm);
        assert_eq!(DisplayUnit::Cm.next(), DisplayUnit::M);
        assert_eq!(DisplayUnit::M.next(), DisplayUnit::Mm);
    }
}
