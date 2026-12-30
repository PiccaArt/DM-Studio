//! Ekspor PDF ukuran asli pada resolusi penuh (memakai `krilla`) dan berjalan di thread terpisah.
//! Foto asli dibaca ulang pada resolusi penuh, tidak pernah dimodifikasi.
//! Modul ini tidak boleh bergantung pada `egui`.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat};
use krilla::Document as PdfDocument;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::image::Image as PdfImage;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::text::{Font, TextDirection};

use crate::core::color::{ColorCacheKey, apply_color_adjustments_rgba_sized};
use crate::core::crop::CropRect;
use crate::core::document::{CutMarksSettings, CutMarksStyle, Document, LayerKind};
use crate::core::image_asset::{ImageAsset, ImageAssetId, ImageOrigin};
use crate::core::polaroid::{POLAROID_OUTER_BORDER_MM, POLAROID_OUTER_BORDER_RGBA};
use crate::core::system_fonts::system_font_catalog;
use crate::core::text::{TextAlign, TextLayerData};
use crate::core::units::mm_to_pt;

/// Opsi ekspor PDF.
#[derive(Debug, Clone)]
pub struct PdfExportOptions {
    /// Sertakan garis potong sesuai pengaturan dokumen.
    pub include_cut_marks: bool,
    /// Kualitas JPEG (70–100, bawaan 95) untuk foto tanpa transparansi.
    pub jpeg_quality: u8,
    /// Buka file PDF di aplikasi penampil bawaan Windows setelah selesai.
    pub open_after_export: bool,
    /// Tandai jika ekspor ini dipicu dari menu/pintasan Cetak (`Ctrl+P`).
    pub is_print_flow: bool,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            include_cut_marks: true,
            jpeg_quality: 95,
            open_after_export: true,
            is_print_flow: false,
        }
    }
}

/// Hasil ekspor PDF dari thread latar belakang.
#[derive(Debug, Clone)]
pub struct PdfExportResult {
    pub output_path: PathBuf,
    pub open_after_export: bool,
    pub is_print_flow: bool,
    pub result: Result<(), String>,
}

/// Pengelola ekspor PDF di thread terpisah agar antarmuka tetap responsif.
pub struct BackgroundPdfExporter {
    tx: Sender<PdfExportResult>,
    rx: Receiver<PdfExportResult>,
    pending_jobs: usize,
}

impl Default for BackgroundPdfExporter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundPdfExporter {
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

    /// Menjalankan ekspor PDF di thread terpisah dan memanggil `on_complete` saat selesai.
    pub fn spawn_export(
        &mut self,
        document: Document,
        output_path: PathBuf,
        options: PdfExportOptions,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        self.pending_jobs += 1;
        let tx = self.tx.clone();

        thread::spawn(move || {
            let result = export_document_to_pdf_file(&document, &output_path, &options);
            let _ = tx.send(PdfExportResult {
                output_path,
                open_after_export: options.open_after_export,
                is_print_flow: options.is_print_flow,
                result,
            });
            on_complete();
        });
    }

    /// Mengambil hasil ekspor yang sudah selesai tanpa memblokir thread UI.
    pub fn poll_results(&mut self) -> Vec<PdfExportResult> {
        let mut done = Vec::new();
        while let Ok(res) = self.rx.try_recv() {
            self.pending_jobs = self.pending_jobs.saturating_sub(1);
            done.push(res);
        }
        done
    }
}

/// Membuka file PDF pada aplikasi penampil PDF bawaan sistem operasi (misal Edge / Acrobat)
/// agar pengguna dapat meninjau atau mencetak langsung lewat driver printer.
pub fn open_file_in_system_viewer(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| format!("Gagal membuka PDF di penampil sistem: {err}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Membuka file otomatis hanya didukung pada Windows.".to_owned())
    }
}

/// Menghasilkan byte PDF ukuran asli (resolusi penuh) dari `Document` dan menyimpannya ke disk.
pub fn export_document_to_pdf_file(
    document: &Document,
    output_path: &Path,
    options: &PdfExportOptions,
) -> Result<(), String> {
    let bytes = build_document_pdf_bytes(document, options)?;
    std::fs::write(output_path, bytes).map_err(|err| {
        format!(
            "Gagal menyimpan file PDF ke \"{}\": {err}",
            output_path.display()
        )
    })
}

/// Membangun seluruh byte PDF ukuran asli (1 mm = 72/25.4 pt) di memori.
pub fn build_document_pdf_bytes(
    document: &Document,
    options: &PdfExportOptions,
) -> Result<Vec<u8>, String> {
    let page_w_pt = mm_to_pt(document.width_mm()) as f32;
    let page_h_pt = mm_to_pt(document.height_mm()) as f32;

    let page_settings = PageSettings::from_wh(page_w_pt, page_h_pt)
        .ok_or_else(|| "Ukuran kertas tidak valid untuk ekspor PDF.".to_owned())?;

    let mut pdf_doc = PdfDocument::new();
    let mut page = pdf_doc.start_page_with(page_settings);
    let mut surface = page.surface();

    // Clip seluruh isi halaman agar rapi di dalam batas kertas
    if let Some(clip_path) = rect_path(0.0, 0.0, page_w_pt, page_h_pt) {
        surface.push_clip_path(&clip_path, &FillRule::NonZero);
    }

    // Cache gambar asli (di-decode 1x per asset) dan cache hasil olahan PDF Image
    // sehingga 36 pas foto yang sama tidak menggandakan data gambar di dalam PDF!
    let mut raw_image_cache: HashMap<ImageAssetId, DynamicImage> = HashMap::new();
    type ProcessedImageKey = (
        ImageAssetId,
        (i32, i32, i32, i32),
        ColorCacheKey,
        (u8, bool, bool),
    );
    let mut processed_pdf_images: HashMap<ProcessedImageKey, PdfImage> = HashMap::new();
    let mut font_cache: HashMap<String, Option<Font>> = HashMap::new();

    // 1. Gambar semua layer yang terlihat dari bawah ke atas
    for layer in &document.layers {
        if !layer.visible {
            continue;
        }

        let x_pt = mm_to_pt(layer.x_mm) as f32;
        let y_pt = mm_to_pt(layer.y_mm) as f32;
        let w_pt = mm_to_pt(layer.width_mm) as f32;
        let h_pt = mm_to_pt(layer.height_mm) as f32;
        if w_pt <= 0.1 || h_pt <= 0.1 {
            continue;
        }

        match &layer.kind {
            LayerKind::Image { asset_id } => {
                let Some(asset) = document.asset_by_id(*asset_id) else {
                    continue;
                };

                let crop_key = crop_cache_key(layer.crop);
                let color_key = layer.color.cache_key();
                let orient_key = layer.orientation_cache_key();
                let proc_key = (*asset_id, crop_key, color_key, orient_key);

                let pdf_img = if let Some(cached) = processed_pdf_images.get(&proc_key) {
                    cached.clone()
                } else {
                    let full_img = match raw_image_cache.get(asset_id) {
                        Some(img) => img,
                        None => {
                            let loaded = decode_full_resolution_asset(asset)?;
                            raw_image_cache.entry(*asset_id).or_insert(loaded)
                        }
                    };
                    let built = build_pdf_image_from_full(
                        full_img,
                        layer.crop,
                        layer.color,
                        layer.rotation_quarter,
                        layer.flip_h,
                        layer.flip_v,
                        options.jpeg_quality,
                    )?;
                    processed_pdf_images.insert(proc_key, built.clone());
                    built
                };

                // Jika layer memakai bingkai Polaroid: gambar kertas bingkai vektor & tepi tipis
                let (img_x_pt, img_y_pt, img_w_pt, img_h_pt) = if let Some(frame) = &layer.polaroid
                {
                    let mut card_pb = PathBuilder::new();
                    card_pb.move_to(x_pt, y_pt);
                    card_pb.line_to(x_pt + w_pt, y_pt);
                    card_pb.line_to(x_pt + w_pt, y_pt + h_pt);
                    card_pb.line_to(x_pt, y_pt + h_pt);
                    card_pb.close();
                    if let Some(card_path) = card_pb.finish() {
                        surface.set_fill(Some(Fill {
                            paint: rgb::Color::new(
                                frame.frame_color[0],
                                frame.frame_color[1],
                                frame.frame_color[2],
                            )
                            .into(),
                            opacity: NormalizedF32::new(f32::from(frame.frame_color[3]) / 255.0)
                                .unwrap_or(NormalizedF32::ONE),
                            rule: FillRule::NonZero,
                        }));
                        surface.set_stroke(if frame.outer_border {
                            Some(Stroke {
                                paint: rgb::Color::new(
                                    POLAROID_OUTER_BORDER_RGBA[0],
                                    POLAROID_OUTER_BORDER_RGBA[1],
                                    POLAROID_OUTER_BORDER_RGBA[2],
                                )
                                .into(),
                                width: mm_to_pt(POLAROID_OUTER_BORDER_MM) as f32,
                                line_cap: LineCap::Square,
                                line_join: LineJoin::Miter,
                                ..Default::default()
                            })
                        } else {
                            None
                        });
                        surface.draw_path(&card_path);
                    }

                    let (wx, wy, ww, wh) = frame.photo_window_mm(
                        layer.x_mm,
                        layer.y_mm,
                        layer.width_mm,
                        layer.height_mm,
                        layer.rotation_quarter,
                    );
                    (
                        mm_to_pt(wx) as f32,
                        mm_to_pt(wy) as f32,
                        mm_to_pt(ww) as f32,
                        mm_to_pt(wh) as f32,
                    )
                } else {
                    (x_pt, y_pt, w_pt, h_pt)
                };

                if let Some(size) = Size::from_wh(img_w_pt, img_h_pt) {
                    surface.push_transform(&Transform::from_translate(img_x_pt, img_y_pt));
                    surface.draw_image(pdf_img, size);
                    surface.pop();
                }

                // Gambar teks caption di dagu Polaroid (vektor tajam)
                if let Some(frame) = &layer.polaroid
                    && !frame.caption.trim().is_empty()
                {
                    let (cx, cy, cw, ch) = frame.caption_rect_mm(
                        layer.x_mm,
                        layer.y_mm,
                        layer.width_mm,
                        layer.height_mm,
                        layer.rotation_quarter,
                    );
                    let cap_h_pt = mm_to_pt(ch) as f32;
                    let font_pt = frame.caption_font_size_pt.min((cap_h_pt * 0.65).max(5.0));
                    let cap_data = TextLayerData {
                        content: frame.caption.trim().to_owned(),
                        font_family: frame.caption_font_family.clone(),
                        font_style: "Regular".to_owned(),
                        font_size_pt: font_pt,
                        bold: false,
                        italic: false,
                        color: frame.caption_color,
                        alignment: frame.caption_align,
                    };
                    let top_offset = ((cap_h_pt - font_pt * 1.32) * 0.5).max(0.0);
                    draw_pdf_text_layer(
                        &mut surface,
                        mm_to_pt(cx) as f32,
                        mm_to_pt(cy) as f32 + top_offset,
                        mm_to_pt(cw) as f32,
                        &cap_data,
                        &mut font_cache,
                    );
                }
            }
            LayerKind::Text(text_data) => {
                draw_pdf_text_layer(&mut surface, x_pt, y_pt, w_pt, text_data, &mut font_cache);
            }
            LayerKind::Placeholder { .. } => {
                // Placeholder kosong hanya panduan di kanvas, tidak dicetak ke PDF.
            }
        }
    }

    // 2. Gambar garis potong vektor tajam jika aktif
    if options.include_cut_marks && document.cut_marks.enabled {
        draw_pdf_cut_marks(&mut surface, document, document.cut_marks);
    }

    // Lepas clip halaman
    surface.pop();
    surface.finish();
    page.finish();

    pdf_doc
        .finish()
        .map_err(|err| format!("Gagal menyusun file PDF: {err:?}"))
}

fn crop_cache_key(crop: CropRect) -> (i32, i32, i32, i32) {
    let c = crop.clamped();
    (
        (c.x * 10_000.0).round() as i32,
        (c.y * 10_000.0).round() as i32,
        (c.width * 10_000.0).round() as i32,
        (c.height * 10_000.0).round() as i32,
    )
}

/// Membaca ulang gambar asli pada resolusi penuh (tanpa mengubah file asli).
pub(crate) fn decode_full_resolution_asset(asset: &ImageAsset) -> Result<DynamicImage, String> {
    match &asset.origin {
        ImageOrigin::FilePath(path) => {
            let reader = image::ImageReader::open(path)
                .map_err(|err| format!("Gagal membuka foto asli \"{}\": {err}", path.display()))?
                .with_guessed_format()
                .map_err(|err| {
                    format!(
                        "Gagal mengenali format foto asli \"{}\": {err}",
                        path.display()
                    )
                })?;
            reader
                .decode()
                .map_err(|err| format!("Gagal membaca foto asli \"{}\": {err}", path.display()))
        }
        ImageOrigin::EmbeddedPng(bytes) => {
            image::load_from_memory_with_format(bytes, ImageFormat::Png)
                .or_else(|_| image::load_from_memory(bytes))
                .map_err(|err| {
                    format!("Gagal membaca data gambar tempelan untuk ekspor PDF: {err}")
                })
        }
    }
}

/// Menerapkan orientasi non-destruktif (Rotasi CW 90°/180°/270°, lalu Flip H, lalu Flip V)
/// identik dengan transformasi UV GPU di kanvas dan Print Preview.
pub(crate) fn apply_orientation_to_dynamic_image(
    mut img: DynamicImage,
    rotation_quarter: u8,
    flip_h: bool,
    flip_v: bool,
) -> DynamicImage {
    img = match rotation_quarter % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    if flip_h {
        img = img.fliph();
    }
    if flip_v {
        img = img.flipv();
    }
    img
}

/// Menerapkan Crop, Rotasi/Flip, dan Kecerahan/Kontras/Saturasi pada piksel resolusi penuh,
/// lalu membangun `PdfImage`.
fn build_pdf_image_from_full(
    full_img: &DynamicImage,
    crop: CropRect,
    color: crate::core::color::ColorAdjustments,
    rotation_quarter: u8,
    flip_h: bool,
    flip_v: bool,
    jpeg_quality: u8,
) -> Result<PdfImage, String> {
    let c = crop.clamped();
    let full_w = full_img.width().max(1);
    let full_h = full_img.height().max(1);

    let cropped = if c.is_full() {
        full_img.clone()
    } else {
        let cx = ((c.x * f64::from(full_w)).round() as u32).min(full_w.saturating_sub(1));
        let cy = ((c.y * f64::from(full_h)).round() as u32).min(full_h.saturating_sub(1));
        let cw = ((c.width * f64::from(full_w)).round() as u32)
            .max(1)
            .min(full_w.saturating_sub(cx).max(1));
        let ch = ((c.height * f64::from(full_h)).round() as u32)
            .max(1)
            .min(full_h.saturating_sub(cy).max(1));
        full_img.crop_imm(cx, cy, cw, ch)
    };

    let oriented = apply_orientation_to_dynamic_image(cropped, rotation_quarter, flip_h, flip_v);
    let rgba_img = oriented.to_rgba8();
    let w = rgba_img.width();
    let h = rgba_img.height();
    let raw_rgba = rgba_img.into_raw();

    let final_rgba = if color.is_neutral() {
        raw_rgba
    } else {
        apply_color_adjustments_rgba_sized(&raw_rgba, w, h, color)
    };

    // Cek apakah gambar memiliki transparansi (alpha < 255)
    let (rgba_pixels, _) = final_rgba.as_chunks::<4>();
    let has_transparency = rgba_pixels.iter().any(|px| px[3] < 255);

    if has_transparency {
        Ok(PdfImage::from_rgba8(final_rgba, w, h))
    } else {
        // Konversi ke RGB lalu kompresi JPEG kualitas tinggi agar PDF tetap ringan namun sangat tajam
        let mut rgb_buf = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in rgba_pixels {
            rgb_buf.push(px[0]);
            rgb_buf.push(px[1]);
            rgb_buf.push(px[2]);
        }
        let mut jpeg_bytes = Vec::new();
        let quality = jpeg_quality.clamp(70, 100);
        let mut encoder = JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_bytes), quality);
        encoder
            .encode(&rgb_buf, w, h, image::ExtendedColorType::Rgb8)
            .map_err(|err| format!("Gagal mengodekan foto ke JPEG untuk PDF: {err}"))?;

        PdfImage::from_jpeg(jpeg_bytes.into(), true)
            .map_err(|err| format!("Gagal menyematkan foto ke PDF: {err}"))
    }
}

/// Merender satu Layer Teks sebagai teks vektor tajam pada permukaan PDF.
fn draw_pdf_text_layer(
    surface: &mut krilla::surface::Surface<'_>,
    x_pt: f32,
    y_pt: f32,
    w_pt: f32,
    text: &TextLayerData,
    font_cache: &mut HashMap<String, Option<Font>>,
) {
    let Some(font) = load_pdf_font(&text.font_family, &text.font_style, font_cache) else {
        return;
    };

    let opacity =
        NormalizedF32::new(f32::from(text.color[3]) / 255.0).unwrap_or(NormalizedF32::ONE);
    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(text.color[0], text.color[1], text.color[2]).into(),
        opacity,
        rule: FillRule::NonZero,
    }));

    let font_size = text.font_size_pt.max(6.0);
    let line_height = font_size * 1.32;
    let pad_x = (font_size * 0.2).min(w_pt * 0.1);
    let pad_y = font_size * 0.15;
    // Baseline kira-kira 0.82 * font_size di bawah garis atas baris
    let baseline_offset = font_size * 0.85;
    let avg_char_w = font_size * if text.bold { 0.56 } else { 0.50 };

    for (idx, line) in text.content.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let est_line_w = (line.chars().count() as f32 * avg_char_w).min(w_pt);
        let draw_x = match text.alignment {
            TextAlign::Left => x_pt + pad_x,
            TextAlign::Center => x_pt + ((w_pt - est_line_w) * 0.5).max(0.0),
            TextAlign::Right => (x_pt + w_pt - pad_x - est_line_w).max(x_pt),
        };
        let draw_y = y_pt + pad_y + baseline_offset + idx as f32 * line_height;
        surface.draw_text(
            Point::from_xy(draw_x, draw_y),
            font.clone(),
            font_size,
            line,
            false,
            TextDirection::Auto,
        );
    }
}

/// Memuat file font sistem (`.ttf`/`.otf`/`.ttc`) untuk teks vektor di PDF (dengan cache dan fallback aman).
fn load_pdf_font(
    family: &str,
    style: &str,
    cache: &mut HashMap<String, Option<Font>>,
) -> Option<Font> {
    let key = format!("{family}::{style}");
    if let Some(cached) = cache.get(&key) {
        return cached.clone();
    }

    let mut loaded = None;
    let catalog = system_font_catalog();
    if let Some(face) = catalog.resolve_face(family, style)
        && let Ok(bytes) = std::fs::read(&face.path)
        && let Some(font) = Font::new(bytes.into(), face.face_index)
    {
        loaded = Some(font);
    }

    if loaded.is_none() {
        let fonts_dir = Path::new(r"C:\Windows\Fonts");
        for candidate in ["arial.ttf", "segoeui.ttf", "tahoma.ttf"] {
            let full = fonts_dir.join(candidate);
            if let Ok(bytes) = std::fs::read(&full)
                && let Some(font) = Font::new(bytes.into(), 0)
            {
                loaded = Some(font);
                break;
            }
        }
    }

    cache.insert(key, loaded.clone());
    loaded
}

/// Menggambar garis potong vektor tajam untuk setiap layer foto yang terlihat.
fn draw_pdf_cut_marks(
    surface: &mut krilla::surface::Surface<'_>,
    document: &Document,
    cut_marks: CutMarksSettings,
) {
    let mut pb = PathBuilder::new();
    let mark_len = mm_to_pt(cut_marks.mark_length_mm) as f32;
    let mut has_segments = false;

    for layer in &document.layers {
        if !layer.visible || !layer.is_image() {
            continue;
        }
        let x1 = mm_to_pt(layer.x_mm) as f32;
        let y1 = mm_to_pt(layer.y_mm) as f32;
        let x2 = mm_to_pt(layer.x_mm + layer.width_mm) as f32;
        let y2 = mm_to_pt(layer.y_mm + layer.height_mm) as f32;

        match cut_marks.style {
            CutMarksStyle::FullOutline => {
                pb.move_to(x1, y1);
                pb.line_to(x2, y1);
                pb.line_to(x2, y2);
                pb.line_to(x1, y2);
                pb.close();
                has_segments = true;
            }
            CutMarksStyle::CornerMarks => {
                // Pojok kiri-atas
                pb.move_to(x1 - mark_len, y1);
                pb.line_to(x1, y1);
                pb.move_to(x1, y1 - mark_len);
                pb.line_to(x1, y1);
                // Pojok kanan-atas
                pb.move_to(x2, y1);
                pb.line_to(x2 + mark_len, y1);
                pb.move_to(x2, y1 - mark_len);
                pb.line_to(x2, y1);
                // Pojok kiri-bawah
                pb.move_to(x1 - mark_len, y2);
                pb.line_to(x1, y2);
                pb.move_to(x1, y2);
                pb.line_to(x1, y2 + mark_len);
                // Pojok kanan-bawah
                pb.move_to(x2, y2);
                pb.line_to(x2 + mark_len, y2);
                pb.move_to(x2, y2);
                pb.line_to(x2, y2 + mark_len);
                has_segments = true;
            }
        }
    }

    if !has_segments {
        return;
    }

    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(55, 55, 55).into(),
            width: cut_marks.line_width_pt.clamp(0.2, 3.0),
            miter_limit: 4.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            opacity: NormalizedF32::ONE,
            dash: None,
        }));
        surface.draw_path(&path);
    }
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<krilla::geom::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::core::command::{CommandManager, DocumentCommand};
    use crate::core::image_asset::{LoadedImageData, PreviewImage};

    #[test]
    fn ekspor_pdf_menghasilkan_header_pdf_valid_dengan_foto_teks_dan_garis_potong() {
        let mut doc = Document::default();
        let mut mgr = CommandManager::default();

        // Buat PNG valid 8x8 di memori untuk uji resolusi penuh
        let dyn_img = DynamicImage::new_rgba8(8, 8);
        let mut png_bytes = Vec::new();
        dyn_img
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .expect("encode png uji harus sukses");

        let item = LoadedImageData {
            suggested_name: "Pas Foto Uji".to_owned(),
            origin: ImageOrigin::EmbeddedPng(Arc::new(png_bytes)),
            original_width_px: 8,
            original_height_px: 8,
            preview: PreviewImage {
                width: 8,
                height: 8,
                rgba: Arc::new(vec![255; 8 * 8 * 4]),
            },
        };

        mgr.execute(
            &mut doc,
            DocumentCommand::AddImageLayers {
                items: vec![item],
                anchor_center_mm: None,
            },
        )
        .expect("tambah foto harus sukses");

        mgr.execute(
            &mut doc,
            DocumentCommand::AddTextLayer {
                text: TextLayerData::default(),
                x_mm: 20.0,
                y_mm: 20.0,
                width_mm: 50.0,
                height_mm: 15.0,
            },
        )
        .expect("tambah teks harus sukses");

        mgr.execute(
            &mut doc,
            DocumentCommand::SetCutMarks(CutMarksSettings {
                enabled: true,
                style: CutMarksStyle::CornerMarks,
                mark_length_mm: 3.0,
                line_width_pt: 0.5,
            }),
        )
        .expect("aktifkan garis potong harus sukses");

        let pdf_bytes = build_document_pdf_bytes(&doc, &PdfExportOptions::default())
            .expect("ekspor pdf harus berhasil");
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        assert!(pdf_bytes.len() > 200);
    }
}
