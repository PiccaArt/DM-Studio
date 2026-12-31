//! Halaman Welcome Screen bergaya CorelDRAW / TraceDraw untuk DM Studio.
//! Menampilkan 5 tab (`Mulai`, `Template`, `Ruang Kerja`, `Yang Baru`, `Panduan`),
//! 3 kartu aksi utama + daftar Dokumen Terbaru lengkap dengan pratinjau thumbnail,
//! serta opsi centang untuk mengaktifkan/menonaktifkan tampilnya Welcome Screen saat aplikasi dibuka.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::ColorAdjustments;
use crate::core::crop::CropRect;
use crate::core::document::{
    Document, DocumentSettings, Layer, LayerKind, LayerLabelColor, MarginsMm, Orientation,
    PaperPreset,
};
use crate::core::effects::LayerStyle;
use crate::core::i18n::{Language, current_language, tr};
use crate::core::layout::{AutoLayoutOptions, compute_grid_repeat_positions, max_grid_capacity};
use crate::core::polaroid::{PolaroidFrame, PolaroidPreset};
use crate::core::project::load_project_thumbnail_rgba;
use crate::core::recent::{RecentStore, format_file_size};
use crate::core::units::DEFAULT_DPI;
use crate::ui::shortcuts::ShortcutAction;
use crate::ui::theme;
use crate::ui::workspace::{PanelId, WorkspaceLayout};

/// Tab navigasi utama di header Welcome Screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WelcomeTab {
    #[default]
    GetStarted,
    Templates,
    Workspace,
    WhatsNew,
    Learn,
}

impl WelcomeTab {
    const ALL: [Self; 5] = [
        Self::GetStarted,
        Self::Templates,
        Self::Workspace,
        Self::WhatsNew,
        Self::Learn,
    ];

    fn label(self) -> String {
        match self {
            Self::GetStarted => tr("welcome.tab.start"),
            Self::Templates => tr("welcome.tab.templates"),
            Self::Workspace => tr("welcome.tab.workspace"),
            Self::WhatsNew => tr("welcome.tab.whats_new"),
            Self::Learn => tr("welcome.tab.learn"),
        }
    }
}

/// Template cetak foto siap pakai yang langsung membuat dokumen baru berisi bingkai Placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTemplateId {
    PasFoto3x4A4,
    PasFoto4x6A4,
    PasFoto2x3A4,
    PasFotoPaketCampurA4,
    Foto4RA4,
    Foto3RA4,
    Poster8RPlusA3,
    Polaroid2RA4,
    PolaroidInstaxMiniA4,
    PolaroidInstaxSquareA4,
    PolaroidClassicA4,
}

impl StudioTemplateId {
    const ALL: [Self; 11] = [
        Self::PasFoto3x4A4,
        Self::PasFoto4x6A4,
        Self::PasFoto2x3A4,
        Self::PasFotoPaketCampurA4,
        Self::Foto4RA4,
        Self::Foto3RA4,
        Self::Poster8RPlusA3,
        Self::Polaroid2RA4,
        Self::PolaroidInstaxMiniA4,
        Self::PolaroidInstaxSquareA4,
        Self::PolaroidClassicA4,
    ];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::PasFoto3x4A4 => "Pas Foto 3×4 cm (A4)",
            Self::PasFoto4x6A4 => "Pas Foto 4×6 cm (A4)",
            Self::PasFoto2x3A4 => "Pas Foto 2×3 cm (A4)",
            Self::PasFotoPaketCampurA4 => "Paket Pas Foto Campur (A4)",
            Self::Foto4RA4 => "Cetak Foto 4R di A4 (2 Slot)",
            Self::Foto3RA4 => "Cetak Foto 3R di A4 (4 Slot)",
            Self::Poster8RPlusA3 => "Cetak 8R+ di A3+ (2 Slot)",
            Self::Polaroid2RA4 => "Polaroid 2R Studio (A4)",
            Self::PolaroidInstaxMiniA4 => "Polaroid Instax Mini (A4)",
            Self::PolaroidInstaxSquareA4 => "Polaroid Instax Square (A4)",
            Self::PolaroidClassicA4 => "Polaroid Klasik (A4)",
        }
    }

    /// Spesifikasi ringkas terstruktur `(Kertas, Halaman, Slot, DPI)` agar selalu rapi di dalam kartu.
    #[must_use]
    pub const fn specs(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::PasFoto3x4A4 => ("A4 Potret", "1", "Grid penuh 36 slot (3×4 cm)", "300 DPI"),
            Self::PasFoto4x6A4 => ("A4 Potret", "1", "Grid penuh 16 slot (4×6 cm)", "300 DPI"),
            Self::PasFoto2x3A4 => ("A4 Potret", "1", "Grid penuh 54 slot (2×3 cm)", "300 DPI"),
            Self::PasFotoPaketCampurA4 => (
                "A4 Potret",
                "1",
                "18 slot campur (4×6, 3×4, 2×3)",
                "300 DPI",
            ),
            Self::Foto4RA4 => ("A4 Potret", "1", "2 slot mendatar (152×102 mm)", "300 DPI"),
            Self::Foto3RA4 => ("A4 Potret", "1", "4 slot grid 2×2 (89×127 mm)", "300 DPI"),
            Self::Poster8RPlusA3 => ("A3+ Lanskap", "1", "2 slot tegak (203×305 mm)", "300 DPI"),
            Self::Polaroid2RA4 => ("A4 Potret", "1", "9 slot Polaroid 2R (60×90 mm)", "300 DPI"),
            Self::PolaroidInstaxMiniA4 => {
                ("A4 Potret", "1", "9 slot Instax Mini (54×86 mm)", "300 DPI")
            }
            Self::PolaroidInstaxSquareA4 => (
                "A4 Potret",
                "1",
                "6 slot Instax Square (72×86 mm)",
                "300 DPI",
            ),
            Self::PolaroidClassicA4 => (
                "A4 Potret",
                "1",
                "4 slot Polaroid Klasik (88×107 mm)",
                "300 DPI",
            ),
        }
    }

    /// Membangun dokumen lengkap dengan seluruh bingkai Placeholder tertata presisi dalam mm.
    #[must_use]
    pub fn build_document(self) -> Document {
        let settings = match self {
            Self::Poster8RPlusA3 => DocumentSettings::from_preset(
                self.title(),
                PaperPreset::A3Plus,
                Orientation::Landscape,
                MarginsMm::uniform(6.0),
                DEFAULT_DPI,
            ),
            _ => DocumentSettings::from_preset(
                self.title(),
                PaperPreset::A4,
                Orientation::Portrait,
                MarginsMm::uniform(5.0),
                DEFAULT_DPI,
            ),
        };

        let mut doc = Document::new(settings).unwrap_or_default();
        doc.cut_marks.enabled = false;
        let area = doc.printable_area_mm();

        match self {
            Self::PasFoto3x4A4 => {
                add_grid_placeholders(&mut doc, "3×4 cm", 30.0, 40.0, 3.0, 0, false);
            }
            Self::PasFoto4x6A4 => {
                add_grid_placeholders(&mut doc, "4×6 cm", 40.0, 60.0, 3.0, 0, false);
            }
            Self::PasFoto2x3A4 => {
                add_grid_placeholders(&mut doc, "2×3 cm", 20.0, 30.0, 3.0, 0, false);
            }
            Self::Foto3RA4 => add_grid_placeholders(&mut doc, "3R", 89.0, 127.0, 4.0, 0, true),
            Self::Poster8RPlusA3 => {
                add_grid_placeholders(&mut doc, "8R+", 203.0, 305.0, 8.0, 0, true);
            }
            Self::Foto4RA4 => {
                // 2 slot 4R (102×152 mm) diputar 90° kanan -> 152×102 mm agar muat lega di A4 Potret
                add_grid_placeholders(&mut doc, "4R", 152.0, 102.0, 8.0, 1, true);
            }
            Self::Polaroid2RA4 => {
                add_grid_polaroids(&mut doc, PolaroidPreset::Polaroid2R, 4.0);
            }
            Self::PolaroidInstaxMiniA4 => {
                add_grid_polaroids(&mut doc, PolaroidPreset::InstaxMini, 5.0);
            }
            Self::PolaroidInstaxSquareA4 => {
                add_grid_polaroids(&mut doc, PolaroidPreset::InstaxSquare, 5.0);
            }
            Self::PolaroidClassicA4 => {
                add_grid_polaroids(&mut doc, PolaroidPreset::PolaroidClassic, 6.0);
            }
            Self::PasFotoPaketCampurA4 => {
                // Semua baris rata atas & rata kiri mulai tepat dari pojok kiri-atas margin
                let gap = 3.0;
                let mut y = area.y;

                // Baris 1: 4 slot 4×6 cm (40×60 mm)
                for i in 0..4 {
                    push_placeholder(
                        &mut doc,
                        format!("Slot 4×6 cm #{}", i + 1),
                        "4×6 cm",
                        area.x + i as f64 * (40.0 + gap),
                        y,
                        40.0,
                        60.0,
                        0,
                    );
                }

                // Baris 2: 6 slot 3×4 cm (30×40 mm)
                y += 60.0 + gap;
                for i in 0..6 {
                    push_placeholder(
                        &mut doc,
                        format!("Slot 3×4 cm #{}", i + 1),
                        "3×4 cm",
                        area.x + i as f64 * (30.0 + gap),
                        y,
                        30.0,
                        40.0,
                        0,
                    );
                }

                // Baris 3: 8 slot 2×3 cm (20×30 mm)
                y += 40.0 + gap;
                for i in 0..8 {
                    push_placeholder(
                        &mut doc,
                        format!("Slot 2×3 cm #{}", i + 1),
                        "2×3 cm",
                        area.x + i as f64 * (20.0 + gap),
                        y,
                        20.0,
                        30.0,
                        0,
                    );
                }
            }
        }

        doc
    }
}

#[allow(clippy::too_many_arguments)]
fn add_grid_placeholders(
    doc: &mut Document,
    label: &str,
    slot_w: f64,
    slot_h: f64,
    gap_mm: f64,
    rotation_quarter: u8,
    center_in_printable_area: bool,
) {
    let area = doc.printable_area_mm();
    let (_, _, max_total) = max_grid_capacity(slot_w, slot_h, area, gap_mm);
    let positions = compute_grid_repeat_positions(
        slot_w,
        slot_h,
        max_total,
        area,
        AutoLayoutOptions {
            gap_mm,
            center_in_printable_area,
        },
    );
    for (idx, (x, y)) in positions.into_iter().enumerate() {
        push_placeholder(
            doc,
            format!("Slot {label} #{}", idx + 1),
            label,
            x,
            y,
            slot_w,
            slot_h,
            rotation_quarter,
        );
    }
}

fn add_grid_polaroids(doc: &mut Document, preset: PolaroidPreset, gap_mm: f64) {
    let frame = PolaroidFrame::from_preset(preset);
    let (slot_w, slot_h) = preset.outer_size_mm();
    let label = preset.short_label();
    let area = doc.printable_area_mm();
    let (_, _, max_total) = max_grid_capacity(slot_w, slot_h, area, gap_mm);
    let positions = compute_grid_repeat_positions(
        slot_w,
        slot_h,
        max_total,
        area,
        AutoLayoutOptions {
            gap_mm,
            center_in_printable_area: true,
        },
    );
    for (idx, (x, y)) in positions.into_iter().enumerate() {
        let id = doc.alloc_layer_id();
        doc.layers.push(Layer {
            id,
            name: format!("{label} #{}", idx + 1),
            kind: LayerKind::Placeholder {
                preset_label: label.clone(),
            },
            visible: true,
            locked: false,
            keep_aspect_ratio: true,
            x_mm: x,
            y_mm: y,
            width_mm: slot_w,
            height_mm: slot_h,
            crop: CropRect::full(),
            color: ColorAdjustments::neutral(),
            rotation_quarter: 0,
            flip_h: false,
            flip_v: false,
            polaroid: Some(frame.clone()),
            label_color: LayerLabelColor::None,
            style: LayerStyle::default(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn push_placeholder(
    doc: &mut Document,
    name: String,
    preset_label: &str,
    x_mm: f64,
    y_mm: f64,
    width_mm: f64,
    height_mm: f64,
    rotation_quarter: u8,
) {
    let id = doc.alloc_layer_id();
    doc.layers.push(Layer {
        id,
        name,
        kind: LayerKind::Placeholder {
            preset_label: preset_label.to_owned(),
        },
        visible: true,
        locked: false,
        keep_aspect_ratio: true,
        x_mm,
        y_mm,
        width_mm,
        height_mm,
        crop: CropRect::full(),
        color: ColorAdjustments::neutral(),
        rotation_quarter,
        flip_h: false,
        flip_v: false,
        polaroid: None,
        label_color: LayerLabelColor::None,
        style: LayerStyle::default(),
    });
}

/// Aksi yang dihasilkan dari interaksi pengguna di Welcome Screen.
#[derive(Debug, Clone)]
pub enum WelcomeEvent {
    None,
    NewDocument,
    OpenProjectPicker,
    OpenRecentProject(PathBuf),
    RemoveRecentProject(PathBuf),
    ClearRecentList,
    CreateFromTemplate(StudioTemplateId),
    ToggleShowOnStartup(bool),
    SetLanguage(Language),
    ResetWorkspace,
    FocusCanvasWorkspace,
    CloseWelcomeScreen,
}

type ThumbLoadMsg = (PathBuf, Option<(u32, u32, Vec<u8>)>);

/// State tampilan Welcome Screen + pemuat thumbnail asinkron untuk dokumen terbaru.
pub struct WelcomeScreen {
    pub active_tab: WelcomeTab,
    /// `Some(tex)` = berhasil memuat thumbnail; `None` = sudah dicek dan tidak tersedia.
    thumb_cache: HashMap<PathBuf, Option<TextureHandle>>,
    /// Daftar path yang sedang dimuat thumbnail-nya di thread latar belakang.
    thumb_loading: HashSet<PathBuf>,
    thumb_tx: Sender<ThumbLoadMsg>,
    thumb_rx: Receiver<ThumbLoadMsg>,
}

impl Default for WelcomeScreen {
    fn default() -> Self {
        let (thumb_tx, thumb_rx) = mpsc::channel();
        Self {
            active_tab: WelcomeTab::default(),
            thumb_cache: HashMap::new(),
            thumb_loading: HashSet::new(),
            thumb_tx,
            thumb_rx,
        }
    }
}

impl WelcomeScreen {
    /// Menghapus cache thumbnail untuk satu file (dipanggil saat file tersebut baru disimpan ulang).
    pub fn invalidate_thumbnail(&mut self, path: &Path) {
        self.thumb_cache.remove(path);
        self.thumb_loading.remove(path);
    }

    /// Menghapus seluruh cache thumbnail (misal saat daftar dibersihkan).
    pub fn clear_thumbnail_cache(&mut self) {
        self.thumb_cache.clear();
        self.thumb_loading.clear();
    }

    /// Mengambil hasil muat thumbnail dari thread latar belakang ke tekstur GPU.
    fn poll_loaded_thumbnails(&mut self, ctx: &egui::Context) {
        while let Ok((path, maybe_rgba)) = self.thumb_rx.try_recv() {
            self.thumb_loading.remove(&path);
            let tex = maybe_rgba.map(|(w, h, rgba)| {
                let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                ctx.load_texture(
                    format!("welcome_thumb_{}", path.display()),
                    img,
                    TextureOptions::LINEAR,
                )
            });
            self.thumb_cache.insert(path, tex);
        }
    }

    fn get_or_request_thumbnail(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
    ) -> Option<TextureHandle> {
        if let Some(cached) = self.thumb_cache.get(path) {
            return cached.clone();
        }
        if !self.thumb_loading.contains(path) {
            let path_buf = path.to_path_buf();
            self.thumb_loading.insert(path_buf.clone());
            let tx = self.thumb_tx.clone();
            let ctx_clone = ctx.clone();
            thread::spawn(move || {
                let result = load_project_thumbnail_rgba(&path_buf);
                let _ = tx.send((path_buf, result));
                ctx_clone.request_repaint();
            });
        }
        None
    }

    /// Merender halaman penuh Welcome Screen di area tengah.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        recent: &RecentStore,
        app_logo: Option<&TextureHandle>,
        workspace: &mut WorkspaceLayout,
        has_open_tabs: bool,
    ) -> WelcomeEvent {
        self.poll_loaded_thumbnails(ui.ctx());
        let mut event = WelcomeEvent::None;
        let full_rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full_rect, 0.0, theme::bg_canvas());

        // =====================================================================
        // 1. HEADER NAVIGASI ATAS (DM Studio + 5 Tab + Ceklis Startup)
        // =====================================================================
        egui::Frame::NONE
            .fill(theme::bg_chrome())
            .stroke(Stroke::new(1.0, theme::border_subtle()))
            .inner_margin(egui::Margin::symmetric(18, 10))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        if let Some(logo) = app_logo {
                            ui.add(
                                egui::Image::new((logo.id(), Vec2::splat(26.0)))
                                    .corner_radius(CornerRadius::same(6)),
                            );
                        }
                        ui.label(
                            RichText::new("DM Studio")
                                .size(20.0)
                                .strong()
                                .color(theme::text_primary()),
                        );

                        ui.add_space(14.0);

                        for tab in WelcomeTab::ALL {
                            let active = self.active_tab == tab;
                            let fill = if active {
                                theme::accent_amber_fill()
                            } else {
                                Color32::TRANSPARENT
                            };
                            let border = if active {
                                Stroke::new(1.0, theme::accent_amber())
                            } else {
                                Stroke::NONE
                            };
                            let text_col = if active {
                                theme::accent_amber()
                            } else {
                                theme::text_secondary()
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(tab.label())
                                            .size(13.0)
                                            .strong()
                                            .color(text_col),
                                    )
                                    .fill(fill)
                                    .stroke(border)
                                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                    .min_size(Vec2::new(0.0, 28.0)),
                                )
                                .clicked()
                            {
                                self.active_tab = tab;
                            }
                        }

                        // Sisi kanan header: Pemilih Bahasa + Checkbox "Tampilkan saat dibuka" + tombol Tutup
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if has_open_tabs
                                && ui
                                    .add(theme::bar_button(format!(
                                        "{} {}",
                                        icons::X,
                                        tr("common.close")
                                    )))
                                    .clicked()
                            {
                                event = WelcomeEvent::CloseWelcomeScreen;
                            }

                            let cur_lang = current_language();
                            egui::ComboBox::from_id_salt("welcome_header_lang_combo")
                                .width(64.0)
                                .selected_text(format!("{} {}", icons::GLOBE, cur_lang.code()))
                                .show_ui(ui, |ui| {
                                    for lang in Language::ALL {
                                        if ui
                                            .selectable_label(cur_lang == lang, lang.native_label())
                                            .clicked()
                                        {
                                            event = WelcomeEvent::SetLanguage(lang);
                                        }
                                    }
                                });

                            let mut show_startup = recent.show_welcome_on_startup;
                            if ui
                                .checkbox(&mut show_startup, tr("welcome.show_on_startup"))
                                .changed()
                            {
                                event = WelcomeEvent::ToggleShowOnStartup(show_startup);
                            }
                        });
                    },
                );
            });

        // =====================================================================
        // 2. ISI UTAMA SESUAI TAB AKTIF
        // =====================================================================
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                match self.active_tab {
                    WelcomeTab::GetStarted => {
                        let ev = self.show_get_started_tab(ui, recent);
                        if !matches!(ev, WelcomeEvent::None) {
                            event = ev;
                        }
                    }
                    WelcomeTab::Templates => {
                        let ev = show_templates_tab(ui);
                        if !matches!(ev, WelcomeEvent::None) {
                            event = ev;
                        }
                    }
                    WelcomeTab::Workspace => {
                        let ev = show_workspace_tab(ui, recent, workspace);
                        if !matches!(ev, WelcomeEvent::None) {
                            event = ev;
                        }
                    }
                    WelcomeTab::WhatsNew => {
                        show_whats_new_tab(ui);
                    }
                    WelcomeTab::Learn => {
                        show_learn_tab(ui);
                    }
                }
            });

        event
    }

    // =========================================================================
    // TAB 1: MULAI (Get Started — 2 Kolom Persis Referensi)
    // =========================================================================

    fn show_get_started_tab(&mut self, ui: &mut egui::Ui, recent: &RecentStore) -> WelcomeEvent {
        let mut event = WelcomeEvent::None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 32.0;

            // --- KOLOM KIRI: 3 Kartu Aksi Besar + Ringkasan Pintasan ---
            ui.vertical(|ui| {
                ui.set_width(256.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                if welcome_action_card(
                    ui,
                    icons::FILE_PLUS,
                    theme::icon_sky(),
                    &tr("welcome.new_doc"),
                    ShortcutAction::NewDocument.label(),
                ) {
                    event = WelcomeEvent::NewDocument;
                }

                if welcome_action_card(
                    ui,
                    icons::SQUARES_FOUR,
                    theme::icon_emerald(),
                    &tr("welcome.from_template"),
                    &tr("welcome.from_template_sub"),
                ) {
                    self.active_tab = WelcomeTab::Templates;
                }

                if welcome_action_card(
                    ui,
                    icons::FOLDER_OPEN,
                    theme::icon_amber(),
                    &tr("welcome.open_doc"),
                    ShortcutAction::OpenProject.label(),
                ) {
                    event = WelcomeEvent::OpenProjectPicker;
                }

                ui.add_space(10.0);
                ui.label(
                    RichText::new(tr("welcome.shortcuts_hint"))
                        .size(11.0)
                        .color(theme::text_muted()),
                );
            });

            // --- KOLOM KANAN: Daftar Dokumen Terbaru (Recent documents) ---
            ui.vertical(|ui| {
                let avail_w = ui.available_width().max(320.0);
                ui.set_width(avail_w);

                ui.label(
                    RichText::new(tr("welcome.recent_title"))
                        .size(14.0)
                        .strong()
                        .color(theme::text_primary()),
                );
                ui.add_space(8.0);

                // Lebar kolom tabel yang proporsional & responsif (termasuk kolom tombol × di kanan)
                let thumb_col_w = 88.0_f32;
                let size_col_w = 90.0_f32;
                let date_col_w = 148.0_f32;
                let close_col_w = 32.0_f32;
                let flex_total =
                    (avail_w - thumb_col_w - size_col_w - date_col_w - close_col_w - 50.0)
                        .max(160.0);
                let name_col_w = flex_total * 0.45;
                let loc_col_w = flex_total * 0.55;

                // Header Kolom Tabel (memakai koordinat x persis sama dengan baris data di bawahnya)
                let (hdr_rect, _) =
                    ui.allocate_exact_size(Vec2::new(avail_w, 26.0), Sense::hover());
                let hy = hdr_rect.center().y;
                let mut hx = hdr_rect.min.x + thumb_col_w + 10.0;
                let hdr_name = tr("welcome.col.name");
                let hdr_loc = tr("welcome.col.location");
                let hdr_size = tr("welcome.col.size");
                let hdr_date = tr("welcome.col.last_edited");
                for (col_w, title) in [
                    (name_col_w, hdr_name.as_str()),
                    (loc_col_w, hdr_loc.as_str()),
                    (size_col_w, hdr_size.as_str()),
                    (date_col_w, hdr_date.as_str()),
                ] {
                    draw_clipped_cell_text(
                        ui,
                        Rect::from_min_size(Pos2::new(hx, hy - 12.0), Vec2::new(col_w, 24.0)),
                        title,
                        egui::FontId::proportional(13.5),
                        theme::text_secondary(),
                    );
                    hx += col_w + 10.0;
                }
                ui.separator();

                if recent.entries.is_empty() {
                    ui.add_space(16.0);
                    egui::Frame::NONE
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(20.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(tr("welcome.recent_empty_title"))
                                    .strong()
                                    .color(theme::text_secondary()),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr("welcome.recent_empty_desc"))
                                    .small()
                                    .color(theme::text_muted()),
                            );
                        });
                } else {
                    let max_list_h = (ui.available_height() - 46.0).max(160.0);
                    egui::ScrollArea::vertical()
                        .id_salt("welcome_recent_docs_scroll")
                        .max_height(max_list_h)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            let ctx = ui.ctx().clone();

                            for entry in &recent.entries {
                                let thumb = self.get_or_request_thumbnail(&ctx, &entry.path);
                                let exists = entry.path.exists();

                                let row_size = Vec2::new(avail_w, 66.0);
                                let (row_rect, row_resp) =
                                    ui.allocate_exact_size(row_size, Sense::click());

                                let hovered = row_resp.hovered();
                                if hovered {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let bg = if hovered {
                                    theme::bg_control_hover()
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let border = if hovered {
                                    Stroke::new(1.0, theme::accent_amber_border())
                                } else {
                                    Stroke::NONE
                                };
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(theme::CONTROL_RADIUS),
                                    bg,
                                );
                                ui.painter().rect_stroke(
                                    row_rect,
                                    CornerRadius::same(theme::CONTROL_RADIUS),
                                    border,
                                    egui::StrokeKind::Inside,
                                );

                                // Thumbnail pratinjau halaman (kiri baris)
                                let thumb_box = Rect::from_center_size(
                                    Pos2::new(row_rect.min.x + 44.0, row_rect.center().y),
                                    Vec2::new(72.0, 52.0),
                                );
                                if let Some(tex) = thumb {
                                    let tsize = tex.resolution_vec2();
                                    let fit = (thumb_box.width() / tsize.x.max(1.0))
                                        .min(thumb_box.height() / tsize.y.max(1.0));
                                    let draw_rect =
                                        Rect::from_center_size(thumb_box.center(), tsize * fit);
                                    ui.painter().rect_filled(draw_rect, 1.0, Color32::WHITE);
                                    ui.painter().image(
                                        tex.id(),
                                        draw_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                    ui.painter().rect_stroke(
                                        draw_rect,
                                        1.0,
                                        Stroke::new(1.0, theme::border_strong()),
                                        egui::StrokeKind::Outside,
                                    );
                                } else {
                                    let fallback_r = Rect::from_center_size(
                                        thumb_box.center(),
                                        Vec2::new(40.0, 50.0),
                                    );
                                    ui.painter().rect_filled(
                                        fallback_r,
                                        3.0,
                                        theme::bg_card_header(),
                                    );
                                    ui.painter().rect_stroke(
                                        fallback_r,
                                        3.0,
                                        Stroke::new(1.0, theme::border_strong()),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter().text(
                                        fallback_r.center(),
                                        Align2::CENTER_CENTER,
                                        icons::FILE_IMAGE,
                                        egui::FontId::proportional(20.0),
                                        theme::accent_amber(),
                                    );
                                }

                                // Teks kolom Nama, Lokasi, Ukuran, Terakhir diubah
                                let cy = row_rect.center().y;
                                let mut x = row_rect.min.x + thumb_col_w + 10.0;

                                let name_col = if exists {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                };
                                let display_name = if exists {
                                    entry.file_name.clone()
                                } else {
                                    format!("{} {}", entry.file_name, tr("welcome.not_found"))
                                };
                                draw_clipped_cell_text(
                                    ui,
                                    Rect::from_min_size(
                                        Pos2::new(x, cy - 14.0),
                                        Vec2::new(name_col_w, 28.0),
                                    ),
                                    &display_name,
                                    egui::FontId::proportional(15.5),
                                    name_col,
                                );
                                x += name_col_w + 10.0;

                                draw_clipped_cell_text(
                                    ui,
                                    Rect::from_min_size(
                                        Pos2::new(x, cy - 13.0),
                                        Vec2::new(loc_col_w, 26.0),
                                    ),
                                    &entry.location,
                                    egui::FontId::proportional(13.5),
                                    theme::text_secondary(),
                                );
                                x += loc_col_w + 10.0;

                                draw_clipped_cell_text(
                                    ui,
                                    Rect::from_min_size(
                                        Pos2::new(x, cy - 13.0),
                                        Vec2::new(size_col_w, 26.0),
                                    ),
                                    &format_file_size(entry.size_bytes),
                                    egui::FontId::proportional(13.5),
                                    theme::text_secondary(),
                                );
                                x += size_col_w + 10.0;

                                draw_clipped_cell_text(
                                    ui,
                                    Rect::from_min_size(
                                        Pos2::new(x, cy - 13.0),
                                        Vec2::new(date_col_w, 26.0),
                                    ),
                                    &entry.last_edited_label,
                                    egui::FontId::proportional(13.5),
                                    theme::text_secondary(),
                                );

                                // Tombol × untuk menghapus satu file dari daftar dokumen terbaru
                                let close_rect = Rect::from_center_size(
                                    Pos2::new(row_rect.max.x - 18.0, cy),
                                    Vec2::splat(24.0),
                                );
                                let close_resp = ui
                                    .interact(
                                        close_rect,
                                        ui.scope_id().with(("recent_remove", &entry.path)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(tr("welcome.remove_entry_tip"));
                                let close_hovered = close_resp.hovered();
                                if close_hovered {
                                    ui.painter().rect_filled(
                                        close_rect,
                                        CornerRadius::same(5),
                                        theme::palette().bg_control_active,
                                    );
                                }
                                ui.painter().text(
                                    close_rect.center(),
                                    Align2::CENTER_CENTER,
                                    icons::X,
                                    egui::FontId::proportional(13.5),
                                    if close_hovered {
                                        theme::icon_coral()
                                    } else {
                                        theme::text_muted()
                                    },
                                );

                                if close_resp.clicked() {
                                    self.thumb_cache.remove(&entry.path);
                                    event = WelcomeEvent::RemoveRecentProject(entry.path.clone());
                                } else if row_resp
                                    .on_hover_text(entry.path.display().to_string())
                                    .clicked()
                                {
                                    event = WelcomeEvent::OpenRecentProject(entry.path.clone());
                                }
                            }
                        });

                    ui.add_space(10.0);
                    if ui
                        .add(theme::bar_button(format!(
                            "{} {}",
                            icons::TRASH,
                            tr("welcome.clear_list")
                        )))
                        .clicked()
                    {
                        self.clear_thumbnail_cache();
                        event = WelcomeEvent::ClearRecentList;
                    }
                }
            });
        });

        event
    }
}

// =============================================================================
// TAB 2: TEMPLATE SIAP PAKAI (GRID PLACEHOLDER OTOMATIS)
// =============================================================================

fn show_templates_tab(ui: &mut egui::Ui) -> WelcomeEvent {
    let mut event = WelcomeEvent::None;

    ui.label(
        RichText::new(tr("welcome.templates_title"))
            .size(15.0)
            .strong()
            .color(theme::text_primary()),
    );
    ui.label(
        RichText::new(tr("welcome.templates_desc"))
            .small()
            .color(theme::text_secondary()),
    );
    ui.add_space(12.0);

    let avail_w = ui.available_width();
    let card_w = 258.0_f32;
    let gap = 12.0_f32;
    let cols = ((avail_w + gap) / (card_w + gap)).floor().max(1.0) as usize;
    let scroll_h = (ui.available_height() - 6.0).max(200.0);

    egui::ScrollArea::vertical()
        .id_salt("welcome_templates_scroll")
        .max_height(scroll_h)
        .show(ui, |ui| {
            for row in StudioTemplateId::ALL.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &tpl in row {
                        if template_preview_card(ui, tpl, card_w) {
                            event = WelcomeEvent::CreateFromTemplate(tpl);
                        }
                    }
                });
                ui.add_space(gap);
            }
            ui.add_space(8.0);
        });

    event
}

fn template_preview_card(ui: &mut egui::Ui, tpl: StudioTemplateId, width: f32) -> bool {
    let size = Vec2::new(width, 178.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if hovered {
        theme::bg_control_hover()
    } else {
        theme::bg_card()
    };
    let border = if hovered {
        theme::accent_amber()
    } else {
        theme::border_subtle()
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(theme::CARD_RADIUS), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(theme::CARD_RADIUS),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // Ilustrasi mini tata letak kertas di bagian atas kartu
    let preview_area = Rect::from_min_size(
        Pos2::new(rect.min.x + 12.0, rect.min.y + 10.0),
        Vec2::new(width - 24.0, 68.0),
    );
    let is_landscape = matches!(tpl, StudioTemplateId::Poster8RPlusA3);
    let paper_sz = if is_landscape {
        Vec2::new(82.0, 58.0)
    } else {
        Vec2::new(46.0, 62.0)
    };
    let paper_r = Rect::from_center_size(preview_area.center(), paper_sz);
    p.rect_filled(paper_r, 1.5, Color32::WHITE);

    let is_polaroid = matches!(
        tpl,
        StudioTemplateId::Polaroid2RA4
            | StudioTemplateId::PolaroidInstaxMiniA4
            | StudioTemplateId::PolaroidInstaxSquareA4
            | StudioTemplateId::PolaroidClassicA4
    );
    let (g_cols, g_rows) = match tpl {
        StudioTemplateId::PasFoto3x4A4 => (5, 5),
        StudioTemplateId::PasFoto4x6A4 => (4, 4),
        StudioTemplateId::PasFoto2x3A4 => (6, 6),
        StudioTemplateId::PasFotoPaketCampurA4 => (4, 3),
        StudioTemplateId::Foto4RA4 => (1, 2),
        StudioTemplateId::Foto3RA4 => (2, 2),
        StudioTemplateId::Poster8RPlusA3 => (2, 1),
        StudioTemplateId::Polaroid2RA4 | StudioTemplateId::PolaroidInstaxMiniA4 => (3, 3),
        StudioTemplateId::PolaroidInstaxSquareA4 => (2, 3),
        StudioTemplateId::PolaroidClassicA4 => (2, 2),
    };
    let inner = paper_r.shrink(3.5);
    let cell_w = (inner.width() - (g_cols as f32 - 1.0) * 1.5) / g_cols as f32;
    let cell_h = (inner.height() - (g_rows as f32 - 1.0) * 1.5) / g_rows as f32;
    for r in 0..g_rows {
        for c in 0..g_cols {
            let cr = Rect::from_min_size(
                Pos2::new(
                    inner.min.x + c as f32 * (cell_w + 1.5),
                    inner.min.y + r as f32 * (cell_h + 1.5),
                ),
                Vec2::new(cell_w, cell_h),
            );
            if is_polaroid {
                p.rect_filled(cr, 0.5, Color32::WHITE);
                p.rect_stroke(
                    cr,
                    0.5,
                    Stroke::new(0.6, Color32::from_rgb(172, 178, 190)),
                    egui::StrokeKind::Inside,
                );
                let pad_s = (cr.width() * 0.11).max(1.0);
                let pad_t = (cr.height() * 0.08).max(1.0);
                let pad_b = (cr.height() * 0.24).max(2.0);
                let win = Rect::from_min_max(
                    Pos2::new(cr.min.x + pad_s, cr.min.y + pad_t),
                    Pos2::new(cr.max.x - pad_s, cr.max.y - pad_b),
                );
                p.rect_filled(win, 0.3, Color32::from_rgb(198, 214, 236));
            } else {
                p.rect_filled(cr, 0.5, Color32::from_rgb(198, 214, 236));
            }
        }
    }

    // Judul & spesifikasi terstruktur (terpotong rapi di dalam batas kartu)
    let text_clip = rect.shrink(10.0);
    let tp = ui.painter_at(text_clip);

    tp.line_segment(
        [
            Pos2::new(text_clip.min.x, rect.min.y + 82.0),
            Pos2::new(text_clip.max.x, rect.min.y + 82.0),
        ],
        Stroke::new(1.0, theme::border_subtle()),
    );

    tp.text(
        Pos2::new(text_clip.min.x + 2.0, rect.min.y + 89.0),
        Align2::LEFT_TOP,
        tpl.title(),
        egui::FontId::proportional(13.0),
        theme::text_primary(),
    );

    let (paper, qty, slot, dpi) = tpl.specs();
    let lbl_paper = tr("welcome.spec.paper");
    let lbl_qty = tr("welcome.spec.qty");
    let lbl_slot = tr("welcome.spec.slot");
    let lbl_dpi = tr("welcome.spec.dpi");
    let rows = [
        (lbl_paper.as_str(), paper),
        (lbl_qty.as_str(), qty),
        (lbl_slot.as_str(), slot),
        (lbl_dpi.as_str(), dpi),
    ];
    let mut y = rect.min.y + 111.0;
    let label_x = text_clip.min.x + 2.0;
    let colon_x = text_clip.min.x + 48.0;
    let value_x = text_clip.min.x + 56.0;
    for (k, v) in rows {
        tp.text(
            Pos2::new(label_x, y),
            Align2::LEFT_TOP,
            k,
            egui::FontId::proportional(10.5),
            theme::text_muted(),
        );
        tp.text(
            Pos2::new(colon_x, y),
            Align2::LEFT_TOP,
            ":",
            egui::FontId::proportional(10.5),
            theme::text_muted(),
        );
        tp.text(
            Pos2::new(value_x, y),
            Align2::LEFT_TOP,
            v,
            egui::FontId::proportional(10.5),
            theme::text_secondary(),
        );
        y += 14.5;
    }

    resp.clicked()
}

// =============================================================================
// TAB 3: RUANG KERJA (Workspace & Pengaturan Tampilan Startup)
// =============================================================================

fn show_workspace_tab(
    ui: &mut egui::Ui,
    recent: &RecentStore,
    workspace: &mut WorkspaceLayout,
) -> WelcomeEvent {
    let mut event = WelcomeEvent::None;

    ui.label(
        RichText::new(tr("welcome.ws_title"))
            .size(15.0)
            .strong()
            .color(theme::text_primary()),
    );
    ui.add_space(10.0);

    egui::Frame::NONE
        .fill(theme::bg_card())
        .stroke(Stroke::new(1.0, theme::border_subtle()))
        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_max_width(560.0);
            ui.spacing_mut().item_spacing.y = 10.0;

            ui.label(
                RichText::new(tr("welcome.ws_lang_heading"))
                    .strong()
                    .color(theme::accent_amber()),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let cur_lang = current_language();
                for lang in Language::ALL {
                    let active = cur_lang == lang;
                    if ui.selectable_label(active, lang.native_label()).clicked() {
                        event = WelcomeEvent::SetLanguage(lang);
                    }
                }
            });

            ui.separator();
            ui.label(
                RichText::new(tr("welcome.ws_startup_heading"))
                    .strong()
                    .color(theme::accent_amber()),
            );
            let mut show_startup = recent.show_welcome_on_startup;
            if ui
                .checkbox(&mut show_startup, tr("welcome.ws_startup_check"))
                .changed()
            {
                event = WelcomeEvent::ToggleShowOnStartup(show_startup);
            }
            ui.label(
                RichText::new(tr("welcome.ws_startup_desc"))
                    .small()
                    .color(theme::text_muted()),
            );

            ui.separator();
            ui.label(
                RichText::new(tr("welcome.ws_panels_heading"))
                    .strong()
                    .color(theme::accent_amber()),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for panel_id in PanelId::ALL {
                    let st = workspace.state_mut(panel_id);
                    ui.checkbox(
                        &mut st.visible,
                        format!("{} {}", panel_id.icon(), panel_id.title()),
                    );
                }
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui
                    .add(theme::bar_button(format!(
                        "{} {}",
                        icons::ARROW_COUNTER_CLOCKWISE,
                        tr("welcome.ws_reset_btn")
                    )))
                    .clicked()
                {
                    event = WelcomeEvent::ResetWorkspace;
                }
                if ui
                    .add(theme::bar_button(format!(
                        "{} {}",
                        icons::CORNERS_OUT,
                        tr("welcome.ws_focus_btn")
                    )))
                    .clicked()
                {
                    event = WelcomeEvent::FocusCanvasWorkspace;
                }
            });
        });

    event
}

// =============================================================================
// TAB 4: YANG BARU (What's New)
// =============================================================================

fn show_whats_new_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new(tr("welcome.whats_new_title"))
            .size(15.0)
            .strong()
            .color(theme::text_primary()),
    );
    ui.add_space(10.0);

    let items = [
        (
            icons::SLIDERS_HORIZONTAL,
            theme::icon_sky(),
            tr("welcome.wn.1.title"),
            tr("welcome.wn.1.desc"),
        ),
        (
            icons::IMAGE_SQUARE,
            theme::icon_emerald(),
            tr("welcome.wn.2.title"),
            tr("welcome.wn.2.desc"),
        ),
        (
            icons::PALETTE,
            theme::icon_amber(),
            tr("welcome.wn.3.title"),
            tr("welcome.wn.3.desc"),
        ),
        (
            icons::PRINTER,
            theme::icon_cyan(),
            tr("welcome.wn.4.title"),
            tr("welcome.wn.4.desc"),
        ),
    ];

    egui::ScrollArea::vertical()
        .id_salt("welcome_whats_new_scroll")
        .show(ui, |ui| {
            ui.set_max_width(680.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            for (icon, tint, title, desc) in items {
                egui::Frame::NONE
                    .fill(theme::bg_card())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new(icon).size(22.0).color(tint));
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(title).strong().color(theme::text_primary()),
                                );
                                ui.label(
                                    RichText::new(desc).small().color(theme::text_secondary()),
                                );
                            });
                        });
                    });
            }
        });
}

// =============================================================================
// TAB 5: PANDUAN & PINTASAN (Learn)
// =============================================================================

fn show_learn_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new(tr("welcome.learn_title"))
            .size(15.0)
            .strong()
            .color(theme::text_primary()),
    );
    ui.add_space(10.0);

    let rows = [
        (tr("welcome.learn.k1"), tr("welcome.learn.d1")),
        (tr("welcome.learn.k2"), tr("welcome.learn.d2")),
        (tr("welcome.learn.k3"), tr("welcome.learn.d3")),
        (tr("welcome.learn.k4"), tr("welcome.learn.d4")),
        (tr("welcome.learn.k5"), tr("welcome.learn.d5")),
        (tr("welcome.learn.k6"), tr("welcome.learn.d6")),
        (tr("welcome.learn.k7"), tr("welcome.learn.d7")),
        (tr("welcome.learn.k8"), tr("welcome.learn.d8")),
        (tr("welcome.learn.k9"), tr("welcome.learn.d9")),
        (tr("welcome.learn.k10"), tr("welcome.learn.d10")),
    ];

    egui::Frame::NONE
        .fill(theme::bg_card())
        .stroke(Stroke::new(1.0, theme::border_subtle()))
        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_max_width(640.0);
            egui::Grid::new("welcome_shortcuts_grid")
                .num_columns(2)
                .spacing([20.0, 8.0])
                .show(ui, |ui| {
                    for (key, desc) in rows {
                        ui.label(
                            RichText::new(key)
                                .monospace()
                                .strong()
                                .color(theme::accent_amber()),
                        );
                        ui.label(RichText::new(desc).color(theme::text_primary()));
                        ui.end_row();
                    }
                });
        });
}

// =============================================================================
// HELPER KOMPONEN VISUAL
// =============================================================================

fn welcome_action_card(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    title: &str,
    subtitle: &str,
) -> bool {
    let size = Vec2::new(256.0, 72.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if hovered {
        theme::bg_control_hover()
    } else {
        theme::bg_card()
    };
    let border = if hovered {
        theme::accent_amber()
    } else {
        theme::border_subtle()
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(theme::CARD_RADIUS), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(theme::CARD_RADIUS),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    p.text(
        Pos2::new(rect.min.x + 28.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(28.0),
        tint,
    );
    p.text(
        Pos2::new(rect.min.x + 58.0, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(14.5),
        theme::text_primary(),
    );
    p.text(
        Pos2::new(rect.min.x + 58.0, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(11.5),
        theme::text_secondary(),
    );

    resp.clicked()
}

fn draw_clipped_cell_text(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    font_id: egui::FontId,
    color: Color32,
) {
    let painter = ui.painter_at(rect);
    painter.text(
        Pos2::new(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font_id,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_template_welcome_menghasilkan_slot_placeholder_tidak_kosong() {
        for tpl in StudioTemplateId::ALL {
            let doc = tpl.build_document();
            assert!(
                !doc.layers.is_empty(),
                "Template {:?} ({}) tidak boleh kosong!",
                tpl,
                tpl.title()
            );
        }
        assert_eq!(
            StudioTemplateId::Poster8RPlusA3
                .build_document()
                .layers
                .len(),
            2
        );
        assert_eq!(
            StudioTemplateId::Polaroid2RA4.build_document().layers.len(),
            9
        );
        assert_eq!(
            StudioTemplateId::PolaroidInstaxMiniA4
                .build_document()
                .layers
                .len(),
            9
        );
        assert_eq!(
            StudioTemplateId::PolaroidInstaxSquareA4
                .build_document()
                .layers
                .len(),
            6
        );
        assert_eq!(
            StudioTemplateId::PolaroidClassicA4
                .build_document()
                .layers
                .len(),
            4
        );
    }

    #[test]
    fn template_pas_foto_mulai_rata_atas_rata_kiri_tepat_di_margin() {
        let pas_foto_templates = [
            StudioTemplateId::PasFoto2x3A4,
            StudioTemplateId::PasFoto3x4A4,
            StudioTemplateId::PasFoto4x6A4,
            StudioTemplateId::PasFotoPaketCampurA4,
        ];

        for tpl in pas_foto_templates {
            let doc = tpl.build_document();
            let area = doc.printable_area_mm();
            let first = &doc.layers[0];
            assert!(
                (first.x_mm - area.x).abs() < 1e-6 && (first.y_mm - area.y).abs() < 1e-6,
                "Slot pertama {:?} harus mulai tepat di pojok kiri-atas margin ({}, {}), dapat ({}, {})",
                tpl,
                area.x,
                area.y,
                first.x_mm,
                first.y_mm
            );
            for layer in &doc.layers {
                assert!(layer.x_mm >= area.x - 1e-6);
                assert!(layer.y_mm >= area.y - 1e-6);
                assert!(layer.x_mm + layer.width_mm <= area.x + area.width + 1e-6);
                assert!(layer.y_mm + layer.height_mm <= area.y + area.height + 1e-6);
            }
        }

        // Pastikan ketiga baris di Paket Pas Foto Campur lurus rata kiri dengan jarak baris 3 mm
        let campur = StudioTemplateId::PasFotoPaketCampurA4.build_document();
        let area = campur.printable_area_mm();
        assert_eq!(campur.layers.len(), 18);
        assert!((campur.layers[0].x_mm - area.x).abs() < 1e-6);
        assert!((campur.layers[4].x_mm - area.x).abs() < 1e-6);
        assert!((campur.layers[10].x_mm - area.x).abs() < 1e-6);
        assert!((campur.layers[4].y_mm - (area.y + 60.0 + 3.0)).abs() < 1e-6);
        assert!((campur.layers[10].y_mm - (area.y + 60.0 + 3.0 + 40.0 + 3.0)).abs() < 1e-6);
    }
}
