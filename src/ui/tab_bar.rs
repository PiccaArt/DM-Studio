//! Bar Gabungan Aksi Cepat + Tab Dokumen + Tombol Tema Gelap/Terang + Search Pill
//! tepat di bawah Menu Bar.
//! Sisi kiri: ikon aksi cepat berwarna semantik; tengah: Tab Dokumen beraksen Amber;
//! pojok kanan: Tombol Tema (Matahari/Bulan) tepat di sebelah kiri Search Box kapsul rounded.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, RichText, Sense, Stroke,
    Vec2,
};
use egui_phosphor::fill as icons_fill;
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::units::{DisplayUnit, current_display_unit, set_display_unit};
use crate::ui::fonts::phosphor_fill_font_id;
use crate::ui::panels::PanelEvent;
use crate::ui::search_palette::{GlobalSearchBox, SearchContext};
use crate::ui::shortcuts::ShortcutAction;
use crate::ui::theme;

/// Ringkasan satu tab dokumen untuk dirender di Bar Tab.
#[derive(Debug, Clone)]
pub struct TabHeaderInfo {
    pub title: String,
    pub subtitle: String,
    pub is_dirty: bool,
}

/// Keadaan tombol aksi cepat di sisi kiri & kanan Bar Tab.
#[derive(Debug, Clone, Copy)]
pub struct QuickBarState {
    pub welcome_active: bool,
    pub is_fullscreen: bool,
    pub has_document: bool,
    pub has_layers: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Aksi dari interaksi Bar Gabungan Aksi Cepat, Tab Dokumen, Tombol Tema, & Search Pill.
#[derive(Debug, Clone)]
pub enum TabBarEvent {
    None,
    ToggleWelcome,
    SwitchTo(usize),
    CloseTab(usize),
    NewTab,
    OpenProject,
    SaveProject,
    DocumentSettings,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    AutoLayout,
    ExportPdf,
    PrintPreview,
    /// Klik tombol Tema Gelap/Terang beserta koordinat pusat tombol (titik awal animasi kelupas).
    ToggleTheme {
        origin: Pos2,
    },
    /// Klik tombol Layar Penuh / Keluar Layar Penuh (`F11`).
    ToggleFullscreen,
    /// Aksi yang dipilih pengguna dari Search Pill.
    SearchAction(PanelEvent),
}

/// Helper tombol ikon cepat yang bersih, seragam, dan berwarna aksen semantik.
fn quick_icon_btn(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    tooltip: String,
    enabled: bool,
) -> bool {
    let color = if enabled {
        tint
    } else {
        theme::icon_disabled()
    };
    let resp = ui
        .add_enabled(
            enabled,
            egui::Button::new(RichText::new(icon).size(20.0).color(color))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                .min_size(Vec2::splat(29.0)),
        )
        .on_hover_text(&tooltip)
        .on_disabled_hover_text(&tooltip);
    enabled && resp.clicked()
}

/// Merender bar toolbar utama di bawah Menu Bar:
/// kiri = ikon aksi cepat, pojok kanan = Tombol Fullscreen (F11) + Tombol Tema + Search Pill.
pub fn show_top_toolbar(
    ui: &mut egui::Ui,
    quick: QuickBarState,
    search_box: &mut GlobalSearchBox,
    search_ctx: SearchContext,
    last_theme_btn_center: &mut Pos2,
) -> TabBarEvent {
    let mut event = TabBarEvent::None;
    let p = theme::palette();

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;

        // =====================================================================
        // 1. IKON AKSI CEPAT (KIRI)
        // =====================================================================
        let home_bg = if quick.welcome_active {
            p.accent_amber_fill
        } else {
            Color32::TRANSPARENT
        };
        let home_stroke = if quick.welcome_active {
            Stroke::new(1.0, p.accent_amber_border)
        } else {
            Stroke::NONE
        };
        let home_col = if quick.welcome_active {
            p.accent_amber
        } else {
            p.text_secondary
        };
        if ui
            .add(
                egui::Button::new(RichText::new(icons::HOUSE).size(20.0).color(home_col))
                    .fill(home_bg)
                    .stroke(home_stroke)
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                    .min_size(Vec2::splat(29.0)),
            )
            .on_hover_text(tr("tabbar.home_tip"))
            .clicked()
        {
            event = TabBarEvent::ToggleWelcome;
        }

        ui.add_space(2.0);
        ui.separator();
        ui.add_space(2.0);

        if quick_icon_btn(
            ui,
            icons::FILE_PLUS,
            p.text_primary,
            format!(
                "{} ({})",
                tr("tabbar.new_tip"),
                ShortcutAction::NewDocument.label()
            ),
            true,
        ) {
            event = TabBarEvent::NewTab;
        }
        if quick_icon_btn(
            ui,
            icons::FOLDER_OPEN,
            p.icon_amber,
            format!(
                "{} ({})",
                tr("tabbar.open_tip"),
                ShortcutAction::OpenProject.label()
            ),
            true,
        ) {
            event = TabBarEvent::OpenProject;
        }
        if quick_icon_btn(
            ui,
            icons::FLOPPY_DISK,
            p.icon_sky,
            format!(
                "{} ({})",
                tr("tabbar.save_tip"),
                ShortcutAction::SaveProject.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::SaveProject;
        }
        if quick_icon_btn(
            ui,
            icons::SLIDERS_HORIZONTAL,
            p.icon_cyan,
            tr("tabbar.paper_tip"),
            quick.has_document,
        ) {
            event = TabBarEvent::DocumentSettings;
        }

        ui.add_space(2.0);
        ui.separator();
        ui.add_space(2.0);

        if quick_icon_btn(
            ui,
            icons::ARROW_COUNTER_CLOCKWISE,
            p.icon_amber,
            format!(
                "{} ({})",
                tr("tabbar.undo_tip"),
                ShortcutAction::Undo.label()
            ),
            quick.can_undo,
        ) {
            event = TabBarEvent::Undo;
        }
        if quick_icon_btn(
            ui,
            icons::ARROW_CLOCKWISE,
            p.icon_emerald,
            format!(
                "{} ({})",
                tr("tabbar.redo_tip"),
                ShortcutAction::Redo.label()
            ),
            quick.can_redo,
        ) {
            event = TabBarEvent::Redo;
        }

        ui.add_space(2.0);
        ui.separator();
        ui.add_space(2.0);

        if quick_icon_btn(
            ui,
            icons::MAGNIFYING_GLASS_PLUS,
            p.icon_sky,
            format!(
                "{} ({})",
                tr("tabbar.zoom_in_tip"),
                ShortcutAction::ZoomIn.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::ZoomIn;
        }
        if quick_icon_btn(
            ui,
            icons::MAGNIFYING_GLASS_MINUS,
            p.icon_sky,
            format!(
                "{} ({})",
                tr("tabbar.zoom_out_tip"),
                ShortcutAction::ZoomOut.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::ZoomOut;
        }
        if quick_icon_btn(
            ui,
            icons::FRAME_CORNERS,
            p.icon_cyan,
            format!(
                "{} ({})",
                tr("tabbar.zoom_fit_tip"),
                ShortcutAction::ZoomFit.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::ZoomFit;
        }

        // Pemisah vertikal + Dropdown Pengaturan Satuan Global (mm / cm / m)
        ui.add_space(2.0);
        ui.separator();
        ui.add_space(4.0);

        let mut active_unit = current_display_unit();
        let unit_tip = format!(
            "{} ({})",
            tr("unit.tooltip"),
            ShortcutAction::CycleDisplayUnit.label()
        );
        ui.label(
            RichText::new(tr("unit.label"))
                .size(11.5)
                .color(p.text_secondary),
        )
        .on_hover_text(&unit_tip);
        ui.add_space(2.0);
        let prev_unit = active_unit;
        egui::ComboBox::from_id_salt("global_display_unit_combo")
            .width(102.0)
            .selected_text(
                RichText::new(tr(active_unit.i18n_key()))
                    .size(11.5)
                    .color(p.text_primary),
            )
            .show_ui(ui, |ui| {
                for unit in DisplayUnit::ALL {
                    ui.selectable_value(&mut active_unit, unit, tr(unit.i18n_key()));
                }
            })
            .response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&unit_tip);
        if active_unit != prev_unit {
            set_display_unit(active_unit);
        }

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(2.0);

        // Tombol Pil menonjol untuk fitur andalan "Susun Otomatis"
        {
            let enabled = quick.has_layers;
            let (fill, stroke, icon_col, text_col) = if enabled {
                (
                    p.accent_amber_soft,
                    Stroke::new(1.0, p.accent_amber_border),
                    p.accent_amber,
                    p.text_primary,
                )
            } else {
                (
                    p.bg_control,
                    Stroke::new(1.0, p.border_subtle),
                    p.icon_disabled,
                    p.text_muted,
                )
            };
            let pill_resp = ui
                .add_enabled(
                    enabled,
                    egui::Button::new(
                        RichText::new(format!(
                            "{}  {}",
                            icons::GRID_FOUR,
                            tr("tabbar.auto_layout_pill")
                        ))
                        .size(11.5)
                        .strong()
                        .color(text_col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(12))
                    .min_size(Vec2::new(0.0, 24.0)),
                )
                .on_hover_text(format!(
                    "{} ({})",
                    tr("tabbar.auto_layout_tip"),
                    ShortcutAction::AutoLayout.label()
                ));
            let _ = icon_col;
            if enabled {
                let pill_resp = pill_resp.on_hover_cursor(CursorIcon::PointingHand);
                if pill_resp.clicked() {
                    event = TabBarEvent::AutoLayout;
                }
            }
        }
        if quick_icon_btn(
            ui,
            icons::EXPORT,
            p.icon_cyan,
            format!(
                "{} ({})",
                tr("tabbar.export_pdf_tip"),
                ShortcutAction::ExportPdf.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::ExportPdf;
        }
        if quick_icon_btn(
            ui,
            icons::PRINTER,
            p.icon_amber,
            format!(
                "{} ({})",
                tr("tabbar.print_tip"),
                ShortcutAction::Print.label()
            ),
            quick.has_document,
        ) {
            event = TabBarEvent::PrintPreview;
        }

        // =====================================================================
        // 2. POJOK KANAN: TOMBOL FULLSCREEN + TOMBOL TEMA + SEARCH BOX PILL
        // =====================================================================
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            // Paling kanan: Search Box Pill (persis referensi)
            let search_ev = search_box.show(ui, search_ctx);
            if !matches!(search_ev, PanelEvent::None) {
                event = TabBarEvent::SearchAction(search_ev);
            }

            // Tepat di sebelah kiri Search Box: Tombol Tema Gelap ↔ Terang (bulat timbul + Phosphor Fill 16.5px)
            let is_light = theme::is_light_theme();
            let (theme_rect, theme_resp) =
                ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
            *last_theme_btn_center = theme_rect.center();

            let theme_hovered = theme_resp.hovered();
            let theme_pressed = theme_resp.is_pointer_button_down_on();
            let theme_center = draw_raised_circle_button(
                ui.painter(),
                theme_rect.center(),
                13.5,
                is_light,
                false,
                theme_hovered,
                theme_pressed,
            );
            let (theme_glyph, theme_col, tip_key) = if is_light {
                (
                    icons_fill::MOON_STARS,
                    Color32::from_rgb(56, 78, 152),
                    "theme.toggle_to_dark",
                )
            } else {
                (icons_fill::SUN, p.accent_amber, "theme.toggle_to_light")
            };
            ui.painter().text(
                theme_center - Vec2::new(0.0, 0.6),
                Align2::CENTER_CENTER,
                theme_glyph,
                phosphor_fill_font_id(16.5),
                theme_col,
            );

            let theme_resp = theme_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{} ({})",
                    tr(tip_key),
                    ShortcutAction::ToggleTheme.label()
                ));
            if theme_resp.clicked() {
                event = TabBarEvent::ToggleTheme {
                    origin: theme_rect.center(),
                };
            }

            // Tepat di sebelah kiri Tombol Tema: Tombol Fullscreen (F11) bulat timbul + ikon vektor HD
            let (fs_rect, fs_resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
            let fs_hovered = fs_resp.hovered();
            let fs_pressed = fs_resp.is_pointer_button_down_on();
            let fs_center = draw_raised_circle_button(
                ui.painter(),
                fs_rect.center(),
                13.5,
                is_light,
                quick.is_fullscreen,
                fs_hovered,
                fs_pressed,
            );
            let (fs_col, fs_tip_key) = if quick.is_fullscreen {
                (p.accent_amber, "tabbar.fullscreen_exit")
            } else if is_light {
                (Color32::from_rgb(42, 48, 62), "tabbar.fullscreen_enter")
            } else {
                (Color32::from_rgb(232, 232, 232), "tabbar.fullscreen_enter")
            };
            draw_vector_fullscreen_icon(ui.painter(), fs_center, quick.is_fullscreen, fs_col);

            let fs_resp = fs_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{} ({})",
                    tr(fs_tip_key),
                    ShortcutAction::ToggleFullscreen.label()
                ));
            if fs_resp.clicked() {
                event = TabBarEvent::ToggleFullscreen;
            }
        });
    });

    event
}

/// Menggambar tombol bulat sedikit timbul (efek 3D halus: bayangan lembut, gradien permukaan atas-bawah,
/// dan kilau tepi atas) serta mengembalikan titik pusat efektif untuk menggambar ikon vektor di dalamnya.
fn draw_raised_circle_button(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    is_light: bool,
    active: bool,
    hovered: bool,
    pressed: bool,
) -> Pos2 {
    let p = theme::palette();
    let press_shift = if pressed { 0.7 } else { 0.0 };
    let c = Pos2::new(center.x, center.y + press_shift);

    // 1) Bayangan lembut di bawah tombol (memberi kesan sedikit timbul dari bar)
    if !pressed {
        let shadow_alpha_outer = if is_light { 24 } else { 95 };
        let shadow_alpha_inner = if is_light { 34 } else { 135 };
        painter.circle_filled(
            Pos2::new(c.x, c.y + 2.0),
            radius + 0.6,
            Color32::from_black_alpha(shadow_alpha_outer),
        );
        painter.circle_filled(
            Pos2::new(c.x, c.y + 1.1),
            radius,
            Color32::from_black_alpha(shadow_alpha_inner),
        );
    }

    // 2) Gradien vertikal lembut (bagian atas lebih terang, bagian bawah lebih dalam)
    let (top_col, bot_col) = if active {
        if is_light {
            (
                Color32::from_rgb(255, 245, 224),
                Color32::from_rgb(245, 222, 180),
            )
        } else {
            (Color32::from_rgb(84, 62, 28), Color32::from_rgb(52, 37, 15))
        }
    } else if is_light {
        if hovered {
            (
                Color32::from_rgb(252, 253, 255),
                Color32::from_rgb(218, 225, 238),
            )
        } else {
            (
                Color32::from_rgb(246, 248, 252),
                Color32::from_rgb(220, 226, 236),
            )
        }
    } else if hovered {
        (Color32::from_rgb(72, 72, 72), Color32::from_rgb(48, 48, 48))
    } else {
        (Color32::from_rgb(56, 56, 56), Color32::from_rgb(36, 36, 36))
    };

    const SEGS: usize = 32;
    let mut mesh = egui::Mesh::default();
    let mid_col = lerp_color(top_col, bot_col, 0.5);
    let center_idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, mid_col);
    for i in 0..=SEGS {
        let angle = (i as f32 / SEGS as f32) * std::f32::consts::TAU;
        let dx = angle.cos() * radius;
        let dy = angle.sin() * radius;
        let t = ((dy / radius) * 0.5 + 0.5).clamp(0.0, 1.0);
        mesh.colored_vertex(
            Pos2::new(c.x + dx, c.y + dy),
            lerp_color(top_col, bot_col, t),
        );
    }
    for i in 0..SEGS as u32 {
        mesh.add_triangle(center_idx, center_idx + 1 + i, center_idx + 2 + i);
    }
    painter.add(egui::Shape::mesh(mesh));

    // 3) Kilau tepi atas (specular rim highlight) agar terasa timbul & rapi
    let rim_r = radius - 0.9;
    let rim_col = if is_light {
        Color32::from_rgba_unmultiplied(255, 255, 255, 210)
    } else if active {
        Color32::from_rgba_unmultiplied(255, 224, 160, 75)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 68 } else { 44 })
    };
    let mut arc_pts = Vec::with_capacity(17);
    for i in 0..=16 {
        let deg = -160.0 + (i as f32 / 16.0) * 140.0;
        let rad = deg.to_radians();
        arc_pts.push(Pos2::new(c.x + rad.cos() * rim_r, c.y + rad.sin() * rim_r));
    }
    painter.add(egui::Shape::line(arc_pts, Stroke::new(1.0, rim_col)));

    // 4) Garis tepi luar halus (berubah aksen Amber saat hover / aktif)
    let border_stroke = if active || hovered {
        Stroke::new(1.15, p.accent_amber)
    } else if is_light {
        Stroke::new(1.0, Color32::from_rgb(184, 192, 208))
    } else {
        Stroke::new(1.0, Color32::from_rgb(74, 74, 74))
    };
    painter.circle_stroke(c, radius - 0.3, border_stroke);

    c
}

/// Menggambar ikon vektor HD **Fullscreen** (4 siku tajam presisi, tanpa efek buram font).
fn draw_vector_fullscreen_icon(
    painter: &egui::Painter,
    center: Pos2,
    is_fullscreen: bool,
    color: Color32,
) {
    let stroke = Stroke::new(1.5, color);
    let r = 5.2_f32;
    let arm = 3.1_f32;

    if !is_fullscreen {
        // 4 sudut menghadap keluar (masuk layar penuh)
        let corners = [
            // Kiri-atas
            vec![
                Pos2::new(center.x - r, center.y - r + arm),
                Pos2::new(center.x - r, center.y - r),
                Pos2::new(center.x - r + arm, center.y - r),
            ],
            // Kanan-atas
            vec![
                Pos2::new(center.x + r - arm, center.y - r),
                Pos2::new(center.x + r, center.y - r),
                Pos2::new(center.x + r, center.y - r + arm),
            ],
            // Kanan-bawah
            vec![
                Pos2::new(center.x + r, center.y + r - arm),
                Pos2::new(center.x + r, center.y + r),
                Pos2::new(center.x + r - arm, center.y + r),
            ],
            // Kiri-bawah
            vec![
                Pos2::new(center.x - r + arm, center.y + r),
                Pos2::new(center.x - r, center.y + r),
                Pos2::new(center.x - r, center.y + r - arm),
            ],
        ];
        for pts in corners {
            painter.add(egui::Shape::line(pts, stroke));
        }
    } else {
        // 4 sudut menghadap ke dalam (keluar dari layar penuh)
        let inner = 2.0_f32;
        let outer = 5.3_f32;
        let corners = [
            vec![
                Pos2::new(center.x - outer, center.y - inner),
                Pos2::new(center.x - inner, center.y - inner),
                Pos2::new(center.x - inner, center.y - outer),
            ],
            vec![
                Pos2::new(center.x + inner, center.y - outer),
                Pos2::new(center.x + inner, center.y - inner),
                Pos2::new(center.x + outer, center.y - inner),
            ],
            vec![
                Pos2::new(center.x + outer, center.y + inner),
                Pos2::new(center.x + inner, center.y + inner),
                Pos2::new(center.x + inner, center.y + outer),
            ],
            vec![
                Pos2::new(center.x - inner, center.y + outer),
                Pos2::new(center.x - inner, center.y + inner),
                Pos2::new(center.x - outer, center.y + inner),
            ],
        ];
        for pts in corners {
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
}

#[inline]
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix =
        |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8 };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Merender **Strip Tab Dokumen** khusus tepat di atas area Kanvas Tengah (gaya Photoshop:
/// berada di antara panel kiri `TOOLS` dan panel kanan `DOKUMEN & LAYER`), sehingga muat banyak
/// tab sekaligus, bisa di-scroll, dan tombol `+` serta daftar tab `▾` selalu terlihat di kanan.
pub fn show_document_tabs_strip(
    ui: &mut egui::Ui,
    tabs: &[TabHeaderInfo],
    active_index: usize,
    welcome_active: bool,
) -> TabBarEvent {
    let mut event = TabBarEvent::None;
    let p = theme::palette();

    egui::Frame::NONE
        .fill(p.bg_chrome)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .inner_margin(egui::Margin {
            left: 6,
            right: 6,
            top: 3,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_height(26.0);

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                // Sisakan ruang tetap di kanan untuk tombol `+` dan daftar tab `▾`
                let right_reserve = if tabs.len() > 1 { 54.0 } else { 28.0 };
                let scroll_w = (ui.available_width() - right_reserve).max(60.0);

                egui::ScrollArea::horizontal()
                    .id_salt("canvas_document_tabs_scroll")
                    .max_width(scroll_w)
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            for (idx, tab) in tabs.iter().enumerate() {
                                let is_active = !welcome_active && idx == active_index;
                                let fill = if is_active {
                                    p.bg_card_header
                                } else {
                                    p.bg_chrome
                                };
                                let stroke = if is_active {
                                    Stroke::new(1.0, p.border_strong)
                                } else {
                                    Stroke::new(1.0, p.border_subtle)
                                };
                                let text_color = if is_active {
                                    p.text_primary
                                } else {
                                    p.text_secondary
                                };

                                let dirty_suffix = if tab.is_dirty { "*" } else { "" };
                                let label_text = format!("{}{dirty_suffix}", tab.title);

                                let frame_resp = egui::Frame::NONE
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius {
                                        nw: theme::CONTROL_RADIUS,
                                        ne: theme::CONTROL_RADIUS,
                                        sw: 0,
                                        se: 0,
                                    })
                                    .inner_margin(egui::Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;

                                            let title_resp = ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(label_text)
                                                            .size(11.5)
                                                            .color(text_color)
                                                            .strong(),
                                                    )
                                                    .selectable(false)
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_text(&tab.subtitle);

                                            let sub_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(&tab.subtitle)
                                                        .size(10.0)
                                                        .color(p.text_muted),
                                                )
                                                .selectable(false)
                                                .sense(Sense::click()),
                                            );

                                            let tab_clicked =
                                                title_resp.clicked() || sub_resp.clicked();
                                            let tab_middle_clicked = title_resp
                                                .clicked_by(egui::PointerButton::Middle)
                                                || sub_resp.clicked_by(egui::PointerButton::Middle);

                                            if tab_middle_clicked {
                                                event = TabBarEvent::CloseTab(idx);
                                            } else if tab_clicked {
                                                event = TabBarEvent::SwitchTo(idx);
                                            }

                                            let close_btn = ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(13.0)
                                                            .color(p.text_secondary),
                                                    )
                                                    .frame(false)
                                                    .min_size(Vec2::splat(16.0)),
                                                )
                                                .on_hover_text(format!(
                                                    "{} ({})",
                                                    tr("tabbar.close_tab_tip"),
                                                    ShortcutAction::CloseTab.label()
                                                ));
                                            if close_btn.clicked() {
                                                event = TabBarEvent::CloseTab(idx);
                                            }
                                        });
                                    });

                                if is_active {
                                    let r = frame_resp.response.rect;
                                    ui.painter().line_segment(
                                        [
                                            Pos2::new(r.min.x + 2.0, r.max.y - 0.5),
                                            Pos2::new(r.max.x - 2.0, r.max.y - 0.5),
                                        ],
                                        Stroke::new(3.0, p.accent_amber),
                                    );
                                }
                            }
                        });
                    });

                // Sisi kanan strip tab: tombol `+` (selalu kelihatan) + dropdown daftar semua tab `▾`
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;

                    if tabs.len() > 1 {
                        ui.menu_button(
                            RichText::new(icons::CARET_DOWN)
                                .size(12.0)
                                .color(p.text_secondary),
                            |ui| {
                                ui.set_min_width(190.0);
                                for (idx, tab) in tabs.iter().enumerate() {
                                    let selected = !welcome_active && idx == active_index;
                                    let dirty = if tab.is_dirty { "*" } else { "" };
                                    if ui
                                        .selectable_label(
                                            selected,
                                            format!(
                                                "{}  {}{dirty}  ({})",
                                                icons::FILE_IMAGE,
                                                tab.title,
                                                tab.subtitle
                                            ),
                                        )
                                        .clicked()
                                    {
                                        event = TabBarEvent::SwitchTo(idx);
                                        ui.close();
                                    }
                                }
                            },
                        );
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(icons::PLUS)
                                    .size(13.0)
                                    .color(p.text_secondary),
                            )
                            .fill(p.bg_control)
                            .stroke(Stroke::new(1.0, p.border_subtle))
                            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                            .min_size(Vec2::splat(22.0)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!(
                            "{} ({})",
                            tr("tabbar.new_tab_tip"),
                            ShortcutAction::NewDocument.label()
                        ))
                        .clicked()
                    {
                        event = TabBarEvent::NewTab;
                    }
                });
            });
        });

    event
}
