//! Simpan dan buka file proyek `.dmps` (arsip ZIP berisi `project.json`
//! serta folder `assets/` untuk gambar tempelan clipboard) pada thread terpisah.
//! Modul ini tidak boleh bergantung pada `egui`.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use image::imageops::FilterType;
use image::{ImageFormat, Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::core::color::{ColorAdjustments, apply_color_adjustments_rgba_sized};
use crate::core::crop::CropRect;
use crate::core::document::{
    CutMarksSettings, Document, DocumentSettings, GuideLine, Layer, LayerKind,
};
use crate::core::image_asset::{
    ImageAsset, ImageAssetId, ImageOrigin, PreviewImage, build_preview_rgba,
};

/// Ekstensi standar file proyek DM Studio.
pub const PROJECT_EXTENSION: &str = "dmps";
/// Ekstensi lama yang masih didukung saat membuka file lama.
pub const LEGACY_PROJECT_EXTENSION: &str = "dmstudio";

const FORMAT_VERSION: u32 = 1;
const MANIFEST_FILENAME: &str = "project.json";
const THUMBNAIL_FILENAME: &str = "thumbnail.png";

/// Sumber aset di dalam `project.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
enum SerializedAssetSource {
    FilePath(PathBuf),
    ArchivePng { entry_name: String },
}

/// Metadata satu aset gambar di dalam `project.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SerializedAsset {
    id: ImageAssetId,
    original_width_px: u32,
    original_height_px: u32,
    #[serde(default)]
    default_crop: CropRect,
    #[serde(default)]
    default_color: ColorAdjustments,
    source: SerializedAssetSource,
}

/// Struktur utama file `project.json` di dalam arsip `.dmstudio`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProjectManifest {
    format_version: u32,
    settings: DocumentSettings,
    #[serde(default)]
    cut_marks: CutMarksSettings,
    #[serde(default)]
    guides: Vec<GuideLine>,
    layers: Vec<Layer>,
    assets: Vec<SerializedAsset>,
}

/// Hasil pembukaan proyek `.dmstudio`.
#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub path: PathBuf,
    pub document: Document,
    /// Peringatan non-fatal (misalnya file foto eksternal yang dipindah/dihapus dari disk).
    pub warnings: Vec<String>,
}

/// Hasil pekerjaan simpan / buka proyek dari thread latar belakang.
#[derive(Debug, Clone)]
pub enum ProjectIoEvent {
    Saved {
        path: PathBuf,
        result: Result<(), String>,
    },
    Loaded {
        path: PathBuf,
        result: Result<Box<LoadedProject>, String>,
    },
}

/// Pengelola proses simpan & buka file proyek `.dmstudio` pada thread terpisah.
pub struct BackgroundProjectIo {
    tx: Sender<ProjectIoEvent>,
    rx: Receiver<ProjectIoEvent>,
    pending_jobs: usize,
}

impl Default for BackgroundProjectIo {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundProjectIo {
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            pending_jobs: 0,
        }
    }

    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.pending_jobs > 0
    }

    /// Menyimpan proyek ke disk di thread terpisah.
    pub fn spawn_save(
        &mut self,
        document: Document,
        path: PathBuf,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        self.pending_jobs += 1;
        let tx = self.tx.clone();

        thread::spawn(move || {
            let result = save_project_to_file(&document, &path);
            let _ = tx.send(ProjectIoEvent::Saved { path, result });
            on_complete();
        });
    }

    /// Membuka proyek dari disk (beserta membangun ulang preview paralel) di thread terpisah.
    pub fn spawn_load(&mut self, path: PathBuf, on_complete: impl FnOnce() + Send + 'static) {
        self.pending_jobs += 1;
        let tx = self.tx.clone();

        thread::spawn(move || {
            let result = load_project_from_file(&path).map(Box::new);
            let _ = tx.send(ProjectIoEvent::Loaded { path, result });
            on_complete();
        });
    }

    /// Mengambil semua event simpan/buka yang sudah selesai.
    pub fn poll_events(&mut self) -> Vec<ProjectIoEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            self.pending_jobs = self.pending_jobs.saturating_sub(1);
            events.push(ev);
        }
        events
    }
}

/// Mengecek apakah path berakhiran `.dmps` (atau format lama `.dmstudio`), tidak peka huruf besar/kecil.
#[must_use]
pub fn is_project_file_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case(PROJECT_EXTENSION)
                || ext.eq_ignore_ascii_case(LEGACY_PROJECT_EXTENSION)
        })
}

/// Menyimpan dokumen menjadi satu file arsip `.dmstudio` (ZIP berisi `project.json` + `assets/*.png`).
pub fn save_project_to_file(document: &Document, path: &Path) -> Result<(), String> {
    // Hanya sertakan aset yang benar-benar dipakai oleh layer yang masih ada.
    let used_asset_ids: HashSet<ImageAssetId> = document
        .layers
        .iter()
        .filter_map(|layer| layer.image_asset_id())
        .collect();

    let mut serialized_assets = Vec::new();
    let mut embedded_entries: Vec<(String, Arc<Vec<u8>>)> = Vec::new();

    for &asset_id in &used_asset_ids {
        let Some(asset) = document.assets.get(&asset_id) else {
            continue;
        };
        let source = match &asset.origin {
            ImageOrigin::FilePath(file_path) => SerializedAssetSource::FilePath(file_path.clone()),
            ImageOrigin::EmbeddedPng(png_bytes) => {
                let entry_name = format!("assets/asset_{}.png", asset_id.0);
                embedded_entries.push((entry_name.clone(), Arc::clone(png_bytes)));
                SerializedAssetSource::ArchivePng { entry_name }
            }
        };
        serialized_assets.push(SerializedAsset {
            id: asset.id,
            original_width_px: asset.original_width_px,
            original_height_px: asset.original_height_px,
            default_crop: asset.default_crop,
            default_color: asset.default_color,
            source,
        });
    }
    serialized_assets.sort_by_key(|a| a.id.0);

    let manifest = ProjectManifest {
        format_version: FORMAT_VERSION,
        settings: document.settings.clone(),
        cut_marks: document.cut_marks,
        guides: document.guides.clone(),
        layers: document.layers.clone(),
        assets: serialized_assets,
    };

    let manifest_json = serde_json::to_vec_pretty(&manifest)
        .map_err(|err| format!("Gagal menyusun data proyek: {err}"))?;
    let thumbnail_png = render_project_thumbnail_png(document);

    // Tulis ke file sementara terlebih dahulu lalu ganti file tujuan agar aman jika gagal di tengah jalan.
    let temp_path = path.with_extension("dmps.tmp");
    let write_res = (|| -> Result<(), String> {
        let file = File::create(&temp_path)
            .map_err(|err| format!("Gagal membuat file proyek \"{}\": {err}", path.display()))?;
        let mut zip = ZipWriter::new(file);

        let json_opts =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(MANIFEST_FILENAME, json_opts)
            .map_err(|err| format!("Gagal menulis header proyek: {err}"))?;
        zip.write_all(&manifest_json)
            .map_err(|err| format!("Gagal menulis isi project.json: {err}"))?;

        // PNG sudah terkompresi, jadi Stored jauh lebih cepat tanpa membebani CPU.
        let png_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        if let Some(thumb_bytes) = thumbnail_png
            && zip.start_file(THUMBNAIL_FILENAME, png_opts).is_ok()
        {
            let _ = zip.write_all(&thumb_bytes);
        }
        for (entry_name, png_bytes) in embedded_entries {
            zip.start_file(&entry_name, png_opts)
                .map_err(|err| format!("Gagal menyematkan aset \"{entry_name}\": {err}"))?;
            zip.write_all(png_bytes.as_slice())
                .map_err(|err| format!("Gagal menulis data gambar \"{entry_name}\": {err}"))?;
        }

        zip.finish()
            .map_err(|err| format!("Gagal menyelesaikan arsip proyek: {err}"))?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    // Di Windows, `rename` gagal jika file tujuan sudah ada, jadi hapus tujuan dulu atau fallback copy.
    if path.exists() {
        std::fs::remove_file(path).map_err(|err| {
            let _ = std::fs::remove_file(&temp_path);
            format!("Gagal menimpa file proyek \"{}\": {err}", path.display())
        })?;
    }
    std::fs::rename(&temp_path, path).map_err(|err| {
        let _ = std::fs::remove_file(&temp_path);
        format!("Gagal menyimpan file proyek \"{}\": {err}", path.display())
    })
}

/// Membaca pratinjau mini `thumbnail.png` dari dalam arsip `.dmps` untuk Welcome Screen.
/// Jika file `.dmps` versi lama belum memiliki `thumbnail.png`, fungsi ini otomatis
/// merender pratinjau asli dari isi dokumennya sehingga thumbnail nyata selalu tampil.
#[must_use]
pub fn load_project_thumbnail_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    if let Some(cached) = read_embedded_thumbnail_rgba(path) {
        return Some(cached);
    }
    let loaded = load_project_from_file(path).ok()?;
    let page = render_project_thumbnail_image(&loaded.document);
    let (w, h) = page.dimensions();
    Some((w, h, page.into_raw()))
}

fn read_embedded_thumbnail_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name(THUMBNAIL_FILENAME).ok()?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).ok()?;
    let img = image::load_from_memory_with_format(&bytes, ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Merender pratinjau mini halaman (maks 160 px) memakai preview aset yang sudah ada di memori.
fn render_project_thumbnail_png(document: &Document) -> Option<Vec<u8>> {
    let page = render_project_thumbnail_image(document);
    let mut out = Cursor::new(Vec::new());
    page.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn render_project_thumbnail_image(document: &Document) -> RgbaImage {
    let doc_w = document.width_mm().max(1.0);
    let doc_h = document.height_mm().max(1.0);
    let max_side = 160.0_f64;
    let scale = max_side / doc_w.max(doc_h);
    let canvas_w = (doc_w * scale).round().clamp(24.0, max_side) as u32;
    let canvas_h = (doc_h * scale).round().clamp(24.0, max_side) as u32;

    let mut page = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([255, 255, 255, 255]));

    for layer in &document.layers {
        if !layer.visible {
            continue;
        }
        let dst_x = (layer.x_mm * scale).round() as i32;
        let dst_y = (layer.y_mm * scale).round() as i32;
        let dst_w = (layer.width_mm * scale).round().max(1.0) as u32;
        let dst_h = (layer.height_mm * scale).round().max(1.0) as u32;

        // Jika layer memiliki bingkai Polaroid: gambar kartu luar lalu arahkan isi ke jendela foto
        let (img_x, img_y, img_w, img_h) = if let Some(frame) = &layer.polaroid {
            let fc = frame.frame_color;
            fill_rect_with_border(
                &mut page,
                dst_x,
                dst_y,
                dst_w,
                dst_h,
                Rgba([fc[0], fc[1], fc[2], fc[3]]),
                Rgba([184, 189, 198, 255]),
            );
            let (wx, wy, ww, wh) = frame.photo_window_mm(
                layer.x_mm,
                layer.y_mm,
                layer.width_mm,
                layer.height_mm,
                layer.rotation_quarter,
            );
            (
                (wx * scale).round() as i32,
                (wy * scale).round() as i32,
                (ww * scale).round().max(1.0) as u32,
                (wh * scale).round().max(1.0) as u32,
            )
        } else {
            (dst_x, dst_y, dst_w, dst_h)
        };

        match &layer.kind {
            LayerKind::Image { asset_id } => {
                let Some(asset) = document.assets.get(asset_id) else {
                    continue;
                };
                let Some(preview) = &asset.preview else {
                    continue;
                };
                let Some(mut src_img) = RgbaImage::from_raw(
                    preview.width,
                    preview.height,
                    preview.rgba.as_ref().clone(),
                ) else {
                    continue;
                };

                // Crop
                if !layer.crop.is_full() {
                    let c = layer.crop.clamped();
                    let cx = (c.x * f64::from(preview.width)).floor() as u32;
                    let cy = (c.y * f64::from(preview.height)).floor() as u32;
                    let cw = (c.width * f64::from(preview.width)).round().max(1.0) as u32;
                    let ch = (c.height * f64::from(preview.height)).round().max(1.0) as u32;
                    let cx = cx.min(preview.width.saturating_sub(1));
                    let cy = cy.min(preview.height.saturating_sub(1));
                    let cw = cw.min(preview.width - cx).max(1);
                    let ch = ch.min(preview.height - cy).max(1);
                    src_img = image::imageops::crop_imm(&src_img, cx, cy, cw, ch).to_image();
                }

                // Rotasi & Flip
                src_img = match layer.rotation_quarter % 4 {
                    1 => image::imageops::rotate90(&src_img),
                    2 => image::imageops::rotate180(&src_img),
                    3 => image::imageops::rotate270(&src_img),
                    _ => src_img,
                };
                if layer.flip_h {
                    image::imageops::flip_horizontal_in_place(&mut src_img);
                }
                if layer.flip_v {
                    image::imageops::flip_vertical_in_place(&mut src_img);
                }

                // Warna
                if !layer.color.is_neutral() {
                    let (sw, sh) = src_img.dimensions();
                    let adjusted =
                        apply_color_adjustments_rgba_sized(src_img.as_raw(), sw, sh, layer.color);
                    if let Some(adj_img) = RgbaImage::from_raw(sw, sh, adjusted) {
                        src_img = adj_img;
                    }
                }

                let resized = image::imageops::resize(&src_img, img_w, img_h, FilterType::Triangle);
                blit_rgba(&mut page, &resized, img_x, img_y);
            }
            LayerKind::Placeholder { .. } => {
                fill_rect_with_border(
                    &mut page,
                    img_x,
                    img_y,
                    img_w,
                    img_h,
                    Rgba([232, 238, 246, 255]),
                    Rgba([130, 148, 174, 255]),
                );
            }
            LayerKind::Text(t) => {
                let col = Rgba([t.color[0], t.color[1], t.color[2], 210]);
                fill_rect_with_border(
                    &mut page,
                    dst_x,
                    dst_y + (dst_h / 3) as i32,
                    dst_w,
                    (dst_h / 3).max(2),
                    col,
                    col,
                );
            }
        }
    }

    page
}

fn blit_rgba(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32) {
    let (dw, dh) = dst.dimensions();
    let (sw, sh) = src.dimensions();
    for sy in 0..sh {
        let ty = oy + sy as i32;
        if ty < 0 || ty >= dh as i32 {
            continue;
        }
        for sx in 0..sw {
            let tx = ox + sx as i32;
            if tx < 0 || tx >= dw as i32 {
                continue;
            }
            let p = *src.get_pixel(sx, sy);
            if p[3] >= 250 {
                dst.put_pixel(tx as u32, ty as u32, p);
            } else if p[3] > 0 {
                let a = f32::from(p[3]) / 255.0;
                let bg = *dst.get_pixel(tx as u32, ty as u32);
                let blend = |fg: u8, b: u8| -> u8 {
                    (f32::from(fg) * a + f32::from(b) * (1.0 - a))
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                dst.put_pixel(
                    tx as u32,
                    ty as u32,
                    Rgba([
                        blend(p[0], bg[0]),
                        blend(p[1], bg[1]),
                        blend(p[2], bg[2]),
                        255,
                    ]),
                );
            }
        }
    }
}

fn fill_rect_with_border(
    dst: &mut RgbaImage,
    ox: i32,
    oy: i32,
    w: u32,
    h: u32,
    fill: Rgba<u8>,
    border: Rgba<u8>,
) {
    let (dw, dh) = dst.dimensions();
    for sy in 0..h {
        let ty = oy + sy as i32;
        if ty < 0 || ty >= dh as i32 {
            continue;
        }
        for sx in 0..w {
            let tx = ox + sx as i32;
            if tx < 0 || tx >= dw as i32 {
                continue;
            }
            let is_edge = sx == 0 || sy == 0 || sx + 1 == w || sy + 1 == h;
            dst.put_pixel(tx as u32, ty as u32, if is_edge { border } else { fill });
        }
    }
}

/// Membuka file proyek `.dmstudio` dan membangun ulang preview gambar secara paralel (`rayon`).
pub fn load_project_from_file(path: &Path) -> Result<LoadedProject, String> {
    let file = File::open(path)
        .map_err(|err| format!("Gagal membuka file proyek \"{}\": {err}", path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|err| {
        format!(
            "File \"{}\" bukan file proyek DM Studio yang valid: {err}",
            path.display()
        )
    })?;

    let manifest: ProjectManifest = {
        let mut manifest_file = archive
            .by_name(MANIFEST_FILENAME)
            .map_err(|_| "File proyek tidak memiliki data project.json yang valid.".to_owned())?;
        let mut json_buf = Vec::new();
        manifest_file
            .read_to_end(&mut json_buf)
            .map_err(|err| format!("Gagal membaca project.json: {err}"))?;
        serde_json::from_slice(&json_buf)
            .map_err(|err| format!("Format data proyek rusak atau tidak dikenal: {err}"))?
    };

    if manifest.format_version > FORMAT_VERSION {
        return Err(format!(
            "File proyek ini dibuat dengan versi format lebih baru (v{}).",
            manifest.format_version
        ));
    }

    // Ekstrak seluruh data PNG tertanam dari arsip ZIP terlebih dahulu.
    let mut pending_assets: Vec<(SerializedAsset, ImageOrigin)> = Vec::new();
    let mut warnings = Vec::new();

    for meta in manifest.assets {
        match &meta.source {
            SerializedAssetSource::FilePath(file_path) => {
                pending_assets.push((meta.clone(), ImageOrigin::FilePath(file_path.clone())));
            }
            SerializedAssetSource::ArchivePng { entry_name } => match archive.by_name(entry_name) {
                Ok(mut entry) => {
                    let mut bytes = Vec::new();
                    if let Err(err) = entry.read_to_end(&mut bytes) {
                        warnings.push(format!(
                            "Gagal membaca gambar tertanam \"{entry_name}\": {err}"
                        ));
                    } else {
                        pending_assets
                            .push((meta.clone(), ImageOrigin::EmbeddedPng(Arc::new(bytes))));
                    }
                }
                Err(_) => {
                    warnings.push(format!(
                        "Gambar tertanam \"{entry_name}\" tidak ditemukan di dalam file proyek."
                    ));
                }
            },
        }
    }

    // Bangun ulang preview ringan secara paralel via rayon.
    let built_assets: Vec<(ImageAsset, Option<String>)> = pending_assets
        .into_par_iter()
        .map(|(meta, origin)| {
            let (preview, warn) = build_preview_from_origin(&origin);
            (
                ImageAsset {
                    id: meta.id,
                    origin,
                    original_width_px: meta.original_width_px,
                    original_height_px: meta.original_height_px,
                    default_crop: meta.default_crop,
                    default_color: meta.default_color,
                    preview,
                },
                warn,
            )
        })
        .collect();

    let mut assets_map = HashMap::new();
    for (asset, warn) in built_assets {
        if let Some(w) = warn {
            warnings.push(w);
        }
        assets_map.insert(asset.id, asset);
    }

    let document = Document::from_loaded_parts(
        manifest.settings,
        manifest.cut_marks,
        manifest.guides,
        manifest.layers,
        assets_map,
    )
    .map_err(|err| format!("Data dokumen di file proyek tidak valid: {err}"))?;

    Ok(LoadedProject {
        path: path.to_path_buf(),
        document,
        warnings,
    })
}

fn build_preview_from_origin(origin: &ImageOrigin) -> (Option<PreviewImage>, Option<String>) {
    match origin {
        ImageOrigin::FilePath(path) => {
            if !path.is_file() {
                return (
                    None,
                    Some(format!(
                        "File foto tidak ditemukan (mungkin dipindah/dihapus): {}",
                        path.display()
                    )),
                );
            }
            let decoded = image::ImageReader::open(path)
                .and_then(|r| r.with_guessed_format())
                .map_err(|e| e.to_string())
                .and_then(|r| r.decode().map_err(|e| e.to_string()));
            match decoded {
                Ok(img) => (Some(build_preview_rgba(&img)), None),
                Err(err) => (
                    None,
                    Some(format!(
                        "Gagal memuat ulang foto \"{}\": {err}",
                        path.display()
                    )),
                ),
            }
        }
        ImageOrigin::EmbeddedPng(bytes) => {
            let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Png)
                .or_else(|_| image::load_from_memory(bytes));
            match decoded {
                Ok(img) => (Some(build_preview_rgba(&img)), None),
                Err(err) => (
                    None,
                    Some(format!("Gagal membaca gambar tempelan proyek: {err}")),
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::core::color::ColorAdjustments;
    use crate::core::command::{CommandManager, DocumentCommand};
    use crate::core::crop::CropRect;
    use crate::core::document::{CutMarksStyle, MarginsMm, Orientation, PaperPreset};
    use crate::core::image_asset::LoadedImageData;
    use crate::core::text::{TextAlign, TextLayerData};

    #[test]
    fn simpan_dan_buka_proyek_menjaga_foto_tempelan_crop_warna_teks_dan_garis_potong() {
        let mut doc = Document::default();
        let mut mgr = CommandManager::default();

        // Atur kertas F4 Lanskap
        let settings = DocumentSettings::from_preset(
            "Proyek Uji",
            PaperPreset::F4,
            Orientation::Landscape,
            MarginsMm::uniform(8.0),
            300,
        );
        mgr.execute(&mut doc, DocumentCommand::CreateNewDocument(settings))
            .expect("buat dokumen harus sukses");

        // Tambahkan foto tempelan clipboard (EmbeddedPng)
        let img = image::DynamicImage::new_rgba8(12, 16);
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .expect("encode png harus sukses");

        let loaded = LoadedImageData {
            suggested_name: "Tempelan WA".to_owned(),
            origin: ImageOrigin::EmbeddedPng(Arc::new(png_bytes.clone())),
            original_width_px: 12,
            original_height_px: 16,
            preview: PreviewImage {
                width: 12,
                height: 16,
                rgba: Arc::new(vec![255; 12 * 16 * 4]),
            },
        };
        let foto_out = mgr
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![loaded],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah foto harus sukses");
        let foto_id = *foto_out.focus_layers.last().expect("harus ada id foto");

        // Terapkan crop & warna pada foto
        let crop = CropRect {
            x: 0.1,
            y: 0.1,
            width: 0.7,
            height: 0.8,
        };
        mgr.execute(
            &mut doc,
            DocumentCommand::ApplyLayerCrop {
                layer_id: foto_id,
                crop,
                x_mm: 20.0,
                y_mm: 25.0,
                width_mm: 30.0,
                height_mm: 40.0,
            },
        )
        .expect("crop harus sukses");

        let warna = ColorAdjustments {
            brightness: 15.0,
            contrast: 10.0,
            saturation: -25.0,
            ..Default::default()
        };
        mgr.execute(
            &mut doc,
            DocumentCommand::SetLayerColorAdjustments {
                layer_id: foto_id,
                color: warna,
            },
        )
        .expect("warna harus sukses");

        // Tambahkan layer teks
        let teks = TextLayerData {
            content: "Studio DM\n2026".to_owned(),
            font_family: "Times New Roman".to_owned(),
            font_style: "Bold Italic".to_owned(),
            font_size_pt: 28.0,
            bold: true,
            italic: true,
            alignment: TextAlign::Center,
            color: [200, 10, 10, 255],
        };
        mgr.execute(
            &mut doc,
            DocumentCommand::AddTextLayer {
                text: teks.clone(),
                x_mm: 60.0,
                y_mm: 70.0,
                width_mm: 80.0,
                height_mm: 20.0,
            },
        )
        .expect("tambah teks harus sukses");

        // Aktifkan garis potong
        mgr.execute(
            &mut doc,
            DocumentCommand::SetCutMarks(CutMarksSettings {
                enabled: true,
                style: CutMarksStyle::FullOutline,
                mark_length_mm: 4.0,
                line_width_pt: 0.6,
            }),
        )
        .expect("garis potong harus sukses");

        let temp_file = std::env::temp_dir().join("dm_studio_uji_roundtrip.dmps");
        save_project_to_file(&doc, &temp_file).expect("simpan proyek harus sukses");

        let reopened = load_project_from_file(&temp_file).expect("buka proyek harus sukses");
        let _ = std::fs::remove_file(&temp_file);

        assert!(reopened.warnings.is_empty());
        assert_eq!(reopened.document.settings, doc.settings);
        assert_eq!(reopened.document.cut_marks, doc.cut_marks);
        assert_eq!(reopened.document.layers.len(), 2);
        assert_eq!(reopened.document.layers[0].crop, crop);
        assert_eq!(reopened.document.layers[0].color, warna);
        assert_eq!(reopened.document.layers[1].text_data(), Some(&teks));

        // Pastikan gambar tempelan clipboard ikut tersimpan utuh dan preview terbangun ulang
        let asset_id = reopened.document.layers[0]
            .image_asset_id()
            .expect("layer 0 adalah foto");
        let asset = reopened
            .document
            .asset_by_id(asset_id)
            .expect("aset harus ada");
        assert_eq!(asset.origin, ImageOrigin::EmbeddedPng(Arc::new(png_bytes)));
        assert!(asset.preview.is_some());
    }

    #[test]
    fn buka_file_rusak_mengembalikan_error_ramah() {
        let bad_file = std::env::temp_dir().join("dm_studio_bukan_zip.dmps");
        std::fs::write(&bad_file, b"ini bukan file zip").expect("tulis file uji");
        let res = load_project_from_file(&bad_file);
        let _ = std::fs::remove_file(&bad_file);
        assert!(res.is_err());
    }
}
