//! Kotak Alat (Toolbar) modular menggunakan ikon `egui-phosphor`.
//! Bebas dari tombol ganda (aksi file/PDF/Print/Grid ada di Bar Atas), digantikan dengan
//! tombol kerja inti: Alat Utama, Transformasi (Ubah Ukuran, Putar, Flip, Tengah),
//! Perataan (Alignment 6 arah), dan Utilitas Foto/Garis Potong.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::layout::LayerAlignment;
use crate::ui::shortcuts::{ShortcutAction, TEMP_PAN_SHORTCUT_LABEL};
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

    /// Nama alat dalam Bahasa Indonesia.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Move => "Pindah",
            Self::Hand => "Geser Kanvas",
            Self::Crop => "Crop (Potong)",
            Self::Brightness => "Kecerahan & Warna",
            Self::Text => "Teks",
            Self::Zoom => "Zoom",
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
            format!("{title} ({key})\n{TEMP_PAN_SHORTCUT_LABEL}")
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

    let btn_size = Vec2::splat(if cols == 1 { 34.0 } else { 32.0 });

    egui::ScrollArea::vertical()
        .id_salt("toolbox_vertical_scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.add_space(4.0);

            // =================================================================
            // GRUP 1: ALAT UTAMA (6)
            // =================================================================
            render_button_grid(ui, cols, Tool::all().len(), |ui, idx| {
                let tool = Tool::all()[idx];
                let is_selected = if temp_pan_active {
                    tool == Tool::Hand
                } else {
                    tool == active_tool
                };
                let available = tool.is_available();

                let fill = if is_selected {
                    theme::accent_amber_fill()
                } else {
                    Color32::TRANSPARENT
                };
                let stroke = if is_selected {
                    Stroke::new(1.0, theme::accent_amber())
                } else {
                    Stroke::NONE
                };
                let text_color = if !available {
                    theme::text_muted()
                } else if is_selected {
                    theme::accent_amber()
                } else {
                    tool.accent_color()
                };

                let button =
                    egui::Button::new(RichText::new(tool.icon()).size(17.5).color(text_color))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                        .min_size(btn_size);

                let response = ui.add_enabled(available, button);
                let tooltip_text = tool.tooltip();
                let response = response
                    .on_hover_text(&tooltip_text)
                    .on_disabled_hover_text(&tooltip_text);

                if available && response.clicked() {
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
            render_action_group(ui, cols, btn_size, &transform_btns, &mut event);

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // =================================================================
            // GRUP 3: PERATAAN / ALIGNMENT CERDAS (6)
            // =================================================================
            let align_scope = if ctx_state.multi_selection {
                "terhadap grup layer terpilih"
            } else {
                "terhadap batas margin kertas"
            };
            let align_btns = [
                ActionIconBtn {
                    icon: icons::ALIGN_LEFT,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Kiri ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Left),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_CENTER_HORIZONTAL,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Tengah Horizontal ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::CenterHorizontal),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_RIGHT,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Kanan ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Right),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_TOP,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Atas ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Top),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_CENTER_VERTICAL,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Tengah Vertikal ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::CenterVertical),
                },
                ActionIconBtn {
                    icon: icons::ALIGN_BOTTOM,
                    tint: theme::text_primary(),
                    tooltip: format!("Rata Bawah ({align_scope})"),
                    enabled: can_tx,
                    highlighted: false,
                    ev: ToolbarEvent::Align(LayerAlignment::Bottom),
                },
            ];
            render_action_group(ui, cols, btn_size, &align_btns, &mut event);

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
            render_action_group(ui, cols, btn_size, &util_btns, &mut event);

            ui.add_space(6.0);
        });

    event
}

fn render_action_group(
    ui: &mut egui::Ui,
    cols: usize,
    btn_size: Vec2,
    items: &[ActionIconBtn],
    event: &mut ToolbarEvent,
) {
    render_button_grid(ui, cols, items.len(), |ui, idx| {
        let item = &items[idx];
        let col = if !item.enabled {
            Color32::from_rgb(64, 68, 80)
        } else if item.highlighted {
            theme::accent_amber()
        } else {
            item.tint
        };
        let fill = if item.highlighted {
            theme::accent_amber_fill()
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if item.highlighted {
            Stroke::new(1.0, theme::accent_amber_border())
        } else {
            Stroke::NONE
        };
        let rich = RichText::new(item.icon).size(16.5).color(col);

        let resp = ui
            .add_enabled(
                item.enabled,
                egui::Button::new(rich)
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                    .min_size(btn_size),
            )
            .on_hover_text(&item.tooltip)
            .on_disabled_hover_text(&item.tooltip);
        if item.enabled && resp.clicked() {
            *event = item.ev;
        }
    });
}

/// Membantu menyusun tombol menjadi `cols` kolom yang rata tengah dan rapi.
fn render_button_grid(
    ui: &mut egui::Ui,
    cols: usize,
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

    let mut idx = 0;
    while idx < count {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for _ in 0..cols {
                if idx >= count {
                    break;
                }
                draw_item(ui, idx);
                idx += 1;
            }
        });
        ui.add_space(3.0);
    }
}
