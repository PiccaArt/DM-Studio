//! Dialog Ekspor PDF Ukuran Asli (`Ctrl+Shift+E`).

use eframe::egui::{self, Align2, Color32, RichText};
use egui_phosphor::regular as icons;

use crate::core::document::{CutMarksSettings, CutMarksStyle, Document};
use crate::core::i18n::tr;
use crate::core::pdf_export::PdfExportOptions;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Hasil interaksi Dialog Ekspor PDF.
#[derive(Debug, Clone)]
pub enum ExportPdfDialogResult {
    None,
    Cancelled,
    Confirmed {
        options: PdfExportOptions,
        updated_cut_marks: CutMarksSettings,
    },
}

/// State internal Dialog Ekspor PDF.
#[derive(Debug, Clone)]
pub struct ExportPdfDialog {
    pub open: bool,
    cut_marks: CutMarksSettings,
    jpeg_quality: u8,
    open_after_export: bool,
}

impl Default for ExportPdfDialog {
    fn default() -> Self {
        Self {
            open: false,
            cut_marks: CutMarksSettings::default(),
            jpeg_quality: 95,
            open_after_export: true,
        }
    }
}

impl ExportPdfDialog {
    /// Membuka dialog Ekspor PDF dengan pengaturan garis potong dokumen saat ini.
    pub fn open_with(&mut self, document: &Document) {
        self.cut_marks = document.cut_marks;
        self.open = true;
    }

    /// Menampilkan dialog modal jika sedang terbuka.
    pub fn show(&mut self, ctx: &egui::Context, document: &Document) -> ExportPdfDialogResult {
        if !self.open {
            return ExportPdfDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("export_pdf_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(130));
            });

        let visible_images = document
            .layers
            .iter()
            .filter(|l| l.visible && !l.is_text())
            .count();
        let visible_texts = document
            .layers
            .iter()
            .filter(|l| l.visible && l.is_text())
            .count();
        let (px_w, px_h) = document.pixel_dimensions();

        let mut window_open = true;
        egui::Window::new(format!("{}  {}", icons::EXPORT, tr("pdf.window_title")))
            .id(egui::Id::unique("export_pdf_dialog_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([430.0, 0.0])
            .order(egui::Order::Foreground)
            .open(&mut window_open)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                // Ringkasan dokumen
                egui::Frame::group(ui.style())
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(format!(
                                "{}  {}: {} ({:.1} × {:.1} mm • {} × {} px @ {} DPI)",
                                icons::INFO,
                                tr("panel.doc.paper"),
                                document.settings.preset.short_name(),
                                document.width_mm(),
                                document.height_mm(),
                                px_w,
                                px_h,
                                document.settings.dpi
                            ))
                            .small(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{visible_images} {} • {visible_texts} {}",
                                tr("menu.photo"),
                                tr("menu.text")
                            ))
                            .small()
                            .weak(),
                        );
                    });

                ui.separator();

                // Pengaturan Garis Potong
                ui.checkbox(&mut self.cut_marks.enabled, tr("pdf.include_cut_marks"));

                if self.cut_marks.enabled {
                    egui::Grid::new("export_cut_marks_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(tr("pdf.cut_style"));
                            ui.horizontal(|ui| {
                                for style in
                                    [CutMarksStyle::CornerMarks, CutMarksStyle::FullOutline]
                                {
                                    if ui
                                        .selectable_label(
                                            self.cut_marks.style == style,
                                            style.label(),
                                        )
                                        .clicked()
                                    {
                                        self.cut_marks.style = style;
                                    }
                                }
                            });
                            ui.end_row();

                            if self.cut_marks.style == CutMarksStyle::CornerMarks {
                                ui.label("mm:");
                                ui.add(
                                    egui::DragValue::new(&mut self.cut_marks.mark_length_mm)
                                        .speed(0.5)
                                        .range(1.0..=15.0)
                                        .fixed_decimals(1)
                                        .suffix(" mm"),
                                );
                                ui.end_row();
                            }
                        });
                }

                ui.separator();

                // Kualitas JPEG & Buka otomatis
                ui.horizontal(|ui| {
                    ui.label(tr("pdf.jpeg_quality"));
                    ui.add(egui::Slider::new(&mut self.jpeg_quality, 75..=100).suffix("%"));
                });

                ui.checkbox(&mut self.open_after_export, tr("pdf.open_after"));

                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui
                        .add(theme::confirm_button(format!(
                            "{}  {} ({})",
                            icons::EXPORT,
                            tr("pdf.export_btn"),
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
            return ExportPdfDialogResult::Cancelled;
        }

        if submit_requested {
            self.open = false;
            return ExportPdfDialogResult::Confirmed {
                options: PdfExportOptions {
                    include_cut_marks: self.cut_marks.enabled,
                    jpeg_quality: self.jpeg_quality,
                    open_after_export: self.open_after_export,
                    is_print_flow: false,
                },
                updated_cut_marks: self.cut_marks,
            };
        }

        ExportPdfDialogResult::None
    }
}
