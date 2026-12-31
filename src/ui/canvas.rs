//! Area kanvas tengah: menampilkan kertas dokumen, semua layer foto (crop UV + warna),
//! seleksi & pindah layer, ubah ukuran bebas (Ctrl+T), mode Crop non-destruktif (C),
//! context bar melayang yang bisa digeser & diedit langsung (L, Link/Unlink, T),
//! garis margin, penggaris mm, navigasi zoom/geser, serta overlay drag & drop.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::{ColorAdjustments, ColorCacheKey};
use crate::core::crop::{
    CropPreset, CropRect, MIN_CROP_NORM, compute_cropped_layer_rect_mm, fit_crop_rect_to_aspect,
    full_image_rect_mm,
};
use crate::core::document::{
    CutMarksSettings, CutMarksStyle, Document, GuideId, GuideLine, GuideOrientation,
    GuideSnapTarget, Layer, LayerId, LayerKind, LayerSelectMode, MIN_LAYER_MM,
    snap_guide_position_mm, snap_rect_to_guides_mm,
};
use crate::core::effects::{LayerStyle, StrokePosition};
use crate::core::i18n::tr;
use crate::core::image_asset::ImageAssetId;
use crate::core::polaroid::{POLAROID_OUTER_BORDER_MM, POLAROID_OUTER_BORDER_RGBA, PolaroidFrame};
use crate::core::system_fonts::system_font_catalog;
use crate::core::text::{
    DEFAULT_SAMPLE_TEXT, MAX_FONT_SIZE_PT, MIN_FONT_SIZE_PT, TextAlign, TextLayerData,
};
use crate::core::units::{
    DisplayUnit, current_display_unit, mm_to_px_f64, pt_to_mm, px_to_mm, set_display_unit,
};
use crate::ui::fonts::text_font_id;
use crate::ui::shortcuts::ShortcutAction;
use crate::ui::theme;
use crate::ui::tool_options_bar::show_font_family_picker;
use crate::ui::toolbar::Tool;

/// Kunci cache tekstur GPU: `(ImageAssetId, ColorAdjustments::cache_key())`.
/// Layer yang berbagi aset dan pengaturan warna yang sama akan berbagi satu tekstur GPU.
pub type TextureCacheKey = (ImageAssetId, ColorCacheKey);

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
    /// Jika layer memakai bingkai Polaroid, simpan persegi kartu luar `(x, y, w, h)` agar
    /// ukuran kartu Polaroid tidak berubah saat foto di dalam jendelanya di-crop.
    pub polaroid_card_rect_mm: Option<(f64, f64, f64, f64)>,
}

impl CropSessionState {
    #[must_use]
    pub fn from_layer(layer: &Layer, orig_w_px: u32, orig_h_px: u32) -> Self {
        let (px, py, pw, ph) = layer.effective_photo_rect_mm();
        let full_rect_mm = full_image_rect_mm(px, py, pw, ph, layer.crop);
        let is_polaroid = layer.polaroid.is_some();
        Self {
            layer_id: layer.id,
            full_rect_mm,
            orig_w_px: orig_w_px.max(1),
            orig_h_px: orig_h_px.max(1),
            crop: layer.crop.clamped(),
            preset: CropPreset::Free,
            landscape: pw > ph,
            apply_preset_size: !is_polaroid,
            custom_size_mm: if is_polaroid { Some((pw, ph)) } else { None },
            link_size_ratio: is_polaroid,
            polaroid_card_rect_mm: if is_polaroid {
                Some((layer.x_mm, layer.y_mm, layer.width_mm, layer.height_mm))
            } else {
                None
            },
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
    pub fn active_label(&self) -> String {
        if self.custom_size_mm.is_some() {
            tr("paper.custom")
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
    /// Ukuran kotak nyata hasil pengukuran font asli di kanvas (agar kotak seleksi pas tanpa meluber).
    pub measured_width_mm: Option<f64>,
    pub measured_height_mm: Option<f64>,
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
            measured_width_mm: None,
            measured_height_mm: None,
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
            measured_width_mm: Some(layer.width_mm),
            measured_height_mm: Some(layer.height_mm),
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
    CreateGuide {
        base_orientation: GuideOrientation,
        orientation: GuideOrientation,
        position_mm: f64,
    },
    MoveGuide {
        guide_id: GuideId,
        orientation: GuideOrientation,
        position_mm: f64,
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
    OpenPolaroidAddDialog,
    EditPolaroidSelected,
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
    AddGuide {
        orientation: GuideOrientation,
        position_mm: f64,
    },
    MoveGuide {
        guide_id: GuideId,
        position_mm: f64,
    },
    RemoveGuide {
        guide_id: GuideId,
    },
}

/// Durasi animasi transisi kamera (zoom fokus & kembali) dalam detik.
const CAMERA_ANIM_DURATION_SECS: f64 = 0.24;

/// Pergeseran vertikal ringan ke atas (egui point) saat fokus objek agar floating bar bawah punya ruang lega.
const FOCUS_VERTICAL_HEADROOM_PT: f32 = 24.0;

/// Batas maksimum auto-zoom saat fokus Crop (400%) agar foto kecil tetap tajam & tidak terlalu pecah.
const CROP_FOCUS_MAX_ZOOM: f32 = 4.0;

/// State animasi transisi kamera (zoom & pan) yang mulus dengan interpolasi log-zoom + ease-out cubic.
#[derive(Debug, Clone, Copy)]
struct CameraAnimation {
    start_zoom: f32,
    start_pan: Vec2,
    target_zoom: f32,
    target_pan: Vec2,
    /// Waktu mulai dari `egui::InputState::time` (diisi pada frame pertama).
    start_time: Option<f64>,
    duration_secs: f64,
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
    /// Animasi transisi kamera yang sedang berjalan (mis. auto zoom fokus saat Crop).
    camera_anim: Option<CameraAnimation>,
    /// Posisi kamera `(zoom, pan_offset)` sebelum masuk mode fokus (untuk dipulihkan mulus saat keluar).
    saved_focus_camera: Option<(f32, Vec2)>,
    /// Tampilkan garis putus-putus batas margin di atas kertas.
    pub show_margin_guides: bool,
    /// Tampilkan penggaris di tepi atas dan kiri kanvas.
    pub show_rulers: bool,
    /// Tampilkan Bar Konteks Melayang di atas kanvas saat mode Crop / Ubah Ukuran (bawaan: mati).
    pub show_floating_context_bar: bool,
    /// Otomatis zoom & fokus ke foto terpilih saat masuk mode Crop / Warna / Free Transform (bawaan: mati).
    pub auto_zoom_focus_on_edit: bool,
    /// Tampilkan garis bantu (*Guidelines*) di kanvas (`Ctrl+;`).
    pub show_guides: bool,
    /// Kunci semua garis bantu agar tidak tergeser saat menata foto (`Ctrl+Alt+;`).
    pub lock_guides: bool,
    /// Aktifkan tempel magnetis (*Snap to Guides*) saat menggeser layer.
    pub snap_to_guides: bool,
    /// ID garis bantu yang sedang dipilih (tampil merah putus-putus & bisa dihapus dengan `Delete`).
    pub selected_guide: Option<GuideId>,
    /// Apakah popup pilihan satuan penggaris (`mm` / `cm` / `m`) sedang terbuka.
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
            camera_anim: None,
            saved_focus_camera: None,
            show_margin_guides: true,
            show_rulers: true,
            show_floating_context_bar: false,
            auto_zoom_focus_on_edit: false,
            show_guides: true,
            lock_guides: false,
            snap_to_guides: true,
            selected_guide: None,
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
        self.camera_anim = None;
        self.needs_fit = true;
    }

    /// Mengatur zoom ke 100% dan memusatkan kertas.
    pub fn set_actual_size(&mut self) {
        self.camera_anim = None;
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
        self.camera_anim = None;
        let clamped = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if self.zoom > 0.0 {
            let ratio = clamped / self.zoom;
            self.pan_offset *= ratio;
        }
        self.zoom = clamped;
        self.needs_fit = false;
    }

    /// Apakah saat ini sedang menyimpan posisi kamera sebelum fokus (untuk toggle Fokus ↔ Kembali).
    #[must_use]
    pub const fn has_saved_focus_camera(&self) -> bool {
        self.saved_focus_camera.is_some()
    }

    /// Menyimpan posisi kamera saat ini sebelum masuk mode fokus (mis. Crop) agar bisa dikembalikan mulus.
    pub fn save_camera_for_focus(&mut self) {
        if self.saved_focus_camera.is_none() {
            let resting = match self.camera_anim {
                Some(anim) => (anim.target_zoom, anim.target_pan),
                None => (self.zoom, self.pan_offset),
            };
            self.saved_focus_camera = Some(resting);
        }
    }

    /// Memulai animasi zoom & geser halus ke area persegi dokumen tertentu (dalam mm) agar pas dan detail di tengah layar.
    pub fn animate_focus_on_rect_mm(&mut self, document: &Document, rect_mm: (f64, f64, f64, f64)) {
        let headroom = if self.show_floating_context_bar {
            FOCUS_VERTICAL_HEADROOM_PT
        } else {
            0.0
        };
        let (target_zoom, target_pan) =
            compute_focus_camera_for_rect(document, rect_mm, self.last_view_size, headroom);
        self.start_camera_animation(target_zoom, target_pan);
    }

    /// Mengembalikan kamera secara halus ke posisi sebelum mode fokus (jika tersimpan).
    pub fn restore_saved_camera_smooth(&mut self) {
        if let Some((orig_zoom, orig_pan)) = self.saved_focus_camera.take() {
            self.start_camera_animation(orig_zoom, orig_pan);
        }
    }

    fn start_camera_animation(&mut self, target_zoom: f32, target_pan: Vec2) {
        let clamped_zoom = target_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.needs_fit = false;
        let zoom_same = (self.zoom - clamped_zoom).abs() < 0.002;
        let pan_same = (self.pan_offset - target_pan).length() < 0.5;
        if zoom_same && pan_same {
            self.zoom = clamped_zoom;
            self.pan_offset = target_pan;
            self.camera_anim = None;
            return;
        }
        self.camera_anim = Some(CameraAnimation {
            start_zoom: self.zoom.max(MIN_ZOOM),
            start_pan: self.pan_offset,
            target_zoom: clamped_zoom,
            target_pan,
            start_time: None,
            duration_secs: CAMERA_ANIM_DURATION_SECS,
        });
    }

    fn step_camera_animation(&mut self, ctx: &egui::Context) {
        let Some(mut anim) = self.camera_anim else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let start = *anim.start_time.get_or_insert(now);
        let raw_t = ((now - start) / anim.duration_secs).clamp(0.0, 1.0) as f32;

        if raw_t >= 1.0 {
            self.zoom = anim.target_zoom;
            self.pan_offset = anim.target_pan;
            self.camera_anim = None;
            return;
        }

        // Kurva ease-out cubic + zoom logaritmik agar objek meluncur lurus mulus ke pusat layar
        let u = 1.0 - (1.0 - raw_t).powi(3);
        let z0 = anim.start_zoom.max(MIN_ZOOM);
        let z1 = anim.target_zoom.max(MIN_ZOOM);
        let cur_zoom = (z0 * (z1 / z0).powf(u)).clamp(MIN_ZOOM, MAX_ZOOM);
        let p0_unit = anim.start_pan / z0;
        let p1_unit = anim.target_pan / z1;
        let cur_pan = (p0_unit + (p1_unit - p0_unit) * u) * cur_zoom;

        self.zoom = cur_zoom;
        self.pan_offset = cur_pan;
        self.camera_anim = Some(anim);
        ctx.request_repaint();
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
        self.camera_anim = None;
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
        style_preview: Option<(&[LayerId], LayerStyle)>,
        active_tool: Tool,
        temp_pan_active: bool,
        files_being_dragged: bool,
        asset_being_dragged: bool,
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

        // Area penggaris atas, kiri, dan pojok satuan (didefinisikan di awal agar klik-tarik
        // keluar dari penggaris langsung menciptakan Guideline baru ala Photoshop / CorelDRAW).
        let corner_box = Rect::from_min_max(full_rect.min, canvas_rect.min);
        let top_ruler_bar = Rect::from_min_max(
            Pos2::new(canvas_rect.min.x, full_rect.min.y),
            Pos2::new(full_rect.max.x, canvas_rect.min.y),
        );
        let left_ruler_bar = Rect::from_min_max(
            Pos2::new(full_rect.min.x, canvas_rect.min.y),
            Pos2::new(canvas_rect.min.x, full_rect.max.y),
        );
        let (corner_resp, top_ruler_resp, left_ruler_resp) = if self.show_rulers {
            let active_unit = current_display_unit();
            let c_resp = ui
                .interact(
                    corner_box,
                    ui.scope_id().with("ruler_unit_corner_btn"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{} ({}) — {} (mm / cm / m)",
                    tr("unit.tooltip"),
                    active_unit.short_label(),
                    ShortcutAction::CycleDisplayUnit.label()
                ));
            let mut t_resp = ui.interact(
                top_ruler_bar,
                ui.scope_id().with("ruler_top_bar_interact"),
                Sense::click_and_drag(),
            );
            let mut l_resp = ui.interact(
                left_ruler_bar,
                ui.scope_id().with("ruler_left_bar_interact"),
                Sense::click_and_drag(),
            );
            if !self.lock_guides {
                t_resp = t_resp.on_hover_cursor(CursorIcon::ResizeVertical);
                l_resp = l_resp.on_hover_cursor(CursorIcon::ResizeHorizontal);
            }
            (Some(c_resp), Some(t_resp), Some(l_resp))
        } else {
            (None, None, None)
        };

        // Pastikan `selected_guide` tidak menunjuk ke guideline yang sudah dihapus (mis. setelah Undo)
        if let Some(sel_gid) = self.selected_guide
            && document.guide_by_id(sel_gid).is_none()
        {
            self.selected_guide = None;
        }

        if canvas_rect.width() > 20.0 && canvas_rect.height() > 20.0 {
            self.last_view_size = canvas_rect.size();
            if self.needs_fit {
                self.camera_anim = None;
                self.fit_to_viewport(document, canvas_rect.size());
            } else {
                self.step_camera_animation(ui.ctx());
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
        let any_drag_hover = files_being_dragged || asset_being_dragged;
        let drag_hover_pos = if any_drag_hover {
            ui.ctx().request_repaint();
            if files_being_dragged {
                os_cursor_in_viewport(ui.ctx())
                    .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                    .filter(|p| canvas_rect.contains(*p))
            } else {
                ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos()))
                    .filter(|p| canvas_rect.contains(*p))
            }
        } else {
            None
        };
        let effective_pointer_pos = if any_drag_hover {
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
        let alt_held = ui.input(|i| i.modifiers.alt);

        if response.dragged() && (middle_drag || (is_hand_mode && primary_down)) {
            self.camera_anim = None;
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
        // Gunakan `latest_pos()` agar posisi seret selalu mengikuti kursor asli tanpa loncat dari `press_origin`.
        let pointer_latest =
            ui.input(|i| i.pointer.latest_pos().or_else(|| i.pointer.interact_pos()));
        let canvas_pointer_allowed = response.hovered() || self.active_drag.is_some();
        let mut hover_cursor_override: Option<CursorIcon> = None;
        // Tunda penghapusan `active_drag` sampai akhir frame ini agar layer/placeholder
        // tetap tergambar di posisi tujuan saat dilepas (tanpa kedip balik 1 frame ke posisi lama!).
        let mut clear_drag_after_draw = false;
        let mut instant_selected_override: Option<LayerId> = None;
        let mut snapped_v_guide: Option<GuideId> = None;
        let mut snapped_h_guide: Option<GuideId> = None;
        let mut guide_drag_snap_target = GuideSnapTarget::None;

        // --- 4a) Tarik Guideline Baru dari Penggaris Atas / Kiri (Photoshop / CorelDRAW) ---
        if self.show_rulers
            && !self.lock_guides
            && !is_hand_mode
            && !middle_drag
            && self.active_drag.is_none()
            && primary_pressed
            && let Some(press_pos) = pointer_latest
        {
            if top_ruler_bar.contains(press_pos) {
                let (_, my) = self.screen_to_mm(paper_rect, press_pos);
                self.show_guides = true;
                self.selected_guide = None;
                self.context_menu = None;
                self.ruler_unit_menu_open = false;
                self.active_drag = Some(ActiveCanvasDrag::CreateGuide {
                    base_orientation: GuideOrientation::Horizontal,
                    orientation: GuideOrientation::Horizontal,
                    position_mm: my,
                });
            } else if left_ruler_bar.contains(press_pos) {
                let (mx, _) = self.screen_to_mm(paper_rect, press_pos);
                self.show_guides = true;
                self.selected_guide = None;
                self.context_menu = None;
                self.ruler_unit_menu_open = false;
                self.active_drag = Some(ActiveCanvasDrag::CreateGuide {
                    base_orientation: GuideOrientation::Vertical,
                    orientation: GuideOrientation::Vertical,
                    position_mm: mx,
                });
            }
        }

        // Proses lanjutan seret Guideline baru (`CreateGuide`) atau geser Guideline lama (`MoveGuide`)
        let dragging_guide = matches!(
            self.active_drag,
            Some(ActiveCanvasDrag::CreateGuide { .. } | ActiveCanvasDrag::MoveGuide { .. })
        );
        if dragging_guide {
            if (primary_down || primary_released)
                && let Some(cur_pos) = pointer_latest
            {
                let cur_mm = self.screen_to_mm(paper_rect, cur_pos);
                let over_ruler = self.show_rulers
                    && (top_ruler_bar.contains(cur_pos)
                        || left_ruler_bar.contains(cur_pos)
                        || corner_box.contains(cur_pos));
                // Feel berhenti (sticky detent) di tengah kertas (9 px) & tepi margin/kertas (5 px)
                // untuk SEMUA ukuran kertas! Tahan Ctrl untuk sementara mematikan snap halus.
                let center_tol_mm = 9.0 / f64::from(pt_per_mm.max(0.1));
                let edge_tol_mm = 5.0 / f64::from(pt_per_mm.max(0.1));
                match &mut self.active_drag {
                    Some(ActiveCanvasDrag::CreateGuide {
                        base_orientation,
                        orientation,
                        position_mm,
                    }) => {
                        *orientation = if alt_held {
                            match *base_orientation {
                                GuideOrientation::Horizontal => GuideOrientation::Vertical,
                                GuideOrientation::Vertical => GuideOrientation::Horizontal,
                            }
                        } else {
                            *base_orientation
                        };
                        let raw_mm = match *orientation {
                            GuideOrientation::Horizontal => cur_mm.1,
                            GuideOrientation::Vertical => cur_mm.0,
                        };
                        if !over_ruler && !ctrl_held {
                            let (snapped, target) = snap_guide_position_mm(
                                raw_mm,
                                *orientation,
                                document,
                                center_tol_mm,
                                edge_tol_mm,
                            );
                            *position_mm = snapped;
                            guide_drag_snap_target = target;
                        } else {
                            *position_mm = raw_mm;
                            guide_drag_snap_target = GuideSnapTarget::None;
                        }
                        hover_cursor_override = Some(if over_ruler {
                            CursorIcon::NotAllowed
                        } else if *orientation == GuideOrientation::Horizontal {
                            CursorIcon::ResizeVertical
                        } else {
                            CursorIcon::ResizeHorizontal
                        });
                    }
                    Some(ActiveCanvasDrag::MoveGuide {
                        orientation,
                        position_mm,
                        ..
                    }) => {
                        let raw_mm = match *orientation {
                            GuideOrientation::Horizontal => cur_mm.1,
                            GuideOrientation::Vertical => cur_mm.0,
                        };
                        if !over_ruler && !ctrl_held {
                            let (snapped, target) = snap_guide_position_mm(
                                raw_mm,
                                *orientation,
                                document,
                                center_tol_mm,
                                edge_tol_mm,
                            );
                            *position_mm = snapped;
                            guide_drag_snap_target = target;
                        } else {
                            *position_mm = raw_mm;
                            guide_drag_snap_target = GuideSnapTarget::None;
                        }
                        hover_cursor_override = Some(if over_ruler {
                            CursorIcon::NotAllowed
                        } else if *orientation == GuideOrientation::Horizontal {
                            CursorIcon::ResizeVertical
                        } else {
                            CursorIcon::ResizeHorizontal
                        });
                    }
                    _ => {}
                }
            }

            if primary_released || !primary_down {
                let drop_in_canvas = pointer_latest.is_some_and(|p| canvas_rect.contains(p));
                let drop_on_ruler = self.show_rulers
                    && pointer_latest.is_some_and(|p| {
                        top_ruler_bar.contains(p)
                            || left_ruler_bar.contains(p)
                            || corner_box.contains(p)
                    });
                match self.active_drag {
                    Some(ActiveCanvasDrag::CreateGuide {
                        orientation,
                        position_mm,
                        ..
                    }) => {
                        if drop_in_canvas && !drop_on_ruler {
                            event = CanvasEvent::AddGuide {
                                orientation,
                                position_mm,
                            };
                        }
                        clear_drag_after_draw = true;
                    }
                    Some(ActiveCanvasDrag::MoveGuide {
                        guide_id,
                        position_mm,
                        ..
                    }) => {
                        if drop_on_ruler {
                            event = CanvasEvent::RemoveGuide { guide_id };
                            if self.selected_guide == Some(guide_id) {
                                self.selected_guide = None;
                            }
                        } else {
                            event = CanvasEvent::MoveGuide {
                                guide_id,
                                position_mm,
                            };
                        }
                        clear_drag_after_draw = true;
                    }
                    _ => {}
                }
            }
        }

        if !dragging_guide && !is_hand_mode && !middle_drag && canvas_pointer_allowed {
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
                    // Cek klik pada Guideline terlebih dahulu (jika tampil & tidak terkunci)
                    if self.show_guides
                        && !self.lock_guides
                        && let Some(hit_guide) =
                            hit_test_guide(document, paper_rect, pt_per_mm, press_pos, 5.5)
                    {
                        self.selected_guide = Some(hit_guide.id);
                        self.active_drag = Some(ActiveCanvasDrag::MoveGuide {
                            guide_id: hit_guide.id,
                            orientation: hit_guide.orientation,
                            position_mm: hit_guide.position_mm,
                        });
                    } else {
                        self.selected_guide = None;
                        let (mx, my) = self.screen_to_mm(paper_rect, press_pos);
                        if let Some(hit_id) = document.hit_test_layer(mx, my) {
                            let select_mode =
                                LayerSelectMode::from_modifiers(ctrl_held, shift_held);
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
                                    instant_selected_override = Some(hit_id);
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

                if (primary_down || primary_released)
                    && let Some(cur_pos) = pointer_latest
                {
                    let cur_mm = self.screen_to_mm(paper_rect, cur_pos);
                    match &mut self.active_drag {
                        Some(ActiveCanvasDrag::MoveLayers {
                            layer_ids,
                            start_pointer_mm,
                            current_dx_mm,
                            current_dy_mm,
                            ..
                        }) => {
                            let mut dx = cur_mm.0 - start_pointer_mm.0;
                            let mut dy = cur_mm.1 - start_pointer_mm.1;
                            // Magnetic Snap ke Guideline (tahan Alt untuk geser bebas sementara)
                            if self.show_guides
                                && self.snap_to_guides
                                && !document.guides.is_empty()
                                && !alt_held
                                && let Some((bx, by, bw, bh)) =
                                    combined_layers_bounds_mm(document, layer_ids)
                            {
                                let tol_mm = 6.0 / f64::from(pt_per_mm.max(0.1));
                                let (sdx, sdy, vg, hg) = snap_rect_to_guides_mm(
                                    bx + dx,
                                    by + dy,
                                    bw,
                                    bh,
                                    &document.guides,
                                    tol_mm,
                                );
                                dx += sdx;
                                dy += sdy;
                                snapped_v_guide = vg;
                                snapped_h_guide = hg;
                            }
                            *current_dx_mm = dx;
                            *current_dy_mm = dy;
                            if primary_down {
                                hover_cursor_override = Some(CursorIcon::Move);
                            }
                        }
                        Some(ActiveCanvasDrag::MarqueeSelect { current_mm, .. }) => {
                            *current_mm = cur_mm;
                            if primary_down {
                                hover_cursor_override = Some(CursorIcon::Crosshair);
                            }
                        }
                        _ => {}
                    }
                }

                if primary_released || (!primary_down && self.active_drag.is_some()) {
                    match &self.active_drag {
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
                                    layer_ids: layer_ids.clone(),
                                    dx_mm: *current_dx_mm,
                                    dy_mm: *current_dy_mm,
                                };
                            } else if *narrow_on_click {
                                event = CanvasEvent::SelectLayer {
                                    layer_id: *clicked_layer_id,
                                    mode: LayerSelectMode::Single,
                                };
                            }
                            clear_drag_after_draw = true;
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
                                    additive: *additive,
                                };
                            } else if !*additive && !selected_layers.is_empty() {
                                event = CanvasEvent::SetSelection {
                                    layer_ids: Vec::new(),
                                    additive: false,
                                };
                            }
                            clear_drag_after_draw = true;
                        }
                        _ => {}
                    }
                }

                if hover_cursor_override.is_none()
                    && self.show_guides
                    && !self.lock_guides
                    && let Some(pos) = hovered_pos
                    && let Some(hit_g) = hit_test_guide(document, paper_rect, pt_per_mm, pos, 5.5)
                {
                    hover_cursor_override = Some(match hit_g.orientation {
                        GuideOrientation::Horizontal => CursorIcon::ResizeVertical,
                        GuideOrientation::Vertical => CursorIcon::ResizeHorizontal,
                    });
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
            } else if text_session.is_some()
                && response.clicked_by(egui::PointerButton::Primary)
                && let Some(pos) = response.interact_pointer_pos()
                && canvas_rect.contains(pos)
            {
                // Klik langsung di area kertas luar kotak ketik -> terapkan teks (ala Photoshop / CorelDRAW)
                event = CanvasEvent::ConfirmTextEdit;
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
        if dragging_guide {
            if let Some(icon) = hover_cursor_override {
                ui.ctx().set_cursor_icon(icon);
            }
        } else if response.hovered() {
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
        let hovered_placeholder_id = if any_drag_hover {
            self.cursor_mm
                .and_then(|(mx, my)| document.hit_test_placeholder(mx, my))
        } else {
            None
        };
        let hovered_replace_image_id = if asset_being_dragged && hovered_placeholder_id.is_none() {
            self.cursor_mm
                .and_then(|(mx, my)| document.hit_test_layer(mx, my))
                .filter(|&lid| {
                    document
                        .layer_by_id(lid)
                        .is_some_and(|l| !l.locked && l.is_image())
                })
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

                // Jika layer teks ini sedang diedit inline langsung di kanvas, jangan gambar dobel
                if editing_text_id == Some(layer.id) && text_session.is_some() {
                    continue;
                }

                let (lx, ly, lw, lh) = self.effective_layer_rect_mm(layer, free_transform.as_ref());
                let layer_screen = Self::mm_rect_to_screen(paper_rect, pt_per_mm, lx, ly, lw, lh);
                let eff_style = style_preview
                    .filter(|(ids, _)| ids.contains(&layer.id))
                    .map_or(layer.style, |(_, st)| st);

                // Efek bawah kotak (Drop Shadow & Outer Glow persegi) hanya untuk Foto/Placeholder;
                // untuk Layer Teks, seluruh efek Blending Options digambar mengikuti bentuk huruf!
                if !layer.is_text() {
                    draw_layer_style_underlay(
                        &paper_painter,
                        layer_screen,
                        &eff_style,
                        pt_per_mm,
                        lw,
                        lh,
                    );
                }

                // Jika layer memiliki bingkai Polaroid: gambar kertas Polaroid terlebih dahulu,
                // lalu arahkan foto / Placeholder ke jendela foto bagian dalam!
                let (content_screen, content_w_mm, content_h_mm) =
                    if let Some(frame) = &layer.polaroid {
                        draw_polaroid_card_chrome(&paper_painter, layer_screen, frame, pt_per_mm);
                        let (wx, wy, ww, wh) =
                            frame.photo_window_mm(lx, ly, lw, lh, layer.rotation_quarter);
                        (
                            Self::mm_rect_to_screen(paper_rect, pt_per_mm, wx, wy, ww, wh),
                            ww,
                            wh,
                        )
                    } else {
                        (layer_screen, lw, lh)
                    };

                let img_corner_px = if layer.polaroid.is_some() {
                    0.0
                } else {
                    (eff_style.clamped_corner_radius_mm(lw, lh) as f32 * pt_per_mm).max(0.0)
                };

                match &layer.kind {
                    LayerKind::Image { asset_id } => {
                        let eff_color = effective_layer_color(layer, color_session);
                        if let Some(tex) = lookup_layer_texture(textures, *asset_id, eff_color) {
                            draw_transformed_image_styled(
                                &paper_painter,
                                tex.id(),
                                content_screen,
                                layer.crop,
                                layer.rotation_quarter,
                                layer.flip_h,
                                layer.flip_v,
                                eff_style.opacity,
                                img_corner_px,
                            );
                        } else {
                            paper_painter.rect_filled(
                                content_screen,
                                img_corner_px,
                                Color32::from_rgb(225, 228, 235),
                            );
                            paper_painter.text(
                                content_screen.center(),
                                Align2::CENTER_CENTER,
                                "...",
                                FontId::proportional(11.0),
                                Color32::from_rgb(100, 105, 115),
                            );
                        }
                        if layer.polaroid.is_some() {
                            paper_painter.rect_stroke(
                                content_screen,
                                0.0,
                                Stroke::new(0.75, Color32::from_black_alpha(36)),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if hovered_replace_image_id == Some(layer.id) {
                            paper_painter.rect_filled(
                                layer_screen,
                                0.0,
                                Color32::from_rgba_unmultiplied(74, 158, 255, 48),
                            );
                            paper_painter.rect_stroke(
                                layer_screen,
                                0.0,
                                Stroke::new(2.2, theme::icon_sky()),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                    LayerKind::Text(text_data) => {
                        draw_text_layer_styled(
                            ui.ctx(),
                            &paper_painter,
                            layer_screen,
                            text_data,
                            pt_per_mm,
                            &eff_style,
                        );
                    }
                    LayerKind::Placeholder { preset_label } => {
                        let is_drop_target = hovered_placeholder_id == Some(layer.id);
                        draw_placeholder_slot(
                            &paper_painter,
                            content_screen,
                            preset_label,
                            content_w_mm,
                            content_h_mm,
                            layer.rotation_quarter,
                            is_drop_target,
                        );
                    }
                }

                // Gambar caption di dagu bawah Polaroid jika diisi
                if let Some(frame) = &layer.polaroid
                    && !frame.caption.trim().is_empty()
                {
                    let (cx, cy, cw, ch) =
                        frame.caption_rect_mm(lx, ly, lw, lh, layer.rotation_quarter);
                    let cap_screen = Self::mm_rect_to_screen(paper_rect, pt_per_mm, cx, cy, cw, ch);
                    draw_polaroid_caption(ui.ctx(), &paper_painter, cap_screen, frame, pt_per_mm);
                }

                // Efek atas kotak (Color Overlay & Stroke persegi) hanya untuk Foto/Placeholder;
                // untuk Layer Teks, Stroke & Color Overlay sudah digambar langsung pada kontur huruf!
                if !layer.is_text() {
                    draw_layer_style_overlay(
                        &paper_painter,
                        layer_screen,
                        &eff_style,
                        pt_per_mm,
                        lw,
                        lh,
                        false,
                    );
                }
            }

            // Teks baru yang sedang diketik dirender langsung lewat inline TextEdit di atas kertas.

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

        // --- 7b) Garis Bantu (*Guidelines* ala Photoshop / CorelDRAW: Biru putus-putus, Merah saat dipilih/aktif) ---
        if self.show_guides {
            let moving_guide_id = match self.active_drag {
                Some(ActiveCanvasDrag::MoveGuide { guide_id, .. }) => Some(guide_id),
                _ => None,
            };
            let guide_blue = Color32::from_rgb(38, 115, 255);
            let guide_red = Color32::from_rgb(245, 56, 56);

            for guide in &document.guides {
                if moving_guide_id == Some(guide.id) {
                    continue;
                }
                let is_active = self.selected_guide == Some(guide.id)
                    || snapped_v_guide == Some(guide.id)
                    || snapped_h_guide == Some(guide.id);
                let col = if is_active { guide_red } else { guide_blue };
                draw_guide_line_on_canvas(
                    &canvas_painter,
                    canvas_rect,
                    paper_rect,
                    pt_per_mm,
                    guide.orientation,
                    guide.position_mm,
                    col,
                    if is_active { 1.4 } else { 1.1 },
                );
            }

            // Pratinjau live saat sedang menarik Guideline baru atau menggeser Guideline lama
            let live_drag_guide = match self.active_drag {
                Some(ActiveCanvasDrag::CreateGuide {
                    orientation,
                    position_mm,
                    ..
                }) => Some((orientation, position_mm)),
                Some(ActiveCanvasDrag::MoveGuide {
                    orientation,
                    position_mm,
                    ..
                }) => Some((orientation, position_mm)),
                _ => None,
            };
            if let Some((orientation, pos_mm)) = live_drag_guide {
                let over_ruler = self.show_rulers
                    && pointer_latest.is_some_and(|p| {
                        top_ruler_bar.contains(p)
                            || left_ruler_bar.contains(p)
                            || corner_box.contains(p)
                    });
                if !over_ruler {
                    let is_center_snap = guide_drag_snap_target == GuideSnapTarget::PaperCenter;
                    draw_guide_line_on_canvas(
                        &canvas_painter,
                        canvas_rect,
                        paper_rect,
                        pt_per_mm,
                        orientation,
                        pos_mm,
                        if is_center_snap {
                            Color32::from_rgb(255, 48, 128)
                        } else {
                            guide_red
                        },
                        if is_center_snap { 1.7 } else { 1.4 },
                    );
                    // Penanda titik pusat kertas (diamond) saat guideline menempel tepat di tengah 50%
                    if is_center_snap {
                        let c = paper_rect.center();
                        let d = 5.0_f32;
                        canvas_painter.add(egui::Shape::convex_polygon(
                            vec![
                                Pos2::new(c.x, c.y - d),
                                Pos2::new(c.x + d, c.y),
                                Pos2::new(c.x, c.y + d),
                                Pos2::new(c.x - d, c.y),
                            ],
                            Color32::from_rgb(255, 48, 128),
                            Stroke::new(1.0, Color32::WHITE),
                        ));
                    }
                }
                if let Some(ptr) = pointer_latest {
                    let active_unit = current_display_unit();
                    let (pill_text, pill_w, pill_border) = if over_ruler {
                        ("× Lepas untuk hapus".to_owned(), 124.0_f32, guide_red)
                    } else {
                        let axis = match orientation {
                            GuideOrientation::Horizontal => "Y",
                            GuideOrientation::Vertical => "X",
                        };
                        let val_str = active_unit.format_value(pos_mm);
                        match guide_drag_snap_target {
                            GuideSnapTarget::PaperCenter => (
                                format!("{axis}: {val_str} • Center"),
                                154.0,
                                Color32::from_rgb(255, 48, 128),
                            ),
                            GuideSnapTarget::MarginEdge => (
                                format!("{axis}: {val_str} • Margin"),
                                154.0,
                                theme::accent_amber(),
                            ),
                            GuideSnapTarget::PaperEdge => (
                                format!("{axis}: {val_str} • Edge"),
                                144.0,
                                theme::accent_amber(),
                            ),
                            GuideSnapTarget::None => {
                                (format!("{axis}: {val_str}"), 114.0, theme::accent_amber())
                            }
                        }
                    };
                    let badge_pos = Pos2::new(
                        (ptr.x + 14.0)
                            .clamp(canvas_rect.min.x + 6.0, canvas_rect.max.x - pill_w - 8.0),
                        (ptr.y - 26.0).clamp(canvas_rect.min.y + 6.0, canvas_rect.max.y - 24.0),
                    );
                    let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(pill_w, 20.0));
                    canvas_painter.rect_filled(
                        badge_rect,
                        4.0,
                        Color32::from_rgba_unmultiplied(24, 24, 24, 235),
                    );
                    canvas_painter.rect_stroke(
                        badge_rect,
                        4.0,
                        Stroke::new(1.1, pill_border),
                        egui::StrokeKind::Inside,
                    );
                    canvas_painter.text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        pill_text,
                        FontId::monospace(10.5),
                        Color32::WHITE,
                    );
                }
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

            // Gambar foto penuh asli (dengan warna layer & bingkai Polaroid bila ada)
            if let Some(layer) = document.layer_by_id(cs.layer_id) {
                if let Some(frame) = &layer.polaroid
                    && let Some((cx, cy, cw, ch)) = cs.polaroid_card_rect_mm
                {
                    let card_screen =
                        Self::mm_rect_to_screen(paper_rect, pt_per_mm, cx, cy, cw, ch);
                    draw_polaroid_card_chrome(&canvas_painter, card_screen, frame, pt_per_mm);
                }
                if let Some(asset_id) = layer.image_asset_id()
                    && let Some(tex) = lookup_layer_texture(textures, asset_id, layer.color)
                {
                    draw_transformed_image(
                        &canvas_painter,
                        tex.id(),
                        full_img_screen,
                        CropRect::full(),
                        layer.rotation_quarter,
                        layer.flip_h,
                        layer.flip_v,
                    );
                }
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

            // Context Bar Crop melayang (opsional via menu Tampilan -> Bar Konteks Melayang)
            if self.show_floating_context_bar {
                let bar_pos = *self.crop_bar_pos.get_or_insert_with(|| {
                    default_context_bar_pos(canvas_rect, crop_screen, 450.0)
                });
                let mut next_bar_pos = clamp_bar_pos(bar_pos, canvas_rect, 450.0, 40.0);

                let (_, _, out_w, out_h) = cs.computed_result_rect_mm();
                let unit = current_display_unit();
                let mut input_w = unit.from_mm(out_w);
                let mut input_h = unit.from_mm(out_h);
                let current_ratio = if out_h > 1e-6 { out_w / out_h } else { 1.0 };

                egui::Area::new(egui::Id::unique("crop_floating_bar"))
                    .fixed_pos(next_bar_pos)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme::bg_card())
                            .stroke(Stroke::new(1.0, theme::border_strong()))
                            .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;

                                    // Grip titik-titik vektor presisi di sisi kiri
                                    let grip_resp = theme::draw_grip_dots(
                                        ui,
                                        false,
                                        &tr("text.float.drag_tip"),
                                    );
                                    if grip_resp.dragged() {
                                        next_bar_pos += grip_resp.drag_delta();
                                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                    }

                                    ui.label(
                                        egui::RichText::new(cs.active_label())
                                            .small()
                                            .strong()
                                            .color(theme::text_primary()),
                                    );

                                    // Input Lebar (satuan global)
                                    ui.label(egui::RichText::new(tr("opt.w_short")).small().weak());
                                    let w_resp = ui.add(
                                        egui::DragValue::new(&mut input_w)
                                            .speed(unit.drag_speed())
                                            .range(
                                                unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0),
                                            )
                                            .fixed_decimals(unit.decimals())
                                            .suffix(unit.suffix()),
                                    );

                                    // Tombol Link / Unlink rasio L & T
                                    let link_icon = if cs.link_size_ratio {
                                        icons::LINK_SIMPLE
                                    } else {
                                        icons::LINK_BREAK
                                    };
                                    let link_tip = if cs.link_size_ratio {
                                        tr("crop.link_on")
                                    } else {
                                        tr("crop.link_off")
                                    };
                                    if ui
                                        .selectable_label(cs.link_size_ratio, link_icon)
                                        .on_hover_text(link_tip)
                                        .clicked()
                                    {
                                        cs.link_size_ratio = !cs.link_size_ratio;
                                    }

                                    // Input Tinggi (satuan global)
                                    ui.label(egui::RichText::new(tr("opt.h_short")).small().weak());
                                    let h_resp = ui.add(
                                        egui::DragValue::new(&mut input_h)
                                            .speed(unit.drag_speed())
                                            .range(
                                                unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0),
                                            )
                                            .fixed_decimals(unit.decimals())
                                            .suffix(unit.suffix()),
                                    );

                                    if w_resp.changed() {
                                        let w_mm = unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0);
                                        let final_h = if cs.link_size_ratio {
                                            (w_mm / current_ratio).clamp(MIN_LAYER_MM, 2000.0)
                                        } else {
                                            unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0)
                                        };
                                        cs.set_custom_size_mm(w_mm, final_h);
                                    } else if h_resp.changed() {
                                        let h_mm = unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0);
                                        let final_w = if cs.link_size_ratio {
                                            (h_mm * current_ratio).clamp(MIN_LAYER_MM, 2000.0)
                                        } else {
                                            unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0)
                                        };
                                        cs.set_custom_size_mm(final_w, h_mm);
                                    }

                                    ui.separator();
                                    if ui
                                        .add(theme::confirm_bar_button(format!(
                                            "{} {}",
                                            icons::CHECK,
                                            tr("common.apply")
                                        )))
                                        .on_hover_text(format!("{} (Enter)", tr("common.apply")))
                                        .clicked()
                                    {
                                        event = CanvasEvent::ConfirmCrop;
                                    }
                                    if ui
                                        .add(theme::cancel_bar_button(tr("common.cancel")))
                                        .on_hover_text(format!("{} (Esc)", tr("common.cancel")))
                                        .clicked()
                                    {
                                        event = CanvasEvent::CancelCrop;
                                    }
                                });
                            });
                    });

                self.crop_bar_pos = Some(clamp_bar_pos(next_bar_pos, canvas_rect, 450.0, 40.0));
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

            // Context Bar Ubah Ukuran Bebas (opsional via menu Tampilan -> Bar Konteks Melayang)
            if self.show_floating_context_bar {
                let bar_pos = *self
                    .transform_bar_pos
                    .get_or_insert_with(|| default_context_bar_pos(canvas_rect, ft_rect, 410.0));
                let mut next_bar_pos = clamp_bar_pos(bar_pos, canvas_rect, 410.0, 40.0);

                let current_ratio = if ft.height_mm > 1e-6 {
                    ft.width_mm / ft.height_mm
                } else {
                    1.0
                };
                let unit = current_display_unit();
                let mut input_w = unit.from_mm(ft.width_mm);
                let mut input_h = unit.from_mm(ft.height_mm);

                egui::Area::new(egui::Id::unique("free_transform_floating_bar"))
                    .fixed_pos(next_bar_pos)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme::bg_card())
                            .stroke(Stroke::new(1.0, theme::border_strong()))
                            .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;

                                    let grip_resp = theme::draw_grip_dots(
                                        ui,
                                        false,
                                        &tr("text.float.drag_tip"),
                                    );
                                    if grip_resp.dragged() {
                                        next_bar_pos += grip_resp.drag_delta();
                                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                    }

                                    ui.label(egui::RichText::new(tr("opt.w_short")).small().weak());
                                    let w_resp = ui.add(
                                        egui::DragValue::new(&mut input_w)
                                            .speed(unit.drag_speed())
                                            .range(
                                                unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0),
                                            )
                                            .fixed_decimals(unit.decimals())
                                            .suffix(unit.suffix()),
                                    );

                                    let link_icon = if ft.link_aspect {
                                        icons::LINK_SIMPLE
                                    } else {
                                        icons::LINK_BREAK
                                    };
                                    let link_tip = if ft.link_aspect {
                                        tr("crop.link_on")
                                    } else {
                                        tr("crop.link_off")
                                    };
                                    if ui
                                        .selectable_label(ft.link_aspect, link_icon)
                                        .on_hover_text(link_tip)
                                        .clicked()
                                    {
                                        ft.link_aspect = !ft.link_aspect;
                                    }

                                    ui.label(egui::RichText::new(tr("opt.h_short")).small().weak());
                                    let h_resp = ui.add(
                                        egui::DragValue::new(&mut input_h)
                                            .speed(unit.drag_speed())
                                            .range(
                                                unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0),
                                            )
                                            .fixed_decimals(unit.decimals())
                                            .suffix(unit.suffix()),
                                    );

                                    if w_resp.changed() {
                                        ft.width_mm =
                                            unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0);
                                        if ft.link_aspect {
                                            ft.height_mm = (ft.width_mm / current_ratio)
                                                .clamp(MIN_LAYER_MM, 2000.0);
                                        }
                                    } else if h_resp.changed() {
                                        ft.height_mm =
                                            unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0);
                                        if ft.link_aspect {
                                            ft.width_mm = (ft.height_mm * current_ratio)
                                                .clamp(MIN_LAYER_MM, 2000.0);
                                        }
                                    }

                                    ui.separator();
                                    if ui
                                        .add(theme::confirm_bar_button(format!(
                                            "{} {}",
                                            icons::CHECK,
                                            tr("common.apply")
                                        )))
                                        .on_hover_text(format!("{} (Enter)", tr("common.apply")))
                                        .clicked()
                                    {
                                        event = CanvasEvent::ConfirmFreeTransform;
                                    }
                                    if ui
                                        .add(theme::cancel_bar_button(tr("common.cancel")))
                                        .on_hover_text(format!("{} (Esc)", tr("common.cancel")))
                                        .clicked()
                                    {
                                        event = CanvasEvent::CancelFreeTransform;
                                    }
                                });
                            });
                    });

                self.transform_bar_pos =
                    Some(clamp_bar_pos(next_bar_pos, canvas_rect, 410.0, 40.0));
            }
        } else if let Some(ts) = text_session.as_mut() {
            // --- KETIK TEKS LANGSUNG DI ATAS KANVAS (INLINE, ALA PHOTOSHOP / CORELDRAW) ---
            let font_mm = pt_to_mm(f64::from(ts.data.font_size_pt));
            let font_px = (font_mm as f32 * pt_per_mm).max(8.0);
            let live_font =
                text_font_id(ui.ctx(), &ts.data.font_family, &ts.data.font_style, font_px);
            let text_col = Color32::from_rgba_unmultiplied(
                ts.data.color[0],
                ts.data.color[1],
                ts.data.color[2],
                ts.data.color[3],
            );
            let text_align2 = match ts.data.alignment {
                TextAlign::Left => Align2::LEFT_TOP,
                TextAlign::Center => Align2::CENTER_TOP,
                TextAlign::Right => Align2::RIGHT_TOP,
            };

            // Ukur lebar piksel NYATA dari baris terpanjang memakai font asli.
            let max_line_px: f32 = ui.fonts_mut(|fonts| {
                ts.data
                    .content
                    .split('\n')
                    .map(|line| {
                        let sample = if line.is_empty() { "M" } else { line };
                        fonts
                            .layout_no_wrap(sample.to_owned(), live_font.clone(), text_col)
                            .size()
                            .x
                    })
                    .fold(0.0_f32, f32::max)
            });
            let line_count = ts.data.content.split('\n').count().max(1);
            let row_h_px = ui
                .fonts_mut(|f| f.row_height(&live_font))
                .max(font_px * 1.15);
            let box_w_px = (max_line_px + 12.0).max(font_px * 1.5).max(32.0);
            let box_h_px = (line_count as f32 * row_h_px).max(row_h_px);

            // Jaga titik jangkar visual tetap diam saat mengetik (ala Photoshop Point Text):
            // Center tetap melebar simetris dari tengah, Right tetap rata kanan, Left tetap rata kiri!
            if pt_per_mm > 0.01 {
                let new_w_mm = f64::from(box_w_px / pt_per_mm).max(MIN_LAYER_MM);
                if let Some(prev_w_mm) = ts.measured_width_mm {
                    let dw = new_w_mm - prev_w_mm;
                    if dw.abs() > 1e-4 {
                        match ts.data.alignment {
                            TextAlign::Left => {}
                            TextAlign::Center => ts.x_mm -= dw * 0.5,
                            TextAlign::Right => ts.x_mm -= dw,
                        }
                    }
                }
                ts.measured_width_mm = Some(new_w_mm);
                ts.measured_height_mm = Some(f64::from(box_h_px / pt_per_mm).max(MIN_LAYER_MM));
            }

            let anchor_pos = Pos2::new(
                paper_rect.min.x + ts.x_mm as f32 * pt_per_mm,
                paper_rect.min.y + ts.y_mm as f32 * pt_per_mm,
            );
            let mut actual_edit_rect =
                Rect::from_min_size(anchor_pos, Vec2::new(box_w_px, box_h_px));

            // Layouter tanpa auto-wrap agar TextEdit TIDAK pernah melipat 1 frame (penyebab ghost/loncat!)
            let layouter_font = live_font.clone();
            let layouter_col = text_col;
            let layouter_align = match ts.data.alignment {
                TextAlign::Left => egui::Align::LEFT,
                TextAlign::Center => egui::Align::Center,
                TextAlign::Right => egui::Align::RIGHT,
            };
            let mut no_wrap_layouter =
                move |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap_width: f32| {
                    let mut job = egui::text::LayoutJob::simple(
                        buf.as_str().to_owned(),
                        layouter_font.clone(),
                        layouter_col,
                        f32::INFINITY,
                    );
                    job.halign = layouter_align;
                    ui.fonts_mut(|f| f.layout_job(job))
                };

            // Kotak ketik transparan tepat di atas kertas memakai font, ukuran, warna, & perataan asli!
            egui::Area::new(egui::Id::unique("canvas_inline_text_editor"))
                .fixed_pos(anchor_pos)
                .constrain(false)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    ui.set_min_size(Vec2::new(box_w_px, box_h_px));
                    ui.set_width(box_w_px);
                    ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                    ui.visuals_mut().selection.bg_fill =
                        Color32::from_rgba_unmultiplied(56, 148, 255, 95);
                    ui.visuals_mut().selection.stroke =
                        Stroke::new(1.0, Color32::from_rgb(38, 115, 255));

                    let output = egui::TextEdit::multiline(&mut ts.data.content)
                        .id(egui::Id::unique("canvas_inline_text_edit_widget"))
                        .frame(egui::Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .font(live_font)
                        .text_color(text_col)
                        .align(text_align2)
                        .margin(egui::Margin::ZERO)
                        .desired_width(box_w_px)
                        .desired_rows(line_count)
                        .layouter(&mut no_wrap_layouter)
                        .show(ui);

                    actual_edit_rect = output.response.rect;
                    if pt_per_mm > 0.01 {
                        ts.measured_height_mm = Some(
                            f64::from(actual_edit_rect.height().max(box_h_px) / pt_per_mm)
                                .max(MIN_LAYER_MM),
                        );
                    }

                    if ts.focus_requested {
                        output.response.request_focus();
                        // Jika masih teks bawaan "Lorem ipsum", blok seluruh teks agar langsung terganti saat mengetik
                        if ts.data.content == DEFAULT_SAMPLE_TEXT {
                            let mut state = output.state;
                            let char_len = ts.data.content.chars().count();
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(char_len),
                                )));
                            state.store(ui.ctx(), output.response.id);
                        }
                        ts.focus_requested = false;
                    }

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
                });

            // Bingkai putus-putus mengikuti ukuran nyata kotak ketik di atas kertas
            let frame_rect = actual_edit_rect.expand(3.0);
            draw_dashed_rect(
                &canvas_painter,
                frame_rect,
                Stroke::new(1.2, Color32::from_rgb(56, 148, 255)),
                5.0,
                3.0,
            );

            // Pegangan geser mungil di tepi atas kotak ketik agar teks bisa dipindah sembari mengetik
            let move_tab_rect = Rect::from_min_size(
                Pos2::new(
                    frame_rect.min.x,
                    (frame_rect.min.y - 14.0).max(canvas_rect.min.y),
                ),
                Vec2::new(22.0, 13.0),
            );
            egui::Area::new(egui::Id::unique("canvas_inline_text_move_tab"))
                .fixed_pos(move_tab_rect.min)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    let (r, drag_resp) =
                        ui.allocate_exact_size(move_tab_rect.size(), Sense::drag());
                    let p = theme::palette();
                    ui.painter().rect_filled(
                        r,
                        egui::CornerRadius::same(2),
                        if drag_resp.hovered() || drag_resp.dragged() {
                            p.accent_amber_fill
                        } else {
                            p.bg_card
                        },
                    );
                    ui.painter().rect_stroke(
                        r,
                        egui::CornerRadius::same(2),
                        Stroke::new(1.0, Color32::from_rgb(56, 148, 255)),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        icons::DOTS_SIX,
                        FontId::proportional(9.5),
                        p.text_primary,
                    );
                    if drag_resp.hovered() || drag_resp.dragged() {
                        ui.ctx().set_cursor_icon(if drag_resp.dragged() {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        });
                    }
                    if drag_resp.dragged() {
                        let d = drag_resp.drag_delta();
                        ts.x_mm += f64::from(d.x / pt_per_mm.max(0.01));
                        ts.y_mm += f64::from(d.y / pt_per_mm.max(0.01));
                    }
                });

            // --- BAR KONTEKS MELAYANG TEKS (OPSIONAL: hanya Font, Ukuran, Perataan, Apply/Cancel) ---
            // Mengikuti centang `Tampilan > Bar Konteks Melayang` (default MATI, sama seperti Crop/Warna/Transform).
            if self.show_floating_context_bar {
                let bar_w = 435.0_f32;
                let bar_h = 38.0_f32;
                let init_pos = *self.text_editor_pos.get_or_insert_with(|| {
                    let x = frame_rect.center().x - bar_w * 0.5;
                    let y = if canvas_rect.max.y - frame_rect.max.y >= bar_h + 14.0 {
                        frame_rect.max.y + 10.0
                    } else {
                        frame_rect.min.y - bar_h - 14.0
                    };
                    clamp_bar_pos(Pos2::new(x, y), canvas_rect, bar_w, bar_h)
                });
                let mut next_pos = clamp_bar_pos(init_pos, canvas_rect, bar_w, bar_h);

                egui::Area::new(egui::Id::unique("text_floating_format_bar"))
                    .fixed_pos(next_pos)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme::bg_card())
                            .stroke(Stroke::new(1.0, theme::border_strong()))
                            .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let grip = theme::draw_grip_dots(
                                        ui,
                                        false,
                                        &tr("text.float.drag_tip"),
                                    );
                                    if grip.dragged() {
                                        next_pos += grip.drag_delta();
                                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                                    }

                                    // Pemilih Font dengan sampel huruf nyata
                                    let catalog = system_font_catalog();
                                    let sample_txt = ts.data.content.clone();
                                    let cur_style = ts.data.font_style.clone();
                                    let mut picked: Option<(String, String, u16, bool)> = None;
                                    show_font_family_picker(
                                        ui,
                                        "float_text_font_combo",
                                        &mut ts.data.font_family,
                                        |face| {
                                            let target = catalog
                                                .find_family(&face.family)
                                                .and_then(|fam| {
                                                    fam.faces.iter().find(|f| {
                                                        f.style.eq_ignore_ascii_case(&cur_style)
                                                    })
                                                })
                                                .unwrap_or(face);
                                            picked = Some((
                                                target.family.clone(),
                                                target.style.clone(),
                                                target.weight,
                                                target.is_italic,
                                            ));
                                        },
                                        Some(sample_txt.as_str()),
                                        135.0,
                                    );
                                    if let Some((fam, st, w, it)) = picked {
                                        ts.data.apply_font_face(fam, st, w, it);
                                    }

                                    // Ukuran pt
                                    ui.add_sized(
                                        Vec2::new(52.0, 22.0),
                                        egui::DragValue::new(&mut ts.data.font_size_pt)
                                            .speed(0.5)
                                            .range(MIN_FONT_SIZE_PT..=MAX_FONT_SIZE_PT)
                                            .fixed_decimals(0)
                                            .suffix(" pt"),
                                    );

                                    // Perataan Kiri / Tengah / Kanan
                                    for (align, icon) in [
                                        (TextAlign::Left, icons::TEXT_ALIGN_LEFT),
                                        (TextAlign::Center, icons::TEXT_ALIGN_CENTER),
                                        (TextAlign::Right, icons::TEXT_ALIGN_RIGHT),
                                    ] {
                                        if ui
                                            .selectable_label(ts.data.alignment == align, icon)
                                            .on_hover_text(align.label())
                                            .clicked()
                                        {
                                            ts.data.alignment = align;
                                        }
                                    }

                                    ui.separator();

                                    if ui
                                        .add(theme::confirm_bar_button(format!(
                                            "{} {}",
                                            icons::CHECK,
                                            tr("common.apply")
                                        )))
                                        .on_hover_text(format!(
                                            "{} (Ctrl+Enter)",
                                            tr("common.apply")
                                        ))
                                        .clicked()
                                    {
                                        event = CanvasEvent::ConfirmTextEdit;
                                    }
                                    if ui
                                        .add(theme::cancel_bar_button(tr("common.cancel")))
                                        .on_hover_text(format!("{} (Esc)", tr("common.cancel")))
                                        .clicked()
                                    {
                                        event = CanvasEvent::CancelTextEdit;
                                    }
                                });
                            });
                    });

                self.text_editor_pos = Some(clamp_bar_pos(next_pos, canvas_rect, bar_w, bar_h));
            }
        } else if !selected_layers.is_empty() || instant_selected_override.is_some() {
            let instant_slice = instant_selected_override.map(|id| [id]);
            let draw_selected: &[LayerId] = match instant_slice.as_ref() {
                Some(arr) => arr.as_slice(),
                None => selected_layers,
            };
            let mut group_bounds: Option<Rect> = None;
            let mut visible_selected_count = 0_usize;

            for &sel_id in draw_selected {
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

                    if draw_selected.len() == 1 {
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
        if !clear_drag_after_draw
            && let Some(ActiveCanvasDrag::MarqueeSelect {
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
                    f32::from(theme::CARD_RADIUS),
                    Color32::from_rgba_unmultiplied(28, 28, 28, 240),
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
                    f32::from(theme::CARD_RADIUS),
                    Color32::from_rgba_unmultiplied(28, 28, 28, 240),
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

        // --- 10) Gambar penggaris (atas & kiri) + tombol sudut satuan global mm / cm / m ---
        if self.show_rulers {
            let active_unit = current_display_unit();
            let corner_hovered = corner_resp.as_ref().is_some_and(egui::Response::hovered);
            if corner_resp
                .as_ref()
                .is_some_and(|r| r.clicked() || r.secondary_clicked())
                || top_ruler_resp
                    .as_ref()
                    .is_some_and(egui::Response::secondary_clicked)
                || left_ruler_resp
                    .as_ref()
                    .is_some_and(egui::Response::secondary_clicked)
            {
                self.ruler_unit_menu_open = !self.ruler_unit_menu_open;
                self.context_menu = None;
            }

            let ruler_cursor_pos = effective_pointer_pos.or(pointer_latest);
            draw_rulers(
                &painter,
                full_rect,
                canvas_rect,
                paper_rect,
                pt_per_mm,
                active_unit,
                corner_hovered,
                self.ruler_unit_menu_open,
                ruler_cursor_pos,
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
                                ui.set_min_width(148.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for unit in DisplayUnit::ALL {
                                    let selected = active_unit == unit;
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
                                            "{prefix}  {} ({})",
                                            tr(unit.i18n_key()),
                                            unit.short_label()
                                        ))
                                        .size(11.5)
                                        .color(label_color),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(egui::CornerRadius::same(5))
                                    .min_size(Vec2::new(140.0, 24.0));
                                    if ui.add(btn).clicked() {
                                        set_display_unit(unit);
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

        if clear_drag_after_draw {
            self.active_drag = None;
        }
        if !matches!(event, CanvasEvent::None) {
            ui.ctx().request_repaint();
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

/// Menentukan posisi awal context bar: secara bawaan selalu berada tepat di bawah foto/objek
/// yang dipilih (pengguna tetap bebas menggesernya lewat grip titik-titik).
fn default_context_bar_pos(canvas_rect: Rect, target_rect: Rect, est_bar_w: f32) -> Pos2 {
    let x = target_rect.center().x - est_bar_w * 0.5;
    let y = target_rect.max.y + 12.0;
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

/// Menggambar badan kertas & garis tepi halus bingkai Polaroid di kanvas / pratinjau.
pub fn draw_polaroid_card_chrome(
    painter: &egui::Painter,
    card_rect: Rect,
    frame: &PolaroidFrame,
    pt_per_mm: f32,
) {
    let fill = Color32::from_rgba_unmultiplied(
        frame.frame_color[0],
        frame.frame_color[1],
        frame.frame_color[2],
        frame.frame_color[3],
    );
    painter.rect_filled(card_rect, 0.0, fill);
    if frame.outer_border {
        let col = Color32::from_rgba_unmultiplied(
            POLAROID_OUTER_BORDER_RGBA[0],
            POLAROID_OUTER_BORDER_RGBA[1],
            POLAROID_OUTER_BORDER_RGBA[2],
            POLAROID_OUTER_BORDER_RGBA[3],
        );
        let sw = (POLAROID_OUTER_BORDER_MM as f32 * pt_per_mm).clamp(0.75, 2.0);
        painter.rect_stroke(
            card_rect,
            0.0,
            Stroke::new(sw, col),
            egui::StrokeKind::Inside,
        );
    }
}

/// Menggambar teks caption di area dagu bawah Polaroid secara rapi & terpusat vertikal.
pub fn draw_polaroid_caption(
    ctx: &egui::Context,
    painter: &egui::Painter,
    cap_rect: Rect,
    frame: &PolaroidFrame,
    pt_per_mm: f32,
) {
    let text = frame.caption.trim();
    if text.is_empty() || cap_rect.width() < 8.0 || cap_rect.height() < 6.0 {
        return;
    }
    let font_px = (pt_to_mm(f64::from(frame.caption_font_size_pt)) as f32 * pt_per_mm)
        .clamp(4.0, (cap_rect.height() * 0.65).max(4.0));
    let font_id = text_font_id(ctx, &frame.caption_font_family, "Regular", font_px);
    let col = Color32::from_rgba_unmultiplied(
        frame.caption_color[0],
        frame.caption_color[1],
        frame.caption_color[2],
        frame.caption_color[3],
    );
    let pad_x = (cap_rect.width() * 0.06).max(2.0);
    let (align, anchor_x) = match frame.caption_align {
        TextAlign::Left => (Align2::LEFT_CENTER, cap_rect.min.x + pad_x),
        TextAlign::Center => (Align2::CENTER_CENTER, cap_rect.center().x),
        TextAlign::Right => (Align2::RIGHT_CENTER, cap_rect.max.x - pad_x),
    };
    let clipped = painter.with_clip_rect(cap_rect);
    clipped.text(
        Pos2::new(anchor_x, cap_rect.center().y),
        align,
        text,
        font_id,
        col,
    );
}

/// Menggambar satu Layer Teks ke kanvas sesuai ukuran tipografi (pt -> mm -> layar),
/// keluarga font, gaya tebal/miring, warna, perataan, serta seluruh efek **Blending Options**
/// yang mengikuti **bentuk kontur huruf** ala Photoshop (Drop Shadow, Outer Glow, Stroke, Color Overlay, Opacity).
pub fn draw_text_layer_styled(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    text: &TextLayerData,
    pt_per_mm: f32,
    style: &LayerStyle,
) {
    let font_size_mm = pt_to_mm(f64::from(text.font_size_pt)) as f32;
    let font_size_screen = (font_size_mm * pt_per_mm).max(4.0);
    let font_id = text_font_id(ctx, &text.font_family, &text.font_style, font_size_screen);

    let eff_rgba = style.effective_text_rgba(text.color);
    let fill_color =
        Color32::from_rgba_unmultiplied(eff_rgba[0], eff_rgba[1], eff_rgba[2], eff_rgba[3]);

    // Samakan persis dengan metrik `TextEdit` inline agar posisi teks tidak pernah melompat saat konfirmasi!
    let line_height = ctx
        .fonts_mut(|f| f.row_height(&font_id))
        .max(font_size_screen * 1.15);
    let (anchor_x, align2) = match text.alignment {
        TextAlign::Left => (rect.min.x, Align2::LEFT_TOP),
        TextAlign::Center => (rect.center().x, Align2::CENTER_TOP),
        TextAlign::Right => (rect.max.x, Align2::RIGHT_TOP),
    };

    let lines: Vec<(usize, &str)> = text
        .content
        .split('\n')
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return;
    }

    let draw_lines_at = |offset: Vec2, color: Color32| {
        if color.a() == 0 {
            return;
        }
        for &(idx, line) in &lines {
            let y = rect.min.y + idx as f32 * line_height;
            painter.text(
                Pos2::new(anchor_x + offset.x, y + offset.y),
                align2,
                line,
                font_id.clone(),
                color,
            );
        }
    };

    let layer_op = style.opacity.clamp(0.0, 1.0);

    // 1. Drop Shadow mengikuti bentuk huruf (kurva Gaussian kumulatif halus tanpa garis patah!)
    if style.drop_shadow.is_visible() {
        let (dx_mm, dy_mm) = style.drop_shadow.offset_mm();
        let base_off = Vec2::new(dx_mm as f32 * pt_per_mm, dy_mm as f32 * pt_per_mm);
        let blur_px = (style.drop_shadow.blur_mm as f32 * pt_per_mm).max(0.0);
        let target_a = (style.drop_shadow.opacity
            * layer_op
            * (f32::from(style.drop_shadow.color[3]) / 255.0))
            .clamp(0.0, 0.96);

        if blur_px < 0.7 {
            let a = (target_a * 255.0).round().clamp(0.0, 255.0) as u8;
            draw_lines_at(
                base_off,
                Color32::from_rgba_unmultiplied(
                    style.drop_shadow.color[0],
                    style.drop_shadow.color[1],
                    style.drop_shadow.color[2],
                    a,
                ),
            );
        } else {
            // Distribusi spiral phyllotaxis (Golden Angle) ber-bobot Gaussian murni:
            // mencegah pola garis tangga/cincin kasar dan menjaga opasitas puncak tepat == target_a!
            let samples = ((blur_px * 3.5).ceil() as usize).clamp(28, 72);
            let mut kernel: Vec<(Vec2, f32)> = Vec::with_capacity(samples);
            let mut total_w = 0.0_f32;
            const GOLDEN_ANGLE: f32 = 2.399_963_2;
            for s in 0..samples {
                let u = (s as f32 + 0.5) / samples as f32;
                let r_norm = u.sqrt();
                let ang = s as f32 * GOLDEN_ANGLE;
                let rad = blur_px * r_norm;
                let w = (-3.2 * r_norm * r_norm).exp();
                total_w += w;
                kernel.push((Vec2::new(ang.cos() * rad, ang.sin() * rad), w));
            }
            let one_minus = (1.0 - target_a).max(0.001);
            for (off, w) in kernel {
                let pass_a = 1.0 - one_minus.powf(w / total_w.max(1e-5));
                let a = (pass_a * 255.0).round().clamp(1.0, 255.0) as u8;
                draw_lines_at(
                    base_off + off,
                    Color32::from_rgba_unmultiplied(
                        style.drop_shadow.color[0],
                        style.drop_shadow.color[1],
                        style.drop_shadow.color[2],
                        a,
                    ),
                );
            }
        }
    }

    // 2. Outer Glow mengikuti bentuk huruf (spiral Gaussian halus tanpa cincin tangga!)
    if style.outer_glow.is_visible() {
        let glow_px = (style.outer_glow.size_mm as f32 * pt_per_mm).max(0.8);
        let target_a =
            (style.outer_glow.opacity * layer_op * (f32::from(style.outer_glow.color[3]) / 255.0))
                .clamp(0.0, 0.96);
        let samples = ((glow_px * 3.5).ceil() as usize).clamp(28, 72);
        let mut kernel: Vec<(Vec2, f32)> = Vec::with_capacity(samples);
        let mut total_w = 0.0_f32;
        const GOLDEN_ANGLE: f32 = 2.399_963_2;
        for s in 0..samples {
            let u = (s as f32 + 0.5) / samples as f32;
            let r_norm = u.sqrt();
            let ang = s as f32 * GOLDEN_ANGLE;
            let rad = glow_px * r_norm;
            let w = (-2.8 * r_norm * r_norm).exp();
            total_w += w;
            kernel.push((Vec2::new(ang.cos() * rad, ang.sin() * rad), w));
        }
        let one_minus = (1.0 - target_a).max(0.001);
        for (off, w) in kernel {
            let pass_a = 1.0 - one_minus.powf(w / total_w.max(1e-5));
            let a = (pass_a * 255.0).round().clamp(1.0, 255.0) as u8;
            draw_lines_at(
                off,
                Color32::from_rgba_unmultiplied(
                    style.outer_glow.color[0],
                    style.outer_glow.color[1],
                    style.outer_glow.color[2],
                    a,
                ),
            );
        }
    }

    // 3. Stroke mengikuti kontur huruf (Outside / Center / Inside ala Photoshop!)
    if style.stroke.is_visible() {
        let raw_sw = (style.stroke.width_mm as f32 * pt_per_mm).max(0.8);
        let radius = match style.stroke.position {
            StrokePosition::Outside => raw_sw,
            StrokePosition::Center => raw_sw * 0.55,
            StrokePosition::Inside => (raw_sw * 0.35).min(font_size_screen * 0.08).max(0.6),
        };
        let stroke_a =
            (style.stroke.opacity * layer_op * (f32::from(style.stroke.color[3]) / 255.0) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
        let stroke_col = Color32::from_rgba_unmultiplied(
            style.stroke.color[0],
            style.stroke.color[1],
            style.stroke.color[2],
            stroke_a,
        );
        let dirs = ((radius * 3.5).ceil() as usize).clamp(12, 32);
        // Jika ketebalan > 2.5 px, tambahkan cincin tengah agar outline solid tanpa celah
        if radius > 2.5 {
            let mid_r = radius * 0.52;
            let mid_dirs = (dirs / 2).max(10);
            for d in 0..mid_dirs {
                let ang = std::f32::consts::TAU * (d as f32 / mid_dirs as f32);
                draw_lines_at(Vec2::new(ang.cos() * mid_r, ang.sin() * mid_r), stroke_col);
            }
        }
        for d in 0..dirs {
            let ang = std::f32::consts::TAU * (d as f32 / dirs as f32);
            draw_lines_at(
                Vec2::new(ang.cos() * radius, ang.sin() * radius),
                stroke_col,
            );
        }
    }

    // 4. Isi huruf utama di lapisan paling atas
    draw_lines_at(Vec2::ZERO, fill_color);
}

/// Menggambar efek bawah (**Drop Shadow** & **Outer Glow**) ber-kurva Gaussian mulus
/// di belakang sebuah layer foto/kartu.
pub fn draw_layer_style_underlay(
    painter: &egui::Painter,
    rect: Rect,
    style: &LayerStyle,
    pt_per_mm: f32,
    width_mm: f64,
    height_mm: f64,
) {
    let corner_r = (style.clamped_corner_radius_mm(width_mm, height_mm) as f32 * pt_per_mm)
        .clamp(0.0, rect.width().min(rect.height()) * 0.5);

    if style.drop_shadow.is_visible() {
        let (dx_mm, dy_mm) = style.drop_shadow.offset_mm();
        let off = Vec2::new(dx_mm as f32 * pt_per_mm, dy_mm as f32 * pt_per_mm);
        let blur_px = (style.drop_shadow.blur_mm as f32 * pt_per_mm).max(0.0);
        let target_a = (style.drop_shadow.opacity
            * style.opacity.clamp(0.0, 1.0)
            * (f32::from(style.drop_shadow.color[3]) / 255.0))
            .clamp(0.0, 0.96);

        if blur_px < 0.7 {
            let alpha = (target_a * 255.0).round().clamp(0.0, 255.0) as u8;
            painter.rect_filled(
                rect.translate(off),
                corner_r,
                Color32::from_rgba_unmultiplied(
                    style.drop_shadow.color[0],
                    style.drop_shadow.color[1],
                    style.drop_shadow.color[2],
                    alpha,
                ),
            );
        } else {
            let steps = ((blur_px * 0.9).ceil() as usize).clamp(12, 26);
            let mut weights = Vec::with_capacity(steps);
            let mut total_w = 0.0_f32;
            for i in 0..steps {
                let t = (i as f32 + 0.5) / steps as f32;
                let w = (-3.2 * t * t).exp();
                total_w += w;
                weights.push((t, w));
            }
            let one_minus = (1.0 - target_a).max(0.001);
            for &(t, w) in weights.iter().rev() {
                let expand = blur_px * t;
                let pass_a = 1.0 - one_minus.powf(w / total_w.max(1e-5));
                let alpha = (pass_a * 255.0).round().clamp(1.0, 255.0) as u8;
                let col = Color32::from_rgba_unmultiplied(
                    style.drop_shadow.color[0],
                    style.drop_shadow.color[1],
                    style.drop_shadow.color[2],
                    alpha,
                );
                painter.rect_filled(
                    rect.translate(off).expand(expand),
                    corner_r + expand * 0.45,
                    col,
                );
            }
        }
    }

    if style.outer_glow.is_visible() {
        let glow_px = (style.outer_glow.size_mm as f32 * pt_per_mm).max(0.5);
        let target_a = (style.outer_glow.opacity
            * style.opacity.clamp(0.0, 1.0)
            * (f32::from(style.outer_glow.color[3]) / 255.0))
            .clamp(0.0, 0.96);
        let steps = ((glow_px * 0.9).ceil() as usize).clamp(12, 26);
        let mut weights = Vec::with_capacity(steps);
        let mut total_w = 0.0_f32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let w = (-3.0 * t * t).exp();
            total_w += w;
            weights.push((t, w));
        }
        let one_minus = (1.0 - target_a).max(0.001);
        for &(t, w) in weights.iter().rev() {
            let expand = glow_px * t;
            let pass_a = 1.0 - one_minus.powf(w / total_w.max(1e-5));
            let alpha = (pass_a * 255.0).round().clamp(1.0, 255.0) as u8;
            let col = Color32::from_rgba_unmultiplied(
                style.outer_glow.color[0],
                style.outer_glow.color[1],
                style.outer_glow.color[2],
                alpha,
            );
            painter.rect_filled(rect.expand(expand), corner_r + expand * 0.45, col);
        }
    }
}

/// Menggambar efek atas (**Color Overlay** untuk foto/placeholder & **Stroke**) di atas layer.
pub fn draw_layer_style_overlay(
    painter: &egui::Painter,
    rect: Rect,
    style: &LayerStyle,
    pt_per_mm: f32,
    width_mm: f64,
    height_mm: f64,
    is_text: bool,
) {
    let corner_r = (style.clamped_corner_radius_mm(width_mm, height_mm) as f32 * pt_per_mm)
        .clamp(0.0, rect.width().min(rect.height()) * 0.5);

    if !is_text && style.color_overlay.is_visible() {
        let alpha = (style.color_overlay.opacity
            * style.opacity.clamp(0.0, 1.0)
            * (f32::from(style.color_overlay.color[3]) / 255.0)
            * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        if alpha > 0 {
            let col = Color32::from_rgba_unmultiplied(
                style.color_overlay.color[0],
                style.color_overlay.color[1],
                style.color_overlay.color[2],
                alpha,
            );
            painter.rect_filled(rect, corner_r, col);
        }
    }

    if style.stroke.is_visible() {
        let sw = (style.stroke.width_mm as f32 * pt_per_mm).max(0.75);
        let alpha = (style.stroke.opacity
            * style.opacity.clamp(0.0, 1.0)
            * (f32::from(style.stroke.color[3]) / 255.0)
            * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        if alpha > 0 {
            let col = Color32::from_rgba_unmultiplied(
                style.stroke.color[0],
                style.stroke.color[1],
                style.stroke.color[2],
                alpha,
            );
            let kind = match style.stroke.position {
                StrokePosition::Inside => egui::StrokeKind::Inside,
                StrokePosition::Center => egui::StrokeKind::Middle,
                StrokePosition::Outside => egui::StrokeKind::Outside,
            };
            painter.rect_stroke(rect, corner_r, Stroke::new(sw, col), kind);
        }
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
    draw_transformed_image_styled(
        painter,
        tex_id,
        rect,
        crop,
        rotation_quarter,
        flip_h,
        flip_v,
        1.0,
        0.0,
    );
}

/// Versi lengkap `draw_transformed_image` dengan dukungan **Opacity** dan **Corner Radius** GPU 60 FPS.
#[allow(clippy::too_many_arguments)]
pub fn draw_transformed_image_styled(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    crop: CropRect,
    rotation_quarter: u8,
    flip_h: bool,
    flip_v: bool,
    opacity: f32,
    corner_radius_px: f32,
) {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    if alpha == 0 || !rect.is_positive() {
        return;
    }
    let tint = Color32::from_white_alpha(alpha);
    let uv = crop_to_uv_rect(crop);
    let q = rotation_quarter % 4;
    let max_r = (rect.width().min(rect.height()) * 0.5).max(0.0);
    let cr = corner_radius_px.clamp(0.0, max_r);

    if q == 0 && !flip_h && !flip_v && cr < 0.5 {
        painter.image(tex_id, rect, uv, tint);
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

    if cr < 0.5 {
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
                color: tint,
            });
        }
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        painter.add(egui::Shape::mesh(mesh));
        return;
    }

    // Mesh persegi membulat halus dengan segmen adaptif + 1 px anti-aliasing feathering GPU
    // agar tepi lengkung tetap mulus (tidak bergerigi/pixelize) di semua tingkat zoom!
    let sample_uv = |pos: Pos2| -> Pos2 {
        let u = ((pos.x - rect.min.x) / rect.width().max(1e-4)).clamp(0.0, 1.0);
        let v = ((pos.y - rect.min.y) / rect.height().max(1e-4)).clamp(0.0, 1.0);
        let top = Pos2::new(
            corners[0].x + (corners[1].x - corners[0].x) * u,
            corners[0].y + (corners[1].y - corners[0].y) * u,
        );
        let bot = Pos2::new(
            corners[3].x + (corners[2].x - corners[3].x) * u,
            corners[3].y + (corners[2].y - corners[3].y) * u,
        );
        Pos2::new(top.x + (bot.x - top.x) * v, top.y + (bot.y - top.y) * v)
    };

    let segments_per_corner = ((cr * 0.75).ceil() as usize).clamp(16, 36);
    let feather = 1.0_f32;
    let inner_r = (cr - feather * 0.5).max(0.0);
    let outer_r = cr + feather * 0.5;
    let arc_centers = [
        (
            Pos2::new(rect.max.x - cr, rect.min.y + cr),
            -std::f32::consts::FRAC_PI_2,
            0.0_f32,
        ),
        (
            Pos2::new(rect.max.x - cr, rect.max.y - cr),
            0.0_f32,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            Pos2::new(rect.min.x + cr, rect.max.y - cr),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.min.x + cr, rect.min.y + cr),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
    ];

    let mut mesh = egui::epaint::Mesh::with_texture(tex_id);
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: sample_uv(center),
        color: tint,
    });

    let mut ring_points: Vec<(Pos2, Pos2)> = Vec::with_capacity(4 * (segments_per_corner + 1));
    for (ac, a0, a1) in arc_centers {
        for s in 0..=segments_per_corner {
            let t = s as f32 / segments_per_corner as f32;
            let ang = a0 + (a1 - a0) * t;
            let dir = Vec2::new(ang.cos(), ang.sin());
            let inner_pos = ac + dir * inner_r;
            let outer_pos = ac + dir * outer_r;
            ring_points.push((inner_pos, outer_pos));
        }
    }

    let n = ring_points.len() as u32;
    let inner_start = 1_u32;
    for &(ipos, _) in &ring_points {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: ipos,
            uv: sample_uv(ipos),
            color: tint,
        });
    }
    let outer_start = inner_start + n;
    for &(_, opos) in &ring_points {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: opos,
            uv: sample_uv(opos),
            color: Color32::TRANSPARENT,
        });
    }

    // 1. Isi penuh bagian dalam dengan kipas segitiga dari pusat ke cincin dalam
    for i in 0..n {
        let next = (i + 1) % n;
        mesh.indices
            .extend_from_slice(&[0, inner_start + i, inner_start + next]);
    }
    // 2. Cincin anti-aliasing (feather 1 px) dari alpha penuh ke transparan di tepi lengkung
    for i in 0..n {
        let next = (i + 1) % n;
        let i0 = inner_start + i;
        let i1 = inner_start + next;
        let o0 = outer_start + i;
        let o1 = outer_start + next;
        mesh.indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
    }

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
            theme::text_secondary(),
            &tr("canvas.ctx.add_placeholder"),
            Some(ShortcutAction::AddPlaceholder.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::OpenPlaceholderDialog);
        }
        if ctx_menu_item(
            ui,
            icons::FRAME_CORNERS,
            theme::text_secondary(),
            &tr("menu.object.add_polaroid"),
            Some(ShortcutAction::AddPolaroid.label()),
            true,
        ) {
            chosen = Some(ContextMenuAction::OpenPolaroidAddDialog);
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
        if single_placeholder
            && ctx_menu_item(
                ui,
                icons::IMAGES,
                theme::text_secondary(),
                &tr("opt.fill_from_file"),
                None,
                true,
            )
        {
            chosen = Some(ContextMenuAction::FillPlaceholderFromFile(primary_id));
        }
    }

    // Bingkai Polaroid (berlaku untuk 1 atau banyak layer foto/placeholder sekaligus)
    let any_non_text_unlocked = selected_layers.iter().any(|id| {
        document
            .layer_by_id(*id)
            .is_some_and(|l| !l.locked && !l.is_text())
    });
    if any_non_text_unlocked {
        if !single_sel {
            ui.separator();
        }
        if ctx_menu_item(
            ui,
            icons::FRAME_CORNERS,
            theme::text_secondary(),
            &tr("menu.object.edit_polaroid"),
            None,
            true,
        ) {
            chosen = Some(ContextMenuAction::EditPolaroidSelected);
        }
    }

    if single_sel {
        if single_placeholder {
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

/// Memilih interval angka penggaris (dalam satuan aktif `mm`, `cm`, atau `m`) agar label tidak saling bertumpuk.
fn choose_ruler_step(pt_per_unit: f32, unit: DisplayUnit) -> f32 {
    let candidates: &[f32] = match unit {
        DisplayUnit::Mm => &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0],
        DisplayUnit::Cm => &[0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0],
        DisplayUnit::M => &[0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0],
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
    let is_power_of_ten = (step_units - 0.01).abs() < 1e-4
        || (step_units - 0.1).abs() < 1e-3
        || (step_units - 1.0).abs() < 1e-3
        || (step_units - 10.0).abs() < 1e-3
        || (step_units - 100.0).abs() < 1e-3;
    let is_two_series = (step_units - 0.02).abs() < 1e-4
        || (step_units - 0.2).abs() < 1e-3
        || (step_units - 2.0).abs() < 1e-3
        || (step_units - 20.0).abs() < 1e-3;
    if is_power_of_ten && (step_units / 10.0) * pt_per_unit >= 5.0 {
        10
    } else if is_two_series {
        4
    } else {
        5
    }
}

/// Memformat angka penggaris agar rapi (`0`, `0.05`, `0.5`, `1`, `5`, tanpa `-0`).
fn format_ruler_value(val: f32) -> String {
    let clean = if val.abs() < 1e-4 { 0.0 } else { val };
    if (clean - clean.round()).abs() < 1e-3 {
        format!("{}", clean.round() as i32)
    } else if ((clean * 10.0) - (clean * 10.0).round()).abs() < 1e-2 {
        format!("{clean:.1}")
    } else {
        format!("{clean:.2}")
    }
}

/// Menggambar penggaris (`mm`, `cm`, atau `m`) di pinggir atas dan kiri kanvas beserta kotak satuan di sudut
/// serta garis penanda posisi kursor berjalan (*live cursor tracker tick*).
#[allow(clippy::too_many_arguments)]
fn draw_rulers(
    painter: &egui::Painter,
    full_rect: Rect,
    canvas_rect: Rect,
    paper_rect: Rect,
    pt_per_mm: f32,
    unit: DisplayUnit,
    corner_hovered: bool,
    menu_open: bool,
    cursor_pos: Option<Pos2>,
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

    let pt_per_unit = pt_per_mm * (unit.mm_per_unit() as f32);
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

    // Penanda posisi kursor berjalan pada penggaris atas & kiri (gaya Photoshop / CorelDRAW)
    if let Some(pos) = cursor_pos {
        let tracker_col = if theme::is_light_theme() {
            Color32::from_rgb(24, 24, 24)
        } else {
            theme::accent_amber()
        };
        if pos.x >= canvas_rect.min.x && pos.x <= canvas_rect.max.x {
            draw_dashed_line(
                painter,
                Pos2::new(pos.x, top_bar.min.y + 1.0),
                Pos2::new(pos.x, top_bar.max.y),
                Stroke::new(1.2, tracker_col),
                3.0,
                2.0,
            );
        }
        if pos.y >= canvas_rect.min.y && pos.y <= canvas_rect.max.y {
            draw_dashed_line(
                painter,
                Pos2::new(left_bar.min.x + 1.0, pos.y),
                Pos2::new(left_bar.max.x, pos.y),
                Stroke::new(1.2, tracker_col),
                3.0,
                2.0,
            );
        }
    }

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

/// Menguji apakah kursor berada tepat di atas salah satu garis bantu (*Guideline*) yang tampak.
fn hit_test_guide(
    document: &Document,
    paper_rect: Rect,
    pt_per_mm: f32,
    pos: Pos2,
    hit_radius_pt: f32,
) -> Option<GuideLine> {
    let mut best: Option<(f32, GuideLine)> = None;
    for &guide in &document.guides {
        let dist = match guide.orientation {
            GuideOrientation::Horizontal => {
                let y = paper_rect.min.y + guide.position_mm as f32 * pt_per_mm;
                (pos.y - y).abs()
            }
            GuideOrientation::Vertical => {
                let x = paper_rect.min.x + guide.position_mm as f32 * pt_per_mm;
                (pos.x - x).abs()
            }
        };
        if dist <= hit_radius_pt && best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, guide));
        }
    }
    best.map(|(_, g)| g)
}

/// Menggambar satu garis bantu putus-putus melintasi seluruh tinggi/lebar kanvas.
#[allow(clippy::too_many_arguments)]
fn draw_guide_line_on_canvas(
    painter: &egui::Painter,
    canvas_rect: Rect,
    paper_rect: Rect,
    pt_per_mm: f32,
    orientation: GuideOrientation,
    position_mm: f64,
    color: Color32,
    width: f32,
) {
    let stroke = Stroke::new(width, color);
    match orientation {
        GuideOrientation::Horizontal => {
            let y = paper_rect.min.y + position_mm as f32 * pt_per_mm;
            if y >= canvas_rect.min.y - 2.0 && y <= canvas_rect.max.y + 2.0 {
                draw_dashed_line(
                    painter,
                    Pos2::new(canvas_rect.min.x, y),
                    Pos2::new(canvas_rect.max.x, y),
                    stroke,
                    5.0,
                    3.5,
                );
            }
        }
        GuideOrientation::Vertical => {
            let x = paper_rect.min.x + position_mm as f32 * pt_per_mm;
            if x >= canvas_rect.min.x - 2.0 && x <= canvas_rect.max.x + 2.0 {
                draw_dashed_line(
                    painter,
                    Pos2::new(x, canvas_rect.min.y),
                    Pos2::new(x, canvas_rect.max.y),
                    stroke,
                    5.0,
                    3.5,
                );
            }
        }
    }
}

/// Menghitung kotak pembatas gabungan `(min_x, min_y, width, height)` dalam mm untuk sekelompok layer.
fn combined_layers_bounds_mm(
    document: &Document,
    layer_ids: &[LayerId],
) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &id in layer_ids {
        if let Some(l) = document.layer_by_id(id) {
            min_x = min_x.min(l.x_mm);
            min_y = min_y.min(l.y_mm);
            max_x = max_x.max(l.x_mm + l.width_mm);
            max_y = max_y.max(l.y_mm + l.height_mm);
        }
    }
    if min_x.is_finite() && min_y.is_finite() {
        Some((
            min_x,
            min_y,
            (max_x - min_x).max(0.0),
            (max_y - min_y).max(0.0),
        ))
    } else {
        None
    }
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
    _preset_label: &str,
    _width_mm: f64,
    _height_mm: f64,
    _rotation_quarter: u8,
    is_drop_target: bool,
) {
    let (fill, border_col) = if is_drop_target {
        (
            Color32::from_rgba_unmultiplied(74, 158, 255, 56),
            theme::icon_sky(),
        )
    } else {
        (
            Color32::from_rgb(238, 242, 248),
            Color32::from_rgb(122, 140, 168),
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
}

/// Menghitung `(zoom, pan_offset)` ideal agar persegi objek `(x, y, w, h)` dalam mm tampil besar,
/// jelas, dan tepat di tengah layar (dengan ruang bawah opsional bila floating context bar aktif).
fn compute_focus_camera_for_rect(
    document: &Document,
    rect_mm: (f64, f64, f64, f64),
    view_size: Vec2,
    vertical_headroom_pt: f32,
) -> (f32, Vec2) {
    let (rx, ry, rw, rh) = rect_mm;
    let avail_w = (view_size.x * 0.62).max(160.0);
    let avail_h = ((view_size.y - 76.0) * 0.58).max(140.0);

    let base_w = mm_to_px_f64(rw.max(1.0), SCREEN_REFERENCE_DPI) as f32;
    let base_h = mm_to_px_f64(rh.max(1.0), SCREEN_REFERENCE_DPI) as f32;

    let target_zoom = if base_w > 0.0 && base_h > 0.0 {
        (avail_w / base_w)
            .min(avail_h / base_h)
            .clamp(MIN_ZOOM, CROP_FOCUS_MAX_ZOOM)
    } else {
        1.5
    };

    let pt_per_mm = (mm_to_px_f64(1.0, SCREEN_REFERENCE_DPI) as f32) * target_zoom;
    let obj_cx_mm = rx + rw * 0.5;
    let obj_cy_mm = ry + rh * 0.5;
    let doc_cx_mm = document.width_mm() * 0.5;
    let doc_cy_mm = document.height_mm() * 0.5;

    let target_pan = Vec2::new(
        -((obj_cx_mm - doc_cx_mm) as f32) * pt_per_mm,
        -((obj_cy_mm - doc_cy_mm) as f32) * pt_per_mm - vertical_headroom_pt,
    );
    (target_zoom, target_pan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skala_dan_format_penggaris_mm_cm_meter_akurat() {
        assert!((DisplayUnit::Mm.mm_per_unit() - 1.0).abs() < 1e-9);
        assert!((DisplayUnit::Cm.mm_per_unit() - 10.0).abs() < 1e-9);
        assert!((DisplayUnit::M.mm_per_unit() - 1000.0).abs() < 1e-9);
        assert_eq!(format_ruler_value(-0.0001), "0");
        assert_eq!(format_ruler_value(10.0), "10");
        assert_eq!(format_ruler_value(1.5), "1.5");
        assert_eq!(format_ruler_value(0.05), "0.05");
        assert_eq!(choose_ruler_step(2.0, DisplayUnit::Mm), 50.0);
        assert_eq!(choose_ruler_step(20.0, DisplayUnit::Cm), 5.0);
        assert_eq!(choose_ruler_step(60.0, DisplayUnit::Cm), 1.0);
        assert_eq!(choose_ruler_step(1890.0, DisplayUnit::M), 0.05);
    }

    #[test]
    fn auto_zoom_fokus_crop_memusatkan_pas_foto_3x4_dengan_detail() {
        let doc = Document::default(); // A4 210 x 297 mm
        let rect_mm = (5.0, 5.0, 30.0, 40.0); // Pas foto 3x4 cm di pojok kiri-atas
        let view_size = Vec2::new(960.0, 580.0);

        let (zoom, pan) =
            compute_focus_camera_for_rect(&doc, rect_mm, view_size, FOCUS_VERTICAL_HEADROOM_PT);
        // Pada viewport standar ~580 pt tinggi, pas foto 3x4 cm harus diperbesar sekitar 180%-220%
        assert!(
            (1.7..=2.3).contains(&zoom),
            "Zoom fokus pas foto 3x4 seharusnya sekitar 1.8x-2.0x, dapat {zoom}"
        );

        // Pastikan titik tengah foto jatuh tepat di pusat viewport (dengan headroom vertikal 24 pt ke atas)
        let pt_per_mm = (mm_to_px_f64(1.0, SCREEN_REFERENCE_DPI) as f32) * zoom;
        let obj_offset_from_paper_center = Vec2::new(
            ((5.0 + 15.0) - doc.width_mm() * 0.5) as f32 * pt_per_mm,
            ((5.0 + 20.0) - doc.height_mm() * 0.5) as f32 * pt_per_mm,
        );
        let screen_offset = pan + obj_offset_from_paper_center;
        assert!(screen_offset.x.abs() < 0.01);
        assert!((screen_offset.y + FOCUS_VERTICAL_HEADROOM_PT).abs() < 0.01);
    }
}
