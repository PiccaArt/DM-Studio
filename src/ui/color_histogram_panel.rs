//! Panel modular **Color, Swatches & Histogram** di sisi kanan atas (di atas *Layers*).
//! Menyediakan:
//! - Tab **Color**: kotak warna Foreground/Background bertumpuk, 3 slider gradien dinamis R/G/B
//!   dengan penunjuk segitiga + input angka, dan pita spektrum pelangi cepat (+ Putih/Hitam).
//! - Tab **Swatches**: palet warna cepat siap pakai (termasuk warna latar Pas Foto & cetak studio).
//! - Tab **Histogram**: grafik histogram 256-level real-time (`Colors`, `RGB`, `Red`, `Green`,
//!   `Blue`, `Luminosity`) dengan cache pintar agar ringan dan tetap responsif saat edit warna.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::{
    ColorCacheKey, ImageHistogram, apply_color_adjustments_rgba_sized, compute_histogram_rgba,
    hsv_to_rgb, rgb_to_hex,
};
use crate::core::document::{Document, Layer, LayerId};
use crate::core::i18n::tr;
use crate::core::image_asset::ImageAssetId;
use crate::ui::canvas::{ColorSessionState, effective_layer_color};
use crate::ui::theme;

/// Tab aktif di dalam panel **Color & Histogram**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorHistogramTab {
    #[default]
    Color,
    Swatches,
    Histogram,
}

/// Pilihan kanal tampilan pada tab **Histogram**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistogramChannel {
    #[default]
    Colors,
    Rgb,
    Red,
    Green,
    Blue,
    Luminosity,
}

impl HistogramChannel {
    pub const ALL: [Self; 6] = [
        Self::Colors,
        Self::Rgb,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Luminosity,
    ];

    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Colors => tr("panel.hist.ch.colors"),
            Self::Rgb => "RGB".to_owned(),
            Self::Red => tr("panel.hist.ch.red"),
            Self::Green => tr("panel.hist.ch.green"),
            Self::Blue => tr("panel.hist.ch.blue"),
            Self::Luminosity => tr("panel.hist.ch.luminosity"),
        }
    }
}

/// Sumber foto yang dianalisis oleh tab **Histogram**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistogramSource {
    #[default]
    SelectedLayer,
    AllPhotoLayers,
}

impl HistogramSource {
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::SelectedLayer => tr("panel.hist.source_selected"),
            Self::AllPhotoLayers => tr("panel.hist.source_all"),
        }
    }
}

/// Kunci cache histogram agar tidak dihitung ulang tiap frame jika foto & warnanya belum berubah.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HistogramCacheKey {
    source: HistogramSource,
    entries: Vec<(ImageAssetId, ColorCacheKey)>,
}

/// Aksi keluar dari panel **Color & Histogram** ke `DmStudioApp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorHistogramEvent {
    None,
    /// Warna utama (Foreground) diubah lewat slider RGB, spektrum, swap, atau swatches.
    ColorChanged([u8; 4]),
    /// Pengguna mengklik kotak warna utama untuk membuka dialog Color Picker 4-mode penuh.
    OpenFullColorPicker([u8; 4]),
}

/// State persisten untuk panel **Color, Swatches & Histogram**.
#[derive(Debug, Clone)]
pub struct ColorHistogramPanelState {
    pub active_tab: ColorHistogramTab,
    pub foreground: [u8; 4],
    pub background: [u8; 4],
    pub channel: HistogramChannel,
    pub source: HistogramSource,
    cached_key: Option<HistogramCacheKey>,
    cached_histogram: ImageHistogram,
    cached_source_name: String,
}

impl Default for ColorHistogramPanelState {
    fn default() -> Self {
        Self {
            active_tab: ColorHistogramTab::Color,
            foreground: [25, 25, 30, 255],
            background: [255, 255, 255, 255],
            channel: HistogramChannel::Colors,
            source: HistogramSource::SelectedLayer,
            cached_key: None,
            cached_histogram: ImageHistogram::empty(),
            cached_source_name: String::new(),
        }
    }
}

impl ColorHistogramPanelState {
    /// Menyinkronkan warna Foreground dari luar (misal dari Color Picker 4-mode atau Bar Teks).
    pub fn set_foreground(&mut self, rgba: [u8; 4]) {
        self.foreground = rgba;
    }

    /// Memaksa hitung ulang cache histogram pada frame berikutnya (saat klik tombol Refresh).
    pub fn invalidate_histogram_cache(&mut self) {
        self.cached_key = None;
    }

    /// Merender isi panel modular **Color | Swatches | Histogram**.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: Option<&Document>,
        selected_layers: &[LayerId],
        color_session: Option<&ColorSessionState>,
    ) -> ColorHistogramEvent {
        let mut event = ColorHistogramEvent::None;
        let avail_w = ui.available_width();

        // =====================================================================
        // 1. TAB HEADER RINGKAS (Color | Swatches | Histogram)
        // =====================================================================
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = Vec2::new(2.0, 2.0);
            let tabs = [
                (ColorHistogramTab::Color, tr("panel.color.tab_color")),
                (ColorHistogramTab::Swatches, tr("panel.color.tab_swatches")),
                (
                    ColorHistogramTab::Histogram,
                    tr("panel.color.tab_histogram"),
                ),
            ];
            let tab_w = ((avail_w - 8.0) / 3.0).floor().max(40.0);
            let font_sz = if tab_w < 60.0 { 10.0 } else { 11.0 };
            for (tab, label) in tabs {
                let active = self.active_tab == tab;
                let fill = if active {
                    theme::accent_amber_fill()
                } else {
                    theme::bg_input()
                };
                let stroke = if active {
                    Stroke::new(1.0, theme::accent_amber_border())
                } else {
                    Stroke::new(1.0, theme::border_subtle())
                };
                let text_col = if active {
                    theme::accent_amber()
                } else {
                    theme::text_secondary()
                };
                let resp = ui.add_sized(
                    Vec2::new(tab_w, 22.0),
                    egui::Button::new(RichText::new(label).size(font_sz).strong().color(text_col))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(5)),
                );
                if resp.clicked() {
                    self.active_tab = tab;
                }
            }
        });

        ui.add_space(6.0);

        // =====================================================================
        // 2. ISI TAB AKTIF
        // =====================================================================
        match self.active_tab {
            ColorHistogramTab::Color => {
                event = self.show_color_tab(ui, avail_w);
            }
            ColorHistogramTab::Swatches => {
                event = self.show_swatches_tab(ui, avail_w);
            }
            ColorHistogramTab::Histogram => {
                self.show_histogram_tab(ui, avail_w, document, selected_layers, color_session);
            }
        }

        event
    }

    /// Tab **Color**: kotak Foreground/Background + 3 slider gradien R/G/B + pita spektrum pelangi.
    fn show_color_tab(&mut self, ui: &mut egui::Ui, avail_w: f32) -> ColorHistogramEvent {
        let mut event = ColorHistogramEvent::None;
        let mut color_dirty = false;

        const SWATCH_COL_W: f32 = 42.0;
        const COL_GAP: f32 = 8.0;
        // Kunci lebar kolom slider tepat terhadap `avail_w` agar tidak pernah mendorong sidebar melebar!
        let sliders_col_w = (avail_w - SWATCH_COL_W - COL_GAP).max(96.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COL_GAP;

            // --- Kiri: Kotak Warna Ganda (Foreground & Background) + Tombol Tukar ---
            let swatch_box_size = Vec2::new(SWATCH_COL_W, 56.0);
            let (swatch_area, _) = ui.allocate_exact_size(swatch_box_size, Sense::hover());

            let bg_rect = Rect::from_min_size(
                swatch_area.min + Vec2::new(15.0, 17.0),
                Vec2::new(24.0, 24.0),
            );
            let fg_rect =
                Rect::from_min_size(swatch_area.min + Vec2::new(1.0, 2.0), Vec2::new(25.0, 25.0));

            let bg_col =
                Color32::from_rgb(self.background[0], self.background[1], self.background[2]);
            let fg_col =
                Color32::from_rgb(self.foreground[0], self.foreground[1], self.foreground[2]);

            // Gambar Background (belakang) lalu Foreground (depan) dengan bingkai putih+gelap kontras
            let p = ui.painter();
            p.rect_filled(bg_rect, 3.0, bg_col);
            p.rect_stroke(
                bg_rect,
                3.0,
                Stroke::new(1.0, theme::border_strong()),
                egui::StrokeKind::Inside,
            );

            p.rect_filled(fg_rect.expand(1.5), 4.0, Color32::WHITE);
            p.rect_filled(fg_rect, 3.0, fg_col);
            p.rect_stroke(
                fg_rect,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(20, 22, 26)),
                egui::StrokeKind::Inside,
            );

            // Tombol mini tukar warna (⇄) di pojok kanan-atas kotak ganda
            let swap_rect = Rect::from_min_size(
                swatch_area.min + Vec2::new(28.0, 0.0),
                Vec2::new(14.0, 14.0),
            );
            let swap_resp = ui
                .interact(
                    swap_rect,
                    ui.scope_id().with("color_panel_swap_fg_bg"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("panel.color.swap_tip"));
            p.text(
                swap_rect.center(),
                Align2::CENTER_CENTER,
                icons::ARROWS_LEFT_RIGHT,
                FontId::proportional(11.0),
                if swap_resp.hovered() {
                    theme::accent_amber()
                } else {
                    theme::text_secondary()
                },
            );
            if swap_resp.clicked() {
                std::mem::swap(&mut self.foreground, &mut self.background);
                color_dirty = true;
            }

            // Interaksi klik kotak Background -> tukar jadi warna aktif
            let bg_resp = ui
                .interact(
                    bg_rect,
                    ui.scope_id().with("color_panel_bg_swatch"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("panel.color.bg_tip"));
            if bg_resp.clicked() {
                std::mem::swap(&mut self.foreground, &mut self.background);
                color_dirty = true;
            }

            // Interaksi klik kotak Foreground -> buka Color Picker 4-mode penuh
            let fg_resp = ui
                .interact(
                    fg_rect,
                    ui.scope_id().with("color_panel_fg_swatch"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("panel.color.fg_tip"));
            if fg_resp.clicked() {
                event = ColorHistogramEvent::OpenFullColorPicker(self.foreground);
            }

            // Kode HEX kecil tepat di bawah kotak ganda
            let hex_text = format!(
                "#{}",
                rgb_to_hex(self.foreground[0], self.foreground[1], self.foreground[2])
            );
            p.text(
                Pos2::new(swatch_area.center().x, swatch_area.max.y - 4.0),
                Align2::CENTER_CENTER,
                hex_text,
                FontId::monospace(8.5),
                theme::text_muted(),
            );

            // --- Kanan: 3 Slider Gradien Dinamis R / G / B + Angka 0..255 (sejajar lurus!) ---
            ui.allocate_ui_with_layout(
                Vec2::new(sliders_col_w, 66.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let r = self.foreground[0];
                    let g = self.foreground[1];
                    let b = self.foreground[2];

                    if draw_rgb_gradient_slider(
                        ui,
                        sliders_col_w,
                        "R",
                        &mut self.foreground[0],
                        Color32::from_rgb(0, g, b),
                        Color32::from_rgb(255, g, b),
                        "rgb_slider_r",
                    ) {
                        color_dirty = true;
                    }
                    if draw_rgb_gradient_slider(
                        ui,
                        sliders_col_w,
                        "G",
                        &mut self.foreground[1],
                        Color32::from_rgb(r, 0, b),
                        Color32::from_rgb(r, 255, b),
                        "rgb_slider_g",
                    ) {
                        color_dirty = true;
                    }
                    if draw_rgb_gradient_slider(
                        ui,
                        sliders_col_w,
                        "B",
                        &mut self.foreground[2],
                        Color32::from_rgb(r, g, 0),
                        Color32::from_rgb(r, g, 255),
                        "rgb_slider_b",
                    ) {
                        color_dirty = true;
                    }
                },
            );
        });

        ui.add_space(6.0);

        // --- Bawah: Pita Spektrum Pelangi Horizontal + Kotak Cepat Putih/Hitam ---
        if draw_spectrum_ramp_bar(ui, avail_w, &mut self.foreground) {
            color_dirty = true;
        }

        if color_dirty && matches!(event, ColorHistogramEvent::None) {
            event = ColorHistogramEvent::ColorChanged(self.foreground);
        }

        event
    }

    /// Tab **Swatches**: palet warna cepat studio & cetak foto (Pas Foto + Netral + Warna Utama).
    fn show_swatches_tab(&mut self, ui: &mut egui::Ui, avail_w: f32) -> ColorHistogramEvent {
        let mut event = ColorHistogramEvent::None;

        // 24 warna kurasi studio cetak: Pas Foto (Merah/Biru/Putih), Netral, & Warna Utama
        const STUDIO_SWATCHES: &[([u8; 3], &str)] = &[
            ([215, 25, 32], "Merah Pas Foto"),
            ([0, 96, 198], "Biru Pas Foto"),
            ([255, 255, 255], "Putih"),
            ([210, 214, 222], "Abu Muda"),
            ([128, 134, 145], "Abu Sedang"),
            ([42, 45, 52], "Arang"),
            ([15, 16, 20], "Hitam Pekat"),
            ([238, 66, 68], "Merah Cerah"),
            ([245, 130, 32], "Oranye"),
            ([250, 204, 21], "Kuning Emas"),
            ([132, 204, 22], "Hijau Limau"),
            ([22, 163, 74], "Hijau Studio"),
            ([20, 184, 166], "Teal"),
            ([6, 182, 212], "Cyan"),
            ([59, 130, 246], "Biru Langit"),
            ([37, 99, 235], "Biru Royal"),
            ([99, 102, 241], "Indigo"),
            ([147, 51, 234], "Ungu"),
            ([219, 39, 119], "Magenta"),
            ([244, 63, 94], "Rose"),
            ([180, 83, 9], "Amber Gelap"),
            ([120, 53, 15], "Cokelat"),
            ([253, 224, 184], "Krem Hangat"),
            ([191, 219, 254], "Biru Pastel"),
        ];

        let cols: usize = 8;
        let gap = 4.0;
        let cell = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
            .floor()
            .clamp(14.0, 28.0);

        for row in STUDIO_SWATCHES.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(rgb, tip) in row {
                    let is_active = self.foreground[0] == rgb[0]
                        && self.foreground[1] == rgb[1]
                        && self.foreground[2] == rgb[2];
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    ui.painter().rect_filled(rect, 4.0, col);
                    let border = if is_active {
                        Stroke::new(2.0, theme::accent_amber())
                    } else if resp.hovered() {
                        Stroke::new(1.5, Color32::WHITE)
                    } else {
                        Stroke::new(1.0, theme::border_strong())
                    };
                    ui.painter()
                        .rect_stroke(rect, 4.0, border, egui::StrokeKind::Inside);

                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{tip} (#{})", rgb_to_hex(rgb[0], rgb[1], rgb[2])));
                    if resp.clicked() {
                        self.foreground = [rgb[0], rgb[1], rgb[2], 255];
                        event = ColorHistogramEvent::ColorChanged(self.foreground);
                    }
                }
            });
            ui.add_space(gap);
        }

        event
    }

    /// Tab **Histogram**: dropdown Channel + tombol Refresh + grafik 256-level + dropdown Source.
    fn show_histogram_tab(
        &mut self,
        ui: &mut egui::Ui,
        avail_w: f32,
        document: Option<&Document>,
        selected_layers: &[LayerId],
        color_session: Option<&ColorSessionState>,
    ) {
        self.ensure_histogram_fresh(document, selected_layers, color_session);

        // --- Baris Kontrol Atas: Channel dropdown + Tombol Refresh (↻) ---
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
            ui.label(
                RichText::new(tr("panel.hist.channel"))
                    .size(11.0)
                    .color(theme::text_secondary()),
            );

            let combo_w = (avail_w - 84.0).clamp(64.0, 150.0);
            egui::ComboBox::from_id_salt("histogram_channel_combo")
                .width(combo_w)
                .selected_text(RichText::new(self.channel.label()).size(11.0))
                .show_ui(ui, |ui| {
                    for ch in HistogramChannel::ALL {
                        ui.selectable_value(
                            &mut self.channel,
                            ch,
                            RichText::new(ch.label()).size(11.5),
                        );
                    }
                });

            let refresh_resp = ui
                .add_sized(
                    Vec2::new(22.0, 22.0),
                    egui::Button::new(
                        RichText::new(icons::ARROWS_CLOCKWISE)
                            .size(13.0)
                            .color(theme::text_primary()),
                    )
                    .fill(theme::bg_control())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(5)),
                )
                .on_hover_text(tr("panel.hist.refresh_tip"));
            if refresh_resp.clicked() {
                self.invalidate_histogram_cache();
                self.ensure_histogram_fresh(document, selected_layers, color_session);
            }
        });

        ui.add_space(5.0);

        // --- Grafik Histogram 256-level ---
        let plot_h = (ui.available_height() - 28.0).clamp(68.0, 125.0);
        let (plot_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, plot_h), Sense::hover());

        draw_histogram_plot(
            ui.painter(),
            plot_rect,
            &self.cached_histogram,
            self.channel,
        );

        ui.add_space(5.0);

        // --- Baris Bawah: Pemilih Source + Ringkasan Mean / Pixels ---
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
            let src_combo_w = (avail_w * 0.50).clamp(74.0, 125.0);
            egui::ComboBox::from_id_salt("histogram_source_combo")
                .width(src_combo_w)
                .selected_text(RichText::new(self.source.label()).size(10.5))
                .show_ui(ui, |ui| {
                    for src in [
                        HistogramSource::SelectedLayer,
                        HistogramSource::AllPhotoLayers,
                    ] {
                        ui.selectable_value(
                            &mut self.source,
                            src,
                            RichText::new(src.label()).size(11.0),
                        );
                    }
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.cached_histogram.is_empty() {
                    ui.label(
                        RichText::new(tr("panel.hist.no_photo"))
                            .size(10.0)
                            .color(theme::text_muted()),
                    );
                } else {
                    let stat = format!("Mean: {:.0}", self.cached_histogram.mean_luma);
                    let tip = format!(
                        "{}\nMean Luminosity: {:.1} / 255\nSampled Pixels: {}",
                        self.cached_source_name,
                        self.cached_histogram.mean_luma,
                        self.cached_histogram.total_pixels
                    );
                    ui.label(
                        RichText::new(stat)
                            .size(10.5)
                            .monospace()
                            .color(theme::text_secondary()),
                    )
                    .on_hover_text(tip);
                }
            });
        });
    }

    /// Memastikan data histogram cocok dengan kondisi foto & penyesuaian warna terkini.
    fn ensure_histogram_fresh(
        &mut self,
        document: Option<&Document>,
        selected_layers: &[LayerId],
        color_session: Option<&ColorSessionState>,
    ) {
        let Some(doc) = document else {
            self.cached_key = None;
            self.cached_histogram = ImageHistogram::empty();
            self.cached_source_name.clear();
            return;
        };

        // Kumpulkan layer foto yang akan dianalisis sesuai Source
        let target_layers: Vec<&Layer> = match self.source {
            HistogramSource::SelectedLayer => {
                let primary_img = selected_layers
                    .iter()
                    .rev()
                    .find_map(|id| doc.layer_by_id(*id).filter(|l| l.is_image()));
                if let Some(layer) = primary_img {
                    vec![layer]
                } else {
                    // Fallback ramah: ambil foto terlihat teratas agar grafik langsung hidup
                    doc.layers
                        .iter()
                        .rev()
                        .find(|l| l.visible && l.is_image())
                        .into_iter()
                        .collect()
                }
            }
            HistogramSource::AllPhotoLayers => doc
                .layers
                .iter()
                .filter(|l| l.visible && l.is_image())
                .collect(),
        };

        let mut entries = Vec::with_capacity(target_layers.len());
        for layer in &target_layers {
            if let Some(asset_id) = layer.image_asset_id() {
                let eff_color = effective_layer_color(layer, color_session);
                entries.push((asset_id, eff_color.cache_key()));
            }
        }

        let new_key = HistogramCacheKey {
            source: self.source,
            entries,
        };
        if self.cached_key.as_ref() == Some(&new_key) {
            return;
        }

        let mut combined = ImageHistogram::empty();
        for layer in &target_layers {
            if let Some(asset_id) = layer.image_asset_id()
                && let Some(asset) = doc.asset_by_id(asset_id)
                && let Some(preview) = asset.preview.as_ref()
            {
                let eff_color = effective_layer_color(layer, color_session);
                let hist = if eff_color.is_neutral() {
                    compute_histogram_rgba(&preview.rgba)
                } else {
                    let adjusted = apply_color_adjustments_rgba_sized(
                        &preview.rgba,
                        preview.width,
                        preview.height,
                        eff_color,
                    );
                    compute_histogram_rgba(&adjusted)
                };
                combined.merge_from(&hist);
            }
        }

        self.cached_source_name = if target_layers.len() == 1 {
            target_layers[0].name.clone()
        } else {
            format!("{} foto", target_layers.len())
        };
        self.cached_histogram = combined;
        self.cached_key = Some(new_key);
    }
}

/// Menggambar satu baris slider gradien dinamis R / G / B dengan penunjuk segitiga & angka `0..255`.
/// Total lebar terkunci tepat `row_w` agar tidak pernah mendorong lebar sidebar secara otomatis.
fn draw_rgb_gradient_slider(
    ui: &mut egui::Ui,
    row_w: f32,
    label: &str,
    value: &mut u8,
    left_col: Color32,
    right_col: Color32,
    id_salt: &str,
) -> bool {
    let mut changed = false;

    const LABEL_W: f32 = 12.0;
    const VAL_W: f32 = 34.0;
    const GAP: f32 = 5.0;
    let bar_w = (row_w - LABEL_W - VAL_W - 2.0 * GAP).floor().max(34.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.spacing_mut().button_padding = Vec2::new(2.0, 2.0);
        ui.spacing_mut().interact_size = Vec2::new(VAL_W, 18.0);

        ui.add_sized(
            Vec2::new(LABEL_W, 18.0),
            egui::Label::new(
                RichText::new(label)
                    .size(11.0)
                    .strong()
                    .color(theme::text_secondary()),
            ),
        );

        let (slider_area, resp) =
            ui.allocate_exact_size(Vec2::new(bar_w, 18.0), Sense::click_and_drag());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

        if (resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let t = ((pos.x - slider_area.left()) / slider_area.width().max(1.0)).clamp(0.0, 1.0);
            let new_val = (t * 255.0).round() as u8;
            if new_val != *value {
                *value = new_val;
                changed = true;
            }
        }

        // Batang gradien halus di bagian atas area slider
        let bar_rect = Rect::from_min_max(
            Pos2::new(slider_area.left(), slider_area.top() + 2.0),
            Pos2::new(slider_area.right(), slider_area.top() + 10.0),
        );
        let p = ui.painter();
        let mut mesh = egui::Mesh::default();
        let tl = mesh.vertices.len() as u32;
        mesh.colored_vertex(bar_rect.left_top(), left_col);
        mesh.colored_vertex(bar_rect.right_top(), right_col);
        mesh.colored_vertex(bar_rect.right_bottom(), right_col);
        mesh.colored_vertex(bar_rect.left_bottom(), left_col);
        mesh.add_triangle(tl, tl + 1, tl + 2);
        mesh.add_triangle(tl, tl + 2, tl + 3);
        p.add(Shape::mesh(mesh));
        p.rect_stroke(
            bar_rect,
            1.0,
            Stroke::new(1.0, theme::border_strong()),
            egui::StrokeKind::Inside,
        );

        // Penunjuk segitiga putih ala Photoshop tepat di bawah batang
        let frac = f32::from(*value) / 255.0;
        let tx = bar_rect.left() + frac * bar_rect.width();
        let ty = bar_rect.bottom();
        let tri = vec![
            Pos2::new(tx, ty - 1.0),
            Pos2::new(tx - 4.5, ty + 6.0),
            Pos2::new(tx + 4.5, ty + 6.0),
        ];
        p.add(Shape::convex_polygon(
            tri,
            Color32::from_rgb(240, 242, 248),
            Stroke::new(1.0, Color32::from_rgb(28, 30, 36)),
        ));

        // Kotak angka kompak (0..=255) terkunci tepat `VAL_W` px
        let mut val_u8 = *value;
        let dv_resp = ui.push_id(id_salt, |ui| {
            ui.add_sized(
                Vec2::new(VAL_W, 18.0),
                egui::DragValue::new(&mut val_u8).range(0..=255).speed(1.0),
            )
        });
        if dv_resp.inner.changed() {
            *value = val_u8;
            changed = true;
        }
    });

    changed
}

/// Menggambar pita spektrum pelangi horizontal + kotak cepat Putih & Hitam di ujung kanan.
fn draw_spectrum_ramp_bar(ui: &mut egui::Ui, total_w: f32, foreground: &mut [u8; 4]) -> bool {
    let mut changed = false;
    let bar_h = 20.0;
    let (full_rect, resp) =
        ui.allocate_exact_size(Vec2::new(total_w, bar_h), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(CursorIcon::Crosshair);

    let wb_w = 12.0_f32.min(total_w * 0.12);
    let spec_rect = Rect::from_min_max(
        full_rect.min,
        Pos2::new(
            (full_rect.max.x - wb_w).max(full_rect.min.x + 10.0),
            full_rect.max.y,
        ),
    );
    let white_rect = Rect::from_min_max(
        Pos2::new(spec_rect.max.x, full_rect.min.y),
        Pos2::new(full_rect.max.x, full_rect.center().y),
    );
    let black_rect = Rect::from_min_max(
        Pos2::new(spec_rect.max.x, full_rect.center().y),
        full_rect.max,
    );

    // Gambar gradasi pelangi 2D: X = Hue (0..360°), Y = Terang di atas → Murni di tengah → Gelap di bawah
    let p = ui.painter();
    const SEGMENTS: usize = 36;
    let seg_w = spec_rect.width() / SEGMENTS as f32;
    let mid_y = spec_rect.center().y;
    let mut mesh = egui::Mesh::default();
    for i in 0..SEGMENTS {
        let h0 = (i as f32 / SEGMENTS as f32) * 360.0;
        let h1 = ((i + 1) as f32 / SEGMENTS as f32) * 360.0;
        let x0 = spec_rect.left() + i as f32 * seg_w;
        let x1 = if i + 1 == SEGMENTS {
            spec_rect.right()
        } else {
            spec_rect.left() + (i + 1) as f32 * seg_w
        };

        let c_mid0 = rgb_arr_to_c32(hsv_to_rgb(h0, 1.0, 1.0));
        let c_mid1 = rgb_arr_to_c32(hsv_to_rgb(h1, 1.0, 1.0));
        let c_top0 = rgb_arr_to_c32(hsv_to_rgb(h0, 0.25, 1.0));
        let c_top1 = rgb_arr_to_c32(hsv_to_rgb(h1, 0.25, 1.0));
        let c_bot0 = rgb_arr_to_c32(hsv_to_rgb(h0, 1.0, 0.2));
        let c_bot1 = rgb_arr_to_c32(hsv_to_rgb(h1, 1.0, 0.2));

        // Bagian atas (pastel terang -> warna murni)
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x0, spec_rect.top()), c_top0);
        mesh.colored_vertex(Pos2::new(x1, spec_rect.top()), c_top1);
        mesh.colored_vertex(Pos2::new(x1, mid_y), c_mid1);
        mesh.colored_vertex(Pos2::new(x0, mid_y), c_mid0);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);

        // Bagian bawah (warna murni -> gelap pekat)
        let base2 = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x0, mid_y), c_mid0);
        mesh.colored_vertex(Pos2::new(x1, mid_y), c_mid1);
        mesh.colored_vertex(Pos2::new(x1, spec_rect.bottom()), c_bot1);
        mesh.colored_vertex(Pos2::new(x0, spec_rect.bottom()), c_bot0);
        mesh.add_triangle(base2, base2 + 1, base2 + 2);
        mesh.add_triangle(base2, base2 + 2, base2 + 3);
    }
    p.add(Shape::mesh(mesh));

    // Kotak Putih & Hitam murni di ujung kanan (persis gaya referensi)
    p.rect_filled(white_rect, 0.0, Color32::WHITE);
    p.rect_filled(black_rect, 0.0, Color32::BLACK);
    p.rect_stroke(
        full_rect,
        2.0,
        Stroke::new(1.0, theme::border_strong()),
        egui::StrokeKind::Inside,
    );

    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let rgb = if pos.x >= spec_rect.max.x {
            if pos.y < full_rect.center().y {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            }
        } else {
            let tx = ((pos.x - spec_rect.left()) / spec_rect.width().max(1.0)).clamp(0.0, 1.0);
            let ty = ((pos.y - spec_rect.top()) / spec_rect.height().max(1.0)).clamp(0.0, 1.0);
            let hue = tx * 360.0;
            let (sat, val) = if ty <= 0.5 {
                (0.25 + (ty * 2.0) * 0.75, 1.0)
            } else {
                (1.0, 1.0 - ((ty - 0.5) * 2.0) * 0.8)
            };
            hsv_to_rgb(hue, sat, val)
        };
        let next = [rgb[0], rgb[1], rgb[2], 255];
        if next != *foreground {
            *foreground = next;
            changed = true;
        }
    }

    changed
}

/// Menggambar grafik histogram 256-level bergaya studio profesional (mendukung tumpuk warna RGB penuh).
fn draw_histogram_plot(
    painter: &egui::Painter,
    rect: Rect,
    hist: &ImageHistogram,
    channel: HistogramChannel,
) {
    let plot_bg = if theme::is_light_theme() {
        Color32::from_rgb(232, 236, 242)
    } else {
        Color32::from_rgb(24, 24, 24)
    };
    let grid_col = if theme::is_light_theme() {
        Color32::from_rgba_unmultiplied(120, 130, 148, 55)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 20)
    };

    painter.rect_filled(rect, 4.0, plot_bg);

    // 3 garis bantu kuartil vertikal (25%, 50%, 75%)
    for q in 1..=3 {
        let x = rect.left() + rect.width() * (q as f32 / 4.0);
        painter.line_segment(
            [
                Pos2::new(x, rect.top() + 2.0),
                Pos2::new(x, rect.bottom() - 2.0),
            ],
            Stroke::new(1.0, grid_col),
        );
    }

    if hist.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("panel.hist.empty_hint"),
            FontId::proportional(11.0),
            theme::text_muted(),
        );
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, theme::border_strong()),
            egui::StrokeKind::Inside,
        );
        return;
    }

    let inner = rect.shrink2(Vec2::new(2.0, 2.0));
    let w = inner.width().max(1.0);
    let h = inner.height().max(1.0);
    let col_w = (w / 256.0).max(1.0);

    let overlap_gray = if theme::is_light_theme() {
        Color32::from_rgb(98, 104, 116)
    } else {
        Color32::from_rgb(138, 144, 154)
    };

    match channel {
        HistogramChannel::Colors => {
            let peak = hist
                .robust_peak(&hist.red)
                .max(hist.robust_peak(&hist.green))
                .max(hist.robust_peak(&hist.blue))
                .max(1) as f32;

            const COL_R: Color32 = Color32::from_rgb(248, 58, 58);
            const COL_G: Color32 = Color32::from_rgb(46, 224, 72);
            const COL_B: Color32 = Color32::from_rgb(48, 112, 255);
            const COL_Y: Color32 = Color32::from_rgb(248, 224, 42);
            const COL_C: Color32 = Color32::from_rgb(38, 228, 238);
            const COL_M: Color32 = Color32::from_rgb(238, 56, 238);

            for i in 0..256 {
                let rh = ((hist.red[i] as f32 / peak).min(1.0)) * h;
                let gh = ((hist.green[i] as f32 / peak).min(1.0)) * h;
                let bh = ((hist.blue[i] as f32 / peak).min(1.0)) * h;

                let mut vals = [(rh, 0_u8), (gh, 1_u8), (bh, 2_u8)];
                vals.sort_by(|a, b| a.0.total_cmp(&b.0));

                let x = inner.left() + (i as f32 / 256.0) * w;
                let x1 = (x + col_w).min(inner.right());
                let base_y = inner.bottom();

                // 1) Tumpang tindih ketiga kanal -> Abu-abu netral
                let h0 = vals[0].0;
                if h0 > 0.5 {
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(x, base_y - h0), Pos2::new(x1, base_y)),
                        0.0,
                        overlap_gray,
                    );
                }

                // 2) Tumpang tindih dua kanal tertinggi -> Kuning / Cyan / Magenta
                let h1 = vals[1].0;
                if h1 > h0 + 0.3 {
                    let pair_mask = (1_u8 << vals[1].1) | (1_u8 << vals[2].1);
                    let pair_col = match pair_mask {
                        0b011 => COL_Y, // R + G
                        0b110 => COL_C, // G + B
                        _ => COL_M,     // R + B
                    };
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(x, base_y - h1), Pos2::new(x1, base_y - h0)),
                        0.0,
                        pair_col,
                    );
                }

                // 3) Kanal tunggal paling tinggi -> Merah / Hijau / Biru
                let h2 = vals[2].0;
                if h2 > h1 + 0.3 {
                    let top_col = match vals[2].1 {
                        0 => COL_R,
                        1 => COL_G,
                        _ => COL_B,
                    };
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(x, base_y - h2), Pos2::new(x1, base_y - h1)),
                        0.0,
                        top_col,
                    );
                }
            }
        }
        HistogramChannel::Rgb => {
            let mut rgb_bins = [0_u32; 256];
            for i in 0..256 {
                rgb_bins[i] = (hist.red[i] + hist.green[i] + hist.blue[i]) / 3;
            }
            let col = if theme::is_light_theme() {
                Color32::from_rgb(76, 84, 98)
            } else {
                Color32::from_rgb(198, 204, 216)
            };
            draw_single_channel_bins(painter, inner, &rgb_bins, hist.robust_peak(&rgb_bins), col);
        }
        HistogramChannel::Red => {
            draw_single_channel_bins(
                painter,
                inner,
                &hist.red,
                hist.robust_peak(&hist.red),
                Color32::from_rgb(235, 76, 76),
            );
        }
        HistogramChannel::Green => {
            draw_single_channel_bins(
                painter,
                inner,
                &hist.green,
                hist.robust_peak(&hist.green),
                Color32::from_rgb(64, 208, 96),
            );
        }
        HistogramChannel::Blue => {
            draw_single_channel_bins(
                painter,
                inner,
                &hist.blue,
                hist.robust_peak(&hist.blue),
                Color32::from_rgb(72, 146, 255),
            );
        }
        HistogramChannel::Luminosity => {
            let col = if theme::is_light_theme() {
                Color32::from_rgb(64, 70, 82)
            } else {
                Color32::from_rgb(220, 224, 232)
            };
            draw_single_channel_bins(
                painter,
                inner,
                &hist.luminosity,
                hist.robust_peak(&hist.luminosity),
                col,
            );
        }
    }

    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, theme::border_strong()),
        egui::StrokeKind::Inside,
    );
}

fn draw_single_channel_bins(
    painter: &egui::Painter,
    inner: Rect,
    bins: &[u32; 256],
    peak: u32,
    color: Color32,
) {
    let w = inner.width().max(1.0);
    let h = inner.height().max(1.0);
    let col_w = (w / 256.0).max(1.0);
    let peak_f = peak.max(1) as f32;
    let base_y = inner.bottom();

    for (i, &val) in bins.iter().enumerate() {
        let bh = ((val as f32 / peak_f).min(1.0)) * h;
        if bh > 0.4 {
            let x = inner.left() + (i as f32 / 256.0) * w;
            let x1 = (x + col_w).min(inner.right());
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x, base_y - bh), Pos2::new(x1, base_y)),
                0.0,
                color,
            );
        }
    }
}

#[inline]
const fn rgb_arr_to_c32(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}
