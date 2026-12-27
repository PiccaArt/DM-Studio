//! Menu bar atas, panel kanan bersih (hanya Dokumen & Kertas di atas + Layer di bawah),
//! serta status bar bawah. Semua opsi alat berada di `tool_options_bar.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText, TextureHandle, Vec2};
use egui_phosphor::regular as icons;

use crate::core::command::CommandManager;
use crate::core::document::{CutMarksStyle, Document, Layer, LayerId, LayerSelectMode};
use crate::core::i18n::{Language, current_language, tr};
use crate::core::layout::LayerAlignment;
use crate::core::recent::RecentProjectEntry;
use crate::ui::canvas::{
    CanvasView, ColorSessionState, TextureCacheKey, draw_transformed_image, effective_layer_color,
    lookup_layer_texture,
};
use crate::ui::shortcuts::{ShortcutAction, TEMP_PAN_SHORTCUT_LABEL};
use crate::ui::theme;
use crate::ui::toolbar::Tool;
use crate::ui::welcome_screen::WelcomeTab;
use crate::ui::workspace::{PanelId, WorkspaceLayout};

/// Aksi yang dipicu dari menu bar, bar opsi alat, atau panel kanan.
#[derive(Debug, Clone)]
pub enum PanelEvent {
    None,
    OpenNewDocumentDialog,
    OpenDocumentSettingsDialog,
    OpenProject,
    OpenRecentProject(PathBuf),
    SaveProject,
    SaveProjectAs,
    CloseActiveTab,
    SwitchToTab(usize),
    OpenAutoLayoutDialog,
    OpenPlaceholderDialog,
    FillPlaceholderFromFile(LayerId),
    ClearLayerToPlaceholder(LayerId),
    OpenExportPdfDialog,
    PrintDocument,
    ToggleCutMarks,
    SetCutMarksStyle(CutMarksStyle),
    ImportPhotos,
    SelectTool(Tool),
    Undo,
    Redo,
    SelectAllLayers,
    DeselectAllLayers,
    CopyLayer,
    CutLayer,
    PasteFromClipboard,
    DuplicateSelectedLayers,
    DeleteSelectedLayers,
    RotateSelectedLayers(u8),
    FlipSelectedLayers {
        horizontal: bool,
    },
    AlignSelectedLayers(LayerAlignment),
    StartFreeTransform(LayerId),
    ConfirmFreeTransform,
    CancelFreeTransform,
    StartCrop(LayerId),
    ConfirmCrop,
    CancelCrop,
    ResetLayerCrop(LayerId),
    StartColorAdjust(LayerId),
    ConfirmColorAdjust,
    CancelColorAdjust,
    ResetLayerColor(LayerId),
    CreateTextAtCenter,
    StartEditTextLayer(LayerId),
    OpenTextColorPicker([u8; 4]),
    ConfirmTextEdit,
    CancelTextEdit,
    SelectLayer {
        layer_id: LayerId,
        mode: LayerSelectMode,
    },
    ToggleLayerVisibility {
        layer_id: LayerId,
        visible: bool,
    },
    ToggleLayerLocked {
        layer_id: LayerId,
        locked: bool,
    },
    ToggleLayerKeepAspect {
        layer_id: LayerId,
        keep_aspect: bool,
    },
    MoveLayerOrder {
        layer_id: LayerId,
        delta: isize,
    },
    MoveLayerOrderExtreme {
        layer_id: LayerId,
        to_top: bool,
    },
    TransformLayer {
        layer_id: LayerId,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    CenterLayerOnPaper(LayerId),
    RenameLayer {
        layer_id: LayerId,
        new_name: String,
    },
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomActual,
    ToggleWelcomeScreen(bool),
    ToggleWelcomeOnStartup(bool),
    OpenWelcomeTab(WelcomeTab),
    SetLanguage(Language),
    ToggleTheme,
    OpenAboutDialog,
    ResetWorkspace,
    Quit,
}

/// Membantu membuat tombol menu dengan label pintasan rata kanan.
fn menu_item(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    shortcut: Option<ShortcutAction>,
    enabled: bool,
) -> bool {
    let mut button = egui::Button::new(format!("{icon}  {label}"));
    if let Some(sc) = shortcut {
        button = button.shortcut_text(sc.label());
    }
    let resp = ui.add_enabled(enabled, button);
    if enabled && resp.clicked() {
        ui.close();
        true
    } else {
        false
    }
}

/// Data konteks yang dibutuhkan Menu Bar dinamis.
pub struct MenuBarContext<'a> {
    pub commands: Option<&'a CommandManager>,
    pub document: Option<&'a Document>,
    pub selected_layers: &'a [LayerId],
    pub active_tool: Tool,
    pub default_text_color: [u8; 4],
    pub free_transform_active: bool,
    pub crop_active: bool,
    pub color_active: bool,
    pub show_welcome: bool,
    pub show_welcome_on_startup: bool,
    pub recent_entries: &'a [RecentProjectEntry],
    pub open_tab_titles: &'a [String],
    pub active_tab_index: usize,
}

/// Merender menu bar atas secara dinamis sesuai konteks:
/// - Saat kanvas kosong / di Welcome Screen: 4 menu ringkas (`File`, `Alat`, `Jendela`, `Bantuan`).
/// - Saat ada dokumen kanvas aktif: 10 menu terkelompok per fungsi
///   (`File`, `Edit`, `Tampilan`, `Objek`, `Foto`, `Teks`, `Halaman`, `Alat`, `Jendela`, `Bantuan`).
pub fn show_menu_bar(
    ui: &mut egui::Ui,
    ctx: &MenuBarContext<'_>,
    canvas: Option<&mut CanvasView>,
    workspace: &mut WorkspaceLayout,
) -> PanelEvent {
    let mut event = PanelEvent::None;
    let has_doc = ctx.document.is_some();
    let canvas_active = has_doc && !ctx.show_welcome;
    let has_layers = ctx.document.is_some_and(|d| !d.layers.is_empty());
    let primary_selected = ctx.selected_layers.last().copied();
    let primary_layer =
        primary_selected.and_then(|id| ctx.document.and_then(|d| d.layer_by_id(id)));
    let has_selection = !ctx.selected_layers.is_empty();
    let selected_is_image = primary_layer.is_some_and(Layer::is_image);
    let selected_is_text = primary_layer.is_some_and(Layer::is_text);
    let selected_is_placeholder = primary_layer.is_some_and(Layer::is_placeholder);
    let selected_has_crop = primary_layer.is_some_and(|l| !l.crop.is_full());
    let selected_has_color = primary_layer.is_some_and(|l| !l.color.is_neutral());

    egui::MenuBar::new().ui(ui, |ui| {
        // =====================================================================
        // 1. FILE (selalu tampil; opsi dokumen muncul penuh saat ada dokumen)
        // =====================================================================
        ui.menu_button(tr("menu.file"), |ui| {
            ui.set_min_width(250.0);
            if menu_item(
                ui,
                icons::FILE_PLUS,
                &tr("menu.file.new"),
                Some(ShortcutAction::NewDocument),
                true,
            ) {
                event = PanelEvent::OpenNewDocumentDialog;
            }
            if menu_item(
                ui,
                icons::SQUARES_FOUR,
                &tr("menu.file.from_template"),
                None,
                true,
            ) {
                event = PanelEvent::OpenWelcomeTab(WelcomeTab::Templates);
            }
            ui.separator();
            if menu_item(
                ui,
                icons::FOLDER_OPEN,
                &tr("menu.file.open"),
                Some(ShortcutAction::OpenProject),
                true,
            ) {
                event = PanelEvent::OpenProject;
            }
            ui.menu_button(
                format!(
                    "{}  {}",
                    icons::CLOCK_COUNTER_CLOCKWISE,
                    tr("menu.file.recent")
                ),
                |ui| {
                    ui.set_min_width(240.0);
                    if ctx.recent_entries.is_empty() {
                        ui.label(
                            RichText::new(tr("menu.file.recent_empty"))
                                .small()
                                .color(theme::text_muted()),
                        );
                    } else {
                        for entry in ctx.recent_entries.iter().take(10) {
                            if ui
                                .button(format!("{}  {}", icons::FILE_IMAGE, entry.file_name))
                                .on_hover_text(entry.path.display().to_string())
                                .clicked()
                            {
                                event = PanelEvent::OpenRecentProject(entry.path.clone());
                                ui.close();
                            }
                        }
                    }
                },
            );

            if has_doc {
                ui.separator();
                if menu_item(
                    ui,
                    icons::FLOPPY_DISK,
                    &tr("menu.file.save"),
                    Some(ShortcutAction::SaveProject),
                    true,
                ) {
                    event = PanelEvent::SaveProject;
                }
                if menu_item(
                    ui,
                    icons::FLOPPY_DISK_BACK,
                    &tr("menu.file.save_as"),
                    Some(ShortcutAction::SaveProjectAs),
                    true,
                ) {
                    event = PanelEvent::SaveProjectAs;
                }
                if menu_item(
                    ui,
                    icons::X,
                    &tr("menu.file.close_tab"),
                    Some(ShortcutAction::CloseTab),
                    true,
                ) {
                    event = PanelEvent::CloseActiveTab;
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::IMAGES,
                    &tr("menu.file.import"),
                    Some(ShortcutAction::ImportPhotos),
                    true,
                ) {
                    event = PanelEvent::ImportPhotos;
                }
                if menu_item(
                    ui,
                    icons::EXPORT,
                    &tr("menu.file.export_pdf"),
                    Some(ShortcutAction::ExportPdf),
                    true,
                ) {
                    event = PanelEvent::OpenExportPdfDialog;
                }
                if menu_item(
                    ui,
                    icons::PRINTER,
                    &tr("menu.file.print"),
                    Some(ShortcutAction::Print),
                    true,
                ) {
                    event = PanelEvent::PrintDocument;
                }
            }
            ui.separator();
            if menu_item(ui, icons::X_CIRCLE, &tr("menu.file.quit"), None, true) {
                event = PanelEvent::Quit;
            }
        });

        // =====================================================================
        // MENU KHUSUS SAAT KANVAS AKTIF (Edit, Tampilan, Objek, Foto, Teks, Halaman)
        // =====================================================================
        if canvas_active {
            // 2. EDIT
            ui.menu_button(tr("menu.edit"), |ui| {
                ui.set_min_width(255.0);
                let undo_base = tr("menu.edit.undo");
                let undo_text = match ctx.commands.and_then(|c| c.undo_label()) {
                    Some(lbl) => format!("{undo_base}: {lbl}"),
                    None => undo_base,
                };
                if menu_item(
                    ui,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    &undo_text,
                    Some(ShortcutAction::Undo),
                    ctx.commands.is_some_and(CommandManager::can_undo),
                ) {
                    event = PanelEvent::Undo;
                }
                let redo_base = tr("menu.edit.redo");
                let redo_text = match ctx.commands.and_then(|c| c.redo_label()) {
                    Some(lbl) => format!("{redo_base}: {lbl}"),
                    None => redo_base,
                };
                if menu_item(
                    ui,
                    icons::ARROW_CLOCKWISE,
                    &redo_text,
                    Some(ShortcutAction::Redo),
                    ctx.commands.is_some_and(CommandManager::can_redo),
                ) {
                    event = PanelEvent::Redo;
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::COPY,
                    &tr("menu.edit.copy"),
                    Some(ShortcutAction::Copy),
                    has_selection,
                ) {
                    event = PanelEvent::CopyLayer;
                }
                if menu_item(
                    ui,
                    icons::SCISSORS,
                    &tr("menu.edit.cut"),
                    Some(ShortcutAction::Cut),
                    has_selection,
                ) {
                    event = PanelEvent::CutLayer;
                }
                if menu_item(
                    ui,
                    icons::CLIPBOARD,
                    &tr("menu.edit.paste"),
                    Some(ShortcutAction::Paste),
                    true,
                ) {
                    event = PanelEvent::PasteFromClipboard;
                }
                let dup_lbl = if ctx.selected_layers.len() > 1 {
                    tr("menu.edit.duplicate_multi")
                } else {
                    tr("menu.edit.duplicate")
                };
                if menu_item(
                    ui,
                    icons::STACK_PLUS,
                    &dup_lbl,
                    Some(ShortcutAction::DuplicateLayer),
                    has_selection,
                ) {
                    event = PanelEvent::DuplicateSelectedLayers;
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::SELECTION_ALL,
                    &tr("menu.edit.select_all"),
                    Some(ShortcutAction::SelectAll),
                    has_layers,
                ) {
                    event = PanelEvent::SelectAllLayers;
                }
                if menu_item(
                    ui,
                    icons::SELECTION_SLASH,
                    &tr("menu.edit.deselect"),
                    Some(ShortcutAction::DeselectAll),
                    has_selection,
                ) {
                    event = PanelEvent::DeselectAllLayers;
                }
                ui.separator();
                let del_lbl = if ctx.selected_layers.len() > 1 {
                    tr("menu.edit.delete_multi")
                } else {
                    tr("menu.edit.delete")
                };
                if menu_item(
                    ui,
                    icons::TRASH,
                    &del_lbl,
                    Some(ShortcutAction::DeleteLayer),
                    has_selection,
                ) {
                    event = PanelEvent::DeleteSelectedLayers;
                }
            });

            // 3. TAMPILAN (View)
            ui.menu_button(tr("menu.view"), |ui| {
                ui.set_min_width(235.0);
                if menu_item(
                    ui,
                    icons::MAGNIFYING_GLASS_PLUS,
                    &tr("menu.view.zoom_in"),
                    Some(ShortcutAction::ZoomIn),
                    true,
                ) {
                    event = PanelEvent::ZoomIn;
                }
                if menu_item(
                    ui,
                    icons::MAGNIFYING_GLASS_MINUS,
                    &tr("menu.view.zoom_out"),
                    Some(ShortcutAction::ZoomOut),
                    true,
                ) {
                    event = PanelEvent::ZoomOut;
                }
                if menu_item(
                    ui,
                    icons::FRAME_CORNERS,
                    &tr("menu.view.zoom_fit"),
                    Some(ShortcutAction::ZoomFit),
                    true,
                ) {
                    event = PanelEvent::ZoomFit;
                }
                if menu_item(
                    ui,
                    icons::MAGNIFYING_GLASS,
                    &tr("menu.view.zoom_actual"),
                    Some(ShortcutAction::ZoomActual),
                    true,
                ) {
                    event = PanelEvent::ZoomActual;
                }
                ui.separator();
                if let Some(c) = canvas {
                    ui.checkbox(
                        &mut c.show_margin_guides,
                        format!("{}  {}", icons::RECTANGLE_DASHED, tr("menu.view.margins")),
                    );
                    ui.checkbox(
                        &mut c.show_rulers,
                        format!("{}  {}", icons::RULER, tr("menu.view.rulers")),
                    );
                }
                ui.separator();
                let cut_marks_enabled = ctx.document.is_some_and(|d| d.cut_marks.enabled);
                let cut_lbl = if cut_marks_enabled {
                    tr("menu.view.cut_marks_hide")
                } else {
                    tr("menu.view.cut_marks_show")
                };
                if menu_item(
                    ui,
                    icons::SCISSORS,
                    &cut_lbl,
                    Some(ShortcutAction::ToggleCutMarks),
                    true,
                ) {
                    event = PanelEvent::ToggleCutMarks;
                }
                if let Some(doc) = ctx.document {
                    ui.menu_button(
                        format!("{}  {}", icons::CROP, tr("menu.view.cut_marks_style")),
                        |ui| {
                            for style in [CutMarksStyle::CornerMarks, CutMarksStyle::FullOutline] {
                                if ui
                                    .selectable_label(doc.cut_marks.style == style, style.label())
                                    .clicked()
                                {
                                    event = PanelEvent::SetCutMarksStyle(style);
                                    ui.close();
                                }
                            }
                        },
                    );
                }
            });

            // 4. OBJEK (Transform, Putar/Balik, Perataan, Urutan Layer, Placeholder)
            ui.menu_button(tr("menu.object"), |ui| {
                ui.set_min_width(245.0);
                let ft_lbl = if ctx.free_transform_active {
                    tr("menu.object.free_transform_apply")
                } else {
                    tr("menu.object.free_transform")
                };
                if menu_item(
                    ui,
                    icons::ARROWS_OUT,
                    &ft_lbl,
                    Some(if ctx.free_transform_active {
                        ShortcutAction::Confirm
                    } else {
                        ShortcutAction::FreeTransform
                    }),
                    has_selection,
                ) && let Some(id) = primary_selected
                {
                    event = if ctx.free_transform_active {
                        PanelEvent::ConfirmFreeTransform
                    } else {
                        PanelEvent::StartFreeTransform(id)
                    };
                }
                if menu_item(
                    ui,
                    icons::CROSSHAIR,
                    &tr("menu.object.center_paper"),
                    None,
                    primary_selected.is_some(),
                ) && let Some(id) = primary_selected
                {
                    event = PanelEvent::CenterLayerOnPaper(id);
                }
                ui.separator();
                ui.menu_button(
                    format!(
                        "{}  {}",
                        icons::ARROWS_CLOCKWISE,
                        tr("menu.object.rotate_flip")
                    ),
                    |ui| {
                        ui.set_min_width(215.0);
                        if menu_item(
                            ui,
                            icons::ARROW_CLOCKWISE,
                            &tr("menu.object.rotate_cw"),
                            Some(ShortcutAction::RotateCw90),
                            has_selection,
                        ) {
                            event = PanelEvent::RotateSelectedLayers(1);
                        }
                        if menu_item(
                            ui,
                            icons::ARROW_COUNTER_CLOCKWISE,
                            &tr("menu.object.rotate_ccw"),
                            Some(ShortcutAction::RotateCcw90),
                            has_selection,
                        ) {
                            event = PanelEvent::RotateSelectedLayers(3);
                        }
                        if menu_item(
                            ui,
                            icons::ARROWS_CLOCKWISE,
                            &tr("menu.object.rotate_180"),
                            None,
                            has_selection,
                        ) {
                            event = PanelEvent::RotateSelectedLayers(2);
                        }
                        ui.separator();
                        if menu_item(
                            ui,
                            icons::FLIP_HORIZONTAL,
                            &tr("menu.object.flip_h"),
                            Some(ShortcutAction::FlipHorizontal),
                            has_selection,
                        ) {
                            event = PanelEvent::FlipSelectedLayers { horizontal: true };
                        }
                        if menu_item(
                            ui,
                            icons::FLIP_VERTICAL,
                            &tr("menu.object.flip_v"),
                            Some(ShortcutAction::FlipVertical),
                            has_selection,
                        ) {
                            event = PanelEvent::FlipSelectedLayers { horizontal: false };
                        }
                    },
                );
                ui.menu_button(
                    format!("{}  {}", icons::ALIGN_LEFT, tr("menu.object.align")),
                    |ui| {
                        ui.set_min_width(210.0);
                        for (align, icon) in [
                            (LayerAlignment::Left, icons::ALIGN_LEFT),
                            (
                                LayerAlignment::CenterHorizontal,
                                icons::ALIGN_CENTER_HORIZONTAL,
                            ),
                            (LayerAlignment::Right, icons::ALIGN_RIGHT),
                            (LayerAlignment::Top, icons::ALIGN_TOP),
                            (LayerAlignment::CenterVertical, icons::ALIGN_CENTER_VERTICAL),
                            (LayerAlignment::Bottom, icons::ALIGN_BOTTOM),
                        ] {
                            if menu_item(ui, icon, align.label(), None, has_selection) {
                                event = PanelEvent::AlignSelectedLayers(align);
                            }
                        }
                    },
                );
                ui.menu_button(
                    format!("{}  {}", icons::STACK, tr("menu.object.order")),
                    |ui| {
                        ui.set_min_width(205.0);
                        if menu_item(
                            ui,
                            icons::ARROW_LINE_UP,
                            &tr("menu.object.order_top"),
                            None,
                            primary_selected.is_some(),
                        ) && let Some(id) = primary_selected
                        {
                            event = PanelEvent::MoveLayerOrderExtreme {
                                layer_id: id,
                                to_top: true,
                            };
                        }
                        if menu_item(
                            ui,
                            icons::ARROW_UP,
                            &tr("menu.object.order_up"),
                            None,
                            primary_selected.is_some(),
                        ) && let Some(id) = primary_selected
                        {
                            event = PanelEvent::MoveLayerOrder {
                                layer_id: id,
                                delta: 1,
                            };
                        }
                        if menu_item(
                            ui,
                            icons::ARROW_DOWN,
                            &tr("menu.object.order_down"),
                            None,
                            primary_selected.is_some(),
                        ) && let Some(id) = primary_selected
                        {
                            event = PanelEvent::MoveLayerOrder {
                                layer_id: id,
                                delta: -1,
                            };
                        }
                        if menu_item(
                            ui,
                            icons::ARROW_LINE_DOWN,
                            &tr("menu.object.order_bottom"),
                            None,
                            primary_selected.is_some(),
                        ) && let Some(id) = primary_selected
                        {
                            event = PanelEvent::MoveLayerOrderExtreme {
                                layer_id: id,
                                to_top: false,
                            };
                        }
                    },
                );
                if let Some(layer) = primary_layer {
                    let lock_label = if layer.locked {
                        tr("menu.object.unlock")
                    } else {
                        tr("menu.object.lock")
                    };
                    let lock_icon = if layer.locked {
                        icons::LOCK_SIMPLE_OPEN
                    } else {
                        icons::LOCK_SIMPLE
                    };
                    if menu_item(ui, lock_icon, &lock_label, None, true) {
                        event = PanelEvent::ToggleLayerLocked {
                            layer_id: layer.id,
                            locked: !layer.locked,
                        };
                    }
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::IMAGE_SQUARE,
                    &tr("menu.object.add_placeholder"),
                    Some(ShortcutAction::AddPlaceholder),
                    true,
                ) {
                    event = PanelEvent::OpenPlaceholderDialog;
                }
                if selected_is_placeholder
                    && let Some(id) = primary_selected
                    && menu_item(
                        ui,
                        icons::IMAGES,
                        &tr("menu.object.fill_placeholder"),
                        None,
                        true,
                    )
                {
                    event = PanelEvent::FillPlaceholderFromFile(id);
                }
                if selected_is_image
                    && let Some(id) = primary_selected
                    && menu_item(
                        ui,
                        icons::IMAGE_SQUARE,
                        &tr("menu.object.clear_placeholder"),
                        None,
                        true,
                    )
                {
                    event = PanelEvent::ClearLayerToPlaceholder(id);
                }
            });

            // 5. FOTO (Impor, Crop, Kecerahan & Warna)
            ui.menu_button(tr("menu.photo"), |ui| {
                ui.set_min_width(245.0);
                if menu_item(
                    ui,
                    icons::IMAGES,
                    &tr("menu.photo.import"),
                    Some(ShortcutAction::ImportPhotos),
                    true,
                ) {
                    event = PanelEvent::ImportPhotos;
                }
                if menu_item(
                    ui,
                    icons::CLIPBOARD,
                    &tr("menu.photo.paste"),
                    Some(ShortcutAction::Paste),
                    true,
                ) {
                    event = PanelEvent::PasteFromClipboard;
                }
                ui.separator();
                let crop_lbl = if ctx.crop_active {
                    tr("menu.photo.crop_apply")
                } else {
                    tr("menu.photo.crop")
                };
                if menu_item(
                    ui,
                    icons::CROP,
                    &crop_lbl,
                    Some(if ctx.crop_active {
                        ShortcutAction::Confirm
                    } else {
                        ShortcutAction::ToolCrop
                    }),
                    selected_is_image,
                ) && let Some(id) = primary_selected
                {
                    event = if ctx.crop_active {
                        PanelEvent::ConfirmCrop
                    } else {
                        PanelEvent::StartCrop(id)
                    };
                }
                if menu_item(
                    ui,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    &tr("menu.photo.crop_reset"),
                    None,
                    selected_is_image && selected_has_crop,
                ) && let Some(id) = primary_selected
                {
                    event = PanelEvent::ResetLayerCrop(id);
                }
                ui.separator();
                let color_lbl = if ctx.color_active {
                    tr("menu.photo.color_apply")
                } else {
                    tr("menu.photo.color")
                };
                if menu_item(
                    ui,
                    icons::SUN,
                    &color_lbl,
                    Some(if ctx.color_active {
                        ShortcutAction::Confirm
                    } else {
                        ShortcutAction::ToolBrightness
                    }),
                    selected_is_image,
                ) && let Some(id) = primary_selected
                {
                    event = if ctx.color_active {
                        PanelEvent::ConfirmColorAdjust
                    } else {
                        PanelEvent::StartColorAdjust(id)
                    };
                }
                if menu_item(
                    ui,
                    icons::ARROW_COUNTER_CLOCKWISE,
                    &tr("menu.photo.color_reset"),
                    None,
                    selected_is_image && selected_has_color,
                ) && let Some(id) = primary_selected
                {
                    event = PanelEvent::ResetLayerColor(id);
                }
            });

            // 6. TEKS
            ui.menu_button(tr("menu.text"), |ui| {
                ui.set_min_width(235.0);
                if menu_item(
                    ui,
                    icons::TEXT_T,
                    &tr("menu.text.add_center"),
                    Some(ShortcutAction::ToolText),
                    true,
                ) {
                    event = PanelEvent::CreateTextAtCenter;
                }
                if menu_item(
                    ui,
                    icons::PENCIL_SIMPLE,
                    &tr("menu.text.edit"),
                    None,
                    selected_is_text,
                ) && let Some(id) = primary_selected
                {
                    event = PanelEvent::StartEditTextLayer(id);
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::PALETTE,
                    &tr("menu.text.color_picker"),
                    None,
                    true,
                ) {
                    event = PanelEvent::OpenTextColorPicker(ctx.default_text_color);
                }
            });

            // 7. HALAMAN (Pengaturan Kertas, Susun Otomatis, Garis Potong)
            ui.menu_button(tr("menu.page"), |ui| {
                ui.set_min_width(245.0);
                if menu_item(
                    ui,
                    icons::SLIDERS_HORIZONTAL,
                    &tr("menu.page.settings"),
                    None,
                    true,
                ) {
                    event = PanelEvent::OpenDocumentSettingsDialog;
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::GRID_FOUR,
                    &tr("menu.page.auto_layout"),
                    Some(ShortcutAction::AutoLayout),
                    has_layers,
                ) {
                    event = PanelEvent::OpenAutoLayoutDialog;
                }
                let cut_marks_enabled = ctx.document.is_some_and(|d| d.cut_marks.enabled);
                let cut_lbl = if cut_marks_enabled {
                    tr("menu.page.cut_marks_off")
                } else {
                    tr("menu.page.cut_marks_on")
                };
                if menu_item(
                    ui,
                    icons::SCISSORS,
                    &cut_lbl,
                    Some(ShortcutAction::ToggleCutMarks),
                    true,
                ) {
                    event = PanelEvent::ToggleCutMarks;
                }
            });
        }

        // =====================================================================
        // 8. ALAT (Tools — selalu tampil; termasuk pemilih Bahasa ID/EN/KR/CHN)
        // =====================================================================
        ui.menu_button(tr("menu.tools"), |ui| {
            ui.set_min_width(240.0);
            if canvas_active {
                for (tool, icon, key, sc) in [
                    (
                        Tool::Move,
                        icons::CURSOR,
                        "menu.tools.move",
                        ShortcutAction::ToolMove,
                    ),
                    (
                        Tool::Hand,
                        icons::HAND_PALM,
                        "menu.tools.hand",
                        ShortcutAction::ToolHand,
                    ),
                    (
                        Tool::Crop,
                        icons::CROP,
                        "menu.tools.crop",
                        ShortcutAction::ToolCrop,
                    ),
                    (
                        Tool::Brightness,
                        icons::SUN,
                        "menu.tools.color",
                        ShortcutAction::ToolBrightness,
                    ),
                    (
                        Tool::Text,
                        icons::TEXT_T,
                        "menu.tools.text",
                        ShortcutAction::ToolText,
                    ),
                    (
                        Tool::Zoom,
                        icons::MAGNIFYING_GLASS,
                        "menu.tools.zoom",
                        ShortcutAction::ToolZoom,
                    ),
                ] {
                    let prefix = if ctx.active_tool == tool { "● " } else { "" };
                    let label = format!("{prefix}{}", tr(key));
                    if menu_item(ui, icon, &label, Some(sc), true) {
                        event = PanelEvent::SelectTool(tool);
                    }
                }
                ui.separator();
                if menu_item(
                    ui,
                    icons::IMAGE_SQUARE,
                    &tr("menu.tools.placeholder"),
                    Some(ShortcutAction::AddPlaceholder),
                    true,
                ) {
                    event = PanelEvent::OpenPlaceholderDialog;
                }
            }
            if menu_item(
                ui,
                icons::PALETTE,
                &tr("menu.tools.color_picker"),
                None,
                true,
            ) {
                event = PanelEvent::OpenTextColorPicker(ctx.default_text_color);
            }
            ui.separator();
            let cur_lang = current_language();
            ui.menu_button(
                format!(
                    "{}  {} ({})",
                    icons::GLOBE,
                    tr("common.language"),
                    cur_lang.code()
                ),
                |ui| {
                    ui.set_min_width(210.0);
                    for lang in Language::ALL {
                        if ui
                            .selectable_label(cur_lang == lang, lang.native_label())
                            .clicked()
                        {
                            event = PanelEvent::SetLanguage(lang);
                            ui.close();
                        }
                    }
                },
            );
            let mut welcome_startup = ctx.show_welcome_on_startup;
            if ui
                .checkbox(&mut welcome_startup, tr("menu.tools.welcome_startup"))
                .changed()
            {
                event = PanelEvent::ToggleWelcomeOnStartup(welcome_startup);
            }
        });

        // =====================================================================
        // 9. JENDELA (Window — Welcome Screen, Panel Dock/Undock, Daftar Tab)
        // =====================================================================
        ui.menu_button(tr("menu.window"), |ui| {
            ui.set_min_width(235.0);
            let mut welcome_vis = ctx.show_welcome;
            if ui
                .checkbox(
                    &mut welcome_vis,
                    format!("{}  {}", icons::HOUSE, tr("menu.window.welcome")),
                )
                .changed()
            {
                event = PanelEvent::ToggleWelcomeScreen(welcome_vis);
            }
            ui.separator();
            ui.label(
                RichText::new(tr("menu.window.panels"))
                    .small()
                    .color(theme::text_muted()),
            );
            for panel_id in PanelId::ALL {
                let st = workspace.state_mut(panel_id);
                ui.checkbox(
                    &mut st.visible,
                    format!("{}  {}", panel_id.icon(), panel_id.title()),
                );
            }
            ui.separator();
            if menu_item(
                ui,
                icons::ARROW_COUNTER_CLOCKWISE,
                &tr("menu.window.reset_layout"),
                Some(ShortcutAction::ResetWorkspace),
                true,
            ) {
                event = PanelEvent::ResetWorkspace;
            }
            if !ctx.open_tab_titles.is_empty() {
                ui.separator();
                ui.label(
                    RichText::new(tr("menu.window.open_docs"))
                        .small()
                        .color(theme::text_muted()),
                );
                for (idx, title) in ctx.open_tab_titles.iter().enumerate() {
                    let selected = !ctx.show_welcome && idx == ctx.active_tab_index;
                    if ui
                        .selectable_label(selected, format!("{}  {title}", icons::FILE_IMAGE))
                        .clicked()
                    {
                        event = PanelEvent::SwitchToTab(idx);
                        ui.close();
                    }
                }
            }
        });

        // =====================================================================
        // 10. BANTUAN (Help — Panduan, Yang Baru, Tentang DM Studio v5.0.1)
        // =====================================================================
        ui.menu_button(tr("menu.help"), |ui| {
            ui.set_min_width(235.0);
            if menu_item(ui, icons::KEYBOARD, &tr("menu.help.guide"), None, true) {
                event = PanelEvent::OpenWelcomeTab(WelcomeTab::Learn);
            }
            if menu_item(ui, icons::SPARKLE, &tr("menu.help.whats_new"), None, true) {
                event = PanelEvent::OpenWelcomeTab(WelcomeTab::WhatsNew);
            }
            ui.separator();
            if menu_item(ui, icons::INFO, &tr("menu.help.about"), None, true) {
                event = PanelEvent::OpenAboutDialog;
            }
        });
    });

    event
}

/// Merender isi Kotak **Dokumen & Kertas** yang ringkas (tanpa tombol duplikat Baru/Ubah Kertas/Zoom).
pub fn show_document_box_contents(ui: &mut egui::Ui, document: Option<&Document>) -> PanelEvent {
    let event = PanelEvent::None;

    let Some(document) = document else {
        ui.add_space(4.0);
        ui.label(RichText::new(tr("panel.no_doc")).color(theme::text_secondary()));
        return event;
    };

    egui::ScrollArea::vertical()
        .id_salt("document_box_scroll")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let (px_w, px_h) = document.pixel_dimensions();
            let area = document.printable_area_mm();
            let m = document.settings.margins;

            egui::Grid::new("doc_properties_grid")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr("panel.doc.name")).small().weak());
                    ui.label(RichText::new(&document.settings.name).small());
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.paper")).small().weak());
                    ui.label(
                        RichText::new(format!(
                            "{} ({})",
                            document.settings.preset.short_name(),
                            document.settings.orientation.label()
                        ))
                        .small(),
                    );
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.size")).small().weak());
                    ui.label(
                        RichText::new(format!(
                            "{:.1} × {:.1} mm",
                            document.width_mm(),
                            document.height_mm()
                        ))
                        .small(),
                    );
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.resolution")).small().weak());
                    ui.label(
                        RichText::new(format!(
                            "{} DPI • {} ({px_w} × {px_h} px)",
                            document.settings.dpi,
                            document.settings.color_mode.label()
                        ))
                        .small(),
                    );
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.margin")).small().weak());
                    if m.is_uniform() {
                        ui.label(
                            RichText::new(format!(
                                "{:.1} mm ({})",
                                m.top,
                                tr("panel.doc.margin_uniform")
                            ))
                            .small(),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "T:{:.1} B:{:.1} L:{:.1} R:{:.1} mm",
                                m.top, m.bottom, m.left, m.right
                            ))
                            .small(),
                        );
                    }
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.printable")).small().weak());
                    ui.label(
                        RichText::new(format!("{:.1} × {:.1} mm", area.width, area.height)).small(),
                    );
                    ui.end_row();
                });
        });

    event
}

/// Merender isi Kotak **Layer** modular:
/// - Bagian atas/tengah: kotak ganti nama cepat + daftar layer yang bisa di-scroll.
/// - Bagian paling bawah (footer tetap ala Photoshop): 6 tombol aksi (Impor, Teks, Naik, Turun, Duplikat, Hapus).
#[allow(clippy::too_many_arguments)]
pub fn show_layer_box_contents(
    ui: &mut egui::Ui,
    document: Option<&Document>,
    textures: &HashMap<TextureCacheKey, TextureHandle>,
    selected_layers: &[LayerId],
    color_session: Option<&ColorSessionState>,
    rename_draft: &mut Option<(LayerId, String)>,
) -> PanelEvent {
    let mut event = PanelEvent::None;
    let primary_selected = selected_layers.last().copied();
    let select_mode = ui.input(|i| {
        LayerSelectMode::from_modifiers(i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift)
    });

    const FOOTER_BAR_HEIGHT: f32 = 44.0;
    let list_area_h = (ui.available_height() - FOOTER_BAR_HEIGHT).max(48.0);

    // =========================================================================
    // 1. DAFTAR LAYER (SCROLLABLE)
    // =========================================================================
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), list_area_h),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            let Some(document) = document else {
                *rename_draft = None;
                ui.add_space(6.0);
                ui.label(RichText::new(tr("panel.no_doc")).color(theme::text_secondary()));
                ui.add_space(4.0);
                ui.label(RichText::new(tr("panel.layer.no_doc")).small().weak());
                return;
            };

            // Kotak ganti nama cepat untuk 1 layer terpilih
            if selected_layers.len() == 1
                && let Some(sel_id) = primary_selected
                && let Some(layer) = document.layer_by_id(sel_id)
            {
                let draft_matches = rename_draft.as_ref().is_some_and(|(id, _)| *id == sel_id);
                if !draft_matches {
                    *rename_draft = Some((sel_id, layer.name.clone()));
                }
                if let Some((_, name_buf)) = rename_draft.as_mut() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("panel.layer.name_label")).small().weak());
                        let resp = ui
                            .add(egui::TextEdit::singleline(name_buf).desired_width(f32::INFINITY));
                        if resp.lost_focus() && *name_buf != layer.name {
                            event = PanelEvent::RenameLayer {
                                layer_id: sel_id,
                                new_name: name_buf.clone(),
                            };
                        }
                    });
                    ui.add_space(4.0);
                }
            } else {
                *rename_draft = None;
            }

            egui::ScrollArea::vertical()
                .id_salt("layer_list_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if document.layers.is_empty() {
                        egui::Frame::group(ui.style())
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    RichText::new(tr("panel.layer.empty"))
                                        .small()
                                        .color(theme::text_secondary()),
                                );
                            });
                    } else {
                        for layer in document.layers.iter().rev() {
                            let is_selected = selected_layers.contains(&layer.id);
                            let row_fill = if is_selected {
                                theme::accent_amber_fill()
                            } else {
                                theme::bg_layer_row()
                            };
                            let row_stroke = if is_selected {
                                egui::Stroke::new(1.0, theme::accent_amber_border())
                            } else {
                                egui::Stroke::new(1.0, theme::border_subtle())
                            };

                            egui::Frame::NONE
                                .fill(row_fill)
                                .stroke(row_stroke)
                                .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS))
                                .inner_margin(egui::Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (eye_icon, eye_col) = if layer.visible {
                                            (icons::EYE, theme::icon_emerald())
                                        } else {
                                            (icons::EYE_SLASH, theme::text_muted())
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(eye_icon)
                                                        .size(14.0)
                                                        .color(eye_col),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(if layer.visible {
                                                "Sembunyikan layer"
                                            } else {
                                                "Tampilkan layer"
                                            })
                                            .clicked()
                                        {
                                            event = PanelEvent::ToggleLayerVisibility {
                                                layer_id: layer.id,
                                                visible: !layer.visible,
                                            };
                                        }

                                        // Thumbnail Foto atau Ikon Teks
                                        let thumb_size = Vec2::splat(28.0);
                                        let (thumb_rect, thumb_resp) = ui
                                            .allocate_exact_size(thumb_size, egui::Sense::click());
                                        ui.painter().rect_filled(
                                            thumb_rect,
                                            3.0,
                                            theme::bg_input(),
                                        );
                                        if layer.is_placeholder() {
                                            ui.painter().rect_stroke(
                                                thumb_rect.shrink(1.0),
                                                3.0,
                                                egui::Stroke::new(1.0, theme::icon_cyan()),
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().text(
                                                thumb_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                icons::IMAGE_SQUARE,
                                                egui::FontId::proportional(15.0),
                                                theme::icon_cyan(),
                                            );
                                        } else if let Some(text_data) = layer.text_data() {
                                            let tc = Color32::from_rgba_unmultiplied(
                                                text_data.color[0],
                                                text_data.color[1],
                                                text_data.color[2],
                                                255,
                                            );
                                            let is_dark = (u16::from(text_data.color[0])
                                                + u16::from(text_data.color[1])
                                                + u16::from(text_data.color[2]))
                                                < 240;
                                            if is_dark {
                                                ui.painter().rect_filled(
                                                    thumb_rect,
                                                    2.0,
                                                    Color32::from_rgb(230, 232, 238),
                                                );
                                            }
                                            ui.painter().text(
                                                thumb_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                icons::TEXT_T,
                                                egui::FontId::proportional(16.0),
                                                tc,
                                            );
                                        } else if let Some(asset_id) = layer.image_asset_id() {
                                            let eff_color =
                                                effective_layer_color(layer, color_session);
                                            if let Some(tex) =
                                                lookup_layer_texture(textures, asset_id, eff_color)
                                            {
                                                let aspect = layer.aspect_ratio() as f32;
                                                let fit_size = if aspect >= 1.0 {
                                                    Vec2::new(
                                                        thumb_size.x,
                                                        (thumb_size.y / aspect).max(4.0),
                                                    )
                                                } else {
                                                    Vec2::new(
                                                        (thumb_size.x * aspect).max(4.0),
                                                        thumb_size.y,
                                                    )
                                                };
                                                let img_rect = egui::Rect::from_center_size(
                                                    thumb_rect.center(),
                                                    fit_size,
                                                );
                                                draw_transformed_image(
                                                    ui.painter(),
                                                    tex.id(),
                                                    img_rect,
                                                    layer.crop,
                                                    layer.rotation_quarter,
                                                    layer.flip_h,
                                                    layer.flip_v,
                                                );
                                            }
                                        }
                                        if thumb_resp.double_clicked() && layer.is_text() {
                                            event = PanelEvent::StartEditTextLayer(layer.id);
                                        } else if thumb_resp.clicked() {
                                            event = PanelEvent::SelectLayer {
                                                layer_id: layer.id,
                                                mode: select_mode,
                                            };
                                        }

                                        let subtitle = if layer.is_placeholder() {
                                            format!(
                                                "Placeholder • {:.1} × {:.1} mm",
                                                layer.width_mm, layer.height_mm
                                            )
                                        } else if let Some(text_data) = layer.text_data() {
                                            format!(
                                                "Teks • {:.0} pt ({:.0}×{:.0} mm)",
                                                text_data.font_size_pt,
                                                layer.width_mm,
                                                layer.height_mm
                                            )
                                        } else {
                                            let mut extra = String::new();
                                            if !layer.crop.is_full() {
                                                extra.push_str(" • Crop");
                                            }
                                            if !layer.color.is_neutral() {
                                                extra.push_str(" • Warna");
                                            }
                                            if layer.has_orientation_transform() {
                                                extra.push_str(" • Putar/Balik");
                                            }
                                            format!(
                                                "{:.1} × {:.1} mm{extra}",
                                                layer.width_mm, layer.height_mm
                                            )
                                        };

                                        // Perluas area klik ke seluruh ruang kosong antara thumbnail dan ikon gembok
                                        let mid_w = (ui.available_width() - 24.0).max(40.0);
                                        let mid_resp = ui
                                            .allocate_ui_with_layout(
                                                Vec2::new(mid_w, 30.0),
                                                egui::Layout::top_down(egui::Align::LEFT),
                                                |ui| {
                                                    ui.spacing_mut().item_spacing.y = 1.0;
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&layer.name)
                                                                .color(if layer.visible {
                                                                    theme::text_primary()
                                                                } else {
                                                                    theme::text_muted()
                                                                })
                                                                .strong(),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(subtitle).small().weak(),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                },
                                            )
                                            .response;
                                        let row_click = ui.interact(
                                            mid_resp.rect,
                                            ui.scope_id().with(("layer_row_click", layer.id.0)),
                                            egui::Sense::click(),
                                        );
                                        if row_click.double_clicked() && layer.is_text() {
                                            event = PanelEvent::StartEditTextLayer(layer.id);
                                        } else if row_click.clicked() {
                                            event = PanelEvent::SelectLayer {
                                                layer_id: layer.id,
                                                mode: select_mode,
                                            };
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let lock_icon = if layer.locked {
                                                    icons::LOCK_SIMPLE
                                                } else {
                                                    icons::LOCK_SIMPLE_OPEN
                                                };
                                                let lock_color = if layer.locked {
                                                    theme::icon_amber()
                                                } else {
                                                    theme::text_muted()
                                                };
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lock_icon)
                                                                .color(lock_color),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text(if layer.locked {
                                                        tr("menu.object.unlock")
                                                    } else {
                                                        tr("menu.object.lock")
                                                    })
                                                    .clicked()
                                                {
                                                    event = PanelEvent::ToggleLayerLocked {
                                                        layer_id: layer.id,
                                                        locked: !layer.locked,
                                                    };
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(3.0);
                        }
                    }
                });
        },
    );

    // =========================================================================
    // 2. BAR FOOTER AKSI LAYER: MASING-MASING TOMBOL TERPISAH & ROUNDED (DIANGKAT RAPI)
    // =========================================================================
    let has_doc = document.is_some();
    let has_sel = has_doc && !selected_layers.is_empty();
    let single_sel = if has_doc && selected_layers.len() == 1 {
        primary_selected
    } else {
        None
    };

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let btn_sz = Vec2::new(28.0, 26.0);
        let footer_btn =
            |ui: &mut egui::Ui, icon: &str, tint: Color32, enabled: bool, tip: String| -> bool {
                let (icon_col, fill, stroke) = if enabled {
                    (
                        tint,
                        theme::bg_control(),
                        egui::Stroke::new(1.0, theme::border_strong()),
                    )
                } else {
                    (
                        theme::icon_disabled(),
                        theme::bg_input(),
                        egui::Stroke::new(1.0, theme::border_subtle()),
                    )
                };
                let resp = ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(RichText::new(icon).size(14.5).color(icon_col))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(egui::CornerRadius::same(7))
                            .min_size(btn_sz),
                    )
                    .on_hover_text(&tip)
                    .on_disabled_hover_text(&tip);
                enabled && resp.clicked()
            };

        if footer_btn(
            ui,
            icons::IMAGES,
            theme::icon_emerald(),
            has_doc,
            format!(
                "{} ({})",
                tr("panel.layer.import_tip"),
                ShortcutAction::ImportPhotos.label()
            ),
        ) {
            event = PanelEvent::ImportPhotos;
        }
        if footer_btn(
            ui,
            icons::TEXT_T,
            theme::icon_violet(),
            has_doc,
            format!(
                "{} ({})",
                tr("panel.layer.text_tip"),
                ShortcutAction::ToolText.label()
            ),
        ) {
            event = PanelEvent::CreateTextAtCenter;
        }
        if footer_btn(
            ui,
            icons::IMAGE_SQUARE,
            theme::icon_cyan(),
            has_doc,
            format!(
                "{} ({})",
                tr("panel.layer.placeholder_tip"),
                ShortcutAction::AddPlaceholder.label()
            ),
        ) {
            event = PanelEvent::OpenPlaceholderDialog;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if footer_btn(
                ui,
                icons::TRASH,
                theme::icon_coral(),
                has_sel,
                format!(
                    "{} ({})",
                    tr("panel.layer.delete_tip"),
                    ShortcutAction::DeleteLayer.label()
                ),
            ) {
                event = PanelEvent::DeleteSelectedLayers;
            }
            if footer_btn(
                ui,
                icons::STACK_PLUS,
                theme::icon_amber(),
                has_sel,
                format!(
                    "{} ({})",
                    tr("panel.layer.duplicate_tip"),
                    ShortcutAction::DuplicateLayer.label()
                ),
            ) {
                event = PanelEvent::DuplicateSelectedLayers;
            }
            if footer_btn(
                ui,
                icons::ARROW_DOWN,
                theme::icon_sky(),
                single_sel.is_some(),
                tr("panel.layer.move_down_tip"),
            ) && let Some(id) = single_sel
            {
                event = PanelEvent::MoveLayerOrder {
                    layer_id: id,
                    delta: -1,
                };
            }
            if footer_btn(
                ui,
                icons::ARROW_UP,
                theme::icon_sky(),
                single_sel.is_some(),
                tr("panel.layer.move_up_tip"),
            ) && let Some(id) = single_sel
            {
                event = PanelEvent::MoveLayerOrder {
                    layer_id: id,
                    delta: 1,
                };
            }
        });
    });
    ui.add_space(2.0);

    event
}

/// Merender status bar di bagian bawah jendela.
#[allow(clippy::too_many_arguments)]
pub fn show_status_bar(
    ui: &mut egui::Ui,
    document: Option<&Document>,
    canvas: Option<&CanvasView>,
    active_tool: Tool,
    temp_pan_active: bool,
    free_transform_active: bool,
    crop_active: bool,
    color_active: bool,
    text_editing: bool,
    pending_load_jobs: usize,
    exporting_pdf: bool,
    printing_busy: bool,
    project_io_busy: bool,
    status_message: Option<&(String, bool)>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

        let tool_text = if temp_pan_active {
            format!(
                "{} {} ({TEMP_PAN_SHORTCUT_LABEL})",
                icons::HAND_PALM,
                tr("opt.badge.hand")
            )
        } else if crop_active {
            format!(
                "{} {} (Enter: {}, Esc: {})",
                icons::CROP,
                tr("opt.badge.crop"),
                tr("common.apply"),
                tr("common.cancel")
            )
        } else if color_active {
            format!(
                "{} {} (Enter: {}, Esc: {})",
                icons::SUN,
                tr("opt.badge.color"),
                tr("common.apply"),
                tr("common.cancel")
            )
        } else if text_editing {
            format!(
                "{} {} (Ctrl+Enter: {}, Esc: {})",
                icons::TEXT_T,
                tr("opt.badge.text"),
                tr("common.apply"),
                tr("common.cancel")
            )
        } else if free_transform_active {
            format!(
                "{} {} (Enter: {}, Esc: {})",
                icons::ARROWS_OUT,
                tr("opt.badge.transform"),
                tr("common.apply"),
                tr("common.cancel")
            )
        } else {
            format!(
                "{} {} ({})",
                active_tool.icon(),
                active_tool.name(),
                active_tool.shortcut().label()
            )
        };
        ui.label(RichText::new(tool_text).small());
        ui.separator();

        if let Some(doc) = document {
            let (px_w, px_h) = doc.pixel_dimensions();
            ui.label(
                RichText::new(format!(
                    "{}: {:.1} × {:.1} mm ({px_w} × {px_h} px @ {} DPI)",
                    doc.settings.preset.short_name(),
                    doc.width_mm(),
                    doc.height_mm(),
                    doc.settings.dpi
                ))
                .small(),
            );
        } else {
            ui.label(RichText::new(tr("panel.status.no_doc")).small().weak());
        }

        if printing_busy {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.printing")).small(),
            );
        } else if project_io_busy {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.project_io")).small(),
            );
        } else if exporting_pdf {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.exporting_pdf")).small(),
            );
        } else if pending_load_jobs > 0 {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.loading")).small(),
            );
        } else if let Some((msg, is_error)) = status_message {
            ui.separator();
            let color = if *is_error {
                Color32::from_rgb(245, 115, 115)
            } else {
                Color32::from_rgb(130, 210, 155)
            };
            ui.colored_label(color, RichText::new(msg).small());
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(c) = canvas {
                ui.label(
                    RichText::new(format!(
                        "{}: {:.0}%",
                        tr("panel.status.zoom"),
                        c.zoom_percent()
                    ))
                    .small()
                    .monospace(),
                );
                ui.separator();
                if let Some((x_mm, y_mm)) = c.cursor_mm {
                    ui.label(
                        RichText::new(format!("X: {x_mm:6.1} mm   Y: {y_mm:6.1} mm"))
                            .small()
                            .monospace(),
                    );
                } else {
                    ui.label(
                        RichText::new("X:    - mm   Y:    - mm")
                            .small()
                            .weak()
                            .monospace(),
                    );
                }
            }
        });
    });
}
