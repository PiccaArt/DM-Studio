//! Dialog modal "Tentang DM Studio" (v5.0.6) beserta informasi pengembang,
//! hak cipta, teknologi, dan lisensi ikon.

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, Stroke, TextureHandle, Vec2};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::updater::CURRENT_VERSION;
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// State dialog Tentang DM Studio.
#[derive(Debug, Default)]
pub struct AboutDialog {
    pub open: bool,
}

impl AboutDialog {
    /// Membuka dialog Tentang DM Studio.
    pub fn show_dialog(&mut self) {
        self.open = true;
    }

    /// Merender dialog Tentang DM Studio jika sedang terbuka.
    /// Mengembalikan `true` jika pengguna menekan tombol "Periksa Pembaruan".
    pub fn show(&mut self, ctx: &egui::Context, app_logo: Option<&TextureHandle>) -> bool {
        if !self.open {
            return false;
        }
        let mut check_updates_clicked = false;
        let version_badge = format!("v{CURRENT_VERSION}");

        let modal_action = detect_modal_action(ctx);
        let mut close_requested = matches!(
            modal_action,
            Some(ShortcutAction::Confirm | ShortcutAction::Cancel)
        );

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("about_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(145));
            });

        let mut window_open = true;
        let dialog_title = format!("{}  {}", icons::INFO, tr("about.window_title"));
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("about_dm_studio_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([456.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    window_open = false;
                }
                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;

                    // Header Logo + Nama Aplikasi + Badge Versi
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        if let Some(logo) = app_logo {
                            ui.add(
                                egui::Image::new((logo.id(), Vec2::splat(68.0)))
                                    .corner_radius(CornerRadius::same(12)),
                            );
                        }
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("DM Studio")
                                        .size(20.0)
                                        .strong()
                                        .color(theme::text_primary()),
                                );
                                theme::draw_tool_badge(ui, &version_badge);
                            });
                            ui.label(
                                RichText::new(tr("about.subtitle"))
                                    .size(12.5)
                                    .color(theme::text_secondary()),
                            );
                            ui.label(
                                RichText::new(tr("about.tagline"))
                                    .small()
                                    .color(theme::text_muted()),
                            );
                        });
                    });

                    ui.separator();

                    // Kartu detail informasi pengembang, copyright, dan bahasa
                    egui::Frame::NONE
                        .fill(theme::bg_input())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            egui::Grid::new("about_info_grid")
                                .num_columns(2)
                                .spacing([14.0, 8.0])
                                .show(ui, |ui| {
                                    info_row(ui, &tr("about.version"), &version_badge);
                                    info_row(
                                        ui,
                                        &tr("about.developer"),
                                        "PT. Diamond Inti Solusindo\nSemarang, Jawa Tengah",
                                    );
                                    info_row(
                                        ui,
                                        &tr("about.copyright"),
                                        "© 2025 - 2026 PT. Diamond Inti Solusindo",
                                    );
                                    info_row(
                                        ui,
                                        &tr("about.language"),
                                        "Rust Native + Antigravity IDE Colab",
                                    );
                                });
                        });

                    // Catatan lisensi komponen ikon (sesuai aturan proyek)
                    ui.label(
                        RichText::new(tr("about.license"))
                            .small()
                            .color(theme::text_muted()),
                    );

                    ui.add_space(2.0);
                    ui.separator();
                    ui.add_space(2.0);

                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(format!(
                                    "{}  {}",
                                    icons::ARROWS_CLOCKWISE,
                                    tr("about.check_updates")
                                ))
                                .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT))
                                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            check_updates_clicked = true;
                            close_requested = true;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(theme::confirm_button(format!(
                                    "{}  {} ({})",
                                    icons::CHECK,
                                    tr("common.ok"),
                                    ShortcutAction::Confirm.label()
                                )))
                                .clicked()
                            {
                                close_requested = true;
                            }
                        });
                    });
                });
            });

        if !window_open || close_requested {
            self.open = false;
        }
        check_updates_clicked
    }
}

fn info_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).strong().color(theme::text_secondary()));
    ui.label(RichText::new(value).color(theme::text_primary()));
    ui.end_row();
}
