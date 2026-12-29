//! Algoritma Susun Otomatis (Auto-Layout) untuk:
//! 1) Menata semua layer rapi di dalam margin.
//! 2) Memperbanyak 1 foto dalam grid dari awal.
//! 3) Melanjutkan duplikat dari foto terakhir yang diklik di area kosong kertas tanpa menumpuk.
//!
//! Modul ini tidak boleh bergantung pada `egui`.

use crate::core::document::{LayerId, RectMm};

/// Persegi area yang sudah ditempati oleh satu layer di kertas (dalam milimeter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OccupiedRectMm {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl OccupiedRectMm {
    /// Mengecek apakah persegi ini bertabrakan dengan persegi lain (dengan toleransi pembulatan kecil).
    #[must_use]
    pub fn overlaps(&self, other: &Self, tolerance_mm: f64) -> bool {
        let tol = tolerance_mm.max(0.0);
        let overlap_x = self.x < other.x + other.width - tol && other.x < self.x + self.width - tol;
        let overlap_y =
            self.y < other.y + other.height - tol && other.y < self.y + self.height - tol;
        overlap_x && overlap_y
    }
}

/// Opsi penyusunan otomatis dalam milimeter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoLayoutOptions {
    /// Jarak antar foto (horizontal & vertikal) dalam milimeter.
    pub gap_mm: f64,
    /// Pusatkan blok hasil susunan di tengah area cetak.
    pub center_in_printable_area: bool,
}

impl Default for AutoLayoutOptions {
    fn default() -> Self {
        Self {
            gap_mm: 3.0,
            center_in_printable_area: true,
        }
    }
}

/// Hasil perhitungan Susun Otomatis (mode Susun Semua Layer).
#[derive(Debug, Clone, PartialEq)]
pub struct ShelfLayoutResult {
    /// Daftar `(layer_id, x_mm, y_mm)` yang berhasil ditempatkan di dalam area cetak.
    pub placements: Vec<(LayerId, f64, f64)>,
    /// Jumlah layer yang tidak muat di dalam kertas.
    pub overflow_count: usize,
}

/// Menyusun daftar item `(layer_id, width_mm, height_mm)` secara berbaris (shelf packing)
/// di dalam `printable_area` dengan jarak `options.gap_mm`.
#[must_use]
pub fn compute_shelf_layout(
    items: &[(LayerId, f64, f64)],
    printable_area: RectMm,
    options: AutoLayoutOptions,
) -> ShelfLayoutResult {
    let gap = options.gap_mm.max(0.0);
    let mut placements = Vec::new();
    let mut overflow_count = 0_usize;

    let max_x = printable_area.x + printable_area.width;
    let max_y = printable_area.y + printable_area.height;

    let mut cur_x = printable_area.x;
    let mut cur_y = printable_area.y;
    let mut row_height = 0.0_f64;

    let mut used_max_x = printable_area.x;
    let mut used_max_y = printable_area.y;

    for &(id, w, h) in items {
        let w = w.max(1.0);
        let h = h.max(1.0);

        if w > printable_area.width + 1e-6 || h > printable_area.height + 1e-6 {
            overflow_count += 1;
            continue;
        }

        if cur_x > printable_area.x + 1e-6 && cur_x + w > max_x + 1e-6 {
            cur_x = printable_area.x;
            cur_y += row_height + gap;
            row_height = 0.0;
        }

        if cur_y + h > max_y + 1e-6 {
            overflow_count += 1;
            continue;
        }

        placements.push((id, cur_x, cur_y));
        used_max_x = used_max_x.max(cur_x + w);
        used_max_y = used_max_y.max(cur_y + h);

        cur_x += w + gap;
        row_height = row_height.max(h);
    }

    if options.center_in_printable_area && !placements.is_empty() {
        let used_w = used_max_x - printable_area.x;
        let used_h = used_max_y - printable_area.y;
        let offset_x = ((printable_area.width - used_w) / 2.0).max(0.0);
        let offset_y = ((printable_area.height - used_h) / 2.0).max(0.0);
        for (_, x, y) in &mut placements {
            *x += offset_x;
            *y += offset_y;
        }
    }

    ShelfLayoutResult {
        placements,
        overflow_count,
    }
}

/// Menghitung kapasitas maksimum `(kolom, baris, total)` satu ukuran foto di dalam `printable_area`.
#[must_use]
pub fn max_grid_capacity(
    item_w_mm: f64,
    item_h_mm: f64,
    printable_area: RectMm,
    gap_mm: f64,
) -> (usize, usize, usize) {
    if item_w_mm <= 1e-6
        || item_h_mm <= 1e-6
        || printable_area.width + 1e-6 < item_w_mm
        || printable_area.height + 1e-6 < item_h_mm
    {
        return (0, 0, 0);
    }
    let gap = gap_mm.max(0.0);
    let cols = ((printable_area.width + gap + 1e-6) / (item_w_mm + gap)).floor() as usize;
    let rows = ((printable_area.height + gap + 1e-6) / (item_h_mm + gap)).floor() as usize;
    (cols, rows, cols.saturating_mul(rows))
}

/// Menghitung daftar koordinat `(x_mm, y_mm)` untuk memperbanyak satu foto sebanyak `count`
/// dari awal di dalam `printable_area`.
#[must_use]
pub fn compute_grid_repeat_positions(
    item_w_mm: f64,
    item_h_mm: f64,
    count: usize,
    printable_area: RectMm,
    options: AutoLayoutOptions,
) -> Vec<(f64, f64)> {
    let (cols, _rows, max_total) =
        max_grid_capacity(item_w_mm, item_h_mm, printable_area, options.gap_mm);
    if cols == 0 || max_total == 0 || count == 0 {
        return Vec::new();
    }

    let actual_count = count.min(max_total);
    let gap = options.gap_mm.max(0.0);

    let used_cols = actual_count.min(cols);
    let used_rows = actual_count.div_ceil(cols);
    let total_w = used_cols as f64 * item_w_mm + (used_cols.saturating_sub(1) as f64) * gap;
    let total_h = used_rows as f64 * item_h_mm + (used_rows.saturating_sub(1) as f64) * gap;

    let (offset_x, offset_y) = if options.center_in_printable_area {
        (
            ((printable_area.width - total_w) / 2.0).max(0.0),
            ((printable_area.height - total_h) / 2.0).max(0.0),
        )
    } else {
        (0.0, 0.0)
    };

    let mut positions = Vec::with_capacity(actual_count);
    for idx in 0..actual_count {
        let col = idx % cols;
        let row = idx / cols;
        let x = printable_area.x + offset_x + col as f64 * (item_w_mm + gap);
        let y = printable_area.y + offset_y + row as f64 * (item_h_mm + gap);
        positions.push((x, y));
    }
    positions
}

/// Mencari posisi kosong secara horizontal mulai tepat di sebelah kanan foto acuan (`anchor`),
/// lalu berlanjut ke baris berikutnya di dalam `printable_area`, tanpa pernah menumpuk di atas
/// persegi mana pun di `occupied` (yang harus mencakup `anchor` dan seluruh layer lain yang ada).
#[must_use]
pub fn compute_continue_grid_positions(
    anchor: OccupiedRectMm,
    additional_count: usize,
    occupied: &[OccupiedRectMm],
    printable_area: RectMm,
    gap_mm: f64,
) -> Vec<(f64, f64)> {
    if additional_count == 0 || anchor.width <= 1e-6 || anchor.height <= 1e-6 {
        return Vec::new();
    }

    let gap = gap_mm.max(0.0);
    let item_w = anchor.width;
    let item_h = anchor.height;
    let max_x = printable_area.x + printable_area.width;
    let max_y = printable_area.y + printable_area.height;

    // Tentukan garis tepi kiri baris berikutnya: jika sudah ada foto lain yang membentuk grid
    // di dalam area cetak (misal hasil susun yang terpusat), sejajarkan dengan kolom terkiri itu.
    let aligned_left_x = occupied
        .iter()
        .filter(|r| {
            r.x >= printable_area.x - 0.5
                && (r.width - item_w).abs() < 1.0
                && (r.height - item_h).abs() < 1.0
        })
        .map(|r| r.x)
        .reduce(f64::min)
        .unwrap_or(printable_area.x)
        .clamp(printable_area.x, max_x);

    let mut all_occupied: Vec<OccupiedRectMm> = occupied.to_vec();
    let mut results = Vec::new();

    let mut cur_y = anchor.y.max(printable_area.y);
    let mut cur_x = anchor.x + item_w + gap;
    let mut safety_iters = 0_usize;

    while results.len() < additional_count && cur_y + item_h <= max_y + 1e-4 && safety_iters < 4000
    {
        safety_iters += 1;

        if cur_x + item_w > max_x + 1e-4 {
            cur_x = aligned_left_x;
            cur_y += item_h + gap;
            continue;
        }

        let candidate = OccupiedRectMm {
            x: cur_x,
            y: cur_y,
            width: item_w,
            height: item_h,
        };

        // Cek apakah kandidat bertabrakan dengan salah satu layer yang sudah ada.
        // Toleransi 0.2 mm menghindari penolakan palsu karena pembulatan angka desimal.
        if let Some(blocker) = all_occupied.iter().find(|occ| candidate.overlaps(occ, 0.2)) {
            cur_x = (blocker.x + blocker.width + gap).max(cur_x + 1.0);
            continue;
        }

        results.push((cur_x, cur_y));
        all_occupied.push(candidate);
        cur_x += item_w + gap;
    }

    results
}

/// Menghitung berapa banyak lagi salinan tambahan dari `anchor` yang muat di sisa ruang kosong kertas.
#[must_use]
pub fn max_continue_grid_capacity(
    anchor: OccupiedRectMm,
    occupied: &[OccupiedRectMm],
    printable_area: RectMm,
    gap_mm: f64,
) -> usize {
    compute_continue_grid_positions(anchor, 500, occupied, printable_area, gap_mm).len()
}

/// Jenis perataan (Alignment) untuk 1 layer (ke area cetak margin) atau banyak layer (ke batas grup).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerAlignment {
    Left,
    CenterHorizontal,
    Right,
    Top,
    CenterVertical,
    Bottom,
}

impl LayerAlignment {
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Left => "align.left",
            Self::CenterHorizontal => "align.center_h",
            Self::Right => "align.right",
            Self::Top => "align.top",
            Self::CenterVertical => "align.center_v",
            Self::Bottom => "align.bottom",
        }
    }

    #[must_use]
    pub fn label(self) -> String {
        crate::core::i18n::tr(self.label_key())
    }
}

/// Menghitung posisi baru `(layer_id, x_mm, y_mm)` hasil perataan cerdas:
/// - Jika hanya **1 layer** dipilih: diratakan terhadap `printable_area` (batas margin kertas).
/// - Jika **2 atau lebih layer** dipilih: diratakan terhadap batas grup layer yang dipilih.
#[must_use]
pub fn compute_alignment_placements(
    items: &[(LayerId, f64, f64, f64, f64)],
    printable_area: RectMm,
    alignment: LayerAlignment,
) -> Vec<(LayerId, f64, f64)> {
    if items.is_empty() {
        return Vec::new();
    }

    let (ref_min_x, ref_min_y, ref_max_x, ref_max_y) = if items.len() == 1 {
        (
            printable_area.x,
            printable_area.y,
            printable_area.x + printable_area.width,
            printable_area.y + printable_area.height,
        )
    } else {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(_, x, y, w, h) in items {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + w);
            max_y = max_y.max(y + h);
        }
        (min_x, min_y, max_x, max_y)
    };

    let ref_cx = (ref_min_x + ref_max_x) / 2.0;
    let ref_cy = (ref_min_y + ref_max_y) / 2.0;

    items
        .iter()
        .map(|&(id, x, y, w, h)| match alignment {
            LayerAlignment::Left => (id, ref_min_x, y),
            LayerAlignment::CenterHorizontal => (id, ref_cx - w / 2.0, y),
            LayerAlignment::Right => (id, ref_max_x - w, y),
            LayerAlignment::Top => (id, x, ref_min_y),
            LayerAlignment::CenterVertical => (id, x, ref_cy - h / 2.0),
            LayerAlignment::Bottom => (id, x, ref_max_y - h),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a4_printable_area() -> RectMm {
        // A4 = 210 x 297 mm dengan margin seragam 5 mm -> area cetak 200 x 287 mm
        RectMm {
            x: 5.0,
            y: 5.0,
            width: 200.0,
            height: 287.0,
        }
    }

    #[test]
    fn kapasitas_pas_foto_3x4_di_a4_dengan_jarak_3mm_adalah_36() {
        let (cols, rows, total) = max_grid_capacity(30.0, 40.0, a4_printable_area(), 3.0);
        assert_eq!(cols, 6);
        assert_eq!(rows, 6);
        assert_eq!(total, 36);
    }

    #[test]
    fn susun_otomatis_semua_layer_tidak_saling_menumpuk_dan_di_dalam_margin() {
        let area = a4_printable_area();
        let items = vec![
            (LayerId(1), 60.0, 90.0),
            (LayerId(2), 60.0, 90.0),
            (LayerId(3), 60.0, 90.0),
            (LayerId(4), 30.0, 40.0),
            (LayerId(5), 30.0, 40.0),
        ];
        let res = compute_shelf_layout(
            &items,
            area,
            AutoLayoutOptions {
                gap_mm: 4.0,
                center_in_printable_area: true,
            },
        );
        assert_eq!(res.overflow_count, 0);
        assert_eq!(res.placements.len(), 5);

        for (idx, &(_, x, y)) in res.placements.iter().enumerate() {
            let (_, w, h) = items[idx];
            assert!(x >= area.x - 1e-6);
            assert!(y >= area.y - 1e-6);
            assert!(x + w <= area.x + area.width + 1e-6);
            assert!(y + h <= area.y + area.height + 1e-6);
        }

        for i in 0..res.placements.len() {
            for j in (i + 1)..res.placements.len() {
                let (_, x1, y1) = res.placements[i];
                let (_, w1, h1) = items[i];
                let (_, x2, y2) = res.placements[j];
                let (_, w2, h2) = items[j];
                let overlap_x = x1 < x2 + w2 - 1e-6 && x2 < x1 + w1 - 1e-6;
                let overlap_y = y1 < y2 + h2 - 1e-6 && y2 < y1 + h1 - 1e-6;
                assert!(
                    !(overlap_x && overlap_y),
                    "layer {i} dan {j} tumpang tindih"
                );
            }
        }
    }

    #[test]
    fn susun_otomatis_melaporkan_overflow_jika_foto_tidak_muat() {
        let area = a4_printable_area();
        let items = vec![
            (LayerId(1), 102.0, 152.0),
            (LayerId(2), 102.0, 152.0),
            (LayerId(3), 102.0, 152.0),
        ];
        let res = compute_shelf_layout(&items, area, AutoLayoutOptions::default());
        assert_eq!(res.placements.len(), 1);
        assert_eq!(res.overflow_count, 2);
    }

    #[test]
    fn grid_perbanyak_menghasilkan_jarak_tepat_dan_muat_di_margin() {
        let area = a4_printable_area();
        let positions = compute_grid_repeat_positions(
            30.0,
            40.0,
            10,
            area,
            AutoLayoutOptions {
                gap_mm: 2.0,
                center_in_printable_area: false,
            },
        );
        assert_eq!(positions.len(), 10);
        assert!((positions[1].0 - positions[0].0 - 32.0).abs() < 1e-6);
        assert!((positions[1].1 - positions[0].1).abs() < 1e-6);
    }

    #[test]
    fn lanjut_duplikat_dari_foto_ke_8_mengisi_ruang_kosong_tanpa_menumpuk() {
        let area = a4_printable_area();
        // Buat 8 foto awal (6 di baris 1, 2 di baris 2) mulai dari kiri-atas area cetak
        let awal = compute_grid_repeat_positions(
            30.0,
            40.0,
            8,
            area,
            AutoLayoutOptions {
                gap_mm: 3.0,
                center_in_printable_area: false,
            },
        );
        let occupied: Vec<OccupiedRectMm> = awal
            .iter()
            .map(|&(x, y)| OccupiedRectMm {
                x,
                y,
                width: 30.0,
                height: 40.0,
            })
            .collect();

        // Klik foto ke-8 (indeks 7, kolom 2 baris 2) lalu gandakan 4 buah lagi
        let foto_8 = occupied[7];
        let tambahan = compute_continue_grid_positions(foto_8, 4, &occupied, area, 3.0);
        assert_eq!(tambahan.len(), 4);

        // Keempatnya harus berada di baris 2 yang sama (y == foto_8.y) di sebelah kanan foto ke-8!
        for (i, &(nx, ny)) in tambahan.iter().enumerate() {
            let expected_x = foto_8.x + (i + 1) as f64 * (30.0 + 3.0);
            assert!((nx - expected_x).abs() < 1e-6);
            assert!((ny - foto_8.y).abs() < 1e-6);
            let cand = OccupiedRectMm {
                x: nx,
                y: ny,
                width: 30.0,
                height: 40.0,
            };
            for occ in &occupied {
                assert!(
                    !cand.overlaps(occ, 0.1),
                    "foto tambahan menumpuk foto lama!"
                );
            }
        }

        // Sisa kapasitas total di A4 dari foto ke-8 = 36 - 8 = 28 foto tambahan!
        let sisa = max_continue_grid_capacity(foto_8, &occupied, area, 3.0);
        assert_eq!(sisa, 28);
    }

    #[test]
    fn alignment_satu_layer_rata_ke_area_margin_kertas() {
        let area = a4_printable_area(); // x: 5..205, y: 5..292
        let one = vec![(LayerId(1), 40.0, 60.0, 30.0, 40.0)];

        let left = compute_alignment_placements(&one, area, LayerAlignment::Left);
        assert!((left[0].1 - 5.0).abs() < 1e-6);
        assert!((left[0].2 - 60.0).abs() < 1e-6);

        let right = compute_alignment_placements(&one, area, LayerAlignment::Right);
        assert!((right[0].1 - 175.0).abs() < 1e-6);

        let center_h = compute_alignment_placements(&one, area, LayerAlignment::CenterHorizontal);
        assert!((center_h[0].1 - 90.0).abs() < 1e-6);

        let bottom = compute_alignment_placements(&one, area, LayerAlignment::Bottom);
        assert!((bottom[0].2 - 252.0).abs() < 1e-6);
    }

    #[test]
    fn alignment_banyak_layer_rata_terhadap_batas_grup() {
        let area = a4_printable_area();
        let group = vec![
            (LayerId(1), 20.0, 30.0, 30.0, 40.0),  // x: 20..50, y: 30..70
            (LayerId(2), 80.0, 100.0, 40.0, 50.0), // x: 80..120, y: 100..150
        ];

        // Rata Kiri -> semua x jadi 20.0 (bukan margin 5.0!)
        let left = compute_alignment_placements(&group, area, LayerAlignment::Left);
        assert!((left[0].1 - 20.0).abs() < 1e-6);
        assert!((left[1].1 - 20.0).abs() < 1e-6);

        // Rata Kanan -> semua sisi kanan di 120.0
        let right = compute_alignment_placements(&group, area, LayerAlignment::Right);
        assert!((right[0].1 - 90.0).abs() < 1e-6);
        assert!((right[1].1 - 80.0).abs() < 1e-6);

        // Rata Tengah Vertikal -> pusat grup y = (30 + 150) / 2 = 90.0
        let center_v = compute_alignment_placements(&group, area, LayerAlignment::CenterVertical);
        assert!((center_v[0].2 - 70.0).abs() < 1e-6);
        assert!((center_v[1].2 - 65.0).abs() < 1e-6);
    }
}
