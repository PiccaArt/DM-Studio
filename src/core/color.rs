//! Pengolahan warna non-destruktif (Kecerahan, Kontras, Saturasi) memakai `rayon`.
//! Fungsi yang sama digunakan untuk preview cepat maupun ekspor resolusi penuh.
//! Modul ini tidak boleh bergantung pada `egui`.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Rentang batas nilai slider Kecerahan, Kontras, dan Saturasi.
pub const MIN_ADJUSTMENT: f32 = -100.0;
pub const MAX_ADJUSTMENT: f32 = 100.0;

/// Parameter penyesuaian warna non-destruktif untuk satu layer.
/// Semua nilai berada dalam rentang `-100.0..=100.0` dengan bawaan `0.0` (asli).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorAdjustments {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
}

impl Default for ColorAdjustments {
    fn default() -> Self {
        Self::neutral()
    }
}

impl ColorAdjustments {
    /// Nilai netral (tanpa perubahan warna).
    #[must_use]
    pub const fn neutral() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
        }
    }

    /// Mengecek apakah semua parameter masih bernilai netral (`0.0`).
    #[must_use]
    pub fn is_neutral(self) -> bool {
        self.brightness.abs() < 1e-4 && self.contrast.abs() < 1e-4 && self.saturation.abs() < 1e-4
    }

    /// Menjepit seluruh parameter agar aman di dalam `-100.0..=100.0`.
    #[must_use]
    pub fn clamped(self) -> Self {
        let clamp = |v: f32| {
            if v.is_finite() {
                v.clamp(MIN_ADJUSTMENT, MAX_ADJUSTMENT)
            } else {
                0.0
            }
        };
        Self {
            brightness: clamp(self.brightness),
            contrast: clamp(self.contrast),
            saturation: clamp(self.saturation),
        }
    }

    /// Kunci bulat untuk mendeteksi perubahan parameter pada cache tekstur preview.
    #[must_use]
    pub fn cache_key(self) -> (i32, i32, i32) {
        let c = self.clamped();
        (
            (c.brightness * 10.0).round() as i32,
            (c.contrast * 10.0).round() as i32,
            (c.saturation * 10.0).round() as i32,
        )
    }
}

/// Menerapkan penyesuaian Kecerahan, Kontras, dan Saturasi pada buffer RGBA8 secara paralel (`rayon`).
/// Kanal alpha selalu dipertahankan utuh.
#[must_use]
pub fn apply_color_adjustments_rgba(src_rgba: &[u8], adjustments: ColorAdjustments) -> Vec<u8> {
    let adj = adjustments.clamped();
    if adj.is_neutral() || src_rgba.is_empty() {
        return src_rgba.to_vec();
    }

    let b_offset = (adj.brightness / 100.0) * 0.45;
    let c_scaled = (adj.contrast / 100.0) * 255.0;
    let contrast_factor = (259.0 * (c_scaled + 255.0)) / (255.0 * (259.0 - c_scaled).max(1.0));
    let sat_factor = (1.0 + adj.saturation / 100.0).max(0.0);

    let mut out = vec![0_u8; src_rgba.len()];
    out.par_chunks_exact_mut(4)
        .zip(src_rgba.par_chunks_exact(4))
        .for_each(|(dst, src)| {
            let mut r = f32::from(src[0]) / 255.0;
            let mut g = f32::from(src[1]) / 255.0;
            let mut b = f32::from(src[2]) / 255.0;

            // 1. Kecerahan
            r += b_offset;
            g += b_offset;
            b += b_offset;

            // 2. Kontras terhadap titik tengah 0.5
            r = (r - 0.5) * contrast_factor + 0.5;
            g = (g - 0.5) * contrast_factor + 0.5;
            b = (b - 0.5) * contrast_factor + 0.5;

            // 3. Saturasi memakai luminansi standar Rec.709
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = luma + (r - luma) * sat_factor;
            g = luma + (g - luma) * sat_factor;
            b = luma + (b - luma) * sat_factor;

            dst[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[3] = src[3];
        });

    out
}

/// Histogram 256-level untuk kanal Merah, Hijau, Biru, dan Luminansi (Rec.709).
/// Digunakan oleh panel **Histogram** secara real-time tanpa bergantung pada `egui`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageHistogram {
    pub red: [u32; 256],
    pub green: [u32; 256],
    pub blue: [u32; 256],
    pub luminosity: [u32; 256],
    pub total_pixels: u64,
    pub mean_luma: f32,
}

impl Default for ImageHistogram {
    fn default() -> Self {
        Self::empty()
    }
}

impl ImageHistogram {
    /// Histogram kosong (belum ada piksel).
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
            luminosity: [0; 256],
            total_pixels: 0,
            mean_luma: 0.0,
        }
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.total_pixels == 0
    }

    /// Menggabungkan histogram dari beberapa gambar menjadi satu histogram gabungan.
    pub fn merge_from(&mut self, other: &Self) {
        if other.total_pixels == 0 {
            return;
        }
        let prev_sum = f64::from(self.mean_luma) * self.total_pixels as f64;
        let other_sum = f64::from(other.mean_luma) * other.total_pixels as f64;
        for i in 0..256 {
            self.red[i] = self.red[i].saturating_add(other.red[i]);
            self.green[i] = self.green[i].saturating_add(other.green[i]);
            self.blue[i] = self.blue[i].saturating_add(other.blue[i]);
            self.luminosity[i] = self.luminosity[i].saturating_add(other.luminosity[i]);
        }
        self.total_pixels = self.total_pixels.saturating_add(other.total_pixels);
        if self.total_pixels > 0 {
            self.mean_luma = ((prev_sum + other_sum) / self.total_pixels as f64) as f32;
        }
    }

    /// Menghitung puncak skala normalisasi (memakai persentil 99.5% dari bin non-ekstrem
    /// agar satu lonjakan putih/hitam polos tidak membuat seluruh kurva terlihat rata).
    #[must_use]
    pub fn robust_peak(&self, bins: &[u32; 256]) -> u32 {
        let mut inner_max = 0_u32;
        for &v in &bins[1..255] {
            if v > inner_max {
                inner_max = v;
            }
        }
        if inner_max > 0 {
            inner_max
        } else {
            bins[0].max(bins[255]).max(1)
        }
    }
}

/// Menghitung histogram RGB + Luminansi dari buffer RGBA8 (mengabaikan piksel transparan penuh).
#[must_use]
pub fn compute_histogram_rgba(rgba: &[u8]) -> ImageHistogram {
    let mut hist = ImageHistogram::empty();
    let mut luma_sum: u64 = 0;

    for px in rgba.as_chunks::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let r = px[0];
        let g = px[1];
        let b = px[2];
        // Luminansi Rec.709 dalam integer cepat: (54*R + 183*G + 19*B) / 256
        let luma =
            ((u32::from(r) * 54 + u32::from(g) * 183 + u32::from(b) * 19) >> 8).min(255) as usize;

        hist.red[usize::from(r)] += 1;
        hist.green[usize::from(g)] += 1;
        hist.blue[usize::from(b)] += 1;
        hist.luminosity[luma] += 1;
        hist.total_pixels += 1;
        luma_sum += luma as u64;
    }

    if hist.total_pixels > 0 {
        hist.mean_luma = (luma_sum as f64 / hist.total_pixels as f64) as f32;
    }
    hist
}

/// Konversi RGB (`0..=255`) ke HSV (`h: 0.0..360.0`, `s: 0.0..=1.0`, `v: 0.0..=1.0`).
#[must_use]
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;

    let h = if delta < 1e-6 {
        0.0
    } else if (max - rf).abs() < 1e-6 {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max - gf).abs() < 1e-6 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let s = if max < 1e-6 { 0.0 } else { delta / max };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

/// Konversi HSV (`h: 0.0..360.0`, `s: 0.0..=1.0`, `v: 0.0..=1.0`) ke RGB (`0..=255`).
#[must_use]
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    [
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Konversi RGB (`0..=255`) ke CMYK (`0.0..=100.0` persen).
#[must_use]
pub fn rgb_to_cmyk(r: u8, g: u8, b: u8) -> [f32; 4] {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;

    let k = 1.0 - rf.max(gf).max(bf);
    if k >= 1.0 - 1e-6 {
        return [0.0, 0.0, 0.0, 100.0];
    }
    let denom = 1.0 - k;
    let c = (1.0 - rf - k) / denom;
    let m = (1.0 - gf - k) / denom;
    let y = (1.0 - bf - k) / denom;
    [
        (c.clamp(0.0, 1.0) * 100.0),
        (m.clamp(0.0, 1.0) * 100.0),
        (y.clamp(0.0, 1.0) * 100.0),
        (k.clamp(0.0, 1.0) * 100.0),
    ]
}

/// Konversi CMYK (`0.0..=100.0` persen) ke RGB (`0..=255`).
#[must_use]
pub fn cmyk_to_rgb(c: f32, m: f32, y: f32, k: f32) -> [u8; 3] {
    let cf = (c / 100.0).clamp(0.0, 1.0);
    let mf = (m / 100.0).clamp(0.0, 1.0);
    let yf = (y / 100.0).clamp(0.0, 1.0);
    let kf = (k / 100.0).clamp(0.0, 1.0);

    let r = (1.0 - cf) * (1.0 - kf);
    let g = (1.0 - mf) * (1.0 - kf);
    let b = (1.0 - yf) * (1.0 - kf);
    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Memformat RGB menjadi string HEX 6 digit huruf besar tanpa tanda `#` (contoh: `FF7A22`).
#[must_use]
pub fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Mem-parse string HEX (`#RRGGBB`, `RRGGBB`, atau `RGB` 3 digit) menjadi `[r, g, b]`.
#[must_use]
pub fn parse_hex_rgb(input: &str) -> Option<[u8; 3]> {
    let s = input.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r, g, b])
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()?;
        let g = u8::from_str_radix(&s[1..2], 16).ok()?;
        let b = u8::from_str_radix(&s[2..3], 16).ok()?;
        Some([r * 17, g * 17, b * 17])
    } else {
        None
    }
}

/// Aturan harmoni warna pada roda warna (mode Harmonies).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HarmonyRule {
    Complementary,
    Analogous,
    Triadic,
    SplitComplementary,
    #[default]
    Tetrad,
    Monochromatic,
}

impl HarmonyRule {
    pub const ALL: [Self; 6] = [
        Self::Complementary,
        Self::Analogous,
        Self::Triadic,
        Self::SplitComplementary,
        Self::Tetrad,
        Self::Monochromatic,
    ];

    #[must_use]
    pub fn label(self) -> String {
        use crate::core::i18n::tr;
        match self {
            Self::Complementary => tr("cp.harmony.complementary"),
            Self::Analogous => tr("cp.harmony.analogous"),
            Self::Triadic => tr("cp.harmony.triadic"),
            Self::SplitComplementary => tr("cp.harmony.split_comp"),
            Self::Tetrad => tr("cp.harmony.tetrad"),
            Self::Monochromatic => tr("cp.harmony.monochromatic"),
        }
    }

    /// Menghasilkan daftar titik harmoni `(h, s, v)` dimulai dari warna utama di indeks 0.
    #[must_use]
    pub fn generate_hsv(self, h: f32, s: f32, v: f32) -> Vec<(f32, f32, f32)> {
        let h0 = h.rem_euclid(360.0);
        let s0 = s.clamp(0.0, 1.0);
        let v0 = v.clamp(0.0, 1.0);

        match self {
            Self::Complementary => vec![(h0, s0, v0), ((h0 + 180.0).rem_euclid(360.0), s0, v0)],
            Self::Analogous => vec![
                (h0, s0, v0),
                ((h0 - 30.0).rem_euclid(360.0), s0, v0),
                ((h0 + 30.0).rem_euclid(360.0), s0, v0),
            ],
            Self::Triadic => vec![
                (h0, s0, v0),
                ((h0 + 120.0).rem_euclid(360.0), s0, v0),
                ((h0 + 240.0).rem_euclid(360.0), s0, v0),
            ],
            Self::SplitComplementary => vec![
                (h0, s0, v0),
                ((h0 + 150.0).rem_euclid(360.0), s0, v0),
                ((h0 + 210.0).rem_euclid(360.0), s0, v0),
            ],
            Self::Tetrad => vec![
                (h0, s0, v0),
                ((h0 + 90.0).rem_euclid(360.0), s0, v0),
                ((h0 + 180.0).rem_euclid(360.0), s0, v0),
                ((h0 + 270.0).rem_euclid(360.0), s0, v0),
            ],
            Self::Monochromatic => vec![
                (h0, s0, v0),
                (
                    h0,
                    (s0 * 0.65).clamp(0.0, 1.0),
                    (v0 * 1.15).clamp(0.15, 1.0),
                ),
                (
                    h0,
                    (s0 * 0.35).clamp(0.0, 1.0),
                    (v0 * 1.25).clamp(0.25, 1.0),
                ),
                (
                    h0,
                    (s0 * 1.05).clamp(0.0, 1.0),
                    (v0 * 0.65).clamp(0.10, 1.0),
                ),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nilai_netral_tidak_mengubah_piksel() {
        let asli = vec![200, 120, 60, 255, 10, 240, 128, 180];
        let hasil = apply_color_adjustments_rgba(&asli, ColorAdjustments::neutral());
        assert_eq!(hasil, asli);
    }

    #[test]
    fn kecerahan_menaikkan_dan_menurunkan_terang_tanpa_ubah_alpha() {
        let asli = vec![100, 100, 100, 200];
        let terang = apply_color_adjustments_rgba(
            &asli,
            ColorAdjustments {
                brightness: 50.0,
                contrast: 0.0,
                saturation: 0.0,
            },
        );
        let gelap = apply_color_adjustments_rgba(
            &asli,
            ColorAdjustments {
                brightness: -50.0,
                contrast: 0.0,
                saturation: 0.0,
            },
        );
        assert!(terang[0] > asli[0]);
        assert!(gelap[0] < asli[0]);
        assert_eq!(terang[3], 200);
        assert_eq!(gelap[3], 200);
    }

    #[test]
    fn kontras_tinggi_memperkuat_perbedaan_gelap_dan_terang() {
        let asli = vec![80, 80, 80, 255, 180, 180, 180, 255];
        let hasil = apply_color_adjustments_rgba(
            &asli,
            ColorAdjustments {
                brightness: 0.0,
                contrast: 60.0,
                saturation: 0.0,
            },
        );
        assert!(hasil[0] < asli[0]);
        assert!(hasil[4] > asli[4]);
    }

    #[test]
    fn saturasi_minus_100_menghasilkan_hitam_putih_netral() {
        let merah_murni = vec![220, 40, 30, 255];
        let hasil = apply_color_adjustments_rgba(
            &merah_murni,
            ColorAdjustments {
                brightness: 0.0,
                contrast: 0.0,
                saturation: -100.0,
            },
        );
        assert_eq!(hasil[0], hasil[1]);
        assert_eq!(hasil[1], hasil[2]);
        assert_eq!(hasil[3], 255);
    }

    #[test]
    fn nilai_nan_dan_ekstrem_dijepit_aman() {
        let adj = ColorAdjustments {
            brightness: f32::NAN,
            contrast: 999.0,
            saturation: -500.0,
        }
        .clamped();
        assert_eq!(adj.brightness, 0.0);
        assert_eq!(adj.contrast, MAX_ADJUSTMENT);
        assert_eq!(adj.saturation, MIN_ADJUSTMENT);
    }

    #[test]
    fn konversi_rgb_hsv_cmyk_dan_hex_bolak_balik_akurat() {
        let asli = [255_u8, 122, 34];
        let (h, s, v) = rgb_to_hsv(asli[0], asli[1], asli[2]);
        let balik_hsv = hsv_to_rgb(h, s, v);
        assert!((i16::from(balik_hsv[0]) - i16::from(asli[0])).abs() <= 1);
        assert!((i16::from(balik_hsv[1]) - i16::from(asli[1])).abs() <= 1);
        assert!((i16::from(balik_hsv[2]) - i16::from(asli[2])).abs() <= 1);

        let cmyk = rgb_to_cmyk(asli[0], asli[1], asli[2]);
        let balik_cmyk = cmyk_to_rgb(cmyk[0], cmyk[1], cmyk[2], cmyk[3]);
        assert!((i16::from(balik_cmyk[0]) - i16::from(asli[0])).abs() <= 1);
        assert!((i16::from(balik_cmyk[1]) - i16::from(asli[1])).abs() <= 1);
        assert!((i16::from(balik_cmyk[2]) - i16::from(asli[2])).abs() <= 1);

        assert_eq!(rgb_to_hex(255, 122, 34), "FF7A22");
        assert_eq!(parse_hex_rgb("#FF7A22"), Some([255, 122, 34]));
        assert_eq!(parse_hex_rgb("ff7a22"), Some([255, 122, 34]));
        assert_eq!(parse_hex_rgb("#F0A"), Some([255, 0, 170]));
        assert_eq!(parse_hex_rgb("XYZ"), None);
    }

    #[test]
    fn harmoni_warna_tetrad_menghasilkan_empat_sudut_berjarak_90_derajat() {
        let pts = HarmonyRule::Tetrad.generate_hsv(30.0, 0.85, 0.95);
        assert_eq!(pts.len(), 4);
        assert!((pts[0].0 - 30.0).abs() < 1e-4);
        assert!((pts[1].0 - 120.0).abs() < 1e-4);
        assert!((pts[2].0 - 210.0).abs() < 1e-4);
        assert!((pts[3].0 - 300.0).abs() < 1e-4);
    }

    #[test]
    fn histogram_menghitung_kanal_rgb_luminansi_dan_abaikan_transparan() {
        // 1 piksel merah murni, 1 piksel putih, 1 piksel transparan (harus diabaikan)
        let rgba = vec![
            255, 0, 0, 255, // merah
            255, 255, 255, 255, // putih
            10, 20, 30, 0, // transparan
        ];
        let h = compute_histogram_rgba(&rgba);
        assert_eq!(h.total_pixels, 2);
        assert_eq!(h.red[255], 2);
        assert_eq!(h.green[0], 1);
        assert_eq!(h.green[255], 1);
        assert_eq!(h.blue[0], 1);
        assert_eq!(h.blue[255], 1);
        assert!(h.mean_luma > 100.0 && h.mean_luma < 200.0);

        let mut merged = h.clone();
        merged.merge_from(&h);
        assert_eq!(merged.total_pixels, 4);
        assert_eq!(merged.red[255], 4);
    }
}
