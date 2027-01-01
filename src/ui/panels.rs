//! Menu bar atas, panel kanan bersih (hanya Dokumen & Kertas di atas + Layer di bawah),
//! serta status bar bawah. Semua opsi alat berada di `tool_options_bar.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText, TextureHandle, Vec2};
use egui_phosphor::regular as icons;

use crate::core::command::CommandManager;
use crate::core::document::{
    CutMarksStyle, Document, Layer, LayerId, LayerLabelColor, LayerSelectMode, PaperPreset,
};
use crate::core::i18n::{Language, current_language, tr};
use crate::core::layout::LayerAlignment;
use crate::core::recent::RecentProjectEntry;
use crate::core::units::{DisplayUnit, current_display_unit};
use crate::ui::canvas::{
    CanvasView, ColorSessionState, TextureCacheKey, draw_transformed_image, effective_layer_color,
    lookup_layer_texture,
};
use crate::ui::shortcuts::{ShortcutAction, temp_pan_shortcut_label};
use crate::ui::theme;
use crate::ui::toolbar::Tool;
use crate::ui::welcome_screen::WelcomeTab;
use crate::ui::workspace::{PanelId, WorkspaceLayout};

/// State sementara saat pengguna menahan & menyeret baris layer naik-turun ala Photoshop.
#[derive(Debug, Clone)]
pub struct LayerDragState {
    /// Semua layer yang ikut dipindahkan (1 layer atau seluruh layer terpilih sekaligus).
    pub moving_layers: Vec<LayerId>,
    /// Indeks visual baris asal yang dipegang (0 = paling atas) untuk sensitivitas arah seret.
    pub source_vis_idx: usize,
    /// Posisi awal saat tombol kiri mouse mulai ditekan (untuk ambang geser 3.5 px).
    pub press_pos: egui::Pos2,
    /// Menjadi `true` setelah kursor bergeser melewati ambang agar klik biasa tidak terganggu.
    pub active: bool,
    /// Label ringkas untuk badge melayang saat menyeret.
    pub drag_label: String,
}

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
    OpenPolaroidAddDialog,
    OpenPolaroidEditSelected,
    OpenBlendingOptions(LayerId),
    OpenBlendingOptionsSelected,
    CopyLayerStyle(LayerId),
    PasteLayerStyle(Vec<LayerId>),
    ClearLayerStyle(Vec<LayerId>),
    SetLayersLabelColor {
        layer_ids: Vec<LayerId>,
        color: LayerLabelColor,
    },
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
    ToggleFocusActiveEdit,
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
    ReorderLayers {
        layer_ids: Vec<LayerId>,
        insert_index: usize,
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
    ToggleFullscreen,
    ToggleTransformations,
    CycleDisplayUnit,
    ToggleRulers,
    ToggleGuides,
    ToggleLockGuides,
    OpenNewGuideDialog,
    ClearAllGuides,
    OpenAboutDialog,
    CheckForUpdates,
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

/// Membantu membuat tombol menu bertanda centang (`✓`) dengan label pintasan rata kanan.
fn menu_toggle_item(
    ui: &mut egui::Ui,
    checked: bool,
    icon: &str,
    label: &str,
    shortcut: Option<ShortcutAction>,
) -> bool {
    let mark = if checked { icons::CHECK } else { "  " };
    let mut button = egui::Button::new(format!("{mark} {icon}  {label}"));
    if let Some(sc) = shortcut {
        button = button.shortcut_text(sc.label());
    }
    let resp = ui.add(button);
    if resp.clicked() {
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
                    let active_unit_lbl = current_display_unit().short_label();
                    if menu_toggle_item(
                        ui,
                        c.show_margin_guides,
                        icons::RECTANGLE_DASHED,
                        &tr("menu.view.margins"),
                        None,
                    ) {
                        c.show_margin_guides = !c.show_margin_guides;
                    }
                    if menu_toggle_item(
                        ui,
                        c.show_rulers,
                        icons::RULER,
                        &format!("{} ({active_unit_lbl})", tr("menu.view.rulers_label")),
                        Some(ShortcutAction::ToggleRulers),
                    ) {
                        c.show_rulers = !c.show_rulers;
                    }
                    if menu_toggle_item(
                        ui,
                        c.show_floating_context_bar,
                        icons::SLIDERS_HORIZONTAL,
                        &tr("menu.view.floating_bar"),
                        None,
                    ) {
                        c.show_floating_context_bar = !c.show_floating_context_bar;
                    }
                    if menu_toggle_item(
                        ui,
                        c.auto_zoom_focus_on_edit,
                        icons::MAGNIFYING_GLASS_PLUS,
                        &tr("menu.view.auto_zoom_focus"),
                        None,
                    ) {
                        c.auto_zoom_focus_on_edit = !c.auto_zoom_focus_on_edit;
                    }
                    ui.separator();
                    if menu_toggle_item(
                        ui,
                        c.show_guides,
                        icons::ALIGN_CENTER_HORIZONTAL,
                        &tr("menu.view.show_guides"),
                        Some(ShortcutAction::ToggleGuides),
                    ) {
                        c.show_guides = !c.show_guides;
                    }
                    if menu_toggle_item(
                        ui,
                        c.lock_guides,
                        icons::LOCK_SIMPLE,
                        &tr("menu.view.lock_guides"),
                        Some(ShortcutAction::ToggleLockGuides),
                    ) {
                        c.lock_guides = !c.lock_guides;
                    }
                    if menu_toggle_item(
                        ui,
                        c.snap_to_guides,
                        icons::MAGNET_STRAIGHT,
                        &tr("menu.view.snap_guides"),
                        None,
                    ) {
                        c.snap_to_guides = !c.snap_to_guides;
                    }
                    if menu_item(
                        ui,
                        icons::PLUS_CIRCLE,
                        &tr("menu.view.new_guide"),
                        Some(ShortcutAction::NewGuide),
                        true,
                    ) {
                        event = PanelEvent::OpenNewGuideDialog;
                    }
                    let has_guides = ctx.document.is_some_and(|d| !d.guides.is_empty());
                    if menu_item(
                        ui,
                        icons::TRASH,
                        &tr("menu.view.clear_guides"),
                        None,
                        has_guides,
                    ) {
                        event = PanelEvent::ClearAllGuides;
                    }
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
                            if menu_item(ui, icon, &align.label(), None, has_selection) {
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
                if menu_item(
                    ui,
                    icons::FRAME_CORNERS,
                    &tr("menu.object.add_polaroid"),
                    Some(ShortcutAction::AddPolaroid),
                    true,
                ) {
                    event = PanelEvent::OpenPolaroidAddDialog;
                }
                let can_edit_polaroid = selected_is_image || selected_is_placeholder;
                if menu_item(
                    ui,
                    icons::FRAME_CORNERS,
                    &tr("menu.object.edit_polaroid"),
                    None,
                    can_edit_polaroid,
                ) {
                    event = PanelEvent::OpenPolaroidEditSelected;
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
                let mut is_vis = workspace.state(panel_id).visible;
                let suffix = if panel_id == PanelId::Transformations {
                    "  (Alt+F7)"
                } else {
                    ""
                };
                if ui
                    .checkbox(
                        &mut is_vis,
                        format!("{}  {}{suffix}", panel_id.icon(), panel_id.title()),
                    )
                    .changed()
                {
                    if is_vis {
                        workspace.open_and_focus_docker(panel_id);
                    } else {
                        workspace.state_mut(panel_id).visible = false;
                    }
                }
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
            if menu_item(
                ui,
                icons::ARROWS_CLOCKWISE,
                &tr("menu.help.check_updates"),
                None,
                true,
            ) {
                event = PanelEvent::CheckForUpdates;
            }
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

                    let unit = current_display_unit();
                    ui.label(RichText::new(tr("panel.doc.size")).small().weak());
                    ui.label(
                        RichText::new(unit.format_dims(document.width_mm(), document.height_mm()))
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
                                "{} ({})",
                                unit.format_value(m.top),
                                tr("panel.doc.margin_uniform")
                            ))
                            .small(),
                        );
                    } else {
                        let d = unit.decimals();
                        ui.label(
                            RichText::new(format!(
                                "T:{:.d$} B:{:.d$} L:{:.d$} R:{:.d$} {}",
                                unit.from_mm(m.top),
                                unit.from_mm(m.bottom),
                                unit.from_mm(m.left),
                                unit.from_mm(m.right),
                                unit.short_label()
                            ))
                            .small(),
                        );
                    }
                    ui.end_row();

                    ui.label(RichText::new(tr("panel.doc.printable")).small().weak());
                    ui.label(RichText::new(unit.format_dims(area.width, area.height)).small());
                    ui.end_row();
                });
        });

    event
}

/// Merender isi Kotak **Layer** modular:
/// - Bagian atas/tengah: kotak ganti nama cepat + daftar layer yang bisa di-scroll & diseret naik-turun ala Photoshop.
/// - Bagian paling bawah (footer tetap ala Photoshop): 7 tombol aksi responsif.
#[allow(clippy::too_many_arguments)]
pub fn show_layer_box_contents(
    ui: &mut egui::Ui,
    document: Option<&Document>,
    textures: &HashMap<TextureCacheKey, TextureHandle>,
    selected_layers: &[LayerId],
    color_session: Option<&ColorSessionState>,
    has_copied_style: bool,
    rename_draft: &mut Option<(LayerId, String)>,
    layer_drag: &mut Option<LayerDragState>,
) -> PanelEvent {
    let mut event = PanelEvent::None;
    let primary_selected = selected_layers.last().copied();
    let select_mode = ui.input(|i| {
        LayerSelectMode::from_modifiers(i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift)
    });

    const FOOTER_BAR_HEIGHT: f32 = 38.0;
    let total_avail_h = ui.available_height();
    let list_area_h = (total_avail_h - FOOTER_BAR_HEIGHT).max(24.0);
    let avail_w = ui.available_width();

    // Nolkan jarak vertikal antar blok utama agar total tinggi (list + footer)
    // tepat sama dengan ruang yang tersedia tanpa pernah meluber melewati status bar.
    ui.spacing_mut().item_spacing.y = 0.0;

    // =========================================================================
    // 1. DAFTAR LAYER (SCROLLABLE + DRAG & DROP URUTAN ALA PHOTOSHOP)
    // =========================================================================
    ui.allocate_ui_with_layout(
        Vec2::new(avail_w, list_area_h),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let Some(document) = document else {
                *rename_draft = None;
                *layer_drag = None;
                ui.add_space(6.0);
                ui.label(RichText::new(tr("panel.no_doc")).color(theme::text_secondary()));
                ui.add_space(4.0);
                ui.label(RichText::new(tr("panel.layer.no_doc")).small().weak());
                return;
            };

            // Bersihkan state drag jika dokumen sudah punya <= 1 layer atau tombol Esc ditekan
            if document.layers.len() <= 1 || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *layer_drag = None;
            }

            // Aktifkan drag jika tombol kiri masih ditahan dan kursor bergeser >= 3.5 px
            let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
            let primary_down = ui.input(|i| i.pointer.primary_down());
            if let Some(drag) = layer_drag.as_mut()
                && !drag.active
                && primary_down
                && let Some(pos) = pointer_pos
                && pos.distance(drag.press_pos) >= 3.5
            {
                drag.active = true;
            }
            let drag_is_active = layer_drag.as_ref().is_some_and(|d| d.active);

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

            let scroll_max_h = ui.available_height().max(24.0);
            let mut row_rects: Vec<(usize, egui::Rect)> = Vec::new();
            let scroll_out = egui::ScrollArea::vertical()
                .id_salt("layer_list_scroll")
                .max_height(scroll_max_h)
                .scroll_source(egui::scroll_area::ScrollSource {
                    drag: egui::scroll_area::DragScroll::Never,
                    ..egui::scroll_area::ScrollSource::ALL
                })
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
                        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
                        for (vis_idx, layer) in document.layers.iter().rev().enumerate() {
                            let is_selected = selected_layers.contains(&layer.id);
                            let is_being_dragged = drag_is_active
                                && layer_drag
                                    .as_ref()
                                    .is_some_and(|d| d.moving_layers.contains(&layer.id));

                            let row_fill = if is_being_dragged {
                                theme::bg_input()
                            } else if is_selected {
                                theme::accent_amber_fill()
                            } else {
                                theme::bg_layer_row()
                            };
                            let row_stroke = if is_being_dragged {
                                egui::Stroke::new(1.0, theme::accent_amber())
                            } else if is_selected {
                                egui::Stroke::new(1.0, theme::accent_amber_border())
                            } else {
                                egui::Stroke::new(1.0, theme::border_subtle())
                            };

                            let mut eye_rect = egui::Rect::NOTHING;
                            let mut lock_rect = egui::Rect::NOTHING;

                            let frame_resp = egui::Frame::NONE
                                .fill(row_fill)
                                .stroke(row_stroke)
                                .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS))
                                .inner_margin(egui::Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (eye_icon, eye_col) = if layer.visible {
                                            (icons::EYE, theme::text_secondary())
                                        } else {
                                            (icons::EYE_SLASH, theme::icon_disabled())
                                        };
                                        let eye_resp = ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(eye_icon)
                                                        .size(14.0)
                                                        .color(eye_col),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(if layer.visible {
                                                tr("panel.layer.hide")
                                            } else {
                                                tr("panel.layer.show")
                                            });
                                        eye_rect = eye_resp.rect;
                                        if eye_resp.clicked() {
                                            event = PanelEvent::ToggleLayerVisibility {
                                                layer_id: layer.id,
                                                visible: !layer.visible,
                                            };
                                        }

                                        // Thumbnail Foto atau Ikon Teks (hanya visual; interaksi klik & seret ditangani penuh oleh seluruh kartu)
                                        let thumb_size = Vec2::splat(28.0);
                                        let (thumb_rect, _) = ui
                                            .allocate_exact_size(thumb_size, egui::Sense::hover());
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

                                        let unit = current_display_unit();
                                        let dim_text =
                                            unit.format_dims(layer.width_mm, layer.height_mm);
                                        let subtitle = if layer.is_placeholder() {
                                            if layer.polaroid.is_some() {
                                                format!(
                                                    "{} • {} • {dim_text}",
                                                    tr("layer.meta.polaroid"),
                                                    tr("layer.meta.placeholder")
                                                )
                                            } else {
                                                format!(
                                                    "{} • {dim_text}",
                                                    tr("layer.meta.placeholder")
                                                )
                                            }
                                        } else if let Some(text_data) = layer.text_data() {
                                            format!(
                                                "{} • {:.0} pt ({})",
                                                tr("layer.meta.text"),
                                                text_data.font_size_pt,
                                                unit.format_compact_dims(
                                                    layer.width_mm,
                                                    layer.height_mm
                                                )
                                            )
                                        } else {
                                            let mut extra = String::new();
                                            if layer.polaroid.is_some() {
                                                extra.push_str(" • ");
                                                extra.push_str(&tr("layer.meta.polaroid"));
                                            }
                                            if !layer.crop.is_full() {
                                                extra.push_str(" • ");
                                                extra.push_str(&tr("layer.meta.crop"));
                                            }
                                            if !layer.color.is_neutral() {
                                                extra.push_str(" • ");
                                                extra.push_str(&tr("layer.meta.color"));
                                            }
                                            if layer.has_orientation_transform() {
                                                extra.push_str(" • ");
                                                extra.push_str(&tr("layer.meta.transform"));
                                            }
                                            format!("{dim_text}{extra}")
                                        };

                                        let right_reserve = if layer.style.has_active_effects() {
                                            46.0
                                        } else {
                                            24.0
                                        };
                                        let mid_w =
                                            (ui.available_width() - right_reserve).max(40.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(mid_w, 30.0),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&layer.name)
                                                            .color(
                                                                if is_being_dragged
                                                                    || !layer.visible
                                                                {
                                                                    theme::text_muted()
                                                                } else {
                                                                    theme::text_primary()
                                                                },
                                                            )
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
                                        );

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
                                                let lock_resp = ui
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
                                                    });
                                                lock_rect = lock_resp.rect;
                                                if lock_resp.clicked() {
                                                    event = PanelEvent::ToggleLayerLocked {
                                                        layer_id: layer.id,
                                                        locked: !layer.locked,
                                                    };
                                                }
                                                if layer.style.has_active_effects() {
                                                    let fx_resp = ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("fx")
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .italics()
                                                                    .color(theme::accent_amber()),
                                                            )
                                                            .fill(
                                                                theme::palette().accent_amber_soft,
                                                            )
                                                            .stroke(egui::Stroke::new(
                                                                1.0,
                                                                theme::accent_amber_border(),
                                                            ))
                                                            .corner_radius(
                                                                egui::CornerRadius::same(3),
                                                            )
                                                            .min_size(Vec2::new(20.0, 17.0)),
                                                        )
                                                        .on_hover_cursor(
                                                            egui::CursorIcon::PointingHand,
                                                        )
                                                        .on_hover_text(tr(
                                                            "layer.ctx.blending_options",
                                                        ));
                                                    lock_rect = fx_resp.rect;
                                                    if fx_resp.clicked() {
                                                        event = PanelEvent::OpenBlendingOptions(
                                                            layer.id,
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });

                            // Penanda warna label layer bergaya Photoshop di tepi kiri kartu (area kolom mata)
                            let card_rect = frame_resp.response.rect;
                            if let Some(swatch) = theme::layer_label_swatch(layer.label_color) {
                                let bar_r = egui::Rect::from_min_max(
                                    egui::Pos2::new(card_rect.min.x + 1.0, card_rect.min.y + 1.5),
                                    egui::Pos2::new(card_rect.min.x + 4.5, card_rect.max.y - 1.5),
                                );
                                let cr = theme::CONTROL_RADIUS.saturating_sub(1);
                                ui.painter().rect_filled(
                                    bar_r,
                                    egui::CornerRadius {
                                        nw: cr,
                                        sw: cr,
                                        ne: 1,
                                        se: 1,
                                    },
                                    swatch,
                                );
                                if let Some(tint) = theme::layer_label_tint(layer.label_color) {
                                    let eye_tint_r = egui::Rect::from_min_max(
                                        egui::Pos2::new(
                                            card_rect.min.x + 4.5,
                                            card_rect.min.y + 1.5,
                                        ),
                                        egui::Pos2::new(
                                            (eye_rect.max.x + 3.0).min(card_rect.max.x - 1.5),
                                            card_rect.max.y - 1.5,
                                        ),
                                    );
                                    ui.painter().rect_filled(eye_tint_r, 0.0, tint);
                                }
                            }

                            // Satu area interaksi PENUH mencakup seluruh kartu layer (dari kanan ikon Mata
                            // sampai kiri ikon Gembok, tinggi penuh atas-bawah) tanpa area mati!
                            let drag_zone = egui::Rect::from_min_max(
                                egui::Pos2::new(
                                    (eye_rect.max.x + 2.0).min(card_rect.max.x),
                                    card_rect.min.y,
                                ),
                                egui::Pos2::new(
                                    (lock_rect.min.x - 2.0).max(card_rect.min.x),
                                    card_rect.max.y,
                                ),
                            );
                            let mut card_resp = ui.interact(
                                drag_zone,
                                ui.scope_id().with(("layer_card_drag", layer.id.0)),
                                egui::Sense::click_and_drag(),
                            );
                            if document.layers.len() > 1 && !drag_is_active {
                                card_resp = card_resp.on_hover_cursor(egui::CursorIcon::Grab);
                            }

                            // Klik kanan pada layer yang belum terpilih otomatis memilihnya dulu (ala Photoshop)
                            if card_resp.secondary_clicked() && !is_selected {
                                *layer_drag = None;
                                event = PanelEvent::SelectLayer {
                                    layer_id: layer.id,
                                    mode: LayerSelectMode::Single,
                                };
                            }

                            // Menu klik kanan Panel Layer ala Photoshop: Blending Options, Duplikat, Hapus, & Warna Label
                            let menu_target_ids: Vec<LayerId> = if is_selected {
                                selected_layers.to_vec()
                            } else {
                                vec![layer.id]
                            };
                            let menu_header = if menu_target_ids.len() > 1 {
                                format!("{} {}", menu_target_ids.len(), tr("opt.selected_count"))
                            } else {
                                layer.name.clone()
                            };
                            let active_label_color = common_label_color(document, &menu_target_ids);
                            let primary_has_style = layer.style.has_active_effects();
                            let any_target_has_style = menu_target_ids.iter().any(|id| {
                                document
                                    .layer_by_id(*id)
                                    .is_some_and(|l| l.style.has_active_effects())
                            });
                            card_resp.context_menu(|ui| {
                                if let Some(ctx_ev) = show_layer_context_menu(
                                    ui,
                                    layer.id,
                                    &menu_target_ids,
                                    &menu_header,
                                    active_label_color,
                                    primary_has_style,
                                    has_copied_style,
                                    any_target_has_style,
                                ) {
                                    event = ctx_ev;
                                }
                            });

                            // Mulai sesi seret urutan saat mouse kiri ditekan di area mana saja pada kartu layer
                            if document.layers.len() > 1
                                && layer_drag.is_none()
                                && (card_resp.drag_started_by(egui::PointerButton::Primary)
                                    || (primary_pressed
                                        && pointer_pos.is_some_and(|p| drag_zone.contains(p))))
                                && let Some(pos) = pointer_pos
                            {
                                let moving_layers = if is_selected && selected_layers.len() > 1 {
                                    selected_layers.to_vec()
                                } else {
                                    vec![layer.id]
                                };
                                let drag_label = if moving_layers.len() > 1 {
                                    format!("{} layer", moving_layers.len())
                                } else {
                                    layer.name.clone()
                                };
                                *layer_drag = Some(LayerDragState {
                                    moving_layers,
                                    source_vis_idx: vis_idx,
                                    press_pos: pos,
                                    active: card_resp.drag_started_by(egui::PointerButton::Primary),
                                    drag_label,
                                });
                            }

                            if !drag_is_active {
                                if card_resp.double_clicked() && layer.is_text() {
                                    event = PanelEvent::StartEditTextLayer(layer.id);
                                } else if card_resp.clicked() {
                                    event = PanelEvent::SelectLayer {
                                        layer_id: layer.id,
                                        mode: select_mode,
                                    };
                                }
                            }

                            row_rects.push((vis_idx, card_rect));
                            ui.add_space(3.0);
                        }
                    }

                    // Auto-scroll pelan saat menyeret mendekati tepi atas/bawah area daftar layer
                    if drag_is_active && let Some(pos) = pointer_pos {
                        let clip = ui.clip_rect();
                        const EDGE_ZONE: f32 = 22.0;
                        if pos.y < clip.top() + EDGE_ZONE && pos.y >= clip.top() - 30.0 {
                            ui.scroll_with_delta(Vec2::new(0.0, 6.0));
                            ui.ctx().request_repaint();
                        } else if pos.y > clip.bottom() - EDGE_ZONE && pos.y <= clip.bottom() + 30.0
                        {
                            ui.scroll_with_delta(Vec2::new(0.0, -6.0));
                            ui.ctx().request_repaint();
                        }
                    }
                });

            // Hitung target slot jatuhan (peka arah seret naik/turun), gambar garis indikator Amber & badge melayang
            if let Some(drag) = layer_drag.clone() {
                if drag.active {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    ui.ctx().request_repaint();
                    let total = document.layers.len();
                    let list_rect = scroll_out.inner_rect;

                    let (target_vis_slot, indicator_y) = if let Some(pos) = pointer_pos
                        && !row_rects.is_empty()
                    {
                        // Peka arah seret:
                        // - Seret ke bawah masuk 25% bagian atas kartu tetangga -> langsung pindah di bawahnya
                        // - Seret ke atas masuk 75% bagian bawah kartu tetangga -> langsung pindah di atasnya
                        let threshold_for = |vis_i: usize, rect: egui::Rect| -> f32 {
                            if vis_i > drag.source_vis_idx {
                                rect.top() + rect.height() * 0.25
                            } else if vis_i < drag.source_vis_idx {
                                rect.top() + rect.height() * 0.75
                            } else {
                                rect.center().y
                            }
                        };

                        let first_thresh = threshold_for(row_rects[0].0, row_rects[0].1);
                        if pos.y < first_thresh {
                            (0, row_rects[0].1.top() - 1.5)
                        } else {
                            let mut chosen_slot = total;
                            let mut chosen_y = row_rects
                                .last()
                                .map_or(list_rect.bottom(), |(_, r)| r.bottom() + 1.5);
                            for idx in 0..row_rects.len() {
                                let (vis_i, rect) = row_rects[idx];
                                if pos.y >= threshold_for(vis_i, rect) {
                                    chosen_slot = vis_i + 1;
                                    chosen_y = if let Some((_, next_rect)) = row_rects.get(idx + 1)
                                    {
                                        (rect.bottom() + next_rect.top()) * 0.5
                                    } else {
                                        rect.bottom() + 1.5
                                    };
                                }
                            }
                            (chosen_slot, chosen_y)
                        }
                    } else {
                        (drag.source_vis_idx, list_rect.top())
                    };

                    // Cek apakah posisi target benar-benar memindahkan layer (bukan posisi aslinya)
                    let is_same_spot_single = drag.moving_layers.len() == 1
                        && (target_vis_slot == drag.source_vis_idx
                            || target_vis_slot == drag.source_vis_idx + 1);

                    // Gambar garis tujuan horizontal Amber + titik ujung ala Photoshop
                    let clamped_y =
                        indicator_y.clamp(list_rect.top() + 1.0, list_rect.bottom() - 1.0);
                    let x_left = list_rect.left() + 4.0;
                    let x_right = list_rect.right() - 4.0;
                    let line_col = if is_same_spot_single {
                        theme::text_muted()
                    } else {
                        theme::accent_amber()
                    };
                    let p = ui.painter().with_clip_rect(list_rect.expand(4.0));
                    p.line_segment(
                        [
                            egui::Pos2::new(x_left, clamped_y),
                            egui::Pos2::new(x_right, clamped_y),
                        ],
                        egui::Stroke::new(if is_same_spot_single { 1.5 } else { 2.5 }, line_col),
                    );
                    if !is_same_spot_single {
                        p.circle_filled(egui::Pos2::new(x_left, clamped_y), 3.5, line_col);
                        p.circle_filled(egui::Pos2::new(x_right, clamped_y), 3.5, line_col);
                    }

                    // Badge melayang mengikuti kursor berisi nama / jumlah layer yang sedang dipindahkan
                    if let Some(pos) = pointer_pos {
                        egui::Area::new(egui::Id::unique("layer_drag_ghost_badge"))
                            .order(egui::Order::Tooltip)
                            .interactable(false)
                            .fixed_pos(pos + Vec2::new(14.0, 10.0))
                            .show(ui.ctx(), |ui| {
                                egui::Frame::NONE
                                    .fill(theme::bg_card())
                                    .stroke(egui::Stroke::new(1.0, theme::accent_amber_border()))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 4))
                                    .shadow(egui::epaint::Shadow {
                                        offset: [0, 4],
                                        blur: 10,
                                        spread: 0,
                                        color: Color32::from_black_alpha(140),
                                    })
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            ui.label(
                                                RichText::new(icons::LIST)
                                                    .size(12.0)
                                                    .color(theme::accent_amber()),
                                            );
                                            ui.label(
                                                RichText::new(&drag.drag_label)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(theme::text_primary()),
                                            );
                                        });
                                    });
                            });
                    }

                    // Saat mouse dilepas, kirim perintah ReorderLayers ke CommandManager
                    if !primary_down {
                        let insert_index = total.saturating_sub(target_vis_slot);
                        event = PanelEvent::ReorderLayers {
                            layer_ids: drag.moving_layers,
                            insert_index,
                        };
                        *layer_drag = None;
                    }
                } else if !primary_down {
                    // Mouse dilepas sebelum ambang geser 5 px -> bukan drag, bersihkan state
                    *layer_drag = None;
                }
            }
        },
    );

    // =========================================================================
    // 2. BAR FOOTER AKSI LAYER: RESPONSIF (AUTO MENYESUAIKAN LEBAR PANEL, ANTI TUMPUK)
    // =========================================================================
    let has_doc = document.is_some();
    let has_sel = has_doc && !selected_layers.is_empty();
    let single_sel = if has_doc && selected_layers.len() == 1 {
        primary_selected
    } else {
        None
    };

    ui.allocate_ui_with_layout(
        Vec2::new(avail_w, FOOTER_BAR_HEIGHT),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);

            // Garis pemisah tipis presisi (1 px) tanpa jarak berlebih
            let (sep_rect, _) =
                ui.allocate_exact_size(Vec2::new(avail_w, 1.0), egui::Sense::hover());
            ui.painter().hline(
                sep_rect.x_range(),
                sep_rect.center().y,
                egui::Stroke::new(1.0, theme::border_subtle()),
            );
            ui.add_space(6.0);

            // Hitung ukuran 6 tombol & jarak secara dinamis mengikuti lebar panel saat digeser
            const TOTAL_BTNS: f32 = 6.0;
            let gap = if avail_w >= 245.0 {
                5.0
            } else if avail_w >= 205.0 {
                3.5
            } else {
                2.5
            };
            let min_center_gap = if avail_w >= 245.0 { 10.0 } else { gap + 2.0 };
            let btn_w = ((avail_w - 4.0 * gap - min_center_gap) / TOTAL_BTNS)
                .floor()
                .clamp(18.0, 29.0);
            let btn_h = 26.0;
            let btn_sz = Vec2::new(btn_w, btn_h);
            let icon_size = if btn_w < 23.0 {
                12.0
            } else if btn_w < 26.0 {
                13.5
            } else {
                14.5
            };
            let used_w = TOTAL_BTNS * btn_w + 4.0 * gap;
            let center_gap = (avail_w - used_w).max(gap);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.spacing_mut().button_padding = Vec2::ZERO;

                let footer_btn = |ui: &mut egui::Ui,
                                  icon: &str,
                                  tint: Color32,
                                  enabled: bool,
                                  tip: String|
                 -> bool {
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
                        .add_enabled_ui(enabled, |ui| {
                            ui.add_sized(
                                btn_sz,
                                egui::Button::new(
                                    RichText::new(icon).size(icon_size).color(icon_col),
                                )
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS)),
                            )
                        })
                        .inner
                        .on_hover_text(&tip)
                        .on_disabled_hover_text(&tip);
                    enabled && resp.clicked()
                };

                let neutral_footer = theme::text_primary();
                // Grup Kiri (2 tombol tambah: Teks, Placeholder)
                if footer_btn(
                    ui,
                    icons::TEXT_T,
                    neutral_footer,
                    has_doc,
                    format!(
                        "{} ({})",
                        tr("panel.layer.text_tip"),
                        ShortcutAction::ToolText.label()
                    ),
                ) {
                    event = PanelEvent::CreateTextAtCenter;
                }
                ui.add_space(gap);
                if footer_btn(
                    ui,
                    icons::IMAGE_SQUARE,
                    neutral_footer,
                    has_doc,
                    format!(
                        "{} ({})",
                        tr("panel.layer.placeholder_tip"),
                        ShortcutAction::AddPlaceholder.label()
                    ),
                ) {
                    event = PanelEvent::OpenPlaceholderDialog;
                }

                // Jarak fleksibel di tengah (selalu memisahkan grup kiri & kanan tanpa tabrakan)
                ui.add_space(center_gap);

                // Grup Kanan (4 tombol urutan & edit: Naik, Turun, Duplikat, Hapus)
                if footer_btn(
                    ui,
                    icons::ARROW_UP,
                    neutral_footer,
                    single_sel.is_some(),
                    tr("panel.layer.move_up_tip"),
                ) && let Some(id) = single_sel
                {
                    event = PanelEvent::MoveLayerOrder {
                        layer_id: id,
                        delta: 1,
                    };
                }
                ui.add_space(gap);
                if footer_btn(
                    ui,
                    icons::ARROW_DOWN,
                    neutral_footer,
                    single_sel.is_some(),
                    tr("panel.layer.move_down_tip"),
                ) && let Some(id) = single_sel
                {
                    event = PanelEvent::MoveLayerOrder {
                        layer_id: id,
                        delta: -1,
                    };
                }
                ui.add_space(gap);
                if footer_btn(
                    ui,
                    icons::STACK_PLUS,
                    neutral_footer,
                    has_sel,
                    format!(
                        "{} ({})",
                        tr("panel.layer.duplicate_tip"),
                        ShortcutAction::DuplicateLayer.label()
                    ),
                ) {
                    event = PanelEvent::DuplicateSelectedLayers;
                }
                ui.add_space(gap);
                if footer_btn(
                    ui,
                    icons::TRASH,
                    neutral_footer,
                    has_sel,
                    format!(
                        "{} ({})",
                        tr("panel.layer.delete_tip"),
                        ShortcutAction::DeleteLayer.label()
                    ),
                ) {
                    event = PanelEvent::DeleteSelectedLayers;
                }
            });
        },
    );

    event
}

/// Mengembalikan warna label yang sama pada seluruh `target_ids`, atau `None` jika campuran.
fn common_label_color(document: &Document, target_ids: &[LayerId]) -> Option<LayerLabelColor> {
    let mut iter = target_ids
        .iter()
        .filter_map(|id| document.layer_by_id(*id))
        .map(|l| l.label_color);
    let first = iter.next()?;
    if iter.all(|c| c == first) {
        Some(first)
    } else {
        None
    }
}

/// Menu klik kanan ringkas pada kartu Panel Layer bergaya Photoshop:
/// **Blending Options...**, **Duplikat / Hapus Layer**, **Copy/Paste/Clear Layer Style**,
/// dan **Grid 2×4 Warna Label Layer**.
#[allow(clippy::too_many_arguments)]
fn show_layer_context_menu(
    ui: &mut egui::Ui,
    primary_id: LayerId,
    target_ids: &[LayerId],
    header_title: &str,
    active_color: Option<LayerLabelColor>,
    primary_has_style: bool,
    has_copied_style: bool,
    any_target_has_style: bool,
) -> Option<PanelEvent> {
    const MENU_W: f32 = 204.0;
    let mut chosen = None;

    ui.set_width(MENU_W);
    ui.set_max_width(MENU_W);
    ui.spacing_mut().item_spacing.y = 2.0;

    ui.add_sized(
        Vec2::new(MENU_W, 16.0),
        egui::Label::new(
            RichText::new(header_title)
                .size(10.5)
                .strong()
                .color(theme::text_secondary()),
        )
        .truncate(),
    );
    ui.add_space(1.0);

    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::SLIDERS_HORIZONTAL,
        theme::accent_amber(),
        &tr("layer.ctx.blending_options"),
        None,
        true,
    ) {
        chosen = Some(PanelEvent::OpenBlendingOptions(primary_id));
    }

    ui.separator();

    let is_multi = target_ids.len() > 1;
    let dup_label = if is_multi {
        tr("menu.edit.duplicate_multi")
    } else {
        tr("menu.edit.duplicate")
    };
    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::STACK_PLUS,
        theme::text_primary(),
        &dup_label,
        Some(ShortcutAction::DuplicateLayer.label()),
        true,
    ) {
        chosen = Some(PanelEvent::DuplicateSelectedLayers);
    }

    let del_label = if is_multi {
        tr("menu.edit.delete_multi")
    } else {
        tr("menu.edit.delete")
    };
    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::TRASH,
        theme::icon_coral(),
        &del_label,
        Some(ShortcutAction::DeleteLayer.label()),
        true,
    ) {
        chosen = Some(PanelEvent::DeleteSelectedLayers);
    }

    ui.separator();

    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::COPY,
        theme::text_secondary(),
        &tr("layer.ctx.copy_style"),
        None,
        primary_has_style,
    ) {
        chosen = Some(PanelEvent::CopyLayerStyle(primary_id));
    }
    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::CLIPBOARD,
        theme::text_secondary(),
        &tr("layer.ctx.paste_style"),
        None,
        has_copied_style,
    ) {
        chosen = Some(PanelEvent::PasteLayerStyle(target_ids.to_vec()));
    }
    if layer_ctx_action_row(
        ui,
        MENU_W,
        icons::ERASER,
        theme::text_secondary(),
        &tr("layer.ctx.clear_style"),
        None,
        any_target_has_style,
    ) {
        chosen = Some(PanelEvent::ClearLayerStyle(target_ids.to_vec()));
    }

    ui.separator();

    // Grid ringkas 2 kolom × 4 baris untuk 8 warna label layer ala Photoshop
    let gap = 4.0;
    let cell_w = ((MENU_W - gap) * 0.5).floor();
    for pair in LayerLabelColor::ALL.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &color in pair {
                let is_active = active_color == Some(color);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(cell_w, 22.0), egui::Sense::click());
                let hovered = resp.hovered();
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                let bg = if is_active {
                    theme::accent_amber_fill()
                } else if hovered {
                    theme::bg_control_hover()
                } else {
                    Color32::TRANSPARENT
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(theme::CONTROL_RADIUS),
                        bg,
                    );
                }
                if is_active {
                    ui.painter().rect_stroke(
                        rect,
                        egui::CornerRadius::same(theme::CONTROL_RADIUS),
                        egui::Stroke::new(1.0, theme::accent_amber_border()),
                        egui::StrokeKind::Inside,
                    );
                }

                let swatch_rect = egui::Rect::from_center_size(
                    egui::Pos2::new(rect.min.x + 11.0, rect.center().y),
                    Vec2::splat(10.0),
                );
                if let Some(swatch) = theme::layer_label_swatch(color) {
                    ui.painter()
                        .rect_filled(swatch_rect, egui::CornerRadius::same(2), swatch);
                    ui.painter().rect_stroke(
                        swatch_rect,
                        egui::CornerRadius::same(2),
                        egui::Stroke::new(1.0, Color32::from_black_alpha(60)),
                        egui::StrokeKind::Inside,
                    );
                } else {
                    ui.painter().rect_stroke(
                        swatch_rect,
                        egui::CornerRadius::same(2),
                        egui::Stroke::new(1.0, theme::border_strong()),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(swatch_rect.min.x + 2.0, swatch_rect.max.y - 2.0),
                            egui::Pos2::new(swatch_rect.max.x - 2.0, swatch_rect.min.y + 2.0),
                        ],
                        egui::Stroke::new(1.0, theme::text_muted()),
                    );
                }

                let text_clip = egui::Rect::from_min_max(
                    egui::Pos2::new(swatch_rect.max.x + 6.0, rect.min.y),
                    egui::Pos2::new(rect.max.x - 4.0, rect.max.y),
                );
                ui.painter().with_clip_rect(text_clip).text(
                    egui::Pos2::new(text_clip.min.x, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    tr(color.label_key()),
                    egui::FontId::proportional(11.5),
                    if is_active || hovered {
                        theme::text_primary()
                    } else {
                        theme::text_secondary()
                    },
                );

                if resp.clicked() {
                    chosen = Some(PanelEvent::SetLayersLabelColor {
                        layer_ids: target_ids.to_vec(),
                        color,
                    });
                    ui.close();
                }
            }
        });
    }

    chosen
}

/// Baris aksi ringkas & presisi di dalam menu klik kanan Panel Layer.
fn layer_ctx_action_row(
    ui: &mut egui::Ui,
    width: f32,
    icon: &str,
    icon_color: Color32,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(theme::CONTROL_RADIUS),
            theme::bg_control_hover(),
        );
    }

    let p = ui.painter();
    p.text(
        egui::Pos2::new(rect.min.x + 12.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(13.0),
        if enabled {
            icon_color
        } else {
            theme::icon_disabled()
        },
    );
    let label_max_x = if shortcut.is_some() {
        rect.max.x - 46.0
    } else {
        rect.max.x - 6.0
    };
    let label_clip = egui::Rect::from_min_max(
        egui::Pos2::new(rect.min.x + 25.0, rect.min.y),
        egui::Pos2::new(label_max_x, rect.max.y),
    );
    p.with_clip_rect(label_clip).text(
        egui::Pos2::new(label_clip.min.x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        if enabled {
            theme::text_primary()
        } else {
            theme::text_muted()
        },
    );
    if let Some(sc) = shortcut {
        p.text(
            egui::Pos2::new(rect.max.x - 6.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            sc,
            egui::FontId::proportional(11.0),
            theme::text_muted(),
        );
    }

    if enabled && resp.clicked() {
        ui.close();
        true
    } else {
        false
    }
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
    available_update: Option<&str>,
) -> bool {
    const FOOTER_FONT_SIZE: f32 = 11.5;
    let mut update_badge_clicked = false;

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;

        let tool_text = if temp_pan_active {
            format!(
                "{} {} ({})",
                icons::HAND_PALM,
                tr("opt.badge.hand"),
                temp_pan_shortcut_label()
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
        ui.label(RichText::new(tool_text).size(FOOTER_FONT_SIZE));
        ui.separator();

        let active_unit = current_display_unit();
        if let Some(doc) = document {
            let (px_w, px_h) = doc.pixel_dimensions();
            let preset_name = if doc.settings.preset == PaperPreset::Custom {
                tr("paper.custom")
            } else {
                doc.settings.preset.short_name().to_owned()
            };
            ui.label(
                RichText::new(format!(
                    "{preset_name}: {} ({px_w} × {px_h} px @ {} DPI)",
                    active_unit.format_dims(doc.width_mm(), doc.height_mm()),
                    doc.settings.dpi
                ))
                .size(FOOTER_FONT_SIZE),
            );
        } else {
            ui.label(
                RichText::new(tr("panel.status.no_doc"))
                    .size(FOOTER_FONT_SIZE)
                    .weak(),
            );
        }

        if printing_busy {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.printing")).size(FOOTER_FONT_SIZE),
            );
        } else if project_io_busy {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.project_io")).size(FOOTER_FONT_SIZE),
            );
        } else if exporting_pdf {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.exporting_pdf")).size(FOOTER_FONT_SIZE),
            );
        } else if pending_load_jobs > 0 {
            ui.separator();
            ui.spinner();
            ui.colored_label(
                Color32::from_rgb(120, 190, 255),
                RichText::new(tr("panel.status.loading")).size(FOOTER_FONT_SIZE),
            );
        } else if let Some((msg, is_error)) = status_message {
            ui.separator();
            let color = if *is_error {
                Color32::from_rgb(245, 115, 115)
            } else {
                Color32::from_rgb(130, 210, 155)
            };
            ui.colored_label(color, RichText::new(msg).size(FOOTER_FONT_SIZE));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(c) = canvas {
                ui.label(
                    RichText::new(format!(
                        "{}: {:.0}%",
                        tr("panel.status.zoom"),
                        c.zoom_percent()
                    ))
                    .size(FOOTER_FONT_SIZE)
                    .monospace(),
                );
                ui.separator();
                let unit_lbl = active_unit.short_label();
                if let Some((x_mm, y_mm)) = c.cursor_mm {
                    let coord_text = match active_unit {
                        DisplayUnit::Mm => format!("X: {x_mm:6.1} mm   Y: {y_mm:6.1} mm"),
                        DisplayUnit::Cm => {
                            format!("X: {:6.2} cm   Y: {:6.2} cm", x_mm / 10.0, y_mm / 10.0)
                        }
                        DisplayUnit::M => {
                            format!("X: {:6.3} m   Y: {:6.3} m", x_mm / 1000.0, y_mm / 1000.0)
                        }
                    };
                    ui.label(RichText::new(coord_text).size(FOOTER_FONT_SIZE).monospace());
                } else {
                    ui.label(
                        RichText::new(format!("X:    - {unit_lbl}   Y:    - {unit_lbl}"))
                            .size(FOOTER_FONT_SIZE)
                            .weak()
                            .monospace(),
                    );
                }
            }

            if let Some(new_ver) = available_update {
                if canvas.is_some() {
                    ui.separator();
                }
                let p = theme::palette();
                let badge = egui::Button::new(
                    RichText::new(format!(
                        "{}  {} {new_ver}",
                        icons::ARROW_CIRCLE_DOWN,
                        tr("update.status_badge")
                    ))
                    .size(11.0)
                    .strong()
                    .color(p.accent_amber),
                )
                .fill(p.accent_amber_soft)
                .stroke(egui::Stroke::new(1.0, p.accent_amber_border))
                .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS))
                .min_size(Vec2::new(0.0, 20.0));
                if ui
                    .add(badge)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    update_badge_clicked = true;
                }
            }
        });
    });

    update_badge_clicked
}
