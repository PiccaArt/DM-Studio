//! Dialog modal "Pembaruan DM Studio" (Check for Updates & Auto-Install).
//! Menggunakan seluruh palet warna dari `theme::palette()` agar serasi di tema Gelap & Terang.

use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, RichText, Stroke, Vec2};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::updater::{
    CURRENT_VERSION, DownloadedUpdate, InstallMode, RELEASES_PAGE_URL, ReleaseInfo,
    UpdatePackageKind, format_bytes,
};
use crate::ui::shortcuts::{ShortcutAction, detect_modal_action};
use crate::ui::theme;

/// Status tampilan dialog pembaruan.
#[derive(Debug, Clone, Default)]
pub enum UpdateDialogState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        current_version: String,
        latest_version: String,
    },
    Available {
        current_version: String,
        release: Box<ReleaseInfo>,
    },
    Downloading {
        release: Box<ReleaseInfo>,
    },
    ReadyToInstall {
        release: Box<ReleaseInfo>,
        downloaded: DownloadedUpdate,
    },
    Error(String),
}

/// Aksi yang diminta pengguna dari dialog pembaruan menuju `DmStudioApp`.
#[derive(Debug, Clone)]
pub enum UpdateDialogAction {
    None,
    CheckNow,
    StartDownload(Box<ReleaseInfo>),
    CancelDownload,
    InstallAndRestart(DownloadedUpdate),
    OpenUrl(String),
    SetAutoCheck(bool),
}

/// State dialog modal pembaruan aplikasi.
#[derive(Debug, Default)]
pub struct UpdateDialog {
    pub open: bool,
    pub state: UpdateDialogState,
}

impl UpdateDialog {
    /// Membuka dialog pembaruan (jika masih Idle / Error / UpToDate, pemanggil dapat langsung memicu cek).
    pub fn show_dialog(&mut self) {
        self.open = true;
    }

    /// Mengembalikan nomor versi terbaru bila sudah terdeteksi pembaruan tersedia (untuk badge status bar).
    #[must_use]
    pub fn available_version_label(&self) -> Option<String> {
        match &self.state {
            UpdateDialogState::Available { release, .. }
            | UpdateDialogState::Downloading { release }
            | UpdateDialogState::ReadyToInstall { release, .. } => {
                Some(format!("v{}", release.clean_version()))
            }
            _ => None,
        }
    }

    /// Merender dialog pembaruan jika sedang terbuka.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        install_mode: InstallMode,
        download_progress: (u64, u64),
        auto_check_enabled: bool,
        has_unsaved_docs: bool,
    ) -> UpdateDialogAction {
        if !self.open {
            return UpdateDialogAction::None;
        }

        let mut action = UpdateDialogAction::None;
        let is_busy_downloading = matches!(self.state, UpdateDialogState::Downloading { .. });
        let is_busy_checking = matches!(self.state, UpdateDialogState::Checking);
        if is_busy_checking || is_busy_downloading {
            ctx.request_repaint();
        }

        let modal_action = detect_modal_action(ctx);
        let mut close_requested =
            !is_busy_downloading && matches!(modal_action, Some(ShortcutAction::Cancel));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("update_dialog_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(145));
            });

        let mut window_open = true;
        let dialog_title = format!("{}  {}", icons::ARROWS_CLOCKWISE, tr("update.window_title"));
        let p = theme::palette();

        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("dm_studio_update_dialog_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([492.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, !is_busy_downloading) {
                    window_open = false;
                }

                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;

                    match self.state.clone() {
                        UpdateDialogState::Idle | UpdateDialogState::Checking => {
                            egui::Frame::NONE
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(16.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        ui.spinner();
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(tr("update.checking"))
                                                    .size(13.0)
                                                    .strong()
                                                    .color(p.text_primary),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}: v{CURRENT_VERSION}",
                                                    tr("update.version_arrow")
                                                ))
                                                .small()
                                                .color(p.text_muted),
                                            );
                                        });
                                    });
                                });
                        }
                        UpdateDialogState::UpToDate {
                            current_version,
                            latest_version,
                        } => {
                            egui::Frame::NONE
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(16.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        ui.label(
                                            RichText::new(icons::CHECK_CIRCLE)
                                                .size(26.0)
                                                .color(p.icon_emerald),
                                        );
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(tr("update.up_to_date"))
                                                        .size(14.0)
                                                        .strong()
                                                        .color(p.text_primary),
                                                );
                                                theme::draw_tool_badge(
                                                    ui,
                                                    &format!("v{current_version}"),
                                                );
                                            });
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(tr("update.up_to_date_desc"))
                                                    .size(12.0)
                                                    .color(p.text_secondary),
                                            );
                                            if !latest_version.is_empty()
                                                && latest_version != current_version
                                            {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "GitHub Releases: v{latest_version}"
                                                    ))
                                                    .small()
                                                    .color(p.text_muted),
                                                );
                                            }
                                        });
                                    });
                                });
                        }
                        UpdateDialogState::Available {
                            current_version,
                            release,
                        } => {
                            let new_ver = release.clean_version();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(
                                    RichText::new(icons::ARROW_CIRCLE_DOWN)
                                        .size(24.0)
                                        .color(p.accent_amber),
                                );
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(tr("update.available_title"))
                                            .size(14.5)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        theme::draw_tool_badge(ui, &format!("v{current_version}"));
                                        ui.label(RichText::new("→").strong().color(p.text_muted));
                                        theme::draw_tool_badge(ui, &format!("v{new_ver}"));
                                        if let Some((asset, _)) =
                                            release.select_best_asset(install_mode)
                                            && asset.size > 0
                                        {
                                            ui.label(
                                                RichText::new(format!(
                                                    "({})",
                                                    format_bytes(asset.size)
                                                ))
                                                .small()
                                                .color(p.text_muted),
                                            );
                                        }
                                    });
                                });
                            });

                            // Keterangan jenis paket yang otomatis dipilih
                            if let Some((_, kind)) = release.select_best_asset(install_mode) {
                                let pkg_desc = match kind {
                                    UpdatePackageKind::InstallerExe => {
                                        tr("update.package_installer")
                                    }
                                    UpdatePackageKind::PortableZip => tr("update.package_portable"),
                                };
                                ui.label(
                                    RichText::new(format!("{}  {pkg_desc}", icons::PACKAGE))
                                        .small()
                                        .color(p.text_secondary),
                                );
                            }

                            if install_mode == InstallMode::DevBuild {
                                notice_box(ui, icons::INFO, &tr("update.dev_mode_notice"), false);
                            }

                            // Catatan Rilis dari GitHub
                            release_notes_box(ui, &release);
                        }
                        UpdateDialogState::Downloading { release } => {
                            let new_ver = release.clean_version();
                            let (done, total) = download_progress;
                            let frac = if total > 0 {
                                (done as f32 / total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };

                            egui::Frame::NONE
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new(format!(
                                                "{} v{new_ver}",
                                                tr("update.downloading")
                                            ))
                                            .size(13.0)
                                            .strong()
                                            .color(p.text_primary),
                                        );
                                    });

                                    let mut bar = egui::ProgressBar::new(frac)
                                        .desired_height(16.0)
                                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                                        .fill(p.accent_amber);
                                    if total > 0 {
                                        bar = bar.text(format!(
                                            "{} / {} ({:.0}%)",
                                            format_bytes(done),
                                            format_bytes(total),
                                            frac * 100.0
                                        ));
                                    } else {
                                        bar = bar.text(format_bytes(done)).animate(true);
                                    }
                                    ui.add(bar);
                                });

                            release_notes_box(ui, &release);
                        }
                        UpdateDialogState::ReadyToInstall { release, .. } => {
                            let new_ver = release.clean_version();
                            egui::Frame::NONE
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        ui.label(
                                            RichText::new(icons::CHECK_CIRCLE)
                                                .size(26.0)
                                                .color(p.icon_emerald),
                                        );
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(tr("update.ready_title"))
                                                        .size(14.0)
                                                        .strong()
                                                        .color(p.text_primary),
                                                );
                                                theme::draw_tool_badge(ui, &format!("v{new_ver}"));
                                            });
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(tr("update.ready_desc"))
                                                    .size(12.0)
                                                    .color(p.text_secondary),
                                            );
                                        });
                                    });
                                });

                            if has_unsaved_docs {
                                notice_box(ui, icons::WARNING, &tr("update.unsaved_warning"), true);
                            }
                            if install_mode == InstallMode::DevBuild {
                                notice_box(ui, icons::INFO, &tr("update.dev_mode_notice"), false);
                            }
                        }
                        UpdateDialogState::Error(err_msg) => {
                            egui::Frame::NONE
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        ui.label(
                                            RichText::new(icons::WARNING_CIRCLE)
                                                .size(24.0)
                                                .color(p.icon_coral),
                                        );
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(tr("update.error_title"))
                                                    .size(13.5)
                                                    .strong()
                                                    .color(p.text_primary),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(err_msg)
                                                    .size(12.0)
                                                    .color(p.text_secondary),
                                            );
                                        });
                                    });
                                });
                        }
                    }

                    // Opsi periksa pembaruan otomatis saat dibuka
                    let mut auto_chk = auto_check_enabled;
                    if ui
                        .checkbox(
                            &mut auto_chk,
                            RichText::new(tr("update.auto_check_label"))
                                .size(11.5)
                                .color(p.text_secondary),
                        )
                        .changed()
                    {
                        action = UpdateDialogAction::SetAutoCheck(auto_chk);
                    }

                    ui.separator();

                    // Baris tombol footer yang seragam tingginya (`theme::DIALOG_BTN_HEIGHT`)
                    ui.horizontal(|ui| {
                        let github_url = match &self.state {
                            UpdateDialogState::Available { release, .. }
                            | UpdateDialogState::Downloading { release }
                            | UpdateDialogState::ReadyToInstall { release, .. }
                                if !release.html_url.is_empty() =>
                            {
                                release.html_url.clone()
                            }
                            _ => RELEASES_PAGE_URL.to_owned(),
                        };

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!(
                                        "{}  {}",
                                        icons::ARROW_SQUARE_OUT,
                                        tr("update.btn.open_github")
                                    ))
                                    .size(12.0),
                                )
                                .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT))
                                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            action = UpdateDialogAction::OpenUrl(github_url);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;

                            match self.state.clone() {
                                UpdateDialogState::Available { release, .. } => {
                                    let has_asset =
                                        release.select_best_asset(install_mode).is_some();
                                    if ui
                                        .add_enabled(
                                            has_asset,
                                            theme::confirm_button(format!(
                                                "{}  {}",
                                                icons::DOWNLOAD_SIMPLE,
                                                tr("update.btn.download")
                                            )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = UpdateDialogAction::StartDownload(release);
                                    }

                                    if ui
                                        .add(
                                            egui::Button::new(tr("update.btn.later"))
                                                .min_size(Vec2::new(74.0, theme::DIALOG_BTN_HEIGHT))
                                                .corner_radius(CornerRadius::same(
                                                    theme::CONTROL_RADIUS,
                                                )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        close_requested = true;
                                    }
                                }
                                UpdateDialogState::Downloading { .. } => {
                                    if ui
                                        .add(
                                            egui::Button::new(format!(
                                                "{}  {}",
                                                icons::X,
                                                tr("update.btn.cancel_download")
                                            ))
                                            .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT))
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = UpdateDialogAction::CancelDownload;
                                    }
                                }
                                UpdateDialogState::ReadyToInstall { downloaded, .. } => {
                                    let can_install = install_mode != InstallMode::DevBuild;
                                    if ui
                                        .add_enabled(
                                            can_install,
                                            theme::confirm_button(format!(
                                                "{}  {}",
                                                icons::ARROW_CLOCKWISE,
                                                tr("update.btn.install_restart")
                                            )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = UpdateDialogAction::InstallAndRestart(downloaded);
                                    }

                                    if ui
                                        .add(
                                            egui::Button::new(tr("update.btn.later"))
                                                .min_size(Vec2::new(74.0, theme::DIALOG_BTN_HEIGHT))
                                                .corner_radius(CornerRadius::same(
                                                    theme::CONTROL_RADIUS,
                                                )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        close_requested = true;
                                    }
                                }
                                UpdateDialogState::Checking => {
                                    if ui
                                        .add(
                                            egui::Button::new(tr("common.close"))
                                                .min_size(Vec2::new(74.0, theme::DIALOG_BTN_HEIGHT))
                                                .corner_radius(CornerRadius::same(
                                                    theme::CONTROL_RADIUS,
                                                )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        close_requested = true;
                                    }
                                }
                                UpdateDialogState::Idle
                                | UpdateDialogState::UpToDate { .. }
                                | UpdateDialogState::Error(_) => {
                                    if ui
                                        .add(theme::confirm_button(format!(
                                            "{}  {}",
                                            icons::CHECK,
                                            tr("common.ok")
                                        )))
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        close_requested = true;
                                    }

                                    if ui
                                        .add(
                                            egui::Button::new(format!(
                                                "{}  {}",
                                                icons::ARROWS_CLOCKWISE,
                                                tr("update.btn.check_again")
                                            ))
                                            .min_size(Vec2::new(0.0, theme::DIALOG_BTN_HEIGHT))
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            )),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = UpdateDialogAction::CheckNow;
                                    }
                                }
                            }
                        });
                    });
                });
            });

        if !window_open || close_requested {
            self.open = false;
        }

        action
    }
}

fn release_notes_box(ui: &mut egui::Ui, release: &ReleaseInfo) {
    let p = theme::palette();
    ui.label(
        RichText::new(tr("update.release_notes"))
            .size(11.5)
            .strong()
            .color(p.text_secondary),
    );
    egui::Frame::NONE
        .fill(p.bg_input)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("update_release_notes_scroll")
                .max_height(150.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let notes = if release.body.trim().is_empty() {
                        tr("update.no_notes")
                    } else {
                        release.body.trim().to_owned()
                    };
                    ui.add(
                        egui::Label::new(RichText::new(notes).size(11.5).color(p.text_primary))
                            .wrap(),
                    );
                });
        });
}

fn notice_box(ui: &mut egui::Ui, icon: &str, text: &str, is_warning: bool) {
    let p = theme::palette();
    let accent = if is_warning { p.icon_coral } else { p.icon_sky };
    egui::Frame::NONE
        .fill(p.bg_layer_row)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icon).size(14.0).color(accent));
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).color(p.text_secondary)).wrap(),
                );
            });
        });
}
