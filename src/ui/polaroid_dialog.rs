//! Dialog Bingkai Cetak **Polaroid** (Mode Tambah Slot Baru & Mode Edit Layer Terpilih).
//! Menggunakan gaya *Two-Tone Shell* netral seragam dengan dialog DM Studio lainnya,
//! lengkap dengan pratinjau kartu Polaroid live, preset studio (2R, Instax Mini/Square/Wide, Klasik, Kustom),
//! warna kertas bingkai + Color Picker, garis tepi potong halus, serta caption dagu bawah.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::{Document, LayerId, MIN_LAYER_MM};
use crate::core::i18n::tr;
use crate::core::layout::{
    AutoLayoutOptions, OccupiedRectMm, compute_continue_grid_positions,
    compute_grid_repeat_positions, max_grid_capacity,
};
use crate::core::polaroid::{
    POLAROID_COLOR_SWATCHES, POLAROID_OUTER_BORDER_RGBA, PolaroidFrame, PolaroidPreset,
};
use crate::core::text::TextAlign;
use crate::core::units::current_display_unit;
use crate::ui::fonts::text_font_id;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;
use crate::ui::tool_options_bar::show_font_family_picker;

/// Mode operasi Dialog Polaroid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolaroidDialogMode {
    /// Menambahkan 1..N slot Placeholder Polaroid baru pada kertas dokumen aktif.
    AddSlots,
    /// Memasang, mengubah, atau melepas bingkai Polaroid pada layer terpilih.
    EditSelected {
        layer_ids: Vec<LayerId>,
        already_has_polaroid: bool,
    },
}

/// Target pemilihan warna bebas lewat Color Picker 4 Mode dari Dialog Polaroid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolaroidColorPickTarget {
    FramePaper,
    CaptionText,
}

/// Hasil aksi keluar dari Dialog Polaroid menuju `DmStudioApp`.
#[derive(Debug, Clone)]
pub enum PolaroidDialogResult {
    None,
    Cancelled,
    AddSlots {
        preset_label: String,
        width_mm: f64,
        height_mm: f64,
        positions_mm: Vec<(f64, f64)>,
        frame: PolaroidFrame,
    },
    ApplyToSelected {
        layer_ids: Vec<LayerId>,
        frame: PolaroidFrame,
    },
    RemoveFromSelected {
        layer_ids: Vec<LayerId>,
    },
    OpenColorPicker {
        target: PolaroidColorPickTarget,
        initial_rgba: [u8; 4],
    },
}

/// State persisten Dialog Polaroid.
#[derive(Debug, Clone)]
pub struct PolaroidDialog {
    pub open: bool,
    mode: PolaroidDialogMode,
    frame: PolaroidFrame,
    slot_count: usize,
    gap_mm: f64,
    center_grid: bool,
    avoid_overlap: bool,
    error_message: Option<String>,
}

impl Default for PolaroidDialog {
    fn default() -> Self {
        Self {
            open: false,
            mode: PolaroidDialogMode::AddSlots,
            frame: PolaroidFrame::from_preset(PolaroidPreset::Polaroid2R),
            slot_count: 1,
            gap_mm: 4.0,
            center_grid: true,
            avoid_overlap: true,
            error_message: None,
        }
    }
}

impl PolaroidDialog {
    /// Membuka dialog untuk **menambah slot Polaroid baru** pada dokumen aktif.
    pub fn open_add_slots(&mut self, document: &Document) {
        self.mode = PolaroidDialogMode::AddSlots;
        self.avoid_overlap = !document.layers.is_empty();
        self.error_message = None;
        self.open = true;
    }

    /// Membuka dialog untuk **memasang / mengedit bingkai Polaroid** pada layer terpilih.
    pub fn open_edit_selected(&mut self, layer_ids: Vec<LayerId>, existing: Option<PolaroidFrame>) {
        let already_has_polaroid = existing.is_some();
        if let Some(f) = existing {
            self.frame = f.sanitized();
        }
        self.mode = PolaroidDialogMode::EditSelected {
            layer_ids,
            already_has_polaroid,
        };
        self.error_message = None;
        self.open = true;
    }

    /// Menerapkan warna baru dari Color Picker 4 Mode.
    pub fn apply_picked_color(&mut self, target: PolaroidColorPickTarget, rgba: [u8; 4]) {
        match target {
            PolaroidColorPickTarget::FramePaper => self.frame.frame_color = rgba,
            PolaroidColorPickTarget::CaptionText => self.frame.caption_color = rgba,
        }
    }

    /// Menampilkan modal Dialog Polaroid.
    pub fn show(&mut self, ctx: &egui::Context, document: &Document) -> PolaroidDialogResult {
        if !self.open {
            return PolaroidDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));
        let mut remove_requested = false;
        let mut pick_color: Option<(PolaroidColorPickTarget, [u8; 4])> = None;

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("polaroid_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            });

        let is_add_mode = matches!(self.mode, PolaroidDialogMode::AddSlots);
        let already_has_polaroid = matches!(
            self.mode,
            PolaroidDialogMode::EditSelected {
                already_has_polaroid: true,
                ..
            }
        );

        let area = document.printable_area_mm();
        let slot_w = self.frame.base_width_mm.max(20.0);
        let slot_h = self.frame.base_height_mm.max(20.0);
        let (cols, rows, max_total) = max_grid_capacity(slot_w, slot_h, area, self.gap_mm);
        let upper = max_total.max(1);
        self.slot_count = self.slot_count.clamp(1, upper);

        let p = theme::palette();
        let unit = current_display_unit();
        let mut window_open = true;
        let title_key = if is_add_mode {
            "polaroid.title_add"
        } else {
            "polaroid.title_edit"
        };
        let dialog_title = format!("{}  {}", icons::FRAME_CORNERS, tr(title_key));

        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("polaroid_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([560.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }

                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;

                    // --- BARIS UTAMA: Kiri (Kontrol) + Kanan (Pratinjau Kartu Polaroid Live) ---
                    ui.horizontal_top(|ui| {
                        let preview_w = 136.0_f32;
                        let controls_w = (ui.available_width() - preview_w - 14.0).max(320.0);

                        // Kolom Kiri: Preset, Dimensi, Warna, Caption
                        ui.vertical(|ui| {
                            ui.set_width(controls_w);
                            ui.spacing_mut().item_spacing.y = 7.0;

                            // 1. Preset Ukuran Polaroid
                            ui.label(
                                RichText::new(tr("polaroid.section_preset"))
                                    .size(10.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                for preset in PolaroidPreset::ALL {
                                    let active = self.frame.preset == preset;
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
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(preset.short_label())
                                                    .size(11.0)
                                                    .color(col),
                                            )
                                            .fill(fill)
                                            .stroke(stroke)
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            ))
                                            .min_size(Vec2::new(0.0, 24.0)),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(preset.detailed_label())
                                        .clicked()
                                    {
                                        self.frame.preset = preset;
                                        if preset != PolaroidPreset::Custom {
                                            let (ow, oh) = preset.outer_size_mm();
                                            let (bt, bs, bb) = preset.borders_mm();
                                            self.frame.base_width_mm = ow;
                                            self.frame.base_height_mm = oh;
                                            self.frame.border_top_mm = bt;
                                            self.frame.border_side_mm = bs;
                                            self.frame.border_bottom_mm = bb;
                                        }
                                        self.error_message = None;
                                    }
                                }
                            });

                            // Jika Kustom: input ukuran luar & ketebalan bingkai dalam mm/unit aktif
                            if self.frame.preset == PolaroidPreset::Custom {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let mut bw = unit.from_mm(self.frame.base_width_mm);
                                    let mut bh = unit.from_mm(self.frame.base_height_mm);
                                    ui.label(
                                        RichText::new(tr("opt.w_short"))
                                            .size(11.0)
                                            .color(p.text_muted),
                                    );
                                    if ui
                                        .add_sized(
                                            Vec2::new(72.0, 22.0),
                                            egui::DragValue::new(&mut bw)
                                                .range(unit.from_mm(25.0)..=unit.from_mm(400.0))
                                                .speed(unit.drag_speed())
                                                .fixed_decimals(unit.decimals())
                                                .suffix(unit.suffix()),
                                        )
                                        .changed()
                                    {
                                        self.frame.base_width_mm =
                                            unit.to_mm(bw).clamp(25.0, 400.0);
                                    }
                                    ui.label(
                                        RichText::new(tr("opt.h_short"))
                                            .size(11.0)
                                            .color(p.text_muted),
                                    );
                                    if ui
                                        .add_sized(
                                            Vec2::new(72.0, 22.0),
                                            egui::DragValue::new(&mut bh)
                                                .range(unit.from_mm(25.0)..=unit.from_mm(400.0))
                                                .speed(unit.drag_speed())
                                                .fixed_decimals(unit.decimals())
                                                .suffix(unit.suffix()),
                                        )
                                        .changed()
                                    {
                                        self.frame.base_height_mm =
                                            unit.to_mm(bh).clamp(25.0, 400.0);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let mut bt = self.frame.border_top_mm;
                                    let mut bs = self.frame.border_side_mm;
                                    let mut bb = self.frame.border_bottom_mm;
                                    ui.label(
                                        RichText::new(tr("polaroid.border_top"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    if ui
                                        .add_sized(
                                            Vec2::new(56.0, 22.0),
                                            egui::DragValue::new(&mut bt)
                                                .range(1.0..=40.0)
                                                .speed(0.2)
                                                .fixed_decimals(1)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        self.frame.border_top_mm = bt;
                                    }
                                    ui.label(
                                        RichText::new(tr("polaroid.border_side"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    if ui
                                        .add_sized(
                                            Vec2::new(56.0, 22.0),
                                            egui::DragValue::new(&mut bs)
                                                .range(1.0..=40.0)
                                                .speed(0.2)
                                                .fixed_decimals(1)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        self.frame.border_side_mm = bs;
                                    }
                                    ui.label(
                                        RichText::new(tr("polaroid.border_bottom"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                    if ui
                                        .add_sized(
                                            Vec2::new(58.0, 22.0),
                                            egui::DragValue::new(&mut bb)
                                                .range(2.0..=80.0)
                                                .speed(0.2)
                                                .fixed_decimals(1)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        self.frame.border_bottom_mm = bb;
                                    }
                                });
                            }

                            ui.separator();

                            // 2. Warna Kertas Bingkai + Garis Tepi Halus
                            ui.label(
                                RichText::new(tr("polaroid.section_paper"))
                                    .size(10.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for (name_key, paper_rgba, text_rgba) in POLAROID_COLOR_SWATCHES {
                                    let active = self.frame.frame_color == paper_rgba;
                                    let col = Color32::from_rgba_unmultiplied(
                                        paper_rgba[0],
                                        paper_rgba[1],
                                        paper_rgba[2],
                                        paper_rgba[3],
                                    );
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(theme::CONTROL_RADIUS),
                                        col,
                                    );
                                    ui.painter().rect_stroke(
                                        r,
                                        CornerRadius::same(theme::CONTROL_RADIUS),
                                        if active {
                                            Stroke::new(2.0, p.accent_amber)
                                        } else {
                                            Stroke::new(1.0, p.border_strong)
                                        },
                                        StrokeKind::Outside,
                                    );
                                    if resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(tr(name_key))
                                        .clicked()
                                    {
                                        self.frame.frame_color = paper_rgba;
                                        self.frame.caption_color = text_rgba;
                                    }
                                }

                                if ui
                                    .add(theme::bar_button(format!(
                                        "{} {}",
                                        icons::PALETTE,
                                        tr("polaroid.custom_color")
                                    )))
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    pick_color = Some((
                                        PolaroidColorPickTarget::FramePaper,
                                        self.frame.frame_color,
                                    ));
                                }
                            });

                            ui.checkbox(
                                &mut self.frame.outer_border,
                                RichText::new(tr("polaroid.outer_border"))
                                    .size(11.5)
                                    .color(p.text_primary),
                            );

                            ui.separator();

                            // 3. Caption di Dagu Bawah (opsional)
                            ui.label(
                                RichText::new(tr("polaroid.section_caption"))
                                    .size(10.5)
                                    .strong()
                                    .color(p.text_secondary),
                            );
                            ui.add_sized(
                                Vec2::new(controls_w, 24.0),
                                egui::TextEdit::singleline(&mut self.frame.caption)
                                    .hint_text(tr("polaroid.caption_hint")),
                            );

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                // Pilih font sistem dengan sampel huruf nyata
                                let cap_sample = self.frame.caption.clone();
                                let mut picked_fam: Option<String> = None;
                                show_font_family_picker(
                                    ui,
                                    "polaroid_caption_font",
                                    &mut self.frame.caption_font_family,
                                    |face| {
                                        picked_fam = Some(face.family.clone());
                                    },
                                    Some(cap_sample.as_str()),
                                    125.0,
                                );
                                if let Some(fam) = picked_fam {
                                    self.frame.caption_font_family = fam;
                                }

                                ui.add_sized(
                                    Vec2::new(56.0, 22.0),
                                    egui::DragValue::new(&mut self.frame.caption_font_size_pt)
                                        .range(5.0..=36.0)
                                        .speed(0.2)
                                        .fixed_decimals(1)
                                        .suffix(" pt"),
                                );

                                // Perataan Kiri / Tengah / Kanan
                                for (align, icon) in [
                                    (TextAlign::Left, icons::TEXT_ALIGN_LEFT),
                                    (TextAlign::Center, icons::TEXT_ALIGN_CENTER),
                                    (TextAlign::Right, icons::TEXT_ALIGN_RIGHT),
                                ] {
                                    let active = self.frame.caption_align == align;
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
                                    if ui
                                        .add_sized(
                                            Vec2::splat(24.0),
                                            egui::Button::new(
                                                RichText::new(icon).size(12.0).color(col),
                                            )
                                            .fill(fill)
                                            .stroke(stroke)
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.frame.caption_align = align;
                                    }
                                }

                                // Warna teks caption
                                let tc = self.frame.caption_color;
                                let (cr, cresp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                ui.painter().rect_filled(
                                    cr,
                                    CornerRadius::same(theme::CONTROL_RADIUS),
                                    Color32::from_rgba_unmultiplied(tc[0], tc[1], tc[2], tc[3]),
                                );
                                ui.painter().rect_stroke(
                                    cr,
                                    CornerRadius::same(theme::CONTROL_RADIUS),
                                    Stroke::new(1.0, p.border_strong),
                                    StrokeKind::Outside,
                                );
                                if cresp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(tr("polaroid.caption_color_tip"))
                                    .clicked()
                                {
                                    pick_color = Some((
                                        PolaroidColorPickTarget::CaptionText,
                                        self.frame.caption_color,
                                    ));
                                }
                            });
                        });

                        ui.add_space(6.0);

                        // Kolom Kanan: Pratinjau Mini Kartu Polaroid Live
                        ui.vertical_centered(|ui| {
                            ui.set_width(preview_w);
                            draw_live_polaroid_preview(ui, &self.frame, preview_w, 168.0);
                            ui.add_space(4.0);
                            let (ww, wh) = self
                                .frame
                                .clone()
                                .sanitized()
                                .photo_window_mm(
                                    0.0,
                                    0.0,
                                    self.frame.base_width_mm,
                                    self.frame.base_height_mm,
                                    0,
                                )
                                .2
                                .max(1.0)
                                .round()
                                .to_string()
                                .pipe_pair(
                                    self.frame
                                        .clone()
                                        .sanitized()
                                        .photo_window_mm(
                                            0.0,
                                            0.0,
                                            self.frame.base_width_mm,
                                            self.frame.base_height_mm,
                                            0,
                                        )
                                        .3
                                        .max(1.0)
                                        .round()
                                        .to_string(),
                                );
                            ui.label(
                                RichText::new(format!(
                                    "{:.0}×{:.0} mm\n({}: {ww}×{wh} mm)",
                                    self.frame.base_width_mm,
                                    self.frame.base_height_mm,
                                    tr("polaroid.window_short")
                                ))
                                .size(10.0)
                                .color(p.text_muted),
                            );
                        });
                    });

                    // --- 4. Opsi Penempatan Grid (khusus Mode Tambah Slot) ---
                    if is_add_mode {
                        ui.separator();
                        egui::Grid::new("polaroid_add_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(tr("ph.slot_count"));
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        Vec2::new(62.0, 22.0),
                                        egui::DragValue::new(&mut self.slot_count)
                                            .range(1..=upper)
                                            .speed(0.2),
                                    );
                                    if ui
                                        .add(theme::bar_button(tr("ph.one_slot")))
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.slot_count = 1;
                                    }
                                    if max_total > 0
                                        && ui
                                            .add(theme::bar_button(format!(
                                                "{} ({max_total})",
                                                tr("ph.fill_full")
                                            )))
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        self.slot_count = max_total;
                                    }
                                });
                                ui.end_row();

                                ui.label(tr("ph.gap"));
                                ui.horizontal(|ui| {
                                    let mut gap_disp = unit.from_mm(self.gap_mm);
                                    if ui
                                        .add_sized(
                                            Vec2::new(80.0, 22.0),
                                            egui::DragValue::new(&mut gap_disp)
                                                .range(0.0..=unit.from_mm(40.0))
                                                .speed(unit.drag_speed())
                                                .fixed_decimals(unit.decimals())
                                                .suffix(unit.suffix()),
                                        )
                                        .changed()
                                    {
                                        self.gap_mm = unit.to_mm(gap_disp).clamp(0.0, 40.0);
                                    }
                                    ui.label(
                                        RichText::new(format!("({cols}×{rows} = {max_total})"))
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                });
                                ui.end_row();
                            });

                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.center_grid, tr("al.center"));
                            ui.checkbox(&mut self.avoid_overlap, tr("ph.avoid_overlap"));
                        });
                    }

                    if let Some(err) = &self.error_message {
                        ui.label(RichText::new(err).size(11.0).color(p.icon_coral));
                    }

                    ui.add_space(6.0);

                    // --- 5. Footer Tombol Netral ---
                    ui.horizontal(|ui| {
                        if !is_add_mode
                            && already_has_polaroid
                            && ui
                                .add(theme::cancel_button(format!(
                                    "{} {}",
                                    icons::TRASH,
                                    tr("polaroid.remove_frame")
                                )))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                        {
                            remove_requested = true;
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let confirm_label = if is_add_mode {
                                format!("{} {}", icons::CHECK, tr("polaroid.add_btn"))
                            } else {
                                format!("{} {}", icons::CHECK, tr("common.apply"))
                            };
                            if ui
                                .add(theme::confirm_button(confirm_label))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                submit_requested = true;
                            }
                            if ui
                                .add(theme::cancel_button(tr("common.cancel")))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                cancel_requested = true;
                            }
                        });
                    });
                });
            });

        if let Some((target, initial_rgba)) = pick_color {
            return PolaroidDialogResult::OpenColorPicker {
                target,
                initial_rgba,
            };
        }

        if !window_open || cancel_requested {
            self.open = false;
            return PolaroidDialogResult::Cancelled;
        }

        if remove_requested && let PolaroidDialogMode::EditSelected { layer_ids, .. } = &self.mode {
            let ids = layer_ids.clone();
            self.open = false;
            return PolaroidDialogResult::RemoveFromSelected { layer_ids: ids };
        }

        if submit_requested {
            let clean_frame = self.frame.clone().sanitized();
            match &self.mode {
                PolaroidDialogMode::AddSlots => {
                    let w = clean_frame.base_width_mm.max(MIN_LAYER_MM);
                    let h = clean_frame.base_height_mm.max(MIN_LAYER_MM);
                    let positions = if self.avoid_overlap && !document.layers.is_empty() {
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
                        let anchor = OccupiedRectMm {
                            x: area.x - w - self.gap_mm,
                            y: area.y,
                            width: w,
                            height: h,
                        };
                        compute_continue_grid_positions(
                            anchor,
                            self.slot_count,
                            &occupied,
                            area,
                            self.gap_mm,
                        )
                    } else {
                        compute_grid_repeat_positions(
                            w,
                            h,
                            self.slot_count,
                            area,
                            AutoLayoutOptions {
                                gap_mm: self.gap_mm,
                                center_in_printable_area: self.center_grid,
                            },
                        )
                    };

                    if positions.is_empty() {
                        self.error_message = Some(tr("ph.err.too_big"));
                    } else {
                        let preset_label = clean_frame.preset.short_label();
                        self.open = false;
                        return PolaroidDialogResult::AddSlots {
                            preset_label,
                            width_mm: w,
                            height_mm: h,
                            positions_mm: positions,
                            frame: clean_frame,
                        };
                    }
                }
                PolaroidDialogMode::EditSelected { layer_ids, .. } => {
                    let ids = layer_ids.clone();
                    self.open = false;
                    return PolaroidDialogResult::ApplyToSelected {
                        layer_ids: ids,
                        frame: clean_frame,
                    };
                }
            }
        }

        PolaroidDialogResult::None
    }
}

trait PipePair: Sized {
    fn pipe_pair(self, other: Self) -> (Self, Self) {
        (self, other)
    }
}
impl PipePair for String {}

/// Menggambar pratinjau kartu Polaroid proporsional secara live di sisi kanan dialog.
fn draw_live_polaroid_preview(ui: &mut egui::Ui, frame: &PolaroidFrame, box_w: f32, box_h: f32) {
    let p = theme::palette();
    let (well_rect, _) = ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(
        well_rect,
        CornerRadius::same(theme::CONTROL_RADIUS),
        p.bg_canvas,
    );
    painter.rect_stroke(
        well_rect,
        CornerRadius::same(theme::CONTROL_RADIUS),
        Stroke::new(1.0, p.border_subtle),
        StrokeKind::Inside,
    );

    let clean = frame.clone().sanitized();
    let pad = 12.0;
    let avail_w = (well_rect.width() - pad * 2.0).max(24.0);
    let avail_h = (well_rect.height() - pad * 2.0).max(24.0);
    let scale = (avail_w / clean.base_width_mm as f32).min(avail_h / clean.base_height_mm as f32);
    let card_size = Vec2::new(
        clean.base_width_mm as f32 * scale,
        clean.base_height_mm as f32 * scale,
    );
    let card_rect = Rect::from_center_size(well_rect.center(), card_size);

    // Bayangan halus kartu
    painter.rect_filled(
        card_rect.translate(Vec2::new(2.0, 3.0)),
        0.0,
        Color32::from_black_alpha(70),
    );
    // Kertas Polaroid
    let fc = clean.frame_color;
    painter.rect_filled(
        card_rect,
        0.0,
        Color32::from_rgba_unmultiplied(fc[0], fc[1], fc[2], fc[3]),
    );
    if clean.outer_border {
        let bc = POLAROID_OUTER_BORDER_RGBA;
        painter.rect_stroke(
            card_rect,
            0.0,
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(bc[0], bc[1], bc[2], bc[3]),
            ),
            StrokeKind::Inside,
        );
    }

    // Jendela foto dalam
    let (wx, wy, ww, wh) =
        clean.photo_window_mm(0.0, 0.0, clean.base_width_mm, clean.base_height_mm, 0);
    let win_rect = Rect::from_min_size(
        Pos2::new(
            card_rect.min.x + wx as f32 * scale,
            card_rect.min.y + wy as f32 * scale,
        ),
        Vec2::new(ww as f32 * scale, wh as f32 * scale),
    );
    painter.rect_filled(win_rect, 0.0, Color32::from_rgb(206, 214, 224));
    painter.rect_stroke(
        win_rect,
        0.0,
        Stroke::new(0.8, Color32::from_black_alpha(45)),
        StrokeKind::Inside,
    );

    // Caption di dagu bawah
    let caption = clean.caption.trim();
    if !caption.is_empty() {
        let (cx, cy, cw, ch) =
            clean.caption_rect_mm(0.0, 0.0, clean.base_width_mm, clean.base_height_mm, 0);
        let cap_rect = Rect::from_min_size(
            Pos2::new(
                card_rect.min.x + cx as f32 * scale,
                card_rect.min.y + cy as f32 * scale,
            ),
            Vec2::new(cw as f32 * scale, ch as f32 * scale),
        );
        let font_px = (clean.caption_font_size_pt * 0.3527 * scale)
            .clamp(5.0, (cap_rect.height() * 0.65).max(5.0));
        let font_id = text_font_id(ui.ctx(), &clean.caption_font_family, "Regular", font_px);
        let tc = clean.caption_color;
        let col = Color32::from_rgba_unmultiplied(tc[0], tc[1], tc[2], tc[3]);
        let (align, ax) = match clean.caption_align {
            TextAlign::Left => (Align2::LEFT_CENTER, cap_rect.min.x + 2.0),
            TextAlign::Center => (Align2::CENTER_CENTER, cap_rect.center().x),
            TextAlign::Right => (Align2::RIGHT_CENTER, cap_rect.max.x - 2.0),
        };
        painter.with_clip_rect(cap_rect).text(
            Pos2::new(ax, cap_rect.center().y),
            align,
            caption,
            font_id,
            col,
        );
    } else {
        painter.text(
            win_rect.center(),
            Align2::CENTER_CENTER,
            format!("{:.0}×{:.0}", ww, wh),
            FontId::proportional(9.5),
            Color32::from_rgb(95, 105, 120),
        );
    }
}
