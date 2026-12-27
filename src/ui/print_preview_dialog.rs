//! Dialog Print Preview real-time ala CorelDRAW yang terhubung langsung
//! ke daftar printer Windows, dialog Pengaturan Printer bawaan driver, dan cetak GDI.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::{CutMarksStyle, Document, LayerKind};
use crate::core::i18n::tr;
use crate::core::printer::{
    PrintJobOptions, PrintPositionMode, PrintScaleMode, PrinterPaperInfo,
    compute_print_placement_mm, list_windows_printers, query_printer_capabilities,
};
use crate::core::text::TextAlign;
use crate::core::units::pt_to_mm;
use crate::ui::canvas::{TextureCacheKey, draw_transformed_image, lookup_layer_texture};
use crate::ui::fonts::text_font_id;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Hasil interaksi dari Dialog Print Preview.
#[derive(Debug, Clone)]
pub enum PrintPreviewResult {
    None,
    Closed,
    /// Kirim pekerjaan cetak langsung ke printer Windows terpilih.
    PrintNow(PrintJobOptions),
    /// Buka dialog pengaturan bawaan driver printer Windows (Epson/Canon/HP/dll.).
    OpenPrinterProperties {
        printer_name: String,
        current_devmode: Option<Vec<u8>>,
    },
    /// Alternatif: ekspor sementara ke PDF dan buka di penampil sistem.
    FallbackOpenPdf {
        include_cut_marks: bool,
    },
}

/// State internal Dialog Print Preview real-time.
#[derive(Debug, Clone)]
pub struct PrintPreviewDialog {
    pub open: bool,
    printers: Vec<String>,
    default_printer: Option<String>,
    options: PrintJobOptions,
    paper_info: PrinterPaperInfo,
    show_printable_margin: bool,
    show_doc_boundary: bool,
    preview_zoom: f32,
    fit_requested: bool,
    pan_offset: Vec2,
    error_message: Option<String>,
    info_message: Option<String>,
}

impl Default for PrintPreviewDialog {
    fn default() -> Self {
        let dummy_doc = Document::default();
        Self {
            open: false,
            printers: Vec::new(),
            default_printer: None,
            options: PrintJobOptions::for_document(&dummy_doc, String::new()),
            paper_info: PrinterPaperInfo::fallback_from_document(&dummy_doc),
            show_printable_margin: true,
            show_doc_boundary: true,
            preview_zoom: 1.0,
            fit_requested: true,
            pan_offset: Vec2::ZERO,
            error_message: None,
            info_message: None,
        }
    }
}

impl PrintPreviewDialog {
    /// Membuka Print Preview, membaca daftar printer Windows, dan memuat properti kertas printer default.
    pub fn open_for(&mut self, document: &Document) {
        self.error_message = None;
        self.info_message = None;
        self.fit_requested = true;
        self.pan_offset = Vec2::ZERO;

        let prev_printer = self.options.printer_name.clone();
        self.refresh_printers(document, Some(&prev_printer));

        self.options.include_cut_marks = document.cut_marks.enabled;
        self.options.cut_marks_style = document.cut_marks.style;
        self.open = true;
    }

    /// Menyegarkan daftar printer Windows dan membaca properti printer terpilih.
    fn refresh_printers(&mut self, document: &Document, preferred: Option<&str>) {
        match list_windows_printers() {
            Ok((list, default_name)) => {
                self.printers = list;
                self.default_printer = default_name;

                let chosen = preferred
                    .filter(|p| !p.is_empty() && self.printers.iter().any(|x| x == p))
                    .map(str::to_owned)
                    .or_else(|| self.default_printer.clone())
                    .or_else(|| self.printers.first().cloned())
                    .unwrap_or_default();

                let changed = self.options.printer_name != chosen;
                self.options.printer_name = chosen;
                if changed {
                    self.options.devmode_bytes = None;
                }
                self.reload_paper_info(document);

                if self.printers.is_empty() {
                    self.error_message = Some(
                        "Tidak ada printer terdeteksi di Windows. Anda masih bisa memakai tombol 'Buka sebagai PDF'."
                            .to_owned(),
                    );
                } else {
                    self.error_message = None;
                }
            }
            Err(err) => {
                self.printers.clear();
                self.paper_info = PrinterPaperInfo::fallback_from_document(document);
                self.error_message = Some(err);
            }
        }
    }

    fn reload_paper_info(&mut self, document: &Document) {
        if self.options.printer_name.is_empty() {
            self.paper_info = PrinterPaperInfo::fallback_from_document(document);
            return;
        }
        match query_printer_capabilities(
            &self.options.printer_name,
            self.options.devmode_bytes.as_deref(),
        ) {
            Ok(info) => {
                self.paper_info = info;
                self.error_message = None;
            }
            Err(err) => {
                self.paper_info = PrinterPaperInfo::fallback_from_document(document);
                self.error_message = Some(err);
            }
        }
    }

    /// Menerima hasil baru dari dialog Pengaturan Printer bawaan Windows (background thread).
    pub fn apply_printer_properties_result(
        &mut self,
        printer_name: &str,
        result: Result<Option<(Vec<u8>, PrinterPaperInfo)>, String>,
    ) {
        if self.options.printer_name != printer_name {
            return;
        }
        match result {
            Ok(Some((devmode, info))) => {
                self.options.devmode_bytes = Some(devmode);
                self.paper_info = info;
                self.fit_requested = true;
                self.error_message = None;
                self.info_message = Some(format!(
                    "Pengaturan printer diterapkan ({:.1} × {:.1} mm @ {} DPI).",
                    info.paper_width_mm, info.paper_height_mm, info.dpi_x
                ));
            }
            Ok(None) => {}
            Err(err) => {
                self.error_message = Some(err);
            }
        }
    }

    /// Menampilkan modal Print Preview real-time ala CorelDRAW.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        is_printing: bool,
        props_dialog_open: bool,
    ) -> PrintPreviewResult {
        if !self.open {
            return PrintPreviewResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut trigger_print = matches!(modal_action, Some(ShortcutAction::Confirm))
            && !is_printing
            && !props_dialog_open;
        let mut close_requested = matches!(modal_action, Some(ShortcutAction::Cancel));
        let mut open_props_requested = false;
        let mut fallback_pdf_requested = false;

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("print_preview_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(165));
            });

        let win_w = (screen_rect.width() * 0.92).clamp(760.0, 1380.0);
        let win_h = (screen_rect.height() * 0.90).clamp(500.0, 920.0);

        let mut window_open = true;
        egui::Window::new(format!(
            "{}  {} — {}",
            icons::PRINTER,
            tr("print.window_title"),
            document.settings.name
        ))
        .id(egui::Id::unique("print_preview_window"))
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([win_w, win_h])
        .order(egui::Order::Foreground)
        .open(&mut window_open)
        .show(ctx, |ui| {
            let placement = compute_print_placement_mm(
                document.width_mm(),
                document.height_mm(),
                &self.paper_info,
                &self.options,
            );

            // =================================================================
            // BAR KONTROL ATAS (ZOOM & PANDUAN PRATINJAU)
            // =================================================================
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(format!(
                        "{} {}: {:.1} × {:.1} mm ({} DPI)",
                        icons::FILE,
                        tr("panel.doc.paper"),
                        self.paper_info.paper_width_mm,
                        self.paper_info.paper_height_mm,
                        self.paper_info.dpi_x
                    ))
                    .small()
                    .strong(),
                );
                ui.separator();
                ui.checkbox(&mut self.show_printable_margin, tr("print.show_printable"));
                ui.checkbox(&mut self.show_doc_boundary, tr("print.show_doc_border"));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::bar_button("100%")).clicked() {
                        self.fit_requested = false;
                        self.preview_zoom = 1.0;
                        self.pan_offset = Vec2::ZERO;
                    }
                    if ui.add(theme::bar_button(tr("print.fit_screen"))).clicked() {
                        self.fit_requested = true;
                        self.pan_offset = Vec2::ZERO;
                    }
                    if ui.add(theme::bar_button(icons::PLUS)).clicked() {
                        self.fit_requested = false;
                        self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.15, 6.0);
                    }
                    ui.label(
                        RichText::new(format!("{:.0}%", self.preview_zoom * 100.0))
                            .small()
                            .monospace(),
                    );
                    if ui.add(theme::bar_button(icons::MINUS)).clicked() {
                        self.fit_requested = false;
                        self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.15, 6.0);
                    }
                });
            });
            ui.separator();

            // =================================================================
            // ISI UTAMA: PANEL PENGATURAN KIRI + KANVAS PRATINJAU KANAN
            // =================================================================
            let avail_h = ui.available_height();
            ui.horizontal(|ui| {
                // --- PANEL KIRI (KONTROL PRINTER & TATA LETAK) ---
                ui.allocate_ui_with_layout(
                    Vec2::new(305.0, avail_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("print_preview_left_controls")
                            .max_height((avail_h - 105.0).max(160.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 7.0;

                                // 1. Pilihan Printer Windows
                                ui.label(
                                    RichText::new(format!(
                                        "{}  {}",
                                        icons::PRINTER,
                                        tr("print.printer_section")
                                    ))
                                    .strong(),
                                );
                                ui.horizontal(|ui| {
                                    let selected_label = if self.options.printer_name.is_empty() {
                                        "(Tidak ada printer)".to_owned()
                                    } else {
                                        self.options.printer_name.clone()
                                    };
                                    let mut newly_selected: Option<String> = None;
                                    egui::ComboBox::from_id_salt("windows_printer_combo")
                                        .width(250.0)
                                        .selected_text(selected_label)
                                        .show_ui(ui, |ui| {
                                            for p in &self.printers {
                                                let is_def =
                                                    self.default_printer.as_deref() == Some(p);
                                                let lbl = if is_def {
                                                    format!("{p}  [Default]")
                                                } else {
                                                    p.clone()
                                                };
                                                if ui
                                                    .selectable_label(
                                                        self.options.printer_name == *p,
                                                        lbl,
                                                    )
                                                    .clicked()
                                                {
                                                    newly_selected = Some(p.clone());
                                                }
                                            }
                                        });
                                    if let Some(p) = newly_selected
                                        && p != self.options.printer_name
                                    {
                                        self.options.printer_name = p;
                                        self.options.devmode_bytes = None;
                                        self.info_message = None;
                                        self.reload_paper_info(document);
                                        self.fit_requested = true;
                                    }

                                    if ui
                                        .add(theme::bar_button(icons::ARROWS_CLOCKWISE))
                                        .on_hover_text("Segarkan daftar printer Windows")
                                        .clicked()
                                    {
                                        let cur = self.options.printer_name.clone();
                                        self.refresh_printers(document, Some(&cur));
                                    }
                                });

                                let can_open_props =
                                    !self.options.printer_name.is_empty() && !props_dialog_open;
                                if ui
                                    .add_enabled(
                                        can_open_props,
                                        egui::Button::new(format!(
                                            "{}  {}",
                                            icons::SLIDERS_HORIZONTAL,
                                            tr("print.printer_props")
                                        ))
                                        .min_size(Vec2::new(285.0, 26.0)),
                                    )
                                    .clicked()
                                {
                                    open_props_requested = true;
                                }

                                // Ringkasan perbandingan dokumen vs kertas printer
                                egui::Frame::group(ui.style())
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.set_min_width(273.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Dokumen: {:.1} × {:.1} mm ({})",
                                                document.width_mm(),
                                                document.height_mm(),
                                                document.settings.preset.short_name()
                                            ))
                                            .small(),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Area cetak printer: {:.1} × {:.1} mm",
                                                self.paper_info.printable_width_mm,
                                                self.paper_info.printable_height_mm
                                            ))
                                            .small()
                                            .weak(),
                                        );
                                        if self.options.scale_mode == PrintScaleMode::ActualSize100
                                            && self.paper_info.document_exceeds_paper(
                                                document.width_mm(),
                                                document.height_mm(),
                                            )
                                        {
                                            ui.colored_label(
                                                Color32::from_rgb(245, 185, 75),
                                                RichText::new(format!(
                                                    "{} Ukuran dokumen lebih besar dari kertas printer. Ubah kertas di Pengaturan Printer atau pilih 'Pas Area Cetak'.",
                                                    icons::WARNING
                                                ))
                                                .small(),
                                            );
                                        }
                                    });

                                ui.separator();

                                // 2. Jumlah Salinan
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(tr("print.copies")).strong());
                                    if ui.add(theme::bar_button(icons::MINUS)).clicked() {
                                        self.options.copies =
                                            self.options.copies.saturating_sub(1).max(1);
                                    }
                                    ui.add(
                                        egui::DragValue::new(&mut self.options.copies)
                                            .speed(0.2)
                                            .range(1..=99),
                                    );
                                    if ui.add(theme::bar_button(icons::PLUS)).clicked() {
                                        self.options.copies =
                                            (self.options.copies + 1).min(99);
                                    }
                                });

                                ui.separator();

                                // 3. Skala & Posisi (Real-Time)
                                ui.label(
                                    RichText::new(format!(
                                        "{}  {}",
                                        icons::FRAME_CORNERS,
                                        tr("print.scale_section")
                                    ))
                                    .strong(),
                                );
                                ui.radio_value(
                                    &mut self.options.scale_mode,
                                    PrintScaleMode::ActualSize100,
                                    tr("print.scale_100"),
                                );
                                ui.radio_value(
                                    &mut self.options.scale_mode,
                                    PrintScaleMode::FitPrintableArea,
                                    tr("print.scale_fit"),
                                );

                                ui.horizontal(|ui| {
                                    ui.label(tr("print.position"));
                                    ui.selectable_value(
                                        &mut self.options.position_mode,
                                        PrintPositionMode::CenterOnPaper,
                                        tr("print.pos_center"),
                                    );
                                    ui.selectable_value(
                                        &mut self.options.position_mode,
                                        PrintPositionMode::TopLeft,
                                        tr("print.pos_topleft"),
                                    );
                                });

                                ui.horizontal(|ui| {
                                    ui.label(tr("print.offset_x"));
                                    ui.add(
                                        egui::DragValue::new(&mut self.options.offset_x_mm)
                                            .speed(0.5)
                                            .range(-200.0..=200.0)
                                            .fixed_decimals(1)
                                            .suffix(" mm"),
                                    );
                                    ui.label("Y:");
                                    ui.add(
                                        egui::DragValue::new(&mut self.options.offset_y_mm)
                                            .speed(0.5)
                                            .range(-200.0..=200.0)
                                            .fixed_decimals(1)
                                            .suffix(" mm"),
                                    );
                                    if (self.options.offset_x_mm.abs() > 1e-4
                                        || self.options.offset_y_mm.abs() > 1e-4)
                                        && ui
                                            .add(theme::bar_button("0"))
                                            .on_hover_text(tr("common.reset"))
                                            .clicked()
                                    {
                                        self.options.offset_x_mm = 0.0;
                                        self.options.offset_y_mm = 0.0;
                                    }
                                });

                                ui.separator();

                                // 4. Garis Potong
                                ui.checkbox(
                                    &mut self.options.include_cut_marks,
                                    tr("print.cut_marks"),
                                );
                                if self.options.include_cut_marks {
                                    ui.horizontal(|ui| {
                                        ui.label(tr("pdf.cut_style"));
                                        ui.selectable_value(
                                            &mut self.options.cut_marks_style,
                                            CutMarksStyle::CornerMarks,
                                            CutMarksStyle::CornerMarks.label(),
                                        );
                                        ui.selectable_value(
                                            &mut self.options.cut_marks_style,
                                            CutMarksStyle::FullOutline,
                                            CutMarksStyle::FullOutline.label(),
                                        );
                                    });
                                }

                                if let Some(info) = &self.info_message {
                                    ui.colored_label(
                                        Color32::from_rgb(130, 210, 155),
                                        RichText::new(format!("{} {info}", icons::CHECK)).small(),
                                    );
                                }
                                if let Some(err) = &self.error_message {
                                    ui.colored_label(
                                        Color32::from_rgb(245, 115, 115),
                                        RichText::new(format!("{} {err}", icons::WARNING)).small(),
                                    );
                                }
                            });

                        ui.separator();

                        // Tombol Aksi Utama (bawah panel kiri)
                        let can_print = !self.options.printer_name.is_empty()
                            && !is_printing
                            && !props_dialog_open;
                        let print_btn_label = if is_printing {
                            format!("{}  {}", icons::PRINTER, tr("print.sending"))
                        } else {
                            format!(
                                "{}  {} ({})",
                                icons::PRINTER,
                                tr("print.print_now"),
                                ShortcutAction::Confirm.label()
                            )
                        };
                        if ui
                            .add_enabled(
                                can_print,
                                theme::confirm_button(print_btn_label)
                                    .min_size(Vec2::new(285.0, 34.0)),
                            )
                            .clicked()
                        {
                            trigger_print = true;
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    Vec2::new(178.0, theme::DIALOG_BTN_HEIGHT),
                                    egui::Button::new(format!(
                                        "{}  {}",
                                        icons::EXPORT,
                                        tr("print.open_pdf")
                                    )),
                                )
                                .clicked()
                            {
                                fallback_pdf_requested = true;
                            }
                            if ui
                                .add(
                                    theme::cancel_button(format!(
                                        "{} ({})",
                                        tr("common.cancel"),
                                        ShortcutAction::Cancel.label()
                                    ))
                                    .min_size(Vec2::new(100.0, theme::DIALOG_BTN_HEIGHT)),
                                )
                                .clicked()
                            {
                                close_requested = true;
                            }
                        });
                    },
                );

                ui.separator();

                // --- KANVAS PRATINJAU REAL-TIME KANAN (ALA CORELDRAW) ---
                let preview_size = Vec2::new(ui.available_width().max(260.0), avail_h);
                self.draw_live_preview_canvas(ui, preview_size, document, textures, placement);
            });
        });

        if !window_open || close_requested {
            self.open = false;
            return PrintPreviewResult::Closed;
        }
        if open_props_requested {
            return PrintPreviewResult::OpenPrinterProperties {
                printer_name: self.options.printer_name.clone(),
                current_devmode: self.options.devmode_bytes.clone(),
            };
        }
        if fallback_pdf_requested {
            self.open = false;
            return PrintPreviewResult::FallbackOpenPdf {
                include_cut_marks: self.options.include_cut_marks,
            };
        }
        if trigger_print {
            if self.options.printer_name.is_empty() {
                self.error_message = Some("Pilih printer Windows terlebih dahulu.".to_owned());
                return PrintPreviewResult::None;
            }
            return PrintPreviewResult::PrintNow(self.options.clone());
        }

        PrintPreviewResult::None
    }

    /// Merender area pratinjau cetak real-time lengkap dengan penggaris mm, kertas fisik printer,
    /// margin mekanis printer, isi foto & teks, garis potong, zoom/geser, dan seret posisi halaman.
    fn draw_live_preview_canvas(
        &mut self,
        ui: &mut egui::Ui,
        size: Vec2,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        placement: crate::core::printer::PrintPlacementMm,
    ) {
        let (outer_rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(outer_rect);

        // Latar gelap Obsidian ala CorelDRAW / PaintFE Print Preview
        painter.rect_filled(outer_rect, 6.0, theme::bg_canvas());

        const RULER: f32 = 20.0;
        const FOOTER_H: f32 = 22.0;
        let canvas_rect = Rect::from_min_max(
            Pos2::new(outer_rect.min.x + RULER, outer_rect.min.y + RULER),
            Pos2::new(
                outer_rect.max.x,
                (outer_rect.max.y - FOOTER_H).max(outer_rect.min.y + RULER + 20.0),
            ),
        );

        let paper_w_mm = self.paper_info.paper_width_mm.max(10.0) as f32;
        let paper_h_mm = self.paper_info.paper_height_mm.max(10.0) as f32;

        // Skala dasar: 96 DPI (~3.7795 pt/mm) * preview_zoom
        let base_pt_per_mm = 96.0 / 25.4;
        if self.fit_requested {
            let pad = 32.0;
            let avail_w = (canvas_rect.width() - pad * 2.0).max(40.0);
            let avail_h = (canvas_rect.height() - pad * 2.0).max(40.0);
            let fit_pt_per_mm = (avail_w / paper_w_mm).min(avail_h / paper_h_mm);
            self.preview_zoom = (fit_pt_per_mm / base_pt_per_mm).clamp(0.15, 6.0);
            self.fit_requested = false;
        }

        // Scroll wheel untuk zoom di dalam pratinjau
        if response.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1 {
                let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                self.preview_zoom = (self.preview_zoom * factor).clamp(0.15, 6.0);
            }
        }

        let pt_per_mm = base_pt_per_mm * self.preview_zoom;
        let paper_size_pt = Vec2::new(paper_w_mm * pt_per_mm, paper_h_mm * pt_per_mm);
        let paper_center = canvas_rect.center() + self.pan_offset;
        let paper_rect = Rect::from_center_size(paper_center, paper_size_pt);

        // Interaksi seret:
        // - Klik tengah / klik kanan: geser tampilan (pan)
        // - Klik kiri di atas halaman: geser Offset X/Y real-time ala CorelDRAW!
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            self.pan_offset += response.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            self.options.offset_x_mm =
                (self.options.offset_x_mm + f64::from(delta.x / pt_per_mm)).clamp(-200.0, 200.0);
            self.options.offset_y_mm =
                (self.options.offset_y_mm + f64::from(delta.y / pt_per_mm)).clamp(-200.0, 200.0);
            ui.ctx().set_cursor_icon(CursorIcon::Move);
        }

        let canvas_painter = ui.painter_at(canvas_rect);

        // Bayangan kertas fisik printer
        let shadow_rect = paper_rect.translate(Vec2::new(5.0, 6.0));
        canvas_painter.rect_filled(shadow_rect, 1.0, Color32::from_black_alpha(120));
        // Kertas fisik printer putih
        canvas_painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

        let mm_to_screen = |x_mm: f64, y_mm: f64| -> Pos2 {
            Pos2::new(
                paper_rect.min.x + x_mm as f32 * pt_per_mm,
                paper_rect.min.y + y_mm as f32 * pt_per_mm,
            )
        };

        // Clip seluruh isi dokumen ke batas kertas fisik printer
        let sheet_clip_rect = paper_rect.intersect(canvas_rect);
        let sheet_painter = ui.painter_at(sheet_clip_rect);

        // 1. Render semua layer foto & teks sesuai `placement` real-time
        for layer in &document.layers {
            if !layer.visible {
                continue;
            }
            let px1 = placement.origin_x_mm + layer.x_mm * placement.scale;
            let py1 = placement.origin_y_mm + layer.y_mm * placement.scale;
            let px2 = px1 + layer.width_mm * placement.scale;
            let py2 = py1 + layer.height_mm * placement.scale;
            let rect = Rect::from_min_max(mm_to_screen(px1, py1), mm_to_screen(px2, py2));

            match &layer.kind {
                LayerKind::Image { asset_id } => {
                    if let Some(tex) = lookup_layer_texture(textures, *asset_id, layer.color) {
                        draw_transformed_image(
                            &sheet_painter,
                            tex.id(),
                            rect,
                            layer.crop,
                            layer.rotation_quarter,
                            layer.flip_h,
                            layer.flip_v,
                        );
                    } else {
                        sheet_painter.rect_filled(rect, 0.0, Color32::from_rgb(220, 224, 232));
                    }
                }
                LayerKind::Text(text_data) => {
                    let font_mm = pt_to_mm(f64::from(text_data.font_size_pt)) * placement.scale;
                    let font_px = (font_mm as f32 * pt_per_mm).max(4.0);
                    let font_id = text_font_id(
                        ui.ctx(),
                        &text_data.font_family,
                        &text_data.font_style,
                        font_px,
                    );
                    let color = Color32::from_rgba_unmultiplied(
                        text_data.color[0],
                        text_data.color[1],
                        text_data.color[2],
                        text_data.color[3],
                    );
                    let line_h = font_px * 1.32;
                    let pad_x = (font_px * 0.2).min(rect.width() * 0.1);
                    let pad_y = font_px * 0.15;
                    let (align, anchor_x) = match text_data.alignment {
                        TextAlign::Left => (Align2::LEFT_TOP, rect.min.x + pad_x),
                        TextAlign::Center => (Align2::CENTER_TOP, rect.center().x),
                        TextAlign::Right => (Align2::RIGHT_TOP, rect.max.x - pad_x),
                    };
                    for (idx, line) in text_data.content.lines().enumerate() {
                        if line.is_empty() {
                            continue;
                        }
                        sheet_painter.text(
                            Pos2::new(anchor_x, rect.min.y + pad_y + idx as f32 * line_h),
                            align,
                            line,
                            font_id.clone(),
                            color,
                        );
                    }
                }
                LayerKind::Placeholder { .. } => {
                    // Placeholder kosong hanya panduan di kanvas, tidak dicetak.
                }
            }
        }

        // 2. Render garis potong (Crop Marks) jika aktif
        if self.options.include_cut_marks {
            let stroke = Stroke::new(1.0, Color32::from_rgb(55, 55, 55));
            let mark_len = (document.cut_marks.mark_length_mm * placement.scale) as f32 * pt_per_mm;

            for layer in &document.layers {
                if !layer.visible || !layer.is_image() {
                    continue;
                }
                let px1 = placement.origin_x_mm + layer.x_mm * placement.scale;
                let py1 = placement.origin_y_mm + layer.y_mm * placement.scale;
                let px2 = px1 + layer.width_mm * placement.scale;
                let py2 = py1 + layer.height_mm * placement.scale;
                let r = Rect::from_min_max(mm_to_screen(px1, py1), mm_to_screen(px2, py2));

                match self.options.cut_marks_style {
                    CutMarksStyle::FullOutline => {
                        sheet_painter.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Middle);
                    }
                    CutMarksStyle::CornerMarks => {
                        // Kiri-atas
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x - mark_len, r.min.y), r.left_top()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x, r.min.y - mark_len), r.left_top()],
                            stroke,
                        );
                        // Kanan-atas
                        sheet_painter.line_segment(
                            [r.right_top(), Pos2::new(r.max.x + mark_len, r.min.y)],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [Pos2::new(r.max.x, r.min.y - mark_len), r.right_top()],
                            stroke,
                        );
                        // Kiri-bawah
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x - mark_len, r.max.y), r.left_bottom()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [r.left_bottom(), Pos2::new(r.min.x, r.max.y + mark_len)],
                            stroke,
                        );
                        // Kanan-bawah
                        sheet_painter.line_segment(
                            [r.right_bottom(), Pos2::new(r.max.x + mark_len, r.max.y)],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [r.right_bottom(), Pos2::new(r.max.x, r.max.y + mark_len)],
                            stroke,
                        );
                    }
                }
            }
        }

        // 3. Panduan batas area cetak mekanis printer (garis putus-putus merah lembut)
        if self.show_printable_margin {
            let p_min = mm_to_screen(
                self.paper_info.printable_offset_x_mm,
                self.paper_info.printable_offset_y_mm,
            );
            let p_max = mm_to_screen(
                self.paper_info.printable_offset_x_mm + self.paper_info.printable_width_mm,
                self.paper_info.printable_offset_y_mm + self.paper_info.printable_height_mm,
            );
            draw_dashed_rect(
                &canvas_painter,
                Rect::from_min_max(p_min, p_max),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(215, 75, 75, 170)),
                5.0,
                4.0,
            );
        }

        // 4. Panduan batas dokumen (garis putus-putus biru)
        if self.show_doc_boundary {
            let d_min = mm_to_screen(placement.origin_x_mm, placement.origin_y_mm);
            let d_max = mm_to_screen(
                placement.origin_x_mm + placement.rendered_width_mm,
                placement.origin_y_mm + placement.rendered_height_mm,
            );
            draw_dashed_rect(
                &canvas_painter,
                Rect::from_min_max(d_min, d_max),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(64, 140, 245, 190)),
                6.0,
                4.0,
            );
        }

        // Garis tepi kertas fisik printer
        canvas_painter.rect_stroke(
            paper_rect,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(130, 136, 148)),
            egui::StrokeKind::Outside,
        );

        // 5. Penggaris mm (atas & kiri) relatif terhadap kertas fisik printer
        draw_preview_rulers(
            &painter,
            outer_rect,
            canvas_rect,
            paper_rect,
            pt_per_mm,
            RULER,
        );

        // 6. Bar info bawah pratinjau
        let footer_rect = Rect::from_min_max(
            Pos2::new(outer_rect.min.x, canvas_rect.max.y),
            outer_rect.max,
        );
        painter.rect_filled(footer_rect, 0.0, theme::bg_chrome());
        let footer_text = format!(
            "Skala: {:.1}%   •   Hasil: {:.1} × {:.1} mm   •   Posisi di kertas: ({:.1}, {:.1}) mm   •   Offset: ({:+.1}, {:+.1}) mm   •   Merah: batas cetak printer",
            placement.scale * 100.0,
            placement.rendered_width_mm,
            placement.rendered_height_mm,
            placement.origin_x_mm,
            placement.origin_y_mm,
            self.options.offset_x_mm,
            self.options.offset_y_mm,
        );
        painter.text(
            Pos2::new(footer_rect.min.x + 8.0, footer_rect.center().y),
            Align2::LEFT_CENTER,
            footer_text,
            FontId::proportional(11.0),
            Color32::from_rgb(185, 192, 205),
        );
    }
}

/// Menggambar penggaris milimeter di tepi atas & kiri area Print Preview.
fn draw_preview_rulers(
    painter: &egui::Painter,
    outer_rect: Rect,
    canvas_rect: Rect,
    paper_rect: Rect,
    pt_per_mm: f32,
    ruler_size: f32,
) {
    let bg = theme::bg_chrome();
    let border = Stroke::new(1.0, theme::border_subtle());
    let tick_col = theme::text_secondary();
    let text_col = theme::text_secondary();

    let top_rect = Rect::from_min_max(
        Pos2::new(canvas_rect.min.x, outer_rect.min.y),
        Pos2::new(canvas_rect.max.x, canvas_rect.min.y),
    );
    let left_rect = Rect::from_min_max(
        Pos2::new(outer_rect.min.x, canvas_rect.min.y),
        Pos2::new(canvas_rect.min.x, canvas_rect.max.y),
    );
    let corner_rect = Rect::from_min_size(outer_rect.min, Vec2::splat(ruler_size));

    painter.rect_filled(top_rect, 0.0, bg);
    painter.rect_filled(left_rect, 0.0, bg);
    painter.rect_filled(corner_rect, 0.0, bg);
    painter.text(
        corner_rect.center(),
        Align2::CENTER_CENTER,
        "mm",
        FontId::proportional(9.5),
        text_col,
    );

    let step_mm: i32 = if pt_per_mm >= 4.0 {
        10
    } else if pt_per_mm >= 1.8 {
        20
    } else {
        50
    };

    // Penggaris horizontal
    let start_x_mm =
        (((top_rect.min.x - paper_rect.min.x) / pt_per_mm) as i32 / step_mm - 1) * step_mm;
    let end_x_mm =
        (((top_rect.max.x - paper_rect.min.x) / pt_per_mm) as i32 / step_mm + 1) * step_mm;
    let mut mm = start_x_mm;
    while mm <= end_x_mm {
        let sx = paper_rect.min.x + mm as f32 * pt_per_mm;
        if sx >= top_rect.min.x && sx <= top_rect.max.x {
            painter.line_segment(
                [
                    Pos2::new(sx, top_rect.max.y - 7.0),
                    Pos2::new(sx, top_rect.max.y),
                ],
                Stroke::new(1.0, tick_col),
            );
            painter.text(
                Pos2::new(sx + 2.0, top_rect.min.y + 2.0),
                Align2::LEFT_TOP,
                format!("{mm}"),
                FontId::proportional(9.5),
                text_col,
            );
        }
        mm += step_mm;
    }

    // Penggaris vertikal
    let start_y_mm =
        (((left_rect.min.y - paper_rect.min.y) / pt_per_mm) as i32 / step_mm - 1) * step_mm;
    let end_y_mm =
        (((left_rect.max.y - paper_rect.min.y) / pt_per_mm) as i32 / step_mm + 1) * step_mm;
    let mut ymm = start_y_mm;
    while ymm <= end_y_mm {
        let sy = paper_rect.min.y + ymm as f32 * pt_per_mm;
        if sy >= left_rect.min.y && sy <= left_rect.max.y {
            painter.line_segment(
                [
                    Pos2::new(left_rect.max.x - 7.0, sy),
                    Pos2::new(left_rect.max.x, sy),
                ],
                Stroke::new(1.0, tick_col),
            );
            painter.text(
                Pos2::new(left_rect.min.x + 2.0, sy + 1.0),
                Align2::LEFT_TOP,
                format!("{ymm}"),
                FontId::proportional(9.0),
                text_col,
            );
        }
        ymm += step_mm;
    }

    painter.line_segment([top_rect.left_bottom(), top_rect.right_bottom()], border);
    painter.line_segment([left_rect.right_top(), left_rect.right_bottom()], border);
}

fn draw_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke, dash: f32, gap: f32) {
    draw_dashed_line(
        painter,
        rect.left_top(),
        rect.right_top(),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        rect.right_top(),
        rect.right_bottom(),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        rect.right_bottom(),
        rect.left_bottom(),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        rect.left_bottom(),
        rect.left_top(),
        stroke,
        dash,
        gap,
    );
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let delta = to - from;
    let len = delta.length();
    if len <= 1e-3 {
        return;
    }
    let dir = delta / len;
    let mut dist = 0.0_f32;
    while dist < len {
        let seg_end = (dist + dash).min(len);
        painter.line_segment([from + dir * dist, from + dir * seg_end], stroke);
        dist += dash + gap;
    }
}
