//! Kotak Alat (Toolbar) modular menggunakan ikon `egui-phosphor`.
//! Bebas dari tombol ganda (aksi file/PDF/Print/Grid ada di Bar Atas), digantikan dengan
//! tombol kerja inti: Alat Utama, Transformasi (Ubah Ukuran, Putar, Flip, Tengah),
//! Perataan (Alignment 6 arah), dan Utilitas Foto/Garis Potong.

use eframe::egui::{self, Color32, CornerRadius, CursorIcon, FontId, Sense, Stroke, Vec2};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::layout::LayerAlignment;
use crate::ui::shortcuts::{ShortcutAction, temp_pan_shortcut_label};
use crate::ui::theme;

/// Alat kerja yang tersedia di Kotak Alat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Move,
    Hand,
    Crop,
    Brightness,
    Text,
    Zoom,
}

impl Tool {
    /// Seluruh alat secara berurutan di Kotak Alat.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Move,
            Self::Hand,
            Self::Crop,
            Self::Brightness,
            Self::Text,
            Self::Zoom,
        ]
    }

    /// Apakah alat ini aktif pada tahap saat ini.
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(
            self,
            Self::Move | Self::Hand | Self::Crop | Self::Brightness | Self::Text | Self::Zoom
        )
    }

    /// Ikon egui-phosphor untuk alat ini.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Move => icons::CURSOR,
            Self::Hand => icons::HAND_PALM,
            Self::Crop => icons::CROP,
            Self::Brightness => icons::SUN,
            Self::Text => icons::TEXT_T,
            Self::Zoom => icons::MAGNIFYING_GLASS,
        }
    }

    /// Nama alat sesuai bahasa aktif (dipakai di status bar bawah).
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Move => tr("tool.short.move"),
            Self::Hand => tr("tool.short.hand"),
            Self::Crop => tr("tool.short.crop"),
            Self::Brightness => tr("tool.short.brightness"),
            Self::Text => tr("tool.short.text"),
            Self::Zoom => tr("tool.short.zoom"),
        }
    }

    /// Warna aksen semantik lembut untuk ikon alat (otomatis adaptif Gelap/Terang).
    #[must_use]
    pub fn accent_color(self) -> Color32 {
        match self {
            Self::Move => theme::icon_sky(),
            Self::Hand => theme::icon_amber(),
            Self::Crop => theme::icon_cyan(),
            Self::Brightness => theme::icon_amber(),
            Self::Text => theme::icon_violet(),
            Self::Zoom => theme::icon_sky(),
        }
    }

    /// Pintasan keyboard alat ini.
    #[must_use]
    pub const fn shortcut(self) -> ShortcutAction {
        match self {
            Self::Move => ShortcutAction::ToolMove,
            Self::Hand => ShortcutAction::ToolHand,
            Self::Crop => ShortcutAction::ToolCrop,
            Self::Brightness => ShortcutAction::ToolBrightness,
            Self::Text => ShortcutAction::ToolText,
            Self::Zoom => ShortcutAction::ToolZoom,
        }
    }

    /// Teks tooltip sesuai bahasa aktif beserta pintasan keyboard.
    #[must_use]
    pub fn tooltip(self) -> String {
        let key = self.shortcut().label();
        let title = match self {
            Self::Move => tr("tool.move"),
            Self::Hand => tr("tool.hand"),
            Self::Crop => tr("tool.crop"),
            Self::Brightness => tr("tool.brightness"),
            Self::Text => tr("tool.text"),
            Self::Zoom => tr("tool.zoom"),
        };
        if self == Self::Hand {
            format!("{title} ({key})\n{}", temp_pan_shortcut_label())
        } else {
            format!("{title} ({key})")
        }
    }
}

/// Aksi yang dapat dipicu dari Kotak Alat kiri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarEvent {
    None,
    SelectTool(Tool),
    FreeTransform,
    RotateCcw90,
    RotateCw90,
    FlipHorizontal,
    FlipVertical,
    CenterOnPaper,
    Align(LayerAlignment),
    ImportPhotos,
    PasteFromClipboard,
    OpenPlaceholderDialog,
    ToggleCutMarks,
}

/// Keadaan dokumen & seleksi untuk mengatur aktif/tidaknya tombol Transform & Alignment di Kotak Alat.
#[derive(Debug, Clone, Copy)]
pub struct ToolbarContext {
    pub has_document: bool,
    pub has_selection: bool,
    pub multi_selection: bool,
    pub cut_marks_enabled: bool,
}

struct ActionIconBtn {
    icon: &'static str,
    tint: Color32,
    tooltip: String,
    enabled: bool,
    highlighted: bool,
    ev: ToolbarEvent,
}

/// Merender isi Kotak Alat dengan scroll vertikal (anti-terpotong), bebas tombol ganda,
/// dan grup simetris 2 kolom: Alat Utama, Transformasi, Alignment 6 arah, & Utilitas.
pub fn show_toolbar_contents(
    ui: &mut egui::Ui,
    active_tool: Tool,
    temp_pan_active: bool,
    ctx_state: ToolbarContext,
    two_columns: bool,
) -> ToolbarEvent {
    let mut event = ToolbarEvent::None;

    let avail_w = ui.available_width();
    let cols: usize = if avail_w >= 180.0 {
        ((avail_w / 40.0).floor() as usize).clamp(3, 6)
    } else if two_columns || avail_w >= 78.0 {
        2
    } else {
        1
    };

    let btn_size = Vec2::splat(if cols == 1 { 36.0 } else { 34.0 });
    let primary_icon_size = if cols == 1 { 21.0 } else { 20.0 };
    let action_icon_size = if cols == 1 { 19.5 } else { 19.0 };

    egui::ScrollArea::vertical()
        .id_salt("toolbox_vertical_scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.add_space(4.0);

            // =================================================================
            // GRUP 1: ALAT UTAMA (6)
            // =================================================================
            render_button_grid(ui, cols, btn_size.x, Tool::all().len(), |ui, idx| {
                let tool = Tool::all()[idx];
                let is_selected = if temp_pan_active {
                    tool == Tool::Hand
                } else {
                    tool == active_tool
                };
                let available = tool.is_available();
                let icon_col = if !available {
                    theme::icon_disabled()
                } else {
                    tool.accent_color()
                };
                let tooltip_text = tool.tooltip();

                if draw_recessed_tool_button(
                    ui,
                    btn_size,
                    tool.icon(),
                    primary_icon_size,
                    icon_col,
                    available,
                    is_selected,
                    &tooltip_text,
                ) {
                    event = ToolbarEvent::SelectTool(tool);
                }
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // =================================================================
            // GRUP 2: TRANSFORMASI CEPAT (6)
            // =================================================================
            let can_tx = ctx_state.has_document && ctx_state.has_selection;
            let transform_btns = [
                ActionIconBtn {
                    icon: icons::ARROWS_OUT,
                    tint: theme::icon_sky(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.free_transform"),
                        ShortcutAction::FreeTransform.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::FreeTransform,
                },
                ActionIconBtn {
                    icon: icons::CROSSHAIR,
                    tint: theme::icon_sky(),
                    tooltip: tr("tool.center"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::CenterOnPaper,
                },
                ActionIconBtn {
                    icon: icons::ARROW_COUNTER_CLOCKWISE,
                    tint: theme::icon_amber(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.rotate_ccw"),
                        ShortcutAction::RotateCcw90.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::RotateCcw90,
                },
                ActionIconBtn {
                    icon: icons::ARROW_CLOCKWISE,
                    tint: theme::icon_amber(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.rotate_cw"),
                        ShortcutAction::RotateCw90.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::RotateCw90,
                },
                ActionIconBtn {
                    icon: icons::FLIP_HORIZONTAL,
                    tint: theme::icon_cyan(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.flip_h"),
                        ShortcutAction::FlipHorizontal.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::FlipHorizontal,
                },
                ActionIconBtn {
                    icon: icons::FLIP_VERTICAL,
                    tint: theme::icon_cyan(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.flip_v"),
                        ShortcutAction::FlipVertical.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::FlipVertical,
                },
            ];
            render_action_group(
                ui,
                cols,
                btn_size,
                action_icon_size,
                &transform_btns,
                &mut event,
            );

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // =================================================================
            // GRUP 3: PERATAAN / ALIGNMENT CERDAS (6)
            // =================================================================
            let align_scope = if ctx_state.multi_selection {
                tr("tool.align.scope_group")
            } else {
                tr("tool.align.scope_paper")
            };
            let align_btns = [
                ActionIconBtn {
                    icon: icons::ALIGN_LEFT,
                    tint: theme::text_primary(),
                    tooltip: format!("{} ({align_scope})", LayerAlignment::Left.label()),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Left),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_CENTER_HORIZONTAL,
                    tint: theme::text_primary(),
                    tooltip: format!(
                        "{} ({align_scope})",
                        LayerAlignment::CenterHorizontal.label()
                    ),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::CenterHorizontal),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_RIGHT,
                    tint: theme::text_primary(),
                    tooltip: format!("{} ({align_scope})", LayerAlignment::Right.label()),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Right),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_TOP,
                    tint: theme::text_primary(),
                    tooltip: format!("{} ({align_scope})", LayerAlignment::Top.label()),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Top),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_CENTER_VERTICAL,
                    tint: theme::text_primary(),
                    tooltip: format!("{} ({align_scope})", LayerAlignment::CenterVertical.label()),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::CenterVertical),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_BOTTOM,
                    tint: theme::text_primary(),
                    tooltip: format!("{} ({align_scope})", LayerAlignment::Bottom.label()),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Bottom),
                },
            ];
            render_action_group(
                ui,
                cols,
                btn_size,
                action_icon_size,
                &align_btns,
                &mut event,
            );

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // =================================================================
            // GRUP 4: UTILITAS FOTO & GARIS POTONG (4)
            // =================================================================
            let util_btns = [
                ActionIconBtn {
                    icon: icons::IMAGES,
                    tint: theme::icon_emerald(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.import"),
                        ShortcutAction::ImportPhotos.label()
                    ),
                    enabled: ctx_state.has_document,
                    highlighted: false,
                    ev: ToolbarEvent::ImportPhotos,
                },
                ActionIconBtn {
                    icon: icons::CLIPBOARD,
                    tint: theme::icon_sky(),
                    tooltip: format!("{} ({})", tr("tool.paste"), ShortcutAction::Paste.label()),
                    enabled: ctx_state.has_document,
                    highlighted: false,
                    ev: ToolbarEvent::PasteFromClipboard,
                },
                ActionIconBtn {
                    icon: icons::IMAGE_SQUARE,
                    tint: theme::icon_cyan(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.placeholder"),
                        ShortcutAction::AddPlaceholder.label()
                    ),
                    enabled: ctx_state.has_document,
                    highlighted: false,
                    ev: ToolbarEvent::OpenPlaceholderDialog,
                },
                ActionIconBtn {
                    icon: icons::SCISSORS,
                    tint: theme::icon_amber(),
                    tooltip: format!(
                        "{} ({})",
                        tr("tool.cut_marks"),
                        ShortcutAction::ToggleCutMarks.label()
                    ),
                    enabled: ctx_state.has_document,
                    highlighted: ctx_state.has_document && ctx_state.cut_marks_enabled,
                    ev: ToolbarEvent::ToggleCutMarks,
                },
            ];
            render_action_group(ui, cols, btn_size, action_icon_size, &util_btns, &mut event);

            ui.add_space(6.0);
        });

    event
}

fn render_action_group(
    ui: &mut egui::Ui,
    cols: usize,
    btn_size: Vec2,
    icon_size: f32,
    items: &[ActionIconBtn],
    event: &mut ToolbarEvent,
) {
    render_button_grid(ui, cols, btn_size.x, items.len(), |ui, idx| {
        let item = &items[idx];
        let col = if !item.enabled {
            theme::icon_disabled()
        } else {
            item.tint
        };
        if draw_recessed_tool_button(
            ui,
            btn_size,
            item.icon,
            icon_size,
            col,
            item.enabled,
            item.highlighted,
            &item.tooltip,
        ) {
            *event = item.ev;
        }
    });
}

/// Menggambar tombol alat bergaya **cekung ke dalam (*recessed inset bevel*) ala Photoshop**
/// tanpa warna sorotan — saat aktif atau ditekan, permukaan masuk ke dalam dengan bayangan atas-kiri
/// dan pantulan tepi bawah-kanan yang halus.
#[allow(clippy::too_many_arguments)]
fn draw_recessed_tool_button(
    ui: &mut egui::Ui,
    btn_size: Vec2,
    icon: &str,
    icon_size: f32,
    idle_icon_color: Color32,
    enabled: bool,
    selected: bool,
    tooltip: &str,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(btn_size, sense);
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let sunken = enabled && (selected || pressed);

    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let is_light = theme::is_light_theme();
    let radius = CornerRadius::same(4);
    let painter = ui.painter();

    if sunken {
        // 1) Halo luar sangat tipis & lembut mengelilingi seluruh tepi cekungan (membuat cekungan menyatu halus)
        let outer_glow = if is_light {
            Color32::from_rgba_unmultiplied(255, 255, 255, 170)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        };
        painter.rect_stroke(
            rect.expand(0.8),
            CornerRadius::same(5),
            Stroke::new(1.0, outer_glow),
            egui::StrokeKind::Inside,
        );

        // 2) Isi permukaan cekung seragam tema (#181818 di Dark / #E6EAF2 di Light)
        let fill = if is_light {
            Color32::from_rgb(230, 234, 242)
        } else {
            theme::bg_chrome()
        };
        painter.rect_filled(rect, radius, fill);

        // 3) Inner shadow lembut bertingkat mengitari seluruh tepi dalam (tanpa garis patah/solid!)
        let (a1, a2, a3) = if is_light {
            (58_u8, 24_u8, 10_u8)
        } else {
            (135_u8, 52_u8, 22_u8)
        };
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, Color32::from_black_alpha(a1)),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(3),
            Stroke::new(1.0, Color32::from_black_alpha(a2)),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.shrink(2.0),
            CornerRadius::same(2),
            Stroke::new(1.0, Color32::from_black_alpha(a3)),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_filled(rect, radius, theme::bg_control_hover());
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, theme::border_subtle()),
            egui::StrokeKind::Inside,
        );
    }

    let final_icon_color = if !enabled {
        theme::icon_disabled()
    } else {
        idle_icon_color
    };

    // Hitung batas piksel gambar ikon asli (`mesh_bounds`) agar pusat bentuk visual ikon
    // jatuh TEPAT 0.0 px di tengah kotak cekungan (bebas offset baseline font!).
    let galley = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            icon.to_owned(),
            FontId::proportional(icon_size),
            final_icon_color,
        )
    });
    let ink = galley.mesh_bounds;
    let glyph_center = if ink.is_positive() {
        ink.center()
    } else {
        galley.rect.center()
    };
    let draw_pos = rect.center() - glyph_center.to_vec2();
    ui.painter().galley(draw_pos, galley, final_icon_color);

    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

/// Membantu menyusun tombol menjadi `cols` kolom yang rata tengah simetris di dalam kartu.
fn render_button_grid(
    ui: &mut egui::Ui,
    cols: usize,
    btn_w: f32,
    count: usize,
    mut draw_item: impl FnMut(&mut egui::Ui, usize),
) {
    let cols = cols.max(1);
    if cols == 1 {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for i in 0..count {
                draw_item(ui, i);
            }
        });
        return;
    }

    let gap = 4.0_f32;
    let row_w = cols as f32 * btn_w + (cols.saturating_sub(1)) as f32 * gap;
    let side_pad = ((ui.available_width() - row_w) * 0.5).max(0.0);

    let mut idx = 0;
    while idx < count {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }
            for col_i in 0..cols {
                if idx >= count {
                    break;
                }
                if col_i > 0 {
                    ui.add_space(gap);
                }
                draw_item(ui, idx);
                idx += 1;
            }
        });
        ui.add_space(3.0);
    }
}
