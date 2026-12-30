//! Kotak Pencarian Global bergaya **Pill Rounded modern** (kapsul bulat penuh dengan
//! tombol kaca pembesar bulat putih bersih di sisi kanan, sesuai referensi desain).
//! Mencari seluruh fitur DM Studio: alat, menu, objek, halaman, tampilan, tema, bahasa,
//! panduan, hingga Tentang DM Studio (`About`).

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Key, Layout, Pos2, RichText,
    Sense, Stroke, Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::i18n::{Language, tr};
use crate::core::layout::LayerAlignment;
use crate::ui::panels::PanelEvent;
use crate::ui::shortcuts::ShortcutAction;
use crate::ui::theme;
use crate::ui::toolbar::Tool;
use crate::ui::welcome_screen::WelcomeTab;

/// Konteks keadaan aplikasi untuk menentukan perintah mana yang aktif saat pencarian.
#[derive(Debug, Clone, Copy)]
pub struct SearchContext {
    pub has_doc: bool,
    pub has_selection: bool,
    pub single_unlocked_image: bool,
    pub single_unlocked_placeholder: bool,
    pub single_unlocked_text: bool,
    pub any_unlocked_selected: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_layers: bool,
    pub primary_layer_id: Option<crate::core::document::LayerId>,
    pub default_text_color: [u8; 4],
}

/// Satu entri fitur/perintah yang dapat dicari lewat Search Box.
#[derive(Clone)]
pub struct SearchEntry {
    pub title: String,
    pub category: String,
    pub aliases: &'static str,
    pub icon: &'static str,
    pub tint: Color32,
    pub shortcut: Option<&'static str>,
    pub enabled: bool,
    pub requires_doc: bool,
    pub event: PanelEvent,
}

/// State Kotak Pencarian Global (Pill + Dropdown Hasil).
#[derive(Debug, Default)]
pub struct GlobalSearchBox {
    pub query: String,
    pub open: bool,
    selected_index: usize,
    focus_requested: bool,
}

impl GlobalSearchBox {
    /// Meminta fokus ke kotak pencarian dan membuka dropdown (dipicu pintasan `Ctrl+K`).
    pub fn request_focus(&mut self) {
        self.focus_requested = true;
        self.open = true;
        self.selected_index = 0;
    }

    /// Menutup dropdown pencarian tanpa mengubah kanvas.
    pub fn close(&mut self) {
        self.open = false;
        self.selected_index = 0;
    }

    /// Merender kotak pencarian kapsul (*pill rounded*) sesuai referensi:
    /// badan kapsul gelap/terang bersih, teks input di kiri, dan lingkaran putih dengan
    /// ikon kaca pembesar tegas di kanan.
    pub fn show(&mut self, ui: &mut egui::Ui, ctx_state: SearchContext) -> PanelEvent {
        let mut chosen_event = PanelEvent::None;
        let is_light = theme::is_light_theme();
        let p = theme::palette();

        let pill_w = 232.0;
        let pill_h = 26.0;
        let radius = CornerRadius::same(13);

        let edit_id = ui.scope_id().with("global_search_text_edit");
        let is_focused = ui.ctx().memory(|m| m.has_focus(edit_id));
        if is_focused {
            self.open = true;
        }

        // Badan pill kapsul penuh (abu-abu karbon netral di Dark / abu halus di Light)
        let pill_fill = if is_light {
            if is_focused || self.open {
                Color32::from_rgb(255, 255, 255)
            } else {
                Color32::from_rgb(225, 230, 238)
            }
        } else if is_focused || self.open {
            Color32::from_rgb(48, 48, 48)
        } else {
            Color32::from_rgb(38, 38, 38)
        };
        let pill_stroke = if is_focused || self.open {
            Stroke::new(1.2, p.accent_amber)
        } else if is_light {
            Stroke::new(1.0, p.border_strong)
        } else {
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24))
        };

        let mut search_circle_clicked = false;
        let mut focus_edit_now = false;

        // Pastikan isi pill SELALU mengalir dari kiri ke kanan (tidak ikut terbalik jika parent RTL)
        let frame_resp = egui::Frame::NONE
            .fill(pill_fill)
            .stroke(pill_stroke)
            .corner_radius(radius)
            .inner_margin(egui::Margin {
                left: 11,
                right: 3,
                top: 2,
                bottom: 2,
            })
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(pill_w - 14.0, pill_h - 4.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        // 1. Kotak ketik teks bersih di kiri
                        let right_reserve = if self.query.is_empty() { 24.0 } else { 42.0 };
                        let input_w = (ui.available_width() - right_reserve).max(80.0);
                        let edit_resp = ui.add_sized(
                            Vec2::new(input_w, 18.0),
                            egui::TextEdit::singleline(&mut self.query)
                                .id(edit_id)
                                .frame(egui::Frame::NONE)
                                .font(FontId::proportional(12.0))
                                .text_color(p.text_primary)
                                .hint_text(
                                    RichText::new(tr("search.placeholder"))
                                        .size(11.5)
                                        .color(p.text_muted),
                                ),
                        );

                        if self.focus_requested {
                            edit_resp.request_focus();
                            self.focus_requested = false;
                            self.open = true;
                        }
                        if edit_resp.clicked() || edit_resp.gained_focus() {
                            self.open = true;
                        }
                        if edit_resp.changed() {
                            self.open = true;
                            self.selected_index = 0;
                        }

                        // 2. Tombol hapus cepat `×` (muncul hanya saat ada teks)
                        if !self.query.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(icons::X).size(11.0).color(p.text_secondary),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::splat(16.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                        {
                            self.query.clear();
                            self.selected_index = 0;
                            focus_edit_now = true;
                        }

                        // 3. Lingkaran tombol putih bersih + ikon kaca pembesar gelap (persis referensi!)
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let circle_d = 20.0;
                            let (c_rect, c_resp) =
                                ui.allocate_exact_size(Vec2::splat(circle_d), Sense::click());
                            let hovered = c_resp.hovered();
                            let circle_fill = if is_light {
                                if hovered {
                                    p.accent_amber
                                } else {
                                    Color32::from_rgb(38, 38, 38)
                                }
                            } else if hovered {
                                Color32::from_rgb(255, 246, 224)
                            } else {
                                Color32::WHITE
                            };
                            let icon_col = if is_light {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(30, 30, 30)
                            };

                            let painter = ui.painter();
                            // Bayangan tepi halus di bawah lingkaran putih (seperti referensi)
                            painter.circle_filled(
                                c_rect.center() + Vec2::new(0.0, 0.8),
                                circle_d * 0.5,
                                Color32::from_black_alpha(if is_light { 35 } else { 80 }),
                            );
                            painter.circle_filled(c_rect.center(), circle_d * 0.5, circle_fill);
                            painter.text(
                                c_rect.center(),
                                Align2::CENTER_CENTER,
                                icons::MAGNIFYING_GLASS,
                                FontId::proportional(11.5),
                                icon_col,
                            );

                            let c_resp = c_resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(format!(
                                    "{} ({})",
                                    tr("search.placeholder"),
                                    ShortcutAction::GlobalSearch.label()
                                ));
                            if c_resp.clicked() {
                                search_circle_clicked = true;
                            }
                        });
                    },
                );
            });

        if focus_edit_now {
            ui.ctx().memory_mut(|m| m.request_focus(edit_id));
        }

        let pill_rect = frame_resp.response.rect;

        // Klik lingkaran kaca pembesar: jika dropdown belum terbuka -> fokus & buka;
        // jika sudah terbuka dan ada teks -> langsung jalankan hasil teratas!
        let mut trigger_confirm = false;
        if search_circle_clicked {
            if self.open && !self.query.trim().is_empty() {
                trigger_confirm = true;
            } else {
                self.open = true;
                ui.ctx().memory_mut(|m| m.request_focus(edit_id));
            }
        }

        // Dropdown hasil pencarian
        if self.open {
            let catalog = build_search_catalog(ctx_state);
            let matches = filter_and_rank_entries(&catalog, &self.query);

            if !matches.is_empty() {
                self.selected_index = self.selected_index.min(matches.len() - 1);
            } else {
                self.selected_index = 0;
            }

            let (move_up, move_down, confirm_key, cancel) = ui.ctx().input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, Key::Enter),
                    i.consume_key(egui::Modifiers::NONE, Key::Escape),
                )
            });

            if cancel {
                self.close();
                ui.ctx().memory_mut(|m| m.surrender_focus(edit_id));
                return PanelEvent::None;
            }
            if move_up && !matches.is_empty() {
                self.selected_index = if self.selected_index == 0 {
                    matches.len() - 1
                } else {
                    self.selected_index - 1
                };
            }
            if move_down && !matches.is_empty() {
                self.selected_index = (self.selected_index + 1) % matches.len();
            }
            if (confirm_key || trigger_confirm)
                && let Some(entry) = matches.get(self.selected_index)
                && entry.enabled
            {
                chosen_event = entry.event.clone();
                self.query.clear();
                self.close();
                ui.ctx().memory_mut(|m| m.surrender_focus(edit_id));
                return chosen_event;
            }

            let screen_rect = ui.ctx().content_rect();
            let drop_w = 370.0_f32.min(screen_rect.width() - 16.0);
            let drop_x = (pill_rect.max.x - drop_w)
                .max(screen_rect.min.x + 8.0)
                .min(screen_rect.max.x - drop_w - 8.0);
            let drop_pos = Pos2::new(drop_x, pill_rect.max.y + 6.0);

            let drop_fill = if is_light {
                Color32::from_rgba_unmultiplied(252, 253, 255, 250)
            } else {
                Color32::from_rgba_unmultiplied(22, 24, 30, 250)
            };

            let area_resp = egui::Area::new(egui::Id::unique("global_search_dropdown"))
                .order(egui::Order::Foreground)
                .fixed_pos(drop_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(drop_fill)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(12))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 8],
                            blur: 24,
                            spread: 2,
                            color: Color32::from_black_alpha(if is_light { 48 } else { 165 }),
                        })
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(drop_w - 12.0);

                            if matches.is_empty() {
                                ui.add_space(14.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(tr("search.empty")).color(p.text_secondary),
                                    );
                                });
                                ui.add_space(14.0);
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("global_search_results_scroll")
                                    .max_height(330.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        for (idx, entry) in matches.iter().enumerate() {
                                            let is_sel = idx == self.selected_index;
                                            let row_h = 30.0;
                                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), row_h),
                                                Sense::click(),
                                            );

                                            if row_resp.hovered() {
                                                self.selected_index = idx;
                                            }

                                            let (fill, stroke) = if is_sel && entry.enabled {
                                                (
                                                    p.accent_amber_fill,
                                                    Stroke::new(1.0, p.accent_amber_border),
                                                )
                                            } else if is_sel {
                                                (p.bg_control, Stroke::new(1.0, p.border_subtle))
                                            } else {
                                                (Color32::TRANSPARENT, Stroke::NONE)
                                            };

                                            let painter = ui.painter();
                                            painter.rect_filled(
                                                row_rect,
                                                CornerRadius::same(7),
                                                fill,
                                            );
                                            if stroke != Stroke::NONE {
                                                painter.rect_stroke(
                                                    row_rect,
                                                    CornerRadius::same(7),
                                                    stroke,
                                                    egui::StrokeKind::Inside,
                                                );
                                            }

                                            let icon_col = if entry.enabled {
                                                entry.tint
                                            } else {
                                                p.text_muted
                                            };
                                            let title_col = if entry.enabled {
                                                p.text_primary
                                            } else {
                                                p.text_muted
                                            };

                                            painter.text(
                                                Pos2::new(
                                                    row_rect.min.x + 15.0,
                                                    row_rect.center().y,
                                                ),
                                                Align2::CENTER_CENTER,
                                                entry.icon,
                                                FontId::proportional(14.0),
                                                icon_col,
                                            );

                                            painter.text(
                                                Pos2::new(
                                                    row_rect.min.x + 30.0,
                                                    row_rect.center().y,
                                                ),
                                                Align2::LEFT_CENTER,
                                                &entry.title,
                                                FontId::proportional(12.0),
                                                title_col,
                                            );

                                            let right_tag = if !entry.enabled && entry.requires_doc
                                            {
                                                tr("search.requires_doc")
                                            } else if let Some(sc) = entry.shortcut {
                                                format!("{}  •  {sc}", entry.category)
                                            } else {
                                                entry.category.clone()
                                            };
                                            painter.text(
                                                Pos2::new(
                                                    row_rect.max.x - 10.0,
                                                    row_rect.center().y,
                                                ),
                                                Align2::RIGHT_CENTER,
                                                right_tag,
                                                FontId::proportional(10.0),
                                                if is_sel && entry.enabled {
                                                    p.accent_amber
                                                } else {
                                                    p.text_muted
                                                },
                                            );

                                            if row_resp.clicked() && entry.enabled {
                                                chosen_event = entry.event.clone();
                                                self.query.clear();
                                                self.close();
                                                ui.ctx().memory_mut(|m| m.surrender_focus(edit_id));
                                            }
                                        }
                                    });
                            }

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr("search.hint"))
                                        .size(10.0)
                                        .color(p.text_muted),
                                );
                            });
                        });
                });

            let clicked_outside = ui.ctx().input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|pos| {
                        !pill_rect.expand(2.0).contains(pos)
                            && !area_resp.response.rect.contains(pos)
                    })
            });
            if clicked_outside {
                self.close();
                ui.ctx().memory_mut(|m| m.surrender_focus(edit_id));
            }
        }

        chosen_event
    }
}

/// Menyusun katalog lengkap seluruh fitur, alat, menu, tema, bahasa, dan bantuan di DM Studio.
#[must_use]
pub fn build_search_catalog(ctx: SearchContext) -> Vec<SearchEntry> {
    let p = theme::palette();
    let cat_file = tr("search.cat.file");
    let cat_edit = tr("search.cat.edit");
    let cat_view = tr("search.cat.view");
    let cat_tools = tr("search.cat.tools");
    let cat_object = tr("search.cat.object");
    let cat_photo = tr("search.cat.photo");
    let cat_text = tr("search.cat.text");
    let cat_page = tr("search.cat.page");
    let cat_window = tr("search.cat.window");
    let cat_lang = tr("search.cat.language");
    let cat_help = tr("search.cat.help");

    let mut items = vec![
        // --- FILE & PROYEK ---
        SearchEntry {
            title: tr("menu.file.new"),
            category: cat_file.clone(),
            aliases: "new document dokumen baru kertas buat file a4 a3",
            icon: icons::FILE_PLUS,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::NewDocument.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenNewDocumentDialog,
        },
        SearchEntry {
            title: tr("menu.file.from_template"),
            category: cat_file.clone(),
            aliases: "template pas foto 2x3 3x4 4x6 4r 3r preset siap pakai",
            icon: icons::SQUARES_FOUR,
            tint: p.icon_emerald,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenWelcomeTab(WelcomeTab::Templates),
        },
        SearchEntry {
            title: tr("menu.file.open"),
            category: cat_file.clone(),
            aliases: "open project buka proyek dmps file",
            icon: icons::FOLDER_OPEN,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::OpenProject.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenProject,
        },
        SearchEntry {
            title: tr("menu.file.save"),
            category: cat_file.clone(),
            aliases: "save simpan proyek dmps",
            icon: icons::FLOPPY_DISK,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::SaveProject.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SaveProject,
        },
        SearchEntry {
            title: tr("menu.file.save_as"),
            category: cat_file.clone(),
            aliases: "save as simpan sebagai salinan proyek",
            icon: icons::FLOPPY_DISK_BACK,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::SaveProjectAs.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SaveProjectAs,
        },
        SearchEntry {
            title: tr("menu.file.import"),
            category: cat_file.clone(),
            aliases: "import photo impor foto gambar masukkan file jpg png",
            icon: icons::IMAGES,
            tint: p.icon_emerald,
            shortcut: Some(ShortcutAction::ImportPhotos.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ImportPhotos,
        },
        SearchEntry {
            title: tr("menu.file.export_pdf"),
            category: cat_file.clone(),
            aliases: "export pdf ekspor ukuran asli cetak save pdf",
            icon: icons::EXPORT,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::ExportPdf.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::OpenExportPdfDialog,
        },
        SearchEntry {
            title: tr("menu.file.print"),
            category: cat_file,
            aliases: "print preview pratinjau cetak printer windows kertas",
            icon: icons::PRINTER,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::Print.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::PrintDocument,
        },
        // --- ALAT (TOOLS) ---
        SearchEntry {
            title: tr("menu.tools.move"),
            category: cat_tools.clone(),
            aliases: "move tool alat pindah pilih geser layer select",
            icon: icons::CURSOR,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToolMove.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SelectTool(Tool::Move),
        },
        SearchEntry {
            title: tr("menu.tools.hand"),
            category: cat_tools.clone(),
            aliases: "hand pan geser kanvas tangan",
            icon: icons::HAND_PALM,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToolHand.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SelectTool(Tool::Hand),
        },
        SearchEntry {
            title: tr("menu.tools.crop"),
            category: cat_tools.clone(),
            aliases: "crop potong rasio 2r 3r 4r 5r 10r pas foto",
            icon: icons::CROP,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::ToolCrop.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SelectTool(Tool::Crop),
        },
        SearchEntry {
            title: tr("menu.tools.color"),
            category: cat_tools.clone(),
            aliases: "brightness contrast saturation color warna kecerahan kontras saturasi hitam putih",
            icon: icons::SUN,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToolBrightness.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SelectTool(Tool::Brightness),
        },
        SearchEntry {
            title: tr("menu.tools.text"),
            category: cat_tools.clone(),
            aliases: "text tool alat teks tulisan font ketik",
            icon: icons::TEXT_T,
            tint: p.icon_violet,
            shortcut: Some(ShortcutAction::ToolText.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SelectTool(Tool::Text),
        },
        SearchEntry {
            title: tr("menu.tools.zoom"),
            category: cat_tools.clone(),
            aliases: "zoom perbesar perkecil kaca pembesar",
            icon: icons::MAGNIFYING_GLASS,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ToolZoom.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::SelectTool(Tool::Zoom),
        },
        SearchEntry {
            title: tr("menu.tools.placeholder"),
            category: cat_tools.clone(),
            aliases: "placeholder slot bingkai pas foto template kotak drag drop",
            icon: icons::IMAGE_SQUARE,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::AddPlaceholder.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::OpenPlaceholderDialog,
        },
        SearchEntry {
            title: tr("menu.object.add_polaroid"),
            category: cat_tools.clone(),
            aliases: "polaroid instax mini square wide 2r bingkai frame caption cetak",
            icon: icons::FRAME_CORNERS,
            tint: p.text_primary,
            shortcut: Some(ShortcutAction::AddPolaroid.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::OpenPolaroidAddDialog,
        },
        SearchEntry {
            title: tr("menu.tools.color_picker"),
            category: cat_tools.clone(),
            aliases: "color picker pilih warna spectrum harmonies variations palettes rgb hsv cmyk hex",
            icon: icons::PALETTE,
            tint: p.icon_violet,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenTextColorPicker(ctx.default_text_color),
        },
        // --- HALAMAN & SUSUN OTOMATIS ---
        SearchEntry {
            title: tr("menu.page.settings"),
            category: cat_page.clone(),
            aliases: "paper settings margin dpi ukuran kertas orientasi potret lanskap",
            icon: icons::SLIDERS_HORIZONTAL,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::OpenDocumentSettingsDialog,
        },
        SearchEntry {
            title: tr("menu.page.auto_layout"),
            category: cat_page.clone(),
            aliases: "auto layout grid susun otomatis perbanyak tata rapi pas foto",
            icon: icons::GRID_FOUR,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::AutoLayout.label()),
            enabled: ctx.has_doc && ctx.has_layers,
            requires_doc: true,
            event: PanelEvent::OpenAutoLayoutDialog,
        },
        SearchEntry {
            title: tr("menu.view.cut_marks_show"),
            category: cat_page,
            aliases: "cut marks crop marks garis potong gunting outline",
            icon: icons::SCISSORS,
            tint: p.icon_coral,
            shortcut: Some(ShortcutAction::ToggleCutMarks.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ToggleCutMarks,
        },
        // --- EDIT ---
        SearchEntry {
            title: tr("menu.edit.undo"),
            category: cat_edit.clone(),
            aliases: "undo batal kembali riwayat",
            icon: icons::ARROW_ARC_LEFT,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::Undo.label()),
            enabled: ctx.can_undo,
            requires_doc: true,
            event: PanelEvent::Undo,
        },
        SearchEntry {
            title: tr("menu.edit.redo"),
            category: cat_edit.clone(),
            aliases: "redo ulangi riwayat",
            icon: icons::ARROW_ARC_RIGHT,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::Redo.label()),
            enabled: ctx.can_redo,
            requires_doc: true,
            event: PanelEvent::Redo,
        },
        SearchEntry {
            title: tr("menu.edit.paste"),
            category: cat_edit.clone(),
            aliases: "paste tempel clipboard gambar whatsapp screenshot",
            icon: icons::CLIPBOARD,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::Paste.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::PasteFromClipboard,
        },
        SearchEntry {
            title: tr("menu.edit.duplicate"),
            category: cat_edit.clone(),
            aliases: "duplicate duplikat gandakan salin layer",
            icon: icons::STACK_PLUS,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::DuplicateLayer.label()),
            enabled: ctx.has_selection,
            requires_doc: true,
            event: PanelEvent::DuplicateSelectedLayers,
        },
        SearchEntry {
            title: tr("menu.edit.select_all"),
            category: cat_edit.clone(),
            aliases: "select all pilih semua layer",
            icon: icons::SELECTION_ALL,
            tint: p.text_primary,
            shortcut: Some(ShortcutAction::SelectAll.label()),
            enabled: ctx.has_doc && ctx.has_layers,
            requires_doc: true,
            event: PanelEvent::SelectAllLayers,
        },
        SearchEntry {
            title: tr("menu.edit.delete"),
            category: cat_edit,
            aliases: "delete hapus layer buang",
            icon: icons::TRASH,
            tint: p.icon_coral,
            shortcut: Some(ShortcutAction::DeleteLayer.label()),
            enabled: ctx.has_selection,
            requires_doc: true,
            event: PanelEvent::DeleteSelectedLayers,
        },
        // --- OBJEK & TRANSFORMASI ---
        SearchEntry {
            title: tr("menu.object.rotate_cw"),
            category: cat_object.clone(),
            aliases: "rotate 90 cw putar kanan rotasi",
            icon: icons::ARROW_CLOCKWISE,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::RotateCw90.label()),
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::RotateSelectedLayers(1),
        },
        SearchEntry {
            title: tr("menu.object.rotate_ccw"),
            category: cat_object.clone(),
            aliases: "rotate 90 ccw putar kiri rotasi",
            icon: icons::ARROW_COUNTER_CLOCKWISE,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::RotateCcw90.label()),
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::RotateSelectedLayers(3),
        },
        SearchEntry {
            title: tr("menu.object.rotate_180"),
            category: cat_object.clone(),
            aliases: "rotate 180 putar terbalik rotasi",
            icon: icons::ARROWS_CLOCKWISE,
            tint: p.icon_amber,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::RotateSelectedLayers(2),
        },
        SearchEntry {
            title: tr("menu.object.flip_h"),
            category: cat_object.clone(),
            aliases: "flip horizontal balik cermin mirror",
            icon: icons::FLIP_HORIZONTAL,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::FlipHorizontal.label()),
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::FlipSelectedLayers { horizontal: true },
        },
        SearchEntry {
            title: tr("menu.object.flip_v"),
            category: cat_object.clone(),
            aliases: "flip vertical balik vertikal cermin",
            icon: icons::FLIP_VERTICAL,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::FlipVertical.label()),
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::FlipSelectedLayers { horizontal: false },
        },
        // --- PERATAAN (ALIGNMENT) ---
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::Left.label()
            ),
            category: cat_object.clone(),
            aliases: "align left rata kiri sejajar",
            icon: icons::ALIGN_LEFT,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::Left),
        },
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::CenterHorizontal.label()
            ),
            category: cat_object.clone(),
            aliases: "align center horizontal rata tengah",
            icon: icons::ALIGN_CENTER_HORIZONTAL,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::CenterHorizontal),
        },
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::Right.label()
            ),
            category: cat_object.clone(),
            aliases: "align right rata kanan sejajar",
            icon: icons::ALIGN_RIGHT,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::Right),
        },
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::Top.label()
            ),
            category: cat_object.clone(),
            aliases: "align top rata atas sejajar",
            icon: icons::ALIGN_TOP,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::Top),
        },
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::CenterVertical.label()
            ),
            category: cat_object.clone(),
            aliases: "align middle vertical rata tengah vertikal",
            icon: icons::ALIGN_CENTER_VERTICAL,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::CenterVertical),
        },
        SearchEntry {
            title: format!(
                "{} — {}",
                tr("menu.object.align"),
                LayerAlignment::Bottom.label()
            ),
            category: cat_object.clone(),
            aliases: "align bottom rata bawah sejajar",
            icon: icons::ALIGN_BOTTOM,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::AlignSelectedLayers(LayerAlignment::Bottom),
        },
        // --- TEKS ---
        SearchEntry {
            title: tr("menu.text.add_center"),
            category: cat_text.clone(),
            aliases: "add text tambah teks tulisan baru tengah",
            icon: icons::TEXT_T,
            tint: p.icon_violet,
            shortcut: None,
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::CreateTextAtCenter,
        },
        // --- TAMPILAN & TEMA ---
        SearchEntry {
            title: tr("theme.search_toggle"),
            category: cat_view.clone(),
            aliases: "theme tema dark light gelap terang mode siang malam matahari bulan",
            icon: if theme::is_light_theme() {
                icons::MOON
            } else {
                icons::SUN
            },
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToggleTheme.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::ToggleTheme,
        },
        SearchEntry {
            title: tr("tabbar.fullscreen_enter"),
            category: cat_view.clone(),
            aliases: "fullscreen layar penuh f11 maximize penuh",
            icon: icons::CORNERS_OUT,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ToggleFullscreen.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::ToggleFullscreen,
        },
        SearchEntry {
            title: tr("panel.transformations"),
            category: cat_view.clone(),
            aliases: "transformations transformasi position copies anchor corel gandakan alt+f7",
            icon: icons::ARROWS_OUT,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToggleTransformations.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::ToggleTransformations,
        },
        SearchEntry {
            title: tr("unit.cycle"),
            category: cat_view.clone(),
            aliases: "unit units satuan mm cm m milimeter sentimeter meter penggaris ruler",
            icon: icons::RULER,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::CycleDisplayUnit.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::CycleDisplayUnit,
        },
        SearchEntry {
            title: tr("menu.view.rulers_label"),
            category: cat_view.clone(),
            aliases: "rulers penggaris ctrl+r show hide tampil sembunyi mistar",
            icon: icons::RULER,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ToggleRulers.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ToggleRulers,
        },
        SearchEntry {
            title: tr("menu.view.show_guides"),
            category: cat_view.clone(),
            aliases: "guides guideline garis bantu photoshop corel ctrl+; show hide",
            icon: icons::ALIGN_CENTER_HORIZONTAL,
            tint: p.icon_cyan,
            shortcut: Some(ShortcutAction::ToggleGuides.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ToggleGuides,
        },
        SearchEntry {
            title: tr("menu.view.lock_guides"),
            category: cat_view.clone(),
            aliases: "lock guides kunci guideline garis bantu ctrl+alt+;",
            icon: icons::LOCK_SIMPLE,
            tint: p.icon_amber,
            shortcut: Some(ShortcutAction::ToggleLockGuides.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ToggleLockGuides,
        },
        SearchEntry {
            title: tr("menu.view.clear_guides"),
            category: cat_view.clone(),
            aliases: "clear delete hapus semua guideline garis bantu",
            icon: icons::TRASH,
            tint: p.icon_coral,
            shortcut: None,
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ClearAllGuides,
        },
        SearchEntry {
            title: tr("menu.view.new_guide"),
            category: cat_view.clone(),
            aliases: "new guide guideline baru manual posisi tengah center ctrl+alt+g",
            icon: icons::PLUS_CIRCLE,
            tint: p.icon_emerald,
            shortcut: Some(ShortcutAction::NewGuide.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::OpenNewGuideDialog,
        },
        SearchEntry {
            title: tr("menu.view.zoom_fit"),
            category: cat_view.clone(),
            aliases: "zoom fit pas layar seluruh kertas",
            icon: icons::FRAME_CORNERS,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ZoomFit.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ZoomFit,
        },
        SearchEntry {
            title: tr("menu.view.zoom_actual"),
            category: cat_view,
            aliases: "zoom 100 actual size ukuran asli",
            icon: icons::MAGNIFYING_GLASS,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ZoomActual.label()),
            enabled: ctx.has_doc,
            requires_doc: true,
            event: PanelEvent::ZoomActual,
        },
        // --- JENDELA (WINDOW) ---
        SearchEntry {
            title: tr("menu.window.welcome"),
            category: cat_window.clone(),
            aliases: "welcome screen home beranda mulai recent terbaru",
            icon: icons::HOUSE,
            tint: p.icon_amber,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenWelcomeTab(WelcomeTab::GetStarted),
        },
        SearchEntry {
            title: tr("menu.window.reset_layout"),
            category: cat_window,
            aliases: "reset workspace layout tata letak panel bawaan dock",
            icon: icons::ARROW_COUNTER_CLOCKWISE,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::ResetWorkspace.label()),
            enabled: true,
            requires_doc: false,
            event: PanelEvent::ResetWorkspace,
        },
        // --- BAHASA (LANGUAGE) ---
        SearchEntry {
            title: format!("{} — Indonesia (ID)", tr("common.language")),
            category: cat_lang.clone(),
            aliases: "language bahasa indonesia id",
            icon: icons::GLOBE,
            tint: p.icon_emerald,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SetLanguage(Language::Id),
        },
        SearchEntry {
            title: format!("{} — English (EN)", tr("common.language")),
            category: cat_lang.clone(),
            aliases: "language bahasa english inggris en",
            icon: icons::GLOBE,
            tint: p.icon_sky,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SetLanguage(Language::En),
        },
        SearchEntry {
            title: format!("{} — 한국어 (KR)", tr("common.language")),
            category: cat_lang.clone(),
            aliases: "language bahasa korean korea kr hangul",
            icon: icons::GLOBE,
            tint: p.icon_violet,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SetLanguage(Language::Kr),
        },
        SearchEntry {
            title: format!("{} — 中文 (CHN)", tr("common.language")),
            category: cat_lang,
            aliases: "language bahasa chinese china mandarin chn zh",
            icon: icons::GLOBE,
            tint: p.icon_coral,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::SetLanguage(Language::Chn),
        },
        // --- BANTUAN & ABOUT ---
        SearchEntry {
            title: tr("menu.help.guide"),
            category: cat_help.clone(),
            aliases: "help guide learn panduan pintasan shortcut keyboard bantuan",
            icon: icons::KEYBOARD,
            tint: p.icon_sky,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenWelcomeTab(WelcomeTab::Learn),
        },
        SearchEntry {
            title: tr("menu.help.whats_new"),
            category: cat_help.clone(),
            aliases: "whats new yang baru changelog fitur baru versi",
            icon: icons::SPARKLE,
            tint: p.icon_amber,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenWelcomeTab(WelcomeTab::WhatsNew),
        },
        SearchEntry {
            title: tr("menu.help.about"),
            category: cat_help,
            aliases: "about tentang dm studio info versi version developer diamond inti solusindo",
            icon: icons::INFO,
            tint: p.icon_amber,
            shortcut: None,
            enabled: true,
            requires_doc: false,
            event: PanelEvent::OpenAboutDialog,
        },
    ];

    if let Some(id) = ctx.primary_layer_id {
        items.push(SearchEntry {
            title: tr("menu.object.free_transform"),
            category: cat_object.clone(),
            aliases: "free transform resize ubah ukuran bebas skala",
            icon: icons::ARROWS_OUT,
            tint: p.icon_sky,
            shortcut: Some(ShortcutAction::FreeTransform.label()),
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::StartFreeTransform(id),
        });
        items.push(SearchEntry {
            title: tr("menu.object.center_paper"),
            category: cat_object,
            aliases: "center paper tengah kertas posisi",
            icon: icons::CROSSHAIR,
            tint: p.icon_sky,
            shortcut: None,
            enabled: ctx.any_unlocked_selected,
            requires_doc: true,
            event: PanelEvent::CenterLayerOnPaper(id),
        });
        if ctx.single_unlocked_image {
            items.push(SearchEntry {
                title: tr("menu.photo.crop"),
                category: cat_photo.clone(),
                aliases: "crop potong foto pas foto rasio",
                icon: icons::CROP,
                tint: p.icon_cyan,
                shortcut: Some(ShortcutAction::ToolCrop.label()),
                enabled: true,
                requires_doc: true,
                event: PanelEvent::StartCrop(id),
            });
            items.push(SearchEntry {
                title: tr("menu.photo.color"),
                category: cat_photo,
                aliases: "brightness contrast saturation warna kecerahan kontras",
                icon: icons::SUN,
                tint: p.icon_amber,
                shortcut: Some(ShortcutAction::ToolBrightness.label()),
                enabled: true,
                requires_doc: true,
                event: PanelEvent::StartColorAdjust(id),
            });
        }
        if ctx.single_unlocked_placeholder {
            items.push(SearchEntry {
                title: tr("menu.object.fill_placeholder"),
                category: cat_tools,
                aliases: "fill placeholder isi foto file slot",
                icon: icons::IMAGES,
                tint: p.icon_emerald,
                shortcut: None,
                enabled: true,
                requires_doc: true,
                event: PanelEvent::FillPlaceholderFromFile(id),
            });
        }
        if ctx.single_unlocked_text {
            items.push(SearchEntry {
                title: tr("menu.text.edit"),
                category: cat_text,
                aliases: "edit text ubah teks tulisan",
                icon: icons::PENCIL_SIMPLE,
                tint: p.icon_violet,
                shortcut: None,
                enabled: true,
                requires_doc: true,
                event: PanelEvent::StartEditTextLayer(id),
            });
        }
    }

    items
}

/// Menyaring dan mengurutkan entri katalog berdasarkan kata kunci pencarian (mendukung multi-kata & alias).
#[must_use]
pub fn filter_and_rank_entries(catalog: &[SearchEntry], query: &str) -> Vec<SearchEntry> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        let mut defaults: Vec<SearchEntry> = catalog.to_vec();
        defaults.sort_by_key(|e| (!e.enabled, 0_u8));
        defaults.truncate(14);
        return defaults;
    }

    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut scored: Vec<(i32, usize, SearchEntry)> = Vec::new();

    for (idx, entry) in catalog.iter().enumerate() {
        let title_low = entry.title.to_lowercase();
        let cat_low = entry.category.to_lowercase();
        let alias_low = entry.aliases.to_lowercase();
        let shortcut_low = entry.shortcut.unwrap_or("").to_lowercase();

        let all_match = tokens.iter().all(|tok| {
            title_low.contains(tok)
                || cat_low.contains(tok)
                || alias_low.contains(tok)
                || shortcut_low.contains(tok)
        });
        if !all_match {
            continue;
        }

        let mut score = 0_i32;
        if title_low.starts_with(&trimmed) {
            score += 120;
        } else if title_low.contains(&trimmed) {
            score += 80;
        }
        for tok in &tokens {
            if title_low.starts_with(tok) {
                score += 40;
            } else if title_low.contains(tok) {
                score += 25;
            } else if alias_low.contains(tok) {
                score += 15;
            } else if cat_low.contains(tok) || shortcut_low.contains(tok) {
                score += 10;
            }
        }
        if entry.enabled {
            score += 30;
        }

        scored.push((score, idx, entry.clone()));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(18).map(|(_, _, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_ctx() -> SearchContext {
        SearchContext {
            has_doc: false,
            has_selection: false,
            single_unlocked_image: false,
            single_unlocked_placeholder: false,
            single_unlocked_text: false,
            any_unlocked_selected: false,
            can_undo: false,
            can_redo: false,
            has_layers: false,
            primary_layer_id: None,
            default_text_color: [20, 20, 20, 255],
        }
    }

    #[test]
    fn pencarian_about_dan_tentang_menemukan_dialog_tentang() {
        let catalog = build_search_catalog(empty_ctx());

        let by_en = filter_and_rank_entries(&catalog, "about");
        assert!(
            by_en
                .iter()
                .any(|e| matches!(e.event, PanelEvent::OpenAboutDialog))
        );

        let by_id = filter_and_rank_entries(&catalog, "tentang");
        assert!(
            by_id
                .iter()
                .any(|e| matches!(e.event, PanelEvent::OpenAboutDialog))
        );
    }

    #[test]
    fn pencarian_alat_crop_pdf_dan_tema_akurat() {
        let mut ctx = empty_ctx();
        ctx.has_doc = true;
        let catalog = build_search_catalog(ctx);

        let crops = filter_and_rank_entries(&catalog, "crop");
        assert!(
            crops
                .iter()
                .any(|e| matches!(e.event, PanelEvent::SelectTool(Tool::Crop)))
        );

        let pdfs = filter_and_rank_entries(&catalog, "pdf");
        assert!(
            pdfs.iter()
                .any(|e| matches!(e.event, PanelEvent::OpenExportPdfDialog))
        );

        let themes = filter_and_rank_entries(&catalog, "tema");
        assert!(
            themes
                .iter()
                .any(|e| matches!(e.event, PanelEvent::ToggleTheme))
        );
    }

    #[test]
    fn pencarian_multi_kata_menemukan_rotasi() {
        let mut ctx = empty_ctx();
        ctx.has_doc = true;
        ctx.any_unlocked_selected = true;
        let catalog = build_search_catalog(ctx);

        let res = filter_and_rank_entries(&catalog, "putar 90");
        assert!(
            res.iter()
                .any(|e| matches!(e.event, PanelEvent::RotateSelectedLayers(1)))
        );
        assert!(
            res.iter()
                .any(|e| matches!(e.event, PanelEvent::RotateSelectedLayers(3)))
        );
    }
}
