//! Bar Gabungan Aksi Cepat + Tab Dokumen + Tombol Tema Gelap/Terang + Search Pill
//! tepat di bawah Menu Bar.
//! Sisi kiri: ikon aksi cepat berwarna semantik; tengah: Tab Dokumen beraksen Amber;
//! pojok kanan: Tombol Tema (Matahari/Bulan) tepat di sebelah kiri Search Box kapsul rounded.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, RichText, Sense,
    Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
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

/// Keadaan tombol aksi cepat di sisi kiri Bar Tab.
#[derive(Debug, Clone, Copy)]
pub struct QuickBarState {
    pub welcome_active: bool,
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
            egui::Button::new(RichText::new(icon).size(16.0).color(color))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                .min_size(Vec2::splat(26.0)),
        )
        .on_hover_text(&tooltip)
        .on_disabled_hover_text(&tooltip);
    enabled && resp.clicked()
}

/// Merender bar toolbar utama di bawah Menu Bar:
/// kiri = ikon aksi cepat, tengah = Tab Dokumen, pojok kanan = Tombol Tema + Search Pill.
pub fn show_tab_bar(
    ui: &mut egui::Ui,
    quick: QuickBarState,
    tabs: &[TabHeaderInfo],
    active_index: usize,
    search_box: &mut GlobalSearchBox,
    search_ctx: SearchContext,
    last_theme_btn_center: &mut Pos2,
) -> TabBarEvent {
    let mut event = TabBarEvent::None;
    let p = theme::palette();

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;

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
                egui::Button::new(RichText::new(icons::HOUSE).size(16.0).color(home_col))
                    .fill(home_bg)
                    .stroke(home_stroke)
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                    .min_size(Vec2::splat(26.0)),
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

        ui.add_space(2.0);
        ui.separator();
        ui.add_space(2.0);

        if quick_icon_btn(
            ui,
            icons::GRID_FOUR,
            p.icon_sky,
            format!(
                "{} ({})",
                tr("tabbar.auto_layout_tip"),
                ShortcutAction::AutoLayout.label()
            ),
            quick.has_layers,
        ) {
            event = TabBarEvent::AutoLayout;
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

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        // =====================================================================
        // 2. TAB DOKUMEN (TENGAH, SCROLLABLE — MENYISAKAN RUANG KANAN UNTUK TEMA + SEARCH)
        // =====================================================================
        const RIGHT_CONTROLS_RESERVE: f32 = 274.0;
        let tabs_max_w = (ui.available_width() - RIGHT_CONTROLS_RESERVE).max(48.0);

        egui::ScrollArea::horizontal()
            .id_salt("document_tabs_scroll")
            .max_width(tabs_max_w)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    for (idx, tab) in tabs.iter().enumerate() {
                        let is_active = idx == active_index;
                        let fill = if is_active {
                            p.accent_amber_soft
                        } else {
                            p.bg_card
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
                            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;

                                    if is_active {
                                        let (dot_rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            2.5,
                                            p.accent_amber,
                                        );
                                    }

                                    let title_resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(label_text)
                                                    .size(11.5)
                                                    .color(text_color)
                                                    .strong(),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_text(&tab.subtitle);

                                    let sub_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&tab.subtitle)
                                                .size(10.0)
                                                .color(p.text_muted),
                                        )
                                        .sense(Sense::click()),
                                    );

                                    let tab_clicked = title_resp.clicked() || sub_resp.clicked();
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
                                    Pos2::new(r.min.x + 3.0, r.max.y - 1.0),
                                    Pos2::new(r.max.x - 3.0, r.max.y - 1.0),
                                ],
                                Stroke::new(2.0, p.accent_amber),
                            );
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(icons::PLUS)
                                    .size(13.0)
                                    .color(p.text_secondary),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::splat(22.0)),
                        )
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

        // =====================================================================
        // 3. POJOK KANAN: TOMBOL TEMA GELAP/TERANG + SEARCH BOX PILL ROUNDED
        // =====================================================================
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            // Paling kanan: Search Box Pill (persis referensi)
            let search_ev = search_box.show(ui, search_ctx);
            if !matches!(search_ev, PanelEvent::None) {
                event = TabBarEvent::SearchAction(search_ev);
            }

            // Tepat di sebelah kiri Search Box: Tombol Tema Gelap ↔ Terang (bulat elegan)
            let is_light = theme::is_light_theme();
            let (theme_rect, theme_resp) =
                ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            *last_theme_btn_center = theme_rect.center();

            let hovered = theme_resp.hovered();
            let btn_fill = if is_light {
                if hovered {
                    Color32::from_rgb(218, 224, 236)
                } else {
                    Color32::from_rgb(228, 232, 240)
                }
            } else if hovered {
                Color32::from_rgb(48, 54, 68)
            } else {
                Color32::from_rgb(35, 40, 49)
            };
            let btn_stroke = if hovered {
                Stroke::new(1.2, p.accent_amber)
            } else {
                Stroke::new(1.0, p.border_strong)
            };
            let (theme_icon, icon_col, tip_key) = if is_light {
                (
                    icons::MOON,
                    Color32::from_rgb(56, 78, 148),
                    "theme.toggle_to_dark",
                )
            } else {
                (icons::SUN, p.accent_amber, "theme.toggle_to_light")
            };

            let painter = ui.painter();
            painter.circle_filled(theme_rect.center(), 13.0, btn_fill);
            painter.circle_stroke(theme_rect.center(), 12.5, btn_stroke);
            painter.text(
                theme_rect.center(),
                Align2::CENTER_CENTER,
                theme_icon,
                FontId::proportional(13.5),
                icon_col,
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
        });
    });

    event
}
