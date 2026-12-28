//! Dialog Susun Otomatis (Auto-Layout):
//! 1) Lanjut di Ruang Kosong: meneruskan duplikat dari foto terakhir yang diklik secara horizontal
//!    di area kosong kertas tanpa menumpuk foto lain.
//! 2) Perbanyak dari Awal: memperbanyak 1 foto terpilih dalam bentuk grid penuh dari awal.
//! 3) Susun Semua Layer: menata ulang seluruh layer aktif rapi di dalam margin.

use eframe::egui::{self, Align2, Color32, RichText};
use egui_phosphor::regular as icons;

use crate::core::document::{Document, LayerId};
use crate::core::i18n::tr;
use crate::core::layout::{
    AutoLayoutOptions, OccupiedRectMm, compute_continue_grid_positions,
    compute_grid_repeat_positions, compute_shelf_layout, max_continue_grid_capacity,
    max_grid_capacity,
};
use crate::core::units::current_display_unit;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Mode susun otomatis di dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoLayoutMode {
    ContinueFromSelected,
    RepeatSelected,
    ArrangeAll,
}

/// Hasil konfirmasi Dialog Susun Otomatis.
#[derive(Debug, Clone)]
pub enum AutoLayoutDialogResult {
    None,
    Cancelled,
    ApplyShelf {
        placements: Vec<(LayerId, f64, f64)>,
        overflow_count: usize,
        enable_cut_marks: bool,
    },
    ApplyGridRepeat {
        source_layer_id: LayerId,
        positions_mm: Vec<(f64, f64)>,
        enable_cut_marks: bool,
    },
    AppendGridCopies {
        source_layer_id: LayerId,
        new_positions_mm: Vec<(f64, f64)>,
        enable_cut_marks: bool,
    },
}

/// State internal Dialog Susun Otomatis.
#[derive(Debug, Clone)]
pub struct AutoLayoutDialog {
    pub open: bool,
    mode: AutoLayoutMode,
    gap_mm: f64,
    center_in_area: bool,
    repeat_count: usize,
    add_count: usize,
    enable_cut_marks: bool,
    error_message: Option<String>,
}

impl Default for AutoLayoutDialog {
    fn default() -> Self {
        Self {
            open: false,
            mode: AutoLayoutMode::RepeatSelected,
            gap_mm: 3.0,
            center_in_area: true,
            repeat_count: 8,
            add_count: 4,
            enable_cut_marks: true,
            error_message: None,
        }
    }
}

impl AutoLayoutDialog {
    /// Membuka dialog Susun Otomatis dengan mode awal cerdas:
    /// - Jika sudah ada > 1 layer di kertas dan ada layer terpilih: pilih **Lanjut di Ruang Kosong**
    ///   agar duplikat meneruskan rapi di area kosong tanpa menumpuk.
    /// - Jika baru ada 1 layer dan terpilih: pilih **Perbanyak dari Awal**.
    /// - Jika tidak ada layer terpilih: pilih **Susun Semua Layer**.
    pub fn open_for(&mut self, document: &Document, selected_layer: Option<LayerId>) {
        let visible_count = document.layers.iter().filter(|l| l.visible).count();
        let selected_unlocked = selected_layer
            .and_then(|id| document.layer_by_id(id))
            .is_some_and(|l| !l.locked);

        self.mode = if selected_unlocked && visible_count > 1 {
            AutoLayoutMode::ContinueFromSelected
        } else if selected_unlocked {
            AutoLayoutMode::RepeatSelected
        } else {
            AutoLayoutMode::ArrangeAll
        };
        self.enable_cut_marks = document.cut_marks.enabled;
        self.error_message = None;
        self.open = true;
    }

    /// Menampilkan dialog modal jika sedang terbuka.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        selected_layer: Option<LayerId>,
    ) -> AutoLayoutDialogResult {
        if !self.open {
            return AutoLayoutDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("auto_layout_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(130));
            });

        let area = document.printable_area_mm();
        let selected_valid = selected_layer
            .and_then(|id| document.layer_by_id(id))
            .filter(|l| !l.locked);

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

        let anchor_rect = selected_valid.map(|l| OccupiedRectMm {
            x: l.x_mm,
            y: l.y_mm,
            width: l.width_mm,
            height: l.height_mm,
        });

        let mut window_open = true;
        let dialog_title = format!("{}  {}", icons::GRID_FOUR, tr("al.window_title"));
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("auto_layout_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([475.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;

                // Pilih mode (3 tab mode)
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.mode == AutoLayoutMode::ContinueFromSelected,
                            format!("{} {}", icons::PLUS_CIRCLE, tr("al.tab.continue")),
                        )
                        .clicked()
                    {
                        self.mode = AutoLayoutMode::ContinueFromSelected;
                        self.error_message = None;
                    }
                    if ui
                        .selectable_label(
                            self.mode == AutoLayoutMode::RepeatSelected,
                            tr("al.tab.grid"),
                        )
                        .clicked()
                    {
                        self.mode = AutoLayoutMode::RepeatSelected;
                        self.error_message = None;
                    }
                    if ui
                        .selectable_label(
                            self.mode == AutoLayoutMode::ArrangeAll,
                            tr("al.tab.shelf"),
                        )
                        .clicked()
                    {
                        self.mode = AutoLayoutMode::ArrangeAll;
                        self.error_message = None;
                    }
                });

                ui.separator();

                // Pengaturan jarak & jumlah
                egui::Grid::new("auto_layout_opts_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(tr("al.gap"));
                        let unit = current_display_unit();
                        let mut gap_disp = unit.from_mm(self.gap_mm);
                        if ui
                            .add(
                                egui::DragValue::new(&mut gap_disp)
                                    .speed(unit.drag_speed())
                                    .range(0.0..=unit.from_mm(50.0))
                                    .fixed_decimals(unit.decimals())
                                    .suffix(unit.suffix()),
                            )
                            .changed()
                        {
                            self.gap_mm = unit.to_mm(gap_disp).clamp(0.0, 50.0);
                        }
                        ui.end_row();

                        match self.mode {
                            AutoLayoutMode::ContinueFromSelected => {
                                ui.label(tr("al.add_count"));
                                if let Some(anchor) = anchor_rect {
                                    let max_extra = max_continue_grid_capacity(
                                        anchor,
                                        &occupied,
                                        area,
                                        self.gap_mm,
                                    );
                                    let upper = max_extra.max(1);
                                    self.add_count = self.add_count.clamp(1, upper);

                                    ui.horizontal(|ui| {
                                        ui.add_enabled(
                                            max_extra > 0,
                                            egui::DragValue::new(&mut self.add_count)
                                                .speed(1)
                                                .range(1..=upper),
                                        );
                                        if ui
                                            .add_enabled(
                                                max_extra > 0,
                                                theme::bar_button(format!(
                                                    "{} ({max_extra})",
                                                    tr("al.fill_full")
                                                )),
                                            )
                                            .clicked()
                                        {
                                            self.add_count = max_extra;
                                        }
                                    });
                                } else {
                                    ui.label(
                                        RichText::new("—")
                                            .small()
                                            .color(Color32::from_rgb(235, 175, 80)),
                                    );
                                }
                                ui.end_row();
                            }
                            AutoLayoutMode::RepeatSelected => {
                                ui.label(tr("al.total_count"));
                                if let Some(layer) = selected_valid {
                                    let (cols, rows, max_total) = max_grid_capacity(
                                        layer.width_mm,
                                        layer.height_mm,
                                        area,
                                        self.gap_mm,
                                    );
                                    let upper = max_total.max(1);
                                    self.repeat_count = self.repeat_count.clamp(1, upper);

                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut self.repeat_count)
                                                .speed(1)
                                                .range(1..=upper),
                                        );
                                        if ui
                                            .add(theme::bar_button(format!(
                                                "{} ({max_total})",
                                                tr("al.fill_full")
                                            )))
                                            .on_hover_text(format!("{cols} × {rows}"))
                                            .clicked()
                                            && max_total > 0
                                        {
                                            self.repeat_count = max_total;
                                        }
                                    });
                                } else {
                                    ui.label(
                                        RichText::new("—")
                                            .small()
                                            .color(Color32::from_rgb(235, 175, 80)),
                                    );
                                }
                                ui.end_row();
                            }
                            AutoLayoutMode::ArrangeAll => {}
                        }
                    });

                if self.mode != AutoLayoutMode::ContinueFromSelected {
                    ui.checkbox(&mut self.center_in_area, tr("al.center"));
                }
                ui.checkbox(&mut self.enable_cut_marks, tr("al.cut_marks"));

                ui.separator();

                // Ringkasan preview hasil
                egui::Frame::group(ui.style())
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        match self.mode {
                            AutoLayoutMode::ContinueFromSelected => {
                                if let (Some(layer), Some(anchor)) = (selected_valid, anchor_rect) {
                                    let max_extra = max_continue_grid_capacity(
                                        anchor,
                                        &occupied,
                                        area,
                                        self.gap_mm,
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  Melanjutkan dari \"{}\" ({:.1} × {:.1} mm)",
                                            icons::INFO,
                                            layer.name,
                                            layer.width_mm,
                                            layer.height_mm
                                        ))
                                        .small(),
                                    );
                                    if max_extra > 0 {
                                        ui.label(
                                            RichText::new(format!(
                                                "Ruang kosong setelah foto ini muat hingga {max_extra} foto tambahan secara horizontal tanpa menumpuk."
                                            ))
                                            .small()
                                            .weak(),
                                        );
                                    } else {
                                        ui.colored_label(
                                            Color32::from_rgb(240, 185, 85),
                                            RichText::new(format!(
                                                "{}  Tidak ada ruang kosong tersisa setelah foto ini di dalam area cetak.",
                                                icons::WARNING
                                            ))
                                            .small(),
                                        );
                                    }
                                } else {
                                    ui.label(
                                        RichText::new(
                                            "Klik foto terakhir yang ingin dilanjutkan duplikatnya di kanvas.",
                                        )
                                        .small()
                                        .weak(),
                                    );
                                }
                            }
                            AutoLayoutMode::ArrangeAll => {
                                let items: Vec<(LayerId, f64, f64)> = document
                                    .layers
                                    .iter()
                                    .filter(|l| l.visible && !l.locked)
                                    .map(|l| (l.id, l.width_mm, l.height_mm))
                                    .collect();
                                let preview = compute_shelf_layout(
                                    &items,
                                    area,
                                    AutoLayoutOptions {
                                        gap_mm: self.gap_mm,
                                        center_in_printable_area: self.center_in_area,
                                    },
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}  {} dari {} layer aktif muat di area cetak ({:.1} × {:.1} mm).",
                                        icons::INFO,
                                        preview.placements.len(),
                                        items.len(),
                                        area.width,
                                        area.height
                                    ))
                                    .small(),
                                );
                                if preview.overflow_count > 0 {
                                    ui.colored_label(
                                        Color32::from_rgb(240, 185, 85),
                                        RichText::new(format!(
                                            "{}  {} layer tidak muat dan posisinya tidak diubah.",
                                            icons::WARNING,
                                            preview.overflow_count
                                        ))
                                        .small(),
                                    );
                                }
                            }
                            AutoLayoutMode::RepeatSelected => {
                                if let Some(layer) = selected_valid {
                                    let (cols, rows, max_total) = max_grid_capacity(
                                        layer.width_mm,
                                        layer.height_mm,
                                        area,
                                        self.gap_mm,
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  Layer \"{}\": {:.1} × {:.1} mm",
                                            icons::INFO,
                                            layer.name,
                                            layer.width_mm,
                                            layer.height_mm
                                        ))
                                        .small(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "Kapasitas area cetak: maksimal {max_total} foto ({cols} kolom × {rows} baris)."
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(
                                            "Pilih satu layer yang tidak terkunci untuk diperbanyak dalam grid.",
                                        )
                                        .small()
                                        .weak(),
                                    );
                                }
                            }
                        }
                    });

                if let Some(err) = &self.error_message {
                    ui.colored_label(
                        Color32::from_rgb(245, 110, 110),
                        format!("{}  {err}", icons::WARNING),
                    );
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
            return AutoLayoutDialogResult::Cancelled;
        }

        if submit_requested {
            let options = AutoLayoutOptions {
                gap_mm: self.gap_mm,
                center_in_printable_area: self.center_in_area,
            };
            match self.mode {
                AutoLayoutMode::ContinueFromSelected => {
                    let (Some(layer), Some(anchor)) = (selected_valid, anchor_rect) else {
                        self.error_message = Some(
                            "Pilih satu foto (yang tidak terkunci) sebagai titik awal lanjutan."
                                .to_owned(),
                        );
                        return AutoLayoutDialogResult::None;
                    };
                    let new_positions_mm = compute_continue_grid_positions(
                        anchor,
                        self.add_count,
                        &occupied,
                        area,
                        self.gap_mm,
                    );
                    if new_positions_mm.is_empty() {
                        self.error_message = Some(
                            "Ruang kosong setelah foto terpilih sudah penuh. Kurangi jarak atau pindahkan foto."
                                .to_owned(),
                        );
                        return AutoLayoutDialogResult::None;
                    }
                    self.open = false;
                    return AutoLayoutDialogResult::AppendGridCopies {
                        source_layer_id: layer.id,
                        new_positions_mm,
                        enable_cut_marks: self.enable_cut_marks,
                    };
                }
                AutoLayoutMode::ArrangeAll => {
                    let items: Vec<(LayerId, f64, f64)> = document
                        .layers
                        .iter()
                        .filter(|l| l.visible && !l.locked)
                        .map(|l| (l.id, l.width_mm, l.height_mm))
                        .collect();
                    if items.is_empty() {
                        self.error_message =
                            Some("Tidak ada layer aktif yang bisa disusun.".to_owned());
                        return AutoLayoutDialogResult::None;
                    }
                    let res = compute_shelf_layout(&items, area, options);
                    if res.placements.is_empty() {
                        self.error_message = Some(
                            "Ukuran layer lebih besar dari area cetak kertas. Perkecil foto atau kurangi margin."
                                .to_owned(),
                        );
                        return AutoLayoutDialogResult::None;
                    }
                    self.open = false;
                    return AutoLayoutDialogResult::ApplyShelf {
                        placements: res.placements,
                        overflow_count: res.overflow_count,
                        enable_cut_marks: self.enable_cut_marks,
                    };
                }
                AutoLayoutMode::RepeatSelected => {
                    let Some(layer) = selected_valid else {
                        self.error_message = Some(
                            "Pilih satu layer (yang tidak terkunci) terlebih dahulu.".to_owned(),
                        );
                        return AutoLayoutDialogResult::None;
                    };
                    let positions = compute_grid_repeat_positions(
                        layer.width_mm,
                        layer.height_mm,
                        self.repeat_count,
                        area,
                        options,
                    );
                    if positions.is_empty() {
                        self.error_message = Some(
                            "Ukuran foto lebih besar dari area cetak kertas. Perkecil foto terlebih dahulu."
                                .to_owned(),
                        );
                        return AutoLayoutDialogResult::None;
                    }
                    self.open = false;
                    return AutoLayoutDialogResult::ApplyGridRepeat {
                        source_layer_id: layer.id,
                        positions_mm: positions,
                        enable_cut_marks: self.enable_cut_marks,
                    };
                }
            }
        }

        AutoLayoutDialogResult::None
    }
}
