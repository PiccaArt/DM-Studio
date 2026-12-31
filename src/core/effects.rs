//! Model gaya layer non-destruktif (**Blending Options / Layer Style**) bebas `egui`.
//! Seluruh ukuran disimpan dalam milimeter agar tampil identik antara Kanvas,
//! Print Preview, Ekspor PDF resolusi penuh, dan Cetak Windows GDI.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// Posisi garis tepi (*Stroke*) terhadap batas persegi layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrokePosition {
    #[default]
    Inside,
    Center,
    Outside,
}

impl StrokePosition {
    pub const ALL: [Self; 3] = [Self::Inside, Self::Center, Self::Outside];

    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Inside => "blend.stroke.pos_inside",
            Self::Center => "blend.stroke.pos_center",
            Self::Outside => "blend.stroke.pos_outside",
        }
    }
}

/// Pengaturan garis tepi (*Stroke*) dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrokeStyle {
    pub enabled: bool,
    pub width_mm: f64,
    pub color: [u8; 4],
    pub opacity: f32,
    pub position: StrokePosition,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            width_mm: 0.6,
            color: [255, 255, 255, 255],
            opacity: 1.0,
            position: StrokePosition::Inside,
        }
    }
}

impl StrokeStyle {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.width_mm.is_finite() {
            self.width_mm = 0.6;
        }
        self.width_mm = self.width_mm.clamp(0.1, 25.0);
        if !self.opacity.is_finite() {
            self.opacity = 1.0;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self
    }

    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.enabled && self.width_mm > 0.01 && self.opacity > 0.001 && self.color[3] > 0
    }
}

/// Pengaturan bayangan jatuh (*Drop Shadow*) dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DropShadowStyle {
    pub enabled: bool,
    pub color: [u8; 4],
    pub opacity: f32,
    /// Sudut sumber cahaya ala Photoshop (`135°` = cahaya dari kiri-atas -> bayangan jatuh ke kanan-bawah).
    pub angle_deg: f32,
    pub distance_mm: f64,
    pub blur_mm: f64,
}

impl Default for DropShadowStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: [0, 0, 0, 255],
            opacity: 0.42,
            angle_deg: 135.0,
            distance_mm: 2.0,
            blur_mm: 3.0,
        }
    }
}

impl DropShadowStyle {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.opacity.is_finite() {
            self.opacity = 0.42;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        if !self.angle_deg.is_finite() {
            self.angle_deg = 135.0;
        }
        self.angle_deg = self.angle_deg.rem_euclid(360.0);
        if !self.distance_mm.is_finite() {
            self.distance_mm = 2.0;
        }
        self.distance_mm = self.distance_mm.clamp(0.0, 30.0);
        if !self.blur_mm.is_finite() {
            self.blur_mm = 3.0;
        }
        self.blur_mm = self.blur_mm.clamp(0.0, 25.0);
        self
    }

    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.enabled && self.opacity > 0.001 && self.color[3] > 0
    }

    /// Offset jatuhan bayangan `(dx_mm, dy_mm)` menggunakan konvensi sudut cahaya Photoshop.
    #[must_use]
    pub fn offset_mm(&self) -> (f64, f64) {
        let rad = f64::from(self.angle_deg).to_radians();
        (-rad.cos() * self.distance_mm, rad.sin() * self.distance_mm)
    }
}

/// Pengaturan pendar luar (*Outer Glow*) dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OuterGlowStyle {
    pub enabled: bool,
    pub color: [u8; 4],
    pub opacity: f32,
    pub size_mm: f64,
}

impl Default for OuterGlowStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: [255, 255, 255, 255],
            opacity: 0.65,
            size_mm: 3.0,
        }
    }
}

impl OuterGlowStyle {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.opacity.is_finite() {
            self.opacity = 0.65;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        if !self.size_mm.is_finite() {
            self.size_mm = 3.0;
        }
        self.size_mm = self.size_mm.clamp(0.0, 25.0);
        self
    }

    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.enabled && self.size_mm > 0.01 && self.opacity > 0.001 && self.color[3] > 0
    }
}

/// Pengaturan lapisan warna rata (*Color Overlay*) non-destruktif.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorOverlayStyle {
    pub enabled: bool,
    pub color: [u8; 4],
    pub opacity: f32,
}

impl Default for ColorOverlayStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: [38, 108, 210, 255],
            opacity: 0.35,
        }
    }
}

impl ColorOverlayStyle {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.opacity.is_finite() {
            self.opacity = 0.35;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self
    }

    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.enabled && self.opacity > 0.001 && self.color[3] > 0
    }
}

/// Gaya layer non-destruktif lengkap (**Blending Options / Layer Style**).
/// Disimpan langsung pada `Layer` dengan `#[serde(default)]` agar file `.dmps` lama tetap kompatibel 100%.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerStyle {
    pub opacity: f32,
    pub corner_radius_mm: f64,
    pub stroke: StrokeStyle,
    pub drop_shadow: DropShadowStyle,
    pub outer_glow: OuterGlowStyle,
    pub color_overlay: ColorOverlayStyle,
}

impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            corner_radius_mm: 0.0,
            stroke: StrokeStyle::default(),
            drop_shadow: DropShadowStyle::default(),
            outer_glow: OuterGlowStyle::default(),
            color_overlay: ColorOverlayStyle::default(),
        }
    }
}

impl LayerStyle {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.opacity.is_finite() {
            self.opacity = 1.0;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        if !self.corner_radius_mm.is_finite() {
            self.corner_radius_mm = 0.0;
        }
        self.corner_radius_mm = self.corner_radius_mm.clamp(0.0, 100.0);
        self.stroke = self.stroke.sanitized();
        self.drop_shadow = self.drop_shadow.sanitized();
        self.outer_glow = self.outer_glow.sanitized();
        self.color_overlay = self.color_overlay.sanitized();
        self
    }

    /// Mengembalikan `true` jika layer sedang memiliki minimal satu efek aktif (untuk badge `fx` & skip render).
    #[must_use]
    pub const fn has_active_effects(&self) -> bool {
        self.opacity < 0.999
            || self.corner_radius_mm > 0.01
            || self.stroke.is_visible()
            || self.drop_shadow.is_visible()
            || self.outer_glow.is_visible()
            || self.color_overlay.is_visible()
    }

    /// Radius sudut efektif dalam milimeter, dijepit agar tidak melebihi setengah sisi terpendek layer.
    #[must_use]
    pub fn clamped_corner_radius_mm(&self, width_mm: f64, height_mm: f64) -> f64 {
        self.corner_radius_mm
            .clamp(0.0, (width_mm.min(height_mm) * 0.5).max(0.0))
    }

    /// Kunci cache kompak untuk efek piksel gambar (Opacity, Corner Radius, Color Overlay) pada ekspor/cetak.
    #[must_use]
    pub fn image_pixel_cache_key(
        &self,
        width_mm: f64,
        height_mm: f64,
        has_polaroid: bool,
    ) -> (u16, u16, bool, [u8; 4], u16) {
        let op = (self.opacity.clamp(0.0, 1.0) * 1000.0).round() as u16;
        let cr = if has_polaroid {
            0
        } else {
            (self.clamped_corner_radius_mm(width_mm, height_mm) * 100.0).round() as u16
        };
        let ov_on = self.color_overlay.is_visible();
        let ov_col = if ov_on {
            self.color_overlay.color
        } else {
            [0, 0, 0, 0]
        };
        let ov_op = if ov_on {
            (self.color_overlay.opacity.clamp(0.0, 1.0) * 1000.0).round() as u16
        } else {
            0
        };
        (op, cr, ov_on, ov_col, ov_op)
    }

    /// Menghitung warna teks efektif setelah penerapan Color Overlay & Opacity.
    #[must_use]
    pub fn effective_text_rgba(&self, base_rgba: [u8; 4]) -> [u8; 4] {
        let mut r = f32::from(base_rgba[0]);
        let mut g = f32::from(base_rgba[1]);
        let mut b = f32::from(base_rgba[2]);
        if self.color_overlay.is_visible() {
            let oa = (self.color_overlay.opacity
                * (f32::from(self.color_overlay.color[3]) / 255.0))
                .clamp(0.0, 1.0);
            r = r * (1.0 - oa) + f32::from(self.color_overlay.color[0]) * oa;
            g = g * (1.0 - oa) + f32::from(self.color_overlay.color[1]) * oa;
            b = b * (1.0 - oa) + f32::from(self.color_overlay.color[2]) * oa;
        }
        let a = (f32::from(base_rgba[3]) * self.opacity.clamp(0.0, 1.0))
            .round()
            .clamp(0.0, 255.0) as u8;
        [
            r.round().clamp(0.0, 255.0) as u8,
            g.round().clamp(0.0, 255.0) as u8,
            b.round().clamp(0.0, 255.0) as u8,
            a,
        ]
    }
}

/// Menerapkan **Color Overlay**, **Corner Radius** (anti-aliased), dan **Opacity** ke gambar RGBA
/// secara non-destruktif (untuk Ekspor PDF resolusi penuh & Cetak Windows GDI).
#[must_use]
pub fn apply_image_layer_style_rgba(
    src: &RgbaImage,
    style: &LayerStyle,
    width_mm: f64,
    height_mm: f64,
) -> RgbaImage {
    let mut out = src.clone();
    let (w, h) = out.dimensions();
    if w == 0 || h == 0 {
        return out;
    }

    let overlay_on = style.color_overlay.is_visible();
    let overlay_rgb = [
        f32::from(style.color_overlay.color[0]),
        f32::from(style.color_overlay.color[1]),
        f32::from(style.color_overlay.color[2]),
    ];
    let overlay_a = (style.color_overlay.opacity
        * (f32::from(style.color_overlay.color[3]) / 255.0))
        .clamp(0.0, 1.0);

    let radius_mm = style.clamped_corner_radius_mm(width_mm, height_mm);
    let px_per_mm_x = f64::from(w) / width_mm.max(0.001);
    let px_per_mm_y = f64::from(h) / height_mm.max(0.001);
    let rx = (radius_mm * px_per_mm_x) as f32;
    let ry = (radius_mm * px_per_mm_y) as f32;
    let has_round = rx > 0.5 && ry > 0.5;
    let opacity = style.opacity.clamp(0.0, 1.0);

    if !overlay_on && !has_round && opacity >= 0.999 {
        return out;
    }

    let wf = w as f32;
    let hf = h as f32;
    let inv_rx = if has_round { 1.0 / rx } else { 0.0 };
    let inv_ry = if has_round { 1.0 / ry } else { 0.0 };

    for (x, y, px) in out.enumerate_pixels_mut() {
        let mut a_scale = opacity;

        if has_round {
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            let dx = if cx < rx {
                rx - cx
            } else if cx > wf - rx {
                cx - (wf - rx)
            } else {
                0.0
            };
            let dy = if cy < ry {
                ry - cy
            } else if cy > hf - ry {
                cy - (hf - ry)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 {
                // Jarak sudut elips ternormalisasi dengan anti-aliasing halus 1 px
                let nx = dx * inv_rx;
                let ny = dy * inv_ry;
                let dist = (nx * nx + ny * ny).sqrt();
                let aa_step = (inv_rx.max(inv_ry)).max(0.001);
                let coverage = ((1.0 - dist) / aa_step + 0.5).clamp(0.0, 1.0);
                a_scale *= coverage;
            }
        }

        if overlay_on && px[3] > 0 {
            let inv = 1.0 - overlay_a;
            px[0] = (f32::from(px[0]) * inv + overlay_rgb[0] * overlay_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[1] = (f32::from(px[1]) * inv + overlay_rgb[1] * overlay_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[2] = (f32::from(px[2]) * inv + overlay_rgb[2] * overlay_a)
                .round()
                .clamp(0.0, 255.0) as u8;
        }

        px[3] = (f32::from(px[3]) * a_scale).round().clamp(0.0, 255.0) as u8;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn layer_style_default_tidak_aktif_dan_sanitasi_menjepit_nilai_ekstrem() {
        let def = LayerStyle::default();
        assert!(!def.has_active_effects());

        let dirty = LayerStyle {
            opacity: f32::NAN,
            corner_radius_mm: 999.0,
            stroke: StrokeStyle {
                enabled: true,
                width_mm: -5.0,
                opacity: 2.0,
                ..StrokeStyle::default()
            },
            drop_shadow: DropShadowStyle {
                enabled: true,
                angle_deg: -45.0,
                distance_mm: 90.0,
                blur_mm: -3.0,
                opacity: 0.5,
                color: [0, 0, 0, 255],
            },
            outer_glow: OuterGlowStyle {
                enabled: true,
                size_mm: 99.0,
                opacity: -1.0,
                color: [255, 255, 255, 255],
            },
            color_overlay: ColorOverlayStyle {
                enabled: true,
                opacity: 1.5,
                color: [10, 20, 30, 255],
            },
        }
        .sanitized();

        assert!((dirty.opacity - 1.0).abs() < 1e-6);
        assert!((dirty.corner_radius_mm - 100.0).abs() < 1e-6);
        assert!((dirty.stroke.width_mm - 0.1).abs() < 1e-6);
        assert!((dirty.drop_shadow.angle_deg - 315.0).abs() < 1e-4);
        assert!((dirty.drop_shadow.distance_mm - 30.0).abs() < 1e-6);
        assert!(dirty.has_active_effects());
    }

    #[test]
    fn sudut_bayangan_135_derajat_jatuh_ke_kanan_bawah() {
        let ds = DropShadowStyle {
            enabled: true,
            angle_deg: 135.0,
            distance_mm: 10.0,
            ..DropShadowStyle::default()
        };
        let (dx, dy) = ds.offset_mm();
        assert!(dx > 7.0 && dx < 7.2);
        assert!(dy > 7.0 && dy < 7.2);
    }

    #[test]
    fn apply_image_layer_style_membuat_sudut_transparan_overlay_dan_opasitas() {
        let img = RgbaImage::from_pixel(100, 100, Rgba([200, 100, 50, 255]));
        let style = LayerStyle {
            opacity: 0.5,
            corner_radius_mm: 10.0,
            color_overlay: ColorOverlayStyle {
                enabled: true,
                color: [0, 0, 255, 255],
                opacity: 0.5,
            },
            ..LayerStyle::default()
        };
        let out = apply_image_layer_style_rgba(&img, &style, 40.0, 40.0);

        // Sudut (0, 0) harus terpotong transparan akibat corner radius 10 mm
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        // Pusat (50, 50) bercampur warna biru 50% dan opasitas 50%
        let center = out.get_pixel(50, 50);
        assert!((i16::from(center[0]) - 100).abs() <= 1);
        assert!((i16::from(center[2]) - 153).abs() <= 2);
        assert!((i16::from(center[3]) - 128).abs() <= 1);
    }
}
