//! Dialog **Layer Style / Blending Options** bergaya 3 kolom ala Photoshop
//! dengan sentuhan **Sidebar Kiri Rounded ala macOS Tahoe + Two-Tone Netral** yang selaras
//! di Tema Gelap & Terang, lengkap dengan *Live Preview* langsung ke kanvas,
//! dial sudut bayangan interaktif, dan integrasi Color Picker 4 Mode.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::document::LayerId;
use crate::core::effects::{LayerStyle, StrokePosition};
use crate::core::i18n::tr;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Kategori efek yang dapat dipilih di Sidebar Kiri Dialog Blending Options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendingSection {
    #[default]
    General,
    Stroke,
    DropShadow,
    OuterGlow,
    ColorOverlay,
}

impl BlendingSection {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Stroke,
        Self::DropShadow,
        Self::OuterGlow,
        Self::ColorOverlay,
    ];

    fn label(self) -> String {
        match self {
            Self::General => tr("blend.sec.general"),
            Self::Stroke => tr("blend.sec.stroke"),
            Self::DropShadow => tr("blend.sec.drop_shadow"),
            Self::OuterGlow => tr("blend.sec.outer_glow"),
            Self::ColorOverlay => tr("blend.sec.color_overlay"),
        }
    }
}

/// Target tombol pilih warna dari Dialog Blending Options menuju Color Picker 4 Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendingColorTarget {
    Stroke,
    DropShadow,
    OuterGlow,
    ColorOverlay,
}

/// Hasil aksi keluar dari Dialog Blending Options menuju `DmStudioApp`.
#[derive(Debug, Clone)]
pub enum BlendingOptionsResult {
    None,
    Cancelled,
    Apply {
        layer_ids: Vec<LayerId>,
        style: LayerStyle,
    },
    OpenColorPicker {
        target: BlendingColorTarget,
        initial_rgba: [u8; 4],
    },
}

/// State persisten Dialog Blending Options.
#[derive(Debug, Clone)]
pub struct BlendingOptionsDialog {
    pub open: bool,
    pub target_layers: Vec<LayerId>,
    pub target_label: String,
    pub style: LayerStyle,
    pub live_preview: bool,
    section: BlendingSection,
}

impl Default for BlendingOptionsDialog {
    fn default() -> Self {
        Self {
            open: false,
            target_layers: Vec::new(),
            target_label: String::new(),
            style: LayerStyle::default(),
            live_preview: true,
            section: BlendingSection::General,
        }
    }
}

impl BlendingOptionsDialog {
    /// Membuka dialog untuk 1 atau beberapa layer terpilih sekaligus.
    pub fn open_for(&mut self, layer_ids: Vec<LayerId>, target_label: String, initial: LayerStyle) {
        self.target_layers = layer_ids;
        self.target_label = target_label;
        self.style = initial.sanitized();
        self.live_preview = true;
        self.section = BlendingSection::General;
        self.open = true;
    }

    /// Mengembalikan pratinjau gaya aktif untuk dirender live di kanvas saat dialog terbuka.
    #[must_use]
    pub fn active_preview(&self) -> Option<(&[LayerId], LayerStyle)> {
        if self.open && self.live_preview && !self.target_layers.is_empty() {
            Some((&self.target_layers, self.style.sanitized()))
        } else {
            None
        }
    }

    /// Menerapkan warna pilihan pengguna dari Color Picker 4 Mode.
    pub fn apply_picked_color(&mut self, target: BlendingColorTarget, rgba: [u8; 4]) {
        match target {
            BlendingColorTarget::Stroke => {
                self.style.stroke.color = rgba;
                self.style.stroke.enabled = true;
            }
            BlendingColorTarget::DropShadow => {
                self.style.drop_shadow.color = rgba;
                self.style.drop_shadow.enabled = true;
            }
            BlendingColorTarget::OuterGlow => {
                self.style.outer_glow.color = rgba;
                self.style.outer_glow.enabled = true;
            }
            BlendingColorTarget::ColorOverlay => {
                self.style.color_overlay.color = rgba;
                self.style.color_overlay.enabled = true;
            }
        }
    }

    /// Merender jendela modal Blending Options (dapat digeser agar kanvas tetap terlihat untuk Live Preview).
    pub fn show(&mut self, ctx: &egui::Context) -> BlendingOptionsResult {
        if !self.open {
            return BlendingOptionsResult::None;
        }

        let modal_action = detect_modal_action(ctx);
        let mut submit_requested = matches!(modal_action, Some(ShortcutAction::Confirm));
        let mut cancel_requested = matches!(modal_action, Some(ShortcutAction::Cancel));
        let mut pick_color: Option<(BlendingColorTarget, [u8; 4])> = None;

        let screen_rect = ctx.content_rect();
        let p = theme::palette();
        let is_light = theme::is_light_theme();
        let mut window_open = true;

        let dialog_title = if self.target_label.is_empty() {
            format!("{}  {}", icons::SLIDERS_HORIZONTAL, tr("blend.title"))
        } else {
            format!(
                "{}  {} — {}",
                icons::SLIDERS_HORIZONTAL,
                tr("blend.title"),
                self.target_label
            )
        };

        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("blending_options_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([640.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }

                theme::dialog_body_frame().show(ui, |ui| {
                    let body_inner_w = 616.0_f32;
                    ui.set_width(body_inner_w);
                    ui.set_max_width(body_inner_w);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;

                        let sidebar_w = 172.0_f32;
                        let right_w = 110.0_f32;
                        let center_w = body_inner_w - sidebar_w - right_w - 24.0;
                        let panel_min_h = 286.0_f32;

                        // =====================================================
                        // 1. SIDEBAR KIRI: ROUNDED ALA macOS TAHOE + TWO-TONE
                        // =====================================================
                        let sidebar_fill = if is_light {
                            Color32::from_rgb(248, 250, 253)
                        } else {
                            Color32::from_rgb(26, 26, 26)
                        };
                        let sidebar_stroke = if is_light {
                            Stroke::new(1.0, Color32::from_rgb(218, 224, 234))
                        } else {
                            Stroke::new(1.0, Color32::from_rgb(48, 48, 48))
                        };

                        egui::Frame::NONE
                            .fill(sidebar_fill)
                            .stroke(sidebar_stroke)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(7))
                            .show(ui, |ui| {
                                let inner_w = sidebar_w - 14.0;
                                ui.vertical(|ui| {
                                    ui.set_width(inner_w);
                                    ui.set_max_width(inner_w);
                                    ui.set_min_height(panel_min_h);
                                    ui.spacing_mut().item_spacing.y = 3.0;

                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(tr("blend.sidebar.styles"))
                                            .size(10.0)
                                            .strong()
                                            .color(p.text_muted),
                                    );
                                    ui.add_space(3.0);

                                    for sec in BlendingSection::ALL {
                                        let is_selected = self.section == sec;
                                        let has_check = sec != BlendingSection::General;
                                        let mut enabled = match sec {
                                            BlendingSection::General => {
                                                self.style.opacity < 0.999
                                                    || self.style.corner_radius_mm > 0.01
                                            }
                                            BlendingSection::Stroke => self.style.stroke.enabled,
                                            BlendingSection::DropShadow => {
                                                self.style.drop_shadow.enabled
                                            }
                                            BlendingSection::OuterGlow => {
                                                self.style.outer_glow.enabled
                                            }
                                            BlendingSection::ColorOverlay => {
                                                self.style.color_overlay.enabled
                                            }
                                        };

                                        let (row_rect, row_resp) = ui.allocate_exact_size(
                                            Vec2::new(inner_w, 28.0),
                                            Sense::click(),
                                        );
                                        let hovered = row_resp.hovered();
                                        if hovered {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }

                                        let (row_fill, row_stroke) = if is_selected {
                                            (
                                                p.accent_amber_fill,
                                                Stroke::new(1.0, p.accent_amber_border),
                                            )
                                        } else if hovered {
                                            (p.bg_control_hover, Stroke::NONE)
                                        } else {
                                            (Color32::TRANSPARENT, Stroke::NONE)
                                        };
                                        if row_fill != Color32::TRANSPARENT {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                CornerRadius::same(6),
                                                row_fill,
                                            );
                                        }
                                        if row_stroke != Stroke::NONE {
                                            ui.painter().rect_stroke(
                                                row_rect,
                                                CornerRadius::same(6),
                                                row_stroke,
                                                StrokeKind::Inside,
                                            );
                                        }

                                        // Checkbox interaktif untuk tiap kategori efek (kecuali Blending Options)
                                        let mut check_clicked = false;
                                        let label_x = if has_check {
                                            let cb_rect = Rect::from_center_size(
                                                Pos2::new(
                                                    row_rect.min.x + 15.0,
                                                    row_rect.center().y,
                                                ),
                                                Vec2::splat(14.0),
                                            );
                                            let cb_resp = ui.interact(
                                                cb_rect.expand(2.0),
                                                ui.scope_id().with(("blend_sec_cb", sec as u8)),
                                                Sense::click(),
                                            );
                                            if cb_resp.hovered() {
                                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                            }
                                            if cb_resp.clicked() {
                                                enabled = !enabled;
                                                check_clicked = true;
                                            }

                                            let cb_fill =
                                                if enabled { p.accent_amber } else { p.bg_input };
                                            let cb_border = if enabled {
                                                p.accent_amber
                                            } else {
                                                p.border_strong
                                            };
                                            ui.painter().rect_filled(
                                                cb_rect,
                                                CornerRadius::same(3),
                                                cb_fill,
                                            );
                                            ui.painter().rect_stroke(
                                                cb_rect,
                                                CornerRadius::same(3),
                                                Stroke::new(1.0, cb_border),
                                                StrokeKind::Inside,
                                            );
                                            if enabled {
                                                ui.painter().text(
                                                    cb_rect.center(),
                                                    Align2::CENTER_CENTER,
                                                    icons::CHECK,
                                                    FontId::proportional(10.0),
                                                    Color32::WHITE,
                                                );
                                            }
                                            cb_rect.max.x + 8.0
                                        } else {
                                            if enabled {
                                                ui.painter().circle_filled(
                                                    Pos2::new(
                                                        row_rect.min.x + 15.0,
                                                        row_rect.center().y,
                                                    ),
                                                    3.0,
                                                    p.accent_amber,
                                                );
                                            }
                                            row_rect.min.x + if enabled { 26.0 } else { 10.0 }
                                        };

                                        let text_col = if is_selected || enabled || !has_check {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        };
                                        let label_clip = Rect::from_min_max(
                                            Pos2::new(label_x, row_rect.min.y),
                                            Pos2::new(row_rect.max.x - 6.0, row_rect.max.y),
                                        );
                                        ui.painter().with_clip_rect(label_clip).text(
                                            Pos2::new(label_x, row_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            sec.label(),
                                            FontId::proportional(12.0),
                                            text_col,
                                        );

                                        if check_clicked {
                                            match sec {
                                                BlendingSection::General => {}
                                                BlendingSection::Stroke => {
                                                    self.style.stroke.enabled = enabled;
                                                }
                                                BlendingSection::DropShadow => {
                                                    self.style.drop_shadow.enabled = enabled;
                                                }
                                                BlendingSection::OuterGlow => {
                                                    self.style.outer_glow.enabled = enabled;
                                                }
                                                BlendingSection::ColorOverlay => {
                                                    self.style.color_overlay.enabled = enabled;
                                                }
                                            }
                                            self.section = sec;
                                        } else if row_resp.clicked() {
                                            self.section = sec;
                                        }
                                    }
                                });
                            });

                        // =====================================================
                        // 2. PANEL PENGATURAN TENGAH (DETAIL EFEK TERPILIH)
                        // =====================================================
                        let center_fill = if is_light {
                            Color32::from_rgb(245, 247, 251)
                        } else {
                            Color32::from_rgb(30, 30, 30)
                        };
                        egui::Frame::NONE
                            .fill(center_fill)
                            .stroke(Stroke::new(1.0, p.border_subtle))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                let inner_w = center_w - 24.0;
                                ui.vertical(|ui| {
                                    ui.set_width(inner_w);
                                    ui.set_max_width(inner_w);
                                    ui.set_min_height(panel_min_h - 10.0);
                                    ui.spacing_mut().item_spacing.y = 9.0;
                                    ui.spacing_mut().slider_width = 128.0;

                                    ui.label(
                                        RichText::new(self.section.label())
                                            .size(13.0)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.separator();

                                    match self.section {
                                        BlendingSection::General => {
                                            self.show_general_controls(ui);
                                        }
                                        BlendingSection::Stroke => {
                                            if let Some(rgba) = self.show_stroke_controls(ui) {
                                                pick_color =
                                                    Some((BlendingColorTarget::Stroke, rgba));
                                            }
                                        }
                                        BlendingSection::DropShadow => {
                                            if let Some(rgba) = self.show_drop_shadow_controls(ui) {
                                                pick_color =
                                                    Some((BlendingColorTarget::DropShadow, rgba));
                                            }
                                        }
                                        BlendingSection::OuterGlow => {
                                            if let Some(rgba) = self.show_outer_glow_controls(ui) {
                                                pick_color =
                                                    Some((BlendingColorTarget::OuterGlow, rgba));
                                            }
                                        }
                                        BlendingSection::ColorOverlay => {
                                            if let Some(rgba) = self.show_color_overlay_controls(ui)
                                            {
                                                pick_color =
                                                    Some((BlendingColorTarget::ColorOverlay, rgba));
                                            }
                                        }
                                    }
                                });
                            });

                        // =====================================================
                        // 3. KOLOM KANAN: OK, BATAL, RESET, PREVIEW & KOTAK MINI
                        // =====================================================
                        ui.vertical(|ui| {
                            ui.set_width(right_w);
                            ui.spacing_mut().item_spacing.y = 6.0;

                            if ui
                                .add_sized(
                                    Vec2::new(right_w, theme::DIALOG_BTN_HEIGHT),
                                    theme::confirm_button(tr("common.ok")),
                                )
                                .clicked()
                            {
                                submit_requested = true;
                            }

                            if ui
                                .add_sized(
                                    Vec2::new(right_w, theme::DIALOG_BTN_HEIGHT),
                                    theme::cancel_button(tr("common.cancel")),
                                )
                                .clicked()
                            {
                                cancel_requested = true;
                            }

                            if ui
                                .add_sized(
                                    Vec2::new(right_w, 26.0),
                                    theme::bar_button(tr("blend.reset_style")),
                                )
                                .clicked()
                            {
                                self.style = LayerStyle::default();
                            }

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);

                            ui.checkbox(&mut self.live_preview, tr("blend.preview"));

                            ui.add_space(6.0);
                            draw_mini_style_preview(ui, &self.style, right_w);
                        });
                    });
                });
            });

        if let Some((target, initial_rgba)) = pick_color {
            return BlendingOptionsResult::OpenColorPicker {
                target,
                initial_rgba,
            };
        }

        if submit_requested {
            self.open = false;
            return BlendingOptionsResult::Apply {
                layer_ids: self.target_layers.clone(),
                style: self.style.sanitized(),
            };
        }

        if cancel_requested || !window_open {
            self.open = false;
            return BlendingOptionsResult::Cancelled;
        }

        BlendingOptionsResult::None
    }

    fn show_general_controls(&mut self, ui: &mut egui::Ui) {
        let mut opacity_pct = (self.style.opacity * 100.0).round();
        if slider_row_f32(ui, &tr("blend.opacity"), &mut opacity_pct, 0.0..=100.0, "%") {
            self.style.opacity = (opacity_pct / 100.0).clamp(0.0, 1.0);
        }

        let mut radius_mm = self.style.corner_radius_mm as f32;
        if slider_row_f32(
            ui,
            &tr("blend.corner_radius"),
            &mut radius_mm,
            0.0..=30.0,
            " mm",
        ) {
            self.style.corner_radius_mm = f64::from(radius_mm.clamp(0.0, 30.0));
        }

        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                RichText::new(tr("blend.general_hint"))
                    .size(11.0)
                    .color(theme::text_muted()),
            )
            .wrap(),
        );
    }

    fn show_stroke_controls(&mut self, ui: &mut egui::Ui) -> Option<[u8; 4]> {
        let mut pick = None;
        ui.checkbox(&mut self.style.stroke.enabled, tr("blend.enable_effect"));

        ui.add_enabled_ui(self.style.stroke.enabled, |ui| {
            let mut size_mm = self.style.stroke.width_mm as f32;
            if slider_row_f32(ui, &tr("blend.size"), &mut size_mm, 0.1..=15.0, " mm") {
                self.style.stroke.width_mm = f64::from(size_mm.clamp(0.1, 15.0));
            }

            // Posisi garis tepi: Inside / Center / Outside
            ui.horizontal(|ui| {
                ui.add_sized(
                    Vec2::new(86.0, 20.0),
                    egui::Label::new(
                        RichText::new(tr("blend.stroke.position"))
                            .size(11.5)
                            .color(theme::text_secondary()),
                    ),
                );
                ui.spacing_mut().item_spacing.x = 4.0;
                for pos in StrokePosition::ALL {
                    let active = self.style.stroke.position == pos;
                    let fill = if active {
                        theme::accent_amber_fill()
                    } else {
                        theme::bg_control()
                    };
                    let stroke = if active {
                        Stroke::new(1.0, theme::accent_amber_border())
                    } else {
                        Stroke::new(1.0, theme::border_subtle())
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(tr(pos.label_key()))
                                    .size(11.0)
                                    .color(theme::text_primary()),
                            )
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                            .min_size(Vec2::new(56.0, 22.0)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.style.stroke.position = pos;
                    }
                }
            });

            let mut op_pct = (self.style.stroke.opacity * 100.0).round();
            if slider_row_f32(ui, &tr("blend.opacity"), &mut op_pct, 0.0..=100.0, "%") {
                self.style.stroke.opacity = (op_pct / 100.0).clamp(0.0, 1.0);
            }

            let swatches: &[[u8; 4]] = &[
                [255, 255, 255, 255],
                [20, 20, 20, 255],
                [140, 145, 155, 255],
                [38, 108, 210, 255],
                [214, 58, 58, 255],
                [245, 238, 220, 255],
            ];
            if let Some(rgba) = color_picker_row(
                ui,
                &tr("blend.color"),
                &mut self.style.stroke.color,
                swatches,
            ) {
                pick = Some(rgba);
            }
        });

        pick
    }

    fn show_drop_shadow_controls(&mut self, ui: &mut egui::Ui) -> Option<[u8; 4]> {
        let mut pick = None;
        ui.checkbox(
            &mut self.style.drop_shadow.enabled,
            tr("blend.enable_effect"),
        );

        ui.add_enabled_ui(self.style.drop_shadow.enabled, |ui| {
            let swatches: &[[u8; 4]] = &[
                [0, 0, 0, 255],
                [32, 38, 52, 255],
                [60, 48, 40, 255],
                [38, 108, 210, 255],
            ];
            if let Some(rgba) = color_picker_row(
                ui,
                &tr("blend.color"),
                &mut self.style.drop_shadow.color,
                swatches,
            ) {
                pick = Some(rgba);
            }

            let mut op_pct = (self.style.drop_shadow.opacity * 100.0).round();
            if slider_row_f32(ui, &tr("blend.opacity"), &mut op_pct, 0.0..=100.0, "%") {
                self.style.drop_shadow.opacity = (op_pct / 100.0).clamp(0.0, 1.0);
            }

            // Dial sudut lingkaran interaktif + input derajat ala Photoshop
            ui.horizontal(|ui| {
                ui.add_sized(
                    Vec2::new(86.0, 20.0),
                    egui::Label::new(
                        RichText::new(tr("blend.angle"))
                            .size(11.5)
                            .color(theme::text_secondary()),
                    ),
                );
                draw_angle_dial(ui, &mut self.style.drop_shadow.angle_deg);
                ui.add_space(4.0);
                ui.add_sized(
                    Vec2::new(66.0, 22.0),
                    egui::DragValue::new(&mut self.style.drop_shadow.angle_deg)
                        .range(0.0..=360.0)
                        .speed(1.0)
                        .fixed_decimals(0)
                        .suffix("°"),
                );
            });

            let mut dist = self.style.drop_shadow.distance_mm as f32;
            if slider_row_f32(ui, &tr("blend.distance"), &mut dist, 0.0..=25.0, " mm") {
                self.style.drop_shadow.distance_mm = f64::from(dist.clamp(0.0, 25.0));
            }

            let mut blur = self.style.drop_shadow.blur_mm as f32;
            if slider_row_f32(ui, &tr("blend.size"), &mut blur, 0.0..=20.0, " mm") {
                self.style.drop_shadow.blur_mm = f64::from(blur.clamp(0.0, 20.0));
            }
        });

        pick
    }

    fn show_outer_glow_controls(&mut self, ui: &mut egui::Ui) -> Option<[u8; 4]> {
        let mut pick = None;
        ui.checkbox(
            &mut self.style.outer_glow.enabled,
            tr("blend.enable_effect"),
        );

        ui.add_enabled_ui(self.style.outer_glow.enabled, |ui| {
            let swatches: &[[u8; 4]] = &[
                [255, 255, 255, 255],
                [255, 244, 214, 255],
                [96, 156, 236, 255],
                [0, 0, 0, 255],
            ];
            if let Some(rgba) = color_picker_row(
                ui,
                &tr("blend.color"),
                &mut self.style.outer_glow.color,
                swatches,
            ) {
                pick = Some(rgba);
            }

            let mut op_pct = (self.style.outer_glow.opacity * 100.0).round();
            if slider_row_f32(ui, &tr("blend.opacity"), &mut op_pct, 0.0..=100.0, "%") {
                self.style.outer_glow.opacity = (op_pct / 100.0).clamp(0.0, 1.0);
            }

            let mut size = self.style.outer_glow.size_mm as f32;
            if slider_row_f32(ui, &tr("blend.size"), &mut size, 0.0..=20.0, " mm") {
                self.style.outer_glow.size_mm = f64::from(size.clamp(0.0, 20.0));
            }
        });

        pick
    }

    fn show_color_overlay_controls(&mut self, ui: &mut egui::Ui) -> Option<[u8; 4]> {
        let mut pick = None;
        ui.checkbox(
            &mut self.style.color_overlay.enabled,
            tr("blend.enable_effect"),
        );

        ui.add_enabled_ui(self.style.color_overlay.enabled, |ui| {
            let swatches: &[[u8; 4]] = &[
                [38, 108, 210, 255],
                [214, 58, 58, 255],
                [255, 255, 255, 255],
                [20, 20, 20, 255],
                [46, 152, 82, 255],
                [222, 168, 48, 255],
            ];
            if let Some(rgba) = color_picker_row(
                ui,
                &tr("blend.color"),
                &mut self.style.color_overlay.color,
                swatches,
            ) {
                pick = Some(rgba);
            }

            let mut op_pct = (self.style.color_overlay.opacity * 100.0).round();
            if slider_row_f32(ui, &tr("blend.opacity"), &mut op_pct, 0.0..=100.0, "%") {
                self.style.color_overlay.opacity = (op_pct / 100.0).clamp(0.0, 1.0);
            }
        });

        pick
    }
}

/// Baris slider seragam (Label 86 px + Slider + DragValue angka).
fn slider_row_f32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(86.0, 20.0),
            egui::Label::new(
                RichText::new(label)
                    .size(11.5)
                    .color(theme::text_secondary()),
            ),
        );
        let decimals = if suffix == "%" { 0 } else { 1 };
        let resp = ui.add(
            egui::Slider::new(value, range)
                .suffix(suffix)
                .fixed_decimals(decimals),
        );
        if resp.changed() {
            changed = true;
        }
    });
    changed
}

/// Baris pemilih warna: kotak warna utama (klik buka Color Picker 4 Mode) + quick swatches.
fn color_picker_row(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut [u8; 4],
    swatches: &[[u8; 4]],
) -> Option<[u8; 4]> {
    let mut open_picker = None;
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(86.0, 22.0),
            egui::Label::new(
                RichText::new(label)
                    .size(11.5)
                    .color(theme::text_secondary()),
            ),
        );

        let (main_rect, main_resp) = ui.allocate_exact_size(Vec2::new(34.0, 22.0), Sense::click());
        let main_col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255);
        ui.painter().rect_filled(
            main_rect,
            CornerRadius::same(theme::CONTROL_RADIUS),
            main_col,
        );
        ui.painter().rect_stroke(
            main_rect,
            CornerRadius::same(theme::CONTROL_RADIUS),
            Stroke::new(
                1.0,
                if main_resp.hovered() {
                    theme::accent_amber()
                } else {
                    theme::border_strong()
                },
            ),
            StrokeKind::Inside,
        );
        if main_resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tr("blend.pick_color_tip"))
            .clicked()
        {
            open_picker = Some(*color);
        }

        ui.add_space(4.0);
        for &sw in swatches {
            let (srect, sresp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            let active = color[0] == sw[0] && color[1] == sw[1] && color[2] == sw[2];
            ui.painter().rect_filled(
                srect,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(sw[0], sw[1], sw[2], 255),
            );
            ui.painter().rect_stroke(
                srect,
                CornerRadius::same(3),
                Stroke::new(
                    if active { 1.8 } else { 1.0 },
                    if active {
                        theme::accent_amber()
                    } else {
                        theme::border_strong()
                    },
                ),
                StrokeKind::Inside,
            );
            if sresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *color = sw;
            }
        }
    });
    open_picker
}

/// Dial lingkaran sudut interaktif ala Photoshop untuk menentukan arah cahaya Drop Shadow.
fn draw_angle_dial(ui: &mut egui::Ui, angle_deg: &mut f32) {
    let size = Vec2::splat(30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if (resp.clicked() || resp.dragged())
        && let Some(ptr) = resp.interact_pointer_pos()
    {
        let d = ptr - rect.center();
        if d.length_sq() > 1.0 {
            let deg = (-d.y).atan2(d.x).to_degrees().rem_euclid(360.0);
            *angle_deg = deg.round();
        }
    }

    let c = rect.center();
    let r = size.x * 0.5 - 1.5;
    let p = ui.painter();
    p.circle_filled(c, r, theme::bg_input());
    p.circle_stroke(c, r, Stroke::new(1.0, theme::border_strong()));

    let rad = angle_deg.to_radians();
    let tip = Pos2::new(c.x + rad.cos() * (r - 3.0), c.y - rad.sin() * (r - 3.0));
    p.line_segment([c, tip], Stroke::new(1.5, theme::accent_amber()));
    p.circle_filled(c, 2.0, theme::text_secondary());
}

/// Kotak pratinjau mini di kanan dialog (seperti kotak abu-abu kecil di dialog Layer Style Photoshop).
fn draw_mini_style_preview(ui: &mut egui::Ui, style: &LayerStyle, width: f32) {
    let box_sz = Vec2::new(width, width.min(106.0));
    let (rect, _) = ui.allocate_exact_size(box_sz, Sense::hover());
    let is_light = theme::is_light_theme();
    let bg = if is_light {
        Color32::from_rgb(228, 232, 238)
    } else {
        Color32::from_rgb(44, 44, 44)
    };
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, theme::border_subtle()),
        StrokeKind::Inside,
    );

    let sample = Rect::from_center_size(rect.center(), Vec2::splat(48.0));
    let scale_px_per_mm = 1.6_f32;
    let corner_r = (style.clamped_corner_radius_mm(30.0, 30.0) as f32 * scale_px_per_mm).min(24.0);

    // 1. Drop Shadow mini
    if style.drop_shadow.is_visible() {
        let (dx, dy) = style.drop_shadow.offset_mm();
        let off = Vec2::new(dx as f32 * scale_px_per_mm, dy as f32 * scale_px_per_mm);
        let blur_px = (style.drop_shadow.blur_mm as f32 * scale_px_per_mm).clamp(0.0, 14.0);
        let steps = if blur_px < 0.8 { 1 } else { 5 };
        for i in (0..steps).rev() {
            let t = (i + 1) as f32 / steps as f32;
            let expand = blur_px * t;
            let alpha = (style.drop_shadow.opacity
                * (f32::from(style.drop_shadow.color[3]) / 255.0)
                * (1.0 - t * 0.65)
                / (steps as f32 * 0.55)
                * 255.0)
                .clamp(0.0, 220.0) as u8;
            let col = Color32::from_rgba_unmultiplied(
                style.drop_shadow.color[0],
                style.drop_shadow.color[1],
                style.drop_shadow.color[2],
                alpha,
            );
            p.rect_filled(
                sample.translate(off).expand(expand),
                corner_r + expand * 0.4,
                col,
            );
        }
    }

    // 2. Outer Glow mini
    if style.outer_glow.is_visible() {
        let glow_px = (style.outer_glow.size_mm as f32 * scale_px_per_mm).clamp(1.0, 14.0);
        let steps = 5;
        for i in (0..steps).rev() {
            let t = (i + 1) as f32 / steps as f32;
            let expand = glow_px * t;
            let alpha = (style.outer_glow.opacity
                * (f32::from(style.outer_glow.color[3]) / 255.0)
                * (1.0 - t * 0.65)
                / (steps as f32 * 0.55)
                * 255.0)
                .clamp(0.0, 220.0) as u8;
            let col = Color32::from_rgba_unmultiplied(
                style.outer_glow.color[0],
                style.outer_glow.color[1],
                style.outer_glow.color[2],
                alpha,
            );
            p.rect_filled(sample.expand(expand), corner_r + expand * 0.4, col);
        }
    }

    // 3. Badan sampel + Opacity + Color Overlay
    let base_a = (style.opacity * 255.0).round().clamp(0.0, 255.0) as u8;
    let base_col = Color32::from_rgba_unmultiplied(110, 118, 130, base_a);
    p.rect_filled(sample, corner_r, base_col);

    if style.color_overlay.is_visible() {
        let ov_a = (style.color_overlay.opacity
            * style.opacity
            * (f32::from(style.color_overlay.color[3]) / 255.0)
            * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        let ov_col = Color32::from_rgba_unmultiplied(
            style.color_overlay.color[0],
            style.color_overlay.color[1],
            style.color_overlay.color[2],
            ov_a,
        );
        p.rect_filled(sample, corner_r, ov_col);
    }

    // 4. Stroke mini
    if style.stroke.is_visible() {
        let sw = (style.stroke.width_mm as f32 * scale_px_per_mm).clamp(1.0, 10.0);
        let sa = (style.stroke.opacity
            * style.opacity
            * (f32::from(style.stroke.color[3]) / 255.0)
            * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        let scol = Color32::from_rgba_unmultiplied(
            style.stroke.color[0],
            style.stroke.color[1],
            style.stroke.color[2],
            sa,
        );
        let kind = match style.stroke.position {
            StrokePosition::Inside => StrokeKind::Inside,
            StrokePosition::Center => StrokeKind::Middle,
            StrokePosition::Outside => StrokeKind::Outside,
        };
        p.rect_stroke(sample, corner_r, Stroke::new(sw, scol), kind);
    }
}
