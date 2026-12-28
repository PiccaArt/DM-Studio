//! Dialog **New Guide** ala Photoshop untuk mengetik posisi garis bantu secara manual
//! dengan pilihan orientasi **Horizontal** / **Vertical**, satuan otomatis mengikuti Global Units (`mm`/`cm`/`m`),
//! serta tombol cepat **50% (Tengah Kertas)** untuk semua ukuran kertas.

use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, RichText, Stroke, Vec2};
use egui_phosphor::regular as icons;

use crate::core::document::{Document, GuideOrientation};
use crate::core::i18n::tr;
use crate::core::units::current_display_unit;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Hasil interaksi Dialog **New Guide**.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NewGuideDialogResult {
    None,
    Cancelled,
    Confirmed {
        orientation: GuideOrientation,
        position_mm: f64,
    },
}

/// State internal Dialog **New Guide**.
#[derive(Debug, Clone)]
pub struct NewGuideDialog {
    pub open: bool,
    orientation: GuideOrientation,
    position_mm: f64,
}

impl Default for NewGuideDialog {
    fn default() -> Self {
        Self {
            open: false,
            orientation: GuideOrientation::Vertical,
            position_mm: 0.0,
        }
    }
}

impl NewGuideDialog {
    /// Membuka dialog **New Guide** dengan posisi awal tepat di tengah kertas aktif (`50%`)
    /// agar pengguna bisa langsung tekan Enter untuk garis tengah, atau mengetik angka manual.
    pub fn open_for(&mut self, document: &Document) {
        self.position_mm = match self.orientation {
            GuideOrientation::Vertical => document.width_mm() * 0.5,
            GuideOrientation::Horizontal => document.height_mm() * 0.5,
        };
        self.open = true;
    }

    /// Menampilkan modal **New Guide** (bisa digeser, gaya *two-tone* seragam).
    pub fn show(&mut self, ctx: &egui::Context, document: &Document) -> NewGuideDialogResult {
        if !self.open {
            return NewGuideDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("new_guide_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
            });

        let unit = current_display_unit();
        let center_mm = match self.orientation {
            GuideOrientation::Vertical => document.width_mm() * 0.5,
            GuideOrientation::Horizontal => document.height_mm() * 0.5,
        };

        let mut window_open = true;
        let dialog_title = format!(
            "{}  {}",
            icons::ALIGN_CENTER_HORIZONTAL,
            tr("guide.dialog.title")
        );
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("new_guide_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([340.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;

                    // Tata letak 2 kolom ringkas persis dialog New Guide Photoshop:
                    // Kiri = kotak Orientation (Horizontal / Vertical), Kanan = tombol OK & Cancel
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;

                        // Kolom Kiri: Orientation
                        egui::Frame::NONE
                            .fill(theme::bg_card())
                            .stroke(Stroke::new(1.0, theme::border_subtle()))
                            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_min_width(166.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    ui.label(
                                        RichText::new(tr("guide.dialog.orientation"))
                                            .size(11.0)
                                            .strong()
                                            .color(theme::text_secondary()),
                                    );
                                    let prev_orient = self.orientation;
                                    ui.radio_value(
                                        &mut self.orientation,
                                        GuideOrientation::Horizontal,
                                        tr("guide.dialog.horizontal"),
                                    );
                                    ui.radio_value(
                                        &mut self.orientation,
                                        GuideOrientation::Vertical,
                                        tr("guide.dialog.vertical"),
                                    );
                                    // Jika pengguna belum mengubah angka dari tengah lama, sesuaikan otomatis ke tengah arah baru
                                    if self.orientation != prev_orient {
                                        let old_center = match prev_orient {
                                            GuideOrientation::Vertical => document.width_mm() * 0.5,
                                            GuideOrientation::Horizontal => {
                                                document.height_mm() * 0.5
                                            }
                                        };
                                        if (self.position_mm - old_center).abs() < 1e-3 {
                                            self.position_mm = match self.orientation {
                                                GuideOrientation::Vertical => {
                                                    document.width_mm() * 0.5
                                                }
                                                GuideOrientation::Horizontal => {
                                                    document.height_mm() * 0.5
                                                }
                                            };
                                        }
                                    }
                                });
                            });

                        // Kolom Kanan: OK & Cancel
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            if ui
                                .add(theme::confirm_button(format!(
                                    "{}  {}",
                                    icons::CHECK,
                                    tr("common.ok")
                                )))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                submit_requested = true;
                            }
                            if ui
                                .add(
                                    theme::cancel_button(tr("common.cancel"))
                                        .min_size(Vec2::new(108.0, theme::DIALOG_BTN_HEIGHT)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                cancel_requested = true;
                            }
                        });
                    });

                    // Baris Position + tombol cepat 50% (Tengah Kertas)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            RichText::new(tr("guide.dialog.position"))
                                .size(12.0)
                                .color(theme::text_primary()),
                        );
                        let mut pos_disp = unit.from_mm(self.position_mm);
                        let resp = ui.add_sized(
                            Vec2::new(112.0, 24.0),
                            egui::DragValue::new(&mut pos_disp)
                                .speed(unit.drag_speed())
                                .range(unit.from_mm(-2000.0)..=unit.from_mm(5000.0))
                                .fixed_decimals(unit.decimals())
                                .suffix(unit.suffix()),
                        );
                        if resp.changed() {
                            self.position_mm = unit.to_mm(pos_disp).clamp(-2000.0, 5000.0);
                        }

                        if ui
                            .add(theme::bar_button(format!(
                                "{} {}",
                                icons::CROSSHAIR,
                                tr("guide.dialog.center_50")
                            )))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(unit.format_value(center_mm))
                            .clicked()
                        {
                            self.position_mm = center_mm;
                        }
                    });
                });
            });

        if !window_open || cancel_requested {
            self.open = false;
            return NewGuideDialogResult::Cancelled;
        }

        if submit_requested {
            self.open = false;
            return NewGuideDialogResult::Confirmed {
                orientation: self.orientation,
                position_mm: self.position_mm,
            };
        }

        NewGuideDialogResult::None
    }
}
