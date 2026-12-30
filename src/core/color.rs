//! Pengolahan warna & efek non-destruktif (Exposure, Brightness, Contrast, Highlights,
//! Shadows, Temperature, Tint, Saturation, Vibrance, Sharpness, Vignette, serta Preset Efek)
//! memakai `rayon`. Fungsi yang sama digunakan untuk preview cepat, panel Foto & Aset,
//! maupun ekspor PDF & cetak resolusi penuh.
//! Modul ini tidak boleh bergantung pada `egui`.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Rentang batas nilai slider warna standar (`-100.0..=100.0`).
pub const MIN_ADJUSTMENT: f32 = -100.0;
pub const MAX_ADJUSTMENT: f32 = 100.0;

fn default_effect_strength() -> f32 {
    100.0
}

fn default_tint_hue() -> f32 {
    125.0
}

/// Pilihan efek warna cepat 1-klik (non-destruktif, dapat diatur intensitasnya `0–100%`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColorEffect {
    #[default]
    None,
    BlackAndWhite,
    Sepia,
    Tint,
    StudioBright,
    WarmPortrait,
    CoolTone,
    VividPrint,
    VintageFilm,
    HighContrast,
}

impl ColorEffect {
    /// Daftar urut efek untuk ditampilkan di grid pratinjau panel Warna.
    pub const ALL: [Self; 10] = [
        Self::None,
        Self::BlackAndWhite,
        Self::Sepia,
        Self::Tint,
        Self::StudioBright,
        Self::WarmPortrait,
        Self::CoolTone,
        Self::VividPrint,
        Self::VintageFilm,
        Self::HighContrast,
    ];

    /// Kunci i18n untuk nama efek.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::None => "effect.none",
            Self::BlackAndWhite => "effect.bw",
            Self::Sepia => "effect.sepia",
            Self::Tint => "effect.tint",
            Self::StudioBright => "effect.studio_bright",
            Self::WarmPortrait => "effect.warm_portrait",
            Self::CoolTone => "effect.cool_tone",
            Self::VividPrint => "effect.vivid_print",
            Self::VintageFilm => "effect.vintage_film",
            Self::HighContrast => "effect.high_contrast",
        }
    }

    /// Nama efek sesuai bahasa aktif.
    #[must_use]
    pub fn label(self) -> String {
        crate::core::i18n::tr(self.i18n_key())
    }

    #[must_use]
    const fn cache_discriminant(self) -> u8 {
        match self {
            Self::None => 0,
            Self::BlackAndWhite => 1,
            Self::Sepia => 2,
            Self::Tint => 3,
            Self::StudioBright => 4,
            Self::WarmPortrait => 5,
            Self::CoolTone => 6,
            Self::VividPrint => 7,
            Self::VintageFilm => 8,
            Self::HighContrast => 9,
        }
    }
}

/// Kunci bulat presisi untuk cache tekstur GPU, histogram, PDF, dan cetak Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColorCacheKey {
    pub exposure: i16,
    pub brightness: i16,
    pub contrast: i16,
    pub highlights: i16,
    pub shadows: i16,
    pub temperature: i16,
    pub tint: i16,
    pub saturation: i16,
    pub vibrance: i16,
    pub sharpness: i16,
    pub vignette: i16,
    pub effect: u8,
    pub effect_strength: i16,
    pub effect_tint_hue: i16,
}

impl ColorCacheKey {
    /// Hash ringkas deterministik untuk nama tekstur unik di `egui`.
    #[must_use]
    pub fn compact_tag(self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |acc: &mut u64, v: u64| {
            *acc ^= v;
            *acc = acc.wrapping_mul(0x0100_0000_01b3);
        };
        mix(&mut h, self.exposure as u16 as u64);
        mix(&mut h, self.brightness as u16 as u64);
        mix(&mut h, self.contrast as u16 as u64);
        mix(&mut h, self.highlights as u16 as u64);
        mix(&mut h, self.shadows as u16 as u64);
        mix(&mut h, self.temperature as u16 as u64);
        mix(&mut h, self.tint as u16 as u64);
        mix(&mut h, self.saturation as u16 as u64);
        mix(&mut h, self.vibrance as u16 as u64);
        mix(&mut h, self.sharpness as u16 as u64);
        mix(&mut h, self.vignette as u16 as u64);
        mix(&mut h, u64::from(self.effect));
        mix(&mut h, self.effect_strength as u16 as u64);
        mix(&mut h, self.effect_tint_hue as u16 as u64);
        h
    }
}

/// Parameter penyesuaian warna & efek non-destruktif untuk satu layer atau foto aset.
/// Seluruh field tambahan memakai `#[serde(default)]` agar file `.dmps` lama tetap terbuka mulus.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorAdjustments {
    #[serde(default)]
    pub exposure: f32,
    #[serde(default)]
    pub brightness: f32,
    #[serde(default)]
    pub contrast: f32,
    #[serde(default)]
    pub highlights: f32,
    #[serde(default)]
    pub shadows: f32,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub tint: f32,
    #[serde(default)]
    pub saturation: f32,
    #[serde(default)]
    pub vibrance: f32,
    #[serde(default)]
    pub sharpness: f32,
    #[serde(default)]
    pub vignette: f32,
    #[serde(default)]
    pub effect: ColorEffect,
    #[serde(default = "default_effect_strength")]
    pub effect_strength: f32,
    #[serde(default = "default_tint_hue")]
    pub effect_tint_hue: f32,
}

impl Default for ColorAdjustments {
    fn default() -> Self {
        Self::neutral()
    }
}

impl ColorAdjustments {
    /// Nilai netral (tanpa perubahan warna maupun efek).
    #[must_use]
    pub const fn neutral() -> Self {
        Self {
            exposure: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            sharpness: 0.0,
            vignette: 0.0,
            effect: ColorEffect::None,
            effect_strength: 100.0,
            effect_tint_hue: 125.0,
        }
    }

    /// Mengecek apakah semua parameter manual & efek bernilai netral.
    #[must_use]
    pub fn is_neutral(self) -> bool {
        let effect_active = self.effect != ColorEffect::None && self.effect_strength > 1e-4;
        !effect_active
            && self.exposure.abs() < 1e-4
            && self.brightness.abs() < 1e-4
            && self.contrast.abs() < 1e-4
            && self.highlights.abs() < 1e-4
            && self.shadows.abs() < 1e-4
            && self.temperature.abs() < 1e-4
            && self.tint.abs() < 1e-4
            && self.saturation.abs() < 1e-4
            && self.vibrance.abs() < 1e-4
            && self.sharpness.abs() < 1e-4
            && self.vignette.abs() < 1e-4
    }

    /// Mengecek apakah ada pengaturan manual yang tidak netral.
    #[must_use]
    pub fn has_manual_adjustments(self) -> bool {
        self.exposure.abs() >= 1e-4
            || self.brightness.abs() >= 1e-4
            || self.contrast.abs() >= 1e-4
            || self.highlights.abs() >= 1e-4
            || self.shadows.abs() >= 1e-4
            || self.temperature.abs() >= 1e-4
            || self.tint.abs() >= 1e-4
            || self.saturation.abs() >= 1e-4
            || self.vibrance.abs() >= 1e-4
            || self.sharpness.abs() >= 1e-4
            || self.vignette.abs() >= 1e-4
    }

    /// Mereset hanya slider manual (menjaga pilihan efek tetap utuh).
    pub fn reset_manual(&mut self) {
        self.exposure = 0.0;
        self.brightness = 0.0;
        self.contrast = 0.0;
        self.highlights = 0.0;
        self.shadows = 0.0;
        self.temperature = 0.0;
        self.tint = 0.0;
        self.saturation = 0.0;
        self.vibrance = 0.0;
        self.sharpness = 0.0;
        self.vignette = 0.0;
    }

    /// Menjepit seluruh parameter agar selalu aman di dalam rentang valid.
    #[must_use]
    pub fn clamped(self) -> Self {
        let clamp_signed = |v: f32| {
            if v.is_finite() {
                v.clamp(MIN_ADJUSTMENT, MAX_ADJUSTMENT)
            } else {
                0.0
            }
        };
        let clamp_pos = |v: f32, default: f32| {
            if v.is_finite() {
                v.clamp(0.0, MAX_ADJUSTMENT)
            } else {
                default
            }
        };
        let hue = if self.effect_tint_hue.is_finite() {
            self.effect_tint_hue.rem_euclid(360.0)
        } else {
            125.0
        };
        Self {
            exposure: clamp_signed(self.exposure),
            brightness: clamp_signed(self.brightness),
            contrast: clamp_signed(self.contrast),
            highlights: clamp_signed(self.highlights),
            shadows: clamp_signed(self.shadows),
            temperature: clamp_signed(self.temperature),
            tint: clamp_signed(self.tint),
            saturation: clamp_signed(self.saturation),
            vibrance: clamp_signed(self.vibrance),
            sharpness: clamp_pos(self.sharpness, 0.0),
            vignette: clamp_signed(self.vignette),
            effect: self.effect,
            effect_strength: clamp_pos(self.effect_strength, 100.0),
            effect_tint_hue: hue,
        }
    }

    /// Kunci bulat untuk mendeteksi perubahan parameter pada cache tekstur, PDF, & cetak.
    #[must_use]
    pub fn cache_key(self) -> ColorCacheKey {
        let c = self.clamped();
        let q = |v: f32| (v * 10.0).round() as i16;
        let eff_active = c.effect != ColorEffect::None && c.effect_strength > 1e-4;
        ColorCacheKey {
            exposure: q(c.exposure),
            brightness: q(c.brightness),
            contrast: q(c.contrast),
            highlights: q(c.highlights),
            shadows: q(c.shadows),
            temperature: q(c.temperature),
            tint: q(c.tint),
            saturation: q(c.saturation),
            vibrance: q(c.vibrance),
            sharpness: q(c.sharpness),
            vignette: q(c.vignette),
            effect: if eff_active {
                c.effect.cache_discriminant()
            } else {
                0
            },
            effect_strength: if eff_active { q(c.effect_strength) } else { 0 },
            effect_tint_hue: if eff_active && c.effect == ColorEffect::Tint {
                q(c.effect_tint_hue)
            } else {
                0
            },
        }
    }
}

/// Menerapkan penyesuaian warna & efek per-piksel pada buffer RGBA8 (tanpa dimensi gambar).
#[cfg(test)]
#[must_use]
pub fn apply_color_adjustments_rgba(src_rgba: &[u8], adjustments: ColorAdjustments) -> Vec<u8> {
    apply_color_adjustments_rgba_sized(src_rgba, 0, 0, adjustments)
}

/// Menerapkan seluruh pipeline warna & efek non-destruktif (termasuk **Sharpness** dan **Vignette**)
/// pada buffer RGBA8 berukuran `width × height` secara paralel (`rayon`).
/// Kanal alpha selalu dipertahankan utuh.
#[must_use]
pub fn apply_color_adjustments_rgba_sized(
    src_rgba: &[u8],
    width: u32,
    height: u32,
    adjustments: ColorAdjustments,
) -> Vec<u8> {
    let adj = adjustments.clamped();
    if adj.is_neutral() || src_rgba.is_empty() {
        return src_rgba.to_vec();
    }

    let has_dims = width > 0
        && height > 0
        && (width as usize).saturating_mul(height as usize) * 4 == src_rgba.len();

    // Faktor prekomputasi untuk pipeline cepat
    let exp_mult = 2.0_f32.powf((adj.exposure / 100.0) * 2.0);
    let b_offset = (adj.brightness / 100.0) * 0.45;
    let c_scaled = (adj.contrast / 100.0) * 255.0;
    let contrast_factor = (259.0 * (c_scaled + 255.0)) / (255.0 * (259.0 - c_scaled).max(1.0));
    let hl_amt = (adj.highlights / 100.0) * 0.45;
    let sh_amt = (adj.shadows / 100.0) * 0.45;
    let temp_amt = (adj.temperature / 100.0) * 0.18;
    let tint_amt = (adj.tint / 100.0) * 0.14;
    let sat_factor = (1.0 + adj.saturation / 100.0).max(0.0);
    let vib_amt = adj.vibrance / 100.0;
    let eff_mix = if adj.effect != ColorEffect::None {
        (adj.effect_strength / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let tint_rgb = if adj.effect == ColorEffect::Tint && eff_mix > 0.0 {
        let [tr, tg, tb] = hsv_to_rgb(adj.effect_tint_hue, 0.72, 0.96);
        (
            f32::from(tr) / 255.0,
            f32::from(tg) / 255.0,
            f32::from(tb) / 255.0,
        )
    } else {
        (0.25, 0.78, 0.35)
    };
    let vig_amt = if has_dims { adj.vignette / 100.0 } else { 0.0 };
    let w_f = width.max(1) as f32;
    let h_f = height.max(1) as f32;
    let row_stride = width as usize;

    let mut out = vec![0_u8; src_rgba.len()];
    out.par_chunks_exact_mut(4)
        .zip(src_rgba.par_chunks_exact(4))
        .enumerate()
        .for_each(|(px_idx, (dst, src))| {
            let mut r = f32::from(src[0]) / 255.0;
            let mut g = f32::from(src[1]) / 255.0;
            let mut b = f32::from(src[2]) / 255.0;

            // 1. Exposure (fotografis -2..+2 EV)
            if (exp_mult - 1.0).abs() > 1e-4 {
                r *= exp_mult;
                g *= exp_mult;
                b *= exp_mult;
            }

            // 2. Kecerahan
            if b_offset.abs() > 1e-4 {
                r += b_offset;
                g += b_offset;
                b += b_offset;
            }

            // 3. Highlights & Shadows (kurva halus berbasis luminansi)
            if hl_amt.abs() > 1e-4 || sh_amt.abs() > 1e-4 {
                let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
                let hl_w = luma * luma;
                let sh_w = (1.0 - luma) * (1.0 - luma);
                let delta = hl_amt * hl_w + sh_amt * sh_w;
                r += delta;
                g += delta;
                b += delta;
            }

            // 4. Kontras terhadap titik tengah 0.5
            if (contrast_factor - 1.0).abs() > 1e-4 {
                r = (r - 0.5) * contrast_factor + 0.5;
                g = (g - 0.5) * contrast_factor + 0.5;
                b = (b - 0.5) * contrast_factor + 0.5;
            }

            // 5. Temperature (Hangat/Dingin) & Tint (Hijau/Magenta)
            if temp_amt.abs() > 1e-4 {
                r += temp_amt;
                b -= temp_amt;
            }
            if tint_amt.abs() > 1e-4 {
                g -= tint_amt;
                r += tint_amt * 0.4;
                b += tint_amt * 0.4;
            }

            // 6. Vibrance (meningkatkan warna redup sambil melindungi warna kulit/jenuh)
            if vib_amt.abs() > 1e-4 {
                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                let sat = (max_c - min_c).clamp(0.0, 1.0);
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let boost = vib_amt * (1.0 - sat);
                let factor = (1.0 + boost).max(0.0);
                r = luma + (r - luma) * factor;
                g = luma + (g - luma) * factor;
                b = luma + (b - luma) * factor;
            }

            // 7. Saturasi Rec.709
            if (sat_factor - 1.0).abs() > 1e-4 {
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                r = luma + (r - luma) * sat_factor;
                g = luma + (g - luma) * sat_factor;
                b = luma + (b - luma) * sat_factor;
            }

            // 8. Efek Warna 1-Klik (blended dengan `effect_strength`)
            if eff_mix > 1e-4 {
                let (er, eg, eb) = apply_color_effect_pixel(
                    r.clamp(0.0, 1.0),
                    g.clamp(0.0, 1.0),
                    b.clamp(0.0, 1.0),
                    adj.effect,
                    tint_rgb,
                );
                r = r + (er - r) * eff_mix;
                g = g + (eg - g) * eff_mix;
                b = b + (eb - b) * eff_mix;
            }

            // 9. Vignette radial halus (positif = sudut gelap klasik, negatif = sudut terang studio)
            if vig_amt.abs() > 1e-4 && row_stride > 0 {
                let x = (px_idx % row_stride) as f32;
                let y = (px_idx / row_stride) as f32;
                let nx = (x / w_f) * 2.0 - 1.0;
                let ny = (y / h_f) * 2.0 - 1.0;
                let dist_sq = (nx * nx + ny * ny) * 0.5;
                let falloff = ((dist_sq - 0.18).max(0.0) / 0.82).clamp(0.0, 1.4);
                let vig_curve = falloff * falloff;
                if vig_amt > 0.0 {
                    let dim = (1.0 - vig_amt * vig_curve * 0.78).clamp(0.12, 1.0);
                    r *= dim;
                    g *= dim;
                    b *= dim;
                } else {
                    let lift = (-vig_amt) * vig_curve * 0.65;
                    r += (1.0 - r) * lift;
                    g += (1.0 - g) * lift;
                    b += (1.0 - b) * lift;
                }
            }

            dst[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[3] = src[3];
        });

    // 10. Sharpness (3×3 Unsharp Mask cepat & paralel, menjaga detail cetak tanpa artefak berlebih)
    if has_dims && adj.sharpness > 0.5 && width >= 3 && height >= 3 {
        let amount = (adj.sharpness / 100.0) * 1.4;
        out = apply_unsharp_mask_rgba(&out, width as usize, height as usize, amount);
    }

    out
}

/// Menghitung warna piksel `(r, g, b)` setelah diterapkan satu `ColorEffect`.
#[inline]
fn apply_color_effect_pixel(
    r: f32,
    g: f32,
    b: f32,
    effect: ColorEffect,
    tint_rgb: (f32, f32, f32),
) -> (f32, f32, f32) {
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    match effect {
        ColorEffect::None => (r, g, b),
        ColorEffect::BlackAndWhite => {
            // B&W studio: sedikit pemisahan kontras S-curve agar tidak pucat saat dicetak
            let bw = ((luma - 0.5) * 1.12 + 0.5).clamp(0.0, 1.0);
            (bw, bw, bw)
        }
        ColorEffect::Sepia => {
            let sr = (r * 0.393 + g * 0.769 + b * 0.189).clamp(0.0, 1.0);
            let sg = (r * 0.349 + g * 0.686 + b * 0.168).clamp(0.0, 1.0);
            let sb = (r * 0.272 + g * 0.534 + b * 0.131).clamp(0.0, 1.0);
            (sr, sg, sb)
        }
        ColorEffect::Tint => {
            // Duotone tint lembut: pertahankan highlight putih & bayangan pekat agar tetap tajam
            let (tr, tg, tb) = tint_rgb;
            let nr = (luma * (0.35 + 0.65 * tr) + tr * luma * (1.0 - luma) * 0.65).clamp(0.0, 1.0);
            let ng = (luma * (0.35 + 0.65 * tg) + tg * luma * (1.0 - luma) * 0.65).clamp(0.0, 1.0);
            let nb = (luma * (0.35 + 0.65 * tb) + tb * luma * (1.0 - luma) * 0.65).clamp(0.0, 1.0);
            (nr, ng, nb)
        }
        ColorEffect::StudioBright => {
            // Cerah & bersih khas pas foto / studio cetak
            let mut nr = (r * 1.08 + 0.04 - 0.5) * 1.06 + 0.5;
            let mut ng = (g * 1.08 + 0.04 - 0.5) * 1.06 + 0.5;
            let mut nb = (b * 1.08 + 0.04 - 0.5) * 1.06 + 0.5;
            let nl = 0.2126 * nr + 0.7152 * ng + 0.0722 * nb;
            nr = nl + (nr - nl) * 1.05;
            ng = nl + (ng - nl) * 1.05;
            nb = nl + (nb - nl) * 1.05;
            (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
        }
        ColorEffect::WarmPortrait => {
            // Hangat alami ramah kulit
            let nr = (r * 1.07 + 0.03).clamp(0.0, 1.0);
            let ng = (g * 1.02 + 0.01).clamp(0.0, 1.0);
            let nb = (b * 0.91).clamp(0.0, 1.0);
            (nr, ng, nb)
        }
        ColorEffect::CoolTone => {
            // Sejuk & modern
            let nr = (r * 0.92).clamp(0.0, 1.0);
            let ng = (g * 1.01 + 0.01).clamp(0.0, 1.0);
            let nb = (b * 1.09 + 0.03).clamp(0.0, 1.0);
            (nr, ng, nb)
        }
        ColorEffect::VividPrint => {
            // Warna kaya & kontras tegas untuk cetak kertas glossy
            let mut nr = (r - 0.5) * 1.14 + 0.5;
            let mut ng = (g - 0.5) * 1.14 + 0.5;
            let mut nb = (b - 0.5) * 1.14 + 0.5;
            let nl = 0.2126 * nr + 0.7152 * ng + 0.0722 * nb;
            nr = nl + (nr - nl) * 1.24;
            ng = nl + (ng - nl) * 1.24;
            nb = nl + (nb - nl) * 1.24;
            (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
        }
        ColorEffect::VintageFilm => {
            // Hitam sedikit terangkat (matte film) + rona hangat pudar
            let mut nr = r * 0.88 + 0.07;
            let mut ng = g * 0.86 + 0.06;
            let mut nb = b * 0.78 + 0.08;
            let nl = 0.2126 * nr + 0.7152 * ng + 0.0722 * nb;
            nr = nl + (nr - nl) * 0.80;
            ng = nl + (ng - nl) * 0.80;
            nb = nl + (nb - nl) * 0.80;
            (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
        }
        ColorEffect::HighContrast => {
            // Kontras dramatis namun tetap mempertahankan warna
            let nr = ((r - 0.5) * 1.38 + 0.5).clamp(0.0, 1.0);
            let ng = ((g - 0.5) * 1.38 + 0.5).clamp(0.0, 1.0);
            let nb = ((b - 0.5) * 1.38 + 0.5).clamp(0.0, 1.0);
            (nr, ng, nb)
        }
    }
}

/// Unsharp Mask 3×3 paralel berbasis baris untuk mempertajam detail foto tanpa merusak alpha.
fn apply_unsharp_mask_rgba(src: &[u8], width: usize, height: usize, amount: f32) -> Vec<u8> {
    let mut out = src.to_vec();
    let row_bytes = width * 4;

    out.par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, dst_row)| {
            if y == 0 || y + 1 >= height {
                return;
            }
            let prev_row = &src[(y - 1) * row_bytes..y * row_bytes];
            let curr_row = &src[y * row_bytes..(y + 1) * row_bytes];
            let next_row = &src[(y + 1) * row_bytes..(y + 2) * row_bytes];

            for x in 1..(width - 1) {
                let i = x * 4;
                let il = (x - 1) * 4;
                let ir = (x + 1) * 4;
                for c in 0..3 {
                    let center = f32::from(curr_row[i + c]);
                    // Gaussian 3×3 ringan: [1 2 1; 2 4 2; 1 2 1] / 16
                    let blur = (f32::from(prev_row[il + c])
                        + 2.0 * f32::from(prev_row[i + c])
                        + f32::from(prev_row[ir + c])
                        + 2.0 * f32::from(curr_row[il + c])
                        + 4.0 * center
                        + 2.0 * f32::from(curr_row[ir + c])
                        + f32::from(next_row[il + c])
                        + 2.0 * f32::from(next_row[i + c])
                        + f32::from(next_row[ir + c]))
                        * (1.0 / 16.0);
                    let sharpened = center + (center - blur) * amount;
                    dst_row[i + c] = sharpened.clamp(0.0, 255.0).round() as u8;
                }
            }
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
                ..Default::default()
            },
        );
        let gelap = apply_color_adjustments_rgba(
            &asli,
            ColorAdjustments {
                brightness: -50.0,
                ..Default::default()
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
                contrast: 60.0,
                ..Default::default()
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
                saturation: -100.0,
                ..Default::default()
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
            sharpness: -20.0,
            effect_strength: 250.0,
            ..Default::default()
        }
        .clamped();
        assert_eq!(adj.brightness, 0.0);
        assert_eq!(adj.contrast, MAX_ADJUSTMENT);
        assert_eq!(adj.saturation, MIN_ADJUSTMENT);
        assert_eq!(adj.sharpness, 0.0);
        assert_eq!(adj.effect_strength, 100.0);
    }

    #[test]
    fn efek_bw_sepia_temperature_dan_vignette_berfungsi_akurat() {
        let merah = vec![210, 60, 40, 255];

        // Efek Hitam Putih 100% menghasilkan R == G == B
        let bw = apply_color_adjustments_rgba(
            &merah,
            ColorAdjustments {
                effect: ColorEffect::BlackAndWhite,
                effect_strength: 100.0,
                ..Default::default()
            },
        );
        assert_eq!(bw[0], bw[1]);
        assert_eq!(bw[1], bw[2]);

        // Efek Sepia menghasilkan rona hangat (R >= G >= B)
        let sepia = apply_color_adjustments_rgba(
            &merah,
            ColorAdjustments {
                effect: ColorEffect::Sepia,
                effect_strength: 100.0,
                ..Default::default()
            },
        );
        assert!(sepia[0] >= sepia[1] && sepia[1] >= sepia[2]);

        // Temperature hangat menaikkan merah dan menurunkan biru
        let abu = vec![128, 128, 128, 255];
        let hangat = apply_color_adjustments_rgba(
            &abu,
            ColorAdjustments {
                temperature: 60.0,
                ..Default::default()
            },
        );
        assert!(hangat[0] > 128 && hangat[2] < 128);

        // Vignette positif menggelapkan piksel sudut dibanding tengah pada gambar 5x5
        let mut grid = vec![0_u8; 5 * 5 * 4];
        for px in grid.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[200, 200, 200, 255]);
        }
        let vig = apply_color_adjustments_rgba_sized(
            &grid,
            5,
            5,
            ColorAdjustments {
                vignette: 80.0,
                ..Default::default()
            },
        );
        let corner = vig[0];
        let center = vig[(2 * 5 + 2) * 4];
        assert!(corner < center);

        // Deserialisasi proyek lama (3 field saja) tetap kompatibel penuh
        let legacy: ColorAdjustments =
            serde_json::from_str(r#"{"brightness":12.0,"contrast":-5.0,"saturation":8.0}"#)
                .expect("JSON versi lama harus tetap bisa dibaca");
        assert_eq!(legacy.brightness, 12.0);
        assert_eq!(legacy.effect, ColorEffect::None);
        assert_eq!(legacy.effect_strength, 100.0);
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
