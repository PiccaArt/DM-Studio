//! Dialog Color Picker profesional 4 mode (`Spectrum`, `Harmonies`, `Variations`, `Palettes`)
//! dengan pin pointer kecil & presisi, roda warna halus, slider gradien live (`RGB` / `HSV` / `CMYK`),
//! input HEX, perbandingan warna lama vs baru, serta pratinjau langsung.

use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::color::{
    HarmonyRule, cmyk_to_rgb, hsv_to_rgb, parse_hex_rgb, rgb_to_cmyk, rgb_to_hex, rgb_to_hsv,
};
use crate::core::i18n::tr;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// 4 tab mode utama di kolom kiri Color Picker (sesuai referensi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PickerTab {
    #[default]
    Spectrum,
    Harmonies,
    Variations,
    Palettes,
}

impl PickerTab {
    const ALL: [Self; 4] = [
        Self::Spectrum,
        Self::Harmonies,
        Self::Variations,
        Self::Palettes,
    ];

    fn label(self) -> String {
        match self {
            Self::Spectrum => tr("cp.tab.spectrum"),
            Self::Harmonies => tr("cp.tab.harmonies"),
            Self::Variations => tr("cp.tab.variations"),
            Self::Palettes => tr("cp.tab.palettes"),
        }
    }
}

/// Model warna untuk blok slider Primary / Secondary di kolom kanan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderModel {
    Rgb,
    Hsv,
    Cmyk,
    None,
}

impl SliderModel {
    const PRIMARY_ALL: [Self; 3] = [Self::Rgb, Self::Hsv, Self::Cmyk];
    const SECONDARY_ALL: [Self; 4] = [Self::Hsv, Self::Cmyk, Self::Rgb, Self::None];

    fn label(self) -> String {
        match self {
            Self::Rgb => "RGB".to_owned(),
            Self::Hsv => "HSV".to_owned(),
            Self::Cmyk => "CMYK".to_owned(),
            Self::None => tr("cp.hide"),
        }
    }
}

/// Kategori palet siap pakai untuk mode `Palettes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PaletteCategory {
    #[default]
    StudioBasic,
    PasFoto,
    PastelWedding,
    ElegantGold,
    Recent,
}

impl PaletteCategory {
    const ALL: [Self; 5] = [
        Self::StudioBasic,
        Self::PasFoto,
        Self::PastelWedding,
        Self::ElegantGold,
        Self::Recent,
    ];

    fn label(self) -> String {
        match self {
            Self::StudioBasic => tr("cp.pal.studio_basic"),
            Self::PasFoto => tr("cp.pal.pas_foto"),
            Self::PastelWedding => tr("cp.pal.pastel"),
            Self::ElegantGold => tr("cp.pal.elegant_gold"),
            Self::Recent => tr("cp.pal.recent"),
        }
    }
}

/// Hasil interaksi Color Picker pada satu frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorPickerResult {
    None,
    /// Perubahan warna live saat checkbox `Pratinjau` aktif.
    Preview([u8; 4]),
    /// Pengguna menekan `Terapkan` / `Enter`.
    Confirmed([u8; 4]),
    /// Pengguna menekan `Batal` / `Esc` (membawa warna awal untuk dipulihkan).
    Cancelled([u8; 4]),
}

/// State Dialog Color Picker 4 mode.
pub struct ColorPickerDialog {
    pub open: bool,
    active_tab: PickerTab,
    harmony_rule: HarmonyRule,
    palette_category: PaletteCategory,
    primary_model: SliderModel,
    secondary_model: SliderModel,
    live_preview: bool,

    original_rgba: [u8; 4],
    /// State internal utama dalam HSV (`h: 0..360`, `s: 0..1`, `v: 0..1`) agar hue tidak hilang saat warna gelap/abu.
    hue: f32,
    sat: f32,
    val: f32,
    alpha: u8,
    hex_input: String,

    recent_colors: Vec<[u8; 3]>,

    // Cache tekstur GPU agar gradien 2D & roda warna tetap super halus 60fps tanpa beban CPU.
    sv_tex: Option<(i32, TextureHandle)>,
    hue_bar_tex: Option<TextureHandle>,
    wheel_tex: Option<(i32, TextureHandle)>,
}

impl Default for ColorPickerDialog {
    fn default() -> Self {
        let mut dialog = Self {
            open: false,
            active_tab: PickerTab::Spectrum,
            harmony_rule: HarmonyRule::Tetrad,
            palette_category: PaletteCategory::StudioBasic,
            primary_model: SliderModel::Rgb,
            secondary_model: SliderModel::Hsv,
            live_preview: true,
            original_rgba: [20, 20, 20, 255],
            hue: 24.0,
            sat: 0.87,
            val: 1.0,
            alpha: 255,
            hex_input: "FF7A22".to_owned(),
            recent_colors: vec![
                [20, 20, 20],
                [255, 255, 255],
                [210, 32, 32],
                [20, 92, 196],
                [229, 164, 59],
            ],
            sv_tex: None,
            hue_bar_tex: None,
            wheel_tex: None,
        };
        dialog.set_from_rgba([20, 20, 20, 255]);
        dialog
    }
}

impl ColorPickerDialog {
    /// Membuka dialog Color Picker dengan warna awal tertentu.
    pub fn open_for(&mut self, initial_rgba: [u8; 4]) {
        self.original_rgba = initial_rgba;
        self.set_from_rgba(initial_rgba);
        self.open = true;
    }

    fn current_rgb(&self) -> [u8; 3] {
        hsv_to_rgb(self.hue, self.sat, self.val)
    }

    fn current_rgba(&self) -> [u8; 4] {
        let [r, g, b] = self.current_rgb();
        [r, g, b, self.alpha]
    }

    fn set_from_rgba(&mut self, rgba: [u8; 4]) {
        let (h, s, v) = rgb_to_hsv(rgba[0], rgba[1], rgba[2]);
        // Pertahankan hue lama bila warna benar-benar abu-abu/hitam/putih agar spektrum tidak meloncat ke merah
        if s > 0.01 && v > 0.01 {
            self.hue = h;
        }
        self.sat = s;
        self.val = v;
        self.alpha = rgba[3];
        self.hex_input = rgb_to_hex(rgba[0], rgba[1], rgba[2]);
    }

    fn set_from_rgb(&mut self, rgb: [u8; 3]) {
        self.set_from_rgba([rgb[0], rgb[1], rgb[2], self.alpha]);
    }

    fn sync_hex_from_hsv(&mut self) {
        let [r, g, b] = self.current_rgb();
        self.hex_input = rgb_to_hex(r, g, b);
    }

    fn record_recent(&mut self, rgb: [u8; 3]) {
        self.recent_colors.retain(|&c| c != rgb);
        self.recent_colors.insert(0, rgb);
        self.recent_colors.truncate(24);
    }

    /// Menampilkan dialog Color Picker jika sedang terbuka.
    pub fn show(&mut self, ctx: &egui::Context) -> ColorPickerResult {
        if !self.open {
            return ColorPickerResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut confirm_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));

        // Latar redup di belakang dialog
        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("color_picker_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(135));
            });

        let prev_rgba = self.current_rgba();
        let mut window_open = true;

        let dialog_title = format!("{}  {}", icons::PALETTE, tr("cp.window_title"));
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("pro_color_picker_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([696.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;

                        // =========================================================
                        // KOLOM KIRI: 4 MODE (Spectrum, Harmonies, Variations, Palettes)
                        // =========================================================
                        ui.vertical(|ui| {
                            ui.set_width(308.0);

                            // Tab Bar 4 Mode (gaya referensi)
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let tab_w = (308.0 - 9.0) / 4.0;
                                for tab in PickerTab::ALL {
                                    let active = self.active_tab == tab;
                                    let fill = if active {
                                        theme::accent_amber_fill()
                                    } else {
                                        theme::bg_control()
                                    };
                                    let border = if active {
                                        theme::accent_amber()
                                    } else {
                                        theme::border_subtle()
                                    };
                                    let text_col = if active {
                                        theme::accent_amber()
                                    } else {
                                        theme::text_secondary()
                                    };
                                    if ui
                                        .add_sized(
                                            Vec2::new(tab_w, 26.0),
                                            egui::Button::new(
                                                RichText::new(tab.label())
                                                    .size(11.0)
                                                    .strong()
                                                    .color(text_col),
                                            )
                                            .fill(fill)
                                            .stroke(Stroke::new(1.0, border))
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            )),
                                        )
                                        .clicked()
                                    {
                                        self.active_tab = tab;
                                    }
                                }
                            });

                            // Kartu Isi Mode Aktif
                            egui::Frame::NONE
                                .fill(theme::bg_card())
                                .stroke(Stroke::new(1.0, theme::border_subtle()))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(11.0)
                                .show(ui, |ui| {
                                    ui.set_width(284.0);
                                    ui.set_min_height(312.0);
                                    match self.active_tab {
                                        PickerTab::Spectrum => self.show_spectrum_tab(ui),
                                        PickerTab::Harmonies => self.show_harmonies_tab(ui),
                                        PickerTab::Variations => self.show_variations_tab(ui),
                                        PickerTab::Palettes => self.show_palettes_tab(ui),
                                    }
                                });
                        });

                        // =========================================================
                        // KOLOM KANAN: Swatch Lama/Baru, HEX, Primary & Secondary Sliders
                        // =========================================================
                        ui.vertical(|ui| {
                            ui.set_width(336.0);

                            // Baris atas: judul & centang Pratinjau
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr("cp.active_color"))
                                        .strong()
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.checkbox(&mut self.live_preview, tr("cp.preview"));
                                    },
                                );
                            });

                            // Baris Swatch Lama | Baru + HEX + Hitam/Putih
                            let cur_rgb = self.current_rgb();
                            let old_col = Color32::from_rgb(
                                self.original_rgba[0],
                                self.original_rgba[1],
                                self.original_rgba[2],
                            );
                            let new_col = Color32::from_rgb(cur_rgb[0], cur_rgb[1], cur_rgb[2]);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // Kotak perbandingan Warna Lama | Warna Baru
                                let (pair_rect, pair_resp) =
                                    ui.allocate_exact_size(Vec2::new(92.0, 28.0), Sense::click());
                                let half_w = pair_rect.width() * 0.5;
                                let left_r =
                                    Rect::from_min_size(pair_rect.min, Vec2::new(half_w, 28.0));
                                let right_r = Rect::from_min_size(
                                    Pos2::new(pair_rect.min.x + half_w, pair_rect.min.y),
                                    Vec2::new(half_w, 28.0),
                                );
                                let p = ui.painter();
                                p.rect_filled(left_r, CornerRadius::same(4), old_col);
                                p.rect_filled(right_r, CornerRadius::same(4), new_col);
                                p.rect_stroke(
                                    pair_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0, theme::border_strong()),
                                    egui::StrokeKind::Inside,
                                );
                                if pair_resp.clicked()
                                    && let Some(pos) = pair_resp.interact_pointer_pos()
                                    && left_r.contains(pos)
                                {
                                    self.set_from_rgba(self.original_rgba);
                                }
                                pair_resp.on_hover_text(tr("cp.compare_tip"));

                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("#").strong().color(theme::text_secondary()),
                                );
                                let hex_resp = ui.add_sized(
                                    Vec2::new(84.0, 24.0),
                                    egui::TextEdit::singleline(&mut self.hex_input)
                                        .font(egui::TextStyle::Monospace)
                                        .char_limit(7),
                                );
                                if hex_resp.changed()
                                    && let Some(parsed) = parse_hex_rgb(&self.hex_input)
                                {
                                    let (h, s, v) = rgb_to_hsv(parsed[0], parsed[1], parsed[2]);
                                    if s > 0.01 && v > 0.01 {
                                        self.hue = h;
                                    }
                                    self.sat = s;
                                    self.val = v;
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if quick_swatch_button(
                                            ui,
                                            Color32::WHITE,
                                            &tr("cp.quick_white"),
                                        ) {
                                            self.set_from_rgb([255, 255, 255]);
                                        }
                                        if quick_swatch_button(
                                            ui,
                                            Color32::from_rgb(18, 18, 18),
                                            &tr("cp.quick_black"),
                                        ) {
                                            self.set_from_rgb([18, 18, 18]);
                                        }
                                    },
                                );
                            });

                            ui.add_space(4.0);
                            ui.separator();

                            // --- Blok Slider Primary ---
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr("cp.primary"))
                                        .small()
                                        .strong()
                                        .color(theme::text_secondary()),
                                );
                                egui::ComboBox::from_id_salt("color_picker_primary_model")
                                    .width(116.0)
                                    .selected_text(self.primary_model.label())
                                    .show_ui(ui, |ui| {
                                        for model in SliderModel::PRIMARY_ALL {
                                            if ui
                                                .selectable_label(
                                                    self.primary_model == model,
                                                    model.label(),
                                                )
                                                .clicked()
                                            {
                                                self.primary_model = model;
                                            }
                                        }
                                    });
                            });
                            self.show_slider_model(ui, self.primary_model, "primary");

                            ui.add_space(6.0);
                            ui.separator();

                            // --- Blok Slider Secondary ---
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr("cp.secondary"))
                                        .small()
                                        .strong()
                                        .color(theme::text_secondary()),
                                );
                                egui::ComboBox::from_id_salt("color_picker_secondary_model")
                                    .width(116.0)
                                    .selected_text(self.secondary_model.label())
                                    .show_ui(ui, |ui| {
                                        for model in SliderModel::SECONDARY_ALL {
                                            if ui
                                                .selectable_label(
                                                    self.secondary_model == model,
                                                    model.label(),
                                                )
                                                .clicked()
                                            {
                                                self.secondary_model = model;
                                            }
                                        }
                                    });
                            });
                            if self.secondary_model != SliderModel::None {
                                self.show_slider_model(ui, self.secondary_model, "secondary");
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);

                    // Footer Tombol Seragam: Terapkan (Hijau solid) & Batal (Merah solid)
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
                            confirm_requested = true;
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
            return ColorPickerResult::Cancelled(self.original_rgba);
        }

        if confirm_requested {
            let chosen = self.current_rgba();
            self.record_recent([chosen[0], chosen[1], chosen[2]]);
            self.open = false;
            return ColorPickerResult::Confirmed(chosen);
        }

        let next_rgba = self.current_rgba();
        if self.live_preview && next_rgba != prev_rgba {
            return ColorPickerResult::Preview(next_rgba);
        }

        ColorPickerResult::None
    }

    // =========================================================================
    // MODE 1: SPECTRUM (Kotak SV + Bar Hue + Pin Pointer Kecil & Presisi)
    // =========================================================================

    fn show_spectrum_tab(&mut self, ui: &mut egui::Ui) {
        let hue_key = (self.hue * 2.0).round() as i32;
        let sv_tex = self.ensure_sv_texture(ui.ctx(), hue_key);

        // 1. Kotak 2D Saturasi (X) × Kecerahan (Y)
        let (sv_rect, sv_resp) =
            ui.allocate_exact_size(Vec2::new(284.0, 226.0), Sense::click_and_drag());
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let painter = ui.painter();
        painter.image(sv_tex.id(), sv_rect, uv, Color32::WHITE);
        painter.rect_stroke(
            sv_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::border_strong()),
            egui::StrokeKind::Inside,
        );

        if (sv_resp.clicked() || sv_resp.dragged())
            && let Some(pos) = sv_resp.interact_pointer_pos()
        {
            self.sat = ((pos.x - sv_rect.min.x) / sv_rect.width()).clamp(0.0, 1.0);
            self.val = (1.0 - (pos.y - sv_rect.min.y) / sv_rect.height()).clamp(0.0, 1.0);
            self.sync_hex_from_hsv();
        }
        if sv_resp.hovered() || sv_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }

        // Pin pointer kecil & tajam (cincin ganda gelap + putih, radius 5.5 px)
        let pin_pos = Pos2::new(
            sv_rect.min.x + self.sat * sv_rect.width(),
            sv_rect.min.y + (1.0 - self.val) * sv_rect.height(),
        );
        draw_precision_pin(painter, pin_pos, 5.5, true);

        ui.add_space(10.0);

        // 2. Bar Hue Pelangi Horizontal
        let hue_tex = self.ensure_hue_bar_texture(ui.ctx());
        let (hue_rect, hue_resp) =
            ui.allocate_exact_size(Vec2::new(284.0, 18.0), Sense::click_and_drag());
        let painter = ui.painter();
        painter.image(hue_tex.id(), hue_rect, uv, Color32::WHITE);
        painter.rect_stroke(
            hue_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::border_strong()),
            egui::StrokeKind::Inside,
        );

        if (hue_resp.clicked() || hue_resp.dragged())
            && let Some(pos) = hue_resp.interact_pointer_pos()
        {
            let t = ((pos.x - hue_rect.min.x) / hue_rect.width()).clamp(0.0, 1.0);
            self.hue = (t * 360.0).rem_euclid(360.0);
            self.sync_hex_from_hsv();
        }

        let hue_x = hue_rect.min.x + (self.hue / 360.0) * hue_rect.width();
        let hue_pin = Pos2::new(hue_x, hue_rect.center().y);
        let pure_hue = hsv_to_rgb(self.hue, 1.0, 1.0);
        painter.circle_filled(
            hue_pin,
            6.5,
            Color32::from_rgb(pure_hue[0], pure_hue[1], pure_hue[2]),
        );
        draw_precision_pin(painter, hue_pin, 6.5, false);

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "H: {:.0}°   S: {:.0}%   V: {:.0}%",
                    self.hue,
                    self.sat * 100.0,
                    self.val * 100.0
                ))
                .small()
                .color(theme::text_muted()),
            );
        });
    }

    // =========================================================================
    // MODE 2: HARMONIES (Roda Warna + Garis Harmoni + Brightness Slider)
    // =========================================================================

    fn show_harmonies_tab(&mut self, ui: &mut egui::Ui) {
        // Pemilih Aturan Harmoni
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("cp.rule"))
                    .small()
                    .color(theme::text_secondary()),
            );
            egui::ComboBox::from_id_salt("color_picker_harmony_rule")
                .width(226.0)
                .selected_text(self.harmony_rule.label())
                .show_ui(ui, |ui| {
                    for rule in HarmonyRule::ALL {
                        if ui
                            .selectable_label(self.harmony_rule == rule, rule.label())
                            .clicked()
                        {
                            self.harmony_rule = rule;
                        }
                    }
                });
        });

        // Deretan Swatch Warna Harmoni (bisa diklik langsung)
        let points = self.harmony_rule.generate_hsv(self.hue, self.sat, self.val);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let count = points.len().max(1) as f32;
            let sw_w = ((284.0 - (count - 1.0) * 4.0) / count).max(24.0);
            for (idx, &(ph, ps, pv)) in points.iter().enumerate() {
                let rgb = hsv_to_rgb(ph, ps, pv);
                let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(sw_w, 22.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(4), col);
                let stroke = if idx == 0 {
                    Stroke::new(2.0, Color32::WHITE)
                } else {
                    Stroke::new(1.0, theme::border_strong())
                };
                ui.painter().rect_stroke(
                    r,
                    CornerRadius::same(4),
                    stroke,
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    self.hue = ph;
                    self.sat = ps;
                    self.val = pv;
                    self.sync_hex_from_hsv();
                }
                resp.on_hover_text(format!(
                    "#{} ({})",
                    rgb_to_hex(rgb[0], rgb[1], rgb[2]),
                    tr("cp.click_to_pick")
                ));
            }
        });

        ui.add_space(4.0);

        // Roda Warna Halus di Tengah
        let val_key = (self.val * 100.0).round() as i32;
        let wheel_tex = self.ensure_wheel_texture(ui.ctx(), val_key);
        let wheel_size = 204.0_f32;
        let radius = wheel_size * 0.5 - 4.0;

        ui.horizontal(|ui| {
            ui.add_space((284.0 - wheel_size) * 0.5);
            let (wheel_rect, wheel_resp) =
                ui.allocate_exact_size(Vec2::splat(wheel_size), Sense::click_and_drag());
            let center = wheel_rect.center();
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let painter = ui.painter();

            painter.image(wheel_tex.id(), wheel_rect, uv, Color32::WHITE);
            painter.circle_stroke(center, radius, Stroke::new(1.0, theme::border_strong()));

            if (wheel_resp.clicked() || wheel_resp.dragged())
                && let Some(pos) = wheel_resp.interact_pointer_pos()
            {
                let d = pos - center;
                let dist = d.length();
                let new_sat = (dist / radius).clamp(0.0, 1.0);
                // Sudut 0° di kanan (merah), berlawanan jarum jam seperti roda warna standar
                let angle = (-d.y).atan2(d.x).rem_euclid(TAU);
                self.hue = angle.to_degrees().rem_euclid(360.0);
                self.sat = new_sat;
                self.sync_hex_from_hsv();
            }
            if wheel_resp.hovered() || wheel_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }

            // Garis & titik pin kecil presisi untuk semua titik harmoni
            let updated_pts = self.harmony_rule.generate_hsv(self.hue, self.sat, self.val);
            for (idx, &(ph, ps, _)) in updated_pts.iter().enumerate().rev() {
                let rad = ph.to_radians();
                let pt = Pos2::new(
                    center.x + rad.cos() * ps * radius,
                    center.y - rad.sin() * ps * radius,
                );
                let line_stroke = if idx == 0 {
                    Stroke::new(1.8, Color32::from_rgba_unmultiplied(16, 16, 18, 220))
                } else {
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(16, 16, 18, 175))
                };
                painter.line_segment([center, pt], line_stroke);

                let pin_r = if idx == 0 { 6.5 } else { 4.2 };
                draw_precision_pin(painter, pt, pin_r, idx == 0);
            }
            painter.circle_filled(center, 2.2, Color32::from_rgb(20, 20, 24));
        });

        ui.add_space(6.0);

        // Slider Brightness di bawah roda warna (sesuai referensi!)
        let mut bright_pct = self.val * 100.0;
        let full_rgb = hsv_to_rgb(self.hue, self.sat, 1.0);
        let grad = [
            Color32::BLACK,
            Color32::from_rgb(full_rgb[0], full_rgb[1], full_rgb[2]),
        ];
        let bright_label = tr("cp.brightness");
        if gradient_channel_row(
            ui,
            &bright_label,
            &mut bright_pct,
            0.0..=100.0,
            &grad,
            "harmony_brightness",
            66.0,
        ) {
            self.val = (bright_pct / 100.0).clamp(0.0, 1.0);
            self.sync_hex_from_hsv();
        }
    }

    // =========================================================================
    // MODE 3: VARIATIONS (Tint, Shade, Saturasi, Geser Rona)
    // =========================================================================

    fn show_variations_tab(&mut self, ui: &mut egui::Ui) {
        let base_h = self.hue;
        let base_s = self.sat;
        let base_v = self.val;

        type VariationRow = (String, Vec<(f32, f32, f32)>);
        let sections: [VariationRow; 4] = [
            (
                tr("cp.var.tint"),
                (0..7)
                    .map(|i| {
                        let t = i as f32 / 6.0;
                        let s = base_s * (1.0 - t * 0.85);
                        let v = (base_v + (1.0 - base_v) * t * 0.92).clamp(0.0, 1.0);
                        (base_h, s, v)
                    })
                    .collect(),
            ),
            (
                tr("cp.var.shade"),
                (0..7)
                    .map(|i| {
                        let t = i as f32 / 6.0;
                        let v = (base_v * (1.0 - t * 0.85)).clamp(0.04, 1.0);
                        (base_h, base_s, v)
                    })
                    .collect(),
            ),
            (
                tr("cp.var.tone"),
                (0..7)
                    .map(|i| {
                        let s = i as f32 / 6.0;
                        (base_h, s, base_v.max(0.12))
                    })
                    .collect(),
            ),
            (
                tr("cp.var.hue"),
                [-45.0_f32, -30.0, -15.0, 0.0, 15.0, 30.0, 45.0]
                    .into_iter()
                    .map(|dh| {
                        (
                            (base_h + dh).rem_euclid(360.0),
                            base_s.max(0.25),
                            base_v.max(0.2),
                        )
                    })
                    .collect(),
            ),
        ];

        for (title, row) in sections {
            ui.label(RichText::new(title).small().color(theme::text_secondary()));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tile_w = (284.0 - 6.0 * 4.0) / 7.0;
                for (ph, ps, pv) in row {
                    let rgb = hsv_to_rgb(ph, ps, pv);
                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 34.0), Sense::click());
                    ui.painter().rect_filled(r, CornerRadius::same(4), col);
                    let border = if resp.hovered() {
                        Stroke::new(1.8, Color32::WHITE)
                    } else {
                        Stroke::new(1.0, theme::border_strong())
                    };
                    ui.painter().rect_stroke(
                        r,
                        CornerRadius::same(4),
                        border,
                        egui::StrokeKind::Inside,
                    );
                    if resp.clicked() {
                        self.hue = ph;
                        self.sat = ps;
                        self.val = pv;
                        self.sync_hex_from_hsv();
                    }
                    resp.on_hover_text(format!("#{}", rgb_to_hex(rgb[0], rgb[1], rgb[2])));
                }
            });
            ui.add_space(6.0);
        }
    }

    // =========================================================================
    // MODE 4: PALETTES (Koleksi Palet Siap Pakai & Terakhir Dipakai)
    // =========================================================================

    fn show_palettes_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("cp.palette"))
                    .small()
                    .color(theme::text_secondary()),
            );
            egui::ComboBox::from_id_salt("color_picker_palette_cat")
                .width(232.0)
                .selected_text(self.palette_category.label())
                .show_ui(ui, |ui| {
                    for cat in PaletteCategory::ALL {
                        if ui
                            .selectable_label(self.palette_category == cat, cat.label())
                            .clicked()
                        {
                            self.palette_category = cat;
                        }
                    }
                });
        });

        ui.add_space(6.0);

        let swatches: Vec<(&str, [u8; 3])> = match self.palette_category {
            PaletteCategory::StudioBasic => vec![
                ("Hitam Pekat", [15, 15, 18]),
                ("Abu Gelap", [64, 68, 76]),
                ("Abu Sedang", [136, 142, 154]),
                ("Abu Terang", [204, 208, 216]),
                ("Putih Gading", [244, 241, 234]),
                ("Putih Murni", [255, 255, 255]),
                ("Merah Cetak", [214, 34, 34]),
                ("Merah Marun", [138, 20, 32]),
                ("Oranye Hangat", [242, 118, 28]),
                ("Kuning Emas", [242, 192, 32]),
                ("Kuning Cerah", [252, 228, 64]),
                ("Hijau Limau", [122, 194, 46]),
                ("Hijau Daun", [34, 154, 82]),
                ("Hijau Toska", [22, 166, 154]),
                ("Biru Langit", [46, 162, 238]),
                ("Biru Standar", [26, 98, 206]),
                ("Biru Dongker", [24, 42, 98]),
                ("Ungu Indigo", [94, 62, 196]),
                ("Ungu Magenta", [176, 46, 164]),
                ("Merah Muda", [236, 94, 148]),
                ("Coklat Tua", [94, 54, 32]),
                ("Coklat Kopi", [148, 92, 54]),
                ("Krem Pasir", [222, 192, 152]),
                ("Cyan Cetak", [0, 174, 239]),
            ],
            PaletteCategory::PasFoto => vec![
                ("Merah Pas Foto (Standar)", [212, 26, 26]),
                ("Merah KTP / Ijazah", [198, 18, 24]),
                ("Merah Cerah", [230, 38, 38]),
                ("Biru Pas Foto (Standar)", [16, 94, 196]),
                ("Biru Langit Studio", [28, 126, 224]),
                ("Biru Tua Resmi", [18, 56, 138]),
                ("Putih Visa / Paspor", [255, 255, 255]),
                ("Putih Lembut", [246, 247, 250]),
                ("Abu Studio Muda", [214, 218, 226]),
                ("Abu Studio Sedang", [148, 154, 166]),
                ("Abu Studio Gelap", [72, 76, 86]),
                ("Hitam Jas", [22, 24, 30]),
                ("Hijau KUA / Nikah", [26, 136, 74]),
                ("Kuning Formal", [232, 190, 42]),
                ("Coklat Klasik", [112, 72, 48]),
                ("Navy Jas", [26, 38, 72]),
                ("Krem Hangat", [238, 224, 204]),
                ("Biru Muda", [164, 204, 242]),
            ],
            PaletteCategory::PastelWedding => vec![
                ("Rose Blush", [246, 206, 214]),
                ("Peach Lembut", [250, 216, 194]),
                ("Krem Champagne", [246, 234, 208]),
                ("Sage Green", [186, 210, 188]),
                ("Mint Lembut", [188, 228, 218]),
                ("Baby Blue", [188, 216, 244]),
                ("Lavender", [210, 198, 242]),
                ("Lilac", [232, 202, 236]),
                ("Dusty Pink", [212, 146, 158]),
                ("Terracotta Muda", [216, 142, 118]),
                ("Emas Pucat", [218, 192, 132]),
                ("Olive Muda", [158, 174, 132]),
                ("Slate Blue", [132, 158, 192]),
                ("Mauve", [172, 138, 166]),
                ("Putih Mutiara", [250, 246, 240]),
                ("Abu Hangat", [198, 192, 184]),
                ("Coklat Susu", [184, 150, 124]),
                ("Rosewood", [154, 92, 102]),
            ],
            PaletteCategory::ElegantGold => vec![
                ("Emas Murni", [229, 176, 62]),
                ("Emas Hangat", [212, 148, 42]),
                ("Emas Muda", [242, 212, 128]),
                ("Perunggu", [168, 114, 54]),
                ("Tembaga", [188, 102, 62]),
                ("Perak Metalik", [192, 198, 208]),
                ("Obsidian", [18, 20, 26]),
                ("Arang", [38, 42, 52]),
                ("Navy Malam", [20, 32, 62]),
                ("Emerald Gelap", [18, 76, 62]),
                ("Burgundy", [108, 22, 42]),
                ("Plum Gelap", [78, 32, 74]),
                ("Espresso", [58, 36, 26]),
                ("Teal Gelap", [20, 84, 96]),
                ("Gading Mewah", [242, 236, 220]),
                ("Abu Platinum", [140, 146, 158]),
                ("Saffron", [224, 142, 28]),
                ("Crimson", [168, 28, 46]),
            ],
            PaletteCategory::Recent => self
                .recent_colors
                .iter()
                .map(|&rgb| ("Terakhir dipakai", rgb))
                .collect(),
        };

        let cur_rgb = self.current_rgb();
        let cols = 6usize;
        let gap = 6.0_f32;
        let cell_w = (284.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let cell_h = 34.0_f32;

        egui::ScrollArea::vertical()
            .id_salt("color_picker_palette_scroll")
            .max_height(256.0)
            .show(ui, |ui| {
                for chunk in swatches.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &(name, rgb) in chunk {
                            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            let selected = rgb == cur_rgb;
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                            ui.painter().rect_filled(r, CornerRadius::same(5), col);
                            let border = if selected {
                                Stroke::new(2.2, theme::accent_amber())
                            } else if resp.hovered() {
                                Stroke::new(1.5, Color32::WHITE)
                            } else {
                                Stroke::new(1.0, theme::border_strong())
                            };
                            ui.painter().rect_stroke(
                                r,
                                CornerRadius::same(5),
                                border,
                                egui::StrokeKind::Inside,
                            );
                            if resp.clicked() {
                                self.set_from_rgb(rgb);
                            }
                            resp.on_hover_text(
                                if self.palette_category == PaletteCategory::Recent {
                                    format!(
                                        "{}\n#{}  •  RGB({}, {}, {})",
                                        tr("cp.pal.recent"),
                                        rgb_to_hex(rgb[0], rgb[1], rgb[2]),
                                        rgb[0],
                                        rgb[1],
                                        rgb[2]
                                    )
                                } else {
                                    let _ = name;
                                    format!(
                                        "#{}  •  RGB({}, {}, {})",
                                        rgb_to_hex(rgb[0], rgb[1], rgb[2]),
                                        rgb[0],
                                        rgb[1],
                                        rgb[2]
                                    )
                                },
                            );
                        }
                    });
                    ui.add_space(gap);
                }
            });
    }

    // =========================================================================
    // SLIDER GRADIEN PRIMARY & SECONDARY (RGB / HSV / CMYK)
    // =========================================================================

    fn show_slider_model(&mut self, ui: &mut egui::Ui, model: SliderModel, salt: &str) {
        match model {
            SliderModel::Rgb => {
                let [r, g, b] = self.current_rgb();
                let mut rf = f32::from(r);
                let mut gf = f32::from(g);
                let mut bf = f32::from(b);
                let mut changed = false;

                changed |= gradient_channel_row(
                    ui,
                    "R",
                    &mut rf,
                    0.0..=255.0,
                    &[Color32::from_rgb(0, g, b), Color32::from_rgb(255, g, b)],
                    &format!("{salt}_r"),
                    18.0,
                );
                changed |= gradient_channel_row(
                    ui,
                    "G",
                    &mut gf,
                    0.0..=255.0,
                    &[Color32::from_rgb(r, 0, b), Color32::from_rgb(r, 255, b)],
                    &format!("{salt}_g"),
                    18.0,
                );
                changed |= gradient_channel_row(
                    ui,
                    "B",
                    &mut bf,
                    0.0..=255.0,
                    &[Color32::from_rgb(r, g, 0), Color32::from_rgb(r, g, 255)],
                    &format!("{salt}_b"),
                    18.0,
                );

                if changed {
                    self.set_from_rgb([
                        rf.round().clamp(0.0, 255.0) as u8,
                        gf.round().clamp(0.0, 255.0) as u8,
                        bf.round().clamp(0.0, 255.0) as u8,
                    ]);
                }
            }
            SliderModel::Hsv => {
                let mut hf = self.hue;
                let mut sf = self.sat * 100.0;
                let mut vf = self.val * 100.0;
                let mut changed = false;

                let hue_stops = [
                    Color32::from_rgb(255, 0, 0),
                    Color32::from_rgb(255, 255, 0),
                    Color32::from_rgb(0, 255, 0),
                    Color32::from_rgb(0, 255, 255),
                    Color32::from_rgb(0, 0, 255),
                    Color32::from_rgb(255, 0, 255),
                    Color32::from_rgb(255, 0, 0),
                ];
                changed |= gradient_channel_row(
                    ui,
                    "H",
                    &mut hf,
                    0.0..=360.0,
                    &hue_stops,
                    &format!("{salt}_h"),
                    18.0,
                );

                let s0 = hsv_to_rgb(self.hue, 0.0, self.val);
                let s1 = hsv_to_rgb(self.hue, 1.0, self.val);
                changed |= gradient_channel_row(
                    ui,
                    "S",
                    &mut sf,
                    0.0..=100.0,
                    &[
                        Color32::from_rgb(s0[0], s0[1], s0[2]),
                        Color32::from_rgb(s1[0], s1[1], s1[2]),
                    ],
                    &format!("{salt}_s"),
                    18.0,
                );

                let v1 = hsv_to_rgb(self.hue, self.sat, 1.0);
                changed |= gradient_channel_row(
                    ui,
                    "V",
                    &mut vf,
                    0.0..=100.0,
                    &[Color32::BLACK, Color32::from_rgb(v1[0], v1[1], v1[2])],
                    &format!("{salt}_v"),
                    18.0,
                );

                if changed {
                    self.hue = hf.rem_euclid(360.0);
                    self.sat = (sf / 100.0).clamp(0.0, 1.0);
                    self.val = (vf / 100.0).clamp(0.0, 1.0);
                    self.sync_hex_from_hsv();
                }
            }
            SliderModel::Cmyk => {
                let [r, g, b] = self.current_rgb();
                let [mut c, mut m, mut y, mut k] = rgb_to_cmyk(r, g, b);
                let mut changed = false;

                let c0 = cmyk_to_rgb(0.0, m, y, k);
                let c1 = cmyk_to_rgb(100.0, m, y, k);
                changed |= gradient_channel_row(
                    ui,
                    "C",
                    &mut c,
                    0.0..=100.0,
                    &[
                        Color32::from_rgb(c0[0], c0[1], c0[2]),
                        Color32::from_rgb(c1[0], c1[1], c1[2]),
                    ],
                    &format!("{salt}_c"),
                    18.0,
                );

                let m0 = cmyk_to_rgb(c, 0.0, y, k);
                let m1 = cmyk_to_rgb(c, 100.0, y, k);
                changed |= gradient_channel_row(
                    ui,
                    "M",
                    &mut m,
                    0.0..=100.0,
                    &[
                        Color32::from_rgb(m0[0], m0[1], m0[2]),
                        Color32::from_rgb(m1[0], m1[1], m1[2]),
                    ],
                    &format!("{salt}_m"),
                    18.0,
                );

                let y0 = cmyk_to_rgb(c, m, 0.0, k);
                let y1 = cmyk_to_rgb(c, m, 100.0, k);
                changed |= gradient_channel_row(
                    ui,
                    "Y",
                    &mut y,
                    0.0..=100.0,
                    &[
                        Color32::from_rgb(y0[0], y0[1], y0[2]),
                        Color32::from_rgb(y1[0], y1[1], y1[2]),
                    ],
                    &format!("{salt}_y"),
                    18.0,
                );

                let k0 = cmyk_to_rgb(c, m, y, 0.0);
                changed |= gradient_channel_row(
                    ui,
                    "K",
                    &mut k,
                    0.0..=100.0,
                    &[Color32::from_rgb(k0[0], k0[1], k0[2]), Color32::BLACK],
                    &format!("{salt}_k"),
                    18.0,
                );

                if changed {
                    self.set_from_rgb(cmyk_to_rgb(c, m, y, k));
                }
            }
            SliderModel::None => {}
        }
    }

    // =========================================================================
    // GENERATOR TEKSTUR GPU HALUS (SV SQUARE, HUE BAR, COLOR WHEEL)
    // =========================================================================

    fn ensure_sv_texture(&mut self, ctx: &egui::Context, hue_key: i32) -> TextureHandle {
        if let Some((cached_key, tex)) = &self.sv_tex
            && *cached_key == hue_key
        {
            return tex.clone();
        }
        let size = 96usize;
        let hue = (hue_key as f32 * 0.5).rem_euclid(360.0);
        let mut rgba = vec![0u8; size * size * 4];
        for y in 0..size {
            let v = 1.0 - (y as f32 / (size - 1) as f32);
            for x in 0..size {
                let s = x as f32 / (size - 1) as f32;
                let [r, g, b] = hsv_to_rgb(hue, s, v);
                let i = (y * size + x) * 4;
                rgba[i] = r;
                rgba[i + 1] = g;
                rgba[i + 2] = b;
                rgba[i + 3] = 255;
            }
        }
        let img = ColorImage::from_rgba_unmultiplied([size, size], &rgba);
        let tex = ctx.load_texture("dm_cp_sv_square", img, TextureOptions::LINEAR);
        self.sv_tex = Some((hue_key, tex.clone()));
        tex
    }

    fn ensure_hue_bar_texture(&mut self, ctx: &egui::Context) -> TextureHandle {
        if let Some(tex) = &self.hue_bar_tex {
            return tex.clone();
        }
        let width = 180usize;
        let mut rgba = vec![0u8; width * 4];
        for x in 0..width {
            let h = (x as f32 / (width - 1) as f32) * 360.0;
            let [r, g, b] = hsv_to_rgb(h, 1.0, 1.0);
            let i = x * 4;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;
        }
        let img = ColorImage::from_rgba_unmultiplied([width, 1], &rgba);
        let tex = ctx.load_texture("dm_cp_hue_bar", img, TextureOptions::LINEAR);
        self.hue_bar_tex = Some(tex.clone());
        tex
    }

    fn ensure_wheel_texture(&mut self, ctx: &egui::Context, val_key: i32) -> TextureHandle {
        if let Some((cached_key, tex)) = &self.wheel_tex
            && *cached_key == val_key
        {
            return tex.clone();
        }
        let size = 200usize;
        let v = (val_key as f32 / 100.0).clamp(0.0, 1.0);
        let half = (size as f32 - 1.0) * 0.5;
        let max_r = half - 2.0;
        let mut rgba = vec![0u8; size * size * 4];
        for y in 0..size {
            let dy = half - y as f32;
            for x in 0..size {
                let dx = x as f32 - half;
                let dist = (dx * dx + dy * dy).sqrt();
                let i = (y * size + x) * 4;
                if dist <= max_r + 1.0 {
                    let sat = (dist / max_r).clamp(0.0, 1.0);
                    let angle = dy.atan2(dx).rem_euclid(TAU);
                    let h = angle.to_degrees();
                    let [r, g, b] = hsv_to_rgb(h, sat, v);
                    // Anti-aliasing halus pada tepi lingkaran roda warna
                    let alpha = ((max_r + 0.5 - dist).clamp(0.0, 1.0) * 255.0).round() as u8;
                    rgba[i] = r;
                    rgba[i + 1] = g;
                    rgba[i + 2] = b;
                    rgba[i + 3] = alpha;
                }
            }
        }
        let img = ColorImage::from_rgba_unmultiplied([size, size], &rgba);
        let tex = ctx.load_texture("dm_cp_wheel", img, TextureOptions::LINEAR);
        self.wheel_tex = Some((val_key, tex.clone()));
        tex
    }
}

/// Menggambar pin pointer kecil & presisi (cincin ganda gelap + putih agar selalu kontras).
fn draw_precision_pin(painter: &egui::Painter, center: Pos2, radius: f32, draw_inner_ring: bool) {
    painter.circle_stroke(
        center,
        radius + 0.9,
        Stroke::new(1.5, Color32::from_rgba_unmultiplied(12, 12, 16, 225)),
    );
    if draw_inner_ring {
        painter.circle_stroke(center, radius - 0.5, Stroke::new(1.4, Color32::WHITE));
    } else {
        painter.circle_stroke(center, radius, Stroke::new(1.4, Color32::WHITE));
    }
}

/// Tombol kotak warna cepat (Hitam / Putih) di sebelah input HEX.
fn quick_swatch_button(ui: &mut egui::Ui, color: Color32, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(4), color);
    let border = if resp.hovered() {
        Stroke::new(1.5, theme::accent_amber())
    } else {
        Stroke::new(1.0, theme::border_strong())
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        border,
        egui::StrokeKind::Inside,
    );
    resp.on_hover_text(tip).clicked()
}

/// Baris slider warna dengan jalur gradien multi-warna live + kenop bulat kecil + kotak angka.
fn gradient_channel_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    stops: &[Color32],
    id_salt: &str,
    label_w: f32,
) -> bool {
    let mut changed = false;
    let min_v = *range.start();
    let max_v = *range.end();
    let span = (max_v - min_v).max(1e-5);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        ui.allocate_ui_with_layout(
            Vec2::new(label_w, 20.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(RichText::new(label).small().color(theme::text_secondary()));
            },
        );

        let track_w = (ui.available_width() - 56.0).max(90.0);
        let (alloc_rect, resp) = ui
            .push_id(id_salt, |ui| {
                ui.allocate_exact_size(Vec2::new(track_w, 18.0), Sense::click_and_drag())
            })
            .inner;

        let track_rect = Rect::from_center_size(alloc_rect.center(), Vec2::new(track_w, 7.0));
        paint_horizontal_gradient(ui.painter(), track_rect, stops);
        ui.painter().rect_stroke(
            track_rect,
            CornerRadius::same(3),
            Stroke::new(0.8, theme::border_strong()),
            egui::StrokeKind::Inside,
        );

        if (resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let t = ((pos.x - track_rect.min.x) / track_rect.width()).clamp(0.0, 1.0);
            *value = min_v + t * span;
            changed = true;
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }

        // Kenop bulat kecil & rapi (persis seperti referensi!)
        let t = ((*value - min_v) / span).clamp(0.0, 1.0);
        let knob_x = track_rect.min.x + t * track_rect.width();
        let knob_center = Pos2::new(knob_x, track_rect.center().y);
        ui.painter()
            .circle_filled(knob_center, 5.8, Color32::from_rgb(218, 222, 230));
        ui.painter().circle_stroke(
            knob_center,
            5.8,
            Stroke::new(1.2, Color32::from_rgb(30, 34, 42)),
        );

        let dv = ui.add_sized(
            Vec2::new(46.0, 20.0),
            egui::DragValue::new(value)
                .range(range)
                .speed(0.5)
                .fixed_decimals(0),
        );
        if dv.changed() {
            changed = true;
        }
    });

    changed
}

/// Menggambar gradien horizontal multi-stop yang halus menggunakan `egui::epaint::Mesh`.
fn paint_horizontal_gradient(painter: &egui::Painter, rect: Rect, stops: &[Color32]) {
    if stops.len() < 2 {
        if let Some(&c) = stops.first() {
            painter.rect_filled(rect, CornerRadius::same(3), c);
        }
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let segs = stops.len() - 1;
    for (i, &col) in stops.iter().enumerate() {
        let t = i as f32 / segs as f32;
        let x = rect.min.x + t * rect.width();
        let idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.min.y), col);
        mesh.colored_vertex(Pos2::new(x, rect.max.y), col);
        if i > 0 {
            let prev = idx - 2;
            mesh.add_triangle(prev, prev + 1, idx);
            mesh.add_triangle(prev + 1, idx + 1, idx);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}
