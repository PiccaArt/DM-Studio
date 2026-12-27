//! Area kanvas tengah: menampilkan kertas dokumen, semua layer foto (crop UV + warna),
//! seleksi & pindah layer, ubah ukuran bebas (Ctrl+T), mode Crop non-destruktif (C),
//! context bar melayang yang bisa digeser & diedit langsung (L, Link/Unlink, T),
//! garis margin, penggaris mm, navigasi zoom/geser, serta overlay drag & drop.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::ColorAdjustments;
use crate::core::crop::{
    CropPreset, CropRect, MIN_CROP_NORM, compute_cropped_layer_rect_mm, fit_crop_rect_to_aspect,
    full_image_rect_mm,
};
use crate::core::document::{
    CutMarksSettings, CutMarksStyle, Document, Layer, LayerId, LayerKind, LayerSelectMode,
    MIN_LAYER_MM,
};
use crate::core::i18n::tr;
use crate::core::image_asset::ImageAssetId;
use crate::core::text::{DEFAULT_SAMPLE_TEXT, TextAlign, TextLayerData, estimate_text_box_mm};
use crate::core::units::{mm_to_px_f64, pt_to_mm, px_to_mm};
use crate::ui::fonts::text_font_id;
use crate::ui::shortcuts::ShortcutAction;
use crate::ui::theme;
use crate::ui::toolbar::Tool;

/// Kunci cache tekstur GPU: `(ImageAssetId, ColorAdjustments::cache_key())`.
/// Layer yang berbagi aset dan pengaturan warna yang sama akan berbagi satu tekstur GPU.
pub type TextureCacheKey = (ImageAssetId, (i32, i32, i32));

/// Kerapatan referensi layar (96 DPI) untuk skala zoom 100% (1:1 ukuran fisik).
const SCREEN_REFERENCE_DPI: u32 = 96;

/// Batas zoom minimum (10%) dan maksimum (1600%).
pub const MIN_ZOOM: f32 = 0.10;
pub const MAX_ZOOM: f32 = 16.0;

/// Faktor perubahan setiap langkah zoom tombol / klik.
const ZOOM_STEP_FACTOR: f32 = 1.25;

/// Lebar penggaris tepi dalam egui point.
const RULER_THICKNESS: f32 = 22.0;

/// Ukuran kotak titik pegangan (handle) ubah ukuran / crop.
const HANDLE_SIZE_PT: f32 = 8.5;

/// Jarak deteksi klik pada titik pegangan.
const HANDLE_HIT_RADIUS_PT: f32 = 8.5;

/// 8 titik pegangan ubah ukuran & crop (4 sudut + 4 sisi).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransformHandle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

impl TransformHandle {
    const ALL: [Self; 8] = [
        Self::NorthWest,
        Self::North,
        Self::NorthEast,
        Self::East,
        Self::SouthEast,
        Self::South,
        Self::SouthWest,
        Self::West,
    ];

    fn pos_on_rect(self, rect: Rect) -> Pos2 {
        let c = rect.center();
        match self {
            Self::NorthWest => rect.left_top(),
            Self::North => Pos2::new(c.x, rect.min.y),
            Self::NorthEast => rect.right_top(),
            Self::East => Pos2::new(rect.max.x, c.y),
            Self::SouthEast => rect.right_bottom(),
            Self::South => Pos2::new(c.x, rect.max.y),
            Self::SouthWest => rect.left_bottom(),
            Self::West => Pos2::new(rect.min.x, c.y),
        }
    }

    fn is_corner(self) -> bool {
        matches!(
            self,
            Self::NorthWest | Self::NorthEast | Self::SouthEast | Self::SouthWest
        )
    }

    fn cursor_icon(self) -> CursorIcon {
        match self {
            Self::NorthWest | Self::SouthEast => CursorIcon::ResizeNwSe,
            Self::NorthEast | Self::SouthWest => CursorIcon::ResizeNeSw,
            Self::North | Self::South => CursorIcon::ResizeVertical,
            Self::East | Self::West => CursorIcon::ResizeHorizontal,
        }
    }
}

/// Keadaan mode Ubah Ukuran Bebas (`Ctrl+T`) yang sedang aktif.
#[derive(Debug, Clone)]
pub struct FreeTransformState {
    pub layer_id: LayerId,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub link_aspect: bool,
}

impl FreeTransformState {
    #[must_use]
    pub fn from_layer(layer: &Layer) -> Self {
        Self {
            layer_id: layer.id,
            x_mm: layer.x_mm,
            y_mm: layer.y_mm,
            width_mm: layer.width_mm,
            height_mm: layer.height_mm,
            link_aspect: layer.keep_aspect_ratio,
        }
    }
}

/// Keadaan mode Crop non-destruktif (`C`) yang sedang aktif.
#[derive(Debug, Clone)]
pub struct CropSessionState {
    pub layer_id: LayerId,
    /// Persegi gambar penuh (utuh) dalam milimeter di kertas.
    pub full_rect_mm: (f64, f64, f64, f64),
    pub orig_w_px: u32,
    pub orig_h_px: u32,
    pub crop: CropRect,
    pub preset: CropPreset,
    pub landscape: bool,
    pub apply_preset_size: bool,
    /// Ukuran kustom `(lebar_mm, tinggi_mm)` jika pengguna mengetik langsung di context bar.
    pub custom_size_mm: Option<(f64, f64)>,
    /// Jika `true`, input L dan T di context bar saling menyesuaikan rasio.
    /// Jika `false` (unlink), L dan T berdiri sendiri dan bebas diketik.
    pub link_size_ratio: bool,
}

impl CropSessionState {
    #[must_use]
    pub fn from_layer(layer: &Layer, orig_w_px: u32, orig_h_px: u32) -> Self {
        let full_rect_mm = full_image_rect_mm(
            layer.x_mm,
            layer.y_mm,
            layer.width_mm,
            layer.height_mm,
            layer.crop,
        );
        Self {
            layer_id: layer.id,
            full_rect_mm,
            orig_w_px: orig_w_px.max(1),
            orig_h_px: orig_h_px.max(1),
            crop: layer.crop.clamped(),
            preset: CropPreset::Free,
            landscape: layer.width_mm > layer.height_mm,
            apply_preset_size: true,
            custom_size_mm: None,
            link_size_ratio: false,
        }
    }

    /// Rasio aspek asli foto (`orig_w_px / orig_h_px`).
    #[must_use]
    pub fn orig_aspect(&self) -> f64 {
        f64::from(self.orig_w_px.max(1)) / f64::from(self.orig_h_px.max(1))
    }

    /// Rasio aspek fisik target (`None` jika bebas tanpa kunci rasio).
    #[must_use]
    pub fn target_aspect_ratio(&self) -> Option<f64> {
        if let Some((w, h)) = self.custom_size_mm
            && w > 1e-6
            && h > 1e-6
        {
            return Some(w / h);
        }
        self.preset
            .target_aspect_ratio(self.landscape, self.orig_aspect())
    }

    /// Mengganti preset crop dan otomatis menyesuaikan kotak crop ke rasio target.
    pub fn set_preset(&mut self, preset: CropPreset) {
        self.preset = preset;
        self.custom_size_mm = None;
        self.link_size_ratio = preset != CropPreset::Free;
        if preset.base_size_mm().is_some() {
            self.apply_preset_size = true;
        }
        if let Some(target_aspect) = self.target_aspect_ratio() {
            self.crop =
                fit_crop_rect_to_aspect(self.orig_w_px, self.orig_h_px, target_aspect, self.crop);
        }
    }

    /// Menukar orientasi rasio antara Potret dan Lanskap.
    pub fn toggle_orientation(&mut self) {
        self.landscape = !self.landscape;
        if let Some((w, h)) = self.custom_size_mm {
            self.custom_size_mm = Some((h, w));
        }
        if let Some(target_aspect) = self.target_aspect_ratio() {
            self.crop =
                fit_crop_rect_to_aspect(self.orig_w_px, self.orig_h_px, target_aspect, self.crop);
        }
    }

    /// Mengatur ukuran kustom `(lebar_mm, tinggi_mm)` dari input pengguna di context bar
    /// dan langsung menyesuaikan kotak crop ke rasio `lebar / tinggi`.
    pub fn set_custom_size_mm(&mut self, width_mm: f64, height_mm: f64) {
        let w = width_mm.clamp(MIN_LAYER_MM, 2000.0);
        let h = height_mm.clamp(MIN_LAYER_MM, 2000.0);
        self.preset = CropPreset::Free;
        self.custom_size_mm = Some((w, h));
        self.apply_preset_size = true;
        self.landscape = w > h;
        let target_aspect = w / h;
        self.crop =
            fit_crop_rect_to_aspect(self.orig_w_px, self.orig_h_px, target_aspect, self.crop);
    }

    /// Menghitung posisi & ukuran akhir layer dalam mm jika crop diterapkan sekarang.
    #[must_use]
    pub fn computed_result_rect_mm(&self) -> (f64, f64, f64, f64) {
        let target_size = if let Some((w, h)) = self.custom_size_mm {
            Some((w, h))
        } else if self.apply_preset_size {
            self.preset.size_mm(self.landscape)
        } else {
            None
        };
        compute_cropped_layer_rect_mm(self.full_rect_mm, self.crop, target_size)
    }

    /// Label singkat untuk status bar / panel.
    #[must_use]
    pub fn active_label(&self) -> &'static str {
        if self.custom_size_mm.is_some() {
            "Kustom"
        } else {
            self.preset.short_label()
        }
    }
}

/// Keadaan sesi live penyesuaian Kecerahan, Kontras, Saturasi (`B`).
#[derive(Debug, Clone)]
pub struct ColorSessionState {
    pub layer_id: LayerId,
    pub adjustments: ColorAdjustments,
}

/// Keadaan sesi pembuatan / penyuntingan Layer Teks (`T`).
#[derive(Debug, Clone)]
pub struct TextSessionState {
    /// `None` = membuat layer teks baru; `Some(id)` = mengedit layer teks yang sudah ada.
    pub editing_layer_id: Option<LayerId>,
    pub x_mm: f64,
    pub y_mm: f64,
    pub data: TextLayerData,
    pub focus_requested: bool,
}

impl TextSessionState {
    /// Membuat sesi teks baru di posisi `(x_mm, y_mm)` dengan gaya teks bawaan.
    #[must_use]
    pub fn new_at(x_mm: f64, y_mm: f64, style: &TextLayerData) -> Self {
        let mut data = style.clone();
        data.content = DEFAULT_SAMPLE_TEXT.to_owned();
        Self {
            editing_layer_id: None,
            x_mm,
            y_mm,
            data,
            focus_requested: true,
        }
    }

    /// Membuka sesi edit untuk layer teks yang sudah ada.
    #[must_use]
    pub fn edit_layer(layer: &Layer, data: &TextLayerData) -> Self {
        Self {
            editing_layer_id: Some(layer.id),
            x_mm: layer.x_mm,
            y_mm: layer.y_mm,
            data: data.clone(),
            focus_requested: true,
        }
    }
}

/// Keadaan seret aktif di kanvas (pindah satu/banyak layer, marquee select, transformasi, atau crop).
#[derive(Debug, Clone)]
enum ActiveCanvasDrag {
    MoveLayers {
        layer_ids: Vec<LayerId>,
        clicked_layer_id: LayerId,
        narrow_on_click: bool,
        start_pointer_mm: (f64, f64),
        current_dx_mm: f64,
        current_dy_mm: f64,
    },
    MarqueeSelect {
        start_mm: (f64, f64),
        current_mm: (f64, f64),
        additive: bool,
    },
    FreeTransformMove {
        start_pointer_mm: (f64, f64),
        orig_x_mm: f64,
        orig_y_mm: f64,
    },
    FreeTransformResize {
        handle: TransformHandle,
        start_pointer_mm: (f64, f64),
        orig_x_mm: f64,
        orig_y_mm: f64,
        orig_w_mm: f64,
        orig_h_mm: f64,
    },
    CropMove {
        start_pointer_mm: (f64, f64),
        orig_crop: CropRect,
    },
    CropResize {
        handle: TransformHandle,
        start_pointer_mm: (f64, f64),
        orig_crop: CropRect,
    },
}

/// Aksi yang dipilih dari Menu Klik Kanan (Context Menu) di kanvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContextMenuAction {
    RotateCw90,
    RotateCcw90,
    Rotate180,
    FlipHorizontal,
    FlipVertical,
    FreeTransform(LayerId),
    Crop(LayerId),
    ResetCrop(LayerId),
    ColorAdjust(LayerId),
    EditText(LayerId),
    FillPlaceholderFromFile(LayerId),
    ClearToPlaceholder(LayerId),
    OpenPlaceholderDialog,
    CenterOnPaper(LayerId),
    MoveOrder { layer_id: LayerId, delta: isize },
    MoveOrderExtreme { layer_id: LayerId, to_top: bool },
    ToggleLocked { layer_id: LayerId, locked: bool },
    DuplicateSelected,
    CopySelected,
    CutSelected,
    DeleteSelected,
    PasteFromClipboard,
    ImportPhotos,
    PlaceNewTextAt { x_mm: f64, y_mm: f64 },
    SelectAll,
    AutoLayout,
}

/// Keadaan popup Menu Klik Kanan yang sedang terbuka di kanvas.
#[derive(Debug, Clone, Copy)]
struct CanvasContextMenuState {
    screen_pos: Pos2,
    paper_mm: (f64, f64),
}

/// Aksi/kejadian dari interaksi pengguna di kanvas.
#[derive(Debug, Clone)]
pub enum CanvasEvent {
    None,
    /// Mengatur daftar layer terpilih (atau menambahkan ke seleksi jika `additive == true`).
    SetSelection {
        layer_ids: Vec<LayerId>,
        additive: bool,
    },
    /// Memilih layer dengan mode standar (Klik biasa, Ctrl+Klik, Shift+Klik, Ctrl+Shift+Klik).
    SelectLayer {
        layer_id: LayerId,
        mode: LayerSelectMode,
    },
    StartFreeTransform(LayerId),
    /// Menerapkan pergeseran satu atau banyak layer sekaligus dalam 1 langkah Undo.
    CommitMoveLayersDelta {
        layer_ids: Vec<LayerId>,
        dx_mm: f64,
        dy_mm: f64,
    },
    ConfirmFreeTransform,
    CancelFreeTransform,
    ConfirmCrop,
    CancelCrop,
    PlaceNewTextAt {
        x_mm: f64,
        y_mm: f64,
    },
    EditTextLayer(LayerId),
    ConfirmTextEdit,
    CancelTextEdit,
    ContextAction(ContextMenuAction),
    NotifyLockedLayer,
}

/// Satuan tampilan penggaris dan koordinat kursor (penyimpanan dokumen tetap dalam milimeter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulerUnit {
    #[default]
    Mm,
    Cm,
}

impl RulerUnit {
    pub const ALL: [Self; 2] = [Self::Mm, Self::Cm];

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
        }
    }

    #[must_use]
    pub const fn menu_label(self) -> &'static str {
        match self {
            Self::Mm => "Milimeter (mm)",
            Self::Cm => "Sentimeter (cm)",
        }
    }

    #[must_use]
    pub const fn mm_per_unit(self) -> f32 {
        match self {
            Self::Mm => 1.0,
            Self::Cm => 10.0,
        }
    }
}

/// State tampilan (kamera) dan interaksi kanvas.
#[derive(Debug, Clone)]
pub struct CanvasView {
    /// Faktor skala (`1.0` = 100%).
    pub zoom: f32,
    /// Pergeseran pusat kertas terhadap pusat viewport kanvas (dalam egui point).
    pub pan_offset: Vec2,
    /// Jika `true`, kanvas otomatis menyesuaikan zoom agar kertas pas layar pada frame berikutnya.
    pub needs_fit: bool,
    /// Tampilkan garis putus-putus batas margin di atas kertas.
    pub show_margin_guides: bool,
    /// Tampilkan penggaris di tepi atas dan kiri kanvas.
    pub show_rulers: bool,
    /// Satuan tampilan penggaris dan koordinat kursor (`mm` atau `cm`).
    pub ruler_unit: RulerUnit,
    /// Apakah popup pilihan satuan penggaris (`mm` / `cm`) sedang terbuka.
    ruler_unit_menu_open: bool,
    /// Posisi kursor terakhir dalam koordinat kertas (mm), jika berada di atas kanvas.
    pub cursor_mm: Option<(f64, f64)>,
    /// Ukuran area tampilan kanvas terakhir.
    last_view_size: Vec2,
    /// Persegi area kanvas terakhir (untuk konversi posisi drop file dari Explorer).
    last_canvas_rect: Rect,
    /// Persegi kertas terakhir di layar (untuk konversi posisi drop file dari Explorer).
    last_paper_rect: Rect,
    /// Seret layer / handle yang sedang berlangsung.
    active_drag: Option<ActiveCanvasDrag>,
    /// Posisi context bar Crop yang bisa digeser-geser pengguna.
    crop_bar_pos: Option<Pos2>,
    /// Posisi context bar Ubah Ukuran Bebas yang bisa digeser-geser pengguna.
    transform_bar_pos: Option<Pos2>,
    /// Posisi jendela editor teks melayang yang bisa digeser-geser pengguna.
    text_editor_pos: Option<Pos2>,
    /// Popup Menu Klik Kanan di kanvas jika sedang terbuka.
    context_menu: Option<CanvasContextMenuState>,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_offset: Vec2::ZERO,
            needs_fit: true,
            show_margin_guides: true,
            show_rulers: true,
            ruler_unit: RulerUnit::Mm,
            ruler_unit_menu_open: false,
            cursor_mm: None,
            last_view_size: Vec2::new(800.0, 600.0),
            last_canvas_rect: Rect::NOTHING,
            last_paper_rect: Rect::NOTHING,
            active_drag: None,
            crop_bar_pos: None,
            transform_bar_pos: None,
            text_editor_pos: None,
            context_menu: None,
        }
    }
}

impl CanvasView {
    /// Jumlah egui point per 1 mm pada tingkat zoom saat ini.
    #[must_use]
    pub fn pt_per_mm(&self) -> f32 {
        (mm_to_px_f64(1.0, SCREEN_REFERENCE_DPI) as f32) * self.zoom
    }

    /// Tingkat zoom dalam persen (misalnya `100.0` untuk 100%).
    #[must_use]
    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }

    /// Meminta kanvas menyesuaikan kertas agar pas di layar.
    pub fn request_fit(&mut self) {
        self.needs_fit = true;
    }

    /// Mengatur zoom ke 100% dan memusatkan kertas.
    pub fn set_actual_size(&mut self) {
        self.zoom = 1.0;
        self.pan_offset = Vec2::ZERO;
        self.needs_fit = false;
    }

    /// Memperbesar zoom satu langkah di pusat tampilan.
    pub fn zoom_in(&mut self) {
        self.set_zoom_around_center(self.zoom * ZOOM_STEP_FACTOR);
    }

    /// Memperkecil zoom satu langkah di pusat tampilan.
    pub fn zoom_out(&mut self) {
        self.set_zoom_around_center(self.zoom / ZOOM_STEP_FACTOR);
    }

    /// Membatalkan operasi seret aktif (misalnya saat dokumen diganti atau undo).
    pub fn cancel_active_drag(&mut self) {
        self.active_drag = None;
    }

    /// Mereset posisi tersimpan context bar agar muncul di posisi default yang rapi pada sesi baru.
    pub fn reset_context_bars(&mut self) {
        self.crop_bar_pos = None;
        self.transform_bar_pos = None;
        self.text_editor_pos = None;
    }

    /// Mengubah zoom sambil menjaga titik di pusat viewport tetap stabil.
    pub fn set_zoom_around_center(&mut self, new_zoom: f32) {
        let clamped = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if self.zoom > 0.0 {
            let ratio = clamped / self.zoom;
            self.pan_offset *= ratio;
        }
        self.zoom = clamped;
        self.needs_fit = false;
    }

    /// Menyesuaikan zoom agar seluruh kertas pas di dalam area kanvas dengan ruang napas.
    pub fn fit_to_viewport(&mut self, document: &Document, view_size: Vec2) {
        let padding = 48.0;
        let avail_w = (view_size.x - padding * 2.0).max(60.0);
        let avail_h = (view_size.y - padding * 2.0).max(60.0);

        let paper_base_w = mm_to_px_f64(document.width_mm(), SCREEN_REFERENCE_DPI) as f32;
        let paper_base_h = mm_to_px_f64(document.height_mm(), SCREEN_REFERENCE_DPI) as f32;

        if paper_base_w > 0.0 && paper_base_h > 0.0 {
            let scale_x = avail_w / paper_base_w;
            let scale_y = avail_h / paper_base_h;
            self.zoom = scale_x.min(scale_y).clamp(MIN_ZOOM, MAX_ZOOM);
        } else {
            self.zoom = 1.0;
        }
        self.pan_offset = Vec2::ZERO;
        self.needs_fit = false;
    }

    /// Mengubah zoom dengan titik jangkar tertentu (misal posisi kursor mouse).
    fn zoom_at_point(&mut self, view_rect: Rect, anchor_screen: Pos2, factor: f32) {
        let old_zoom = self.zoom;
        let new_zoom = (old_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - old_zoom).abs() < f32::EPSILON {
            return;
        }

        let center = view_rect.center();
        let paper_center_before = center + self.pan_offset;
        let rel = anchor_screen - paper_center_before;
        let ratio = new_zoom / old_zoom;
        let paper_center_after = anchor_screen - rel * ratio;

        self.zoom = new_zoom;
        self.pan_offset = paper_center_after - center;
        self.needs_fit = false;
    }

    /// Mengonversi posisi layar menjadi koordinat milimeter relatif ke pojok kiri-atas kertas.
    fn screen_to_mm(&self, paper_rect: Rect, pos: Pos2) -> (f64, f64) {
        let rel_x_px_at_100 = f64::from((pos.x - paper_rect.min.x) / self.zoom);
        let rel_y_px_at_100 = f64::from((pos.y - paper_rect.min.y) / self.zoom);
        (
            px_to_mm(rel_x_px_at_100, SCREEN_REFERENCE_DPI),
            px_to_mm(rel_y_px_at_100, SCREEN_REFERENCE_DPI),
        )
    }

    /// Mengonversi posisi pointer di viewport (egui points) menjadi koordinat kertas (mm)
    /// berdasarkan area kanvas & kertas terakhir yang dirender.
    /// Dipakai agar drag & drop dari File Explorer akurat mengenai slot Placeholder di bawah kursor.
    #[must_use]
    pub fn screen_pos_to_paper_mm(&self, screen_pos: Pos2) -> Option<(f64, f64)> {
        if !self.last_canvas_rect.is_positive()
            || !self.last_paper_rect.is_positive()
            || !self.last_canvas_rect.contains(screen_pos)
        {
            return None;
        }
        Some(self.screen_to_mm(self.last_paper_rect, screen_pos))
    }

    /// Mengonversi persegi dalam mm menjadi `Rect` di layar.
    fn mm_rect_to_screen(paper_rect: Rect, pt_per_mm: f32, x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::from_min_size(
            Pos2::new(
                paper_rect.min.x + x as f32 * pt_per_mm,
                paper_rect.min.y + y as f32 * pt_per_mm,
            ),
            Vec2::new(w as f32 * pt_per_mm, h as f32 * pt_per_mm),
        )
    }

    /// Merender area kanvas penuh beserta penggaris, kertas, seluruh layer,
    /// mode Crop non-destruktif, transformasi bebas, context bar yang bisa digeser,
    /// interaksi mouse, dan overlay drag & drop.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        selected_layers: &[LayerId],
        free_transform: &mut Option<FreeTransformState>,
        crop_session: &mut Option<CropSessionState>,
        color_session: Option<&ColorSessionState>,
        text_session: &mut Option<TextSessionState>,
        active_tool: Tool,
        temp_pan_active: bool,
        files_being_dragged: bool,
    ) -> CanvasEvent {
        let mut event = CanvasEvent::None;
        let full_rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(full_rect);

        let ruler_offset = if self.show_rulers {
            RULER_THICKNESS
        } else {
            0.0
        };
        let canvas_rect = Rect::from_min_max(
            Pos2::new(
                full_rect.min.x + ruler_offset,
                full_rect.min.y + ruler_offset,
            ),
            full_rect.max,
        );
        let response = ui.interact(
            canvas_rect,
            ui.scope_id().with("canvas_interactive_area"),
            Sense::click_and_drag(),
        );

        if canvas_rect.width() > 20.0 && canvas_rect.height() > 20.0 {
            self.last_view_size = canvas_rect.size();
            if self.needs_fit {
                self.fit_to_viewport(document, canvas_rect.size());
            }
        }

        // Bersihkan posisi bar tersimpan jika sesi tidak lagi aktif
        if crop_session.is_none() {
            self.crop_bar_pos = None;
        }
        if free_transform.is_none() {
            self.transform_bar_pos = None;
        }
        if text_session.is_none() {
            self.text_editor_pos = None;
        }

        let hovered_pos = response.hover_pos().filter(|p| canvas_rect.contains(*p));
        let drag_hover_pos = if files_being_dragged {
            ui.ctx().request_repaint();
            os_cursor_in_viewport(ui.ctx())
                .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                .filter(|p| canvas_rect.contains(*p))
        } else {
            None
        };
        let effective_pointer_pos = if files_being_dragged {
            drag_hover_pos.or(hovered_pos)
        } else {
            hovered_pos
        };
        let is_hand_mode = temp_pan_active || active_tool == Tool::Hand;

        // --- Hitung persegi kertas sebelum interaksi ---
        let pt_per_mm = self.pt_per_mm();
        let paper_size_pt = Vec2::new(
            document.width_mm() as f32 * pt_per_mm,
            document.height_mm() as f32 * pt_per_mm,
        );
        let paper_center = canvas_rect.center() + self.pan_offset;
        let paper_rect = Rect::from_center_size(paper_center, paper_size_pt);

        self.cursor_mm = effective_pointer_pos.map(|pos| self.screen_to_mm(paper_rect, pos));

        // --- 1) Navigasi Geser Kanvas (Hand / Spasi / Klik Tengah) ---
        let middle_drag = ui.input(|i| i.pointer.middle_down());
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
        let primary_released = ui.input(|i| i.pointer.primary_released());
        let shift_held = ui.input(|i| i.modifiers.shift);
        let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);

        if response.dragged() && (middle_drag || (is_hand_mode && primary_down)) {
            self.pan_offset += response.drag_delta();
        }

        // --- 2) Scroll mouse untuk zoom mengarah ke kursor ---
        if let Some(pointer_pos) = hovered_pos {
            let (scroll_delta, zoom_delta) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));

            if (zoom_delta - 1.0).abs() > 0.001 {
                self.zoom_at_point(canvas_rect, pointer_pos, zoom_delta);
            } else if scroll_delta.y.abs() > 0.1 {
                let factor = (scroll_delta.y * 0.0025).exp();
                self.zoom_at_point(canvas_rect, pointer_pos, factor);
            }
        }

        // --- 3) Alat Zoom (Z) ---
        if active_tool == Tool::Zoom && !temp_pan_active {
            let alt_held = ui.input(|i| i.modifiers.alt);
            if response.clicked_by(egui::PointerButton::Primary) {
                if let Some(pos) = response.interact_pointer_pos() {
                    let factor = if alt_held {
                        1.0 / ZOOM_STEP_FACTOR
                    } else {
                        ZOOM_STEP_FACTOR
                    };
                    self.zoom_at_point(canvas_rect, pos, factor);
                }
            } else if response.clicked_by(egui::PointerButton::Secondary)
                && let Some(pos) = response.interact_pointer_pos()
            {
                self.zoom_at_point(canvas_rect, pos, 1.0 / ZOOM_STEP_FACTOR);
            }
        }

        // --- 4) Interaksi Layer (Mode Crop / Ubah Ukuran Bebas / Alat Pindah) ---
        // Pastikan klik/seret yang dimulai di atas context bar melayang tidak membajak interaksi kanvas!
        let pointer_latest = ui.input(|i| i.pointer.interact_pos());
        let canvas_pointer_allowed = response.hovered() || self.active_drag.is_some();
        let mut hover_cursor_override: Option<CursorIcon> = None;

        if !is_hand_mode && !middle_drag && canvas_pointer_allowed {
            if let Some(cs) = crop_session.as_mut() {
                let (fx, fy, fw, fh) = cs.full_rect_mm;
                let crop_box_screen = Self::mm_rect_to_screen(
                    paper_rect,
                    pt_per_mm,
                    fx + cs.crop.x * fw,
                    fy + cs.crop.y * fh,
                    cs.crop.width * fw,
                    cs.crop.height * fh,
                );

                if let Some(pos) = hovered_pos {
                    if let Some(handle) = hit_test_transform_handle(crop_box_screen, pos) {
                        hover_cursor_override = Some(handle.cursor_icon());
                    } else if crop_box_screen.contains(pos) {
                        hover_cursor_override = Some(CursorIcon::Move);
                    }
                }

                if primary_pressed
                    && response.hovered()
                    && let Some(press_pos) = pointer_latest
                    && canvas_rect.contains(press_pos)
                {
                    let ptr_mm = self.screen_to_mm(paper_rect, press_pos);
                    if let Some(handle) = hit_test_transform_handle(crop_box_screen, press_pos) {
                        self.active_drag = Some(ActiveCanvasDrag::CropResize {
                            handle,
                            start_pointer_mm: ptr_mm,
                            orig_crop: cs.crop,
                        });
                    } else if crop_box_screen.contains(press_pos) {
                        self.active_drag = Some(ActiveCanvasDrag::CropMove {
                            start_pointer_mm: ptr_mm,
                            orig_crop: cs.crop,
                        });
                    }
                }

                if primary_down && let Some(cur_pos) = pointer_latest {
                    let cur_mm = self.screen_to_mm(paper_rect, cur_pos);
                    match &self.active_drag {
                        Some(ActiveCanvasDrag::CropMove {
                            start_pointer_mm,
                            orig_crop,
                        }) => {
                            let dx_norm = (cur_mm.0 - start_pointer_mm.0) / fw.max(1e-6);
                            let dy_norm = (cur_mm.1 - start_pointer_mm.1) / fh.max(1e-6);
                            let new_x = (orig_crop.x + dx_norm)
                                .clamp(0.0, (1.0 - orig_crop.width).max(0.0));
                            let new_y = (orig_crop.y + dy_norm)
                                .clamp(0.0, (1.0 - orig_crop.height).max(0.0));
                            cs.crop = CropRect {
                                x: new_x,
                                y: new_y,
                                width: orig_crop.width,
                                height: orig_crop.height,
                            };
                            hover_cursor_override = Some(CursorIcon::Move);
                        }
                        Some(ActiveCanvasDrag::CropResize {
                            handle,
                            start_pointer_mm,
                            orig_crop,
                        }) => {
                            let dx_norm = (cur_mm.0 - start_pointer_mm.0) / fw.max(1e-6);
                            let dy_norm = (cur_mm.1 - start_pointer_mm.1) / fh.max(1e-6);
                            let target_norm_ratio = cs
                                .target_aspect_ratio()
                                .map(|aspect| aspect / cs.orig_aspect());
                            cs.crop = apply_crop_handle_resize(
                                *handle,
                                *orig_crop,
                                dx_norm,
                                dy_norm,
                                target_norm_ratio,
                            );
                            hover_cursor_override = Some(handle.cursor_icon());
                        }
                        _ => {}
                    }
                }

                if primary_released {
                    self.active_drag = None;
                }
            } else if let Some(ft) = free_transform.as_mut() {
                let ft_rect = Self::mm_rect_to_screen(
                    paper_rect,
                    pt_per_mm,
                    ft.x_mm,
                    ft.y_mm,
                    ft.width_mm,
                    ft.height_mm,
                );

                if let Some(pos) = hovered_pos {
                    if let Some(handle) = hit_test_transform_handle(ft_rect, pos) {
                        hover_cursor_override = Some(handle.cursor_icon());
                    } else if ft_rect.contains(pos) {
                        hover_cursor_override = Some(CursorIcon::Move);
                    }
                }

                if primary_pressed
                    && response.hovered()
                    && let Some(press_pos) = pointer_latest
                    && canvas_rect.contains(press_pos)
                {
                    let ptr_mm = self.screen_to_mm(paper_rect, press_pos);
                    if let Some(handle) = hit_test_transform_handle(ft_rect, press_pos) {
                        self.active_drag = Some(ActiveCanvasDrag::FreeTransformResize {
                            handle,
                            start_pointer_mm: ptr_mm,
                            orig_x_mm: ft.x_mm,
                            orig_y_mm: ft.y_mm,
                            orig_w_mm: ft.width_mm,
                            orig_h_mm: ft.height_mm,
                        });
                    } else if ft_rect.contains(press_pos) {
                        self.active_drag = Some(ActiveCanvasDrag::FreeTransformMove {
                            start_pointer_mm: ptr_mm,
                            orig_x_mm: ft.x_mm,
                            orig_y_mm: ft.y_mm,
                        });
                    }
                }

                if primary_down && let Some(cur_pos) = pointer_latest {
                    let cur_mm = self.screen_to_mm(paper_rect, cur_pos);
                    match &self.active_drag {
                        Some(ActiveCanvasDrag::FreeTransformMove {
                            start_pointer_mm,
                            orig_x_mm,
                            orig_y_mm,
                        }) => {
                            ft.x_mm = orig_x_mm + (cur_mm.0 - start_pointer_mm.0);
                            ft.y_mm = orig_y_mm + (cur_mm.1 - start_pointer_mm.1);
                            hover_cursor_override = Some(CursorIcon::Move);
                        }
                        Some(ActiveCanvasDrag::FreeTransformResize {
                            handle,
                            start_pointer_mm,
                            orig_x_mm,
                            orig_y_mm,
                            orig_w_mm,
                            orig_h_mm,
                        }) => {
                            let dx = cur_mm.0 - start_pointer_mm.0;
                            let dy = cur_mm.1 - start_pointer_mm.1;
                            // Sudut mengikuti status Link (tahan Shift untuk membalik sementara)
                            let keep_ratio = handle.is_corner() && (ft.link_aspect ^ shift_held);
                            let (nx, ny, nw, nh) = apply_handle_resize(
                                *handle, *orig_x_mm, *orig_y_mm, *orig_w_mm, *orig_h_mm, dx, dy,
                                keep_ratio,
                            );
                            ft.x_mm = nx;
                            ft.y_mm = ny;
                            ft.width_mm = nw;
                            ft.height_mm = nh;
                            hover_cursor_override = Some(handle.cursor_icon());
                        }
                        _ => {}
                    }
                }

                if primary_released {
                    self.active_drag = None;
                }
            } else if active_tool == Tool::Move {
                if primary_pressed
                    && response.hovered()
                    && let Some(press_pos) = pointer_latest
                    && canvas_rect.contains(press_pos)
                {
                    let (mx, my) = self.screen_to_mm(paper_rect, press_pos);
                    if let Some(hit_id) = document.hit_test_layer(mx, my) {
                        let select_mode = LayerSelectMode::from_modifiers(ctrl_held, shift_held);
                        if select_mode != LayerSelectMode::Single {
                            event = CanvasEvent::SelectLayer {
                                layer_id: hit_id,
                                mode: select_mode,
                            };
                        } else {
                            let already_selected = selected_layers.contains(&hit_id);
                            let narrow_on_click = already_selected && selected_layers.len() > 1;
                            if !already_selected {
                                event = CanvasEvent::SelectLayer {
                                    layer_id: hit_id,
                                    mode: LayerSelectMode::Single,
                                };
                            }
                            if let Some(layer) = document.layer_by_id(hit_id) {
                                if layer.locked {
                                    event = CanvasEvent::NotifyLockedLayer;
                                } else {
                                    // Jika layer yang diklik termasuk grup terpilih, geser semua grup sekaligus!
                                    let drag_ids: Vec<LayerId> = if narrow_on_click {
                                        selected_layers
                                            .iter()
                                            .copied()
                                            .filter(|id| {
                                                document
                                                    .layer_by_id(*id)
                                                    .is_some_and(|l| !l.locked && l.visible)
                                            })
                                            .collect()
                                    } else {
                                        vec![hit_id]
                                    };
                                    self.active_drag = Some(ActiveCanvasDrag::MoveLayers {
                                        layer_ids: drag_ids,
                                        clicked_layer_id: hit_id,
                                        narrow_on_click,
                                        start_pointer_mm: (mx, my),
                                        current_dx_mm: 0.0,
                                        current_dy_mm: 0.0,
                                    });
                                }
                            }
                        }
                    } else {
                        // Klik di area kosong (baik di dalam kertas maupun di luar kertas):
                        // mulai kotak seleksi Marquee! (Ctrl atau Shift menambah ke pilihan lama)
                        self.active_drag = Some(ActiveCanvasDrag::MarqueeSelect {
                            start_mm: (mx, my),
                            current_mm: (mx, my),
                            additive: shift_held || ctrl_held,
                        });
                    }
                }

                if response.double_clicked_by(egui::PointerButton::Primary)
                    && let Some(pos) = response.interact_pointer_pos()
                    && canvas_rect.contains(pos)
                {
                    let (mx, my) = self.screen_to_mm(paper_rect, pos);
                    if let Some(hit_id) = document.hit_test_layer(mx, my) {
                        self.active_drag = None;
                        if document.layer_by_id(hit_id).is_some_and(Layer::is_text) {
                            event = CanvasEvent::EditTextLayer(hit_id);
                        } else {
                            event = CanvasEvent::StartFreeTransform(hit_id);
                        }
                    }
                }

                if primary_down && let Some(cur_pos) = pointer_latest {
                    let cur_mm = self.screen_to_mm(paper_rect, cur_pos);
                    match &mut self.active_drag {
                        Some(ActiveCanvasDrag::MoveLayers {
                            start_pointer_mm,
                            current_dx_mm,
                            current_dy_mm,
                            ..
                        }) => {
                            *current_dx_mm = cur_mm.0 - start_pointer_mm.0;
                            *current_dy_mm = cur_mm.1 - start_pointer_mm.1;
                            hover_cursor_override = Some(CursorIcon::Move);
                        }
                        Some(ActiveCanvasDrag::MarqueeSelect { current_mm, .. }) => {
                            *current_mm = cur_mm;
                            hover_cursor_override = Some(CursorIcon::Crosshair);
                        }
                        _ => {}
                    }
                }

                if primary_released {
                    match self.active_drag.take() {
                        Some(ActiveCanvasDrag::MoveLayers {
                            layer_ids,
                            clicked_layer_id,
                            narrow_on_click,
                            current_dx_mm,
                            current_dy_mm,
                            ..
                        }) => {
                            if current_dx_mm.abs() > 1e-4 || current_dy_mm.abs() > 1e-4 {
                                event = CanvasEvent::CommitMoveLayersDelta {
                                    layer_ids,
                                    dx_mm: current_dx_mm,
                                    dy_mm: current_dy_mm,
                                };
                            } else if narrow_on_click {
                                event = CanvasEvent::SelectLayer {
                                    layer_id: clicked_layer_id,
                                    mode: LayerSelectMode::Single,
                                };
                            }
                        }
                        Some(ActiveCanvasDrag::MarqueeSelect {
                            start_mm,
                            current_mm,
                            additive,
                        }) => {
                            let drag_w = (current_mm.0 - start_mm.0).abs();
                            let drag_h = (current_mm.1 - start_mm.1).abs();
                            if drag_w * f64::from(pt_per_mm) >= 3.0
                                || drag_h * f64::from(pt_per_mm) >= 3.0
                            {
                                let hits = document.layers_intersecting_rect_mm(
                                    start_mm.0,
                                    start_mm.1,
                                    current_mm.0,
                                    current_mm.1,
                                );
                                event = CanvasEvent::SetSelection {
                                    layer_ids: hits,
                                    additive,
                                };
                            } else if !additive && !selected_layers.is_empty() {
                                event = CanvasEvent::SetSelection {
                                    layer_ids: Vec::new(),
                                    additive: false,
                                };
                            }
                        }
                        _ => {}
                    }
                }

                if hover_cursor_override.is_none()
                    && let Some((mx, my)) = self.cursor_mm
                    && let Some(hit_id) = document.hit_test_layer(mx, my)
                    && document.layer_by_id(hit_id).is_some_and(|l| !l.locked)
                {
                    hover_cursor_override = Some(CursorIcon::PointingHand);
                }
            } else if active_tool == Tool::Text && text_session.is_none() {
                if hovered_pos.is_some() {
                    hover_cursor_override = Some(CursorIcon::Text);
                }
                if response.clicked_by(egui::PointerButton::Primary)
                    && let Some(pos) = response.interact_pointer_pos()
                    && canvas_rect.contains(pos)
                {
                    let (mx, my) = self.screen_to_mm(paper_rect, pos);
                    if let Some(hit_id) = document.hit_test_layer(mx, my)
                        && document.layer_by_id(hit_id).is_some_and(Layer::is_text)
                    {
                        event = CanvasEvent::EditTextLayer(hit_id);
                    } else {
                        event = CanvasEvent::PlaceNewTextAt { x_mm: mx, y_mm: my };
                    }
                }
            }
        }

        // Tutup menu klik kanan jika sesi edit aktif dimulai
        if crop_session.is_some() || free_transform.is_some() || text_session.is_some() {
            self.context_menu = None;
        }

        // Deteksi klik kanan di kanvas untuk membuka Context Menu cepat (kecuali saat Alat Zoom)
        if active_tool != Tool::Zoom
            && crop_session.is_none()
            && free_transform.is_none()
            && text_session.is_none()
            && response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
            && canvas_rect.contains(pos)
        {
            let (mx, my) = self.screen_to_mm(paper_rect, pos);
            if let Some(hit_id) = document.hit_test_layer(mx, my)
                && !selected_layers.contains(&hit_id)
            {
                event = CanvasEvent::SetSelection {
                    layer_ids: vec![hit_id],
                    additive: false,
                };
            }
            self.context_menu = Some(CanvasContextMenuState {
                screen_pos: pos,
                paper_mm: (mx, my),
            });
        }

        // --- 5) Ikon kursor kontekstual ---
        if response.hovered() {
            if is_hand_mode || middle_drag {
                ui.ctx().set_cursor_icon(if response.dragged() {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                });
            } else if active_tool == Tool::Zoom {
                let alt_held = ui.input(|i| i.modifiers.alt);
                ui.ctx().set_cursor_icon(if alt_held {
                    CursorIcon::ZoomOut
                } else {
                    CursorIcon::ZoomIn
                });
            } else if let Some(icon) = hover_cursor_override {
                ui.ctx().set_cursor_icon(icon);
            }
        }

        // --- Hitung ulang paper_rect setelah pan/zoom pada frame ini ---
        let pt_per_mm = self.pt_per_mm();
        let paper_size_pt = Vec2::new(
            document.width_mm() as f32 * pt_per_mm,
            document.height_mm() as f32 * pt_per_mm,
        );
        let paper_center = canvas_rect.center() + self.pan_offset;
        let paper_rect = Rect::from_center_size(paper_center, paper_size_pt);
        self.last_canvas_rect = canvas_rect;
        self.last_paper_rect = paper_rect;

        // --- 6) Gambar latar area kerja & kertas ---
        let painter = ui.painter_at(full_rect);
        painter.rect_filled(full_rect, 0.0, theme::bg_canvas());

        let canvas_painter = ui.painter_at(canvas_rect);

        // Bayangan kertas
        let shadow_rect = paper_rect.translate(Vec2::new(4.0, 6.0));
        canvas_painter.rect_filled(shadow_rect, 2.0, Color32::from_black_alpha(95));

        // Kertas putih
        canvas_painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

        // --- 7) Gambar seluruh layer (Foto + Teks + Placeholder, termasuk preview live teks) ---
        let hovered_placeholder_id = if files_being_dragged {
            self.cursor_mm
                .and_then(|(mx, my)| document.hit_test_placeholder(mx, my))
        } else {
            None
        };

        let paper_clip = canvas_rect.intersect(paper_rect);
        if paper_clip.is_positive() {
            let paper_painter = ui.painter_at(paper_clip);
            let cropping_layer_id = crop_session.as_ref().map(|cs| cs.layer_id);
            let editing_text_id = text_session.as_ref().and_then(|ts| ts.editing_layer_id);

            for layer in &document.layers {
                if !layer.visible || cropping_layer_id == Some(layer.id) {
                    continue;
                }

                // Jika layer teks ini sedang diedit, gunakan teks live dari text_session
                if editing_text_id == Some(layer.id)
                    && let Some(ts) = text_session.as_ref()
                {
                    let (ew, eh) = estimate_text_box_mm(&ts.data);
                    let live_rect =
                        Self::mm_rect_to_screen(paper_rect, pt_per_mm, ts.x_mm, ts.y_mm, ew, eh);
                    draw_text_layer(ui.ctx(), &paper_painter, live_rect, &ts.data, pt_per_mm);
                    continue;
                }

                let (lx, ly, lw, lh) = self.effective_layer_rect_mm(layer, free_transform.as_ref());
                let layer_screen = Self::mm_rect_to_screen(paper_rect, pt_per_mm, lx, ly, lw, lh);

                match &layer.kind {
                    LayerKind::Image { asset_id } => {
                        let eff_color = effective_layer_color(layer, color_session);
                        if let Some(tex) = lookup_layer_texture(textures, *asset_id, eff_color) {
                            draw_transformed_image(
                                &paper_painter,
                                tex.id(),
                                layer_screen,
                                layer.crop,
                                layer.rotation_quarter,
                                layer.flip_h,
                                layer.flip_v,
                            );
                        } else {
                            paper_painter.rect_filled(
                                layer_screen,
                                0.0,
                                Color32::from_rgb(225, 228, 235),
                            );
                            paper_painter.text(
                                layer_screen.center(),
                                Align2::CENTER_CENTER,
                                "Memuat...",
                                FontId::proportional(11.0),
                                Color32::from_rgb(100, 105, 115),
                            );
                        }
                    }
                    LayerKind::Text(text_data) => {
                        draw_text_layer(
                            ui.ctx(),
                            &paper_painter,
                            layer_screen,
                            text_data,
                            pt_per_mm,
                        );
                    }
                    LayerKind::Placeholder { preset_label } => {
                        let is_drop_target = hovered_placeholder_id == Some(layer.id);
                        draw_placeholder_slot(
                            &paper_painter,
                            layer_screen,
                            preset_label,
                            lw,
                            lh,
                            layer.rotation_quarter,
                            is_drop_target,
                        );
                    }
                }
            }

            // Jika sedang membuat layer teks BARU, tampilkan preview live di atas semua layer
            if let Some(ts) = text_session.as_ref()
                && ts.editing_layer_id.is_none()
            {
                let (ew, eh) = estimate_text_box_mm(&ts.data);
                let live_rect =
                    Self::mm_rect_to_screen(paper_rect, pt_per_mm, ts.x_mm, ts.y_mm, ew, eh);
                draw_text_layer(ui.ctx(), &paper_painter, live_rect, &ts.data, pt_per_mm);
            }

            // Preview Garis Potong (Crop Marks) jika aktif
            if document.cut_marks.enabled {
                draw_canvas_cut_marks(
                    &paper_painter,
                    document,
                    paper_rect,
                    pt_per_mm,
                    document.cut_marks,
                    self,
                    free_transform.as_ref(),
                );
            }
        }

        // Garis tepi kertas
        canvas_painter.rect_stroke(
            paper_rect,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(130, 134, 145)),
            egui::StrokeKind::Outside,
        );

        // Garis bantu margin (putus-putus)
        if self.show_margin_guides {
            let area = document.printable_area_mm();
            if area.width > 0.0 && area.height > 0.0 {
                let margin_rect = Self::mm_rect_to_screen(
                    paper_rect,
                    pt_per_mm,
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                );
                draw_dashed_rect(
                    &canvas_painter,
                    margin_rect,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(64, 156, 255, 190)),
                    6.0,
                    4.0,
                );
            }
        }

        // --- 8) Overlay Mode Crop / Ubah Ukuran Bebas / Seleksi ---
        if let Some(cs) = crop_session.as_mut() {
            let (fx, fy, fw, fh) = cs.full_rect_mm;
            let full_img_screen = Self::mm_rect_to_screen(paper_rect, pt_per_mm, fx, fy, fw, fh);
            let crop_screen = Self::mm_rect_to_screen(
                paper_rect,
                pt_per_mm,
                fx + cs.crop.x * fw,
                fy + cs.crop.y * fh,
                cs.crop.width * fw,
                cs.crop.height * fh,
            );

            // Gambar foto penuh asli (dengan warna layer jika ada)
            if let Some(layer) = document.layer_by_id(cs.layer_id)
                && let Some(asset_id) = layer.image_asset_id()
                && let Some(tex) = lookup_layer_texture(textures, asset_id, layer.color)
            {
                let uv_full = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                canvas_painter.image(tex.id(), full_img_screen, uv_full, Color32::WHITE);
            }

            // Gelapkan 4 pita di luar kotak crop
            let dim_color = Color32::from_black_alpha(155);
            if crop_screen.min.y > full_img_screen.min.y {
                canvas_painter.rect_filled(
                    Rect::from_min_max(
                        full_img_screen.min,
                        Pos2::new(full_img_screen.max.x, crop_screen.min.y),
                    ),
                    0.0,
                    dim_color,
                );
            }
            if crop_screen.max.y < full_img_screen.max.y {
                canvas_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(full_img_screen.min.x, crop_screen.max.y),
                        full_img_screen.max,
                    ),
                    0.0,
                    dim_color,
                );
            }
            if crop_screen.min.x > full_img_screen.min.x {
                canvas_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(full_img_screen.min.x, crop_screen.min.y),
                        Pos2::new(crop_screen.min.x, crop_screen.max.y),
                    ),
                    0.0,
                    dim_color,
                );
            }
            if crop_screen.max.x < full_img_screen.max.x {
                canvas_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(crop_screen.max.x, crop_screen.min.y),
                        Pos2::new(full_img_screen.max.x, crop_screen.max.y),
                    ),
                    0.0,
                    dim_color,
                );
            }

            // Grid 3x3 (Rule of Thirds)
            let grid_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
            for i in 1..=2 {
                let frac = i as f32 / 3.0;
                let gx = crop_screen.min.x + crop_screen.width() * frac;
                let gy = crop_screen.min.y + crop_screen.height() * frac;
                canvas_painter.line_segment(
                    [
                        Pos2::new(gx, crop_screen.min.y),
                        Pos2::new(gx, crop_screen.max.y),
                    ],
                    grid_stroke,
                );
                canvas_painter.line_segment(
                    [
                        Pos2::new(crop_screen.min.x, gy),
                        Pos2::new(crop_screen.max.x, gy),
                    ],
                    grid_stroke,
                );
            }

            // Bingkai & 8 handle
            canvas_painter.rect_stroke(
                crop_screen,
                0.0,
                Stroke::new(1.8, Color32::WHITE),
                egui::StrokeKind::Outside,
            );
            for handle in TransformHandle::ALL {
                let pos = handle.pos_on_rect(crop_screen);
                let h_rect = Rect::from_center_size(pos, Vec2::splat(HANDLE_SIZE_PT));
                canvas_painter.rect_filled(h_rect, 1.0, Color32::WHITE);
                canvas_painter.rect_stroke(
                    h_rect,
                    1.0,
                    Stroke::new(1.5, Color32::from_rgb(38, 120, 230)),
                    egui::StrokeKind::Outside,
                );
            }

            // Context Bar Crop melayang (bisa digeser lewat grip titik-titik + input L, Link, T)
            let bar_pos = *self
                .crop_bar_pos
                .get_or_insert_with(|| default_context_bar_pos(canvas_rect, crop_screen, 450.0));
            let mut next_bar_pos = clamp_bar_pos(bar_pos, canvas_rect, 450.0, 40.0);

            let (_, _, out_w, out_h) = cs.computed_result_rect_mm();
            let mut input_w = out_w;
            let mut input_h = out_h;
            let current_ratio = if out_h > 1e-6 { out_w / out_h } else { 1.0 };

            egui::Area::new(egui::Id::unique("crop_floating_bar"))
                .fixed_pos(next_bar_pos)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::accent_amber_border()))
                        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // Grip titik-titik vektor presisi di sisi kiri
                                let grip_resp = theme::draw_grip_dots(
                                    ui,
                                    false,
                                    "Seret untuk memindahkan posisi bar ini",
                                );
                                if grip_resp.dragged() {
                                    next_bar_pos += grip_resp.drag_delta();
                                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                }

                                ui.label(
                                    egui::RichText::new(cs.active_label())
                                        .small()
                                        .strong()
                                        .color(theme::accent_amber()),
                                );

                                // Input Lebar (mm)
                                ui.label(egui::RichText::new("L").small().weak());
                                let w_resp = ui.add(
                                    egui::DragValue::new(&mut input_w)
                                        .speed(0.5)
                                        .range(MIN_LAYER_MM..=2000.0)
                                        .fixed_decimals(1)
                                        .suffix(" mm"),
                                );

                                // Tombol Link / Unlink rasio L & T
                                let link_icon = if cs.link_size_ratio {
                                    icons::LINK_SIMPLE
                                } else {
                                    icons::LINK_BREAK
                                };
                                let link_tip = if cs.link_size_ratio {
                                    "Terkunci (Link): ubah L otomatis menyesuaikan T. Klik untuk melepas."
                                } else {
                                    "Bebas (Unlink): L dan T berdiri sendiri. Klik untuk mengunci rasio."
                                };
                                if ui
                                    .selectable_label(cs.link_size_ratio, link_icon)
                                    .on_hover_text(link_tip)
                                    .clicked()
                                {
                                    cs.link_size_ratio = !cs.link_size_ratio;
                                }

                                // Input Tinggi (mm)
                                ui.label(egui::RichText::new("T").small().weak());
                                let h_resp = ui.add(
                                    egui::DragValue::new(&mut input_h)
                                        .speed(0.5)
                                        .range(MIN_LAYER_MM..=2000.0)
                                        .fixed_decimals(1)
                                        .suffix(" mm"),
                                );

                                if w_resp.changed() {
                                    let final_h = if cs.link_size_ratio {
                                        (input_w / current_ratio).clamp(MIN_LAYER_MM, 2000.0)
                                    } else {
                                        input_h
                                    };
                                    cs.set_custom_size_mm(input_w, final_h);
                                } else if h_resp.changed() {
                                    let final_w = if cs.link_size_ratio {
                                        (input_h * current_ratio).clamp(MIN_LAYER_MM, 2000.0)
                                    } else {
                                        input_w
                                    };
                                    cs.set_custom_size_mm(final_w, input_h);
                                }

                                ui.separator();
                                if ui
                                    .add(theme::confirm_bar_button(format!(
                                        "{} {} (Enter)",
                                        icons::CHECK,
                                        tr("common.apply")
                                    )))
                                    .clicked()
                                {
                                    event = CanvasEvent::ConfirmCrop;
                                }
                                if ui
                                    .add(theme::cancel_bar_button(format!(
                                        "{} (Esc)",
                                        tr("common.cancel")
                                    )))
                                    .clicked()
                                {
                                    event = CanvasEvent::CancelCrop;
                                }
                            });
                        });
                });

            self.crop_bar_pos = Some(clamp_bar_pos(next_bar_pos, canvas_rect, 450.0, 40.0));
        } else if let Some(ft) = free_transform.as_mut() {
            let ft_rect = Self::mm_rect_to_screen(
                paper_rect,
                pt_per_mm,
                ft.x_mm,
                ft.y_mm,
                ft.width_mm,
                ft.height_mm,
            );
            canvas_painter.rect_stroke(
                ft_rect,
                0.0,
                Stroke::new(1.5, Color32::from_rgb(56, 148, 255)),
                egui::StrokeKind::Outside,
            );
            let c = ft_rect.center();
            canvas_painter.line_segment(
                [c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)],
                Stroke::new(1.0, Color32::from_rgb(56, 148, 255)),
            );
            canvas_painter.line_segment(
                [c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)],
                Stroke::new(1.0, Color32::from_rgb(56, 148, 255)),
            );

            for handle in TransformHandle::ALL {
                let pos = handle.pos_on_rect(ft_rect);
                let h_rect = Rect::from_center_size(pos, Vec2::splat(HANDLE_SIZE_PT));
                canvas_painter.rect_filled(h_rect, 1.0, Color32::WHITE);
                canvas_painter.rect_stroke(
                    h_rect,
                    1.0,
                    Stroke::new(1.5, Color32::from_rgb(38, 120, 230)),
                    egui::StrokeKind::Outside,
                );
            }

            // Context Bar Ubah Ukuran Bebas (bisa digeser lewat grip titik-titik + input L, Link, T)
            let bar_pos = *self
                .transform_bar_pos
                .get_or_insert_with(|| default_context_bar_pos(canvas_rect, ft_rect, 410.0));
            let mut next_bar_pos = clamp_bar_pos(bar_pos, canvas_rect, 410.0, 40.0);

            let current_ratio = if ft.height_mm > 1e-6 {
                ft.width_mm / ft.height_mm
            } else {
                1.0
            };
            let mut input_w = ft.width_mm;
            let mut input_h = ft.height_mm;

            egui::Area::new(egui::Id::unique("free_transform_floating_bar"))
                .fixed_pos(next_bar_pos)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::accent_amber_border()))
                        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                let grip_resp = theme::draw_grip_dots(
                                    ui,
                                    false,
                                    "Seret untuk memindahkan posisi bar ini",
                                );
                                if grip_resp.dragged() {
                                    next_bar_pos += grip_resp.drag_delta();
                                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                }

                                ui.label(egui::RichText::new("L").small().weak());
                                let w_resp = ui.add(
                                    egui::DragValue::new(&mut input_w)
                                        .speed(0.5)
                                        .range(MIN_LAYER_MM..=2000.0)
                                        .fixed_decimals(1)
                                        .suffix(" mm"),
                                );

                                let link_icon = if ft.link_aspect {
                                    icons::LINK_SIMPLE
                                } else {
                                    icons::LINK_BREAK
                                };
                                let link_tip = if ft.link_aspect {
                                    "Terkunci (Link): ubah L otomatis menyesuaikan T. Klik untuk melepas."
                                } else {
                                    "Bebas (Unlink): L dan T berdiri sendiri. Klik untuk mengunci rasio."
                                };
                                if ui
                                    .selectable_label(ft.link_aspect, link_icon)
                                    .on_hover_text(link_tip)
                                    .clicked()
                                {
                                    ft.link_aspect = !ft.link_aspect;
                                }

                                ui.label(egui::RichText::new("T").small().weak());
                                let h_resp = ui.add(
                                    egui::DragValue::new(&mut input_h)
                                        .speed(0.5)
                                        .range(MIN_LAYER_MM..=2000.0)
                                        .fixed_decimals(1)
                                        .suffix(" mm"),
                                );

                                if w_resp.changed() {
                                    ft.width_mm = input_w.clamp(MIN_LAYER_MM, 2000.0);
                                    if ft.link_aspect {
                                        ft.height_mm =
                                            (ft.width_mm / current_ratio).clamp(MIN_LAYER_MM, 2000.0);
                                    }
                                } else if h_resp.changed() {
                                    ft.height_mm = input_h.clamp(MIN_LAYER_MM, 2000.0);
                                    if ft.link_aspect {
                                        ft.width_mm =
                                            (ft.height_mm * current_ratio).clamp(MIN_LAYER_MM, 2000.0);
                                    }
                                }

                                ui.separator();
                                if ui
                                    .add(theme::confirm_bar_button(format!(
                                        "{} {} (Enter)",
                                        icons::CHECK,
                                        tr("common.apply")
                                    )))
                                    .clicked()
                                {
                                    event = CanvasEvent::ConfirmFreeTransform;
                                }
                                if ui
                                    .add(theme::cancel_bar_button(format!(
                                        "{} (Esc)",
                                        tr("common.cancel")
                                    )))
                                    .clicked()
                                {
                                    event = CanvasEvent::CancelFreeTransform;
                                }
                            });
                        });
                });

            self.transform_bar_pos = Some(clamp_bar_pos(next_bar_pos, canvas_rect, 410.0, 40.0));
        } else if let Some(ts) = text_session.as_mut() {
            let (ew, eh) = estimate_text_box_mm(&ts.data);
            let text_screen =
                Self::mm_rect_to_screen(paper_rect, pt_per_mm, ts.x_mm, ts.y_mm, ew, eh);
            draw_dashed_rect(
                &canvas_painter,
                text_screen.expand(3.0),
                Stroke::new(1.5, Color32::from_rgb(56, 148, 255)),
                5.0,
                3.0,
            );

            // Jendela input teks melayang dengan grip titik-titik (bisa digeser!)
            let editor_w = 320.0;
            let editor_h = 128.0;
            let init_pos = *self.text_editor_pos.get_or_insert_with(|| {
                let x = text_screen.center().x - editor_w * 0.5;
                let y = if canvas_rect.max.y - text_screen.max.y >= editor_h + 16.0 {
                    text_screen.max.y + 12.0
                } else {
                    text_screen.min.y - editor_h - 12.0
                };
                clamp_bar_pos(Pos2::new(x, y), canvas_rect, editor_w, editor_h)
            });
            let mut next_pos = clamp_bar_pos(init_pos, canvas_rect, editor_w, editor_h);

            egui::Area::new(egui::Id::unique("text_editor_floating_box"))
                .fixed_pos(next_pos)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::accent_amber_border()))
                        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.set_width(editor_w - 16.0);
                            ui.horizontal(|ui| {
                                let grip = theme::draw_grip_dots(
                                    ui,
                                    false,
                                    "Seret untuk memindahkan kotak ketik",
                                );
                                if grip.dragged() {
                                    next_pos += grip.drag_delta();
                                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                }
                                ui.label(
                                    egui::RichText::new(tr("canvas.text_editor_title"))
                                        .strong()
                                        .small(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(tr("canvas.text_editor_hint"))
                                                .small()
                                                .weak(),
                                        );
                                    },
                                );
                            });

                            ui.add_space(4.0);
                            let edit_resp = ui.add(
                                egui::TextEdit::multiline(&mut ts.data.content)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("..."),
                            );
                            if ts.focus_requested {
                                edit_resp.request_focus();
                                ts.focus_requested = false;
                            }

                            // Tangkap Ctrl+Enter dan Esc bahkan saat kotak teks fokus
                            let (ctrl_enter, esc_pressed) = ui.input_mut(|i| {
                                (
                                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter),
                                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                                )
                            });
                            if ctrl_enter {
                                event = CanvasEvent::ConfirmTextEdit;
                            } else if esc_pressed {
                                event = CanvasEvent::CancelTextEdit;
                            }

                            ui.add_space(6.0);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add(theme::confirm_bar_button(format!(
                                            "{} {}",
                                            icons::CHECK,
                                            tr("common.apply")
                                        )))
                                        .clicked()
                                    {
                                        event = CanvasEvent::ConfirmTextEdit;
                                    }
                                    if ui
                                        .add(theme::cancel_bar_button(format!(
                                            "{} (Esc)",
                                            tr("common.cancel")
                                        )))
                                        .clicked()
                                    {
                                        event = CanvasEvent::CancelTextEdit;
                                    }
                                },
                            );
                        });
                });

            self.text_editor_pos = Some(clamp_bar_pos(next_pos, canvas_rect, editor_w, editor_h));
        } else if !selected_layers.is_empty() {
            let mut group_bounds: Option<Rect> = None;
            let mut visible_selected_count = 0_usize;

            for &sel_id in selected_layers {
                if let Some(layer) = document.layer_by_id(sel_id)
                    && layer.visible
                {
                    let (lx, ly, lw, lh) = self.effective_layer_rect_mm(layer, None);
                    let sel_rect = Self::mm_rect_to_screen(paper_rect, pt_per_mm, lx, ly, lw, lh);
                    let border_color = if layer.locked {
                        Color32::from_rgb(235, 165, 65)
                    } else {
                        Color32::from_rgb(56, 148, 255)
                    };
                    canvas_painter.rect_stroke(
                        sel_rect,
                        0.0,
                        Stroke::new(1.5, border_color),
                        egui::StrokeKind::Outside,
                    );
                    visible_selected_count += 1;
                    group_bounds = Some(match group_bounds {
                        Some(b) => b.union(sel_rect),
                        None => sel_rect,
                    });

                    if selected_layers.len() == 1 {
                        for corner in [
                            sel_rect.left_top(),
                            sel_rect.right_top(),
                            sel_rect.right_bottom(),
                            sel_rect.left_bottom(),
                        ] {
                            let marker = Rect::from_center_size(corner, Vec2::splat(6.0));
                            canvas_painter.rect_filled(marker, 0.5, Color32::WHITE);
                            canvas_painter.rect_stroke(
                                marker,
                                0.5,
                                Stroke::new(1.2, border_color),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                }
            }

            // Jika memilih lebih dari 1 layer, gambar kotak pembatas grup + lencana jumlah
            if visible_selected_count > 1
                && let Some(gb) = group_bounds
            {
                draw_dashed_rect(
                    &canvas_painter,
                    gb.expand(3.0),
                    Stroke::new(1.2, Color32::from_rgb(95, 175, 255)),
                    5.0,
                    3.0,
                );
                let badge_pos = Pos2::new(gb.min.x, (gb.min.y - 22.0).max(canvas_rect.min.y + 4.0));
                let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(108.0, 18.0));
                canvas_painter.rect_filled(
                    badge_rect,
                    3.0,
                    Color32::from_rgba_unmultiplied(36, 98, 195, 225),
                );
                canvas_painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{visible_selected_count} {}", tr("opt.selected_count")),
                    FontId::proportional(10.5),
                    Color32::WHITE,
                );
            }
        }

        // Gambar kotak Marquee Selection jika pengguna sedang menyeret seleksi dari area kosong/luar kertas
        if let Some(ActiveCanvasDrag::MarqueeSelect {
            start_mm,
            current_mm,
            ..
        }) = self.active_drag
        {
            let x1 = start_mm.0.min(current_mm.0);
            let y1 = start_mm.1.min(current_mm.1);
            let w = (current_mm.0 - start_mm.0).abs();
            let h = (current_mm.1 - start_mm.1).abs();
            let marquee_screen = Self::mm_rect_to_screen(paper_rect, pt_per_mm, x1, y1, w, h);
            canvas_painter.rect_filled(
                marquee_screen,
                0.0,
                Color32::from_rgba_unmultiplied(56, 148, 255, 42),
            );
            draw_dashed_rect(
                &canvas_painter,
                marquee_screen,
                Stroke::new(1.2, Color32::from_rgb(90, 175, 255)),
                5.0,
                3.0,
            );
        }

        // Info halus di kertas kosong saat belum ada layer
        if document.layers.is_empty() && paper_rect.width() > 140.0 && paper_rect.height() > 90.0 {
            let info_text = format!(
                "{} • {:.1} × {:.1} mm • {} DPI",
                document.settings.preset.short_name(),
                document.width_mm(),
                document.height_mm(),
                document.settings.dpi
            );
            canvas_painter.text(
                paper_rect.center() - Vec2::new(0.0, 10.0),
                Align2::CENTER_CENTER,
                info_text,
                FontId::proportional(13.0),
                Color32::from_rgb(175, 180, 188),
            );
            if paper_rect.height() > 130.0 {
                canvas_painter.text(
                    paper_rect.center() + Vec2::new(0.0, 12.0),
                    Align2::CENTER_CENTER,
                    "Seret foto ke sini • Ctrl+V untuk tempel • Ctrl+I untuk impor",
                    FontId::proportional(11.0),
                    Color32::from_rgb(192, 196, 204),
                );
            }
        }

        // --- 9) Overlay visual saat file sedang diseret dari File Explorer (Drag & Drop) ---
        if files_being_dragged {
            let has_placeholders = document
                .layers
                .iter()
                .any(|l| l.visible && !l.locked && l.is_placeholder());
            if has_placeholders {
                // Jika ada slot Placeholder, JANGAN tutup kertas dengan overlay gelap agar pengguna
                // bisa melihat jelas semua slot & mengarahkan kursor ke slot yang diinginkan!
                let inner = canvas_rect.shrink(10.0);
                let border_col = if hovered_placeholder_id.is_some() {
                    theme::accent_amber()
                } else {
                    theme::icon_sky()
                };
                draw_dashed_rect(
                    &canvas_painter,
                    inner,
                    Stroke::new(2.0, border_col),
                    8.0,
                    5.0,
                );

                let banner_rect = Rect::from_center_size(
                    Pos2::new(canvas_rect.center().x, canvas_rect.min.y + 28.0),
                    Vec2::new(390.0, 34.0),
                );
                canvas_painter.rect_filled(
                    banner_rect,
                    8.0,
                    Color32::from_rgba_unmultiplied(18, 20, 26, 235),
                );
                canvas_painter.rect_stroke(
                    banner_rect,
                    8.0,
                    Stroke::new(1.5, border_col),
                    egui::StrokeKind::Inside,
                );
                let banner_text = if hovered_placeholder_id.is_some() {
                    format!(
                        "{}  {}",
                        icons::DOWNLOAD_SIMPLE,
                        tr("canvas.drop_slot_banner")
                    )
                } else {
                    format!(
                        "{}  {}",
                        icons::DOWNLOAD_SIMPLE,
                        tr("canvas.drop_hint_banner")
                    )
                };
                canvas_painter.text(
                    banner_rect.center(),
                    Align2::CENTER_CENTER,
                    banner_text,
                    FontId::proportional(12.0),
                    Color32::WHITE,
                );
            } else {
                canvas_painter.rect_filled(
                    canvas_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(36, 98, 195, 55),
                );
                let inner = canvas_rect.shrink(18.0);
                draw_dashed_rect(
                    &canvas_painter,
                    inner,
                    Stroke::new(2.0, theme::accent_amber()),
                    10.0,
                    6.0,
                );
                let badge = Rect::from_center_size(canvas_rect.center(), Vec2::new(340.0, 70.0));
                canvas_painter.rect_filled(
                    badge,
                    8.0,
                    Color32::from_rgba_unmultiplied(20, 22, 28, 235),
                );
                canvas_painter.rect_stroke(
                    badge,
                    8.0,
                    Stroke::new(1.5, theme::accent_amber()),
                    egui::StrokeKind::Inside,
                );
                canvas_painter.text(
                    badge.center() - Vec2::new(0.0, 10.0),
                    Align2::CENTER_CENTER,
                    format!("{}  {}", icons::DOWNLOAD_SIMPLE, tr("canvas.drop_title")),
                    FontId::proportional(15.0),
                    Color32::WHITE,
                );
                canvas_painter.text(
                    badge.center() + Vec2::new(0.0, 14.0),
                    Align2::CENTER_CENTER,
                    tr("canvas.drop_sub"),
                    FontId::proportional(11.5),
                    theme::text_secondary(),
                );
            }
        }

        // --- 10) Gambar penggaris (atas & kiri) + tombol sudut satuan mm / cm yang bisa diklik ---
        if self.show_rulers {
            let corner_box = Rect::from_min_max(full_rect.min, canvas_rect.min);
            let corner_resp = ui
                .interact(
                    corner_box,
                    ui.scope_id().with("ruler_unit_corner_btn"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "Satuan penggaris: {} — Klik untuk ganti (mm / cm)",
                    self.ruler_unit.short_label()
                ));

            let top_bar = Rect::from_min_max(
                Pos2::new(canvas_rect.min.x, full_rect.min.y),
                Pos2::new(full_rect.max.x, canvas_rect.min.y),
            );
            let left_bar = Rect::from_min_max(
                Pos2::new(full_rect.min.x, canvas_rect.min.y),
                Pos2::new(canvas_rect.min.x, full_rect.max.y),
            );
            let top_ruler_resp = ui.interact(
                top_bar,
                ui.scope_id().with("ruler_top_bar_interact"),
                Sense::click(),
            );
            let left_ruler_resp = ui.interact(
                left_bar,
                ui.scope_id().with("ruler_left_bar_interact"),
                Sense::click(),
            );

            if corner_resp.clicked()
                || corner_resp.secondary_clicked()
                || top_ruler_resp.secondary_clicked()
                || left_ruler_resp.secondary_clicked()
            {
                self.ruler_unit_menu_open = !self.ruler_unit_menu_open;
                self.context_menu = None;
            }

            draw_rulers(
                &painter,
                full_rect,
                canvas_rect,
                paper_rect,
                pt_per_mm,
                self.ruler_unit,
                corner_resp.hovered(),
                self.ruler_unit_menu_open,
            );

            if self.ruler_unit_menu_open {
                let mut close_unit_menu = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let popup_pos = Pos2::new(corner_box.min.x + 1.0, corner_box.max.y + 2.0);
                let popup_resp = egui::Area::new(egui::Id::unique("ruler_unit_popup_menu"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(popup_pos)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::NONE
                            .fill(theme::bg_card())
                            .stroke(Stroke::new(1.0, theme::border_strong()))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(4))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 4],
                                blur: 12,
                                spread: 0,
                                color: Color32::from_black_alpha(120),
                            })
                            .show(ui, |ui| {
                                ui.set_min_width(142.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for unit in RulerUnit::ALL {
                                    let selected = self.ruler_unit == unit;
                                    let prefix = if selected { icons::CHECK } else { "   " };
                                    let label_color = if selected {
                                        theme::accent_amber()
                                    } else {
                                        theme::text_primary()
                                    };
                                    let fill = if selected {
                                        theme::accent_amber_fill()
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let stroke = if selected {
                                        Stroke::new(1.0, theme::accent_amber_border())
                                    } else {
                                        Stroke::NONE
                                    };
                                    let btn = egui::Button::new(
                                        egui::RichText::new(format!(
                                            "{prefix}  {}",
                                            unit.menu_label()
                                        ))
                                        .size(11.5)
                                        .color(label_color),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(egui::CornerRadius::same(5))
                                    .min_size(Vec2::new(134.0, 24.0));
                                    if ui.add(btn).clicked() {
                                        self.ruler_unit = unit;
                                        close_unit_menu = true;
                                    }
                                }
                            });
                    });

                let clicked_outside = ui.input(|i| {
                    (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                        && i.pointer.interact_pos().is_some_and(|p| {
                            !popup_resp.response.rect.contains(p) && !corner_box.contains(p)
                        })
                });
                if close_unit_menu || clicked_outside {
                    self.ruler_unit_menu_open = false;
                }
            }
        } else {
            self.ruler_unit_menu_open = false;
        }

        // --- 11) Menu Klik Kanan (Context Menu) di Kanvas ---
        if let Some(ctx_menu) = self.context_menu {
            let mut close_menu = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let screen_bounds = ui.ctx().content_rect();
            let menu_w = 245.0_f32;
            let est_h = if selected_layers.is_empty() {
                165.0
            } else {
                410.0
            };
            let menu_pos = Pos2::new(
                ctx_menu
                    .screen_pos
                    .x
                    .min((screen_bounds.max.x - menu_w - 8.0).max(screen_bounds.min.x)),
                ctx_menu
                    .screen_pos
                    .y
                    .min((screen_bounds.max.y - est_h - 8.0).max(screen_bounds.min.y)),
            );

            let area_resp = egui::Area::new(egui::Id::unique("canvas_right_click_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::border_strong()))
                        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(menu_w - 12.0);
                            if let Some(action) = show_canvas_context_menu(
                                ui,
                                document,
                                selected_layers,
                                ctx_menu.paper_mm,
                            ) {
                                event = CanvasEvent::ContextAction(action);
                                close_menu = true;
                            }
                        });
                });

            let clicked_outside = ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area_resp.response.rect.contains(p))
            });
            if close_menu || clicked_outside {
                self.context_menu = None;
            }
        }

        event
    }

    /// Mengembalikan `(x, y, width, height)` efektif dalam mm dengan memperhitungkan
    /// pratinjau drag aktif atau mode `FreeTransform`.
    fn effective_layer_rect_mm(
        &self,
        layer: &Layer,
        free_transform: Option<&FreeTransformState>,
    ) -> (f64, f64, f64, f64) {
        if let Some(ft) = free_transform
            && ft.layer_id == layer.id
        {
            return (ft.x_mm, ft.y_mm, ft.width_mm, ft.height_mm);
        }
        if let Some(ActiveCanvasDrag::MoveLayers {
            ref layer_ids,
            current_dx_mm,
            current_dy_mm,
            ..
        }) = self.active_drag
            && layer_ids.contains(&layer.id)
        {
            return (
                layer.x_mm + current_dx_mm,
                layer.y_mm + current_dy_mm,
                layer.width_mm,
                layer.height_mm,
            );
        }
        (layer.x_mm, layer.y_mm, layer.width_mm, layer.height_mm)
    }
}

/// Mengembalikan penyesuaian warna efektif untuk satu layer (memakai pratinjau live jika sedang diedit).
#[must_use]
pub fn effective_layer_color(
    layer: &Layer,
    color_session: Option<&ColorSessionState>,
) -> ColorAdjustments {
    if let Some(cs) = color_session
        && cs.layer_id == layer.id
    {
        return cs.adjustments;
    }
    layer.color
}

/// Mengambil tekstur GPU yang cocok dengan `(asset_id, color)`, fallback ke tekstur netral jika belum siap.
#[must_use]
pub fn lookup_layer_texture(
    textures: &HashMap<TextureCacheKey, TextureHandle>,
    asset_id: ImageAssetId,
    color: ColorAdjustments,
) -> Option<&TextureHandle> {
    textures
        .get(&(asset_id, color.cache_key()))
        .or_else(|| textures.get(&(asset_id, ColorAdjustments::neutral().cache_key())))
}

/// Menentukan posisi awal context bar: di bawah kotak jika ruang atas sempit agar tidak menutupi foto.
fn default_context_bar_pos(canvas_rect: Rect, target_rect: Rect, est_bar_w: f32) -> Pos2 {
    let x = target_rect.center().x - est_bar_w * 0.5;
    let y = if target_rect.min.y - canvas_rect.min.y >= 54.0 {
        target_rect.min.y - 44.0
    } else if canvas_rect.max.y - target_rect.max.y >= 54.0 {
        target_rect.max.y + 12.0
    } else {
        canvas_rect.min.y + 10.0
    };
    clamp_bar_pos(Pos2::new(x, y), canvas_rect, est_bar_w, 40.0)
}

/// Menjaga agar context bar yang digeser tetap mudah dijangkau di dalam area kanvas.
fn clamp_bar_pos(pos: Pos2, canvas_rect: Rect, est_bar_w: f32, est_bar_h: f32) -> Pos2 {
    let min_x = canvas_rect.min.x + 8.0;
    let max_x = (canvas_rect.max.x - est_bar_w.min(canvas_rect.width() - 16.0) - 8.0).max(min_x);
    let min_y = canvas_rect.min.y + 8.0;
    let max_y = (canvas_rect.max.y - est_bar_h - 8.0).max(min_y);
    Pos2::new(pos.x.clamp(min_x, max_x), pos.y.clamp(min_y, max_y))
}

/// Menggambar preview garis potong (Crop Marks / Outline) di kanvas di atas layer foto.
fn draw_canvas_cut_marks(
    painter: &egui::Painter,
    document: &Document,
    paper_rect: Rect,
    pt_per_mm: f32,
    cut_marks: CutMarksSettings,
    canvas: &CanvasView,
    free_transform: Option<&FreeTransformState>,
) {
    let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(45, 45, 45, 220));
    let mark_len = (cut_marks.mark_length_mm as f32 * pt_per_mm).max(4.0);

    for layer in &document.layers {
        if !layer.visible || !layer.is_image() {
            continue;
        }
        let (lx, ly, lw, lh) = canvas.effective_layer_rect_mm(layer, free_transform);
        let r = CanvasView::mm_rect_to_screen(paper_rect, pt_per_mm, lx, ly, lw, lh);

        match cut_marks.style {
            CutMarksStyle::FullOutline => {
                painter.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Middle);
            }
            CutMarksStyle::CornerMarks => {
                // Kiri-atas
                painter.line_segment(
                    [
                        Pos2::new(r.min.x - mark_len, r.min.y),
                        Pos2::new(r.min.x, r.min.y),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(r.min.x, r.min.y - mark_len),
                        Pos2::new(r.min.x, r.min.y),
                    ],
                    stroke,
                );
                // Kanan-atas
                painter.line_segment(
                    [
                        Pos2::new(r.max.x, r.min.y),
                        Pos2::new(r.max.x + mark_len, r.min.y),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(r.max.x, r.min.y - mark_len),
                        Pos2::new(r.max.x, r.min.y),
                    ],
                    stroke,
                );
                // Kiri-bawah
                painter.line_segment(
                    [
                        Pos2::new(r.min.x - mark_len, r.max.y),
                        Pos2::new(r.min.x, r.max.y),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(r.min.x, r.max.y),
                        Pos2::new(r.min.x, r.max.y + mark_len),
                    ],
                    stroke,
                );
                // Kanan-bawah
                painter.line_segment(
                    [
                        Pos2::new(r.max.x, r.max.y),
                        Pos2::new(r.max.x + mark_len, r.max.y),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(r.max.x, r.max.y),
                        Pos2::new(r.max.x, r.max.y + mark_len),
                    ],
                    stroke,
                );
            }
        }
    }
}

/// Menggambar satu Layer Teks ke kanvas sesuai ukuran tipografi (pt -> mm -> layar),
/// keluarga font, gaya tebal/miring, warna, dan perataan.
fn draw_text_layer(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    text: &TextLayerData,
    pt_per_mm: f32,
) {
    let font_size_mm = pt_to_mm(f64::from(text.font_size_pt)) as f32;
    let font_size_screen = (font_size_mm * pt_per_mm).max(4.0);
    let font_id = text_font_id(ctx, &text.font_family, &text.font_style, font_size_screen);
    let color =
        Color32::from_rgba_unmultiplied(text.color[0], text.color[1], text.color[2], text.color[3]);

    let line_height = font_size_screen * 1.32;
    let pad_x = (font_size_screen * 0.2).min(rect.width() * 0.1);
    let pad_y = (font_size_screen * 0.15).min(rect.height() * 0.1);

    let (anchor_x, align2) = match text.alignment {
        TextAlign::Left => (rect.min.x + pad_x, Align2::LEFT_TOP),
        TextAlign::Center => (rect.center().x, Align2::CENTER_TOP),
        TextAlign::Right => (rect.max.x - pad_x, Align2::RIGHT_TOP),
    };

    for (idx, line) in text.content.lines().enumerate() {
        let y = rect.min.y + pad_y + idx as f32 * line_height;
        painter.text(Pos2::new(anchor_x, y), align2, line, font_id.clone(), color);
    }
}

/// Mengonversi `CropRect` (`0..=1`) menjadi `Rect` UV tekstur `egui`.
#[must_use]
pub fn crop_to_uv_rect(crop: CropRect) -> Rect {
    let c = crop.clamped();
    Rect::from_min_max(
        Pos2::new(c.x as f32, c.y as f32),
        Pos2::new((c.x + c.width) as f32, (c.y + c.height) as f32),
    )
}

/// Merender gambar tekstur GPU dengan menerapkan `CropRect`, rotasi non-destruktif
/// (`rotation_quarter` × 90° CW), `flip_h`, dan `flip_v` secara identik dengan ekspor PDF & Cetak.
pub fn draw_transformed_image(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    crop: CropRect,
    rotation_quarter: u8,
    flip_h: bool,
    flip_v: bool,
) {
    let uv = crop_to_uv_rect(crop);
    let q = rotation_quarter % 4;
    if q == 0 && !flip_h && !flip_v {
        painter.image(tex_id, rect, uv, Color32::WHITE);
        return;
    }

    let tl = uv.left_top();
    let tr = uv.right_top();
    let br = uv.right_bottom();
    let bl = uv.left_bottom();

    let mut corners = match q {
        1 => [bl, tl, tr, br], // 90° CW
        2 => [br, bl, tl, tr], // 180°
        3 => [tr, br, bl, tl], // 270° CW (90° CCW)
        _ => [tl, tr, br, bl],
    };

    if flip_h {
        corners.swap(0, 1);
        corners.swap(3, 2);
    }
    if flip_v {
        corners.swap(0, 3);
        corners.swap(1, 2);
    }

    let screen_pos = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let mut mesh = egui::epaint::Mesh::with_texture(tex_id);
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: screen_pos[i],
            uv: corners[i],
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Tombol item untuk Menu Klik Kanan di kanvas dengan ikon berwarna & label pintasan rata kanan.
fn ctx_menu_item(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> bool {
    let icon_col = if enabled { tint } else { theme::text_muted() };
    let text_col = if enabled {
        theme::text_primary()
    } else {
        theme::text_muted()
    };

    let mut job = egui::text::LayoutJob::default();
    job.append(
        icon,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(13.5),
            color: icon_col,
            ..Default::default()
        },
    );
    job.append(
        &format!("  {label}"),
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(12.0),
            color: text_col,
            ..Default::default()
        },
    );

    let mut btn = egui::Button::new(job)
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::new(ui.available_width(), 24.0));
    if let Some(sc) = shortcut {
        btn = btn.shortcut_text(sc);
    }
    let resp = ui.add_enabled(enabled, btn);
    enabled && resp.clicked()
}

/// Isi Menu Klik Kanan (Context Menu) di kanvas untuk layer terpilih atau ruang kosong.
fn show_canvas_context_menu(
    ui: &mut egui::Ui,
    document: &Document,
    selected_layers: &[LayerId],
    paper_mm: (f64, f64),
) -> Option<ContextMenuAction> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 2.0;

    if selected_layers.is_empty() {
        ui.label(
            egui::RichText::new("CANVAS")
                .size(10.0)
                .strong()
                .color(theme::text_muted()),
        );
        ui.add_space(2.0);
        if ctx_menu_item(
            ui,
            icons::CLIPBOARD,
            theme::icon_sky(),
            &tr("canvas.ctx.paste"),
            Some(ShortcutAction::Paste.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::PasteFromClipboard);
        }
        if ctx_menu_item(
            ui,
            icons::IMAGES,
            theme::icon_emerald(),
            &tr("canvas.ctx.import"),
            Some(ShortcutAction::ImportPhotos.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::ImportPhotos);
        }
        if ctx_menu_item(
            ui,
            icons::TEXT_T,
            theme::icon_violet(),
            &tr("canvas.ctx.add_text_here"),
            Some(ShortcutAction::ToolText.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::PlaceNewTextAt {
                x_mm: paper_mm.0,
                y_mm: paper_mm.1,
            });
        }
        if ctx_menu_item(
            ui,
            icons::IMAGE_SQUARE,
            theme::icon_cyan(),
            &tr("canvas.ctx.add_placeholder"),
            Some(ShortcutAction::AddPlaceholder.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::OpenPlaceholderDialog);
        }
        ui.separator();
        if ctx_menu_item(
            ui,
            icons::SELECTION_ALL,
            theme::text_primary(),
            &tr("canvas.ctx.select_all"),
            Some(ShortcutAction::SelectAll.label()),
            !document.layers.is_empty(),
        ) {
            chosen = Some(ContextMenuAction::SelectAll);
        }
        if ctx_menu_item(
            ui,
            icons::GRID_FOUR,
            theme::icon_cyan(),
            &tr("canvas.ctx.auto_layout"),
            Some(ShortcutAction::AutoLayout.label()),
            !document.layers.is_empty(),
        ) {
            chosen = Some(ContextMenuAction::AutoLayout);
        }
        return chosen;
    }

    let primary_id = *selected_layers.last()?;
    let primary_layer = document.layer_by_id(primary_id);
    let single_sel = selected_layers.len() == 1;
    let any_unlocked = selected_layers
        .iter()
        .any(|id| document.layer_by_id(*id).is_some_and(|l| !l.locked));
    let single_unlocked = single_sel && primary_layer.is_some_and(|l| !l.locked);
    let single_image = single_unlocked && primary_layer.is_some_and(Layer::is_image);
    let single_text = single_unlocked && primary_layer.is_some_and(Layer::is_text);
    let single_placeholder = single_unlocked && primary_layer.is_some_and(Layer::is_placeholder);

    let header_txt = if single_sel {
        primary_layer
            .map(|l| l.name.clone())
            .unwrap_or_else(|| tr("panel.layers"))
    } else {
        format!("{} {}", selected_layers.len(), tr("opt.selected_count"))
    };
    ui.label(
        egui::RichText::new(header_txt)
            .size(10.5)
            .strong()
            .color(theme::accent_amber()),
    );
    ui.add_space(2.0);

    // --- Bagian 1: Transformasi Rotasi & Flip ---
    if ctx_menu_item(
        ui,
        icons::ARROW_CLOCKWISE,
        theme::icon_amber(),
        &tr("menu.object.rotate_cw"),
        Some(ShortcutAction::RotateCw90.label()),
        any_unlocked,
    ) {
        chosen = Some(ContextMenuAction::RotateCw90);
    }
    if ctx_menu_item(
        ui,
        icons::ARROW_COUNTER_CLOCKWISE,
        theme::icon_amber(),
        &tr("menu.object.rotate_ccw"),
        Some(ShortcutAction::RotateCcw90.label()),
        any_unlocked,
    ) {
        chosen = Some(ContextMenuAction::RotateCcw90);
    }
    if ctx_menu_item(
        ui,
        icons::ARROWS_CLOCKWISE,
        theme::icon_amber(),
        &tr("menu.object.rotate_180"),
        None,
        any_unlocked,
    ) {
        chosen = Some(ContextMenuAction::Rotate180);
    }
    if ctx_menu_item(
        ui,
        icons::FLIP_HORIZONTAL,
        theme::icon_cyan(),
        &tr("menu.object.flip_h"),
        Some(ShortcutAction::FlipHorizontal.label()),
        any_unlocked,
    ) {
        chosen = Some(ContextMenuAction::FlipHorizontal);
    }
    if ctx_menu_item(
        ui,
        icons::FLIP_VERTICAL,
        theme::icon_cyan(),
        &tr("menu.object.flip_v"),
        Some(ShortcutAction::FlipVertical.label()),
        any_unlocked,
    ) {
        chosen = Some(ContextMenuAction::FlipVertical);
    }

    // --- Bagian 2: Aksi Edit Layer Tunggal ---
    if single_sel {
        ui.separator();
        if ctx_menu_item(
            ui,
            icons::ARROWS_OUT,
            theme::icon_sky(),
            &tr("menu.object.free_transform"),
            Some(ShortcutAction::FreeTransform.label()),
            single_unlocked,
        ) {
            chosen = Some(ContextMenuAction::FreeTransform(primary_id));
        }
        if single_placeholder {
            if ctx_menu_item(
                ui,
                icons::IMAGES,
                theme::icon_emerald(),
                &tr("opt.fill_from_file"),
                None,
                true,
            ) {
                chosen = Some(ContextMenuAction::FillPlaceholderFromFile(primary_id));
            }
            if ctx_menu_item(
                ui,
                icons::CLIPBOARD,
                theme::icon_sky(),
                &tr("opt.paste_to_slot"),
                Some(ShortcutAction::Paste.label()),
                true,
            ) {
                chosen = Some(ContextMenuAction::PasteFromClipboard);
            }
        } else if single_image {
            if ctx_menu_item(
                ui,
                icons::CROP,
                theme::icon_cyan(),
                &tr("menu.photo.crop"),
                Some(ShortcutAction::ToolCrop.label()),
                true,
            ) {
                chosen = Some(ContextMenuAction::Crop(primary_id));
            }
            if primary_layer.is_some_and(|l| !l.crop.is_full())
                && ctx_menu_item(
                    ui,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    theme::text_secondary(),
                    &tr("menu.photo.crop_reset"),
                    None,
                    true,
                )
            {
                chosen = Some(ContextMenuAction::ResetCrop(primary_id));
            }
            if ctx_menu_item(
                ui,
                icons::SUN,
                theme::icon_amber(),
                &tr("menu.photo.color"),
                Some(ShortcutAction::ToolBrightness.label()),
                true,
            ) {
                chosen = Some(ContextMenuAction::ColorAdjust(primary_id));
            }
            if ctx_menu_item(
                ui,
                icons::IMAGE_SQUARE,
                theme::icon_cyan(),
                &tr("menu.object.clear_placeholder"),
                None,
                true,
            ) {
                chosen = Some(ContextMenuAction::ClearToPlaceholder(primary_id));
            }
        } else if single_text
            && ctx_menu_item(
                ui,
                icons::PENCIL_SIMPLE,
                theme::icon_violet(),
                &tr("opt.edit_text"),
                Some(ShortcutAction::ToolText.label()),
                true,
            )
        {
            chosen = Some(ContextMenuAction::EditText(primary_id));
        }

        if ctx_menu_item(
            ui,
            icons::CROSSHAIR,
            theme::icon_sky(),
            &tr("menu.object.center_paper"),
            None,
            single_unlocked,
        ) {
            chosen = Some(ContextMenuAction::CenterOnPaper(primary_id));
        }

        ui.separator();
        if ctx_menu_item(
            ui,
            icons::ARROW_LINE_UP,
            theme::text_secondary(),
            &tr("menu.object.order_top"),
            None,
            true,
        ) {
            chosen = Some(ContextMenuAction::MoveOrderExtreme {
                layer_id: primary_id,
                to_top: true,
            });
        }
        if ctx_menu_item(
            ui,
            icons::ARROW_UP,
            theme::text_secondary(),
            &tr("menu.object.order_up"),
            None,
            true,
        ) {
            chosen = Some(ContextMenuAction::MoveOrder {
                layer_id: primary_id,
                delta: 1,
            });
        }
        if ctx_menu_item(
            ui,
            icons::ARROW_DOWN,
            theme::text_secondary(),
            &tr("menu.object.order_down"),
            None,
            true,
        ) {
            chosen = Some(ContextMenuAction::MoveOrder {
                layer_id: primary_id,
                delta: -1,
            });
        }
        if ctx_menu_item(
            ui,
            icons::ARROW_LINE_DOWN,
            theme::text_secondary(),
            &tr("menu.object.order_bottom"),
            None,
            true,
        ) {
            chosen = Some(ContextMenuAction::MoveOrderExtreme {
                layer_id: primary_id,
                to_top: false,
            });
        }

        if let Some(layer) = primary_layer {
            let lock_lbl = if layer.locked {
                tr("menu.object.unlock")
            } else {
                tr("menu.object.lock")
            };
            let lock_icon = if layer.locked {
                icons::LOCK_SIMPLE_OPEN
            } else {
                icons::LOCK_SIMPLE
            };
            if ctx_menu_item(ui, lock_icon, theme::icon_amber(), &lock_lbl, None, true) {
                chosen = Some(ContextMenuAction::ToggleLocked {
                    layer_id: primary_id,
                    locked: !layer.locked,
                });
            }
        }
    }

    // --- Bagian 3: Duplikat, Salin, Potong, Hapus ---
    ui.separator();
    if ctx_menu_item(
        ui,
        icons::STACK_PLUS,
        theme::icon_amber(),
        &tr("menu.edit.duplicate"),
        Some(ShortcutAction::DuplicateLayer.label()),
        true,
    ) {
        chosen = Some(ContextMenuAction::DuplicateSelected);
    }
    if ctx_menu_item(
        ui,
        icons::COPY,
        theme::text_primary(),
        &tr("menu.edit.copy"),
        Some(ShortcutAction::Copy.label()),
        true,
    ) {
        chosen = Some(ContextMenuAction::CopySelected);
    }
    if ctx_menu_item(
        ui,
        icons::SCISSORS,
        theme::text_primary(),
        &tr("menu.edit.cut"),
        Some(ShortcutAction::Cut.label()),
        true,
    ) {
        chosen = Some(ContextMenuAction::CutSelected);
    }
    if ctx_menu_item(
        ui,
        icons::TRASH,
        theme::icon_coral(),
        &if single_sel {
            tr("menu.edit.delete")
        } else {
            tr("menu.edit.delete_multi")
        },
        Some(ShortcutAction::DeleteLayer.label()),
        true,
    ) {
        chosen = Some(ContextMenuAction::DeleteSelected);
    }

    chosen
}

/// Mengecek apakah titik layar mengenai salah satu dari 8 handle transformasi / crop.
fn hit_test_transform_handle(rect: Rect, pos: Pos2) -> Option<TransformHandle> {
    for handle in TransformHandle::ALL {
        let h_pos = handle.pos_on_rect(rect);
        if (pos - h_pos).length() <= HANDLE_HIT_RADIUS_PT {
            return Some(handle);
        }
    }
    None
}

/// Menghitung `CropRect` baru (dalam `[0.0, 1.0]`) saat satu handle kotak crop ditarik.
fn apply_crop_handle_resize(
    handle: TransformHandle,
    orig: CropRect,
    dx: f64,
    dy: f64,
    target_norm_ratio: Option<f64>,
) -> CropRect {
    let orig_right = orig.x + orig.width;
    let orig_bottom = orig.y + orig.height;

    let mut left = orig.x;
    let mut right = orig_right;
    let mut top = orig.y;
    let mut bottom = orig_bottom;

    match handle {
        TransformHandle::NorthWest => {
            left = (orig.x + dx).clamp(0.0, orig_right - MIN_CROP_NORM);
            top = (orig.y + dy).clamp(0.0, orig_bottom - MIN_CROP_NORM);
        }
        TransformHandle::North => {
            top = (orig.y + dy).clamp(0.0, orig_bottom - MIN_CROP_NORM);
        }
        TransformHandle::NorthEast => {
            right = (orig_right + dx).clamp(orig.x + MIN_CROP_NORM, 1.0);
            top = (orig.y + dy).clamp(0.0, orig_bottom - MIN_CROP_NORM);
        }
        TransformHandle::East => {
            right = (orig_right + dx).clamp(orig.x + MIN_CROP_NORM, 1.0);
        }
        TransformHandle::SouthEast => {
            right = (orig_right + dx).clamp(orig.x + MIN_CROP_NORM, 1.0);
            bottom = (orig_bottom + dy).clamp(orig.y + MIN_CROP_NORM, 1.0);
        }
        TransformHandle::South => {
            bottom = (orig_bottom + dy).clamp(orig.y + MIN_CROP_NORM, 1.0);
        }
        TransformHandle::SouthWest => {
            left = (orig.x + dx).clamp(0.0, orig_right - MIN_CROP_NORM);
            bottom = (orig_bottom + dy).clamp(orig.y + MIN_CROP_NORM, 1.0);
        }
        TransformHandle::West => {
            left = (orig.x + dx).clamp(0.0, orig_right - MIN_CROP_NORM);
        }
    }

    let Some(norm_ratio) = target_norm_ratio.filter(|r| r.is_finite() && *r > 1e-6) else {
        return CropRect {
            x: left,
            y: top,
            width: (right - left).max(MIN_CROP_NORM),
            height: (bottom - top).max(MIN_CROP_NORM),
        }
        .clamped();
    };

    let desired_w = (right - left).max(MIN_CROP_NORM);
    let desired_h = (bottom - top).max(MIN_CROP_NORM);

    let (mut w, mut h) = match handle {
        TransformHandle::East | TransformHandle::West => (desired_w, desired_w / norm_ratio),
        TransformHandle::North | TransformHandle::South => (desired_h * norm_ratio, desired_h),
        _ => {
            let sw = desired_w / orig.width.max(1e-6);
            let sh = desired_h / orig.height.max(1e-6);
            if (sw - 1.0).abs() >= (sh - 1.0).abs() {
                (desired_w, desired_w / norm_ratio)
            } else {
                (desired_h * norm_ratio, desired_h)
            }
        }
    };

    let cx = orig.x + orig.width / 2.0;
    let cy = orig.y + orig.height / 2.0;
    let (max_w, max_h) = match handle {
        TransformHandle::NorthWest => (orig_right, orig_bottom),
        TransformHandle::NorthEast => (1.0 - orig.x, orig_bottom),
        TransformHandle::SouthWest => (orig_right, 1.0 - orig.y),
        TransformHandle::SouthEast => (1.0 - orig.x, 1.0 - orig.y),
        TransformHandle::North => (1.0, orig_bottom),
        TransformHandle::South => (1.0, 1.0 - orig.y),
        TransformHandle::West => (orig_right, 1.0),
        TransformHandle::East => (1.0 - orig.x, 1.0),
    };

    if w > max_w {
        w = max_w;
        h = w / norm_ratio;
    }
    if h > max_h {
        h = max_h;
        w = h * norm_ratio;
    }
    if w < MIN_CROP_NORM {
        w = MIN_CROP_NORM;
        h = (w / norm_ratio).min(max_h);
    }
    if h < MIN_CROP_NORM {
        h = MIN_CROP_NORM;
        w = (h * norm_ratio).min(max_w);
    }

    let (x, y) = match handle {
        TransformHandle::NorthWest => (orig_right - w, orig_bottom - h),
        TransformHandle::NorthEast => (orig.x, orig_bottom - h),
        TransformHandle::SouthWest => (orig_right - w, orig.y),
        TransformHandle::SouthEast => (orig.x, orig.y),
        TransformHandle::North => (
            (cx - w / 2.0).clamp(0.0, (1.0 - w).max(0.0)),
            orig_bottom - h,
        ),
        TransformHandle::South => ((cx - w / 2.0).clamp(0.0, (1.0 - w).max(0.0)), orig.y),
        TransformHandle::West => (
            orig_right - w,
            (cy - h / 2.0).clamp(0.0, (1.0 - h).max(0.0)),
        ),
        TransformHandle::East => (orig.x, (cy - h / 2.0).clamp(0.0, (1.0 - h).max(0.0))),
    };

    CropRect {
        x,
        y,
        width: w,
        height: h,
    }
    .clamped()
}

/// Menghitung persegi baru `(x, y, w, h)` dalam mm saat satu handle transformasi bebas ditarik.
#[allow(clippy::too_many_arguments)]
fn apply_handle_resize(
    handle: TransformHandle,
    orig_x: f64,
    orig_y: f64,
    orig_w: f64,
    orig_h: f64,
    dx: f64,
    dy: f64,
    keep_aspect: bool,
) -> (f64, f64, f64, f64) {
    let orig_right = orig_x + orig_w;
    let orig_bottom = orig_y + orig_h;
    let aspect = if orig_h > 1e-6 { orig_w / orig_h } else { 1.0 };

    let mut left = orig_x;
    let mut right = orig_right;
    let mut top = orig_y;
    let mut bottom = orig_bottom;

    match handle {
        TransformHandle::NorthWest => {
            left = (orig_x + dx).min(orig_right - MIN_LAYER_MM);
            top = (orig_y + dy).min(orig_bottom - MIN_LAYER_MM);
        }
        TransformHandle::North => {
            top = (orig_y + dy).min(orig_bottom - MIN_LAYER_MM);
        }
        TransformHandle::NorthEast => {
            right = (orig_right + dx).max(orig_x + MIN_LAYER_MM);
            top = (orig_y + dy).min(orig_bottom - MIN_LAYER_MM);
        }
        TransformHandle::East => {
            right = (orig_right + dx).max(orig_x + MIN_LAYER_MM);
        }
        TransformHandle::SouthEast => {
            right = (orig_right + dx).max(orig_x + MIN_LAYER_MM);
            bottom = (orig_bottom + dy).max(orig_y + MIN_LAYER_MM);
        }
        TransformHandle::South => {
            bottom = (orig_bottom + dy).max(orig_y + MIN_LAYER_MM);
        }
        TransformHandle::SouthWest => {
            left = (orig_x + dx).min(orig_right - MIN_LAYER_MM);
            bottom = (orig_bottom + dy).max(orig_y + MIN_LAYER_MM);
        }
        TransformHandle::West => {
            left = (orig_x + dx).min(orig_right - MIN_LAYER_MM);
        }
    }

    let mut new_w = (right - left).max(MIN_LAYER_MM);
    let mut new_h = (bottom - top).max(MIN_LAYER_MM);

    if keep_aspect && handle.is_corner() {
        let scale_w = new_w / orig_w.max(1e-6);
        let scale_h = new_h / orig_h.max(1e-6);
        if (scale_w - 1.0).abs() >= (scale_h - 1.0).abs() {
            new_h = (new_w / aspect).max(MIN_LAYER_MM);
            new_w = new_h * aspect;
        } else {
            new_w = (new_h * aspect).max(MIN_LAYER_MM);
            new_h = new_w / aspect;
        }

        match handle {
            TransformHandle::NorthWest => {
                left = orig_right - new_w;
                top = orig_bottom - new_h;
            }
            TransformHandle::NorthEast => {
                left = orig_x;
                top = orig_bottom - new_h;
            }
            TransformHandle::SouthWest => {
                left = orig_right - new_w;
                top = orig_y;
            }
            TransformHandle::SouthEast => {
                left = orig_x;
                top = orig_y;
            }
            _ => {}
        }
    }

    (left, top, new_w, new_h)
}

/// Memilih interval angka penggaris (dalam satuan aktif `mm` atau `cm`) agar label tidak saling bertumpuk.
fn choose_ruler_step(pt_per_unit: f32, unit: RulerUnit) -> f32 {
    let candidates: &[f32] = match unit {
        RulerUnit::Mm => &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0],
        RulerUnit::Cm => &[0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0],
    };
    let min_label_spacing_pt = 48.0;
    for &step in candidates {
        if step * pt_per_unit >= min_label_spacing_pt {
            return step;
        }
    }
    *candidates.last().unwrap_or(&100.0)
}

/// Menentukan jumlah sub-pembagian garis kecil untuk setiap langkah utama penggaris.
fn ruler_minor_divisions(step_units: f32, pt_per_unit: f32) -> usize {
    let is_power_of_ten = (step_units - 1.0).abs() < 1e-3
        || (step_units - 10.0).abs() < 1e-3
        || (step_units - 100.0).abs() < 1e-3;
    if is_power_of_ten && (step_units / 10.0) * pt_per_unit >= 5.0 {
        10
    } else if (step_units - 2.0).abs() < 1e-3 || (step_units - 20.0).abs() < 1e-3 {
        4
    } else {
        5
    }
}

/// Memformat angka penggaris agar rapi (`0`, `0.5`, `1`, `5`, tanpa `-0`).
fn format_ruler_value(val: f32) -> String {
    let clean = if val.abs() < 1e-3 { 0.0 } else { val };
    if (clean - clean.round()).abs() < 1e-3 {
        format!("{}", clean.round() as i32)
    } else {
        format!("{clean:.1}")
    }
}

/// Menggambar penggaris (mm atau cm) di pinggir atas dan kiri kanvas beserta kotak satuan di sudut.
#[allow(clippy::too_many_arguments)]
fn draw_rulers(
    painter: &egui::Painter,
    full_rect: Rect,
    canvas_rect: Rect,
    paper_rect: Rect,
    pt_per_mm: f32,
    unit: RulerUnit,
    corner_hovered: bool,
    menu_open: bool,
) {
    let ruler_bg = theme::bg_chrome();
    let ruler_border = theme::border_subtle();
    let tick_major = theme::text_secondary();
    let tick_minor = theme::text_muted();
    let label_color = theme::text_secondary();

    let top_bar = Rect::from_min_max(
        Pos2::new(canvas_rect.min.x, full_rect.min.y),
        Pos2::new(full_rect.max.x, canvas_rect.min.y),
    );
    let left_bar = Rect::from_min_max(
        Pos2::new(full_rect.min.x, canvas_rect.min.y),
        Pos2::new(canvas_rect.min.x, full_rect.max.y),
    );
    let corner_box = Rect::from_min_max(full_rect.min, canvas_rect.min);

    painter.rect_filled(top_bar, 0.0, ruler_bg);
    painter.rect_filled(left_bar, 0.0, ruler_bg);

    let corner_bg = if menu_open {
        theme::accent_amber_fill()
    } else if corner_hovered {
        theme::bg_control_hover()
    } else {
        theme::bg_control()
    };
    painter.rect_filled(corner_box, 0.0, corner_bg);

    let pt_per_unit = pt_per_mm * unit.mm_per_unit();
    let step_units = choose_ruler_step(pt_per_unit, unit);
    let minor_divs = ruler_minor_divisions(step_units, pt_per_unit);
    let minor_step_units = step_units / minor_divs as f32;

    let start_x_u =
        ((canvas_rect.min.x - paper_rect.min.x) / pt_per_unit / step_units).floor() * step_units;
    let end_x_u =
        ((canvas_rect.max.x - paper_rect.min.x) / pt_per_unit / step_units).ceil() * step_units;
    let mut u_x = start_x_u;
    while u_x <= end_x_u + step_units * 0.01 {
        let x = paper_rect.min.x + u_x * pt_per_unit;
        if x >= canvas_rect.min.x && x <= canvas_rect.max.x {
            painter.line_segment(
                [
                    Pos2::new(x, top_bar.max.y - 9.0),
                    Pos2::new(x, top_bar.max.y),
                ],
                Stroke::new(1.0, tick_major),
            );
            painter.text(
                Pos2::new(x + 3.0, top_bar.min.y + 2.0),
                Align2::LEFT_TOP,
                format_ruler_value(u_x),
                FontId::proportional(9.5),
                label_color,
            );
        }
        if minor_step_units * pt_per_unit >= 4.5 {
            for i in 1..minor_divs {
                let sub_x = paper_rect.min.x + (u_x + minor_step_units * i as f32) * pt_per_unit;
                if sub_x >= canvas_rect.min.x && sub_x <= canvas_rect.max.x {
                    let is_half = minor_divs % 2 == 0 && i == minor_divs / 2;
                    let tick_len = if is_half { 6.0 } else { 3.5 };
                    painter.line_segment(
                        [
                            Pos2::new(sub_x, top_bar.max.y - tick_len),
                            Pos2::new(sub_x, top_bar.max.y),
                        ],
                        Stroke::new(1.0, if is_half { tick_major } else { tick_minor }),
                    );
                }
            }
        }
        u_x += step_units;
    }

    let start_y_u =
        ((canvas_rect.min.y - paper_rect.min.y) / pt_per_unit / step_units).floor() * step_units;
    let end_y_u =
        ((canvas_rect.max.y - paper_rect.min.y) / pt_per_unit / step_units).ceil() * step_units;
    let mut u_y = start_y_u;
    while u_y <= end_y_u + step_units * 0.01 {
        let y = paper_rect.min.y + u_y * pt_per_unit;
        if y >= canvas_rect.min.y && y <= canvas_rect.max.y {
            painter.line_segment(
                [
                    Pos2::new(left_bar.max.x - 8.0, y),
                    Pos2::new(left_bar.max.x, y),
                ],
                Stroke::new(1.0, tick_major),
            );
            painter.text(
                Pos2::new(left_bar.min.x + 2.0, y + 2.0),
                Align2::LEFT_TOP,
                format_ruler_value(u_y),
                FontId::proportional(8.5),
                label_color,
            );
        }
        if minor_step_units * pt_per_unit >= 4.5 {
            for i in 1..minor_divs {
                let sub_y = paper_rect.min.y + (u_y + minor_step_units * i as f32) * pt_per_unit;
                if sub_y >= canvas_rect.min.y && sub_y <= canvas_rect.max.y {
                    let is_half = minor_divs % 2 == 0 && i == minor_divs / 2;
                    let tick_len = if is_half { 6.0 } else { 3.5 };
                    painter.line_segment(
                        [
                            Pos2::new(left_bar.max.x - tick_len, sub_y),
                            Pos2::new(left_bar.max.x, sub_y),
                        ],
                        Stroke::new(1.0, if is_half { tick_major } else { tick_minor }),
                    );
                }
            }
        }
        u_y += step_units;
    }

    let unit_text_col = if menu_open || corner_hovered {
        theme::accent_amber()
    } else {
        theme::text_primary()
    };
    painter.text(
        corner_box.center() - Vec2::new(0.5, 0.5),
        Align2::CENTER_CENTER,
        unit.short_label(),
        FontId::proportional(9.5),
        unit_text_col,
    );

    // Segitiga kecil di pojok kanan-bawah kotak satuan sebagai penanda bisa diklik
    let tri_color = if menu_open || corner_hovered {
        theme::accent_amber()
    } else {
        theme::text_muted()
    };
    let br = corner_box.right_bottom() - Vec2::new(2.0, 2.0);
    painter.add(egui::Shape::convex_polygon(
        vec![br, Pos2::new(br.x - 4.0, br.y), Pos2::new(br.x, br.y - 4.0)],
        tri_color,
        Stroke::NONE,
    ));

    painter.line_segment(
        [
            Pos2::new(full_rect.min.x, canvas_rect.min.y),
            Pos2::new(full_rect.max.x, canvas_rect.min.y),
        ],
        Stroke::new(1.0, ruler_border),
    );
    painter.line_segment(
        [
            Pos2::new(canvas_rect.min.x, full_rect.min.y),
            Pos2::new(canvas_rect.min.x, full_rect.max.y),
        ],
        Stroke::new(1.0, ruler_border),
    );
}

/// Menggambar persegi dengan garis putus-putus.
fn draw_dashed_rect(
    painter: &egui::Painter,
    rect: Rect,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for i in 0..4 {
        draw_dashed_line(
            painter,
            corners[i],
            corners[(i + 1) % 4],
            stroke,
            dash_len,
            gap_len,
        );
    }
}

/// Menggambar satu segmen garis putus-putus dari `start` ke `end`.
fn draw_dashed_line(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let delta = end - start;
    let total_len = delta.length();
    if total_len <= f32::EPSILON {
        return;
    }
    let dir = delta / total_len;
    let step = dash_len + gap_len;
    let mut dist = 0.0;
    while dist < total_len {
        let seg_end = (dist + dash_len).min(total_len);
        painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
        dist += step;
    }
}

/// Membaca posisi kursor mouse langsung dari sistem operasi (Win32) dalam koordinat
/// logis viewport egui. Sangat penting saat OLE Drag & Drop dari Windows File Explorer,
/// karena Windows menahan event `WM_MOUSEMOVE` selama file sedang diseret di atas jendela.
#[cfg(windows)]
#[must_use]
pub fn os_cursor_in_viewport(ctx: &egui::Context) -> Option<Pos2> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetCursorPos, WindowFromPoint,
    };

    let mut screen_pt = POINT { x: 0, y: 0 };
    // SAFETY: `screen_pt` adalah pointer valid ke struct lokal `POINT`.
    if unsafe { GetCursorPos(&mut screen_pt) } == 0 {
        return None;
    }

    let ppp = ctx.pixels_per_point().max(0.5);
    let content_rect = ctx.content_rect();
    let expected_w = (content_rect.width() * ppp).round() as i32;
    let expected_h = (content_rect.height() * ppp).round() as i32;

    // Cara 1: Cek window tepat di bawah kursor; verifikasi ukurannya cocok dengan viewport aplikasi
    // agar tidak tertipu jendela bayangan drag (ghost image) milik Windows Explorer.
    // SAFETY: `WindowFromPoint` aman dipanggil dengan `POINT` by-value.
    let hwnd = unsafe { WindowFromPoint(screen_pt) };
    if !hwnd.is_null() {
        let mut client_rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `hwnd` non-null dan `client_rect` struct lokal valid.
        if unsafe { GetClientRect(hwnd, &mut client_rect) } != 0 {
            let cw = client_rect.right - client_rect.left;
            let ch = client_rect.bottom - client_rect.top;
            if (cw - expected_w).abs() <= 4 && (ch - expected_h).abs() <= 4 {
                let mut client_pt = screen_pt;
                // SAFETY: `hwnd` non-null dan `client_pt` struct lokal valid.
                if unsafe { ScreenToClient(hwnd, &mut client_pt) } != 0 {
                    return Some(Pos2::new(
                        client_pt.x as f32 / ppp,
                        client_pt.y as f32 / ppp,
                    ));
                }
            }
        }
    }

    // Cara 2 (cadangan aman bila jendela ghost drag menutupi kursor):
    // Hitung relatif terhadap posisi `inner_rect` viewport di layar.
    let inner_min = ctx.input(|i| i.viewport().inner_rect.map(|r| r.min))?;
    Some(Pos2::new(
        screen_pt.x as f32 / ppp - inner_min.x,
        screen_pt.y as f32 / ppp - inner_min.y,
    ))
}

#[cfg(not(windows))]
#[must_use]
pub fn os_cursor_in_viewport(ctx: &egui::Context) -> Option<Pos2> {
    ctx.input(|i| i.pointer.latest_pos())
}

/// Menggambar satu bingkai Placeholder foto siap pakai di atas kertas putih.
/// Saat file foto sedang diseret di atas bingkai ini (`is_drop_target == true`),
/// bingkai menyala sorotan Amber hangat agar pengguna tahu persis slot mana yang akan terisi.
fn draw_placeholder_slot(
    painter: &egui::Painter,
    rect: Rect,
    preset_label: &str,
    width_mm: f64,
    height_mm: f64,
    rotation_quarter: u8,
    is_drop_target: bool,
) {
    let (fill, border_col, icon_col, text_col) = if is_drop_target {
        (
            Color32::from_rgba_unmultiplied(229, 164, 59, 64),
            theme::accent_amber(),
            Color32::from_rgb(168, 98, 12),
            Color32::from_rgb(112, 64, 8),
        )
    } else {
        (
            Color32::from_rgb(238, 242, 248),
            Color32::from_rgb(122, 140, 168),
            Color32::from_rgb(96, 114, 142),
            Color32::from_rgb(76, 88, 108),
        )
    };

    painter.rect_filled(rect, 0.0, fill);
    if is_drop_target {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.5, border_col),
            egui::StrokeKind::Inside,
        );
    } else {
        draw_dashed_rect(
            painter,
            rect.shrink(1.0),
            Stroke::new(1.2, border_col),
            5.0,
            3.5,
        );
    }

    // Penanda orientasi kecil jika Placeholder sudah diputar (90°/180°/270°)
    let rot_tag = match rotation_quarter % 4 {
        1 => Some("↻ 90°"),
        2 => Some("↻ 180°"),
        3 => Some("↺ 90°"),
        _ => None,
    };
    if let Some(tag) = rot_tag
        && rect.width() >= 42.0
        && rect.height() >= 26.0
    {
        painter.text(
            Pos2::new(rect.max.x - 4.0, rect.min.y + 3.0),
            Align2::RIGHT_TOP,
            tag,
            FontId::proportional(9.0),
            if is_drop_target {
                text_col
            } else {
                Color32::from_rgb(180, 112, 18)
            },
        );
    }

    let min_dim = rect.width().min(rect.height());
    if min_dim < 26.0 {
        return;
    }

    let icon_sz = (min_dim * 0.28).clamp(13.0, 30.0);
    let center = rect.center();

    if is_drop_target && rect.height() >= 48.0 {
        painter.text(
            center - Vec2::new(0.0, 8.0),
            Align2::CENTER_CENTER,
            icons::DOWNLOAD_SIMPLE,
            FontId::proportional(icon_sz),
            icon_col,
        );
        painter.text(
            center + Vec2::new(0.0, icon_sz * 0.5 + 4.0),
            Align2::CENTER_CENTER,
            tr("canvas.drop_here_slot"),
            FontId::proportional((min_dim * 0.14).clamp(9.0, 12.5)),
            text_col,
        );
        return;
    }

    if rect.height() >= 66.0 && rect.width() >= 58.0 {
        painter.text(
            center - Vec2::new(0.0, 14.0),
            Align2::CENTER_CENTER,
            icons::IMAGE_SQUARE,
            FontId::proportional(icon_sz),
            icon_col,
        );
        painter.text(
            center + Vec2::new(0.0, icon_sz * 0.45),
            Align2::CENTER_CENTER,
            preset_label,
            FontId::proportional((min_dim * 0.14).clamp(9.5, 13.0)),
            text_col,
        );
        painter.text(
            center + Vec2::new(0.0, icon_sz * 0.45 + 13.0),
            Align2::CENTER_CENTER,
            format!("{width_mm:.0}×{height_mm:.0} mm"),
            FontId::proportional(9.5),
            Color32::from_rgb(115, 126, 145),
        );
    } else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            preset_label,
            FontId::proportional(9.5),
            text_col,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skala_dan_format_penggaris_mm_dan_cm_akurat() {
        assert_eq!(RulerUnit::Mm.mm_per_unit(), 1.0);
        assert_eq!(RulerUnit::Cm.mm_per_unit(), 10.0);
        assert_eq!(format_ruler_value(-0.0001), "0");
        assert_eq!(format_ruler_value(10.0), "10");
        assert_eq!(format_ruler_value(1.5), "1.5");
        assert_eq!(choose_ruler_step(2.0, RulerUnit::Mm), 50.0);
        assert_eq!(choose_ruler_step(20.0, RulerUnit::Cm), 5.0);
        assert_eq!(choose_ruler_step(60.0, RulerUnit::Cm), 1.0);
    }
}
