//! Mesin perhitungan panel **Transformations** (Posisi, Putar 90°, Skala & Cermin, Ukuran)
//! dengan 9 titik jangkar (*Anchor 3×3*) dan duplikasi berantai (*Copies*).
//! Modul ini sepenuhnya di `src/core/` dan bebas dari `egui`.

use crate::core::document::{LayerId, MIN_LAYER_MM};

/// Batas maksimum jumlah salinan (*Copies*) dalam satu klik `Apply`.
pub const MAX_TRANSFORM_COPIES: usize = 100;

/// Sembilan titik jangkar (3×3) pada kotak pembatas (*bounding box*) objek terpilih.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor9 {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    #[default]
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor9 {
    /// Daftar 9 titik dalam urutan baris 3×3 (kiri-atas ke kanan-bawah).
    pub const GRID: [[Self; 3]; 3] = [
        [Self::TopLeft, Self::TopCenter, Self::TopRight],
        [Self::MiddleLeft, Self::Center, Self::MiddleRight],
        [Self::BottomLeft, Self::BottomCenter, Self::BottomRight],
    ];

    /// Faktor posisi `(fx, fy)` dalam `0.0`, `0.5`, atau `1.0` terhadap sudut kiri-atas kotak.
    #[must_use]
    pub const fn factors(self) -> (f64, f64) {
        match self {
            Self::TopLeft => (0.0, 0.0),
            Self::TopCenter => (0.5, 0.0),
            Self::TopRight => (1.0, 0.0),
            Self::MiddleLeft => (0.0, 0.5),
            Self::Center => (0.5, 0.5),
            Self::MiddleRight => (1.0, 0.5),
            Self::BottomLeft => (0.0, 1.0),
            Self::BottomCenter => (0.5, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }

    /// Arah langkah relatif `(-1, 0, +1)` untuk sumbu X dan Y saat mode `Relative position` aktif.
    #[must_use]
    pub const fn direction_sign(self) -> (i8, i8) {
        match self {
            Self::TopLeft => (-1, -1),
            Self::TopCenter => (0, -1),
            Self::TopRight => (1, -1),
            Self::MiddleLeft => (-1, 0),
            Self::Center => (0, 0),
            Self::MiddleRight => (1, 0),
            Self::BottomLeft => (-1, 1),
            Self::BottomCenter => (0, 1),
            Self::BottomRight => (1, 1),
        }
    }

    /// Nilai `(dx_mm, dy_mm)` otomatis untuk mode `Relative position` berdasarkan ukuran grup.
    #[must_use]
    pub fn relative_step_mm(self, group_w_mm: f64, group_h_mm: f64) -> (f64, f64) {
        let (sx, sy) = self.direction_sign();
        (f64::from(sx) * group_w_mm, f64::from(sy) * group_h_mm)
    }

    /// Koordinat titik jangkar di atas kertas untuk kotak `(min_x, min_y, width, height)`.
    #[must_use]
    pub fn point_on_rect(self, min_x: f64, min_y: f64, w: f64, h: f64) -> (f64, f64) {
        let (fx, fy) = self.factors();
        (min_x + fx * w, min_y + fy * h)
    }
}

/// Jenis operasi yang dieksekusi oleh tombol **Apply** pada panel **Transformations**.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransformOperation {
    /// Pindah / gandakan berderet berdasarkan koordinat relatif atau absolut (mm).
    Position {
        x_mm: f64,
        y_mm: f64,
        relative: bool,
        anchor: Anchor9,
    },
    /// Putar presisi cetak kelipatan 90° (`1` = 90° kanan, `2` = 180°, `3` = 90° kiri).
    RotateQuarter { quarter_cw: u8 },
    /// Ubah skala persentase (`H %`, `V %`) dan/atau cermin horizontal/vertikal terhadap jangkar.
    ScaleMirror {
        scale_h_pct: f64,
        scale_v_pct: f64,
        mirror_h: bool,
        mirror_v: bool,
        anchor: Anchor9,
    },
    /// Ubah ukuran grup terpilih ke lebar & tinggi absolut (mm) terhadap jangkar.
    Size {
        width_mm: f64,
        height_mm: f64,
        anchor: Anchor9,
    },
}

/// Geometri & orientasi satu layer yang menjadi input/output perhitungan transformasi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerTransformSpec {
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotation_quarter: u8,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// Menghitung kotak pembatas (*bounding box*) gabungan `(min_x, min_y, width, height)` dalam mm.
#[must_use]
pub fn group_bounds_mm(items: &[(LayerId, LayerTransformSpec)]) -> Option<(f64, f64, f64, f64)> {
    if items.is_empty() {
        return None;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(_, sp) in items {
        min_x = min_x.min(sp.x_mm);
        min_y = min_y.min(sp.y_mm);
        max_x = max_x.max(sp.x_mm + sp.width_mm);
        max_y = max_y.max(sp.y_mm + sp.height_mm);
    }
    Some((
        min_x,
        min_y,
        (max_x - min_x).max(MIN_LAYER_MM),
        (max_y - min_y).max(MIN_LAYER_MM),
    ))
}

/// Menghitung satu atau beberapa langkah transformasi berantai untuk 1 atau banyak layer terpilih.
///
/// - Jika `copies == 0`: mengembalikan 1 langkah (untuk diterapkan langsung *in-place*).
/// - Jika `copies >= 1`: mengembalikan `copies` langkah berurutan (salinan ke-1 dari asli,
///   salinan ke-2 dari salinan ke-1, dst., dibatasi maksimal `MAX_TRANSFORM_COPIES`).
#[must_use]
pub fn compute_group_transform_steps(
    items: &[(LayerId, LayerTransformSpec)],
    op: TransformOperation,
    copies: usize,
) -> Vec<Vec<(LayerId, LayerTransformSpec)>> {
    if items.is_empty() {
        return Vec::new();
    }

    let step_count = if copies == 0 {
        1
    } else {
        copies.min(MAX_TRANSFORM_COPIES)
    };
    let mut results = Vec::with_capacity(step_count);
    let mut current = items.to_vec();

    // Khusus Position absolut + multi-copies: hitung delta sekali dari posisi awal ke target,
    // lalu ulangi delta tersebut untuk salinan berikutnya.
    let abs_delta = match op {
        TransformOperation::Position {
            x_mm,
            y_mm,
            relative: false,
            anchor,
        } => {
            if let Some((min_x, min_y, gw, gh)) = group_bounds_mm(&current) {
                let (ax, ay) = anchor.point_on_rect(min_x, min_y, gw, gh);
                Some((x_mm - ax, y_mm - ay))
            } else {
                None
            }
        }
        _ => None,
    };

    for _ in 0..step_count {
        let next = apply_single_step(&current, op, abs_delta);
        results.push(next.clone());
        current = next;
    }

    results
}

fn apply_single_step(
    items: &[(LayerId, LayerTransformSpec)],
    op: TransformOperation,
    abs_pos_delta: Option<(f64, f64)>,
) -> Vec<(LayerId, LayerTransformSpec)> {
    let Some((min_x, min_y, gw, gh)) = group_bounds_mm(items) else {
        return Vec::new();
    };

    match op {
        TransformOperation::Position {
            x_mm,
            y_mm,
            relative,
            ..
        } => {
            let (dx, dy) = if relative {
                (
                    if x_mm.is_finite() { x_mm } else { 0.0 },
                    if y_mm.is_finite() { y_mm } else { 0.0 },
                )
            } else {
                abs_pos_delta.unwrap_or((0.0, 0.0))
            };
            items
                .iter()
                .map(|&(id, mut sp)| {
                    sp.x_mm += dx;
                    sp.y_mm += dy;
                    (id, sp)
                })
                .collect()
        }
        TransformOperation::RotateQuarter { quarter_cw } => {
            let q = quarter_cw % 4;
            if q == 0 {
                return items.to_vec();
            }
            let gcx = min_x + gw * 0.5;
            let gcy = min_y + gh * 0.5;
            items
                .iter()
                .map(|&(id, mut sp)| {
                    let lcx = sp.x_mm + sp.width_mm * 0.5;
                    let lcy = sp.y_mm + sp.height_mm * 0.5;
                    let rx = lcx - gcx;
                    let ry = lcy - gcy;
                    let (nx, ny) = match q {
                        1 => (-ry, rx),
                        2 => (-rx, -ry),
                        3 => (ry, -rx),
                        _ => (rx, ry),
                    };
                    if q % 2 == 1 {
                        std::mem::swap(&mut sp.width_mm, &mut sp.height_mm);
                    }
                    sp.x_mm = gcx + nx - sp.width_mm * 0.5;
                    sp.y_mm = gcy + ny - sp.height_mm * 0.5;
                    sp.rotation_quarter = (sp.rotation_quarter + q) % 4;
                    (id, sp)
                })
                .collect()
        }
        TransformOperation::ScaleMirror {
            scale_h_pct,
            scale_v_pct,
            mirror_h,
            mirror_v,
            anchor,
        } => {
            let sx = if scale_h_pct.is_finite() {
                (scale_h_pct / 100.0).clamp(0.05, 50.0)
            } else {
                1.0
            };
            let sy = if scale_v_pct.is_finite() {
                (scale_v_pct / 100.0).clamp(0.05, 50.0)
            } else {
                1.0
            };
            let (ax, ay) = anchor.point_on_rect(min_x, min_y, gw, gh);
            items
                .iter()
                .map(|&(id, mut sp)| {
                    let new_w = (sp.width_mm * sx).max(MIN_LAYER_MM);
                    let new_h = (sp.height_mm * sy).max(MIN_LAYER_MM);

                    sp.x_mm = if mirror_h {
                        ax - (sp.x_mm + sp.width_mm - ax) * sx
                    } else {
                        ax + (sp.x_mm - ax) * sx
                    };
                    sp.y_mm = if mirror_v {
                        ay - (sp.y_mm + sp.height_mm - ay) * sy
                    } else {
                        ay + (sp.y_mm - ay) * sy
                    };
                    sp.width_mm = new_w;
                    sp.height_mm = new_h;

                    // Sesuaikan flip dengan orientasi rotasi layer saat ini (identik dengan FlipLayers)
                    if mirror_h {
                        if sp.rotation_quarter % 2 == 1 {
                            sp.flip_v = !sp.flip_v;
                        } else {
                            sp.flip_h = !sp.flip_h;
                        }
                    }
                    if mirror_v {
                        if sp.rotation_quarter % 2 == 1 {
                            sp.flip_h = !sp.flip_h;
                        } else {
                            sp.flip_v = !sp.flip_v;
                        }
                    }
                    (id, sp)
                })
                .collect()
        }
        TransformOperation::Size {
            width_mm,
            height_mm,
            anchor,
        } => {
            let target_w = if width_mm.is_finite() {
                width_mm.max(MIN_LAYER_MM)
            } else {
                gw
            };
            let target_h = if height_mm.is_finite() {
                height_mm.max(MIN_LAYER_MM)
            } else {
                gh
            };
            let sx = (target_w / gw).clamp(0.01, 100.0);
            let sy = (target_h / gh).clamp(0.01, 100.0);
            let (ax, ay) = anchor.point_on_rect(min_x, min_y, gw, gh);
            items
                .iter()
                .map(|&(id, mut sp)| {
                    sp.x_mm = ax + (sp.x_mm - ax) * sx;
                    sp.y_mm = ay + (sp.y_mm - ay) * sy;
                    sp.width_mm = (sp.width_mm * sx).max(MIN_LAYER_MM);
                    sp.height_mm = (sp.height_mm * sy).max(MIN_LAYER_MM);
                    (id, sp)
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(x: f64, y: f64, w: f64, h: f64) -> LayerTransformSpec {
        LayerTransformSpec {
            x_mm: x,
            y_mm: y,
            width_mm: w,
            height_mm: h,
            rotation_quarter: 0,
            flip_h: false,
            flip_v: false,
        }
    }

    #[test]
    fn posisi_relatif_dan_copies_menggandakan_berderet_presisi() {
        let items = vec![(LayerId(1), spec(10.0, 20.0, 30.0, 40.0))];
        let (dx, dy) = Anchor9::MiddleRight.relative_step_mm(30.0, 40.0);
        assert_eq!((dx, dy), (30.0, 0.0));

        // Tambah jarak potong 2 mm -> 32 mm ke kanan, 3 salinan
        let steps = compute_group_transform_steps(
            &items,
            TransformOperation::Position {
                x_mm: 32.0,
                y_mm: 0.0,
                relative: true,
                anchor: Anchor9::MiddleRight,
            },
            3,
        );
        assert_eq!(steps.len(), 3);
        assert!((steps[0][0].1.x_mm - 42.0).abs() < 1e-6);
        assert!((steps[1][0].1.x_mm - 74.0).abs() < 1e-6);
        assert!((steps[2][0].1.x_mm - 106.0).abs() < 1e-6);
    }

    #[test]
    fn mirror_horizontal_dengan_anchor_kanan_menempel_tepat_di_sebelah_kanan() {
        let items = vec![(LayerId(1), spec(10.0, 20.0, 40.0, 60.0))];
        let steps = compute_group_transform_steps(
            &items,
            TransformOperation::ScaleMirror {
                scale_h_pct: 100.0,
                scale_v_pct: 100.0,
                mirror_h: true,
                mirror_v: false,
                anchor: Anchor9::MiddleRight,
            },
            1,
        );
        assert_eq!(steps.len(), 1);
        let out = steps[0][0].1;
        assert!((out.x_mm - 50.0).abs() < 1e-6);
        assert!((out.y_mm - 20.0).abs() < 1e-6);
        assert!(out.flip_h);
    }

    #[test]
    fn ubah_ukuran_terhadap_anchor_kanan_bawah_menjaga_pojok_kanan_bawah_tetap_diam() {
        let items = vec![(LayerId(1), spec(50.0, 60.0, 40.0, 50.0))];
        // Kanan-bawah awal = (90, 110). Ubah ukuran ke 20 x 25 -> x harus jadi 70, y jadi 85
        let steps = compute_group_transform_steps(
            &items,
            TransformOperation::Size {
                width_mm: 20.0,
                height_mm: 25.0,
                anchor: Anchor9::BottomRight,
            },
            0,
        );
        let out = steps[0][0].1;
        assert!((out.x_mm - 70.0).abs() < 1e-6);
        assert!((out.y_mm - 85.0).abs() < 1e-6);
        assert!((out.width_mm - 20.0).abs() < 1e-6);
        assert!((out.height_mm - 25.0).abs() < 1e-6);
    }
}
