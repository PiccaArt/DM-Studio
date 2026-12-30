//! Editor Aset Foto Layar Penuh Menempel (*Docked Full-Workspace Asset Editor*)
//! untuk mengatur **Crop** dan **Warna & Efek** satu kali pada foto di Panel Foto & Aset.
//! Tata letak menempel seragam dengan Print Preview (toolbar atas + panel kontrol kiri + pratinjau tengah),
//! mendukung Tema Gelap & Terang, grid efek visual bergaya studio, slider manual lengkap,
//! perbandingan Before/After (toggle & tirai geser), zoom/pan, serta popup konfirmasi override.

use std::collections::HashMap;

use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::{
    ColorAdjustments, ColorCacheKey, ColorEffect, MAX_ADJUSTMENT, MIN_ADJUSTMENT,
    apply_color_adjustments_rgba_sized, hsv_to_rgb,
};
use crate::core::crop::{CropPreset, CropRect, MIN_CROP_NORM, fit_crop_rect_to_aspect};
use crate::core::document::Document;
use crate::core::i18n::tr;
use crate::core::image_asset::{ImageAsset, ImageAssetId};
use crate::core::units::current_display_unit;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Tab utama di toolbar atas Editor Aset Foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetEditorTab {
    #[default]
    Crop,
    Color,
}

/// Sub-tab di dalam panel kiri tab Warna: Grid Efek visual vs Pengaturan Manual detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ColorSubTab {
    #[default]
    Effects,
    Manual,
}

/// Hasil akhir dari Editor Aset Foto menuju `DmStudioApp`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AssetEditorResult {
    None,
    Cancelled,
    Applied {
        asset_id: ImageAssetId,
        crop: CropRect,
        color: ColorAdjustments,
        apply_to_canvas: bool,
    },
}

/// Pegangan 8 titik pada kotak crop interaktif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CropHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl CropHandle {
    const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
    ];

    fn cursor(self) -> CursorIcon {
        match self {
            Self::TopLeft | Self::BottomRight => CursorIcon::ResizeNwSe,
            Self::TopRight | Self::BottomLeft => CursorIcon::ResizeNeSw,
            Self::Top | Self::Bottom => CursorIcon::ResizeVertical,
            Self::Left | Self::Right => CursorIcon::ResizeHorizontal,
        }
    }

    fn pos_on(self, r: Rect) -> Pos2 {
        match self {
            Self::TopLeft => r.left_top(),
            Self::Top => Pos2::new(r.center().x, r.top()),
            Self::TopRight => r.right_top(),
            Self::Right => Pos2::new(r.right(), r.center().y),
            Self::BottomRight => r.right_bottom(),
            Self::Bottom => Pos2::new(r.center().x, r.bottom()),
            Self::BottomLeft => r.left_bottom(),
            Self::Left => Pos2::new(r.left(), r.center().y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum CropDragMode {
    #[default]
    None,
    Move,
    Handle(CropHandle),
}

/// Pilihan rona warna cepat untuk efek `ColorEffect::Tint`.
const TINT_HUE_SWATCHES: [f32; 6] = [125.0, 175.0, 215.0, 275.0, 340.0, 35.0];

/// State Editor Aset Foto menempel (Crop + Warna/Efek + Popup Konfirmasi Override).
pub struct AssetEditorView {
    open_asset_id: Option<ImageAssetId>,
    active_tab: AssetEditorTab,
    color_sub_tab: ColorSubTab,
    crop: CropRect,
    color: ColorAdjustments,
    preset: CropPreset,
    landscape: bool,
    custom_w_mm: f64,
    custom_h_mm: f64,
    link_ratio: bool,
    /// Perbandingan warna: tampilkan foto asli penuh atau tirai split geser.
    before_preview: bool,
    split_compare: bool,
    split_ratio: f32,
    dragging_split: bool,
    /// Navigasi zoom & pan di pratinjau Warna.
    color_zoom_fit: bool,
    color_zoom: f32,
    color_pan: Vec2,
    hand_pan_mode: bool,
    /// Popup konfirmasi override saat foto sudah terpakai di kanvas.
    pending_override_confirm: bool,
    drag_mode: CropDragMode,
    drag_start_pos: Pos2,
    drag_start_crop: CropRect,
    /// Cache tekstur pratinjau warna real-time & foto asli.
    preview_tex: Option<(ImageAssetId, ColorCacheKey, TextureHandle)>,
    orig_tex: Option<(ImageAssetId, TextureHandle)>,
    /// Cache thumbnail mini untuk 10 kartu efek di panel kiri (`asset_id`, `tint_hue_q`, map).
    effect_thumbs_key: Option<(ImageAssetId, i16)>,
    effect_thumbs: HashMap<ColorEffect, TextureHandle>,
}

impl Default for AssetEditorView {
    fn default() -> Self {
        Self {
            open_asset_id: None,
            active_tab: AssetEditorTab::Crop,
            color_sub_tab: ColorSubTab::Effects,
            crop: CropRect::full(),
            color: ColorAdjustments::neutral(),
            preset: CropPreset::Free,
            landscape: false,
            custom_w_mm: 30.0,
            custom_h_mm: 40.0,
            link_ratio: false,
            before_preview: false,
            split_compare: false,
            split_ratio: 0.5,
            dragging_split: false,
            color_zoom_fit: true,
            color_zoom: 1.0,
            color_pan: Vec2::ZERO,
            hand_pan_mode: false,
            pending_override_confirm: false,
            drag_mode: CropDragMode::None,
            drag_start_pos: Pos2::ZERO,
            drag_start_crop: CropRect::full(),
            preview_tex: None,
            orig_tex: None,
            effect_thumbs_key: None,
            effect_thumbs: HashMap::new(),
        }
    }
}

impl AssetEditorView {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open_asset_id.is_some()
    }

    pub fn close(&mut self) {
        self.open_asset_id = None;
        self.pending_override_confirm = false;
        self.drag_mode = CropDragMode::None;
        self.dragging_split = false;
        self.before_preview = false;
        self.split_compare = false;
        self.preview_tex = None;
        self.orig_tex = None;
        self.effect_thumbs_key = None;
        self.effect_thumbs.clear();
    }

    /// Membuka editor menempel untuk `asset` pada tab `initial_tab` (`Crop` atau `Color`).
    pub fn open(&mut self, asset: &ImageAsset, initial_tab: AssetEditorTab) {
        self.open_asset_id = Some(asset.id);
        self.active_tab = initial_tab;
        self.crop = asset.default_crop.clamped();
        self.color = asset.default_color.clamped();
        // Jika foto sudah punya edit manual tanpa efek, buka langsung ke Manual; selain itu ke Efek
        self.color_sub_tab =
            if self.color.effect == ColorEffect::None && self.color.has_manual_adjustments() {
                ColorSubTab::Manual
            } else {
                ColorSubTab::Effects
            };
        self.preset = CropPreset::Free;
        self.link_ratio = false;
        self.before_preview = false;
        self.split_compare = false;
        self.split_ratio = 0.5;
        self.dragging_split = false;
        self.color_zoom_fit = true;
        self.color_zoom = 1.0;
        self.color_pan = Vec2::ZERO;
        self.hand_pan_mode = false;
        self.pending_override_confirm = false;
        self.drag_mode = CropDragMode::None;
        self.preview_tex = None;
        self.orig_tex = None;
        self.effect_thumbs_key = None;
        self.effect_thumbs.clear();

        // Inisialisasi rasio ukuran tampilan W/H dari dimensi crop saat ini (acuan 300 DPI)
        let crop_w_px = f64::from(asset.original_width_px.max(1)) * self.crop.width;
        let crop_h_px = f64::from(asset.original_height_px.max(1)) * self.crop.height;
        self.landscape = crop_w_px > crop_h_px;
        let px_to_mm = 25.4 / 300.0;
        self.custom_w_mm = (crop_w_px * px_to_mm).clamp(5.0, 2000.0);
        self.custom_h_mm = (crop_h_px * px_to_mm).clamp(5.0, 2000.0);
    }

    /// Menghitung rasio aspek fisik target (`lebar / tinggi`) jika rasio sedang dikunci.
    fn locked_aspect_ratio(&self, orig_w_px: u32, orig_h_px: u32) -> Option<f64> {
        let orig_aspect = f64::from(orig_w_px.max(1)) / f64::from(orig_h_px.max(1));
        if let Some(aspect) = self.preset.target_aspect_ratio(self.landscape, orig_aspect) {
            Some(aspect)
        } else if self.link_ratio && self.custom_w_mm > 0.1 && self.custom_h_mm > 0.1 {
            Some(self.custom_w_mm / self.custom_h_mm)
        } else {
            None
        }
    }

    /// Menyesuaikan `self.crop` agar langsung memenuhi rasio aspek target saat preset/orientasi/W/H berubah.
    fn apply_locked_aspect_to_crop(&mut self, orig_w_px: u32, orig_h_px: u32) {
        if let Some(aspect) = self.locked_aspect_ratio(orig_w_px, orig_h_px) {
            self.crop = fit_crop_rect_to_aspect(orig_w_px, orig_h_px, aspect, self.crop);
        }
    }

    /// Memastikan tekstur foto asli (netral) tersedia untuk perbandingan Before/After & Split.
    fn ensure_original_texture(
        &mut self,
        ctx: &egui::Context,
        asset: &ImageAsset,
    ) -> Option<egui::TextureId> {
        if let Some((aid, handle)) = &self.orig_tex
            && *aid == asset.id
        {
            return Some(handle.id());
        }
        let preview = asset.preview.as_ref()?;
        let color_image = ColorImage::from_rgba_unmultiplied(
            [preview.width as usize, preview.height as usize],
            preview.rgba.as_slice(),
        );
        let handle = ctx.load_texture(
            format!("asset_editor_orig_{}", asset.id.0),
            color_image,
            TextureOptions::LINEAR,
        );
        let tex_id = handle.id();
        self.orig_tex = Some((asset.id, handle));
        Some(tex_id)
    }

    /// Memastikan tekstur pratinjau warna real-time tersedia & sinkron dengan `self.color`.
    fn ensure_edited_texture(
        &mut self,
        ctx: &egui::Context,
        asset: &ImageAsset,
    ) -> Option<egui::TextureId> {
        if self.color.is_neutral() {
            return self.ensure_original_texture(ctx, asset);
        }
        let key = self.color.cache_key();
        if let Some((aid, cached_key, handle)) = &self.preview_tex
            && *aid == asset.id
            && *cached_key == key
        {
            return Some(handle.id());
        }
        let preview = asset.preview.as_ref()?;
        let rgba = apply_color_adjustments_rgba_sized(
            preview.rgba.as_slice(),
            preview.width,
            preview.height,
            self.color,
        );
        let color_image = ColorImage::from_rgba_unmultiplied(
            [preview.width as usize, preview.height as usize],
            &rgba,
        );
        let tag = key.compact_tag();
        let handle = ctx.load_texture(
            format!("asset_editor_edit_{}_{tag:x}", asset.id.0),
            color_image,
            TextureOptions::LINEAR,
        );
        let tex_id = handle.id();
        self.preview_tex = Some((asset.id, key, handle));
        Some(tex_id)
    }

    /// Membangun cache thumbnail kecil (`112×84`) dari foto pengguna sendiri untuk 10 kartu efek.
    fn ensure_effect_thumbnails(&mut self, ctx: &egui::Context, asset: &ImageAsset) {
        let hue_q = (self.color.effect_tint_hue * 10.0).round() as i16;
        let desired_key = (asset.id, hue_q);
        if self.effect_thumbs_key == Some(desired_key) && !self.effect_thumbs.is_empty() {
            return;
        }
        let Some(preview) = asset.preview.as_ref() else {
            return;
        };

        // Perkecil sekali saja ke 112×84 (cover crop tengah) agar render 10 kartu instan (<2 ms)
        let (tw, th, base_rgba) = build_cover_thumbnail_rgba(
            preview.rgba.as_slice(),
            preview.width,
            preview.height,
            112,
            84,
        );

        let full_rebuild = self
            .effect_thumbs_key
            .is_none_or(|(aid, _)| aid != asset.id)
            || self.effect_thumbs.is_empty();

        for effect in ColorEffect::ALL {
            if !full_rebuild && effect != ColorEffect::Tint {
                continue;
            }
            let adj = ColorAdjustments {
                effect,
                effect_strength: 100.0,
                effect_tint_hue: self.color.effect_tint_hue,
                ..Default::default()
            };
            let rgba = if effect == ColorEffect::None {
                base_rgba.clone()
            } else {
                apply_color_adjustments_rgba_sized(&base_rgba, tw, th, adj)
            };
            let img = ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &rgba);
            let handle = ctx.load_texture(
                format!("asset_ed_eff_thumb_{}_{:?}_{hue_q}", asset.id.0, effect),
                img,
                TextureOptions::LINEAR,
            );
            self.effect_thumbs.insert(effect, handle);
        }
        self.effect_thumbs_key = Some(desired_key);
    }

    /// Merender Editor Aset Foto menempel penuh di dalam `CentralPanel`.
    pub fn show(&mut self, ui: &mut egui::Ui, document: &Document) -> AssetEditorResult {
        let Some(asset_id) = self.open_asset_id else {
            return AssetEditorResult::None;
        };
        let Some(asset) = document.assets.get(&asset_id) else {
            self.close();
            return AssetEditorResult::Cancelled;
        };

        let used_count = document
            .layers
            .iter()
            .filter(|l| l.image_asset_id() == Some(asset_id))
            .count();

        let orig_w_px = asset.original_width_px.max(1);
        let orig_h_px = asset.original_height_px.max(1);
        let asset_name = asset.display_name();

        let p = theme::palette();
        let ctx = ui.ctx().clone();

        // Pintasan modal (Enter / Esc) hanya bila tidak sedang mengetik teks
        let modal_action = detect_modal_action(&ctx);
        let mut cancel_requested = false;
        let mut apply_requested = false;

        if !self.pending_override_confirm {
            match modal_action {
                Some(ShortcutAction::Cancel) => cancel_requested = true,
                Some(ShortcutAction::Confirm) => apply_requested = true,
                _ => {}
            }
        }

        let full_rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full_rect, 0.0, p.bg_canvas);

        // --- A) TOOLBAR ATAS (tenang, seragam dengan Print Preview, 100% warna tema) ---
        egui::Frame::NONE
            .fill(p.bg_chrome)
            .stroke(Stroke::new(1.0, p.border_subtle))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Kiri: Ikon + Nama Foto + Switcher Crop | Warna
                    ui.label(
                        RichText::new(icons::IMAGE)
                            .size(14.0)
                            .color(p.text_secondary),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(&asset_name)
                                .size(12.0)
                                .strong()
                                .color(p.text_primary),
                        )
                        .truncate(),
                    );

                    ui.separator();

                    let tab_btn = |ui: &mut egui::Ui,
                                   icon: &str,
                                   label: &str,
                                   active: bool,
                                   edited: bool|
                     -> egui::Response {
                        let dot = if edited { " •" } else { "" };
                        let txt = format!("{icon} {label}{dot}");
                        let (fill, stroke, col) = if active {
                            (
                                p.accent_amber_fill,
                                Stroke::new(1.0, p.accent_amber_border),
                                p.accent_amber,
                            )
                        } else {
                            (
                                p.bg_control,
                                Stroke::new(1.0, p.border_subtle),
                                p.text_secondary,
                            )
                        };
                        ui.add(
                            egui::Button::new(RichText::new(txt).size(11.5).strong().color(col))
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                .min_size(Vec2::new(76.0, theme::BAR_BTN_HEIGHT)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                    };

                    if tab_btn(
                        ui,
                        icons::CROP,
                        &tr("asset_ed.tab.crop"),
                        self.active_tab == AssetEditorTab::Crop,
                        !self.crop.is_full(),
                    )
                    .clicked()
                    {
                        self.active_tab = AssetEditorTab::Crop;
                        self.before_preview = false;
                        self.split_compare = false;
                    }

                    if tab_btn(
                        ui,
                        icons::SUN,
                        &tr("asset_ed.tab.color"),
                        self.active_tab == AssetEditorTab::Color,
                        !self.color.is_neutral(),
                    )
                    .clicked()
                    {
                        self.active_tab = AssetEditorTab::Color;
                    }

                    // Kontrol pratinjau Warna: Fit / Zoom / Pan / Bandingkan Asli & Split
                    if self.active_tab == AssetEditorTab::Color {
                        ui.separator();

                        let fit_active = self.color_zoom_fit;
                        let fit_btn =
                            |ui: &mut egui::Ui, label: String, active: bool| -> egui::Response {
                                let (fill, stroke, col) = if active {
                                    (
                                        p.accent_amber_fill,
                                        Stroke::new(1.0, p.accent_amber_border),
                                        p.accent_amber,
                                    )
                                } else {
                                    (
                                        p.bg_control,
                                        Stroke::new(1.0, p.border_subtle),
                                        p.text_primary,
                                    )
                                };
                                ui.add(
                                    egui::Button::new(RichText::new(label).size(11.0).color(col))
                                        .fill(fill)
                                        .stroke(stroke)
                                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                        .min_size(Vec2::new(0.0, theme::BAR_BTN_HEIGHT)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                            };

                        if fit_btn(ui, tr("print.fit_short"), fit_active)
                            .on_hover_text(tr("print.fit_screen"))
                            .clicked()
                        {
                            self.color_zoom_fit = true;
                            self.color_pan = Vec2::ZERO;
                        }

                        if ui
                            .add(theme::bar_button(icons::MINUS))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("print.zoom_out_tip"))
                            .clicked()
                        {
                            self.color_zoom_fit = false;
                            self.color_zoom = (self.color_zoom / 1.25).clamp(0.25, 4.0);
                        }

                        ui.label(
                            RichText::new(format!("{:.0}%", self.color_zoom * 100.0))
                                .size(11.0)
                                .monospace()
                                .color(p.text_secondary),
                        );

                        if ui
                            .add(theme::bar_button(icons::PLUS))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("print.zoom_in_tip"))
                            .clicked()
                        {
                            self.color_zoom_fit = false;
                            self.color_zoom = (self.color_zoom * 1.25).clamp(0.25, 4.0);
                        }

                        if fit_btn(ui, icons::HAND.to_owned(), self.hand_pan_mode)
                            .on_hover_text(tr("print.tool_hand_tip"))
                            .clicked()
                        {
                            self.hand_pan_mode = !self.hand_pan_mode;
                        }

                        ui.separator();

                        if fit_btn(
                            ui,
                            format!("{} {}", icons::EYE, tr("asset_ed.color.compare_original")),
                            self.before_preview && !self.split_compare,
                        )
                        .on_hover_text(tr("asset_ed.color.compare_tip"))
                        .clicked()
                        {
                            self.split_compare = false;
                            self.before_preview = !self.before_preview;
                        }

                        if fit_btn(
                            ui,
                            format!("{} {}", icons::COLUMNS, tr("asset_ed.color.split_compare")),
                            self.split_compare,
                        )
                        .on_hover_text(tr("asset_ed.color.split_tip"))
                        .clicked()
                        {
                            self.before_preview = false;
                            self.split_compare = !self.split_compare;
                        }
                    }

                    // Kanan: Terapkan, Batal, Reset (semua netral)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if ui
                            .add(theme::confirm_bar_button(format!(
                                "{} {}",
                                icons::CHECK,
                                tr("common.apply")
                            )))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("asset_ed.apply_tip"))
                            .clicked()
                        {
                            apply_requested = true;
                        }

                        if ui
                            .add(theme::cancel_bar_button(format!(
                                "{} {}",
                                icons::X,
                                tr("common.cancel")
                            )))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("asset_ed.cancel_tip"))
                            .clicked()
                        {
                            cancel_requested = true;
                        }

                        let reset_tip = match self.active_tab {
                            AssetEditorTab::Crop => tr("asset_ed.reset_crop_tip"),
                            AssetEditorTab::Color => tr("asset_ed.reset_color_tip"),
                        };
                        if ui
                            .add(theme::bar_button(format!(
                                "{} {}",
                                icons::ARROW_COUNTER_CLOCKWISE,
                                tr("common.reset")
                            )))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(reset_tip)
                            .clicked()
                        {
                            match self.active_tab {
                                AssetEditorTab::Crop => {
                                    self.crop = CropRect::full();
                                    self.preset = CropPreset::Free;
                                    self.link_ratio = false;
                                }
                                AssetEditorTab::Color => {
                                    self.color = ColorAdjustments::neutral();
                                }
                            }
                        }
                    });
                });
            });

        // --- B) AREA UTAMA: PANEL KIRI (276 px, FLUSH) + PRATINJAU INTERAKTIF TENGAH ---
        let remain_rect = ui.available_rect_before_wrap();
        let left_panel_w = 276.0_f32.min((remain_rect.width() * 0.34).max(220.0));
        let left_rect = Rect::from_min_max(
            remain_rect.min,
            Pos2::new(remain_rect.min.x + left_panel_w, remain_rect.max.y),
        );
        let preview_rect = Rect::from_min_max(
            Pos2::new(left_rect.max.x, remain_rect.min.y),
            remain_rect.max,
        );

        // Siapkan cache thumbnail kartu efek jika sedang berada di tab Warna
        if self.active_tab == AssetEditorTab::Color {
            self.ensure_effect_thumbnails(&ctx, asset);
        }

        // Panel Kontrol Kiri (bg_card + 1 px border_subtle di sisi kanan)
        ui.painter().rect_filled(left_rect, 0.0, p.bg_card);
        ui.painter().line_segment(
            [
                Pos2::new(left_rect.max.x, left_rect.min.y),
                Pos2::new(left_rect.max.x, left_rect.max.y),
            ],
            Stroke::new(1.0, p.border_subtle),
        );

        let left_inner = left_rect.shrink2(Vec2::new(12.0, 10.0));
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_inner)
                .layout(Layout::top_down(Align::LEFT)),
        );
        egui::ScrollArea::vertical()
            .id_salt("asset_editor_left_scroll")
            .auto_shrink([false, false])
            .show(&mut left_ui, |ui| {
                ui.set_width(left_inner.width());
                match self.active_tab {
                    AssetEditorTab::Crop => {
                        self.show_crop_controls(ui, orig_w_px, orig_h_px, used_count);
                    }
                    AssetEditorTab::Color => {
                        self.show_color_controls(ui, used_count);
                    }
                }
            });

        // Area Pratinjau Tengah
        let orig_tex_id = self.ensure_original_texture(&ctx, asset);
        let edited_tex_id = self.ensure_edited_texture(&ctx, asset);

        let mut preview_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(preview_rect)
                .layout(Layout::top_down(Align::Center)),
        );
        if self.show_preview_workspace(
            &mut preview_ui,
            preview_rect,
            orig_tex_id,
            edited_tex_id,
            orig_w_px,
            orig_h_px,
        ) {
            apply_requested = true;
        }

        // --- C) AKSI TERAPKAN / BATAL / POPUP KONFIRMASI OVERRIDE ---
        if cancel_requested {
            self.close();
            return AssetEditorResult::Cancelled;
        }

        if apply_requested {
            if used_count > 0 {
                self.pending_override_confirm = true;
            } else {
                let res = AssetEditorResult::Applied {
                    asset_id,
                    crop: self.crop.clamped(),
                    color: self.color.clamped(),
                    apply_to_canvas: false,
                };
                self.close();
                return res;
            }
        }

        if self.pending_override_confirm {
            return self.show_override_confirm_modal(&ctx, asset_id, &asset_name, used_count);
        }

        AssetEditorResult::None
    }

    fn show_crop_controls(
        &mut self,
        ui: &mut egui::Ui,
        orig_w_px: u32,
        orig_h_px: u32,
        used_count: usize,
    ) {
        let p = theme::palette();
        let unit = current_display_unit();

        ui.label(
            RichText::new(tr("asset_ed.crop.preset_section"))
                .size(11.0)
                .strong()
                .color(p.text_secondary),
        );
        ui.add_space(4.0);

        // Dropdown Preset Crop (Umum, Pas Foto, 2R – 10R Jumbo)
        let mut chosen = self.preset;
        egui::ComboBox::from_id_salt("asset_editor_crop_preset_combo")
            .width(ui.available_width())
            .selected_text(self.preset.detailed_label())
            .show_ui(ui, |ui| {
                ui.label(
                    RichText::new(tr("crop.section.general"))
                        .small()
                        .color(p.text_muted),
                );
                for &pr in CropPreset::general_presets() {
                    ui.selectable_value(&mut chosen, pr, pr.detailed_label());
                }
                ui.separator();
                ui.label(
                    RichText::new(tr("crop.section.id_photo"))
                        .small()
                        .color(p.text_muted),
                );
                for &pr in CropPreset::pas_foto_presets() {
                    ui.selectable_value(&mut chosen, pr, pr.detailed_label());
                }
                ui.separator();
                ui.label(
                    RichText::new(tr("crop.section.print_r"))
                        .small()
                        .color(p.text_muted),
                );
                for &pr in CropPreset::r_series_presets() {
                    ui.selectable_value(&mut chosen, pr, pr.detailed_label());
                }
            });

        if chosen != self.preset {
            self.preset = chosen;
            if let Some((w, h)) = self.preset.size_mm(self.landscape) {
                self.custom_w_mm = w;
                self.custom_h_mm = h;
                self.link_ratio = true;
            } else {
                self.link_ratio = self.preset == CropPreset::Original;
            }
            self.apply_locked_aspect_to_crop(orig_w_px, orig_h_px);
        }

        ui.add_space(10.0);

        // Orientasi: Potret / Lanskap
        ui.label(
            RichText::new(tr("asset_ed.crop.orientation"))
                .size(11.0)
                .strong()
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let half_w = ((ui.available_width() - 6.0) * 0.5).max(80.0);
            let orient_btn = |ui: &mut egui::Ui, label: &str, active: bool| -> bool {
                let (fill, stroke, col) = if active {
                    (
                        p.accent_amber_fill,
                        Stroke::new(1.0, p.accent_amber_border),
                        p.accent_amber,
                    )
                } else {
                    (
                        p.bg_control,
                        Stroke::new(1.0, p.border_subtle),
                        p.text_secondary,
                    )
                };
                ui.add_sized(
                    Vec2::new(half_w, 24.0),
                    egui::Button::new(RichText::new(label).size(11.5).color(col))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            };

            if orient_btn(ui, &tr("opt.portrait"), !self.landscape) && self.landscape {
                self.landscape = false;
                std::mem::swap(&mut self.custom_w_mm, &mut self.custom_h_mm);
                self.apply_locked_aspect_to_crop(orig_w_px, orig_h_px);
            }
            if orient_btn(ui, &tr("opt.landscape"), self.landscape) && !self.landscape {
                self.landscape = true;
                std::mem::swap(&mut self.custom_w_mm, &mut self.custom_h_mm);
                self.apply_locked_aspect_to_crop(orig_w_px, orig_h_px);
            }
        });

        ui.add_space(10.0);

        // Rasio / Ukuran kustom (W / Link / H)
        ui.label(
            RichText::new(tr("asset_ed.crop.ratio_size"))
                .size(11.0)
                .strong()
                .color(p.text_secondary),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut w_disp = unit.from_mm(self.custom_w_mm);
            let mut h_disp = unit.from_mm(self.custom_h_mm);
            let min_disp = unit.from_mm(5.0);
            let max_disp = unit.from_mm(2000.0);

            ui.label(
                RichText::new(tr("opt.w_short"))
                    .size(11.0)
                    .color(p.text_muted),
            );
            let w_changed = ui
                .add_sized(
                    Vec2::new(78.0, 24.0),
                    egui::DragValue::new(&mut w_disp)
                        .range(min_disp..=max_disp)
                        .speed(unit.drag_speed())
                        .fixed_decimals(unit.decimals())
                        .suffix(format!(" {}", unit.short_label())),
                )
                .changed();

            let (link_icon, link_col, link_tip) = if self.link_ratio {
                (icons::LINK, p.accent_amber, tr("crop.link_on"))
            } else {
                (icons::LINK_BREAK, p.text_muted, tr("crop.link_off"))
            };
            if ui
                .add_sized(
                    Vec2::new(24.0, 24.0),
                    egui::Button::new(RichText::new(link_icon).size(12.0).color(link_col))
                        .fill(p.bg_control)
                        .stroke(Stroke::new(
                            1.0,
                            if self.link_ratio {
                                p.accent_amber_border
                            } else {
                                p.border_subtle
                            },
                        ))
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(link_tip)
                .clicked()
            {
                self.link_ratio = !self.link_ratio;
                if self.link_ratio {
                    self.apply_locked_aspect_to_crop(orig_w_px, orig_h_px);
                } else {
                    self.preset = CropPreset::Free;
                }
            }

            ui.label(
                RichText::new(tr("opt.h_short"))
                    .size(11.0)
                    .color(p.text_muted),
            );
            let h_changed = ui
                .add_sized(
                    Vec2::new(78.0, 24.0),
                    egui::DragValue::new(&mut h_disp)
                        .range(min_disp..=max_disp)
                        .speed(unit.drag_speed())
                        .fixed_decimals(unit.decimals())
                        .suffix(format!(" {}", unit.short_label())),
                )
                .changed();

            if w_changed || h_changed {
                self.custom_w_mm = unit.to_mm(w_disp).clamp(5.0, 2000.0);
                self.custom_h_mm = unit.to_mm(h_disp).clamp(5.0, 2000.0);
                self.landscape = self.custom_w_mm > self.custom_h_mm;
                self.preset = CropPreset::Free;
                self.link_ratio = true;
                self.apply_locked_aspect_to_crop(orig_w_px, orig_h_px);
            }
        });

        ui.add_space(10.0);

        // Tombol cepat: Reset Utuh (Full)
        if ui
            .add_sized(
                Vec2::new(ui.available_width(), 26.0),
                theme::bar_button(format!(
                    "{} {}",
                    icons::FRAME_CORNERS,
                    tr("asset_ed.crop.reset_full")
                )),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.crop = CropRect::full();
            self.preset = CropPreset::Free;
            self.link_ratio = false;
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(8.0);

        // Ringkasan resolusi & pemakaian di kanvas
        let crop_w_px = (f64::from(orig_w_px) * self.crop.width).round().max(1.0) as u32;
        let crop_h_px = (f64::from(orig_h_px) * self.crop.height).round().max(1.0) as u32;
        let pct_w = (self.crop.width * 100.0).round() as u32;
        let pct_h = (self.crop.height * 100.0).round() as u32;

        egui::Frame::NONE
            .fill(p.bg_layer_row)
            .stroke(Stroke::new(1.0, p.border_subtle))
            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "{}: {} × {} px",
                        tr("asset_ed.info.original"),
                        orig_w_px,
                        orig_h_px
                    ))
                    .size(11.0)
                    .color(p.text_secondary),
                );
                ui.label(
                    RichText::new(format!(
                        "{}: {} × {} px ({pct_w}% × {pct_h}%)",
                        tr("asset_ed.info.cropped"),
                        crop_w_px,
                        crop_h_px
                    ))
                    .size(11.0)
                    .color(p.text_primary),
                );
                ui.add_space(4.0);
                let usage_text = if used_count > 0 {
                    format!("{} {used_count}", tr("asset_ed.info.used_canvas"))
                } else {
                    tr("asset_ed.info.unused_canvas")
                };
                ui.label(RichText::new(usage_text).size(10.5).color(p.text_muted));
            });
    }

    fn show_color_controls(&mut self, ui: &mut egui::Ui, used_count: usize) {
        let p = theme::palette();

        // Sub-tab bersih di puncak panel Warna: [ Efek ] | [ Manual ]
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let half_w = ((ui.available_width() - 6.0) * 0.5).max(90.0);
            let sub_btn = |ui: &mut egui::Ui, label: &str, active: bool, has_value: bool| -> bool {
                let dot = if has_value { " •" } else { "" };
                let (fill, stroke, col) = if active {
                    (
                        p.accent_amber_fill,
                        Stroke::new(1.0, p.accent_amber_border),
                        p.accent_amber,
                    )
                } else {
                    (
                        p.bg_control,
                        Stroke::new(1.0, p.border_subtle),
                        p.text_secondary,
                    )
                };
                ui.add_sized(
                    Vec2::new(half_w, 26.0),
                    egui::Button::new(
                        RichText::new(format!("{label}{dot}"))
                            .size(11.5)
                            .strong()
                            .color(col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            };

            let effect_on =
                self.color.effect != ColorEffect::None && self.color.effect_strength > 0.5;
            let manual_on = self.color.has_manual_adjustments();

            if sub_btn(
                ui,
                &tr("asset_ed.color.sub_effects"),
                self.color_sub_tab == ColorSubTab::Effects,
                effect_on,
            ) {
                self.color_sub_tab = ColorSubTab::Effects;
            }
            if sub_btn(
                ui,
                &tr("asset_ed.color.sub_manual"),
                self.color_sub_tab == ColorSubTab::Manual,
                manual_on,
            ) {
                self.color_sub_tab = ColorSubTab::Manual;
            }
        });

        ui.add_space(10.0);

        match self.color_sub_tab {
            ColorSubTab::Effects => self.show_color_effects_grid(ui),
            ColorSubTab::Manual => self.show_color_manual_sliders(ui),
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);

        let usage_text = if used_count > 0 {
            format!("{} {used_count}", tr("asset_ed.info.used_canvas"))
        } else {
            tr("asset_ed.info.unused_canvas")
        };
        ui.label(RichText::new(usage_text).size(10.5).color(p.text_muted));
    }

    /// Grid 2 kolom kartu thumbnail efek visual (mengikuti referensi studio bersih & tenang).
    fn show_color_effects_grid(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();

        ui.add(
            egui::Label::new(
                RichText::new(tr("asset_ed.color.effects_prompt"))
                    .size(11.0)
                    .color(p.text_secondary),
            )
            .wrap(),
        );
        ui.add_space(8.0);

        let gap = 10.0_f32;
        let card_w = ((ui.available_width() - gap) * 0.5).max(90.0);
        let thumb_h = (card_w * 0.72).round().clamp(64.0, 88.0);

        for pair in ColorEffect::ALL.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &effect in pair {
                    let selected = self.color.effect == effect;
                    let card_h = thumb_h + 22.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                    let hovered = resp.hovered();

                    let thumb_rect = Rect::from_min_size(rect.min, Vec2::new(card_w, thumb_h));
                    let label_rect =
                        Rect::from_min_max(Pos2::new(rect.min.x, thumb_rect.max.y + 3.0), rect.max);

                    let painter = ui.painter();
                    let radius = CornerRadius::same(theme::CARD_RADIUS);

                    // Latar kotak thumbnail
                    painter.rect_filled(thumb_rect, radius, p.bg_input);

                    if let Some(tex) = self.effect_thumbs.get(&effect) {
                        painter.image(
                            tex.id(),
                            thumb_rect.shrink(1.0),
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    // Bingkai bersih: amber tegas pada efek aktif, netral pada non-aktif
                    let stroke = if selected {
                        Stroke::new(2.0, p.accent_amber)
                    } else if hovered {
                        Stroke::new(1.2, p.border_strong)
                    } else {
                        Stroke::new(1.0, p.border_subtle)
                    };
                    painter.rect_stroke(thumb_rect, radius, stroke, StrokeKind::Inside);

                    // Label rata tengah di bawah thumbnail
                    let label_col = if selected || hovered {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    painter.text(
                        label_rect.center(),
                        Align2::CENTER_CENTER,
                        effect.label(),
                        FontId::proportional(11.0),
                        label_col,
                    );

                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    if resp.clicked() {
                        self.color.effect = effect;
                        if effect != ColorEffect::None && self.color.effect_strength < 1.0 {
                            self.color.effect_strength = 100.0;
                        }
                    }
                }
            });
            ui.add_space(6.0);
        }

        // Kontrol intensitas efek (0–100%) saat ada efek aktif
        if self.color.effect != ColorEffect::None {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr("asset_ed.color.effect_intensity"))
                        .size(11.5)
                        .color(p.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", self.color.effect_strength))
                            .size(11.0)
                            .monospace()
                            .color(p.text_secondary),
                    );
                });
            });
            ui.add_sized(
                Vec2::new(ui.available_width(), 20.0),
                egui::Slider::new(&mut self.color.effect_strength, 0.0..=100.0)
                    .show_value(false)
                    .step_by(1.0),
            );

            // Pemilih warna cepat saat efek Tint dipilih
            if self.color.effect == ColorEffect::Tint {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr("asset_ed.color.tint_color"))
                        .size(11.0)
                        .color(p.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for hue in TINT_HUE_SWATCHES {
                        let [r, g, b] = hsv_to_rgb(hue, 0.72, 0.90);
                        let sw_col = Color32::from_rgb(r, g, b);
                        let active = (self.color.effect_tint_hue - hue).abs() < 8.0;
                        let (srect, sresp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        ui.painter().rect_filled(
                            srect,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            sw_col,
                        );
                        ui.painter().rect_stroke(
                            srect,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            if active {
                                Stroke::new(2.0, p.accent_amber)
                            } else {
                                Stroke::new(1.0, p.border_strong)
                            },
                            StrokeKind::Outside,
                        );
                        if sresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.color.effect_tint_hue = hue;
                        }
                    }
                });
            }
        }
    }

    /// Pengaturan manual studio lengkap: Cahaya, Warna, dan Detail & Optik.
    fn show_color_manual_sliders(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();

        let slider_row = |ui: &mut egui::Ui, label: &str, value: &mut f32, min: f32, max: f32| {
            let is_modified = value.abs() > 0.5;
            ui.horizontal(|ui| {
                let lbl_resp = ui
                    .add(
                        egui::Label::new(RichText::new(label).size(11.5).color(if is_modified {
                            p.text_primary
                        } else {
                            p.text_secondary
                        }))
                        .sense(Sense::click()),
                    )
                    .on_hover_text(tr("asset_ed.color.dblclick_reset"));
                if lbl_resp.double_clicked() {
                    *value = 0.0;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if is_modified
                        && ui
                            .add_sized(
                                Vec2::splat(16.0),
                                egui::Button::new(
                                    RichText::new(icons::ARROW_COUNTER_CLOCKWISE)
                                        .size(10.5)
                                        .color(p.text_muted),
                                )
                                .frame(false),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("common.reset"))
                            .clicked()
                    {
                        *value = 0.0;
                    }
                    let val_str = if min >= 0.0 {
                        format!("{:.0}", *value)
                    } else if is_modified {
                        format!("{:+.0}", *value)
                    } else {
                        "0".to_owned()
                    };
                    ui.label(
                        RichText::new(val_str)
                            .size(11.0)
                            .monospace()
                            .color(if is_modified {
                                p.accent_amber
                            } else {
                                p.text_muted
                            }),
                    );
                });
            });
            ui.add_sized(
                Vec2::new(ui.available_width(), 18.0),
                egui::Slider::new(value, min..=max)
                    .show_value(false)
                    .step_by(1.0),
            );
            ui.add_space(4.0);
        };

        // 1) CAHAYA
        ui.label(
            RichText::new(tr("asset_ed.color.sec_light"))
                .size(10.5)
                .strong()
                .color(p.text_muted),
        );
        ui.add_space(4.0);
        slider_row(
            ui,
            &tr("asset_ed.color.exposure"),
            &mut self.color.exposure,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("opt.brightness"),
            &mut self.color.brightness,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("opt.contrast"),
            &mut self.color.contrast,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("asset_ed.color.highlights"),
            &mut self.color.highlights,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("asset_ed.color.shadows"),
            &mut self.color.shadows,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(6.0);

        // 2) WARNA
        ui.label(
            RichText::new(tr("asset_ed.color.sec_color"))
                .size(10.5)
                .strong()
                .color(p.text_muted),
        );
        ui.add_space(4.0);
        slider_row(
            ui,
            &tr("asset_ed.color.temperature"),
            &mut self.color.temperature,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("asset_ed.color.tint"),
            &mut self.color.tint,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("opt.saturation"),
            &mut self.color.saturation,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("asset_ed.color.vibrance"),
            &mut self.color.vibrance,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(6.0);

        // 3) DETAIL & OPTIK
        ui.label(
            RichText::new(tr("asset_ed.color.sec_detail"))
                .size(10.5)
                .strong()
                .color(p.text_muted),
        );
        ui.add_space(4.0);
        slider_row(
            ui,
            &tr("asset_ed.color.sharpness"),
            &mut self.color.sharpness,
            0.0,
            MAX_ADJUSTMENT,
        );
        slider_row(
            ui,
            &tr("asset_ed.color.vignette"),
            &mut self.color.vignette,
            MIN_ADJUSTMENT,
            MAX_ADJUSTMENT,
        );

        if self.color.has_manual_adjustments() {
            ui.add_space(6.0);
            if ui
                .add_sized(
                    Vec2::new(ui.available_width(), 24.0),
                    theme::bar_button(format!(
                        "{} {}",
                        icons::ARROW_COUNTER_CLOCKWISE,
                        tr("asset_ed.color.reset_manual")
                    )),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.color.reset_manual();
            }
        }
    }

    /// Merender kanvas pratinjau tengah (interaktif untuk Crop; zoom/pan & split-compare untuk Warna).
    /// Mengembalikan `true` jika pengguna klik ganda di dalam kotak crop untuk langsung Terapkan.
    fn show_preview_workspace(
        &mut self,
        ui: &mut egui::Ui,
        workspace_rect: Rect,
        orig_tex_id: Option<egui::TextureId>,
        edited_tex_id: Option<egui::TextureId>,
        orig_w_px: u32,
        orig_h_px: u32,
    ) -> bool {
        let p = theme::palette();
        let mut double_click_apply = false;

        let pad = 28.0_f32;
        let avail_w = (workspace_rect.width() - pad * 2.0).max(80.0);
        let avail_h = (workspace_rect.height() - pad * 2.0).max(80.0);

        match self.active_tab {
            AssetEditorTab::Crop => {
                let iw = orig_w_px as f32;
                let ih = orig_h_px as f32;
                let scale = (avail_w / iw).min(avail_h / ih);
                let img_rect = Rect::from_center_size(
                    workspace_rect.center(),
                    Vec2::new(iw * scale, ih * scale),
                );

                // Alokasi interaksi penuh di area workspace
                let resp = ui.interact(
                    workspace_rect,
                    ui.scope_id().with("asset_crop_canvas_interact"),
                    Sense::click_and_drag(),
                );

                let painter = ui.painter_at(workspace_rect);

                // Gambar foto penuh (dengan pratinjau warna yang sudah diatur)
                if let Some(tid) = edited_tex_id.or(orig_tex_id) {
                    painter.image(
                        tid,
                        img_rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                painter.rect_stroke(
                    img_rect,
                    0.0,
                    Stroke::new(1.0, p.border_strong),
                    StrokeKind::Outside,
                );

                let crop_rect_px = |c: CropRect| -> Rect {
                    Rect::from_min_max(
                        Pos2::new(
                            img_rect.min.x + c.x as f32 * img_rect.width(),
                            img_rect.min.y + c.y as f32 * img_rect.height(),
                        ),
                        Pos2::new(
                            img_rect.min.x + (c.x + c.width) as f32 * img_rect.width(),
                            img_rect.min.y + (c.y + c.height) as f32 * img_rect.height(),
                        ),
                    )
                };

                let mut cr = crop_rect_px(self.crop);

                let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
                let handle_hit_radius = 9.0_f32;
                let hovered_handle = pointer_pos.and_then(|pt| {
                    CropHandle::ALL
                        .into_iter()
                        .find(|h| h.pos_on(cr).distance(pt) <= handle_hit_radius)
                });

                if !self.pending_override_confirm {
                    if resp.drag_started()
                        && let Some(start_pos) = pointer_pos
                    {
                        self.drag_start_pos = start_pos;
                        self.drag_start_crop = self.crop;
                        if let Some(h) = hovered_handle {
                            self.drag_mode = CropDragMode::Handle(h);
                        } else if cr.contains(start_pos) {
                            self.drag_mode = CropDragMode::Move;
                        } else {
                            self.drag_mode = CropDragMode::None;
                        }
                    }

                    if resp.dragged()
                        && self.drag_mode != CropDragMode::None
                        && let Some(cur_pos) = pointer_pos
                    {
                        let dx_norm = f64::from(cur_pos.x - self.drag_start_pos.x)
                            / f64::from(img_rect.width().max(1.0));
                        let dy_norm = f64::from(cur_pos.y - self.drag_start_pos.y)
                            / f64::from(img_rect.height().max(1.0));
                        let locked = self.locked_aspect_ratio(orig_w_px, orig_h_px);
                        self.crop = compute_dragged_crop(
                            self.drag_start_crop,
                            self.drag_mode,
                            dx_norm,
                            dy_norm,
                            locked,
                            orig_w_px,
                            orig_h_px,
                        );
                        cr = crop_rect_px(self.crop);
                    }

                    if resp.drag_stopped() {
                        self.drag_mode = CropDragMode::None;
                        if self.preset == CropPreset::Free && !self.link_ratio {
                            let px_to_mm = 25.4 / 300.0;
                            self.custom_w_mm = (f64::from(orig_w_px) * self.crop.width * px_to_mm)
                                .clamp(5.0, 2000.0);
                            self.custom_h_mm = (f64::from(orig_h_px) * self.crop.height * px_to_mm)
                                .clamp(5.0, 2000.0);
                            self.landscape = self.custom_w_mm > self.custom_h_mm;
                        }
                    }

                    if resp.double_clicked() && pointer_pos.is_some_and(|pt| cr.contains(pt)) {
                        double_click_apply = true;
                    }

                    match self.drag_mode {
                        CropDragMode::Handle(h) => ui.ctx().set_cursor_icon(h.cursor()),
                        CropDragMode::Move => ui.ctx().set_cursor_icon(CursorIcon::Grabbing),
                        CropDragMode::None => {
                            if let Some(h) = hovered_handle {
                                ui.ctx().set_cursor_icon(h.cursor());
                            } else if pointer_pos.is_some_and(|pt| cr.contains(pt)) {
                                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                            }
                        }
                    }
                }

                // 4 persegi gelap (scrim) di luar kotak crop
                let scrim = Color32::from_black_alpha(155);
                painter.rect_filled(
                    Rect::from_min_max(img_rect.min, Pos2::new(img_rect.max.x, cr.min.y)),
                    0.0,
                    scrim,
                );
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(img_rect.min.x, cr.max.y), img_rect.max),
                    0.0,
                    scrim,
                );
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(img_rect.min.x, cr.min.y),
                        Pos2::new(cr.min.x, cr.max.y),
                    ),
                    0.0,
                    scrim,
                );
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(cr.max.x, cr.min.y),
                        Pos2::new(img_rect.max.x, cr.max.y),
                    ),
                    0.0,
                    scrim,
                );

                // Garis Rule of Thirds
                let grid_stroke = Stroke::new(1.0, Color32::from_white_alpha(115));
                for step in [1.0 / 3.0_f32, 2.0 / 3.0_f32] {
                    let gx = cr.min.x + cr.width() * step;
                    let gy = cr.min.y + cr.height() * step;
                    painter.line_segment(
                        [Pos2::new(gx, cr.min.y), Pos2::new(gx, cr.max.y)],
                        grid_stroke,
                    );
                    painter.line_segment(
                        [Pos2::new(cr.min.x, gy), Pos2::new(cr.max.x, gy)],
                        grid_stroke,
                    );
                }

                painter.rect_stroke(
                    cr,
                    0.0,
                    Stroke::new(2.0, Color32::from_black_alpha(150)),
                    StrokeKind::Outside,
                );
                painter.rect_stroke(
                    cr,
                    0.0,
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Inside,
                );

                for handle in CropHandle::ALL {
                    let center = handle.pos_on(cr);
                    let is_hot = hovered_handle == Some(handle)
                        || self.drag_mode == CropDragMode::Handle(handle);
                    let sz = if is_hot { 10.0 } else { 8.0 };
                    let h_rect = Rect::from_center_size(center, Vec2::splat(sz));
                    painter.rect_filled(
                        h_rect,
                        CornerRadius::same(2),
                        if is_hot {
                            p.accent_amber
                        } else {
                            Color32::WHITE
                        },
                    );
                    painter.rect_stroke(
                        h_rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0, Color32::from_rgb(28, 28, 28)),
                        StrokeKind::Outside,
                    );
                }
            }
            AssetEditorTab::Color => {
                // Tampilkan bagian hasil crop dengan dukungan Fit / Zoom / Pan / Split Compare
                let c = self.crop.clamped();
                let cw = (orig_w_px as f32 * c.width as f32).max(1.0);
                let ch = (orig_h_px as f32 * c.height as f32).max(1.0);
                let fit_scale = (avail_w / cw).min(avail_h / ch);

                if self.color_zoom_fit {
                    self.color_zoom = fit_scale.clamp(0.1, 4.0);
                    self.color_pan = Vec2::ZERO;
                }

                let resp = ui.interact(
                    workspace_rect,
                    ui.scope_id().with("asset_color_canvas_interact"),
                    Sense::click_and_drag(),
                );

                // Zoom halus dengan roda mouse
                if resp.hovered() && !self.pending_override_confirm {
                    let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll_y.abs() > 0.5 {
                        self.color_zoom_fit = false;
                        let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                        self.color_zoom = (self.color_zoom * factor).clamp(0.2, 4.0);
                    }
                }

                let draw_w = cw * self.color_zoom;
                let draw_h = ch * self.color_zoom;
                let img_rect = Rect::from_center_size(
                    workspace_rect.center() + self.color_pan,
                    Vec2::new(draw_w, draw_h),
                );

                let uv_full = Rect::from_min_max(
                    Pos2::new(c.x as f32, c.y as f32),
                    Pos2::new((c.x + c.width) as f32, (c.y + c.height) as f32),
                );

                // Interaksi Split Curtain vs Pan
                let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
                let split_x = img_rect.min.x + img_rect.width() * self.split_ratio;
                let near_split = self.split_compare
                    && pointer_pos.is_some_and(|pt| {
                        (pt.x - split_x).abs() <= 14.0
                            && pt.y >= img_rect.min.y - 8.0
                            && pt.y <= img_rect.max.y + 8.0
                    });

                if !self.pending_override_confirm {
                    if resp.drag_started() && near_split {
                        self.dragging_split = true;
                    }
                    if resp.dragged() {
                        if self.dragging_split {
                            if let Some(pt) = pointer_pos {
                                self.split_ratio = ((pt.x - img_rect.min.x)
                                    / img_rect.width().max(1.0))
                                .clamp(0.04, 0.96);
                            }
                        } else if self.hand_pan_mode || !self.color_zoom_fit {
                            self.color_pan += resp.drag_delta();
                        }
                    }
                    if resp.drag_stopped() {
                        self.dragging_split = false;
                    }
                    if resp.double_clicked() && !near_split {
                        self.color_zoom_fit = true;
                        self.color_pan = Vec2::ZERO;
                    }

                    if self.dragging_split || near_split {
                        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                    } else if (self.hand_pan_mode || !self.color_zoom_fit) && resp.hovered() {
                        ui.ctx().set_cursor_icon(if resp.dragged() {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        });
                    }
                }

                let painter = ui.painter_at(workspace_rect);

                if self.split_compare {
                    // Kiri = Asli (Before), Kanan = Diedit (After)
                    let split_x = img_rect.min.x + img_rect.width() * self.split_ratio;
                    let left_img_rect =
                        Rect::from_min_max(img_rect.min, Pos2::new(split_x, img_rect.max.y));
                    let right_img_rect =
                        Rect::from_min_max(Pos2::new(split_x, img_rect.min.y), img_rect.max);
                    let uv_mid_x = uv_full.min.x + uv_full.width() * self.split_ratio;
                    let uv_left =
                        Rect::from_min_max(uv_full.min, Pos2::new(uv_mid_x, uv_full.max.y));
                    let uv_right =
                        Rect::from_min_max(Pos2::new(uv_mid_x, uv_full.min.y), uv_full.max);

                    if let Some(tid) = orig_tex_id {
                        painter.image(tid, left_img_rect, uv_left, Color32::WHITE);
                    }
                    if let Some(tid) = edited_tex_id.or(orig_tex_id) {
                        painter.image(tid, right_img_rect, uv_right, Color32::WHITE);
                    }

                    // Garis pemisah tirai + pegangan bulat netral di tengah
                    painter.line_segment(
                        [
                            Pos2::new(split_x, img_rect.min.y),
                            Pos2::new(split_x, img_rect.max.y),
                        ],
                        Stroke::new(2.0, Color32::from_black_alpha(140)),
                    );
                    painter.line_segment(
                        [
                            Pos2::new(split_x, img_rect.min.y),
                            Pos2::new(split_x, img_rect.max.y),
                        ],
                        Stroke::new(1.5, Color32::WHITE),
                    );
                    let grip_center = Pos2::new(split_x, img_rect.center().y);
                    painter.circle_filled(grip_center, 12.0, p.bg_card);
                    painter.circle_stroke(
                        grip_center,
                        12.0,
                        Stroke::new(
                            1.5,
                            if self.dragging_split || near_split {
                                p.accent_amber
                            } else {
                                p.border_strong
                            },
                        ),
                    );
                    painter.text(
                        grip_center,
                        Align2::CENTER_CENTER,
                        icons::ARROWS_LEFT_RIGHT,
                        FontId::proportional(12.0),
                        p.text_primary,
                    );

                    // Tag pojok netral: ASLI | HASIL
                    let draw_tag = |pos: Pos2, label: &str| {
                        let r = Rect::from_min_size(pos, Vec2::new(66.0, 20.0));
                        painter.rect_filled(
                            r,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            p.bg_card,
                        );
                        painter.rect_stroke(
                            r,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            Stroke::new(1.0, p.border_strong),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(10.0),
                            p.text_primary,
                        );
                    };
                    draw_tag(
                        Pos2::new(img_rect.min.x + 8.0, img_rect.min.y + 8.0),
                        &tr("asset_ed.color.before_badge"),
                    );
                    draw_tag(
                        Pos2::new(img_rect.max.x - 74.0, img_rect.min.y + 8.0),
                        &tr("asset_ed.color.after_badge"),
                    );
                } else {
                    let active_tex = if self.before_preview {
                        orig_tex_id
                    } else {
                        edited_tex_id.or(orig_tex_id)
                    };
                    if let Some(tid) = active_tex {
                        painter.image(tid, img_rect, uv_full, Color32::WHITE);
                    }

                    if self.before_preview {
                        let badge_rect = Rect::from_min_size(
                            Pos2::new(img_rect.min.x + 8.0, img_rect.min.y + 8.0),
                            Vec2::new(72.0, 22.0),
                        );
                        painter.rect_filled(
                            badge_rect,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            p.bg_card,
                        );
                        painter.rect_stroke(
                            badge_rect,
                            CornerRadius::same(theme::CONTROL_RADIUS),
                            Stroke::new(1.0, p.border_strong),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            badge_rect.center(),
                            Align2::CENTER_CENTER,
                            tr("asset_ed.color.before_badge"),
                            FontId::proportional(10.5),
                            p.text_primary,
                        );
                    }
                }

                painter.rect_stroke(
                    img_rect,
                    0.0,
                    Stroke::new(1.0, p.border_strong),
                    StrokeKind::Outside,
                );
            }
        }

        double_click_apply
    }

    /// Popup konfirmasi kecil & bersih saat foto aset sudah terpakai di kanvas (`used_count > 0`).
    fn show_override_confirm_modal(
        &mut self,
        ctx: &egui::Context,
        asset_id: ImageAssetId,
        asset_name: &str,
        used_count: usize,
    ) -> AssetEditorResult {
        let modal_action = detect_modal_action(ctx);
        let mut choice: Option<Option<bool>> = None;

        if matches!(modal_action, Some(ShortcutAction::Cancel)) {
            self.pending_override_confirm = false;
            return AssetEditorResult::None;
        }
        if matches!(modal_action, Some(ShortcutAction::Confirm)) {
            choice = Some(Some(true));
        }

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("asset_override_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            });

        let p = theme::palette();
        let title = format!(
            "{}  {}",
            icons::ARROWS_CLOCKWISE,
            tr("asset_ed.override.title")
        );
        let mut open = true;
        let mut close_clicked = false;

        egui::Window::new(&title)
            .id(egui::Id::unique("asset_override_confirm_modal"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(theme::dialog_window_frame())
            .fixed_size([450.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                if theme::dialog_header_bar(ui, &title, true) {
                    close_clicked = true;
                }

                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(420.0);

                    ui.label(
                        RichText::new(format!(
                            "\"{asset_name}\" {} {used_count} {}",
                            tr("asset_ed.override.body_pre"),
                            tr("asset_ed.override.body_post")
                        ))
                        .size(12.5)
                        .strong()
                        .color(p.text_primary),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr("asset_ed.override.hint"))
                            .size(11.5)
                            .color(p.text_secondary),
                    );

                    ui.add_space(16.0);

                    ui.horizontal(|ui| {
                        if ui
                            .add(theme::cancel_button(tr("common.cancel")))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            choice = Some(None);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;

                            if ui
                                .add(theme::confirm_button(format!(
                                    "{} {} ({used_count})",
                                    icons::CHECK,
                                    tr("asset_ed.override.update_all")
                                )))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                choice = Some(Some(true));
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(tr("asset_ed.override.panel_only"))
                                            .color(p.text_primary),
                                    )
                                    .fill(p.bg_control)
                                    .stroke(Stroke::new(1.0, p.border_strong))
                                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                    .min_size(Vec2::new(126.0, theme::DIALOG_BTN_HEIGHT)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                choice = Some(Some(false));
                            }
                        });
                    });
                });
            });

        if close_clicked || !open {
            self.pending_override_confirm = false;
            return AssetEditorResult::None;
        }

        match choice {
            Some(Some(apply_to_canvas)) => {
                let res = AssetEditorResult::Applied {
                    asset_id,
                    crop: self.crop.clamped(),
                    color: self.color.clamped(),
                    apply_to_canvas,
                };
                self.close();
                res
            }
            Some(None) => {
                self.pending_override_confirm = false;
                AssetEditorResult::None
            }
            None => AssetEditorResult::None,
        }
    }
}

/// Membuat thumbnail mini cover-crop (`dst_w × dst_h`) dari buffer preview RGBA8 untuk kartu efek.
fn build_cover_thumbnail_rgba(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> (u32, u32, Vec<u8>) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let dw = dst_w.max(1);
    let dh = dst_h.max(1);
    let mut out = vec![0_u8; (dw as usize) * (dh as usize) * 4];
    if src.len() < (sw as usize) * (sh as usize) * 4 {
        return (dw, dh, out);
    }

    let src_aspect = sw as f32 / sh as f32;
    let dst_aspect = dw as f32 / dh as f32;
    let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > dst_aspect {
        let cw = sh as f32 * dst_aspect;
        ((sw as f32 - cw) * 0.5, 0.0, cw, sh as f32)
    } else {
        let ch = sw as f32 / dst_aspect;
        (0.0, (sh as f32 - ch) * 0.5, sw as f32, ch)
    };

    for y in 0..dh {
        let sy =
            (crop_y + ((y as f32 + 0.5) / dh as f32) * crop_h).clamp(0.0, (sh - 1) as f32) as usize;
        for x in 0..dw {
            let sx = (crop_x + ((x as f32 + 0.5) / dw as f32) * crop_w).clamp(0.0, (sw - 1) as f32)
                as usize;
            let si = (sy * sw as usize + sx) * 4;
            let di = (y as usize * dw as usize + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    (dw, dh, out)
}

/// Menghitung `CropRect` baru saat pengguna menyeret isi kotak atau salah satu dari 8 pegangan.
fn compute_dragged_crop(
    start: CropRect,
    mode: CropDragMode,
    dx: f64,
    dy: f64,
    locked_aspect: Option<f64>,
    orig_w_px: u32,
    orig_h_px: u32,
) -> CropRect {
    let orig_aspect = f64::from(orig_w_px.max(1)) / f64::from(orig_h_px.max(1));
    let norm_ratio = locked_aspect.map(|a| (a / orig_aspect).max(1e-4));

    match mode {
        CropDragMode::None => start,
        CropDragMode::Move => CropRect {
            x: (start.x + dx).clamp(0.0, (1.0 - start.width).max(0.0)),
            y: (start.y + dy).clamp(0.0, (1.0 - start.height).max(0.0)),
            width: start.width,
            height: start.height,
        },
        CropDragMode::Handle(handle) => {
            let mut l = start.x;
            let mut t = start.y;
            let mut r = start.x + start.width;
            let mut b = start.y + start.height;

            if let Some(nr) = norm_ratio {
                match handle {
                    CropHandle::TopLeft => {
                        let max_w = r.min(b * nr);
                        let raw_w = (r - (l + dx)).max(MIN_CROP_NORM);
                        let raw_h = (b - (t + dy)).max(MIN_CROP_NORM);
                        let mut w =
                            if (raw_w - start.width).abs() >= (raw_h * nr - start.width).abs() {
                                raw_w
                            } else {
                                raw_h * nr
                            };
                        w = w.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM * nr),
                            max_w.max(MIN_CROP_NORM),
                        );
                        let h = (w / nr).clamp(MIN_CROP_NORM, b.max(MIN_CROP_NORM));
                        l = r - h * nr;
                        t = b - h;
                    }
                    CropHandle::TopRight => {
                        let max_w = (1.0 - l).min(b * nr);
                        let raw_w = ((r + dx) - l).max(MIN_CROP_NORM);
                        let raw_h = (b - (t + dy)).max(MIN_CROP_NORM);
                        let mut w =
                            if (raw_w - start.width).abs() >= (raw_h * nr - start.width).abs() {
                                raw_w
                            } else {
                                raw_h * nr
                            };
                        w = w.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM * nr),
                            max_w.max(MIN_CROP_NORM),
                        );
                        let h = (w / nr).clamp(MIN_CROP_NORM, b.max(MIN_CROP_NORM));
                        r = l + h * nr;
                        t = b - h;
                    }
                    CropHandle::BottomRight => {
                        let max_w = (1.0 - l).min((1.0 - t) * nr);
                        let raw_w = ((r + dx) - l).max(MIN_CROP_NORM);
                        let raw_h = ((b + dy) - t).max(MIN_CROP_NORM);
                        let mut w =
                            if (raw_w - start.width).abs() >= (raw_h * nr - start.width).abs() {
                                raw_w
                            } else {
                                raw_h * nr
                            };
                        w = w.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM * nr),
                            max_w.max(MIN_CROP_NORM),
                        );
                        let h = (w / nr).clamp(MIN_CROP_NORM, (1.0 - t).max(MIN_CROP_NORM));
                        r = l + h * nr;
                        b = t + h;
                    }
                    CropHandle::BottomLeft => {
                        let max_w = r.min((1.0 - t) * nr);
                        let raw_w = (r - (l + dx)).max(MIN_CROP_NORM);
                        let raw_h = ((b + dy) - t).max(MIN_CROP_NORM);
                        let mut w =
                            if (raw_w - start.width).abs() >= (raw_h * nr - start.width).abs() {
                                raw_w
                            } else {
                                raw_h * nr
                            };
                        w = w.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM * nr),
                            max_w.max(MIN_CROP_NORM),
                        );
                        let h = (w / nr).clamp(MIN_CROP_NORM, (1.0 - t).max(MIN_CROP_NORM));
                        l = r - h * nr;
                        b = t + h;
                    }
                    CropHandle::Left | CropHandle::Right => {
                        let cy = (t + b) * 0.5;
                        let max_h = (cy.min(1.0 - cy) * 2.0).max(MIN_CROP_NORM);
                        let max_w_edge = if handle == CropHandle::Left {
                            r
                        } else {
                            1.0 - l
                        };
                        let max_w = max_w_edge.min(max_h * nr);
                        let raw_w = if handle == CropHandle::Left {
                            r - (l + dx)
                        } else {
                            (r + dx) - l
                        };
                        let w = raw_w.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM * nr),
                            max_w.max(MIN_CROP_NORM),
                        );
                        let h = (w / nr).clamp(MIN_CROP_NORM, max_h);
                        if handle == CropHandle::Left {
                            l = r - h * nr;
                        } else {
                            r = l + h * nr;
                        }
                        t = (cy - h * 0.5).clamp(0.0, (1.0 - h).max(0.0));
                        b = t + h;
                    }
                    CropHandle::Top | CropHandle::Bottom => {
                        let cx = (l + r) * 0.5;
                        let max_w = (cx.min(1.0 - cx) * 2.0).max(MIN_CROP_NORM);
                        let max_h_edge = if handle == CropHandle::Top {
                            b
                        } else {
                            1.0 - t
                        };
                        let max_h = max_h_edge.min(max_w / nr);
                        let raw_h = if handle == CropHandle::Top {
                            b - (t + dy)
                        } else {
                            (b + dy) - t
                        };
                        let h = raw_h.clamp(
                            MIN_CROP_NORM.max(MIN_CROP_NORM / nr),
                            max_h.max(MIN_CROP_NORM),
                        );
                        let w = (h * nr).clamp(MIN_CROP_NORM, max_w);
                        if handle == CropHandle::Top {
                            t = b - w / nr;
                        } else {
                            b = t + w / nr;
                        }
                        l = (cx - w * 0.5).clamp(0.0, (1.0 - w).max(0.0));
                        r = l + w;
                    }
                }
            } else {
                match handle {
                    CropHandle::TopLeft => {
                        l = (l + dx).clamp(0.0, r - MIN_CROP_NORM);
                        t = (t + dy).clamp(0.0, b - MIN_CROP_NORM);
                    }
                    CropHandle::Top => {
                        t = (t + dy).clamp(0.0, b - MIN_CROP_NORM);
                    }
                    CropHandle::TopRight => {
                        r = (r + dx).clamp(l + MIN_CROP_NORM, 1.0);
                        t = (t + dy).clamp(0.0, b - MIN_CROP_NORM);
                    }
                    CropHandle::Right => {
                        r = (r + dx).clamp(l + MIN_CROP_NORM, 1.0);
                    }
                    CropHandle::BottomRight => {
                        r = (r + dx).clamp(l + MIN_CROP_NORM, 1.0);
                        b = (b + dy).clamp(t + MIN_CROP_NORM, 1.0);
                    }
                    CropHandle::Bottom => {
                        b = (b + dy).clamp(t + MIN_CROP_NORM, 1.0);
                    }
                    CropHandle::BottomLeft => {
                        l = (l + dx).clamp(0.0, r - MIN_CROP_NORM);
                        b = (b + dy).clamp(t + MIN_CROP_NORM, 1.0);
                    }
                    CropHandle::Left => {
                        l = (l + dx).clamp(0.0, r - MIN_CROP_NORM);
                    }
                }
            }

            CropRect {
                x: l,
                y: t,
                width: r - l,
                height: b - t,
            }
            .clamped()
        }
    }
}
