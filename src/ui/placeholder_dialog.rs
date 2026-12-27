//! Dialog Preset Placeholder Foto Siap Pakai (Pas Foto 2×3, 3×4, 4×6 cm, Seri 2R–10R Jumbo, Kustom).
//! Pengguna bisa menambahkan 1 bingkai atau langsung membuat grid template slot siap pakai
//! untuk drag & drop foto secara manual.

use eframe::egui::{self, Align2, Color32, RichText};
use egui_phosphor::regular as icons;

use crate::core::crop::CropPreset;
use crate::core::document::{Document, MIN_LAYER_MM};
use crate::core::i18n::tr;
use crate::core::layout::{
    AutoLayoutOptions, OccupiedRectMm, compute_continue_grid_positions,
    compute_grid_repeat_positions, max_grid_capacity,
};
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Pilihan ukuran preset di Dialog Placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceholderPresetChoice {
    Standard(CropPreset),
    Custom,
}

/// Hasil konfirmasi Dialog Placeholder Foto.
#[derive(Debug, Clone)]
pub enum PlaceholderDialogResult {
    None,
    Cancelled,
    Confirmed {
        preset_label: String,
        width_mm: f64,
        height_mm: f64,
        positions_mm: Vec<(f64, f64)>,
    },
}

/// State internal Dialog Preset Placeholder Foto.
#[derive(Debug, Clone)]
pub struct PlaceholderDialog {
    pub open: bool,
    choice: PlaceholderPresetChoice,
    landscape: bool,
    custom_w_mm: f64,
    custom_h_mm: f64,
    slot_count: usize,
    gap_mm: f64,
    center_grid: bool,
    avoid_overlap: bool,
    error_message: Option<String>,
}

impl Default for PlaceholderDialog {
    fn default() -> Self {
        Self {
            open: false,
            choice: PlaceholderPresetChoice::Standard(CropPreset::PasFoto3x4),
            landscape: false,
            custom_w_mm: 50.0,
            custom_h_mm: 70.0,
            slot_count: 1,
            gap_mm: 3.0,
            center_grid: true,
            avoid_overlap: true,
            error_message: None,
        }
    }
}

impl PlaceholderDialog {
    /// Membuka dialog preset Placeholder Foto.
    pub fn open_for(&mut self, document: &Document) {
        self.avoid_overlap = !document.layers.is_empty();
        self.error_message = None;
        self.open = true;
    }

    fn resolved_size_and_label(&self) -> (f64, f64, String) {
        match self.choice {
            PlaceholderPresetChoice::Standard(preset) => {
                let (w, h) = preset.size_mm(self.landscape).unwrap_or((30.0, 40.0));
                (w, h, preset.short_label().to_owned())
            }
            PlaceholderPresetChoice::Custom => {
                let (w, h) = if self.landscape {
                    (
                        self.custom_h_mm.max(MIN_LAYER_MM),
                        self.custom_w_mm.max(MIN_LAYER_MM),
                    )
                } else {
                    (
                        self.custom_w_mm.max(MIN_LAYER_MM),
                        self.custom_h_mm.max(MIN_LAYER_MM),
                    )
                };
                (w, h, format!("{w:.0}×{h:.0} mm"))
            }
        }
    }

    /// Menampilkan modal pemilihan preset Placeholder Foto.
    pub fn show(&mut self, ctx: &egui::Context, document: &Document) -> PlaceholderDialogResult {
        if !self.open {
            return PlaceholderDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("placeholder_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            });

        let area = document.printable_area_mm();
        let (slot_w, slot_h, preset_label) = self.resolved_size_and_label();
        let (cols, rows, max_total) = max_grid_capacity(slot_w, slot_h, area, self.gap_mm);
        let upper = max_total.max(1);
        self.slot_count = self.slot_count.clamp(1, upper);

        let mut window_open = true;
        egui::Window::new(format!("{}  {}", icons::IMAGE_SQUARE, tr("ph.window_title")))
            .id(egui::Id::unique("placeholder_dialog_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([490.0, 0.0])
            .order(egui::Order::Foreground)
            .open(&mut window_open)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                // --- 1. Pilihan Preset Pas Foto ---
                ui.label(
                    RichText::new(tr("ph.section_pasfoto"))
                        .size(10.5)
                        .strong()
                        .color(theme::text_secondary()),
                );
                ui.horizontal_wrapped(|ui| {
                    for &preset in CropPreset::pas_foto_presets() {
                        let selected = self.choice == PlaceholderPresetChoice::Standard(preset);
                        if ui
                            .selectable_label(selected, preset.detailed_label())
                            .clicked()
                        {
                            self.choice = PlaceholderPresetChoice::Standard(preset);
                            self.error_message = None;
                        }
                    }
                });

                // --- 2. Pilihan Preset Seri R (2R – 10R Jumbo) ---
                ui.label(
                    RichText::new(tr("ph.section_r"))
                        .size(10.5)
                        .strong()
                        .color(theme::text_secondary()),
                );
                ui.horizontal_wrapped(|ui| {
                    for &preset in CropPreset::r_series_presets() {
                        let selected = self.choice == PlaceholderPresetChoice::Standard(preset);
                        if ui
                            .selectable_label(selected, preset.short_label())
                            .on_hover_text(preset.detailed_label())
                            .clicked()
                        {
                            self.choice = PlaceholderPresetChoice::Standard(preset);
                            self.error_message = None;
                        }
                    }
                    let custom_sel = self.choice == PlaceholderPresetChoice::Custom;
                    if ui
                        .selectable_label(custom_sel, format!("{} (mm)", tr("ph.section_custom")))
                        .clicked()
                    {
                        self.choice = PlaceholderPresetChoice::Custom;
                        self.error_message = None;
                    }
                });

                if self.choice == PlaceholderPresetChoice::Custom {
                    ui.horizontal(|ui| {
                        ui.label(tr("newdoc.width"));
                        ui.add(
                            egui::DragValue::new(&mut self.custom_w_mm)
                                .speed(1.0)
                                .range(MIN_LAYER_MM..=1000.0)
                                .fixed_decimals(1)
                                .suffix(" mm"),
                        );
                        ui.label(tr("newdoc.height"));
                        ui.add(
                            egui::DragValue::new(&mut self.custom_h_mm)
                                .speed(1.0)
                                .range(MIN_LAYER_MM..=1000.0)
                                .fixed_decimals(1)
                                .suffix(" mm"),
                        );
                    });
                }

                ui.separator();

                // --- 3. Orientasi, Jumlah Slot & Jarak ---
                egui::Grid::new("placeholder_opts_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(tr("ph.orientation"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.landscape, false, tr("opt.portrait"));
                            ui.selectable_value(&mut self.landscape, true, tr("opt.landscape"));
                        });
                        ui.end_row();

                        ui.label(tr("ph.slot_count"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.slot_count)
                                    .speed(0.5)
                                    .range(1..=upper),
                            );
                            if ui.add(theme::bar_button(tr("ph.one_slot"))).clicked() {
                                self.slot_count = 1;
                            }
                            if ui
                                .add(theme::bar_button(format!(
                                    "{} ({max_total})",
                                    tr("ph.fill_full")
                                )))
                                .on_hover_text(format!("{cols} × {rows}"))
                                .clicked()
                                && max_total > 0
                            {
                                self.slot_count = max_total;
                            }
                        });
                        ui.end_row();

                        ui.label(tr("ph.gap"));
                        ui.add(
                            egui::DragValue::new(&mut self.gap_mm)
                                .speed(0.5)
                                .range(0.0..=50.0)
                                .fixed_decimals(1)
                                .suffix(" mm"),
                        );
                        ui.end_row();
                    });

                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.avoid_overlap, tr("ph.avoid_overlap"));
                });
                if !self.avoid_overlap {
                    ui.checkbox(&mut self.center_grid, tr("al.center"));
                }

                // --- 4. Ringkasan ---
                egui::Frame::group(ui.style())
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(format!(
                                "{}  {} slot \"{preset_label}\" ({slot_w:.1} × {slot_h:.1} mm)",
                                icons::INFO,
                                self.slot_count
                            ))
                            .small(),
                        );
                        ui.label(
                            RichText::new(
                                "Seret file foto dari File Explorer langsung ke atas bingkai slot untuk mengisinya secara proporsional.",
                            )
                            .small()
                            .color(theme::text_secondary()),
                        );
                    });

                if let Some(err) = &self.error_message {
                    ui.colored_label(theme::icon_coral(), format!("{}  {err}", icons::WARNING));
                }

                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui
                        .add(theme::confirm_button(format!(
                            "{}  {} ({})",
                            icons::CHECK,
                            tr("common.apply"),
                            ShortcutAction::Confirm.label()
                        )))
                        .clicked()
                    {
                        submit_requested = true;
                    }
                    if ui
                        .add(theme::cancel_button(format!(
                            "{} ({})",
                            tr("common.cancel"),
                            ShortcutAction::Cancel.label()
                        )))
                        .clicked()
                    {
                        cancel_requested = true;
                    }
                });
            });

        if !window_open || cancel_requested {
            self.open = false;
            return PlaceholderDialogResult::Cancelled;
        }

        if submit_requested {
            let positions_mm = self.compute_positions(document, slot_w, slot_h);
            if positions_mm.is_empty() {
                self.error_message = Some(
                    "Ukuran slot lebih besar dari ruang kosong kertas. Perkecil ukuran, ubah orientasi, atau matikan 'hindari menumpuk'."
                        .to_owned(),
                );
                return PlaceholderDialogResult::None;
            }
            self.open = false;
            return PlaceholderDialogResult::Confirmed {
                preset_label,
                width_mm: slot_w,
                height_mm: slot_h,
                positions_mm,
            };
        }

        PlaceholderDialogResult::None
    }

    fn compute_positions(&self, document: &Document, slot_w: f64, slot_h: f64) -> Vec<(f64, f64)> {
        let area = document.printable_area_mm();

        if self.slot_count == 1 && document.layers.is_empty() {
            let cx = (document.width_mm() - slot_w) / 2.0;
            let cy = (document.height_mm() - slot_h) / 2.0;
            return vec![(cx.max(0.0), cy.max(0.0))];
        }

        if self.avoid_overlap && !document.layers.is_empty() {
            let occupied: Vec<OccupiedRectMm> = document
                .layers
                .iter()
                .filter(|l| l.visible)
                .map(|l| OccupiedRectMm {
                    x: l.x_mm,
                    y: l.y_mm,
                    width: l.width_mm,
                    height: l.height_mm,
                })
                .collect();
            // Mulai pencarian dari tepi kiri-atas area cetak dengan anchor virtual sebelum margin kiri
            let virtual_anchor = OccupiedRectMm {
                x: area.x - slot_w - self.gap_mm,
                y: area.y,
                width: slot_w,
                height: slot_h,
            };
            let found = compute_continue_grid_positions(
                virtual_anchor,
                self.slot_count,
                &occupied,
                area,
                self.gap_mm,
            );
            if !found.is_empty() {
                return found;
            }
        }

        compute_grid_repeat_positions(
            slot_w,
            slot_h,
            self.slot_count,
            area,
            AutoLayoutOptions {
                gap_mm: self.gap_mm,
                center_in_printable_area: self.center_grid,
            },
        )
    }
}
