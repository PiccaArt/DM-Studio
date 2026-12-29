//! Dialog Preset Placeholder Foto Siap Pakai (Pas Foto 2×3, 3×4, 4×6 cm, Seri 2R–10R Jumbo, Kustom).
//! Pengguna bisa menambahkan 1 bingkai atau langsung membuat grid template slot siap pakai
//! untuk drag & drop foto secara manual.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::crop::CropPreset;
use crate::core::document::{Document, MIN_LAYER_MM};
use crate::core::i18n::tr;
use crate::core::layout::{
    AutoLayoutOptions, OccupiedRectMm, compute_continue_grid_positions,
    compute_grid_repeat_positions, max_grid_capacity,
};
use crate::core::units::{DisplayUnit, current_display_unit, set_display_unit};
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
        self.resolved_size_and_label_with_unit(current_display_unit())
    }

    fn resolved_size_and_label_with_unit(&self, unit: DisplayUnit) -> (f64, f64, String) {
        match self.choice {
            PlaceholderPresetChoice::Standard(preset) => {
                let (w, h) = preset.size_mm(self.landscape).unwrap_or((30.0, 40.0));
                (w, h, preset.short_label())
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
                (w, h, unit.format_compact_dims(w, h))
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
        let dialog_title = format!("{}  {}", icons::IMAGE_SQUARE, tr("ph.window_title"));
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("placeholder_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([490.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;

                    // --- 1. Pilihan Preset Pas Foto (Kartu Pratinjau Grid Mini 2×3 cm, 3×4 cm, 4×6 cm) ---
                    ui.label(
                        RichText::new(tr("ph.section_pasfoto"))
                            .size(10.5)
                            .strong()
                            .color(theme::text_secondary()),
                    );
                    let doc_is_landscape = document.width_mm() > document.height_mm();
                    let pas_presets = CropPreset::pas_foto_presets();
                    let card_gap = 8.0_f32;
                    let card_w = ((ui.available_width()
                        - card_gap * (pas_presets.len().saturating_sub(1)) as f32)
                        / pas_presets.len().max(1) as f32)
                        .floor()
                        .max(96.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = card_gap;
                        for &preset in pas_presets {
                            let selected = self.choice == PlaceholderPresetChoice::Standard(preset);
                            if draw_pas_foto_grid_card(
                                ui,
                                preset,
                                selected,
                                doc_is_landscape,
                                card_w,
                            ) {
                                self.choice = PlaceholderPresetChoice::Standard(preset);
                                self.error_message = None;
                            }
                        }
                    });

                    // --- 2. Pilihan Preset Seri R (2R – 10R Jumbo) + Kustom (mm / cm) ---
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
                            .selectable_label(custom_sel, tr("ph.section_custom"))
                            .clicked()
                        {
                            self.choice = PlaceholderPresetChoice::Custom;
                            self.error_message = None;
                        }
                    });

                    let active_unit = current_display_unit();
                    if self.choice == PlaceholderPresetChoice::Custom {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let min_val = active_unit.from_mm(MIN_LAYER_MM);
                            let max_val = active_unit.from_mm(1000.0);

                            let mut w_disp = active_unit.from_mm(self.custom_w_mm);
                            let mut h_disp = active_unit.from_mm(self.custom_h_mm);

                            ui.label(tr("newdoc.width"));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut w_disp)
                                        .speed(active_unit.drag_speed())
                                        .range(min_val..=max_val)
                                        .fixed_decimals(active_unit.decimals())
                                        .suffix(active_unit.suffix()),
                                )
                                .changed()
                            {
                                self.custom_w_mm =
                                    active_unit.to_mm(w_disp).clamp(MIN_LAYER_MM, 1000.0);
                            }

                            ui.label(tr("newdoc.height"));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut h_disp)
                                        .speed(active_unit.drag_speed())
                                        .range(min_val..=max_val)
                                        .fixed_decimals(active_unit.decimals())
                                        .suffix(active_unit.suffix()),
                                )
                                .changed()
                            {
                                self.custom_h_mm =
                                    active_unit.to_mm(h_disp).clamp(MIN_LAYER_MM, 1000.0);
                            }

                            ui.add_space(4.0);
                            for unit in DisplayUnit::ALL {
                                let active = active_unit == unit;
                                let fill = if active {
                                    theme::accent_amber_fill()
                                } else {
                                    theme::bg_control()
                                };
                                let stroke = if active {
                                    Stroke::new(1.0, theme::accent_amber_border())
                                } else {
                                    Stroke::new(1.0, theme::border_subtle())
                                };
                                let col = if active {
                                    theme::accent_amber()
                                } else {
                                    theme::text_secondary()
                                };
                                let btn = egui::Button::new(
                                    RichText::new(unit.short_label())
                                        .size(11.5)
                                        .strong()
                                        .color(col),
                                )
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                .min_size(Vec2::new(30.0, 22.0));
                                if ui
                                    .add(btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    set_display_unit(unit);
                                }
                            }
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
                            let mut gap_disp = active_unit.from_mm(self.gap_mm);
                            if ui
                                .add(
                                    egui::DragValue::new(&mut gap_disp)
                                        .speed(active_unit.drag_speed())
                                        .range(0.0..=active_unit.from_mm(50.0))
                                        .fixed_decimals(active_unit.decimals())
                                        .suffix(active_unit.suffix()),
                                )
                                .changed()
                            {
                                self.gap_mm = active_unit.to_mm(gap_disp).clamp(0.0, 50.0);
                            }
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
                                    "{}  {} {} \"{preset_label}\" ({})",
                                    icons::INFO,
                                    self.slot_count,
                                    tr("layer.default.slot"),
                                    active_unit.format_dims(slot_w, slot_h)
                                ))
                                .small(),
                            );
                            ui.label(
                                RichText::new(tr("ph.drag_hint"))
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
            });

        if !window_open || cancel_requested {
            self.open = false;
            return PlaceholderDialogResult::Cancelled;
        }

        if submit_requested {
            let positions_mm = self.compute_positions(document, slot_w, slot_h);
            if positions_mm.is_empty() {
                self.error_message = Some(tr("ph.err.too_big"));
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

/// Menggambar kartu pilihan Pas Foto (`2×3 cm`, `3×4 cm`, `4×6 cm`) lengkap dengan ilustrasi
/// kertas & grid mini bergaya kartu template Welcome Screen.
fn draw_pas_foto_grid_card(
    ui: &mut egui::Ui,
    preset: CropPreset,
    selected: bool,
    doc_is_landscape: bool,
    width: f32,
) -> bool {
    let size = Vec2::new(width, 96.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if selected {
        theme::accent_amber_fill()
    } else if hovered {
        theme::bg_control_hover()
    } else {
        theme::bg_control()
    };
    let border = if selected {
        Stroke::new(1.5, theme::accent_amber())
    } else if hovered {
        Stroke::new(1.0, theme::accent_amber_border())
    } else {
        Stroke::new(1.0, theme::border_subtle())
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(theme::CARD_RADIUS), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(theme::CARD_RADIUS),
        border,
        egui::StrokeKind::Inside,
    );

    // Ilustrasi kertas mini & grid kotak slot (gaya template Welcome Screen)
    let preview_area = Rect::from_min_size(
        Pos2::new(rect.min.x + 8.0, rect.min.y + 7.0),
        Vec2::new(width - 16.0, 62.0),
    );
    let paper_sz = if doc_is_landscape {
        Vec2::new(62.0, 44.0)
    } else {
        Vec2::new(42.0, 58.0)
    };
    let paper_r = Rect::from_center_size(preview_area.center(), paper_sz);
    p.rect_filled(paper_r, 1.5, Color32::WHITE);
    p.rect_stroke(
        paper_r,
        1.5,
        Stroke::new(0.8, Color32::from_rgba_unmultiplied(0, 0, 0, 55)),
        egui::StrokeKind::Outside,
    );

    let (base_cols, base_rows) = match preset {
        CropPreset::PasFoto2x3 => (6_usize, 6_usize),
        CropPreset::PasFoto3x4 => (5, 5),
        CropPreset::PasFoto4x6 => (4, 4),
        _ => (4, 4),
    };
    let (g_cols, g_rows) = if doc_is_landscape {
        (base_rows, base_cols)
    } else {
        (base_cols, base_rows)
    };

    let inner = paper_r.shrink(3.0);
    let cell_gap = 1.4_f32;
    let cell_w =
        ((inner.width() - (g_cols.saturating_sub(1)) as f32 * cell_gap) / g_cols as f32).max(2.0);
    let cell_h =
        ((inner.height() - (g_rows.saturating_sub(1)) as f32 * cell_gap) / g_rows as f32).max(2.0);
    let cell_col = Color32::from_rgb(198, 214, 236);
    for r in 0..g_rows {
        for c in 0..g_cols {
            let cr = Rect::from_min_size(
                Pos2::new(
                    inner.min.x + c as f32 * (cell_w + cell_gap),
                    inner.min.y + r as f32 * (cell_h + cell_gap),
                ),
                Vec2::new(cell_w, cell_h),
            );
            p.rect_filled(cr, 0.5, cell_col);
        }
    }

    // Label singkat tanpa "Pas Foto" dan tanpa tanda kurung: "2×3 cm", "3×4 cm", "4×6 cm"
    let short_text = preset.short_label();
    let text_col = if selected {
        theme::accent_amber()
    } else {
        theme::text_primary()
    };
    p.text(
        Pos2::new(rect.center().x, rect.max.y - 13.0),
        Align2::CENTER_CENTER,
        short_text,
        egui::FontId::proportional(12.5),
        text_col,
    );

    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_kustom_mendukung_mm_cm_meter_dengan_penyimpanan_mm() {
        let dlg = PlaceholderDialog {
            choice: PlaceholderPresetChoice::Custom,
            custom_w_mm: 50.0,
            custom_h_mm: 75.0,
            ..Default::default()
        };

        let (w_mm, h_mm, lbl_mm) = dlg.resolved_size_and_label_with_unit(DisplayUnit::Mm);
        assert!((w_mm - 50.0).abs() < 1e-6);
        assert!((h_mm - 75.0).abs() < 1e-6);
        assert_eq!(lbl_mm, "50×75 mm");

        let (w_cm_mm, h_cm_mm, lbl_cm) = dlg.resolved_size_and_label_with_unit(DisplayUnit::Cm);
        assert!((w_cm_mm - 50.0).abs() < 1e-6);
        assert!((h_cm_mm - 75.0).abs() < 1e-6);
        assert_eq!(lbl_cm, "5×7.5 cm");

        let (w_m_mm, h_m_mm, lbl_m) = dlg.resolved_size_and_label_with_unit(DisplayUnit::M);
        assert!((w_m_mm - 50.0).abs() < 1e-6);
        assert!((h_m_mm - 75.0).abs() < 1e-6);
        assert_eq!(lbl_m, "0.05×0.075 m");
    }
}
