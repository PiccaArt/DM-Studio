//! Panel modular **Transformations** (`Alt+F7`) bergaya studio layouting cetak foto.
//! Mendukung 4 tab inti yang 100% presisi di kanvas, PDF, dan printer:
//! 1. **Position**: `X` & `Y` (mm), `Relative position`, kotak **9-titik Anchor (3×3)** auto-isi jarak, `Copies`.
//! 2. **Rotate (90°)**: Putar presisi cetak (`90° Kanan`, `90° Kiri`, `180°`) + `Copies`.
//! 3. **Scale & Mirror**: `H/V (%)`, `Proportional`, `Mirror H/V`, **9-titik Anchor**, `Copies`.
//! 4. **Size**: `Lebar/Tinggi` (mm), `Proportional`, **9-titik Anchor**, `Copies`.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::{Document, LayerId, MIN_LAYER_MM};
use crate::core::i18n::tr;
use crate::core::transform::{
    Anchor9, LayerTransformSpec, MAX_TRANSFORM_COPIES, TransformOperation, group_bounds_mm,
};
use crate::core::units::current_display_unit;
use crate::ui::theme;

/// Tab aktif di dalam panel **Transformations**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformTab {
    #[default]
    Position,
    Rotate,
    ScaleMirror,
    Size,
}

/// Aksi keluar dari panel **Transformations** ke `DmStudioApp`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransformPanelEvent {
    None,
    Apply {
        operation: TransformOperation,
        copies: usize,
    },
}

/// State persisten untuk panel modular **Transformations**.
#[derive(Debug, Clone)]
pub struct TransformPanelState {
    pub active_tab: TransformTab,
    // Position
    pub pos_x_mm: f64,
    pub pos_y_mm: f64,
    pub relative_position: bool,
    pub anchor: Anchor9,
    // Rotate (90° presisi cetak)
    pub rotate_quarter_cw: u8,
    // Scale & Mirror
    pub scale_h_pct: f64,
    pub scale_v_pct: f64,
    pub scale_proportional: bool,
    pub mirror_h: bool,
    pub mirror_v: bool,
    // Size
    pub size_w_mm: f64,
    pub size_h_mm: f64,
    pub size_proportional: bool,
    // Copies bersama
    pub copies: usize,
    // Tanda tangan seleksi terakhir agar field Size/Position tersinkron otomatis saat ganti layer
    last_selection_sig: Option<(Vec<LayerId>, i64, i64, i64, i64)>,
}

impl Default for TransformPanelState {
    fn default() -> Self {
        Self {
            active_tab: TransformTab::Position,
            pos_x_mm: 0.0,
            pos_y_mm: 0.0,
            relative_position: true,
            anchor: Anchor9::Center,
            rotate_quarter_cw: 1,
            scale_h_pct: 100.0,
            scale_v_pct: 100.0,
            scale_proportional: true,
            mirror_h: false,
            mirror_v: false,
            size_w_mm: 40.0,
            size_h_mm: 60.0,
            size_proportional: true,
            copies: 0,
            last_selection_sig: None,
        }
    }
}

impl TransformPanelState {
    /// Mereset seluruh angka input transformasi ke nilai netral (`0`, `Copies = 0`, `100%`, Mirror off)
    /// saat pengguna berpindah tab dokumen atau berpindah sub-tab di dalam panel Transformations.
    pub fn reset_values(&mut self) {
        self.pos_x_mm = 0.0;
        self.pos_y_mm = 0.0;
        self.relative_position = true;
        self.anchor = Anchor9::Center;
        self.scale_h_pct = 100.0;
        self.scale_v_pct = 100.0;
        self.mirror_h = false;
        self.mirror_v = false;
        self.copies = 0;
        self.last_selection_sig = None;
    }

    /// Merender isi panel modular **Transformations** (lebar terkunci ketat `<= avail_w`, anti melar).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: Option<&Document>,
        selected_layers: &[LayerId],
    ) -> TransformPanelEvent {
        let mut event = TransformPanelEvent::None;
        let avail_w = ui.available_width();

        // Hitung kotak pembatas gabungan layer terpilih saat ini
        let group_bounds = compute_selection_bounds(document, selected_layers);
        if let Some((min_x, min_y, gw, gh)) = group_bounds {
            let sig = (
                selected_layers.to_vec(),
                (min_x * 100.0).round() as i64,
                (min_y * 100.0).round() as i64,
                (gw * 100.0).round() as i64,
                (gh * 100.0).round() as i64,
            );
            if self.last_selection_sig.as_ref() != Some(&sig) {
                self.last_selection_sig = Some(sig);
                self.size_w_mm = (gw * 100.0).round() / 100.0;
                self.size_h_mm = (gh * 100.0).round() / 100.0;
                if self.relative_position {
                    let (dx, dy) = self.anchor.relative_step_mm(gw, gh);
                    self.pos_x_mm = (dx * 100.0).round() / 100.0;
                    self.pos_y_mm = (dy * 100.0).round() / 100.0;
                } else {
                    let (ax, ay) = self.anchor.point_on_rect(min_x, min_y, gw, gh);
                    self.pos_x_mm = (ax * 100.0).round() / 100.0;
                    self.pos_y_mm = (ay * 100.0).round() / 100.0;
                }
            }
        } else {
            // Tidak ada layer terpilih (lepas seleksi / kanvas kosong) -> pastikan semua nilai kembali 0 & Center
            if self.last_selection_sig.is_some()
                || self.pos_x_mm.abs() > 1e-6
                || self.pos_y_mm.abs() > 1e-6
                || self.copies > 0
                || self.anchor != Anchor9::Center
                || self.mirror_h
                || self.mirror_v
                || (self.scale_h_pct - 100.0).abs() > 1e-6
                || (self.scale_v_pct - 100.0).abs() > 1e-6
            {
                self.reset_values();
            }
            self.size_w_mm = 0.0;
            self.size_h_mm = 0.0;
        }

        // =====================================================================
        // 1. BAR 4 IKON TAB (Position | Rotate | Scale & Mirror | Size)
        // =====================================================================
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = Vec2::ZERO;
            let tabs = [
                (
                    TransformTab::Position,
                    icons::ARROWS_OUT_CARDINAL,
                    tr("panel.tr.tab_position"),
                ),
                (
                    TransformTab::Rotate,
                    icons::ARROW_CLOCKWISE,
                    tr("panel.tr.tab_rotate"),
                ),
                (
                    TransformTab::ScaleMirror,
                    icons::FLIP_HORIZONTAL,
                    tr("panel.tr.tab_scale"),
                ),
                (
                    TransformTab::Size,
                    icons::ARROWS_OUT,
                    tr("panel.tr.tab_size"),
                ),
            ];
            let btn_w = ((avail_w - 12.0) / 4.0).floor().clamp(32.0, 52.0);
            for (tab, icon, tip) in tabs {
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
                let col = if active {
                    theme::accent_amber()
                } else {
                    theme::text_secondary()
                };
                let resp = ui
                    .add_sized(
                        Vec2::new(btn_w, 26.0),
                        egui::Button::new(RichText::new(icon).size(15.0).color(col))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tip);
                if resp.clicked() && self.active_tab != tab {
                    self.active_tab = tab;
                    self.reset_values();
                }
            }
        });

        ui.add_space(6.0);

        // =====================================================================
        // 2. ISI TAB AKTIF (Kompak alami, scrollable otomatis jika tinggi jendela sempit)
        // =====================================================================
        let footer_h = 68.0;
        let max_body_h = (ui.available_height() - footer_h).max(76.0);
        let natural_body_h = max_body_h.min(188.0);
        ui.allocate_ui_with_layout(
            Vec2::new(avail_w, natural_body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("transform_panel_scroll")
                    .max_height(natural_body_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        match self.active_tab {
                            TransformTab::Position => {
                                self.show_position_tab(ui, inner_w, group_bounds);
                            }
                            TransformTab::Rotate => {
                                self.show_rotate_tab(ui, inner_w);
                            }
                            TransformTab::ScaleMirror => {
                                self.show_scale_mirror_tab(ui, inner_w);
                            }
                            TransformTab::Size => {
                                self.show_size_tab(ui, inner_w, group_bounds);
                            }
                        }
                    });
            },
        );

        // =====================================================================
        // 3. FOOTER TETAP: Copies + Tombol Hijau Apply
        // =====================================================================
        ui.add_space(4.0);
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 1.0), Sense::hover());
        ui.painter().hline(
            sep_rect.x_range(),
            sep_rect.center().y,
            Stroke::new(1.0, theme::border_subtle()),
        );
        ui.add_space(5.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
            ui.label(
                RichText::new(tr("panel.tr.copies"))
                    .size(11.5)
                    .color(theme::text_secondary()),
            );
            let mut copies_i32 = self.copies as i32;
            let dv_w = (avail_w - 86.0).clamp(58.0, 96.0);
            ui.spacing_mut().interact_size = Vec2::new(dv_w, 22.0);
            let resp = ui.add_sized(
                Vec2::new(dv_w, 22.0),
                egui::DragValue::new(&mut copies_i32)
                    .range(0..=MAX_TRANSFORM_COPIES as i32)
                    .speed(0.2),
            );
            if resp.changed() {
                self.copies = copies_i32.clamp(0, MAX_TRANSFORM_COPIES as i32) as usize;
            }
            if self.copies > 0
                && ui
                    .add_sized(
                        Vec2::new(22.0, 22.0),
                        egui::Button::new(
                            RichText::new("0").size(10.5).color(theme::text_secondary()),
                        )
                        .fill(theme::bg_control())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .corner_radius(CornerRadius::same(4)),
                    )
                    .on_hover_text(tr("panel.tr.reset_copies_tip"))
                    .clicked()
            {
                self.copies = 0;
            }
        });

        ui.add_space(6.0);

        let has_effective_change = match group_bounds {
            None => false,
            Some((min_x, min_y, gw, gh)) => {
                self.copies > 0
                    || match self.active_tab {
                        TransformTab::Position => {
                            if self.relative_position {
                                self.pos_x_mm.abs() > 1e-4 || self.pos_y_mm.abs() > 1e-4
                            } else {
                                let (ax, ay) = self.anchor.point_on_rect(min_x, min_y, gw, gh);
                                (self.pos_x_mm - ax).abs() > 1e-3
                                    || (self.pos_y_mm - ay).abs() > 1e-3
                            }
                        }
                        TransformTab::Rotate => self.rotate_quarter_cw % 4 != 0,
                        TransformTab::ScaleMirror => {
                            (self.scale_h_pct - 100.0).abs() > 1e-3
                                || (self.scale_v_pct - 100.0).abs() > 1e-3
                                || self.mirror_h
                                || self.mirror_v
                        }
                        TransformTab::Size => {
                            (self.size_w_mm - gw).abs() > 1e-2 || (self.size_h_mm - gh).abs() > 1e-2
                        }
                    }
            }
        };
        let can_apply = has_effective_change;
        let apply_label = if self.copies > 0 {
            format!(
                "{}  {} (+{})",
                icons::CHECK,
                tr("common.apply"),
                self.copies
            )
        } else {
            format!("{}  {}", icons::CHECK, tr("common.apply"))
        };
        let disabled_tip = if group_bounds.is_none() {
            tr("panel.tr.select_layer_hint")
        } else {
            "Masukkan nilai X/Y, skala, cermin, atau ukuran terlebih dahulu".to_owned()
        };
        let apply_btn = ui
            .add_enabled_ui(can_apply, |ui| {
                ui.add_sized(
                    Vec2::new(avail_w, 26.0),
                    egui::Button::new(RichText::new(apply_label).size(12.0).strong().color(
                        if can_apply {
                            Color32::WHITE
                        } else {
                            theme::text_muted()
                        },
                    ))
                    .fill(if can_apply {
                        theme::BTN_CONFIRM_BG
                    } else {
                        theme::bg_input()
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if can_apply {
                            theme::BTN_CONFIRM_BORDER
                        } else {
                            theme::border_subtle()
                        },
                    ))
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                )
            })
            .inner
            .on_disabled_hover_text(disabled_tip);

        if can_apply && apply_btn.clicked() {
            let operation = match self.active_tab {
                TransformTab::Position => TransformOperation::Position {
                    x_mm: self.pos_x_mm,
                    y_mm: self.pos_y_mm,
                    relative: self.relative_position,
                    anchor: self.anchor,
                },
                TransformTab::Rotate => TransformOperation::RotateQuarter {
                    quarter_cw: self.rotate_quarter_cw,
                },
                TransformTab::ScaleMirror => TransformOperation::ScaleMirror {
                    scale_h_pct: self.scale_h_pct,
                    scale_v_pct: self.scale_v_pct,
                    mirror_h: self.mirror_h,
                    mirror_v: self.mirror_v,
                    anchor: self.anchor,
                },
                TransformTab::Size => TransformOperation::Size {
                    width_mm: self.size_w_mm,
                    height_mm: self.size_h_mm,
                    anchor: self.anchor,
                },
            };
            event = TransformPanelEvent::Apply {
                operation,
                copies: self.copies,
            };
        }

        event
    }

    /// Tab 1: **Position** (`X/Y mm`, `Relative position`, kotak 9-titik Anchor 3×3 + ilustrasi arah).
    fn show_position_tab(
        &mut self,
        ui: &mut egui::Ui,
        avail_w: f32,
        group_bounds: Option<(f64, f64, f64, f64)>,
    ) {
        ui.label(
            RichText::new(tr("panel.tr.position_title"))
                .size(11.0)
                .strong()
                .color(theme::text_secondary()),
        );
        ui.add_space(4.0);

        draw_labeled_unit_input(ui, avail_w, "X:", &mut self.pos_x_mm, "tr_pos_x");
        ui.add_space(4.0);
        draw_labeled_unit_input(ui, avail_w, "Y:", &mut self.pos_y_mm, "tr_pos_y");
        ui.add_space(6.0);

        let prev_rel = self.relative_position;
        ui.checkbox(
            &mut self.relative_position,
            RichText::new(tr("panel.tr.relative_pos")).size(11.5),
        );
        if self.relative_position != prev_rel
            && let Some((min_x, min_y, gw, gh)) = group_bounds
        {
            if self.relative_position {
                let (dx, dy) = self.anchor.relative_step_mm(gw, gh);
                self.pos_x_mm = (dx * 100.0).round() / 100.0;
                self.pos_y_mm = (dy * 100.0).round() / 100.0;
            } else {
                let (ax, ay) = self.anchor.point_on_rect(min_x, min_y, gw, gh);
                self.pos_x_mm = (ax * 100.0).round() / 100.0;
                self.pos_y_mm = (ay * 100.0).round() / 100.0;
            }
        }

        ui.add_space(6.0);

        // Kotak 9-titik Anchor (3×3) + diagram arah gerak/salinan di sebelahnya
        if draw_anchor_grid_with_preview(ui, &mut self.anchor, self.relative_position)
            && let Some((min_x, min_y, gw, gh)) = group_bounds
        {
            if self.relative_position {
                let (dx, dy) = self.anchor.relative_step_mm(gw, gh);
                self.pos_x_mm = (dx * 100.0).round() / 100.0;
                self.pos_y_mm = (dy * 100.0).round() / 100.0;
            } else {
                let (ax, ay) = self.anchor.point_on_rect(min_x, min_y, gw, gh);
                self.pos_x_mm = (ax * 100.0).round() / 100.0;
                self.pos_y_mm = (ay * 100.0).round() / 100.0;
            }
        }
    }

    /// Tab 2: **Rotate (90° presisi cetak)**.
    fn show_rotate_tab(&mut self, ui: &mut egui::Ui, avail_w: f32) {
        ui.label(
            RichText::new(tr("panel.tr.rotate_title"))
                .size(11.0)
                .strong()
                .color(theme::text_secondary()),
        );
        ui.add_space(6.0);

        let options = [
            (1_u8, icons::ARROW_CLOCKWISE, "90° CW"),
            (3_u8, icons::ARROW_COUNTER_CLOCKWISE, "90° CCW"),
            (2_u8, icons::ARROWS_CLOCKWISE, "180°"),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = Vec2::new(2.0, 2.0);
            let btn_w = ((avail_w - 8.0) / 3.0).floor().max(52.0);
            for (q, icon, label) in options {
                let selected = self.rotate_quarter_cw == q;
                let fill = if selected {
                    theme::accent_amber_fill()
                } else {
                    theme::bg_control()
                };
                let stroke = if selected {
                    Stroke::new(1.0, theme::accent_amber_border())
                } else {
                    Stroke::new(1.0, theme::border_subtle())
                };
                let fg = if selected {
                    theme::accent_amber()
                } else {
                    theme::text_primary()
                };
                if ui
                    .add_sized(
                        Vec2::new(btn_w, 28.0),
                        egui::Button::new(
                            RichText::new(format!("{icon} {label}"))
                                .size(10.5)
                                .color(fg),
                        )
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(5)),
                    )
                    .clicked()
                {
                    self.rotate_quarter_cw = q;
                }
            }
        });

        ui.add_space(8.0);
        ui.label(
            RichText::new(tr("panel.tr.rotate_note"))
                .size(10.5)
                .color(theme::text_muted()),
        );
    }

    /// Tab 3: **Scale & Mirror** (`H/V %`, `Proportional`, `Mirror H/V`, 9-titik Anchor).
    fn show_scale_mirror_tab(&mut self, ui: &mut egui::Ui, avail_w: f32) {
        ui.label(
            RichText::new(tr("panel.tr.scale_title"))
                .size(11.0)
                .strong()
                .color(theme::text_secondary()),
        );
        ui.add_space(4.0);

        let prev_h = self.scale_h_pct;
        if draw_labeled_mm_input(ui, avail_w, "H:", &mut self.scale_h_pct, "%", "tr_scale_h") {
            self.scale_h_pct = self.scale_h_pct.clamp(5.0, 2000.0);
            if self.scale_proportional && (self.scale_h_pct - prev_h).abs() > 1e-6 {
                self.scale_v_pct = self.scale_h_pct;
            }
        }
        ui.add_space(4.0);
        let prev_v = self.scale_v_pct;
        if draw_labeled_mm_input(ui, avail_w, "V:", &mut self.scale_v_pct, "%", "tr_scale_v") {
            self.scale_v_pct = self.scale_v_pct.clamp(5.0, 2000.0);
            if self.scale_proportional && (self.scale_v_pct - prev_v).abs() > 1e-6 {
                self.scale_h_pct = self.scale_v_pct;
            }
        }

        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.checkbox(
                &mut self.scale_proportional,
                RichText::new(tr("panel.tr.proportional")).size(11.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding = Vec2::ZERO;
                let mirror_btn =
                    |ui: &mut egui::Ui, icon: &str, active: bool, tip: String| -> bool {
                        ui.add_sized(
                            Vec2::new(26.0, 22.0),
                            egui::Button::new(RichText::new(icon).size(14.0).color(if active {
                                theme::accent_amber()
                            } else {
                                theme::text_secondary()
                            }))
                            .fill(if active {
                                theme::accent_amber_fill()
                            } else {
                                theme::bg_control()
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if active {
                                    theme::accent_amber_border()
                                } else {
                                    theme::border_subtle()
                                },
                            ))
                            .corner_radius(CornerRadius::same(5)),
                        )
                        .on_hover_text(tip)
                        .clicked()
                    };
                if mirror_btn(
                    ui,
                    icons::FLIP_VERTICAL,
                    self.mirror_v,
                    tr("menu.object.flip_v"),
                ) {
                    self.mirror_v = !self.mirror_v;
                }
                if mirror_btn(
                    ui,
                    icons::FLIP_HORIZONTAL,
                    self.mirror_h,
                    tr("menu.object.flip_h"),
                ) {
                    self.mirror_h = !self.mirror_h;
                }
            });
        });

        ui.add_space(5.0);
        draw_anchor_grid_with_preview(ui, &mut self.anchor, false);
    }

    /// Tab 4: **Size** (`W/H mm`, `Proportional`, 9-titik Anchor).
    fn show_size_tab(
        &mut self,
        ui: &mut egui::Ui,
        avail_w: f32,
        group_bounds: Option<(f64, f64, f64, f64)>,
    ) {
        ui.label(
            RichText::new(tr("panel.tr.size_title"))
                .size(11.0)
                .strong()
                .color(theme::text_secondary()),
        );
        ui.add_space(4.0);

        let ratio = group_bounds
            .map(|(_, _, gw, gh)| (gw / gh.max(0.1)).max(0.05))
            .unwrap_or(1.0);

        if draw_labeled_unit_input(ui, avail_w, "W:", &mut self.size_w_mm, "tr_size_w") {
            self.size_w_mm = self.size_w_mm.clamp(MIN_LAYER_MM, 5000.0);
            if self.size_proportional {
                self.size_h_mm =
                    ((self.size_w_mm / ratio).clamp(MIN_LAYER_MM, 5000.0) * 100.0).round() / 100.0;
            }
        }
        ui.add_space(4.0);
        if draw_labeled_unit_input(ui, avail_w, "H:", &mut self.size_h_mm, "tr_size_h") {
            self.size_h_mm = self.size_h_mm.clamp(MIN_LAYER_MM, 5000.0);
            if self.size_proportional {
                self.size_w_mm =
                    ((self.size_h_mm * ratio).clamp(MIN_LAYER_MM, 5000.0) * 100.0).round() / 100.0;
            }
        }
        ui.add_space(5.0);
        ui.checkbox(
            &mut self.size_proportional,
            RichText::new(tr("panel.tr.proportional")).size(11.0),
        );
        ui.add_space(5.0);
        draw_anchor_grid_with_preview(ui, &mut self.anchor, false);
    }
}

/// Menghitung kotak pembatas gabungan dari daftar layer terpilih saat ini.
fn compute_selection_bounds(
    document: Option<&Document>,
    selected_layers: &[LayerId],
) -> Option<(f64, f64, f64, f64)> {
    let doc = document?;
    let items: Vec<(LayerId, LayerTransformSpec)> = selected_layers
        .iter()
        .filter_map(|&id| {
            let l = doc.layer_by_id(id)?;
            Some((
                id,
                LayerTransformSpec {
                    x_mm: l.x_mm,
                    y_mm: l.y_mm,
                    width_mm: l.width_mm,
                    height_mm: l.height_mm,
                    rotation_quarter: l.rotation_quarter,
                    flip_h: l.flip_h,
                    flip_v: l.flip_v,
                },
            ))
        })
        .collect();
    group_bounds_mm(&items)
}

/// Input angka presisi dalam satuan global (`mm` / `cm` / `m`) — menyimpan nilai asli dalam milimeter.
fn draw_labeled_unit_input(
    ui: &mut egui::Ui,
    avail_w: f32,
    label: &str,
    value_mm: &mut f64,
    id_salt: &str,
) -> bool {
    let unit = current_display_unit();
    let mut disp = unit.from_mm(*value_mm);
    let mut changed = false;
    const LABEL_W: f32 = 20.0;
    const SUFFIX_W: f32 = 24.0;
    const GAP: f32 = 5.0;
    let input_w = (avail_w - LABEL_W - SUFFIX_W - 2.0 * GAP)
        .floor()
        .clamp(60.0, 150.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
        ui.spacing_mut().interact_size = Vec2::new(input_w, 22.0);

        ui.add_sized(
            Vec2::new(LABEL_W, 22.0),
            egui::Label::new(
                RichText::new(label)
                    .size(11.5)
                    .color(theme::text_secondary()),
            ),
        );

        let min_u = unit.from_mm(-5000.0);
        let max_u = unit.from_mm(5000.0);
        let resp = ui.push_id(id_salt, |ui| {
            ui.add_sized(
                Vec2::new(input_w, 22.0),
                egui::DragValue::new(&mut disp)
                    .speed(unit.drag_speed())
                    .fixed_decimals(unit.decimals().max(2))
                    .range(min_u..=max_u),
            )
        });
        if resp.inner.changed() {
            *value_mm = unit.to_mm(disp);
            changed = true;
        }

        ui.add_sized(
            Vec2::new(SUFFIX_W, 22.0),
            egui::Label::new(
                RichText::new(unit.short_label())
                    .size(11.0)
                    .color(theme::text_muted()),
            ),
        );
    });

    changed
}

/// Input angka presisi terkunci tepat dalam `avail_w` (tidak pernah mendorong lebar sidebar).
fn draw_labeled_mm_input(
    ui: &mut egui::Ui,
    avail_w: f32,
    label: &str,
    value: &mut f64,
    suffix: &str,
    id_salt: &str,
) -> bool {
    let mut changed = false;
    const LABEL_W: f32 = 20.0;
    const SUFFIX_W: f32 = 24.0;
    const GAP: f32 = 5.0;
    let input_w = (avail_w - LABEL_W - SUFFIX_W - 2.0 * GAP)
        .floor()
        .clamp(60.0, 150.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
        ui.spacing_mut().interact_size = Vec2::new(input_w, 22.0);

        ui.add_sized(
            Vec2::new(LABEL_W, 22.0),
            egui::Label::new(
                RichText::new(label)
                    .size(11.5)
                    .color(theme::text_secondary()),
            ),
        );

        let resp = ui.push_id(id_salt, |ui| {
            ui.add_sized(
                Vec2::new(input_w, 22.0),
                egui::DragValue::new(value)
                    .speed(0.5)
                    .fixed_decimals(2)
                    .range(-5000.0..=5000.0),
            )
        });
        if resp.inner.changed() {
            changed = true;
        }

        ui.add_sized(
            Vec2::new(SUFFIX_W, 22.0),
            egui::Label::new(RichText::new(suffix).size(11.0).color(theme::text_muted())),
        );
    });

    changed
}

/// Menggambar kotak **9-titik Anchor (3×3)** interaktif + diagram arah kecil di sebelah kanan (persis referensi).
fn draw_anchor_grid_with_preview(
    ui: &mut egui::Ui,
    anchor: &mut Anchor9,
    show_direction_arrows: bool,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.add_space(6.0);

        // --- Kiri: Grid 3×3 Anchor Interaktif (52 × 52 px) ---
        let grid_sz = Vec2::splat(52.0);
        let (grid_rect, _) = ui.allocate_exact_size(grid_sz, Sense::hover());
        let p = ui.painter();

        // Bingkai kotak tipis menghubungkan 9 titik
        let frame_rect = grid_rect.shrink(6.0);
        p.rect_stroke(
            frame_rect,
            1.0,
            Stroke::new(1.0, theme::border_strong()),
            egui::StrokeKind::Inside,
        );

        let step_x = frame_rect.width() * 0.5;
        let step_y = frame_rect.height() * 0.5;

        for (r_idx, row) in Anchor9::GRID.iter().enumerate() {
            for (c_idx, &anc) in row.iter().enumerate() {
                let pt = Pos2::new(
                    frame_rect.min.x + c_idx as f32 * step_x,
                    frame_rect.min.y + r_idx as f32 * step_y,
                );
                let hit = Rect::from_center_size(pt, Vec2::splat(15.0));
                let resp = ui
                    .interact(
                        hit,
                        ui.scope_id().with(("anchor9_pt", r_idx, c_idx)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);

                let selected = *anchor == anc;
                if selected {
                    p.circle_filled(pt, 5.2, theme::accent_amber());
                    p.circle_stroke(pt, 5.2, Stroke::new(1.0, Color32::WHITE));
                } else {
                    let sq = Rect::from_center_size(pt, Vec2::splat(8.5));
                    p.rect_filled(
                        sq,
                        1.5,
                        if resp.hovered() {
                            theme::accent_amber_fill()
                        } else {
                            theme::bg_control_hover()
                        },
                    );
                    p.rect_stroke(
                        sq,
                        1.5,
                        Stroke::new(
                            1.0,
                            if resp.hovered() {
                                theme::accent_amber()
                            } else {
                                theme::text_secondary()
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                }

                if resp.clicked() {
                    *anchor = anc;
                    changed = true;
                }
            }
        }

        // --- Kanan: Ikon Diagram Arah / Anchor Visual (persis ilustrasi kecil di screenshot referensi) ---
        let (diag_rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
        let dp = ui.painter();
        let center = diag_rect.center();
        let obj_rect = Rect::from_center_size(center, Vec2::splat(22.0));
        dp.rect_filled(
            obj_rect,
            2.0,
            Color32::from_rgba_unmultiplied(128, 138, 224, 110),
        );
        dp.rect_stroke(
            obj_rect,
            2.0,
            Stroke::new(1.0, Color32::from_rgb(148, 160, 236)),
            egui::StrokeKind::Inside,
        );

        let (sx, sy) = anchor.direction_sign();
        if show_direction_arrows && (sx != 0 || sy != 0) {
            let dir = Vec2::new(f32::from(sx), f32::from(sy)).normalized();
            let p0 = center;
            let p1 = center + dir * 21.0;
            let arrow_col = theme::accent_amber();
            dp.line_segment([p0, p1], Stroke::new(1.8, arrow_col));
            let perp = Vec2::new(-dir.y, dir.x);
            let head = vec![p1, p1 - dir * 5.5 + perp * 3.5, p1 - dir * 5.5 - perp * 3.5];
            dp.add(egui::Shape::convex_polygon(head, arrow_col, Stroke::NONE));
        } else {
            // 4 panah netral di tengah (tanda posisi diam/jangkar)
            let axis_col = theme::text_secondary();
            dp.line_segment(
                [center - Vec2::new(18.0, 0.0), center + Vec2::new(18.0, 0.0)],
                Stroke::new(1.0, axis_col),
            );
            dp.line_segment(
                [center - Vec2::new(0.0, 18.0), center + Vec2::new(0.0, 18.0)],
                Stroke::new(1.0, axis_col),
            );
            let (fx, fy) = anchor.factors();
            let dot = Pos2::new(
                obj_rect.min.x + fx as f32 * obj_rect.width(),
                obj_rect.min.y + fy as f32 * obj_rect.height(),
            );
            dp.circle_filled(dot, 3.2, theme::accent_amber());
        }
    });

    changed
}
