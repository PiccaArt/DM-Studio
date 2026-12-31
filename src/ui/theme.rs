//! Sistem Tema Dual Dinamis (**Antigravity Neutral Dark** & **Studio Light**) + Aksen Amber/Emas terpusat.
//! Seluruh warna permukaan, tepi, teks, ikon semantik, tipografi, dan tombol seragam
//! membaca palet aktif secara lock-free sehingga perpindahan Gelap ↔ Terang mulus 60 FPS.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, RichText, Sense, Stroke,
    TextStyle, Vec2, Visuals,
};

use crate::core::recent::ThemeMode;

/// State global tema aktif (`false` = Antigravity Neutral Dark, `true` = Studio Light).
static IS_LIGHT_THEME: AtomicBool = AtomicBool::new(false);

/// Palet warna lengkap untuk satu tema (Dark atau Light).
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_canvas: Color32,
    pub bg_chrome: Color32,
    pub bg_card: Color32,
    pub bg_card_header: Color32,
    pub bg_input: Color32,
    pub bg_control: Color32,
    pub bg_control_hover: Color32,
    pub bg_control_active: Color32,
    pub bg_layer_row: Color32,

    pub border_subtle: Color32,
    pub border_strong: Color32,

    pub accent_amber: Color32,
    pub accent_amber_border: Color32,
    pub accent_amber_fill: Color32,
    pub accent_amber_soft: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    pub icon_emerald: Color32,
    pub icon_sky: Color32,
    pub icon_amber: Color32,
    pub icon_violet: Color32,
    pub icon_coral: Color32,
    pub icon_cyan: Color32,

    pub icon_disabled: Color32,
    pub grip_dot_idle: Color32,
}

/// Palet **Antigravity Neutral Dark** (abu-abu karbon netral + aksen & hover biru studio lembut).
pub const DARK_PALETTE: ThemePalette = ThemePalette {
    bg_canvas: Color32::from_rgb(31, 31, 31),
    bg_chrome: Color32::from_rgb(24, 24, 24),
    bg_card: Color32::from_rgb(28, 28, 28),
    bg_card_header: Color32::from_rgb(34, 34, 34),
    bg_input: Color32::from_rgb(20, 20, 20),
    bg_control: Color32::from_rgb(42, 42, 42),
    bg_control_hover: Color32::from_rgb(47, 54, 65),
    bg_control_active: Color32::from_rgb(60, 60, 60),
    bg_layer_row: Color32::from_rgb(35, 35, 35),

    border_subtle: Color32::from_rgb(46, 46, 46),
    border_strong: Color32::from_rgb(72, 76, 84),

    accent_amber: Color32::from_rgb(96, 156, 236),
    accent_amber_border: Color32::from_rgb(74, 118, 178),
    accent_amber_fill: Color32::from_rgb(37, 50, 68),
    accent_amber_soft: Color32::from_rgb(32, 42, 56),

    text_primary: Color32::from_rgb(228, 228, 228),
    text_secondary: Color32::from_rgb(158, 158, 158),
    text_muted: Color32::from_rgb(112, 112, 112),

    icon_emerald: Color32::from_rgb(76, 217, 139),
    icon_sky: Color32::from_rgb(90, 180, 255),
    icon_amber: Color32::from_rgb(112, 166, 236),
    icon_violet: Color32::from_rgb(179, 136, 255),
    icon_coral: Color32::from_rgb(240, 108, 108),
    icon_cyan: Color32::from_rgb(77, 214, 214),

    icon_disabled: Color32::from_rgb(74, 74, 74),
    grip_dot_idle: Color32::from_rgb(104, 104, 104),
};

/// Palet **Studio Light** (terang bersih ala studio profesional + aksen & hover biru studio lembut).
pub const LIGHT_PALETTE: ThemePalette = ThemePalette {
    bg_canvas: Color32::from_rgb(212, 217, 226),
    bg_chrome: Color32::from_rgb(237, 240, 245),
    bg_card: Color32::from_rgb(252, 253, 255),
    bg_card_header: Color32::from_rgb(242, 245, 249),
    bg_input: Color32::from_rgb(245, 247, 251),
    bg_control: Color32::from_rgb(232, 236, 243),
    bg_control_hover: Color32::from_rgb(226, 235, 248),
    bg_control_active: Color32::from_rgb(210, 215, 224),
    bg_layer_row: Color32::from_rgb(244, 246, 250),

    border_subtle: Color32::from_rgb(212, 218, 228),
    border_strong: Color32::from_rgb(172, 182, 198),

    accent_amber: Color32::from_rgb(38, 108, 210),
    accent_amber_border: Color32::from_rgb(112, 156, 218),
    accent_amber_fill: Color32::from_rgb(222, 235, 252),
    accent_amber_soft: Color32::from_rgb(235, 243, 254),

    text_primary: Color32::from_rgb(24, 28, 38),
    text_secondary: Color32::from_rgb(80, 88, 106),
    text_muted: Color32::from_rgb(122, 130, 148),

    icon_emerald: Color32::from_rgb(24, 152, 86),
    icon_sky: Color32::from_rgb(26, 118, 210),
    icon_amber: Color32::from_rgb(44, 114, 212),
    icon_violet: Color32::from_rgb(122, 74, 214),
    icon_coral: Color32::from_rgb(208, 56, 62),
    icon_cyan: Color32::from_rgb(14, 144, 156),

    icon_disabled: Color32::from_rgb(174, 180, 194),
    grip_dot_idle: Color32::from_rgb(146, 154, 170),
};

/// Mengembalikan palet aktif saat ini (lock-free).
#[inline]
#[must_use]
pub fn palette() -> &'static ThemePalette {
    if IS_LIGHT_THEME.load(Ordering::Relaxed) {
        &LIGHT_PALETTE
    } else {
        &DARK_PALETTE
    }
}

/// Mengembalikan mode tema aktif saat ini.
#[inline]
#[must_use]
pub fn current_theme_mode() -> ThemeMode {
    if IS_LIGHT_THEME.load(Ordering::Relaxed) {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

/// Apakah tema aktif saat ini adalah Studio Light.
#[inline]
#[must_use]
pub fn is_light_theme() -> bool {
    IS_LIGHT_THEME.load(Ordering::Relaxed)
}

// Getter warna dinamis untuk seluruh modul UI
#[inline]
#[must_use]
pub fn bg_canvas() -> Color32 {
    palette().bg_canvas
}
#[inline]
#[must_use]
pub fn bg_chrome() -> Color32 {
    palette().bg_chrome
}
#[inline]
#[must_use]
pub fn bg_card() -> Color32 {
    palette().bg_card
}
#[inline]
#[must_use]
pub fn bg_card_header() -> Color32 {
    palette().bg_card_header
}
#[inline]
#[must_use]
pub fn bg_input() -> Color32 {
    palette().bg_input
}
#[inline]
#[must_use]
pub fn bg_control() -> Color32 {
    palette().bg_control
}
#[inline]
#[must_use]
pub fn bg_control_hover() -> Color32 {
    palette().bg_control_hover
}
#[inline]
#[must_use]
pub fn bg_layer_row() -> Color32 {
    palette().bg_layer_row
}
#[inline]
#[must_use]
pub fn border_subtle() -> Color32 {
    palette().border_subtle
}
#[inline]
#[must_use]
pub fn border_strong() -> Color32 {
    palette().border_strong
}
#[inline]
#[must_use]
pub fn accent_amber() -> Color32 {
    palette().accent_amber
}
#[inline]
#[must_use]
pub fn accent_amber_border() -> Color32 {
    palette().accent_amber_border
}
#[inline]
#[must_use]
pub fn accent_amber_fill() -> Color32 {
    palette().accent_amber_fill
}
#[inline]
#[must_use]
pub fn text_primary() -> Color32 {
    palette().text_primary
}
#[inline]
#[must_use]
pub fn text_secondary() -> Color32 {
    palette().text_secondary
}
#[inline]
#[must_use]
pub fn text_muted() -> Color32 {
    palette().text_muted
}
#[inline]
#[must_use]
pub fn icon_emerald() -> Color32 {
    palette().icon_emerald
}
#[inline]
#[must_use]
pub fn icon_sky() -> Color32 {
    palette().icon_sky
}
#[inline]
#[must_use]
pub fn icon_amber() -> Color32 {
    palette().icon_amber
}
#[inline]
#[must_use]
pub fn icon_violet() -> Color32 {
    palette().icon_violet
}
#[inline]
#[must_use]
pub fn icon_coral() -> Color32 {
    palette().icon_coral
}
#[inline]
#[must_use]
pub fn icon_cyan() -> Color32 {
    palette().icon_cyan
}
#[inline]
#[must_use]
pub fn icon_disabled() -> Color32 {
    palette().icon_disabled
}

/// Radius sudut kartu panel modular & jendela dialog (ringkas ala desktop native).
pub const CARD_RADIUS: u8 = 4;
/// Radius sudut tombol dan input yang seragam dan solid (3 px ala desktop native).
pub const CONTROL_RADIUS: u8 = 3;

/// Tinggi seragam tombol aksi di dalam dialog modal.
pub const DIALOG_BTN_HEIGHT: f32 = 30.0;
/// Tinggi seragam tombol aksi di bar opsi alat & context bar melayang.
pub const BAR_BTN_HEIGHT: f32 = 24.0;

/// Menerapkan tema **Antigravity Neutral Dark** atau **Studio Light** serta skala tipografi seragam
/// ke seluruh `egui::Context`.
pub fn apply_studio_theme(ctx: &egui::Context, mode: ThemeMode) {
    let is_light = mode == ThemeMode::Light;
    IS_LIGHT_THEME.store(is_light, Ordering::Relaxed);
    let p = palette();

    let mut style = (*ctx.global_style()).clone();

    // Skala tipografi baku & profesional
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(10.5, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(12.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(14.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(11.5, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(10);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.interact_size.y = 24.0;
    style.spacing.combo_height = 240.0;

    let mut visuals = if is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.dark_mode = !is_light;
    visuals.override_text_color = Some(p.text_primary);
    visuals.panel_fill = p.bg_chrome;
    visuals.window_fill = p.bg_card;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_layer_row;
    visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.window_stroke = Stroke::new(1.0, p.border_strong);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 1,
        color: Color32::from_black_alpha(if is_light { 42 } else { 150 }),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if is_light { 36 } else { 140 }),
    };

    visuals.selection.bg_fill = p.accent_amber_fill;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_amber_border);

    let hover_fg = if is_light {
        p.text_primary
    } else {
        Color32::WHITE
    };

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.inactive.bg_fill = p.bg_control;
    visuals.widgets.inactive.weak_bg_fill = p.bg_control;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.hovered.bg_fill = p.bg_control_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_control_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent_amber_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, hover_fg);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.bg_control_active;
    visuals.widgets.active.weak_bg_fill = p.bg_control_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, hover_fg);
    visuals.widgets.active.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = p.bg_control_active;
    visuals.widgets.open.weak_bg_fill = p.bg_control_active;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, hover_fg);
    visuals.widgets.open.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    style.visuals = visuals;
    ctx.set_global_style(style);
}

/// Menggambar titik geser presisi 6-titik (2×3 atau 3×2) secara vektor langsung dengan `Painter`.
pub fn draw_grip_dots(ui: &mut egui::Ui, horizontal: bool, tooltip: &str) -> egui::Response {
    let size = if horizontal {
        Vec2::new(18.0, 12.0)
    } else {
        Vec2::new(12.0, 18.0)
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let cursor = if resp.dragged() {
        CursorIcon::Grabbing
    } else {
        CursorIcon::Grab
    };
    let resp = resp.on_hover_cursor(cursor).on_hover_text(tooltip);

    let p = palette();
    let dot_color = if resp.dragged() || resp.hovered() {
        p.accent_amber
    } else {
        p.grip_dot_idle
    };

    let (cols, rows) = if horizontal { (3, 2) } else { (2, 3) };
    let step = 3.8_f32;
    let total_w = (cols - 1) as f32 * step;
    let total_h = (rows - 1) as f32 * step;
    let start_x = rect.center().x - total_w * 0.5;
    let start_y = rect.center().y - total_h * 0.5;

    let painter = ui.painter();
    for r in 0..rows {
        for c in 0..cols {
            let pos = Pos2::new(start_x + c as f32 * step, start_y + r as f32 * step);
            painter.circle_filled(pos, 1.15, dot_color);
        }
    }

    resp
}

/// Menggambar pil badge alat aktif berwarna Amber/Emas di sisi kiri Bar Opsi Alat.
pub fn draw_tool_badge(ui: &mut egui::Ui, label: &str) {
    let p = palette();
    egui::Frame::NONE
        .fill(p.bg_control)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(10.5)
                    .strong()
                    .color(p.text_primary),
            );
        });
}

/// Tombol **Netral Utama** seragam untuk konfirmasi di dialog (`Terapkan`, `OK`, `Simpan`, `Cetak`, `Ekspor`).
/// Dibedakan halus lewat permukaan sedikit lebih tegas, teks tebal, dan border `border_strong`.
pub fn confirm_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(label.into()).strong().color(p.text_primary))
        .fill(p.bg_control_active)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(108.0, DIALOG_BTN_HEIGHT))
}

/// Tombol **Netral Sekunder** seragam untuk pembatalan di dialog (`Batal`, `Tutup`).
pub fn cancel_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(label.into()).color(p.text_primary))
        .fill(p.bg_control)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(96.0, DIALOG_BTN_HEIGHT))
}

/// Tombol **Netral Bertepi Merah** khusus aksi destruktif (mis. `Jangan Simpan` di dialog Simpan Perubahan).
pub fn danger_outline_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(label.into()).color(p.icon_coral))
        .fill(p.bg_control)
        .stroke(Stroke::new(1.0, p.icon_coral))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(112.0, DIALOG_BTN_HEIGHT))
}

/// Tombol solid **Netral** seragam untuk bar opsi alat, context bar, dan aksi cepat dialog.
pub fn bar_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(label.into()).size(11.5).color(p.text_primary))
        .fill(p.bg_control)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(0.0, BAR_BTN_HEIGHT))
}

/// Tombol **Netral Utama** ringkas & seragam untuk bar opsi alat dan context bar melayang.
pub fn confirm_bar_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(
        RichText::new(label.into())
            .size(11.5)
            .strong()
            .color(p.text_primary),
    )
    .fill(p.bg_control_hover)
    .stroke(Stroke::new(1.0, p.border_strong))
    .corner_radius(CornerRadius::same(CONTROL_RADIUS))
    .min_size(Vec2::new(0.0, BAR_BTN_HEIGHT))
}

/// Tombol **Netral Sekunder** ringkas & seragam untuk bar opsi alat dan context bar melayang.
pub fn cancel_bar_button(label: impl Into<String>) -> egui::Button<'static> {
    let p = palette();
    egui::Button::new(RichText::new(label.into()).size(11.5).color(p.text_primary))
        .fill(p.bg_control)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::new(0.0, BAR_BTN_HEIGHT))
}

/// Frame cangkang luar + header seragam untuk seluruh jendela dialog melayang (*Two-Tone Shell*):
/// - **Tema Terang**: header & tepi luar Putih bersih (`#FFFFFF`) dengan 1 garis tepi luar halus.
/// - **Tema Gelap**: header & tepi luar abu karbon pekat (`#181818`) dengan 1 garis tepi luar halus.
pub fn dialog_window_frame() -> egui::Frame {
    let is_light = is_light_theme();
    let (shell_fill, edge_stroke) = if is_light {
        (
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(176, 184, 198),
        )
    } else {
        (Color32::from_rgb(24, 24, 24), Color32::from_rgb(64, 64, 64))
    };
    egui::Frame::NONE
        .fill(shell_fill)
        .stroke(Stroke::new(1.0, edge_stroke))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin {
            left: 5,
            right: 5,
            top: 4,
            bottom: 5,
        })
        .shadow(egui::epaint::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 1,
            color: Color32::from_black_alpha(if is_light { 58 } else { 195 }),
        })
}

/// Header dialog bersih tanpa garis tepi/pemisah (menyatu penuh dengan warna cangkang luar).
/// Mengembalikan `true` jika tombol tutup `×` diklik.
pub fn dialog_header_bar(ui: &mut egui::Ui, title: &str, show_close: bool) -> bool {
    let mut closed = false;
    let p = palette();
    egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: 8,
            right: 4,
            top: 4,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );
                if show_close {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resp = ui
                            .add_sized(
                                Vec2::splat(22.0),
                                egui::Button::new(
                                    RichText::new(egui_phosphor::regular::X)
                                        .size(13.5)
                                        .color(p.text_secondary),
                                )
                                .frame(false),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            closed = true;
                        }
                    });
                }
            });
        });
    closed
}

/// Frame isi dalam (*Two-Tone Body*) tanpa garis pinggir (`Stroke::NONE`) —
/// murni mengandalkan kontras warna *two-tone* dengan cangkang luar & header.
pub fn dialog_body_frame() -> egui::Frame {
    let body_fill = if is_light_theme() {
        Color32::from_rgb(237, 240, 245)
    } else {
        Color32::from_rgb(35, 35, 35)
    };
    egui::Frame::NONE
        .fill(body_fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::same(12))
}

/// Warna solid penanda label layer (ala Photoshop) yang selaras untuk Tema Gelap & Terang.
#[must_use]
pub fn layer_label_swatch(color: crate::core::document::LayerLabelColor) -> Option<Color32> {
    use crate::core::document::LayerLabelColor;
    let light = is_light_theme();
    match color {
        LayerLabelColor::None => None,
        LayerLabelColor::Red => Some(if light {
            Color32::from_rgb(214, 58, 58)
        } else {
            Color32::from_rgb(220, 78, 78)
        }),
        LayerLabelColor::Orange => Some(if light {
            Color32::from_rgb(222, 120, 32)
        } else {
            Color32::from_rgb(232, 142, 58)
        }),
        LayerLabelColor::Yellow => Some(if light {
            Color32::from_rgb(202, 162, 24)
        } else {
            Color32::from_rgb(222, 188, 58)
        }),
        LayerLabelColor::Green => Some(if light {
            Color32::from_rgb(46, 152, 82)
        } else {
            Color32::from_rgb(76, 180, 110)
        }),
        LayerLabelColor::Blue => Some(if light {
            Color32::from_rgb(48, 118, 214)
        } else {
            Color32::from_rgb(82, 148, 234)
        }),
        LayerLabelColor::Violet => Some(if light {
            Color32::from_rgb(132, 78, 206)
        } else {
            Color32::from_rgb(158, 110, 226)
        }),
        LayerLabelColor::Gray => Some(if light {
            Color32::from_rgb(126, 132, 144)
        } else {
            Color32::from_rgb(136, 142, 152)
        }),
    }
}

/// Warna latar lembut untuk kolom ikon mata pada kartu layer yang diberi warna label.
#[must_use]
pub fn layer_label_tint(color: crate::core::document::LayerLabelColor) -> Option<Color32> {
    let base = layer_label_swatch(color)?;
    let alpha = if is_light_theme() { 48 } else { 52 };
    Some(Color32::from_rgba_unmultiplied(
        base.r(),
        base.g(),
        base.b(),
        alpha,
    ))
}
