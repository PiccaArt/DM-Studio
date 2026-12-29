//! Dialog Buat Dokumen Baru & Pengaturan Dokumen lengkap bergaya CorelDRAW 2020
//! (Umum, Preset, Jumlah Halaman, Mode Warna, Dimensi dengan pilihan satuan tampilan
//! mm/cm/in/px, ikon Orientasi visual, Resolusi DPI, Margin, dan Pengaturan Profil Warna).
//! Catatan: posisi & ukuran dokumen tetap selalu disimpan secara internal dalam milimeter.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::{
    CmykProfile, ColorMode, DocumentSettings, GrayscaleProfile, MAX_PAPER_MM, MIN_PAPER_MM,
    MarginsMm, Orientation, PaperPreset, RenderingIntent, RgbProfile,
};
use crate::core::i18n::tr;
use crate::core::units::{
    DisplayUnit as GlobalDisplayUnit, MAX_DPI, MIN_DPI, current_display_unit, mm_to_px_f64,
    px_to_mm,
};
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Mode dialog: membuat dokumen baru atau mengubah pengaturan dokumen saat ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentDialogMode {
    CreateNew,
    EditCurrent,
}

/// Satuan tampilan untuk input Lebar & Tinggi di dialog (internal tetap selalu mm).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DisplayUnit {
    #[default]
    Millimeters,
    Centimeters,
    Meters,
    Inches,
    Pixels,
}

impl DisplayUnit {
    const ALL: [Self; 5] = [
        Self::Millimeters,
        Self::Centimeters,
        Self::Meters,
        Self::Inches,
        Self::Pixels,
    ];

    fn from_global(u: GlobalDisplayUnit) -> Self {
        match u {
            GlobalDisplayUnit::Mm => Self::Millimeters,
            GlobalDisplayUnit::Cm => Self::Centimeters,
            GlobalDisplayUnit::M => Self::Meters,
        }
    }

    fn combo_label(self) -> String {
        match self {
            Self::Millimeters => tr("newdoc.unit.mm"),
            Self::Centimeters => tr("newdoc.unit.cm"),
            Self::Meters => tr("unit.meters"),
            Self::Inches => tr("newdoc.unit.in"),
            Self::Pixels => tr("newdoc.unit.px"),
        }
    }

    const fn suffix(self) -> &'static str {
        match self {
            Self::Millimeters => " mm",
            Self::Centimeters => " cm",
            Self::Meters => " m",
            Self::Inches => " in",
            Self::Pixels => " px",
        }
    }

    const fn decimals(self) -> usize {
        match self {
            Self::Millimeters => 1,
            Self::Centimeters | Self::Inches => 2,
            Self::Meters => 3,
            Self::Pixels => 0,
        }
    }

    const fn speed(self) -> f64 {
        match self {
            Self::Millimeters => 0.5,
            Self::Centimeters => 0.05,
            Self::Meters => 0.002,
            Self::Inches => 0.02,
            Self::Pixels => 2.0,
        }
    }

    fn convert_from_mm(self, mm: f64, dpi: u32) -> f64 {
        match self {
            Self::Millimeters => mm,
            Self::Centimeters => mm / 10.0,
            Self::Meters => mm / 1000.0,
            Self::Inches => mm / 25.4,
            Self::Pixels => mm_to_px_f64(mm, dpi).round(),
        }
    }

    fn convert_to_mm(self, val: f64, dpi: u32) -> f64 {
        match self {
            Self::Millimeters => val,
            Self::Centimeters => val * 10.0,
            Self::Meters => val * 1000.0,
            Self::Inches => val * 25.4,
            Self::Pixels => px_to_mm(val, dpi),
        }
    }
}

/// Profil preset cepat ala CorelDRAW (mengisi kertas, DPI, mode warna, dan margin sekaligus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DocumentPresetProfile {
    #[default]
    Custom,
    PhotoPrintA4,
    PhotoPrint4R,
    PosterA3,
    FolioF4,
    CmykPrintA3Plus,
    WebScreen,
}

impl DocumentPresetProfile {
    const ALL: [Self; 7] = [
        Self::Custom,
        Self::PhotoPrintA4,
        Self::PhotoPrint4R,
        Self::PosterA3,
        Self::FolioF4,
        Self::CmykPrintA3Plus,
        Self::WebScreen,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Custom => "Kustom",
            Self::PhotoPrintA4 => "Standar Cetak Foto (A4 • 300 DPI)",
            Self::PhotoPrint4R => "Kertas Foto 4R (102×152 mm • 300 DPI)",
            Self::PosterA3 => "Poster A3 (297×420 mm • 300 DPI)",
            Self::FolioF4 => "F4 / Folio (215×330 mm • 300 DPI)",
            Self::CmykPrintA3Plus => "Percetakan A3+ (CMYK • 300 DPI)",
            Self::WebScreen => "Layar / Web (RGB • 96 DPI)",
        }
    }

    fn apply_to(self, settings: &mut DocumentSettings) {
        match self {
            Self::Custom => {}
            Self::PhotoPrintA4 => {
                settings.orientation = Orientation::Portrait;
                settings.apply_preset(PaperPreset::A4);
                settings.dpi = 300;
                settings.color_mode = ColorMode::Rgb;
                settings.margins = MarginsMm::uniform(5.0);
            }
            Self::PhotoPrint4R => {
                settings.orientation = Orientation::Portrait;
                settings.apply_preset(PaperPreset::Photo4R);
                settings.dpi = 300;
                settings.color_mode = ColorMode::Rgb;
                settings.margins = MarginsMm::uniform(2.0);
            }
            Self::PosterA3 => {
                settings.orientation = Orientation::Portrait;
                settings.apply_preset(PaperPreset::A3);
                settings.dpi = 300;
                settings.color_mode = ColorMode::Rgb;
                settings.margins = MarginsMm::uniform(8.0);
            }
            Self::FolioF4 => {
                settings.orientation = Orientation::Portrait;
                settings.apply_preset(PaperPreset::F4);
                settings.dpi = 300;
                settings.color_mode = ColorMode::Rgb;
                settings.margins = MarginsMm::uniform(5.0);
            }
            Self::CmykPrintA3Plus => {
                settings.orientation = Orientation::Portrait;
                settings.apply_preset(PaperPreset::A3Plus);
                settings.dpi = 300;
                settings.color_mode = ColorMode::Cmyk;
                settings.margins = MarginsMm::uniform(10.0);
            }
            Self::WebScreen => {
                settings.orientation = Orientation::Landscape;
                settings.apply_preset(PaperPreset::A4);
                settings.dpi = 96;
                settings.color_mode = ColorMode::Rgb;
                settings.margins = MarginsMm::uniform(0.0);
            }
        }
    }
}

/// Hasil interaksi dialog Buat Dokumen Baru / Pengaturan Dokumen pada satu frame.
#[derive(Debug, Clone)]
pub enum NewDocumentDialogResult {
    /// Dialog masih terbuka dan belum dikonfirmasi.
    None,
    /// Pengguna menekan OK / Terapkan / Enter dengan pengaturan tervalidasi.
    Confirmed {
        mode: DocumentDialogMode,
        settings: DocumentSettings,
        page_count: usize,
    },
    /// Pengguna menekan Batal / Esc.
    Cancelled,
}

/// State internal Dialog Dokumen Baru / Pengaturan Dokumen bergaya CorelDRAW 2020.
#[derive(Debug, Clone)]
pub struct NewDocumentDialog {
    pub open: bool,
    mode: DocumentDialogMode,
    settings: DocumentSettings,
    preset_profile: DocumentPresetProfile,
    page_count: usize,
    display_unit: DisplayUnit,
    uniform_margin: bool,
    uniform_margin_mm: f64,
    color_settings_expanded: bool,
    error_message: Option<String>,
}

impl Default for NewDocumentDialog {
    fn default() -> Self {
        let settings = DocumentSettings::default();
        Self {
            open: false,
            mode: DocumentDialogMode::CreateNew,
            preset_profile: DocumentPresetProfile::Custom,
            page_count: 1,
            display_unit: DisplayUnit::Millimeters,
            uniform_margin: true,
            uniform_margin_mm: settings.margins.top,
            color_settings_expanded: false,
            settings,
            error_message: None,
        }
    }
}

impl NewDocumentDialog {
    /// Membuka dialog untuk membuat dokumen baru dengan nilai awal dari pengaturan saat ini.
    pub fn open_new(&mut self, initial: &DocumentSettings, next_doc_number: usize) {
        let mut settings = initial.clone();
        settings.name = format!("{} {next_doc_number}", tr("doc.untitled"));
        self.mode = DocumentDialogMode::CreateNew;
        self.preset_profile = DocumentPresetProfile::Custom;
        self.display_unit = DisplayUnit::from_global(current_display_unit());
        self.page_count = 1;
        self.uniform_margin = settings.margins.is_uniform();
        self.uniform_margin_mm = settings.margins.top;
        self.color_settings_expanded = false;
        self.settings = settings;
        self.error_message = None;
        self.open = true;
    }

    /// Membuka dialog untuk mengubah pengaturan kertas/margin/DPI/warna dokumen aktif.
    pub fn open_edit(&mut self, current: &DocumentSettings) {
        self.mode = DocumentDialogMode::EditCurrent;
        self.preset_profile = DocumentPresetProfile::Custom;
        self.display_unit = DisplayUnit::from_global(current_display_unit());
        self.page_count = 1;
        self.uniform_margin = current.margins.is_uniform();
        self.uniform_margin_mm = current.margins.top;
        self.color_settings_expanded = false;
        self.settings = current.clone();
        self.error_message = None;
        self.open = true;
    }

    /// Menampilkan dialog modal jika sedang terbuka.
    pub fn show(&mut self, ctx: &egui::Context) -> NewDocumentDialogResult {
        if !self.open {
            return NewDocumentDialogResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        // Lapisan latar redup di belakang dialog agar fokus tetap pada dialog.
        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("new_document_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(145));
            });

        let (window_title, confirm_label) = match self.mode {
            DocumentDialogMode::CreateNew => (
                format!("{}  {}", icons::FILE_PLUS, tr("newdoc.title_new")),
                tr("common.ok"),
            ),
            DocumentDialogMode::EditCurrent => (
                format!("{}  {}", icons::SLIDERS_HORIZONTAL, tr("newdoc.title_edit")),
                tr("common.apply"),
            ),
        };

        let label_col_w = 132.0_f32;
        let field_w = 290.0_f32;

        let mut window_open = true;
        egui::Window::new(&window_title)
            .id(egui::Id::unique("new_document_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([470.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &window_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;

                // =============================================================
                // BAGIAN 1: UMUM (General)
                // =============================================================
                ui.label(
                    RichText::new(tr("newdoc.section_general"))
                        .strong()
                        .color(theme::text_primary()),
                );
                ui.add_space(2.0);

                egui::Grid::new("corel_doc_general_grid")
                    .num_columns(2)
                    .min_col_width(label_col_w)
                    .spacing([12.0, 7.0])
                    .show(ui, |ui| {
                        // Nama
                        right_label(ui, label_col_w, &tr("newdoc.name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.name)
                                .desired_width(field_w)
                                .hint_text(tr("newdoc.name_hint")),
                        );
                        ui.end_row();

                        // Preset Cepat
                        right_label(ui, label_col_w, &tr("newdoc.preset"));
                        egui::ComboBox::from_id_salt("corel_preset_profile_combo")
                            .width(field_w)
                            .selected_text(self.preset_profile.label())
                            .show_ui(ui, |ui| {
                                for profile in DocumentPresetProfile::ALL {
                                    let selected = self.preset_profile == profile;
                                    if ui.selectable_label(selected, profile.label()).clicked() {
                                        self.preset_profile = profile;
                                        profile.apply_to(&mut self.settings);
                                        self.uniform_margin = self.settings.margins.is_uniform();
                                        self.uniform_margin_mm = self.settings.margins.top;
                                        self.error_message = None;
                                    }
                                }
                            });
                        ui.end_row();

                        // Jumlah halaman (hanya saat Buat Dokumen Baru)
                        if self.mode == DocumentDialogMode::CreateNew {
                            right_label(ui, label_col_w, &tr("newdoc.pages"));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.page_count)
                                        .speed(0.1)
                                        .range(1..=20),
                                );
                                ui.label(
                                    RichText::new(tr("newdoc.pages_hint"))
                                        .small()
                                        .color(theme::text_muted()),
                                );
                            });
                            ui.end_row();
                        }

                        // Mode warna utama (CMYK / RGB)
                        right_label(ui, label_col_w, &tr("newdoc.color_mode"));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 16.0;
                            if ui
                                .radio(self.settings.color_mode == ColorMode::Cmyk, "CMYK")
                                .on_hover_text("Mode warna standar percetakan offset / digital CMYK")
                                .clicked()
                            {
                                self.settings.color_mode = ColorMode::Cmyk;
                                self.preset_profile = DocumentPresetProfile::Custom;
                            }
                            if ui
                                .radio(self.settings.color_mode == ColorMode::Rgb, "RGB")
                                .on_hover_text("Mode warna standar cetak foto lab & layar RGB")
                                .clicked()
                            {
                                self.settings.color_mode = ColorMode::Rgb;
                                self.preset_profile = DocumentPresetProfile::Custom;
                            }
                        });
                        ui.end_row();
                    });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(2.0);

                // =============================================================
                // BAGIAN 2: DIMENSI (Dimensions)
                // =============================================================
                ui.label(
                    RichText::new(tr("newdoc.section_dimensions"))
                        .strong()
                        .color(theme::text_primary()),
                );
                ui.add_space(2.0);

                egui::Grid::new("corel_doc_dimensions_grid")
                    .num_columns(2)
                    .min_col_width(label_col_w)
                    .spacing([12.0, 7.0])
                    .show(ui, |ui| {
                        // Ukuran kertas (dikelompokkan lengkap ala CorelDRAW)
                        right_label(ui, label_col_w, &tr("newdoc.paper_size"));
                        egui::ComboBox::from_id_salt("corel_paper_size_combo")
                            .width(field_w)
                            .height(340.0)
                            .selected_text(self.settings.preset.label())
                            .show_ui(ui, |ui| {
                                combo_section_header(ui, "ISO Seri A");
                                for &preset in PaperPreset::iso_a_presets() {
                                    if ui
                                        .selectable_label(
                                            self.settings.preset == preset,
                                            preset.label(),
                                        )
                                        .clicked()
                                    {
                                        self.settings.apply_preset(preset);
                                        self.preset_profile = DocumentPresetProfile::Custom;
                                        self.error_message = None;
                                    }
                                }
                                ui.separator();
                                combo_section_header(ui, "ISO Seri B");
                                for &preset in PaperPreset::iso_b_presets() {
                                    if ui
                                        .selectable_label(
                                            self.settings.preset == preset,
                                            preset.label(),
                                        )
                                        .clicked()
                                    {
                                        self.settings.apply_preset(preset);
                                        self.preset_profile = DocumentPresetProfile::Custom;
                                        self.error_message = None;
                                    }
                                }
                                ui.separator();
                                combo_section_header(ui, "Kantor / US / Folio");
                                for &preset in PaperPreset::office_presets() {
                                    if ui
                                        .selectable_label(
                                            self.settings.preset == preset,
                                            preset.label(),
                                        )
                                        .clicked()
                                    {
                                        self.settings.apply_preset(preset);
                                        self.preset_profile = DocumentPresetProfile::Custom;
                                        self.error_message = None;
                                    }
                                }
                                ui.separator();
                                combo_section_header(ui, "Kertas Foto (Lab)");
                                for &preset in PaperPreset::photo_lab_presets() {
                                    if ui
                                        .selectable_label(
                                            self.settings.preset == preset,
                                            preset.label(),
                                        )
                                        .clicked()
                                    {
                                        self.settings.apply_preset(preset);
                                        self.preset_profile = DocumentPresetProfile::Custom;
                                        self.error_message = None;
                                    }
                                }
                                ui.separator();
                                if ui
                                    .selectable_label(
                                        self.settings.preset == PaperPreset::Custom,
                                        PaperPreset::Custom.label(),
                                    )
                                    .clicked()
                                {
                                    self.settings.preset = PaperPreset::Custom;
                                    self.preset_profile = DocumentPresetProfile::Custom;
                                    self.error_message = None;
                                }
                            });
                        ui.end_row();

                        // Lebar + Pilihan Satuan (mm / cm / in / px)
                        let dpi = self.settings.dpi;
                        let min_disp = self.display_unit.convert_from_mm(MIN_PAPER_MM, dpi);
                        let max_disp = self.display_unit.convert_from_mm(MAX_PAPER_MM, dpi);
                        let mut width_disp =
                            self.display_unit.convert_from_mm(self.settings.width_mm, dpi);
                        let mut height_disp =
                            self.display_unit.convert_from_mm(self.settings.height_mm, dpi);

                        right_label(ui, label_col_w, &tr("newdoc.width"));
                        ui.horizontal(|ui| {
                            let w_resp = ui.add_sized(
                                Vec2::new(130.0, 22.0),
                                egui::DragValue::new(&mut width_disp)
                                    .speed(self.display_unit.speed())
                                    .range(min_disp..=max_disp)
                                    .fixed_decimals(self.display_unit.decimals())
                                    .suffix(self.display_unit.suffix()),
                            );
                            if w_resp.changed() {
                                self.settings.width_mm = self
                                    .display_unit
                                    .convert_to_mm(width_disp, dpi)
                                    .clamp(MIN_PAPER_MM, MAX_PAPER_MM);
                                self.settings.preset = PaperPreset::Custom;
                                self.preset_profile = DocumentPresetProfile::Custom;
                                self.settings.orientation =
                                    if self.settings.width_mm > self.settings.height_mm {
                                        Orientation::Landscape
                                    } else {
                                        Orientation::Portrait
                                    };
                                self.error_message = None;
                            }

                            egui::ComboBox::from_id_salt("corel_display_unit_combo")
                                .width(152.0)
                                .selected_text(self.display_unit.combo_label())
                                .show_ui(ui, |ui| {
                                    for unit in DisplayUnit::ALL {
                                        if ui
                                            .selectable_label(
                                                self.display_unit == unit,
                                                unit.combo_label(),
                                            )
                                            .clicked()
                                        {
                                            self.display_unit = unit;
                                        }
                                    }
                                });
                        });
                        ui.end_row();

                        // Tinggi
                        right_label(ui, label_col_w, &tr("newdoc.height"));
                        ui.horizontal(|ui| {
                            let h_resp = ui.add_sized(
                                Vec2::new(130.0, 22.0),
                                egui::DragValue::new(&mut height_disp)
                                    .speed(self.display_unit.speed())
                                    .range(min_disp..=max_disp)
                                    .fixed_decimals(self.display_unit.decimals())
                                    .suffix(self.display_unit.suffix()),
                            );
                            if h_resp.changed() {
                                self.settings.height_mm = self
                                    .display_unit
                                    .convert_to_mm(height_disp, dpi)
                                    .clamp(MIN_PAPER_MM, MAX_PAPER_MM);
                                self.settings.preset = PaperPreset::Custom;
                                self.preset_profile = DocumentPresetProfile::Custom;
                                self.settings.orientation =
                                    if self.settings.width_mm > self.settings.height_mm {
                                        Orientation::Landscape
                                    } else {
                                        Orientation::Portrait
                                    };
                                self.error_message = None;
                            }
                            if self.display_unit != DisplayUnit::Millimeters {
                                ui.label(
                                    RichText::new(format!(
                                        "({:.1} × {:.1} mm)",
                                        self.settings.width_mm, self.settings.height_mm
                                    ))
                                    .small()
                                    .color(theme::text_muted()),
                                );
                            }
                        });
                        ui.end_row();

                        // Orientasi (Ikon visual Potret & Lanskap seperti CorelDRAW 2020)
                        right_label(ui, label_col_w, &tr("newdoc.orientation"));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let is_portrait = self.settings.orientation == Orientation::Portrait;
                            if orientation_icon_button(ui, true, is_portrait)
                                .on_hover_text(tr("newdoc.portrait"))
                                .clicked()
                            {
                                self.settings.set_orientation(Orientation::Portrait);
                                self.error_message = None;
                            }
                            if orientation_icon_button(ui, false, !is_portrait)
                                .on_hover_text(tr("newdoc.landscape"))
                                .clicked()
                            {
                                self.settings.set_orientation(Orientation::Landscape);
                                self.error_message = None;
                            }
                            ui.label(
                                RichText::new(if is_portrait {
                                    tr("newdoc.portrait")
                                } else {
                                    tr("newdoc.landscape")
                                })
                                .small()
                                .color(theme::text_secondary()),
                            );
                        });
                        ui.end_row();

                        // Resolusi (DPI dropdown + angka kustom)
                        right_label(ui, label_col_w, &tr("newdoc.resolution"));
                        ui.horizontal(|ui| {
                            let dpi_resp = ui.add_sized(
                                Vec2::new(76.0, 22.0),
                                egui::DragValue::new(&mut self.settings.dpi)
                                    .speed(5)
                                    .range(MIN_DPI..=MAX_DPI),
                            );
                            if dpi_resp.changed() {
                                self.preset_profile = DocumentPresetProfile::Custom;
                                self.error_message = None;
                            }
                            egui::ComboBox::from_id_salt("corel_dpi_preset_combo")
                                .width(66.0)
                                .selected_text(tr("newdoc.choose"))
                                .show_ui(ui, |ui| {
                                    for preset_dpi in [72_u32, 96, 150, 200, 300, 600] {
                                        if ui
                                            .selectable_label(
                                                self.settings.dpi == preset_dpi,
                                                format!("{preset_dpi} dpi"),
                                            )
                                            .clicked()
                                        {
                                            self.settings.dpi = preset_dpi;
                                            self.preset_profile = DocumentPresetProfile::Custom;
                                            self.error_message = None;
                                        }
                                    }
                                });
                            ui.label("dpi");
                            let (px_w, px_h) = self.settings.pixel_dimensions();
                            ui.label(
                                RichText::new(format!("({px_w} × {px_h} px)"))
                                    .small()
                                    .color(theme::text_muted()),
                            );
                        });
                        ui.end_row();

                        // Margin Cetak (mengikuti satuan global mm / cm / m)
                        let margin_unit = current_display_unit();
                        right_label(ui, label_col_w, &tr("newdoc.margin"));
                        ui.horizontal(|ui| {
                            if self.uniform_margin {
                                let mut m_disp = margin_unit.from_mm(self.uniform_margin_mm);
                                let resp = ui.add_sized(
                                    Vec2::new(86.0, 22.0),
                                    egui::DragValue::new(&mut m_disp)
                                        .speed(margin_unit.drag_speed())
                                        .range(0.0..=margin_unit.from_mm(500.0))
                                        .fixed_decimals(margin_unit.decimals())
                                        .suffix(margin_unit.suffix()),
                                );
                                if resp.changed() {
                                    self.uniform_margin_mm =
                                        margin_unit.to_mm(m_disp).clamp(0.0, 500.0);
                                    self.settings.margins =
                                        MarginsMm::uniform(self.uniform_margin_mm);
                                    self.error_message = None;
                                }
                            }
                            if ui
                                .checkbox(&mut self.uniform_margin, tr("newdoc.margin_uniform"))
                                .changed()
                            {
                                if self.uniform_margin {
                                    self.uniform_margin_mm = self.settings.margins.top;
                                    self.settings.margins =
                                        MarginsMm::uniform(self.uniform_margin_mm);
                                }
                                self.error_message = None;
                            }
                        });
                        ui.end_row();

                        if !self.uniform_margin {
                            ui.label("");
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for (lbl, val) in [
                                    ("A:", &mut self.settings.margins.top),
                                    ("B:", &mut self.settings.margins.bottom),
                                    ("Ki:", &mut self.settings.margins.left),
                                    ("Ka:", &mut self.settings.margins.right),
                                ] {
                                    ui.label(RichText::new(lbl).small().color(theme::text_muted()));
                                    let mut side_disp = margin_unit.from_mm(*val);
                                    if ui
                                        .add_sized(
                                            Vec2::new(54.0, 20.0),
                                            egui::DragValue::new(&mut side_disp)
                                                .speed(margin_unit.drag_speed())
                                                .range(0.0..=margin_unit.from_mm(500.0))
                                                .fixed_decimals(margin_unit.decimals()),
                                        )
                                        .changed()
                                    {
                                        *val = margin_unit.to_mm(side_disp).clamp(0.0, 500.0);
                                        self.error_message = None;
                                    }
                                }
                                ui.label(
                                    RichText::new(margin_unit.short_label())
                                        .small()
                                        .color(theme::text_muted()),
                                );
                            });
                            ui.end_row();
                        }
                    });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(2.0);

                // =============================================================
                // BAGIAN 3: PENGATURAN WARNA (Color settings — bisa dibuka/tutup)
                // =============================================================
                let arrow_icon = if self.color_settings_expanded {
                    icons::CARET_DOWN
                } else {
                    icons::CARET_RIGHT
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{arrow_icon}  {}", tr("newdoc.section_color")))
                                .strong()
                                .color(theme::text_primary()),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.color_settings_expanded = !self.color_settings_expanded;
                }

                if self.color_settings_expanded {
                    ui.add_space(2.0);
                    egui::Grid::new("corel_doc_color_grid")
                        .num_columns(2)
                        .min_col_width(label_col_w)
                        .spacing([12.0, 7.0])
                        .show(ui, |ui| {
                            right_label(ui, label_col_w, &tr("newdoc.rgb_profile"));
                            egui::ComboBox::from_id_salt("corel_rgb_profile_combo")
                                .width(field_w)
                                .selected_text(self.settings.color_settings.rgb_profile.label())
                                .show_ui(ui, |ui| {
                                    for &prof in RgbProfile::all() {
                                        if ui
                                            .selectable_label(
                                                self.settings.color_settings.rgb_profile == prof,
                                                prof.label(),
                                            )
                                            .clicked()
                                        {
                                            self.settings.color_settings.rgb_profile = prof;
                                        }
                                    }
                                });
                            ui.end_row();

                            right_label(ui, label_col_w, &tr("newdoc.cmyk_profile"));
                            egui::ComboBox::from_id_salt("corel_cmyk_profile_combo")
                                .width(field_w)
                                .selected_text(self.settings.color_settings.cmyk_profile.label())
                                .show_ui(ui, |ui| {
                                    for &prof in CmykProfile::all() {
                                        if ui
                                            .selectable_label(
                                                self.settings.color_settings.cmyk_profile == prof,
                                                prof.label(),
                                            )
                                            .clicked()
                                        {
                                            self.settings.color_settings.cmyk_profile = prof;
                                        }
                                    }
                                });
                            ui.end_row();

                            right_label(ui, label_col_w, &tr("newdoc.gray_profile"));
                            egui::ComboBox::from_id_salt("corel_gray_profile_combo")
                                .width(field_w)
                                .selected_text(
                                    self.settings.color_settings.grayscale_profile.label(),
                                )
                                .show_ui(ui, |ui| {
                                    for &prof in GrayscaleProfile::all() {
                                        if ui
                                            .selectable_label(
                                                self.settings.color_settings.grayscale_profile
                                                    == prof,
                                                prof.label(),
                                            )
                                            .clicked()
                                        {
                                            self.settings.color_settings.grayscale_profile = prof;
                                        }
                                    }
                                });
                            ui.end_row();

                            right_label(ui, label_col_w, &tr("newdoc.rendering_intent"));
                            egui::ComboBox::from_id_salt("corel_rendering_intent_combo")
                                .width(field_w)
                                .selected_text(
                                    self.settings.color_settings.rendering_intent.label(),
                                )
                                .show_ui(ui, |ui| {
                                    for &intent in RenderingIntent::all() {
                                        if ui
                                            .selectable_label(
                                                self.settings.color_settings.rendering_intent
                                                    == intent,
                                                intent.label(),
                                            )
                                            .clicked()
                                        {
                                            self.settings.color_settings.rendering_intent = intent;
                                        }
                                    }
                                });
                            ui.end_row();
                        });
                }

                ui.add_space(4.0);

                // Ringkasan ringkas area cetak
                let area_w = (self.settings.width_mm
                    - self.settings.margins.left
                    - self.settings.margins.right)
                    .max(0.0);
                let area_h = (self.settings.height_mm
                    - self.settings.margins.top
                    - self.settings.margins.bottom)
                    .max(0.0);
                egui::Frame::NONE
                    .fill(theme::bg_input())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(format!(
                                "{}  Kertas {:.1} × {:.1} mm  •  Area cetak {:.1} × {:.1} mm  •  {} {} DPI",
                                icons::INFO,
                                self.settings.width_mm,
                                self.settings.height_mm,
                                area_w,
                                area_h,
                                self.settings.color_mode.label(),
                                self.settings.dpi
                            ))
                            .small()
                            .color(theme::text_secondary()),
                        );
                    });

                if let Some(err) = &self.error_message {
                    ui.colored_label(
                        theme::icon_coral(),
                        format!("{}  {err}", icons::WARNING),
                    );
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // =============================================================
                // FOOTER TOMBOL AKSI (Terapkan/OK Hijau solid & Batal Merah solid)
                // =============================================================
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let ok_btn = ui
                        .add(theme::confirm_button(format!(
                            "{}  {confirm_label} ({})",
                            icons::CHECK,
                            ShortcutAction::Confirm.label()
                        )))
                        .on_hover_text(format!(
                            "{confirm_label} ({})",
                            ShortcutAction::Confirm.label()
                        ));
                    if ok_btn.clicked() {
                        submit_requested = true;
                    }

                    let batal_btn = ui
                        .add(theme::cancel_button(format!(
                            "{} ({})",
                            tr("common.cancel"),
                            ShortcutAction::Cancel.label()
                        )))
                        .on_hover_text(format!(
                            "{} ({})",
                            tr("common.cancel"),
                            ShortcutAction::Cancel.label()
                        ));
                    if batal_btn.clicked() {
                        cancel_requested = true;
                    }
                });
                });
            });

        if !window_open || cancel_requested {
            self.open = false;
            return NewDocumentDialogResult::Cancelled;
        }

        if submit_requested {
            match self.settings.validate() {
                Ok(()) => {
                    self.open = false;
                    self.error_message = None;
                    return NewDocumentDialogResult::Confirmed {
                        mode: self.mode,
                        settings: self.settings.clone(),
                        page_count: self.page_count.clamp(1, 20),
                    };
                }
                Err(err) => {
                    self.error_message = Some(err.to_string());
                }
            }
        }

        NewDocumentDialogResult::None
    }
}

/// Label kolom kiri yang rata kanan seperti dialog CorelDRAW 2020.
fn right_label(ui: &mut egui::Ui, width: f32, text: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 22.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(text).color(theme::text_secondary()));
        },
    );
}

/// Header kategori kecil di dalam ComboBox ukuran kertas.
fn combo_section_header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .small()
            .strong()
            .color(theme::accent_amber()),
    );
}

/// Tombol ikon visual Orientasi Kertas (Potret tegak / Lanskap mendatar) bergaya CorelDRAW 2020.
fn orientation_icon_button(ui: &mut egui::Ui, portrait: bool, selected: bool) -> egui::Response {
    let size = Vec2::new(28.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    let bg = if selected {
        theme::accent_amber()
    } else if response.hovered() {
        theme::bg_control_hover()
    } else {
        theme::bg_control()
    };
    let border = if selected {
        theme::accent_amber_border()
    } else {
        theme::border_strong()
    };
    let stroke_col = if selected {
        Color32::from_rgb(20, 18, 16)
    } else {
        theme::text_primary()
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let page_size = if portrait {
        Vec2::new(11.0, 16.0)
    } else {
        Vec2::new(16.0, 11.0)
    };
    let page_rect = Rect::from_center_size(rect.center(), page_size);
    painter.rect_stroke(
        page_rect,
        1.0,
        Stroke::new(1.4, stroke_col),
        egui::StrokeKind::Inside,
    );
    // Lipatan kecil sudut kanan atas kertas agar jelas orientasinya
    let fold = 3.5;
    painter.line_segment(
        [
            Pos2::new(page_rect.max.x - fold, page_rect.min.y),
            Pos2::new(page_rect.max.x, page_rect.min.y + fold),
        ],
        Stroke::new(1.1, stroke_col),
    );

    response
}
