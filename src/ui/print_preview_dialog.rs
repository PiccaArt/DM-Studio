//! Sistem Cetak & Print Preview bergaya CorelDRAW (2 layar terpisah):
//! 1) **Dialog Print ringkas (`Ctrl+P`)**: pilih printer, salinan, skala, garis potong,
//!    tombol langsung **Cetak** atau buka **Pratinjau Cetak...**.
//! 2) **Print Preview layar penuh menempel (*Docked Full Workspace*)**:
//!    toolbar atas, panel kontrol kiri dual-tone (Salinan, Skala + Reset, Grid 9 Titik + Offset + Reset),
//!    3 tombol alat vertikal (`Pilih/Geser`, `Zoom`, `Geser Kanvas`), kanvas preview dengan penggaris
//!    & arsiran margin printer, serta notifikasi peringatan otomatis jika area cetak terpotong.

use std::collections::HashMap;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::{CutMarksStyle, Document, LayerKind};
use crate::core::i18n::tr;
use crate::core::printer::{
    PrintJobOptions, PrintPlacementMm, PrintPositionMode, PrintScaleMode, PrinterPaperInfo,
    PrinterStatus, artwork_reaches_unprintable_margin, compute_print_placement_mm,
    list_windows_printers, query_printer_capabilities, query_printer_status,
};
use crate::core::text::TextAlign;
use crate::core::units::pt_to_mm;
use crate::ui::canvas::{
    TextureCacheKey, draw_polaroid_caption, draw_polaroid_card_chrome, draw_transformed_image,
    lookup_layer_texture,
};
use crate::ui::fonts::text_font_id;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Mode tampilan aktif dari sistem Cetak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrintViewMode {
    #[default]
    Closed,
    /// Dialog Print ringkas (modal saat tekan `Ctrl+P` / tombol Cetak).
    PrintDialog,
    /// Layar penuh Print Preview menempel di ruang kerja (ditutup dengan tombol `Tutup`).
    FullPreview,
}

/// 3 alat interaktif di sisi kiri kanvas Print Preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PreviewTool {
    /// Pilih & geser posisi area cetak langsung di atas kertas.
    #[default]
    Pick,
    /// Perbesar / perkecil tampilan kertas (klik masuk, Alt+klik keluar).
    Zoom,
    /// Geser tampilan kanvas pratinjau (pan).
    Hand,
}

/// Hasil interaksi dari Dialog Print atau layar penuh Print Preview.
#[derive(Debug, Clone)]
pub enum PrintPreviewResult {
    None,
    Closed,
    /// Kirim pekerjaan cetak langsung ke printer Windows terpilih.
    PrintNow {
        options: PrintJobOptions,
        close_after: bool,
    },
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

/// State terpadu untuk Dialog Print (`Ctrl+P`) & Print Preview layar penuh menempel.
#[derive(Debug, Clone)]
pub struct PrintPreviewDialog {
    pub mode: PrintViewMode,
    printers: Vec<String>,
    default_printer: Option<String>,
    options: PrintJobOptions,
    paper_info: PrinterPaperInfo,
    printer_status: PrinterStatus,
    show_mini_preview_pane: bool,
    active_tool: PreviewTool,
    show_printable_margin: bool,
    show_doc_boundary: bool,
    preview_zoom: f32,
    fit_requested: bool,
    fit_width_requested: bool,
    pan_offset: Vec2,
    last_cursor_mm: Option<(f64, f64)>,
    error_message: Option<String>,
    info_message: Option<String>,
}

impl Default for PrintPreviewDialog {
    fn default() -> Self {
        let dummy_doc = Document::default();
        Self {
            mode: PrintViewMode::Closed,
            printers: Vec::new(),
            default_printer: None,
            options: PrintJobOptions::for_document(&dummy_doc, String::new()),
            paper_info: PrinterPaperInfo::fallback_from_document(&dummy_doc),
            printer_status: PrinterStatus::Unknown,
            show_mini_preview_pane: false,
            active_tool: PreviewTool::Pick,
            show_printable_margin: true,
            show_doc_boundary: true,
            preview_zoom: 1.0,
            fit_requested: true,
            fit_width_requested: false,
            pan_offset: Vec2::ZERO,
            last_cursor_mm: None,
            error_message: None,
            info_message: None,
        }
    }
}

impl PrintPreviewDialog {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.mode != PrintViewMode::Closed
    }

    #[must_use]
    pub fn is_full_preview(&self) -> bool {
        self.mode == PrintViewMode::FullPreview
    }

    pub fn close(&mut self) {
        self.mode = PrintViewMode::Closed;
    }

    /// Membuka **Dialog Print ringkas** (`Ctrl+P` / tombol Cetak).
    pub fn open_for(&mut self, document: &Document) {
        self.prepare_for_document(document);
        self.show_mini_preview_pane = false;
        self.mode = PrintViewMode::PrintDialog;
    }

    /// Membuka langsung **Print Preview layar penuh menempel**.
    #[allow(dead_code)]
    pub fn open_full_preview(&mut self, document: &Document) {
        self.prepare_for_document(document);
        self.mode = PrintViewMode::FullPreview;
    }

    fn prepare_for_document(&mut self, document: &Document) {
        self.error_message = None;
        self.info_message = None;
        self.fit_requested = true;
        self.fit_width_requested = false;
        self.pan_offset = Vec2::ZERO;
        self.active_tool = PreviewTool::Pick;

        let prev_printer = self.options.printer_name.clone();
        self.refresh_printers(document, Some(&prev_printer));

        self.options.include_cut_marks = document.cut_marks.enabled;
        self.options.cut_marks_style = document.cut_marks.style;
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
                        "Tidak ada printer terdeteksi di Windows. Anda masih bisa memakai 'Buka sebagai PDF'."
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
            self.printer_status = PrinterStatus::Unknown;
            return;
        }
        self.printer_status = query_printer_status(&self.options.printer_name);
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

    // =========================================================================
    // 1) DIALOG PRINT RINGKAS (MODAL `Ctrl+P` ALA CORELDRAW)
    // =========================================================================

    pub fn show_print_dialog(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        is_printing: bool,
        props_dialog_open: bool,
    ) -> PrintPreviewResult {
        if self.mode != PrintViewMode::PrintDialog {
            return PrintPreviewResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut trigger_print = matches!(modal_action, Some(ShortcutAction::Confirm))
            && !is_printing
            && !props_dialog_open;
        let mut close_requested = matches!(modal_action, Some(ShortcutAction::Cancel));
        let mut open_preview_requested = false;
        let mut open_props_requested = false;
        let mut fallback_pdf_requested = false;

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("print_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(145));
            });

        let p = theme::palette();
        let mut window_open = true;
        let title = format!(
            "{}  {} — {}",
            icons::PRINTER,
            tr("print.dialog_title"),
            document.settings.name
        );

        let left_body_w = 564.0_f32;
        let pane_gap = 12.0_f32;
        let mini_pane_w = 248.0_f32;
        let total_body_w = if self.show_mini_preview_pane {
            left_body_w + pane_gap + mini_pane_w
        } else {
            left_body_w
        };
        let modal_w = total_body_w + 28.0;
        let default_pos = Pos2::new(
            (screen_rect.center().x - (left_body_w + 28.0) * 0.5).max(screen_rect.min.x + 12.0),
            (screen_rect.center().y - 185.0).max(screen_rect.min.y + 12.0),
        );

        egui::Window::new(&title)
            .id(egui::Id::unique("print_settings_modal"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .default_pos(default_pos)
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([modal_w, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &title, true) {
                    window_open = false;
                }

                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_width(total_body_w);
                    ui.set_max_width(total_body_w);
                    ui.spacing_mut().item_spacing.y = 10.0;

                    let body_w = left_body_w;
                    let mut left_col_height = 250.0_f32;

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = pane_gap;

                        let left_resp = ui.allocate_ui_with_layout(
                            Vec2::new(body_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(body_w);
                                ui.spacing_mut().item_spacing.y = 10.0;

                                // Kartu 1: Tujuan Printer (rapi seperti blok Destination di CorelDRAW)
                                egui::Frame::NONE
                                    .fill(p.bg_layer_row)
                                    .stroke(Stroke::new(1.0, p.border_subtle))
                                    .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                    .inner_margin(egui::Margin::same(11))
                                    .show(ui, |ui| {
                                        let inner_w = body_w - 22.0;
                                        ui.set_width(inner_w);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 7.0;
                                            ui.label(
                                                RichText::new(tr("print.printer_section"))
                                                    .size(12.0)
                                                    .strong()
                                                    .color(p.text_primary),
                                            );

                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                ui.label(
                                                    RichText::new(tr("print.printer_label"))
                                                        .small()
                                                        .color(p.text_secondary),
                                                );
                                                let selected_label =
                                                    if self.options.printer_name.is_empty() {
                                                        tr("print.no_printer")
                                                    } else {
                                                        self.options.printer_name.clone()
                                                    };
                                                let mut picked_printer =
                                                    self.options.printer_name.clone();
                                                egui::ComboBox::from_id_salt(
                                                    "print_modal_printer_combo",
                                                )
                                                .width((inner_w - 134.0).max(180.0))
                                                .selected_text(selected_label)
                                                .show_ui(ui, |ui| {
                                                    for name in &self.printers {
                                                        ui.selectable_value(
                                                            &mut picked_printer,
                                                            name.clone(),
                                                            name,
                                                        );
                                                    }
                                                });
                                                if picked_printer != self.options.printer_name {
                                                    self.options.printer_name = picked_printer;
                                                    self.options.devmode_bytes = None;
                                                    self.reload_paper_info(document);
                                                }

                                                let has_printer =
                                                    !self.options.printer_name.is_empty();
                                                if ui
                                                    .add_enabled(
                                                        has_printer && !props_dialog_open,
                                                        theme::bar_button(icons::GEAR),
                                                    )
                                                    .on_hover_text(tr("print.printer_props"))
                                                    .clicked()
                                                {
                                                    open_props_requested = true;
                                                }
                                                if ui
                                                    .add(theme::bar_button(icons::ARROWS_CLOCKWISE))
                                                    .on_hover_text(tr("print.refresh_tip"))
                                                    .clicked()
                                                {
                                                    let current = self.options.printer_name.clone();
                                                    self.refresh_printers(document, Some(&current));
                                                }
                                            });

                                            egui::Grid::new("print_modal_info_grid")
                                                .num_columns(2)
                                                .spacing([12.0, 4.0])
                                                .show(ui, |ui| {
                                                    let (st_icon, st_col) =
                                                        printer_status_badge(&self.printer_status);
                                                    ui.label(
                                                        RichText::new(tr("print.status_label"))
                                                            .small()
                                                            .color(p.text_muted),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{st_icon} {}",
                                                            self.printer_status.label()
                                                        ))
                                                        .small()
                                                        .strong()
                                                        .color(st_col),
                                                    );
                                                    ui.end_row();

                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}:",
                                                            tr("panel.doc.paper")
                                                        ))
                                                        .small()
                                                        .color(p.text_muted),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:.1} × {:.1} mm  •  {} DPI",
                                                            self.paper_info.paper_width_mm,
                                                            self.paper_info.paper_height_mm,
                                                            self.paper_info.dpi_x
                                                        ))
                                                        .small()
                                                        .color(p.text_secondary),
                                                    );
                                                    ui.end_row();
                                                });
                                        });
                                    });

                                // Kartu 2: 2 kolom sejajar & sama tinggi (Skala & Garis Potong | Salinan)
                                let col_gap = 10.0;
                                let half_w = (body_w - col_gap) * 0.5;
                                let card_inner_w = half_w - 22.0;
                                let card_inner_h = 102.0;

                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = col_gap;

                                    // Kiri: Skala & Garis Potong (Layout vertikal!)
                                    egui::Frame::NONE
                                        .fill(p.bg_layer_row)
                                        .stroke(Stroke::new(1.0, p.border_subtle))
                                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                        .inner_margin(egui::Margin::same(11))
                                        .show(ui, |ui| {
                                            ui.set_min_size(Vec2::new(card_inner_w, card_inner_h));
                                            ui.set_max_width(card_inner_w);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 6.0;
                                                ui.label(
                                                    RichText::new(tr("print.scale_section"))
                                                        .size(12.0)
                                                        .strong()
                                                        .color(p.text_primary),
                                                );
                                                let is_100 = matches!(
                                                    self.options.scale_mode,
                                                    PrintScaleMode::ActualSize100
                                                );
                                                if ui.radio(is_100, tr("print.scale_100")).clicked()
                                                {
                                                    self.options.scale_mode =
                                                        PrintScaleMode::ActualSize100;
                                                }
                                                let is_fit = matches!(
                                                    self.options.scale_mode,
                                                    PrintScaleMode::FitPrintableArea
                                                );
                                                if ui.radio(is_fit, tr("print.scale_fit")).clicked()
                                                {
                                                    self.options.scale_mode =
                                                        PrintScaleMode::FitPrintableArea;
                                                }
                                                ui.add_space(2.0);
                                                ui.checkbox(
                                                    &mut self.options.include_cut_marks,
                                                    tr("print.cut_marks"),
                                                );
                                            });
                                        });

                                    // Kanan: Salinan (Layout vertikal!)
                                    egui::Frame::NONE
                                        .fill(p.bg_layer_row)
                                        .stroke(Stroke::new(1.0, p.border_subtle))
                                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                        .inner_margin(egui::Margin::same(11))
                                        .show(ui, |ui| {
                                            ui.set_min_size(Vec2::new(card_inner_w, card_inner_h));
                                            ui.set_max_width(card_inner_w);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 7.0;
                                                ui.label(
                                                    RichText::new(tr("print.copies"))
                                                        .size(12.0)
                                                        .strong()
                                                        .color(p.text_primary),
                                                );
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(tr("print.count_label"))
                                                            .small()
                                                            .color(p.text_secondary),
                                                    );
                                                    let mut copies = self.options.copies.max(1);
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(&mut copies)
                                                                .speed(1)
                                                                .range(1..=99),
                                                        )
                                                        .changed()
                                                    {
                                                        self.options.copies = copies.clamp(1, 99);
                                                    }
                                                });
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} {}: {:.1} × {:.1} mm",
                                                        icons::FILE_IMAGE,
                                                        tr("print.doc_label"),
                                                        document.width_mm(),
                                                        document.height_mm()
                                                    ))
                                                    .small()
                                                    .color(p.text_muted),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} {}: {} DPI",
                                                        icons::SLIDERS_HORIZONTAL,
                                                        tr("panel.doc.resolution"),
                                                        document.settings.dpi
                                                    ))
                                                    .small()
                                                    .color(p.text_muted),
                                                );
                                            });
                                        });
                                });

                                if let Some(err) = &self.error_message {
                                    ui.label(
                                        RichText::new(format!("{}  {err}", icons::WARNING))
                                            .small()
                                            .color(p.icon_coral),
                                    );
                                }
                                if let Some(info) = &self.info_message {
                                    ui.label(
                                        RichText::new(format!("{}  {info}", icons::INFO))
                                            .small()
                                            .color(p.icon_emerald),
                                    );
                                }
                            },
                        );
                        left_col_height = left_resp.response.rect.height().max(246.0);

                        // Panel Pratinjau Mini di kanan (hanya tampil saat tombol Preview pane aktif)
                        if self.show_mini_preview_pane {
                            let placement = compute_print_placement_mm(
                                document.width_mm(),
                                document.height_mm(),
                                &self.paper_info,
                                &self.options,
                            );
                            self.render_mini_preview_pane(
                                ui,
                                Vec2::new(mini_pane_w, left_col_height),
                                document,
                                textures,
                                &placement,
                            );
                        }
                    });

                    ui.separator();

                    // Footer ala CorelDRAW (kiri: Pratinjau Cetak..., Panel Pratinjau, PDF; kanan: Cetak & Batal)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let preview_btn = egui::Button::new(
                            RichText::new(format!(
                                "{}  {}",
                                icons::MAGNIFYING_GLASS,
                                tr("print.preview_btn")
                            ))
                            .size(12.0)
                            .strong()
                            .color(p.accent_amber),
                        )
                        .fill(p.accent_amber_soft)
                        .stroke(Stroke::new(1.0, p.accent_amber_border))
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                        .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT));
                        if ui
                            .add(preview_btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            open_preview_requested = true;
                        }

                        // Tombol Toggle Panel Pratinjau di samping Pratinjau Cetak
                        let (pane_fill, pane_stroke, pane_col) = if self.show_mini_preview_pane {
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
                        let pane_btn = egui::Button::new(
                            RichText::new(format!(
                                "{}  {}",
                                icons::SIDEBAR_SIMPLE,
                                tr("print.preview_pane")
                            ))
                            .size(12.0)
                            .strong()
                            .color(pane_col),
                        )
                        .fill(pane_fill)
                        .stroke(pane_stroke)
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                        .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT));
                        if ui
                            .add(pane_btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("print.preview_pane_tip"))
                            .clicked()
                        {
                            self.show_mini_preview_pane = !self.show_mini_preview_pane;
                        }

                        let mut pdf_job = egui::text::LayoutJob::default();
                        pdf_job.append(
                            icons::FILE_PDF,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(15.0),
                                color: p.text_primary,
                                valign: Align::Center,
                                ..Default::default()
                            },
                        );
                        pdf_job.append(
                            "  PDF",
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(12.0),
                                color: p.text_primary,
                                valign: Align::Center,
                                ..Default::default()
                            },
                        );
                        let pdf_btn = egui::Button::new(pdf_job)
                            .fill(p.bg_control)
                            .stroke(Stroke::new(1.0, p.border_subtle))
                            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                            .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT));
                        if ui
                            .add(pdf_btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("print.open_pdf"))
                            .clicked()
                        {
                            fallback_pdf_requested = true;
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let is_offline = self.printer_status.is_unavailable();
                            let can_print = !self.options.printer_name.is_empty()
                                && !is_offline
                                && !is_printing
                                && !props_dialog_open;
                            let print_label = if is_printing {
                                format!("{}  {}", icons::SPINNER, tr("print.sending"))
                            } else {
                                format!("{}  {}", icons::PRINTER, tr("print.print_now"))
                            };
                            let print_resp = ui
                                .add_enabled(can_print, theme::confirm_button(print_label))
                                .on_disabled_hover_text(if is_offline {
                                    tr("print.offline_tip")
                                } else {
                                    tr("print.select_printer_tip")
                                });
                            if print_resp.clicked() {
                                trigger_print = true;
                            }
                            if ui
                                .add(theme::cancel_button(format!(
                                    "{} ({})",
                                    tr("common.cancel"),
                                    ShortcutAction::Cancel.label()
                                )))
                                .clicked()
                            {
                                close_requested = true;
                            }
                        });
                    });
                });
            });

        if open_preview_requested {
            self.fit_requested = true;
            self.fit_width_requested = false;
            self.pan_offset = Vec2::ZERO;
            self.mode = PrintViewMode::FullPreview;
            return PrintPreviewResult::None;
        }
        if !window_open || close_requested {
            self.mode = PrintViewMode::Closed;
            return PrintPreviewResult::Closed;
        }
        if open_props_requested {
            return PrintPreviewResult::OpenPrinterProperties {
                printer_name: self.options.printer_name.clone(),
                current_devmode: self.options.devmode_bytes.clone(),
            };
        }
        if fallback_pdf_requested {
            self.mode = PrintViewMode::Closed;
            return PrintPreviewResult::FallbackOpenPdf {
                include_cut_marks: self.options.include_cut_marks,
            };
        }
        if trigger_print
            && !self.options.printer_name.is_empty()
            && !self.printer_status.is_unavailable()
        {
            return PrintPreviewResult::PrintNow {
                options: self.options.clone(),
                close_after: true,
            };
        }

        PrintPreviewResult::None
    }

    /// Merender pratinjau mini live di sisi kanan Dialog Print (`Preview pane` ala CorelDRAW).
    fn render_mini_preview_pane(
        &self,
        ui: &mut egui::Ui,
        pane_size: Vec2,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        placement: &PrintPlacementMm,
    ) {
        let p = theme::palette();
        let clipped = artwork_reaches_unprintable_margin(document, &self.paper_info, placement);

        egui::Frame::NONE
            .fill(p.bg_layer_row)
            .stroke(Stroke::new(1.0, p.border_subtle))
            .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                let inner_w = (pane_size.x - 16.0).max(160.0);
                let inner_h = (pane_size.y - 16.0).max(200.0);
                ui.set_min_size(Vec2::new(inner_w, inner_h));
                ui.set_max_width(inner_w);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let well_h = (inner_h - 24.0).max(150.0);
                    let (well_rect, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, well_h), Sense::hover());

                    let well_bg = if theme::is_light_theme() {
                        p.bg_control
                    } else {
                        p.bg_input
                    };
                    let painter = ui.painter();
                    painter.rect_filled(
                        well_rect,
                        CornerRadius::same(theme::CONTROL_RADIUS),
                        well_bg,
                    );
                    painter.rect_stroke(
                        well_rect,
                        CornerRadius::same(theme::CONTROL_RADIUS),
                        Stroke::new(1.0, p.border_subtle),
                        StrokeKind::Inside,
                    );

                    // Hitung persegi kertas putih proporsional di tengah kotak pratinjau
                    let paper_w_mm = self.paper_info.paper_width_mm.max(10.0) as f32;
                    let paper_h_mm = self.paper_info.paper_height_mm.max(10.0) as f32;
                    let pad = 12.0;
                    let avail_w = (well_rect.width() - pad * 2.0).max(32.0);
                    let avail_h = (well_rect.height() - pad * 2.0).max(32.0);
                    let pt_per_mm = (avail_w / paper_w_mm).min(avail_h / paper_h_mm);
                    let paper_rect = Rect::from_center_size(
                        well_rect.center(),
                        Vec2::new(paper_w_mm * pt_per_mm, paper_h_mm * pt_per_mm),
                    );

                    painter.rect_filled(
                        paper_rect.translate(Vec2::new(2.0, 3.0)),
                        0.0,
                        Color32::from_black_alpha(70),
                    );
                    painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

                    let mm_to_screen = |x_mm: f64, y_mm: f64| -> Pos2 {
                        Pos2::new(
                            paper_rect.min.x + x_mm as f32 * pt_per_mm,
                            paper_rect.min.y + y_mm as f32 * pt_per_mm,
                        )
                    };

                    let sheet_painter = ui.painter_at(paper_rect);
                    for layer in &document.layers {
                        if !layer.visible {
                            continue;
                        }
                        let px1 = placement.origin_x_mm + layer.x_mm * placement.scale;
                        let py1 = placement.origin_y_mm + layer.y_mm * placement.scale;
                        let px2 = px1 + layer.width_mm * placement.scale;
                        let py2 = py1 + layer.height_mm * placement.scale;
                        let rect =
                            Rect::from_min_max(mm_to_screen(px1, py1), mm_to_screen(px2, py2));

                        match &layer.kind {
                            LayerKind::Image { asset_id } => {
                                let img_rect = if let Some(frame) = &layer.polaroid {
                                    draw_polaroid_card_chrome(
                                        &sheet_painter,
                                        rect,
                                        frame,
                                        pt_per_mm * placement.scale as f32,
                                    );
                                    let (wx, wy, ww, wh) = frame.photo_window_mm(
                                        layer.x_mm,
                                        layer.y_mm,
                                        layer.width_mm,
                                        layer.height_mm,
                                        layer.rotation_quarter,
                                    );
                                    let wx1 = placement.origin_x_mm + wx * placement.scale;
                                    let wy1 = placement.origin_y_mm + wy * placement.scale;
                                    Rect::from_min_max(
                                        mm_to_screen(wx1, wy1),
                                        mm_to_screen(
                                            wx1 + ww * placement.scale,
                                            wy1 + wh * placement.scale,
                                        ),
                                    )
                                } else {
                                    rect
                                };
                                if let Some(tex) =
                                    lookup_layer_texture(textures, *asset_id, layer.color)
                                {
                                    draw_transformed_image(
                                        &sheet_painter,
                                        tex.id(),
                                        img_rect,
                                        layer.crop,
                                        layer.rotation_quarter,
                                        layer.flip_h,
                                        layer.flip_v,
                                    );
                                }
                                if let Some(frame) = &layer.polaroid
                                    && !frame.caption.trim().is_empty()
                                {
                                    let (cx, cy, cw, ch) = frame.caption_rect_mm(
                                        layer.x_mm,
                                        layer.y_mm,
                                        layer.width_mm,
                                        layer.height_mm,
                                        layer.rotation_quarter,
                                    );
                                    let cx1 = placement.origin_x_mm + cx * placement.scale;
                                    let cy1 = placement.origin_y_mm + cy * placement.scale;
                                    let cap_rect = Rect::from_min_max(
                                        mm_to_screen(cx1, cy1),
                                        mm_to_screen(
                                            cx1 + cw * placement.scale,
                                            cy1 + ch * placement.scale,
                                        ),
                                    );
                                    draw_polaroid_caption(
                                        ui.ctx(),
                                        &sheet_painter,
                                        cap_rect,
                                        frame,
                                        pt_per_mm * placement.scale as f32,
                                    );
                                }
                            }
                            LayerKind::Text(text_data) => {
                                let font_mm =
                                    pt_to_mm(f64::from(text_data.font_size_pt)) * placement.scale;
                                let font_px = (font_mm as f32 * pt_per_mm).max(3.0);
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
                                let (align, anchor_x) = match text_data.alignment {
                                    TextAlign::Left => (Align2::LEFT_TOP, rect.min.x),
                                    TextAlign::Center => (Align2::CENTER_TOP, rect.center().x),
                                    TextAlign::Right => (Align2::RIGHT_TOP, rect.max.x),
                                };
                                for (idx, line) in text_data.content.lines().enumerate() {
                                    if !line.is_empty() {
                                        sheet_painter.text(
                                            Pos2::new(anchor_x, rect.min.y + idx as f32 * line_h),
                                            align,
                                            line,
                                            font_id.clone(),
                                            color,
                                        );
                                    }
                                }
                            }
                            LayerKind::Placeholder { .. } => {}
                        }
                    }

                    if self.options.include_cut_marks {
                        let stroke = Stroke::new(0.8, Color32::from_rgb(70, 70, 70));
                        for layer in &document.layers {
                            if !layer.visible || !layer.is_image() {
                                continue;
                            }
                            let px1 = placement.origin_x_mm + layer.x_mm * placement.scale;
                            let py1 = placement.origin_y_mm + layer.y_mm * placement.scale;
                            let px2 = px1 + layer.width_mm * placement.scale;
                            let py2 = py1 + layer.height_mm * placement.scale;
                            let r =
                                Rect::from_min_max(mm_to_screen(px1, py1), mm_to_screen(px2, py2));
                            sheet_painter.rect_stroke(r, 0.0, stroke, StrokeKind::Middle);
                        }
                    }

                    painter.rect_stroke(
                        paper_rect,
                        0.0,
                        Stroke::new(
                            1.0,
                            if clipped {
                                p.accent_amber
                            } else {
                                p.border_strong
                            },
                        ),
                        StrokeKind::Outside,
                    );

                    // Footer mini preview: info lembar & skala
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("1 / 1  •  {:.0}%", placement.scale * 100.0))
                                .small()
                                .color(p.text_secondary),
                        );
                        if clipped {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(icons::WARNING).small().color(p.accent_amber),
                                )
                                .on_hover_text(tr("print.clipped_warning"));
                            });
                        }
                    });
                });
            });
    }

    // =========================================================================
    // 2) PRINT PREVIEW LAYAR PENUH MENEMPEL (DOCKED FULL WORKSPACE)
    // =========================================================================

    pub fn show_full_preview(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        is_printing: bool,
        props_dialog_open: bool,
    ) -> PrintPreviewResult {
        if self.mode != PrintViewMode::FullPreview {
            return PrintPreviewResult::None;
        }

        let p = theme::palette();
        let mut close_requested = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut print_now_keep = false;
        let mut print_and_close = false;
        let mut open_props_requested = false;
        let mut fallback_pdf_requested = false;

        let placement = compute_print_placement_mm(
            document.width_mm(),
            document.height_mm(),
            &self.paper_info,
            &self.options,
        );
        let artwork_clipped =
            artwork_reaches_unprintable_margin(document, &self.paper_info, &placement);

        let full_rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full_rect, 0.0, p.bg_canvas);

        // --- A) TOOLBAR ATAS PRINT PREVIEW ---
        egui::Frame::NONE
            .fill(p.bg_chrome)
            .stroke(Stroke::new(1.0, p.border_subtle))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let is_offline = self.printer_status.is_unavailable();
                    let can_print = !self.options.printer_name.is_empty()
                        && !is_offline
                        && !is_printing
                        && !props_dialog_open;
                    let offline_tip = tr("print.offline_tip");

                    // Tombol Cetak & Cetak + Tutup (gaya tombol DM Studio)
                    let print_lbl = if is_printing {
                        format!("{} {}", icons::SPINNER, tr("print.sending"))
                    } else {
                        format!("{} {}", icons::PRINTER, tr("print.print_now"))
                    };
                    let print_btn = ui
                        .add_enabled(can_print, theme::confirm_bar_button(print_lbl))
                        .on_disabled_hover_text(&offline_tip);
                    if can_print
                        && print_btn
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                    {
                        print_now_keep = true;
                    }
                    let print_close_btn = ui
                        .add_enabled(
                            can_print,
                            theme::bar_button(format!(
                                "{} {}",
                                icons::PRINTER,
                                tr("print.print_and_close")
                            )),
                        )
                        .on_disabled_hover_text(&offline_tip);
                    if can_print
                        && print_close_btn
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                    {
                        print_and_close = true;
                    }

                    ui.separator();

                    // Kontrol Zoom
                    if ui
                        .add(theme::bar_button(icons::MINUS))
                        .on_hover_text(tr("print.zoom_out_tip"))
                        .clicked()
                    {
                        self.fit_requested = false;
                        self.fit_width_requested = false;
                        self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.15, 4.0);
                    }
                    ui.label(
                        RichText::new(format!("{:.0}%", self.preview_zoom * 100.0))
                            .size(11.5)
                            .strong()
                            .color(p.text_primary),
                    );
                    if ui
                        .add(theme::bar_button(icons::PLUS))
                        .on_hover_text(tr("print.zoom_in_tip"))
                        .clicked()
                    {
                        self.fit_requested = false;
                        self.fit_width_requested = false;
                        self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.15, 4.0);
                    }
                    if ui
                        .add(theme::bar_button(format!(
                            "{} {}",
                            icons::FRAME_CORNERS,
                            tr("print.fit_short")
                        )))
                        .on_hover_text(tr("print.fit_screen"))
                        .clicked()
                    {
                        self.fit_requested = true;
                        self.fit_width_requested = false;
                        self.pan_offset = Vec2::ZERO;
                    }
                    if ui
                        .add(theme::bar_button(tr("print.fit_width")))
                        .on_hover_text(tr("print.fit_width_tip"))
                        .clicked()
                    {
                        self.fit_requested = false;
                        self.fit_width_requested = true;
                        self.pan_offset = Vec2::ZERO;
                    }
                    if ui
                        .add(theme::bar_button("1:1"))
                        .on_hover_text(tr("print.zoom_100_tip"))
                        .clicked()
                    {
                        self.fit_requested = false;
                        self.fit_width_requested = false;
                        self.preview_zoom = 1.0;
                        self.pan_offset = Vec2::ZERO;
                    }

                    ui.separator();

                    // Pilih Printer + Properti + Segarkan + Status
                    ui.label(
                        RichText::new(tr("print.printer_label"))
                            .small()
                            .color(p.text_secondary),
                    );
                    let selected_label = if self.options.printer_name.is_empty() {
                        tr("print.no_printer")
                    } else {
                        self.options.printer_name.clone()
                    };
                    let mut picked_printer = self.options.printer_name.clone();
                    egui::ComboBox::from_id_salt("full_preview_printer_combo")
                        .width(195.0)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for name in &self.printers {
                                ui.selectable_value(&mut picked_printer, name.clone(), name);
                            }
                        });
                    if picked_printer != self.options.printer_name {
                        self.options.printer_name = picked_printer;
                        self.options.devmode_bytes = None;
                        self.reload_paper_info(document);
                    }

                    let has_printer = !self.options.printer_name.is_empty();
                    if ui
                        .add_enabled(
                            has_printer && !props_dialog_open,
                            theme::bar_button(icons::GEAR),
                        )
                        .on_hover_text(tr("print.printer_props"))
                        .clicked()
                    {
                        open_props_requested = true;
                    }
                    if ui
                        .add(theme::bar_button(icons::ARROWS_CLOCKWISE))
                        .on_hover_text(tr("print.refresh_tip"))
                        .clicked()
                    {
                        let current = self.options.printer_name.clone();
                        self.refresh_printers(document, Some(&current));
                    }
                    if has_printer {
                        let (st_icon, st_col) = printer_status_badge(&self.printer_status);
                        ui.label(
                            RichText::new(format!("{st_icon} {}", self.printer_status.label()))
                                .small()
                                .strong()
                                .color(st_col),
                        );
                    }

                    // Pojok kanan: Tombol Tutup (keluar dari Print Preview kembali ke editor)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(theme::cancel_bar_button(format!(
                                "{} {}",
                                icons::X,
                                tr("print.close_btn")
                            )))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("print.close_tip"))
                            .clicked()
                        {
                            close_requested = true;
                        }
                    });
                });
            });

        // --- B) AREA UTAMA: PANEL KIRI (DUAL-TONE) + 3 ALAT VERTIKAL + KANVAS PREVIEW ---
        let remain_rect = ui.available_rect_before_wrap();
        let left_panel_w = 266.0_f32;
        let tool_strip_w = 36.0_f32;

        let left_rect = Rect::from_min_size(
            remain_rect.min,
            Vec2::new(left_panel_w, remain_rect.height()),
        );
        let strip_rect = Rect::from_min_size(
            Pos2::new(left_rect.max.x, remain_rect.min.y),
            Vec2::new(tool_strip_w, remain_rect.height()),
        );
        let canvas_area_rect = Rect::from_min_max(
            Pos2::new(strip_rect.max.x, remain_rect.min.y),
            remain_rect.max,
        );

        // 1) Panel Kiri Dual-Tone
        ui.painter().rect_filled(left_rect, 0.0, p.bg_card);
        ui.painter().line_segment(
            [left_rect.right_top(), left_rect.right_bottom()],
            Stroke::new(1.0, p.border_subtle),
        );
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect.shrink(8.0))
                .layout(Layout::top_down(Align::LEFT)),
        );
        left_ui.set_clip_rect(left_rect);
        egui::ScrollArea::vertical()
            .id_salt("print_preview_left_controls")
            .auto_shrink([false, false])
            .show(&mut left_ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let inner_w = ui.available_width();

                // Kartu 1: Salinan & Skala + Reset
                egui::Frame::NONE
                    .fill(p.bg_layer_row)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 16.0).max(160.0));
                        ui.spacing_mut().item_spacing.y = 6.0;

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("print.copies"))
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            let mut copies = self.options.copies.max(1);
                            if ui
                                .add(egui::DragValue::new(&mut copies).speed(1).range(1..=99))
                                .changed()
                            {
                                self.options.copies = copies.clamp(1, 99);
                            }
                        });

                        ui.separator();

                        ui.label(
                            RichText::new(tr("print.scale_section"))
                                .size(11.5)
                                .strong()
                                .color(p.text_primary),
                        );

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let is_100 =
                                matches!(self.options.scale_mode, PrintScaleMode::ActualSize100);
                            let is_fit =
                                matches!(self.options.scale_mode, PrintScaleMode::FitPrintableArea);
                            if toggle_pill_btn(ui, &tr("print.scale_100_short"), is_100).clicked() {
                                self.options.scale_mode = PrintScaleMode::ActualSize100;
                            }
                            if toggle_pill_btn(ui, &tr("print.scale_fit_short"), is_fit).clicked() {
                                self.options.scale_mode = PrintScaleMode::FitPrintableArea;
                            }
                        });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new(tr("print.scale_label"))
                                    .small()
                                    .color(p.text_secondary),
                            );
                            let mut scale_pct = placement.scale * 100.0;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut scale_pct)
                                        .speed(0.5)
                                        .range(10.0..=400.0)
                                        .fixed_decimals(1)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                self.options.scale_mode = PrintScaleMode::CustomPercent(scale_pct);
                            }
                            let is_default_scale =
                                matches!(self.options.scale_mode, PrintScaleMode::ActualSize100);
                            if ui
                                .add_enabled(
                                    !is_default_scale,
                                    theme::bar_button(format!(
                                        "{} {}",
                                        icons::ARROW_COUNTER_CLOCKWISE,
                                        tr("print.reset")
                                    )),
                                )
                                .on_hover_text(tr("print.reset_scale_tip"))
                                .clicked()
                            {
                                self.options.scale_mode = PrintScaleMode::ActualSize100;
                            }
                        });
                    });

                // Kartu 2: Posisi di Kertas (Grid 9 Titik + Offset X/Y + Reset)
                egui::Frame::NONE
                    .fill(p.bg_layer_row)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 16.0).max(160.0));
                        ui.spacing_mut().item_spacing.y = 7.0;

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("print.position_title"))
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let is_default_pos = matches!(
                                    self.options.position_mode,
                                    PrintPositionMode::CenterOnPaper
                                        | PrintPositionMode::Anchor(1, 1)
                                ) && self.options.offset_x_mm.abs() < 1e-4
                                    && self.options.offset_y_mm.abs() < 1e-4;
                                if ui
                                    .add_enabled(
                                        !is_default_pos,
                                        theme::bar_button(format!(
                                            "{} {}",
                                            icons::ARROW_COUNTER_CLOCKWISE,
                                            tr("print.reset")
                                        )),
                                    )
                                    .on_hover_text(tr("print.reset_pos_tip"))
                                    .clicked()
                                {
                                    self.options.position_mode = PrintPositionMode::CenterOnPaper;
                                    self.options.offset_x_mm = 0.0;
                                    self.options.offset_y_mm = 0.0;
                                }
                            });
                        });

                        // Grid 9 Titik + Input Offset X/Y di sebelahnya
                        let (cur_col, cur_row) = match self.options.position_mode {
                            PrintPositionMode::CenterOnPaper => (1, 1),
                            PrintPositionMode::TopLeft => (0, 0),
                            PrintPositionMode::Anchor(c, r) => (c.min(2), r.min(2)),
                        };

                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;

                            // 3x3 Anchor Grid
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                for row in 0..3_u8 {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        for col in 0..3_u8 {
                                            let selected = cur_col == col && cur_row == row;
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                Sense::click(),
                                            );
                                            let fill = if selected {
                                                p.accent_amber_fill
                                            } else if resp.hovered() {
                                                p.bg_control_hover
                                            } else {
                                                p.bg_input
                                            };
                                            let stroke = if selected {
                                                Stroke::new(1.2, p.accent_amber)
                                            } else {
                                                Stroke::new(1.0, p.border_strong)
                                            };
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(3),
                                                fill,
                                            );
                                            ui.painter().rect_stroke(
                                                r,
                                                CornerRadius::same(3),
                                                stroke,
                                                StrokeKind::Inside,
                                            );
                                            if selected {
                                                ui.painter().circle_filled(
                                                    r.center(),
                                                    2.8,
                                                    p.accent_amber,
                                                );
                                            }
                                            if resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                self.options.position_mode =
                                                    PrintPositionMode::Anchor(col, row);
                                                self.options.offset_x_mm = 0.0;
                                                self.options.offset_y_mm = 0.0;
                                            }
                                        }
                                    });
                                }
                            });

                            // Input Offset X & Y (mm)
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("X:").small().color(p.text_secondary));
                                    ui.add(
                                        egui::DragValue::new(&mut self.options.offset_x_mm)
                                            .speed(0.5)
                                            .range(-300.0..=300.0)
                                            .fixed_decimals(1)
                                            .suffix(" mm"),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Y:").small().color(p.text_secondary));
                                    ui.add(
                                        egui::DragValue::new(&mut self.options.offset_y_mm)
                                            .speed(0.5)
                                            .range(-300.0..=300.0)
                                            .fixed_decimals(1)
                                            .suffix(" mm"),
                                    );
                                });
                            });
                        });
                    });

                // Kartu 3: Opsi Cetak & Panduan
                egui::Frame::NONE
                    .fill(p.bg_layer_row)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 16.0).max(160.0));
                        ui.spacing_mut().item_spacing.y = 5.0;

                        ui.label(
                            RichText::new(tr("print.options_title"))
                                .size(11.5)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.checkbox(&mut self.options.include_cut_marks, tr("print.cut_marks"));
                        if self.options.include_cut_marks {
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.selectable_value(
                                    &mut self.options.cut_marks_style,
                                    CutMarksStyle::CornerMarks,
                                    tr("print.cut_corners"),
                                );
                                ui.selectable_value(
                                    &mut self.options.cut_marks_style,
                                    CutMarksStyle::FullOutline,
                                    tr("print.cut_outline"),
                                );
                            });
                        }
                        ui.checkbox(&mut self.show_printable_margin, tr("print.show_printable"));
                        ui.checkbox(&mut self.show_doc_boundary, tr("print.show_doc_border"));
                    });

                if let Some(err) = &self.error_message {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}  {err}", icons::WARNING))
                                .small()
                                .color(p.icon_coral),
                        )
                        .wrap(),
                    );
                }
                if let Some(info) = &self.info_message {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}  {info}", icons::INFO))
                                .small()
                                .color(p.icon_emerald),
                        )
                        .wrap(),
                    );
                }

                ui.add_space(4.0);
                if ui
                    .add_sized(
                        Vec2::new(inner_w, 26.0),
                        theme::bar_button(format!("{}  {}", icons::FILE_PDF, tr("print.open_pdf"))),
                    )
                    .clicked()
                {
                    fallback_pdf_requested = true;
                }
            });

        // 2) Strip 3 Tombol Alat Vertikal (Pick / Zoom / Hand) di kiri kanvas preview
        ui.painter().rect_filled(strip_rect, 0.0, p.bg_chrome);
        ui.painter().line_segment(
            [strip_rect.right_top(), strip_rect.right_bottom()],
            Stroke::new(1.0, p.border_subtle),
        );
        let mut strip_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(strip_rect.shrink2(Vec2::new(4.0, 8.0)))
                .layout(Layout::top_down(Align::Center)),
        );
        strip_ui.spacing_mut().item_spacing.y = 5.0;
        for (tool, icon, tip) in [
            (PreviewTool::Pick, icons::CURSOR, tr("print.tool_pick_tip")),
            (
                PreviewTool::Zoom,
                icons::MAGNIFYING_GLASS,
                tr("print.tool_zoom_tip"),
            ),
            (
                PreviewTool::Hand,
                icons::HAND_PALM,
                tr("print.tool_hand_tip"),
            ),
        ] {
            let active = self.active_tool == tool;
            let (btn_r, resp) = strip_ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            let fill = if active {
                p.accent_amber_fill
            } else if resp.hovered() {
                p.bg_control_hover
            } else {
                p.bg_control
            };
            let stroke = if active {
                Stroke::new(1.2, p.accent_amber_border)
            } else {
                Stroke::new(1.0, p.border_subtle)
            };
            let icon_col = if active {
                p.accent_amber
            } else {
                p.text_primary
            };
            strip_ui
                .painter()
                .rect_filled(btn_r, CornerRadius::same(theme::CONTROL_RADIUS), fill);
            strip_ui.painter().rect_stroke(
                btn_r,
                CornerRadius::same(theme::CONTROL_RADIUS),
                stroke,
                StrokeKind::Inside,
            );
            strip_ui.painter().text(
                btn_r.center(),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(14.5),
                icon_col,
            );
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip)
                .clicked()
            {
                self.active_tool = tool;
            }
        }

        // 3) Kanvas Preview Interaktif di Kanan
        let mut canvas_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(canvas_area_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        canvas_ui.set_clip_rect(canvas_area_rect);
        self.render_preview_canvas(
            &mut canvas_ui,
            document,
            textures,
            &placement,
            artwork_clipped,
        );

        // Proses event aksi
        if close_requested {
            self.mode = PrintViewMode::Closed;
            return PrintPreviewResult::Closed;
        }
        if open_props_requested {
            return PrintPreviewResult::OpenPrinterProperties {
                printer_name: self.options.printer_name.clone(),
                current_devmode: self.options.devmode_bytes.clone(),
            };
        }
        if fallback_pdf_requested {
            self.mode = PrintViewMode::Closed;
            return PrintPreviewResult::FallbackOpenPdf {
                include_cut_marks: self.options.include_cut_marks,
            };
        }
        if print_and_close && !self.options.printer_name.is_empty() {
            return PrintPreviewResult::PrintNow {
                options: self.options.clone(),
                close_after: true,
            };
        }
        if print_now_keep && !self.options.printer_name.is_empty() {
            return PrintPreviewResult::PrintNow {
                options: self.options.clone(),
                close_after: false,
            };
        }

        PrintPreviewResult::None
    }

    // =========================================================================
    // 3) KANVAS PREVIEW INTERAKTIF (PENGGARIS + ARSIRAN MARGIN + NOTIF OVERFLOW)
    // =========================================================================

    fn render_preview_canvas(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        placement: &PrintPlacementMm,
        artwork_clipped: bool,
    ) {
        let p = theme::palette();
        let outer_rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(outer_rect);

        const RULER: f32 = 22.0;
        const FOOTER_H: f32 = 26.0;

        let canvas_rect = Rect::from_min_max(
            Pos2::new(outer_rect.min.x + RULER, outer_rect.min.y + RULER),
            Pos2::new(
                outer_rect.max.x,
                (outer_rect.max.y - FOOTER_H).max(outer_rect.min.y + RULER + 40.0),
            ),
        );
        let response = ui.interact(
            canvas_rect,
            ui.scope_id().with("print_preview_canvas_area"),
            Sense::click_and_drag(),
        );

        let paper_w_mm = self.paper_info.paper_width_mm.max(10.0) as f32;
        let paper_h_mm = self.paper_info.paper_height_mm.max(10.0) as f32;
        let base_pt_per_mm = 96.0_f32 / 25.4;

        let avail_w = (canvas_rect.width() - 48.0).max(60.0);
        let avail_h = (canvas_rect.height() - 56.0).max(60.0);
        if self.fit_requested {
            let z = (avail_w / (paper_w_mm * base_pt_per_mm))
                .min(avail_h / (paper_h_mm * base_pt_per_mm))
                .clamp(0.15, 3.0);
            self.preview_zoom = z;
            self.fit_requested = false;
        } else if self.fit_width_requested {
            let z = (avail_w / (paper_w_mm * base_pt_per_mm)).clamp(0.15, 3.0);
            self.preview_zoom = z;
            self.fit_width_requested = false;
        }

        // Scroll roda mouse untuk zoom
        if response.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.5 {
                let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                self.preview_zoom = (self.preview_zoom * factor).clamp(0.15, 4.0);
            }
        }

        let pt_per_mm = base_pt_per_mm * self.preview_zoom;
        let paper_size = Vec2::new(paper_w_mm * pt_per_mm, paper_h_mm * pt_per_mm);
        let paper_center = canvas_rect.center() + self.pan_offset;
        let paper_rect = Rect::from_center_size(paper_center, paper_size);

        // Interaksi sesuai alat aktif (Pick / Zoom / Hand) + pan klik tengah
        let middle_drag = ui.input(|i| i.pointer.middle_down());
        if response.hovered() {
            let cursor = match self.active_tool {
                PreviewTool::Pick => {
                    if response.dragged_by(egui::PointerButton::Primary) {
                        CursorIcon::Grabbing
                    } else {
                        CursorIcon::Move
                    }
                }
                PreviewTool::Zoom => CursorIcon::ZoomIn,
                PreviewTool::Hand => {
                    if response.dragged() {
                        CursorIcon::Grabbing
                    } else {
                        CursorIcon::Grab
                    }
                }
            };
            ui.ctx().set_cursor_icon(cursor);
        }

        if response.dragged() {
            let delta = response.drag_delta();
            if middle_drag || self.active_tool == PreviewTool::Hand {
                self.pan_offset += delta;
            } else if self.active_tool == PreviewTool::Pick
                && response.dragged_by(egui::PointerButton::Primary)
            {
                self.options.offset_x_mm = (self.options.offset_x_mm
                    + f64::from(delta.x / pt_per_mm))
                .clamp(-300.0, 300.0);
                self.options.offset_y_mm = (self.options.offset_y_mm
                    + f64::from(delta.y / pt_per_mm))
                .clamp(-300.0, 300.0);
            }
        }
        if self.active_tool == PreviewTool::Zoom {
            if response.clicked_by(egui::PointerButton::Primary) {
                let alt = ui.input(|i| i.modifiers.alt);
                let factor = if alt { 1.0 / 1.25 } else { 1.25 };
                self.preview_zoom = (self.preview_zoom * factor).clamp(0.15, 4.0);
            } else if response.secondary_clicked() {
                self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.15, 4.0);
            }
        }

        self.last_cursor_mm = response.hover_pos().map(|pos| {
            (
                f64::from((pos.x - paper_rect.min.x) / pt_per_mm),
                f64::from((pos.y - paper_rect.min.y) / pt_per_mm),
            )
        });

        let painter = ui.painter();
        painter.rect_filled(canvas_rect, 0.0, p.bg_canvas);

        let canvas_painter = ui.painter_at(canvas_rect);

        // Bayangan kertas & lembar kertas fisik putih
        canvas_painter.rect_filled(
            paper_rect.translate(Vec2::new(4.0, 5.0)),
            0.0,
            Color32::from_black_alpha(90),
        );
        canvas_painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

        let mm_to_screen = |x_mm: f64, y_mm: f64| -> Pos2 {
            Pos2::new(
                paper_rect.min.x + x_mm as f32 * pt_per_mm,
                paper_rect.min.y + y_mm as f32 * pt_per_mm,
            )
        };

        // 1. Render seluruh layer dokumen di dalam klip kertas fisik
        let sheet_clip = canvas_rect.intersect(paper_rect);
        let sheet_painter = ui.painter_at(sheet_clip);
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
                    let img_rect = if let Some(frame) = &layer.polaroid {
                        draw_polaroid_card_chrome(
                            &sheet_painter,
                            rect,
                            frame,
                            pt_per_mm * placement.scale as f32,
                        );
                        let (wx, wy, ww, wh) = frame.photo_window_mm(
                            layer.x_mm,
                            layer.y_mm,
                            layer.width_mm,
                            layer.height_mm,
                            layer.rotation_quarter,
                        );
                        let wx1 = placement.origin_x_mm + wx * placement.scale;
                        let wy1 = placement.origin_y_mm + wy * placement.scale;
                        Rect::from_min_max(
                            mm_to_screen(wx1, wy1),
                            mm_to_screen(wx1 + ww * placement.scale, wy1 + wh * placement.scale),
                        )
                    } else {
                        rect
                    };
                    if let Some(tex) = lookup_layer_texture(textures, *asset_id, layer.color) {
                        draw_transformed_image(
                            &sheet_painter,
                            tex.id(),
                            img_rect,
                            layer.crop,
                            layer.rotation_quarter,
                            layer.flip_h,
                            layer.flip_v,
                        );
                    }
                    if let Some(frame) = &layer.polaroid
                        && !frame.caption.trim().is_empty()
                    {
                        let (cx, cy, cw, ch) = frame.caption_rect_mm(
                            layer.x_mm,
                            layer.y_mm,
                            layer.width_mm,
                            layer.height_mm,
                            layer.rotation_quarter,
                        );
                        let cx1 = placement.origin_x_mm + cx * placement.scale;
                        let cy1 = placement.origin_y_mm + cy * placement.scale;
                        let cap_rect = Rect::from_min_max(
                            mm_to_screen(cx1, cy1),
                            mm_to_screen(cx1 + cw * placement.scale, cy1 + ch * placement.scale),
                        );
                        draw_polaroid_caption(
                            ui.ctx(),
                            &sheet_painter,
                            cap_rect,
                            frame,
                            pt_per_mm * placement.scale as f32,
                        );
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
                LayerKind::Placeholder { .. } => {}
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
                        sheet_painter.rect_stroke(r, 0.0, stroke, StrokeKind::Middle);
                    }
                    CutMarksStyle::CornerMarks => {
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x - mark_len, r.min.y), r.left_top()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x, r.min.y - mark_len), r.left_top()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [r.right_top(), Pos2::new(r.max.x + mark_len, r.min.y)],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [Pos2::new(r.max.x, r.min.y - mark_len), r.right_top()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [Pos2::new(r.min.x - mark_len, r.max.y), r.left_bottom()],
                            stroke,
                        );
                        sheet_painter.line_segment(
                            [r.left_bottom(), Pos2::new(r.min.x, r.max.y + mark_len)],
                            stroke,
                        );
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

        // 3. Arsiran abu lembut pada area margin tidak-tercetak printer + garis batas putus-putus
        if self.show_printable_margin {
            let p_min = mm_to_screen(
                self.paper_info.printable_offset_x_mm,
                self.paper_info.printable_offset_y_mm,
            );
            let p_max = mm_to_screen(
                self.paper_info.printable_offset_x_mm + self.paper_info.printable_width_mm,
                self.paper_info.printable_offset_y_mm + self.paper_info.printable_height_mm,
            );
            let printable_rect = Rect::from_min_max(p_min, p_max).intersect(paper_rect);
            let shade = Color32::from_rgba_unmultiplied(120, 128, 140, 72);
            if printable_rect.min.y > paper_rect.min.y {
                sheet_painter.rect_filled(
                    Rect::from_min_max(
                        paper_rect.min,
                        Pos2::new(paper_rect.max.x, printable_rect.min.y),
                    ),
                    0.0,
                    shade,
                );
            }
            if printable_rect.max.y < paper_rect.max.y {
                sheet_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(paper_rect.min.x, printable_rect.max.y),
                        paper_rect.max,
                    ),
                    0.0,
                    shade,
                );
            }
            if printable_rect.min.x > paper_rect.min.x {
                sheet_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(paper_rect.min.x, printable_rect.min.y),
                        Pos2::new(printable_rect.min.x, printable_rect.max.y),
                    ),
                    0.0,
                    shade,
                );
            }
            if printable_rect.max.x < paper_rect.max.x {
                sheet_painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(printable_rect.max.x, printable_rect.min.y),
                        Pos2::new(paper_rect.max.x, printable_rect.max.y),
                    ),
                    0.0,
                    shade,
                );
            }
            draw_dashed_rect(
                &canvas_painter,
                printable_rect,
                Stroke::new(
                    1.0,
                    if artwork_clipped {
                        p.accent_amber
                    } else {
                        p.icon_sky
                    },
                ),
                5.0,
                4.0,
            );
        }

        // 4. Panduan batas dokumen
        if self.show_doc_boundary {
            let d_min = mm_to_screen(placement.origin_x_mm, placement.origin_y_mm);
            let d_max = mm_to_screen(
                placement.origin_x_mm + placement.rendered_width_mm,
                placement.origin_y_mm + placement.rendered_height_mm,
            );
            draw_dashed_rect(
                &canvas_painter,
                Rect::from_min_max(d_min, d_max),
                Stroke::new(1.0, p.icon_sky),
                6.0,
                4.0,
            );
        }

        // Garis tepi kertas fisik
        canvas_painter.rect_stroke(
            paper_rect,
            0.0,
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Outside,
        );

        // 5. Notifikasi peringatan otomatis di atas kanvas saat area cetak melewati margin printer
        if artwork_clipped {
            let warn_rect = Rect::from_min_size(
                Pos2::new(canvas_rect.min.x + 12.0, canvas_rect.min.y + 8.0),
                Vec2::new((canvas_rect.width() - 24.0).min(560.0), 26.0),
            );
            canvas_painter.rect_filled(
                warn_rect,
                CornerRadius::same(theme::CONTROL_RADIUS),
                p.accent_amber_soft,
            );
            canvas_painter.rect_stroke(
                warn_rect,
                CornerRadius::same(theme::CONTROL_RADIUS),
                Stroke::new(1.0, p.accent_amber_border),
                StrokeKind::Inside,
            );
            canvas_painter.text(
                Pos2::new(warn_rect.min.x + 10.0, warn_rect.center().y),
                Align2::LEFT_CENTER,
                format!("{}  {}", icons::WARNING, tr("print.clipped_warning")),
                FontId::proportional(11.5),
                p.accent_amber,
            );
        }

        // 6. Penggaris mm (atas & kiri)
        draw_preview_rulers(
            painter,
            outer_rect,
            canvas_rect,
            paper_rect,
            pt_per_mm,
            RULER,
        );

        // 7. Bar info bawah pratinjau
        let footer_rect = Rect::from_min_max(
            Pos2::new(outer_rect.min.x, canvas_rect.max.y),
            outer_rect.max,
        );
        painter.rect_filled(footer_rect, 0.0, p.bg_chrome);
        painter.line_segment(
            [footer_rect.left_top(), footer_rect.right_top()],
            Stroke::new(1.0, p.border_subtle),
        );
        let cursor_str = match self.last_cursor_mm {
            Some((cx, cy)) => format!(
                "   •   {}: {:.1}, {:.1} mm",
                tr("print.footer_cursor"),
                cx,
                cy
            ),
            None => String::new(),
        };
        let footer_text = format!(
            "{}: {:.1} × {:.1} mm ({} DPI)   •   {} {:.1}%   •   Offset: ({:+.1}, {:+.1}) mm{cursor_str}",
            tr("panel.doc.paper"),
            self.paper_info.paper_width_mm,
            self.paper_info.paper_height_mm,
            self.paper_info.dpi_x,
            tr("print.scale_label"),
            placement.scale * 100.0,
            self.options.offset_x_mm,
            self.options.offset_y_mm,
        );
        painter.text(
            Pos2::new(footer_rect.min.x + 10.0, footer_rect.center().y),
            Align2::LEFT_CENTER,
            footer_text,
            FontId::proportional(11.0),
            p.text_secondary,
        );
    }
}

/// Ikon & warna tema untuk status real-time printer dari Windows PnP & Spooler.
fn printer_status_badge(status: &PrinterStatus) -> (&'static str, Color32) {
    let p = theme::palette();
    match status {
        PrinterStatus::Ready => (icons::CHECK_CIRCLE, p.icon_emerald),
        PrinterStatus::Idle => (icons::MOON, p.icon_cyan),
        PrinterStatus::NotConnected | PrinterStatus::Offline => (icons::PLUGS, p.icon_coral),
        PrinterStatus::Paused => (icons::PAUSE_CIRCLE, p.accent_amber),
        PrinterStatus::Printing { .. } => (icons::PRINTER, p.icon_sky),
        PrinterStatus::PaperJam
        | PrinterStatus::PaperOut
        | PrinterStatus::DoorOpen
        | PrinterStatus::NoToner
        | PrinterStatus::Error => (icons::WARNING, p.icon_coral),
        PrinterStatus::Unknown => (icons::QUESTION, p.text_muted),
    }
}

/// Tombol pil pilihan mode mengikuti gaya tema DM Studio.
fn toggle_pill_btn(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let p = theme::palette();
    let (fill, stroke, text_col) = if active {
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
        egui::Button::new(RichText::new(label).size(11.0).strong().color(text_col))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
            .min_size(Vec2::new(0.0, 22.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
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
