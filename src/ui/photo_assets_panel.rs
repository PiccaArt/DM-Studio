//! Panel kanan **Foto & Aset** (*Photos & Assets*).
//! Menampilkan seluruh foto yang sudah diimpor (dari `Ctrl+I`, tempel `Ctrl+V`,
//! drag & drop Explorer, maupun tombol `+ Impor`) sebagai kartu thumbnail siap seret
//! berkali-kali ke Placeholder atau kanvas, lengkap dengan tombol Putar 90°, Qty, dan Auto-Fill.

use std::collections::HashMap;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Mesh, Pos2, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, Vec2, epaint::Vertex,
};
use egui_phosphor::regular as icons;

use crate::core::color::ColorAdjustments;
use crate::core::crop::CropRect;
use crate::core::document::Document;
use crate::core::i18n::tr;
use crate::core::image_asset::ImageAssetId;
use crate::ui::canvas::TextureCacheKey;
use crate::ui::theme;

/// Status aset foto yang sedang diseret dari panel Foto & Aset menuju kanvas / Placeholder.
#[derive(Debug, Clone, Copy)]
pub struct DraggingAsset {
    pub asset_id: ImageAssetId,
    pub rotation_quarter: u8,
    pub start_pos: Pos2,
    /// Menjadi `true` setelah pointer bergerak melewati ambang kecil agar klik biasa tidak ikut menyeret.
    pub active: bool,
}

/// Peristiwa aksi dari Panel Foto & Aset menuju `DmStudioApp`.
#[derive(Debug, Clone)]
pub enum PhotoAssetsEvent {
    None,
    /// Klik tombol `+ Impor` di dalam panel (mendaftarkan foto ke baki tanpa menumpuk kanvas).
    ImportAssets,
    /// Klik tombol `Auto-Fill` untuk mengisi hingga `count` Placeholder kosong dengan foto ini.
    AutoFill {
        asset_id: ImageAssetId,
        rotation_quarter: u8,
        count: usize,
    },
    /// Klik ganda pada kartu thumbnail untuk langsung menambahkan foto sebagai layer di tengah kertas.
    AddAsLayer {
        asset_id: ImageAssetId,
        rotation_quarter: u8,
    },
    /// Klik kartu thumbnail untuk menyorot kartu & memilih seluruh layer di kanvas yang memakai foto ini.
    SelectAsset {
        asset_id: ImageAssetId,
    },
    /// Menghapus foto yang tidak sedang dipakai dari baki aset.
    RemoveAsset {
        asset_id: ImageAssetId,
    },
    /// Membuka editor Crop penuh menempel untuk foto aset ini.
    OpenAssetCrop {
        asset_id: ImageAssetId,
    },
    /// Membuka editor Warna & Efek penuh menempel untuk foto aset ini.
    OpenAssetColor {
        asset_id: ImageAssetId,
    },
    /// Pengguna melepas seretan kartu foto pada posisi layar `drop_pos`.
    DroppedOnCanvas {
        asset_id: ImageAssetId,
        rotation_quarter: u8,
        drop_pos: Pos2,
    },
}

/// State internal Panel Foto & Aset (pencarian, Qty per foto, rotasi pratinjau, dan drag aktif).
#[derive(Debug, Default)]
pub struct PhotoAssetsPanel {
    pub search_query: String,
    pub selected_asset: Option<ImageAssetId>,
    qty_by_asset: HashMap<ImageAssetId, usize>,
    rotation_by_asset: HashMap<ImageAssetId, u8>,
    pub dragging: Option<DraggingAsset>,
    /// Area layar panel terakhir (dipakai agar drag file dari Explorer ke panel langsung masuk ke baki).
    pub last_panel_rect: Option<Rect>,
    /// Area layar seluruh kartu yang tampak pada frame terakhir (untuk lepas highlight saat klik di luar ala Photoshop).
    last_card_rects: Vec<Rect>,
}

impl PhotoAssetsPanel {
    /// Mengembalikan `true` jika pengguna sedang menyeret kartu foto dari panel ini menuju kanvas.
    #[must_use]
    pub fn is_dragging_active(&self) -> bool {
        self.dragging.is_some_and(|d| d.active)
    }

    /// Membatalkan proses seret kartu jika ada (misalnya saat menekan Esc atau ganti tab).
    pub fn cancel_drag(&mut self) {
        self.dragging = None;
        self.selected_asset = None;
    }

    /// Memproses kelanjutan/pelepasan seret global & lepas highlight saat klik di luar kartu (ala Photoshop).
    pub fn poll_global_drag_release(&mut self, ctx: &egui::Context) -> PhotoAssetsEvent {
        let Some(mut drag) = self.dragging else {
            if self.selected_asset.is_some() {
                let clicked_outside = ctx.input(|i| {
                    let any_click = i.pointer.primary_pressed() || i.pointer.secondary_pressed();
                    if !any_click {
                        return false;
                    }
                    let pos = i.pointer.interact_pos().or(i.pointer.latest_pos());
                    pos.is_some_and(|p| !self.last_card_rects.iter().any(|r| r.contains(p)))
                });
                let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
                if clicked_outside || esc_pressed {
                    self.selected_asset = None;
                }
            }
            return PhotoAssetsEvent::None;
        };

        let pointer_pos = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        if esc_pressed {
            self.dragging = None;
            return PhotoAssetsEvent::None;
        }

        if let Some(pos) = pointer_pos
            && !drag.active
            && pos.distance(drag.start_pos) > 5.0
        {
            drag.active = true;
        }

        if primary_down {
            self.dragging = Some(drag);
            if drag.active {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
                ctx.request_repaint();
            }
            PhotoAssetsEvent::None
        } else {
            self.dragging = None;
            if drag.active
                && let Some(drop_pos) = pointer_pos
            {
                PhotoAssetsEvent::DroppedOnCanvas {
                    asset_id: drag.asset_id,
                    rotation_quarter: drag.rotation_quarter,
                    drop_pos,
                }
            } else {
                PhotoAssetsEvent::None
            }
        }
    }

    /// Menggambar bayangan thumbnail melayang (*ghost preview*) mengikuti kursor saat menyeret foto.
    pub fn paint_dragging_ghost(
        &self,
        ctx: &egui::Context,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
        document: Option<&Document>,
    ) {
        let Some(drag) = self.dragging.filter(|d| d.active) else {
            return;
        };
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos())) else {
            return;
        };

        let neutral_key = ColorAdjustments::neutral().cache_key();
        let asset_ref = document.and_then(|d| d.assets.get(&drag.asset_id));
        let (orig_w, orig_h, crop, color_key) =
            asset_ref.map_or((4, 3, CropRect::full(), neutral_key), |a| {
                (
                    a.original_width_px.max(1),
                    a.original_height_px.max(1),
                    a.default_crop.clamped(),
                    a.default_color.cache_key(),
                )
            });
        let tex = textures
            .get(&(drag.asset_id, color_key))
            .or_else(|| textures.get(&(drag.asset_id, neutral_key)));
        let crop_w = (orig_w as f32 * crop.width as f32).max(1.0);
        let crop_h = (orig_h as f32 * crop.height as f32).max(1.0);
        let (eff_w, eff_h) = if drag.rotation_quarter % 2 == 1 {
            (crop_h, crop_w)
        } else {
            (crop_w, crop_h)
        };

        let max_side = 86.0_f32;
        let scale = (max_side / eff_w.max(eff_h)).min(1.0);
        let size = Vec2::new((eff_w * scale).max(38.0), (eff_h * scale).max(38.0));
        let card_rect =
            Rect::from_center_size(pos + Vec2::new(14.0, 14.0), size + Vec2::splat(10.0));
        let img_rect = Rect::from_center_size(card_rect.center(), size);

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::NULL.with("photo_asset_drag_ghost"),
        ));

        // Bayangan lembut
        painter.rect_filled(
            card_rect.translate(Vec2::new(3.0, 5.0)),
            CornerRadius::same(8),
            Color32::from_black_alpha(110),
        );
        // Kartu bingkai foto melayang (mengikuti palet tema aktif)
        painter.rect_filled(
            card_rect,
            CornerRadius::same(theme::CARD_RADIUS),
            theme::bg_card(),
        );
        painter.rect_stroke(
            card_rect,
            CornerRadius::same(theme::CARD_RADIUS),
            Stroke::new(1.5, theme::accent_amber()),
            StrokeKind::Inside,
        );

        if let Some(tex) = tex {
            paint_rotated_texture(
                &painter,
                tex.id(),
                img_rect,
                crop,
                drag.rotation_quarter,
                Color32::from_white_alpha(240),
            );
        }
    }

    /// Merender isi Panel Foto & Aset di dalam kartu docker kanan.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: Option<&Document>,
        textures: &HashMap<TextureCacheKey, TextureHandle>,
    ) -> PhotoAssetsEvent {
        let mut event = PhotoAssetsEvent::None;
        let panel_rect = ui.available_rect_before_wrap();
        self.last_panel_rect = Some(panel_rect);

        let Some(doc) = document else {
            ui.centered_and_justified(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(tr("panel.photo_assets.no_doc"))
                            .size(11.5)
                            .color(theme::text_muted()),
                    )
                    .wrap(),
                );
            });
            return event;
        };

        // --- 1) Baris Atas: Kotak Pencarian ringkas + Tombol "+ Impor" (100% warna tema) ---
        let p = theme::palette();
        let avail_w = ui.available_width().max(150.0);

        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: 4,
                right: 4,
                top: 2,
                bottom: 2,
            })
            .show(ui, |ui| {
                let bar_w = ui.available_width().max(140.0);
                let import_btn_w = 68.0_f32;
                let gap = 6.0_f32;
                // Kotak pencarian ramping & proporsional, tidak mendorong lebar panel
                let search_outer_w = (bar_w - import_btn_w - gap).clamp(68.0, 160.0);
                let search_inner_w = (search_outer_w - 14.0).max(48.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    egui::Frame::NONE
                        .fill(p.bg_input)
                        .stroke(Stroke::new(1.0, p.border_subtle))
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(search_inner_w, 20.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    ui.spacing_mut().interact_size.y = 18.0;

                                    // Ikon kaca pembesar rata tengah presisi
                                    let (icon_rect, _) = ui
                                        .allocate_exact_size(Vec2::new(13.0, 18.0), Sense::hover());
                                    ui.painter().text(
                                        icon_rect.center(),
                                        Align2::CENTER_CENTER,
                                        icons::MAGNIFYING_GLASS,
                                        FontId::proportional(12.0),
                                        p.text_muted,
                                    );

                                    let clear_w = if self.search_query.is_empty() {
                                        0.0
                                    } else {
                                        18.0
                                    };
                                    let edit_w = (search_inner_w - 18.0 - clear_w).max(28.0);
                                    ui.add_sized(
                                        Vec2::new(edit_w, 18.0),
                                        egui::TextEdit::singleline(&mut self.search_query)
                                            .frame(egui::Frame::NONE)
                                            .align(Align2::LEFT_CENTER)
                                            .font(FontId::proportional(11.5))
                                            .text_color(p.text_primary)
                                            .hint_text(
                                                RichText::new(tr("panel.photo_assets.search_hint"))
                                                    .size(11.5)
                                                    .color(p.text_muted),
                                            ),
                                    );

                                    if !self.search_query.is_empty()
                                        && ui
                                            .add_sized(
                                                Vec2::new(14.0, 18.0),
                                                egui::Button::new(
                                                    RichText::new(icons::X)
                                                        .size(10.5)
                                                        .color(p.text_muted),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        self.search_query.clear();
                                    }
                                },
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let import_btn = egui::Button::new(
                            RichText::new(format!(
                                "{} {}",
                                icons::PLUS,
                                tr("panel.photo_assets.import")
                            ))
                            .size(11.0)
                            .strong()
                            .color(p.text_primary),
                        )
                        .fill(p.bg_control)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                        .min_size(Vec2::new(import_btn_w, 24.0));
                        if ui
                            .add(import_btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("panel.photo_assets.import_tip"))
                            .clicked()
                        {
                            event = PhotoAssetsEvent::ImportAssets;
                        }
                    });
                });
            });

        ui.add_space(6.0);

        // Hitung berapa kali tiap aset sedang dipakai di layer dokumen + jumlah slot placeholder kosong
        let mut usage_counts: HashMap<ImageAssetId, usize> = HashMap::new();
        let mut empty_placeholder_count = 0usize;
        for layer in &doc.layers {
            if let Some(aid) = layer.image_asset_id() {
                *usage_counts.entry(aid).or_insert(0) += 1;
            } else if layer.visible && !layer.locked && layer.is_placeholder() {
                empty_placeholder_count += 1;
            }
        }

        // Kumpulkan & urutkan aset (terbaru di atas), lalu saring berdasarkan kata kunci pencarian
        let query_lower = self.search_query.trim().to_ascii_lowercase();
        let mut asset_list: Vec<(ImageAssetId, String, u32, u32)> = doc
            .assets
            .values()
            .map(|a| {
                (
                    a.id,
                    a.display_name(),
                    a.original_width_px.max(1),
                    a.original_height_px.max(1),
                )
            })
            .filter(|(_, name, _, _)| {
                query_lower.is_empty() || name.to_ascii_lowercase().contains(&query_lower)
            })
            .collect();
        asset_list.sort_by_key(|a| std::cmp::Reverse(a.0.0));

        if doc.assets.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width((avail_w - 16.0).max(120.0));
                ui.label(RichText::new(icons::IMAGES).size(24.0).color(p.text_muted));
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(tr("panel.photo_assets.empty"))
                            .size(11.0)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
            });
            return event;
        }

        if asset_list.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width((avail_w - 16.0).max(120.0));
                ui.add(
                    egui::Label::new(
                        RichText::new(tr("panel.photo_assets.no_match"))
                            .size(11.0)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
            });
            return event;
        }

        // Bersihkan pilihan bila aset sudah tidak ada di dokumen aktif
        if let Some(sel_id) = self.selected_asset
            && !doc.assets.contains_key(&sel_id)
        {
            self.selected_asset = None;
        }

        // --- 2) Daftar Kartu Foto (Scrollable, 100% mengikuti palet tema) ---
        let neutral_key = ColorAdjustments::neutral().cache_key();
        // Two-tone yang jelas di Dark maupun Light (karena di LIGHT_PALETTE bg_input ≈ bg_layer_row)
        let thumb_well_bg = if theme::is_light_theme() {
            p.bg_control
        } else {
            p.bg_input
        };
        self.last_card_rects.clear();

        egui::ScrollArea::vertical()
            .id_salt("photo_assets_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                for (asset_id, name, orig_w, orig_h) in asset_list {
                    let qty = *self.qty_by_asset.entry(asset_id).or_insert(1);
                    let rot = *self.rotation_by_asset.entry(asset_id).or_insert(0) % 4;
                    let used_count = usage_counts.get(&asset_id).copied().unwrap_or(0);
                    let is_being_dragged = self
                        .dragging
                        .is_some_and(|d| d.asset_id == asset_id && d.active);
                    let is_selected = self.selected_asset == Some(asset_id);

                    let card_bg = if is_selected || is_being_dragged {
                        p.accent_amber_soft
                    } else {
                        p.bg_layer_row
                    };
                    let card_stroke = if is_selected || is_being_dragged {
                        Stroke::new(1.5, p.accent_amber)
                    } else {
                        Stroke::new(1.0, p.border_subtle)
                    };

                    let card_inner_w = (ui.available_width() - 18.0).max(120.0);
                    let card_frame = egui::Frame::NONE
                        .fill(card_bg)
                        .stroke(card_stroke)
                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(card_inner_w);

                            // Area Thumbnail + Tombol Aksi Pojok Kanan Atas (Putar & Hapus)
                            let thumb_box_h = 104.0;
                            let (well_rect, well_resp) = ui.allocate_exact_size(
                                Vec2::new(card_inner_w, thumb_box_h),
                                Sense::click_and_drag(),
                            );

                            let painter = ui.painter();
                            painter.rect_filled(
                                well_rect,
                                CornerRadius::same(theme::CONTROL_RADIUS),
                                thumb_well_bg,
                            );
                            painter.rect_stroke(
                                well_rect,
                                CornerRadius::same(theme::CONTROL_RADIUS),
                                Stroke::new(1.0, p.border_subtle),
                                StrokeKind::Inside,
                            );

                            // Hitung ukuran pratinjau proporsional di tengah area thumbnail (mengikuti default_crop)
                            let asset_info = doc.assets.get(&asset_id);
                            let default_crop =
                                asset_info.map_or(CropRect::full(), |a| a.default_crop.clamped());
                            let default_color =
                                asset_info.map_or(ColorAdjustments::neutral(), |a| a.default_color);
                            let has_crop = !default_crop.is_full();
                            let has_color = !default_color.is_neutral();
                            let crop_w_px = (orig_w as f32 * default_crop.width as f32).max(1.0);
                            let crop_h_px = (orig_h as f32 * default_crop.height as f32).max(1.0);
                            let (eff_w, eff_h) = if rot % 2 == 1 {
                                (crop_h_px, crop_w_px)
                            } else {
                                (crop_w_px, crop_h_px)
                            };
                            let inner_pad = 6.0;
                            let inner_avail_w = (well_rect.width() - inner_pad * 2.0).max(24.0);
                            let inner_avail_h = (well_rect.height() - inner_pad * 2.0).max(24.0);
                            let scale = (inner_avail_w / eff_w).min(inner_avail_h / eff_h);
                            let draw_size = Vec2::new(eff_w * scale, eff_h * scale);
                            let img_rect = Rect::from_center_size(well_rect.center(), draw_size);

                            let thumb_tex = textures
                                .get(&(asset_id, default_color.cache_key()))
                                .or_else(|| textures.get(&(asset_id, neutral_key)));
                            if let Some(tex) = thumb_tex {
                                paint_rotated_texture(
                                    painter,
                                    tex.id(),
                                    img_rect,
                                    default_crop,
                                    rot,
                                    Color32::WHITE,
                                );
                                painter.rect_stroke(
                                    img_rect,
                                    CornerRadius::same(2),
                                    Stroke::new(1.0, p.border_subtle),
                                    StrokeKind::Inside,
                                );
                            } else {
                                painter.text(
                                    well_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "...",
                                    FontId::proportional(12.0),
                                    p.text_muted,
                                );
                            }

                            // Badge pojok kiri atas: jumlah pemakaian (×N) dan rotasi bila diputar
                            let mut badge_x = well_rect.min.x + 5.0;
                            let badge_y = well_rect.min.y + 5.0;
                            if used_count > 0 {
                                let badge_text = format!("×{used_count}");
                                let badge_rect = Rect::from_min_size(
                                    Pos2::new(badge_x, badge_y),
                                    Vec2::new(26.0, 17.0),
                                );
                                painter.rect_filled(
                                    badge_rect,
                                    CornerRadius::same(4),
                                    p.icon_emerald,
                                );
                                painter.text(
                                    badge_rect.center(),
                                    Align2::CENTER_CENTER,
                                    badge_text,
                                    FontId::proportional(10.0),
                                    p.bg_input,
                                );
                                badge_x += 30.0;
                            }
                            if rot != 0 {
                                let deg_text = format!("{}°", u16::from(rot) * 90);
                                let badge_rect = Rect::from_min_size(
                                    Pos2::new(badge_x, badge_y),
                                    Vec2::new(30.0, 17.0),
                                );
                                painter.rect_filled(
                                    badge_rect,
                                    CornerRadius::same(4),
                                    p.accent_amber,
                                );
                                painter.text(
                                    badge_rect.center(),
                                    Align2::CENTER_CENTER,
                                    deg_text,
                                    FontId::proportional(9.5),
                                    p.bg_input,
                                );
                            }

                            // Tombol ikon mengambang grid 2×2 di pojok kanan atas thumbnail:
                            // Baris 1: Putar 90° & Hapus
                            // Baris 2 (tepat di bawahnya): Crop & Warna
                            let btn_sz = Vec2::new(22.0, 22.0);
                            let btn_gap = 4.0;
                            let row1_y = well_rect.min.y + 4.0;
                            let row2_y = row1_y + btn_sz.y + btn_gap;
                            let col2_x = well_rect.max.x - btn_sz.x - 4.0;
                            let col1_x = col2_x - btn_sz.x - btn_gap;

                            let rot_rect = Rect::from_min_size(Pos2::new(col1_x, row1_y), btn_sz);
                            let del_rect = Rect::from_min_size(Pos2::new(col2_x, row1_y), btn_sz);
                            let crop_rect = Rect::from_min_size(Pos2::new(col1_x, row2_y), btn_sz);
                            let color_rect = Rect::from_min_size(Pos2::new(col2_x, row2_y), btn_sz);

                            let rot_clicked = draw_overlay_icon_button(
                                ui,
                                rot_rect,
                                ui.scope_id().with(("asset_rot", asset_id.0)),
                                icons::ARROW_CLOCKWISE,
                                true,
                                rot != 0,
                                &tr("panel.photo_assets.rotate_tip"),
                            );
                            if rot_clicked {
                                self.rotation_by_asset.insert(asset_id, (rot + 1) % 4);
                            }

                            let can_delete = used_count == 0;
                            let del_tip = if can_delete {
                                tr("panel.photo_assets.remove_tip")
                            } else {
                                tr("panel.photo_assets.in_use_tip")
                            };
                            let del_clicked = draw_overlay_icon_button(
                                ui,
                                del_rect,
                                ui.scope_id().with(("asset_del", asset_id.0)),
                                icons::TRASH,
                                can_delete,
                                false,
                                &del_tip,
                            );
                            if del_clicked && can_delete {
                                event = PhotoAssetsEvent::RemoveAsset { asset_id };
                            }

                            let crop_clicked = draw_overlay_icon_button(
                                ui,
                                crop_rect,
                                ui.scope_id().with(("asset_crop", asset_id.0)),
                                icons::CROP,
                                true,
                                has_crop,
                                &tr("panel.photo_assets.crop_tip"),
                            );
                            if crop_clicked {
                                self.selected_asset = Some(asset_id);
                                event = PhotoAssetsEvent::OpenAssetCrop { asset_id };
                            }

                            let color_clicked = draw_overlay_icon_button(
                                ui,
                                color_rect,
                                ui.scope_id().with(("asset_color", asset_id.0)),
                                icons::SUN,
                                true,
                                has_color,
                                &tr("panel.photo_assets.color_tip"),
                            );
                            if color_clicked {
                                self.selected_asset = Some(asset_id);
                                event = PhotoAssetsEvent::OpenAssetColor { asset_id };
                            }

                            // Mulai drag jika pengguna menekan & menyeret area thumbnail (bukan tombol pojok)
                            let pointer_on_overlay = ui.input(|i| {
                                i.pointer.interact_pos().is_some_and(|pt| {
                                    rot_rect.contains(pt)
                                        || del_rect.contains(pt)
                                        || crop_rect.contains(pt)
                                        || color_rect.contains(pt)
                                })
                            });
                            if well_resp.hovered() && !pointer_on_overlay {
                                ui.ctx().set_cursor_icon(if is_being_dragged {
                                    CursorIcon::Grabbing
                                } else {
                                    CursorIcon::Grab
                                });
                            }
                            if !pointer_on_overlay {
                                if well_resp.drag_started()
                                    && let Some(start_pos) = ui.input(|i| i.pointer.interact_pos())
                                {
                                    self.selected_asset = Some(asset_id);
                                    self.dragging = Some(DraggingAsset {
                                        asset_id,
                                        rotation_quarter: rot,
                                        start_pos,
                                        active: false,
                                    });
                                } else if well_resp.double_clicked() {
                                    self.selected_asset = Some(asset_id);
                                    event = PhotoAssetsEvent::AddAsLayer {
                                        asset_id,
                                        rotation_quarter: rot,
                                    };
                                } else if well_resp.clicked() {
                                    self.selected_asset = Some(asset_id);
                                    event = PhotoAssetsEvent::SelectAsset { asset_id };
                                }
                            }
                            well_resp.on_hover_text(tr("panel.photo_assets.drag_tip"));

                            ui.add_space(4.0);

                            // Nama file singkat (1 baris)
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&name).size(11.0).color(p.text_secondary),
                                )
                                .truncate(),
                            );

                            ui.add_space(5.0);

                            // Baris bawah: Qty: [ - ] [ N ] [ + ]   [ Auto-Fill ]
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.label(
                                    RichText::new(tr("panel.photo_assets.qty"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                );

                                if ui
                                    .add_sized(
                                        Vec2::new(20.0, 22.0),
                                        egui::Button::new(
                                            RichText::new(icons::MINUS)
                                                .size(10.0)
                                                .color(p.text_primary),
                                        )
                                        .fill(p.bg_control)
                                        .stroke(Stroke::new(1.0, p.border_subtle))
                                        .corner_radius(CornerRadius::same(4)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.qty_by_asset
                                        .insert(asset_id, qty.saturating_sub(1).max(1));
                                }

                                egui::Frame::NONE
                                    .fill(p.bg_input)
                                    .stroke(Stroke::new(1.0, p.border_subtle))
                                    .corner_radius(CornerRadius::same(4))
                                    .show(ui, |ui| {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(24.0, 20.0),
                                            Layout::centered_and_justified(
                                                egui::Direction::LeftToRight,
                                            ),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(qty.to_string())
                                                        .size(11.0)
                                                        .strong()
                                                        .color(p.text_primary),
                                                );
                                            },
                                        );
                                    });

                                if ui
                                    .add_sized(
                                        Vec2::new(20.0, 22.0),
                                        egui::Button::new(
                                            RichText::new(icons::PLUS)
                                                .size(10.0)
                                                .color(p.text_primary),
                                        )
                                        .fill(p.bg_control)
                                        .stroke(Stroke::new(1.0, p.border_subtle))
                                        .corner_radius(CornerRadius::same(4)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.qty_by_asset.insert(asset_id, (qty + 1).min(99));
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let has_empty = empty_placeholder_count > 0;
                                    let (btn_fill, btn_stroke, btn_text_col) = if has_empty {
                                        (
                                            p.accent_amber_fill,
                                            Stroke::new(1.0, p.accent_amber_border),
                                            p.accent_amber,
                                        )
                                    } else {
                                        (
                                            p.bg_control,
                                            Stroke::new(1.0, p.border_subtle),
                                            p.text_muted,
                                        )
                                    };
                                    let fill_tip = if has_empty {
                                        tr("panel.photo_assets.autofill_tip")
                                    } else {
                                        tr("panel.photo_assets.autofill_empty_tip")
                                    };
                                    let btn_resp = ui
                                        .add_enabled(
                                            has_empty,
                                            egui::Button::new(
                                                RichText::new(tr("panel.photo_assets.autofill"))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(btn_text_col),
                                            )
                                            .fill(btn_fill)
                                            .stroke(btn_stroke)
                                            .corner_radius(CornerRadius::same(
                                                theme::CONTROL_RADIUS,
                                            ))
                                            .min_size(Vec2::new(66.0, 22.0)),
                                        )
                                        .on_hover_text(fill_tip);
                                    if has_empty {
                                        let btn_resp =
                                            btn_resp.on_hover_cursor(CursorIcon::PointingHand);
                                        if btn_resp.clicked() {
                                            event = PhotoAssetsEvent::AutoFill {
                                                asset_id,
                                                rotation_quarter: rot,
                                                count: qty,
                                            };
                                        }
                                    }
                                });
                            });
                        });
                    self.last_card_rects.push(card_frame.response.rect);
                }
            });

        event
    }
}

/// Tombol ikon kecil di pojok kanan atas kartu thumbnail (100% mengikuti warna tema aktif).
fn draw_overlay_icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    id: egui::Id,
    icon: &str,
    enabled: bool,
    active: bool,
    tooltip: &str,
) -> bool {
    let p = theme::palette();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, id, sense);
    let hovered = enabled && resp.hovered();
    let fill = if hovered {
        p.bg_control_hover
    } else if active && enabled {
        p.accent_amber_fill
    } else {
        p.bg_card_header
    };
    let stroke = if hovered {
        Stroke::new(1.0, p.accent_amber)
    } else if active && enabled {
        Stroke::new(1.0, p.accent_amber_border)
    } else {
        Stroke::new(1.0, p.border_subtle)
    };
    let icon_col = if !enabled {
        p.icon_disabled
    } else if active {
        p.accent_amber
    } else if hovered {
        p.text_primary
    } else {
        p.text_secondary
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::CONTROL_RADIUS), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::CONTROL_RADIUS),
        stroke,
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(12.5),
        icon_col,
    );
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let clicked = enabled && resp.clicked();
    resp.on_hover_text(tooltip);
    clicked
}

/// Menggambar tekstur dengan area `crop` dan rotasi kelipatan 90° searah jarum jam (tanpa mengubah foto asli).
fn paint_rotated_texture(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    crop: CropRect,
    rotation_quarter: u8,
    tint: Color32,
) {
    let c = crop.clamped();
    let u0 = c.x as f32;
    let v0 = c.y as f32;
    let u1 = (c.x + c.width) as f32;
    let v1 = (c.y + c.height) as f32;

    let uv = match rotation_quarter % 4 {
        1 => [
            Pos2::new(u0, v1),
            Pos2::new(u0, v0),
            Pos2::new(u1, v0),
            Pos2::new(u1, v1),
        ],
        2 => [
            Pos2::new(u1, v1),
            Pos2::new(u0, v1),
            Pos2::new(u0, v0),
            Pos2::new(u1, v0),
        ],
        3 => [
            Pos2::new(u1, v0),
            Pos2::new(u1, v1),
            Pos2::new(u0, v1),
            Pos2::new(u0, v0),
        ],
        _ => [
            Pos2::new(u0, v0),
            Pos2::new(u1, v0),
            Pos2::new(u1, v1),
            Pos2::new(u0, v1),
        ],
    };

    let mut mesh = Mesh::with_texture(tex_id);
    mesh.vertices.push(Vertex {
        pos: rect.left_top(),
        uv: uv[0],
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_top(),
        uv: uv[1],
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.right_bottom(),
        uv: uv[2],
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rect.left_bottom(),
        uv: uv[3],
        color: tint,
    });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}
