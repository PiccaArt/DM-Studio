//! Bar Opsi Alat modular di bawah Menu Bar (gaya Photoshop).
//! Setiap alat menampilkan pengaturannya sendiri di sini sehingga panel kanan
//! tetap bersih dan hanya fokus pada Dokumen & Kertas + daftar Layer.

use eframe::egui::{self, Color32, RichText};
use egui_phosphor::regular as icons;

use crate::core::color::{ColorAdjustments, MAX_ADJUSTMENT, MIN_ADJUSTMENT};
use crate::core::crop::CropPreset;
use crate::core::document::{Document, LayerId, MIN_LAYER_MM};
use crate::core::i18n::tr;
use crate::core::system_fonts::{rescan_system_fonts, system_font_catalog};
use crate::core::text::{MAX_FONT_SIZE_PT, MIN_FONT_SIZE_PT, TextAlign, TextLayerData};
use crate::core::units::current_display_unit;
use crate::ui::canvas::{
    CanvasView, ColorSessionState, CropSessionState, FreeTransformState, TextSessionState,
};
use crate::ui::fonts::{dropdown_preview_font_id, ensure_fonts_loaded_batch, text_font_id};
use crate::ui::panels::PanelEvent;
use crate::ui::shortcuts::{ShortcutAction, temp_pan_shortcut_label};
use crate::ui::theme;
use crate::ui::toolbar::Tool;

/// Merender Bar Opsi Alat horizontal tepat di bawah Menu Bar sesuai alat/mode aktif.
#[allow(clippy::too_many_arguments)]
pub fn show_tool_options_bar(
    ui: &mut egui::Ui,
    document: &Document,
    canvas: &CanvasView,
    active_tool: Tool,
    selected_layers: &[LayerId],
    free_transform: &mut Option<FreeTransformState>,
    crop_session: &mut Option<CropSessionState>,
    color_session: &mut Option<ColorSessionState>,
    text_session: &mut Option<TextSessionState>,
    default_text_style: &mut TextLayerData,
) -> PanelEvent {
    let mut event = PanelEvent::None;

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;

        // Prioritaskan sesi aktif (Crop / Warna / Ubah Ukuran / Teks), lalu alat terpilih.
        let is_focused = canvas.has_saved_focus_camera();
        if let Some(cs) = crop_session.as_mut() {
            event = show_crop_options(ui, cs, is_focused);
        } else if let Some(color_s) = color_session.as_mut() {
            event = show_color_options(ui, color_s, is_focused);
        } else if let Some(ft) = free_transform.as_mut() {
            event = show_free_transform_options(ui, ft, is_focused);
        } else if active_tool == Tool::Text || text_session.is_some() {
            event = show_text_options(ui, text_session, default_text_style);
        } else {
            match active_tool {
                Tool::Move => {
                    event = show_move_options(ui, document, selected_layers);
                }
                Tool::Hand => {
                    event = show_hand_options(ui, canvas);
                }
                Tool::Zoom => {
                    event = show_zoom_options(ui, canvas);
                }
                Tool::Crop => {
                    theme::draw_tool_badge(ui, &tr("opt.badge.crop"));
                    ui.separator();
                    ui.label(
                        RichText::new(tr("tool.crop"))
                            .small()
                            .color(theme::text_secondary()),
                    );
                }
                Tool::Brightness => {
                    theme::draw_tool_badge(ui, &tr("opt.badge.color"));
                    ui.separator();
                    ui.label(
                        RichText::new(tr("tool.brightness"))
                            .small()
                            .color(theme::text_secondary()),
                    );
                }
                Tool::Text => {}
            }
        }
    });

    event
}

/// Opsi untuk Alat Pindah (`V`).
fn show_move_options(
    ui: &mut egui::Ui,
    document: &Document,
    selected_layers: &[LayerId],
) -> PanelEvent {
    let mut event = PanelEvent::None;

    if selected_layers.is_empty() {
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::CLIPBOARD,
                tr("menu.edit.paste")
            )))
            .on_hover_text(format!(
                "{} ({})",
                tr("menu.edit.paste"),
                ShortcutAction::Paste.label()
            ))
            .clicked()
        {
            event = PanelEvent::PasteFromClipboard;
        }
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::IMAGE_SQUARE,
                tr("layer.meta.placeholder")
            )))
            .on_hover_text(format!(
                "{} ({})",
                tr("tool.placeholder"),
                ShortcutAction::AddPlaceholder.label()
            ))
            .clicked()
        {
            event = PanelEvent::OpenPlaceholderDialog;
        }
        if !document.layers.is_empty() {
            ui.separator();
            ui.label(
                RichText::new(tr("opt.move_hint"))
                    .small()
                    .color(theme::text_secondary()),
            );
        }
        return event;
    }

    if selected_layers.len() > 1 {
        ui.label(
            RichText::new(format!(
                "{} {}",
                selected_layers.len(),
                tr("opt.selected_count")
            ))
            .strong()
            .color(theme::accent_amber()),
        );
        ui.separator();
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::GRID_FOUR,
                tr("opt.auto_layout")
            )))
            .on_hover_text(format!(
                "{} ({})",
                tr("opt.auto_layout"),
                ShortcutAction::AutoLayout.label()
            ))
            .clicked()
        {
            event = PanelEvent::OpenAutoLayoutDialog;
        }
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::STACK_PLUS,
                tr("opt.duplicate")
            )))
            .on_hover_text(format!(
                "{} ({})",
                tr("opt.duplicate"),
                ShortcutAction::DuplicateLayer.label()
            ))
            .clicked()
        {
            event = PanelEvent::DuplicateSelectedLayers;
        }
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::TRASH,
                tr("opt.delete")
            )))
            .on_hover_text(format!(
                "{} ({})",
                tr("opt.delete"),
                ShortcutAction::DeleteLayer.label()
            ))
            .clicked()
        {
            event = PanelEvent::DeleteSelectedLayers;
        }
        ui.separator();
        if ui
            .add(theme::bar_button(tr("opt.deselect")))
            .on_hover_text(format!(
                "{} ({})",
                tr("opt.deselect"),
                ShortcutAction::DeselectAll.label()
            ))
            .clicked()
        {
            event = PanelEvent::DeselectAllLayers;
        }
        ui.label(RichText::new(tr("opt.multi_move_hint")).small().weak());
        return event;
    }

    let sel_id = selected_layers[0];
    let Some(layer) = document.layer_by_id(sel_id) else {
        return event;
    };

    let editable = !layer.locked;
    let aspect = layer.aspect_ratio();
    let unit = current_display_unit();
    let mut x_mm = layer.x_mm;
    let mut y_mm = layer.y_mm;
    let mut w_mm = layer.width_mm;
    let mut h_mm = layer.height_mm;
    let mut x_disp = unit.from_mm(x_mm);
    let mut y_disp = unit.from_mm(y_mm);
    let mut w_disp = unit.from_mm(w_mm);
    let mut h_disp = unit.from_mm(h_mm);
    let mut changed = false;

    ui.label(RichText::new("X").small().weak());
    if ui
        .add_enabled(
            editable,
            egui::DragValue::new(&mut x_disp)
                .speed(unit.drag_speed())
                .fixed_decimals(unit.decimals())
                .suffix(unit.suffix()),
        )
        .changed()
    {
        x_mm = unit.to_mm(x_disp);
        changed = true;
    }

    ui.label(RichText::new("Y").small().weak());
    if ui
        .add_enabled(
            editable,
            egui::DragValue::new(&mut y_disp)
                .speed(unit.drag_speed())
                .fixed_decimals(unit.decimals())
                .suffix(unit.suffix()),
        )
        .changed()
    {
        y_mm = unit.to_mm(y_disp);
        changed = true;
    }

    ui.separator();

    ui.label(RichText::new(tr("opt.w_short")).small().weak());
    if ui
        .add_enabled(
            editable,
            egui::DragValue::new(&mut w_disp)
                .speed(unit.drag_speed())
                .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
                .fixed_decimals(unit.decimals())
                .suffix(unit.suffix()),
        )
        .changed()
    {
        w_mm = unit.to_mm(w_disp).clamp(MIN_LAYER_MM, 2000.0);
        if layer.keep_aspect_ratio && aspect > 1e-6 {
            h_mm = (w_mm / aspect).max(MIN_LAYER_MM);
        }
        changed = true;
    }

    let link_icon = if layer.keep_aspect_ratio {
        icons::LINK_SIMPLE
    } else {
        icons::LINK_BREAK
    };
    if ui
        .selectable_label(layer.keep_aspect_ratio, link_icon)
        .on_hover_text(if layer.keep_aspect_ratio {
            tr("crop.link_on")
        } else {
            tr("crop.link_off")
        })
        .clicked()
    {
        event = PanelEvent::ToggleLayerKeepAspect {
            layer_id: sel_id,
            keep_aspect: !layer.keep_aspect_ratio,
        };
    }

    ui.label(RichText::new(tr("opt.h_short")).small().weak());
    if ui
        .add_enabled(
            editable,
            egui::DragValue::new(&mut h_disp)
                .speed(unit.drag_speed())
                .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
                .fixed_decimals(unit.decimals())
                .suffix(unit.suffix()),
        )
        .changed()
    {
        h_mm = unit.to_mm(h_disp).clamp(MIN_LAYER_MM, 2000.0);
        if layer.keep_aspect_ratio && aspect > 1e-6 {
            w_mm = (h_mm * aspect).max(MIN_LAYER_MM);
        }
        changed = true;
    }

    if changed {
        event = PanelEvent::TransformLayer {
            layer_id: sel_id,
            x_mm,
            y_mm,
            width_mm: w_mm,
            height_mm: h_mm,
        };
    }

    ui.separator();

    if ui
        .add_enabled(
            editable,
            theme::bar_button(format!("{} {}", icons::CROSSHAIR, tr("opt.center"))),
        )
        .on_hover_text(tr("tool.center"))
        .clicked()
    {
        event = PanelEvent::CenterLayerOnPaper(sel_id);
    }

    if ui
        .add_enabled(
            editable,
            theme::bar_button(format!(
                "{} {}",
                icons::ARROWS_OUT,
                tr("opt.free_transform")
            )),
        )
        .on_hover_text(format!(
            "{} ({})",
            tr("tool.free_transform"),
            ShortcutAction::FreeTransform.label()
        ))
        .clicked()
    {
        event = PanelEvent::StartFreeTransform(sel_id);
    }

    if layer.is_placeholder() {
        if ui
            .add_enabled(
                editable,
                theme::bar_button(format!("{} {}", icons::IMAGES, tr("opt.fill_from_file"))),
            )
            .on_hover_text(tr("menu.object.fill_placeholder"))
            .clicked()
        {
            event = PanelEvent::FillPlaceholderFromFile(sel_id);
        }
        if ui
            .add_enabled(
                editable,
                theme::bar_button(format!("{} {}", icons::CLIPBOARD, tr("opt.paste_to_slot"))),
            )
            .on_hover_text(format!(
                "{} ({})",
                tr("menu.photo.paste"),
                ShortcutAction::Paste.label()
            ))
            .clicked()
        {
            event = PanelEvent::PasteFromClipboard;
        }
    } else if layer.is_text() {
        if ui
            .add_enabled(
                editable,
                theme::bar_button(format!("{} {}", icons::PENCIL_SIMPLE, tr("opt.edit_text"))),
            )
            .on_hover_text(format!(
                "{} ({})",
                tr("opt.edit_text"),
                ShortcutAction::ToolText.label()
            ))
            .clicked()
        {
            event = PanelEvent::StartEditTextLayer(sel_id);
        }
    } else {
        if ui
            .add_enabled(
                editable,
                theme::bar_button(format!("{} {}", icons::CROP, tr("opt.crop"))),
            )
            .on_hover_text(format!(
                "{} ({})",
                tr("tool.crop"),
                ShortcutAction::ToolCrop.label()
            ))
            .clicked()
        {
            event = PanelEvent::StartCrop(sel_id);
        }
        if ui
            .add_enabled(
                editable,
                theme::bar_button(format!("{} {}", icons::SUN, tr("opt.color"))),
            )
            .on_hover_text(format!(
                "{} ({})",
                tr("tool.brightness"),
                ShortcutAction::ToolBrightness.label()
            ))
            .clicked()
        {
            event = PanelEvent::StartColorAdjust(sel_id);
        }
        if !layer.crop.is_full()
            && ui
                .add_enabled(
                    editable,
                    theme::bar_button(format!(
                        "{} {}",
                        icons::ARROW_COUNTER_CLOCKWISE,
                        tr("opt.reset_crop")
                    )),
                )
                .clicked()
        {
            event = PanelEvent::ResetLayerCrop(sel_id);
        }
        if !layer.color.is_neutral()
            && ui
                .add_enabled(
                    editable,
                    theme::bar_button(format!(
                        "{} {}",
                        icons::ARROW_COUNTER_CLOCKWISE,
                        tr("opt.reset_color")
                    )),
                )
                .clicked()
        {
            event = PanelEvent::ResetLayerColor(sel_id);
        }
    }

    if layer.locked {
        ui.separator();
        ui.label(
            RichText::new(format!("{} {}", icons::LOCK_SIMPLE, tr("opt.locked")))
                .small()
                .color(Color32::from_rgb(235, 175, 80)),
        );
    }

    event
}

/// Opsi untuk Mode Ubah Ukuran Bebas (`Ctrl+T`).
fn show_free_transform_options(
    ui: &mut egui::Ui,
    ft: &mut FreeTransformState,
    is_focused: bool,
) -> PanelEvent {
    let mut event = PanelEvent::None;

    theme::draw_tool_badge(ui, &tr("opt.badge.transform"));
    ui.separator();

    let current_ratio = if ft.height_mm > 1e-6 {
        ft.width_mm / ft.height_mm
    } else {
        1.0
    };
    let unit = current_display_unit();
    let mut input_w = unit.from_mm(ft.width_mm);
    let mut input_h = unit.from_mm(ft.height_mm);

    ui.label(RichText::new(tr("opt.w_short")).small().weak());
    let w_resp = ui.add(
        egui::DragValue::new(&mut input_w)
            .speed(unit.drag_speed())
            .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
            .fixed_decimals(unit.decimals())
            .suffix(unit.suffix()),
    );

    let link_icon = if ft.link_aspect {
        icons::LINK_SIMPLE
    } else {
        icons::LINK_BREAK
    };
    if ui
        .selectable_label(ft.link_aspect, link_icon)
        .on_hover_text(if ft.link_aspect {
            tr("crop.link_on")
        } else {
            tr("crop.link_off")
        })
        .clicked()
    {
        ft.link_aspect = !ft.link_aspect;
    }

    ui.label(RichText::new(tr("opt.h_short")).small().weak());
    let h_resp = ui.add(
        egui::DragValue::new(&mut input_h)
            .speed(unit.drag_speed())
            .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
            .fixed_decimals(unit.decimals())
            .suffix(unit.suffix()),
    );

    if w_resp.changed() {
        ft.width_mm = unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0);
        if ft.link_aspect {
            ft.height_mm = (ft.width_mm / current_ratio).clamp(MIN_LAYER_MM, 2000.0);
        }
    } else if h_resp.changed() {
        ft.height_mm = unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0);
        if ft.link_aspect {
            ft.width_mm = (ft.height_mm * current_ratio).clamp(MIN_LAYER_MM, 2000.0);
        }
    }

    ui.separator();
    if ui
        .add(theme::confirm_bar_button(format!(
            "{} {}",
            icons::CHECK,
            tr("common.apply")
        )))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.apply"),
            ShortcutAction::Confirm.label()
        ))
        .clicked()
    {
        event = PanelEvent::ConfirmFreeTransform;
    }
    if ui
        .add(theme::cancel_bar_button(tr("common.cancel")))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.cancel"),
            ShortcutAction::Cancel.label()
        ))
        .clicked()
    {
        event = PanelEvent::CancelFreeTransform;
    }
    if focus_toggle_button(ui, is_focused) {
        event = PanelEvent::ToggleFocusActiveEdit;
    }

    event
}

/// Opsi modular untuk Alat Crop (`C`) — seluruh preset Pas Foto & 2R–10R Jumbo + L/Link/T.
fn show_crop_options(ui: &mut egui::Ui, cs: &mut CropSessionState, is_focused: bool) -> PanelEvent {
    let mut event = PanelEvent::None;

    theme::draw_tool_badge(ui, &tr("opt.badge.crop"));
    ui.separator();

    let unit = current_display_unit();
    // Dropdown preset lengkap (Umum, Pas Foto, 2R–10R Jumbo)
    let combo_label = if let Some((cw, ch)) = cs.custom_size_mm {
        format!(
            "{} ({})",
            tr("paper.custom"),
            unit.format_compact_dims(cw, ch)
        )
    } else {
        cs.preset.detailed_label()
    };
    egui::ComboBox::from_id_salt("crop_options_preset_combo")
        .width(195.0)
        .selected_text(combo_label)
        .show_ui(ui, |ui| {
            ui.label(RichText::new(tr("crop.section.general")).small().weak());
            for &preset in CropPreset::general_presets() {
                let active = cs.custom_size_mm.is_none() && cs.preset == preset;
                if ui
                    .selectable_label(active, preset.detailed_label())
                    .clicked()
                {
                    cs.set_preset(preset);
                }
            }
            ui.separator();
            ui.label(RichText::new(tr("crop.section.id_photo")).small().weak());
            for &preset in CropPreset::pas_foto_presets() {
                let active = cs.custom_size_mm.is_none() && cs.preset == preset;
                if ui
                    .selectable_label(active, preset.detailed_label())
                    .clicked()
                {
                    cs.set_preset(preset);
                }
            }
            ui.separator();
            ui.label(RichText::new(tr("crop.section.print_r")).small().weak());
            for &preset in CropPreset::r_series_presets() {
                let active = cs.custom_size_mm.is_none() && cs.preset == preset;
                if ui
                    .selectable_label(active, preset.detailed_label())
                    .clicked()
                {
                    cs.set_preset(preset);
                }
            }
        });

    // Input L, Link/Unlink, T
    let (_, _, out_w, out_h) = cs.computed_result_rect_mm();
    let mut input_w = unit.from_mm(out_w);
    let mut input_h = unit.from_mm(out_h);
    let current_ratio = if out_h > 1e-6 { out_w / out_h } else { 1.0 };

    ui.label(RichText::new(tr("opt.w_short")).small().weak());
    let w_resp = ui.add(
        egui::DragValue::new(&mut input_w)
            .speed(unit.drag_speed())
            .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
            .fixed_decimals(unit.decimals())
            .suffix(unit.suffix()),
    );

    let link_icon = if cs.link_size_ratio {
        icons::LINK_SIMPLE
    } else {
        icons::LINK_BREAK
    };
    if ui
        .selectable_label(cs.link_size_ratio, link_icon)
        .on_hover_text(if cs.link_size_ratio {
            tr("crop.link_on")
        } else {
            tr("crop.link_off")
        })
        .clicked()
    {
        cs.link_size_ratio = !cs.link_size_ratio;
    }

    ui.label(RichText::new(tr("opt.h_short")).small().weak());
    let h_resp = ui.add(
        egui::DragValue::new(&mut input_h)
            .speed(unit.drag_speed())
            .range(unit.from_mm(MIN_LAYER_MM)..=unit.from_mm(2000.0))
            .fixed_decimals(unit.decimals())
            .suffix(unit.suffix()),
    );

    if w_resp.changed() {
        let w_mm = unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0);
        let final_h = if cs.link_size_ratio {
            (w_mm / current_ratio).clamp(MIN_LAYER_MM, 2000.0)
        } else {
            unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0)
        };
        cs.set_custom_size_mm(w_mm, final_h);
    } else if h_resp.changed() {
        let h_mm = unit.to_mm(input_h).clamp(MIN_LAYER_MM, 2000.0);
        let final_w = if cs.link_size_ratio {
            (h_mm * current_ratio).clamp(MIN_LAYER_MM, 2000.0)
        } else {
            unit.to_mm(input_w).clamp(MIN_LAYER_MM, 2000.0)
        };
        cs.set_custom_size_mm(final_w, h_mm);
    }

    if cs.preset != CropPreset::Free || cs.custom_size_mm.is_some() {
        let orient_text = if cs.landscape {
            tr("opt.landscape")
        } else {
            tr("opt.portrait")
        };
        if ui
            .add(theme::bar_button(format!("{} {orient_text}", icons::SWAP)))
            .on_hover_text(format!(
                "{} ↔ {} ({})",
                tr("opt.portrait"),
                tr("opt.landscape"),
                ShortcutAction::SwapCropOrientation.label()
            ))
            .clicked()
        {
            cs.toggle_orientation();
        }
    }

    if cs.preset.base_size_mm().is_some() && cs.custom_size_mm.is_none() {
        ui.checkbox(&mut cs.apply_preset_size, tr("opt.print_size"));
    }

    ui.separator();
    if ui
        .add(theme::confirm_bar_button(format!(
            "{} {}",
            icons::CHECK,
            tr("common.apply")
        )))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.apply"),
            ShortcutAction::Confirm.label()
        ))
        .clicked()
    {
        event = PanelEvent::ConfirmCrop;
    }
    if ui
        .add(theme::cancel_bar_button(tr("common.cancel")))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.cancel"),
            ShortcutAction::Cancel.label()
        ))
        .clicked()
    {
        event = PanelEvent::CancelCrop;
    }
    let crop_layer_id = cs.layer_id;
    if ui
        .add(theme::bar_button(format!(
            "{} {}",
            icons::ARROW_COUNTER_CLOCKWISE,
            tr("opt.full_photo")
        )))
        .on_hover_text(tr("menu.photo.crop_reset"))
        .clicked()
    {
        event = PanelEvent::ResetLayerCrop(crop_layer_id);
    }
    if focus_toggle_button(ui, is_focused) {
        event = PanelEvent::ToggleFocusActiveEdit;
    }

    event
}

/// Opsi modular untuk Alat Kecerahan, Kontras, dan Saturasi (`B`).
fn show_color_options(
    ui: &mut egui::Ui,
    color_s: &mut ColorSessionState,
    is_focused: bool,
) -> PanelEvent {
    let mut event = PanelEvent::None;

    theme::draw_tool_badge(ui, &tr("opt.badge.color"));
    ui.separator();

    ui.spacing_mut().slider_width = 95.0;

    ui.label(RichText::new(tr("opt.brightness")).small().weak());
    ui.add(
        egui::Slider::new(
            &mut color_s.adjustments.brightness,
            MIN_ADJUSTMENT..=MAX_ADJUSTMENT,
        )
        .fixed_decimals(0),
    );

    ui.label(RichText::new(tr("opt.contrast")).small().weak());
    ui.add(
        egui::Slider::new(
            &mut color_s.adjustments.contrast,
            MIN_ADJUSTMENT..=MAX_ADJUSTMENT,
        )
        .fixed_decimals(0),
    );

    ui.label(RichText::new(tr("opt.saturation")).small().weak());
    ui.add(
        egui::Slider::new(
            &mut color_s.adjustments.saturation,
            MIN_ADJUSTMENT..=MAX_ADJUSTMENT,
        )
        .fixed_decimals(0),
    );

    ui.separator();
    if ui.add(theme::bar_button(tr("opt.grayscale"))).clicked() {
        color_s.adjustments.saturation = MIN_ADJUSTMENT;
    }
    if ui
        .add(theme::bar_button(format!(
            "{} {}",
            icons::ARROW_COUNTER_CLOCKWISE,
            tr("common.reset")
        )))
        .on_hover_text(tr("menu.photo.color_reset"))
        .clicked()
    {
        color_s.adjustments = ColorAdjustments::neutral();
    }

    ui.separator();
    if ui
        .add(theme::confirm_bar_button(format!(
            "{} {}",
            icons::CHECK,
            tr("common.apply")
        )))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.apply"),
            ShortcutAction::Confirm.label()
        ))
        .clicked()
    {
        event = PanelEvent::ConfirmColorAdjust;
    }
    if ui
        .add(theme::cancel_bar_button(tr("common.cancel")))
        .on_hover_text(format!(
            "{} ({})",
            tr("common.cancel"),
            ShortcutAction::Cancel.label()
        ))
        .clicked()
    {
        event = PanelEvent::CancelColorAdjust;
    }
    if focus_toggle_button(ui, is_focused) {
        event = PanelEvent::ToggleFocusActiveEdit;
    }

    event
}

/// Tombol manual 1-klik **Fokus / Kembali** di Bar Opsi Alat saat mode Crop, Warna, atau Ubah Ukuran.
fn focus_toggle_button(ui: &mut egui::Ui, is_focused: bool) -> bool {
    let p = theme::palette();
    let btn = if is_focused {
        egui::Button::new(
            RichText::new(format!("{} {}", icons::CORNERS_IN, tr("opt.focus_back")))
                .size(11.5)
                .strong()
                .color(p.accent_amber),
        )
        .fill(p.accent_amber_soft)
        .stroke(egui::Stroke::new(1.0, p.accent_amber_border))
        .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS))
        .min_size(egui::Vec2::new(0.0, theme::BAR_BTN_HEIGHT))
    } else {
        theme::bar_button(format!("{} {}", icons::CORNERS_OUT, tr("opt.focus")))
    };
    ui.add(btn)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("opt.focus_tip"))
        .clicked()
}

/// Dropdown pemilih **Font Family** bergaya CorelDRAW (ringkas, pratinjau huruf asli per baris
/// dengan *virtualized lazy loading*, dan kotak sampel *live* `AaBbYyZz` saat hover).
/// Dipakai bersama di Bar Opsi Alat Teks, Bar Konteks Melayang Teks, dan Dialog Polaroid.
pub fn show_font_family_picker(
    ui: &mut egui::Ui,
    combo_id: &str,
    font_family: &mut String,
    mut on_select_face: impl FnMut(&crate::core::system_fonts::SystemFontFace),
    preview_sample: Option<&str>,
    combo_width: f32,
) {
    let p = theme::palette();
    let catalog = system_font_catalog();
    let filter_mem_id = ui.scope_id().with((combo_id, "font_search_filter"));
    let hover_mem_id = ui.scope_id().with((combo_id, "font_hover_preview"));

    let mut font_filter: String = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(filter_mem_id).unwrap_or_default());
    let mut hovered_family: Option<String> = ui
        .ctx()
        .data_mut(|d| d.get_temp::<Option<String>>(hover_mem_id).unwrap_or(None));

    let popup_w = 278.0_f32;
    let selected_disp = font_family.clone();

    let combo_resp = egui::ComboBox::from_id_salt(combo_id)
        .width(combo_width)
        .height(340.0)
        .selected_text(&selected_disp)
        .show_ui(ui, |ui| {
            ui.set_min_width(popup_w);
            ui.set_max_width(popup_w);

            // Baris pencarian + jumlah font + segarkan
            let q_trim = font_filter.trim().to_ascii_lowercase();
            let filtered: Vec<&crate::core::system_fonts::SystemFontFamily> = catalog
                .families
                .iter()
                .filter(|fam| q_trim.is_empty() || fam.name.to_ascii_lowercase().contains(&q_trim))
                .collect();

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.add_sized(
                    egui::Vec2::new(popup_w - 76.0, 22.0),
                    egui::TextEdit::singleline(&mut font_filter)
                        .hint_text(tr("text.font.search_hint")),
                );
                ui.label(
                    RichText::new(format!("{}", filtered.len()))
                        .size(10.5)
                        .monospace()
                        .color(p.text_muted),
                );
                if ui
                    .add_sized(
                        egui::Vec2::new(24.0, 22.0),
                        theme::bar_button(icons::ARROWS_CLOCKWISE),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr("text.font.rescan_tip"))
                    .clicked()
                {
                    let _ = rescan_system_fonts();
                }
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);

            // Daftar font virtualized (hanya memuat font yang sedang tampil di layar -> tetap ringan!)
            let row_h = 25.0_f32;
            let mut hovered_this_frame: Option<String> = None;

            egui::ScrollArea::vertical()
                .id_salt((combo_id, "font_list_scroll"))
                .max_height(206.0)
                .auto_shrink([false, false])
                .show_rows(ui, row_h, filtered.len(), |ui, row_range| {
                    // Batch-load semua font yang sedang tampak di viewport dalam 1 kali pemanggilan
                    let batch_reqs: Vec<(&str, &str)> = row_range
                        .clone()
                        .filter_map(|idx| filtered.get(idx))
                        .map(|fam| (fam.name.as_str(), fam.default_style()))
                        .collect();
                    ensure_fonts_loaded_batch(ui.ctx(), &batch_reqs);

                    for idx in row_range {
                        let Some(fam) = filtered.get(idx) else {
                            continue;
                        };
                        let is_selected = font_family.eq_ignore_ascii_case(&fam.name);
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::Vec2::new(ui.available_width(), row_h),
                            egui::Sense::click(),
                        );
                        let is_hovered = row_resp.hovered();
                        if is_hovered {
                            hovered_this_frame = Some(fam.name.clone());
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        let painter = ui.painter();
                        if is_selected {
                            painter.rect_filled(
                                row_rect,
                                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                                p.accent_amber_fill,
                            );
                        } else if is_hovered {
                            painter.rect_filled(
                                row_rect,
                                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                                p.bg_control_hover,
                            );
                        }

                        // Kiri: nama font dirender memakai bentuk huruf asli font tersebut
                        let sample_font =
                            dropdown_preview_font_id(&fam.name, fam.default_style(), 13.5);
                        let main_col = if is_selected {
                            p.accent_amber
                        } else {
                            p.text_primary
                        };
                        let left_clip = egui::Rect::from_min_max(
                            egui::Pos2::new(row_rect.min.x + 6.0, row_rect.min.y),
                            egui::Pos2::new(row_rect.max.x - 84.0, row_rect.max.y),
                        );
                        painter.with_clip_rect(left_clip).text(
                            egui::Pos2::new(left_clip.min.x, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &fam.name,
                            sample_font,
                            main_col,
                        );

                        // Kanan: nama bersih berukuran kecil (membantu saat font bergaya dekoratif/simbol)
                        let right_clip = egui::Rect::from_min_max(
                            egui::Pos2::new(row_rect.max.x - 80.0, row_rect.min.y),
                            egui::Pos2::new(row_rect.max.x - 5.0, row_rect.max.y),
                        );
                        painter.with_clip_rect(right_clip).text(
                            egui::Pos2::new(right_clip.max.x, row_rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            &fam.name,
                            egui::FontId::proportional(9.5),
                            p.text_muted,
                        );

                        if row_resp.clicked() {
                            let def_style = fam.default_style();
                            if let Some(face) = fam
                                .faces
                                .iter()
                                .find(|f| f.style == def_style)
                                .or_else(|| fam.faces.first())
                            {
                                on_select_face(face);
                            } else {
                                *font_family = fam.name.clone();
                            }
                            ui.close();
                        }
                    }
                });

            if hovered_this_frame.is_some() {
                hovered_family = hovered_this_frame;
            }

            // Kotak Pratinjau Sampel Ringkas di bagian bawah dropdown (ala CorelDRAW)
            ui.add_space(4.0);
            let preview_fam_name = hovered_family.as_deref().unwrap_or(font_family.as_str());
            let preview_style_name = catalog
                .find_family(preview_fam_name)
                .map(|f| f.default_style())
                .unwrap_or("Regular");
            let preview_font = text_font_id(ui.ctx(), preview_fam_name, preview_style_name, 20.0);

            let sample_text = preview_sample
                .and_then(|s| s.lines().find(|l| !l.trim().is_empty()))
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .unwrap_or("AaBbYyZz 0123");

            let (box_rect, _) =
                ui.allocate_exact_size(egui::Vec2::new(popup_w, 48.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(
                box_rect,
                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                p.bg_input,
            );
            painter.rect_stroke(
                box_rect,
                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                egui::Stroke::new(1.0, p.border_subtle),
                egui::StrokeKind::Inside,
            );

            // Garis panduan baseline halus (ala CorelDRAW, sangat lembut)
            let base_y = box_rect.min.y + 28.0;
            painter.line_segment(
                [
                    egui::Pos2::new(box_rect.min.x + 6.0, base_y),
                    egui::Pos2::new(box_rect.max.x - 6.0, base_y),
                ],
                egui::Stroke::new(0.6, p.border_subtle),
            );

            let text_clip = box_rect.shrink2(egui::Vec2::new(8.0, 2.0));
            painter.with_clip_rect(text_clip).text(
                egui::Pos2::new(text_clip.min.x, box_rect.min.y + 18.0),
                egui::Align2::LEFT_CENTER,
                sample_text,
                preview_font,
                p.text_primary,
            );
            painter.with_clip_rect(text_clip).text(
                egui::Pos2::new(text_clip.min.x, box_rect.max.y - 8.0),
                egui::Align2::LEFT_CENTER,
                format!("{preview_fam_name} ({preview_style_name})"),
                egui::FontId::proportional(9.5),
                p.text_muted,
            );
        });

    if combo_resp.inner.is_none() {
        hovered_family = None;
    }

    ui.ctx()
        .data_mut(|d| d.insert_temp(filter_mem_id, font_filter));
    ui.ctx()
        .data_mut(|d| d.insert_temp(hover_mem_id, hovered_family));
}

/// Opsi modular untuk Alat Teks (`T`).
fn show_text_options(
    ui: &mut egui::Ui,
    text_session: &mut Option<TextSessionState>,
    default_style: &mut TextLayerData,
) -> PanelEvent {
    let mut event = PanelEvent::None;

    theme::draw_tool_badge(ui, &tr("opt.badge.text"));
    ui.separator();

    let style: &mut TextLayerData = if let Some(ts) = text_session.as_mut() {
        &mut ts.data
    } else {
        default_style
    };

    // 1. Pilihan Font Family Sistem Real-Time dengan sampel huruf nyata ala CorelDRAW
    let catalog = system_font_catalog();
    let sample_owned = style.content.clone();
    let cur_style = style.font_style.clone();
    let mut picked_face: Option<(String, String, u16, bool)> = None;
    show_font_family_picker(
        ui,
        "text_font_family_combo",
        &mut style.font_family,
        |face| {
            // Pertahankan gaya aktif (mis. Bold/Italic) bila tersedia pada keluarga baru
            let target = catalog
                .find_family(&face.family)
                .and_then(|fam| {
                    fam.faces
                        .iter()
                        .find(|f| f.style.eq_ignore_ascii_case(&cur_style))
                })
                .unwrap_or(face);
            picked_face = Some((
                target.family.clone(),
                target.style.clone(),
                target.weight,
                target.is_italic,
            ));
        },
        Some(sample_owned.as_str()),
        185.0,
    );
    if let Some((fam, st, w, it)) = picked_face {
        style.apply_font_face(fam, st, w, it);
    }

    // 2. Kolom Dropdown Font Style Asli di sebelah kanan Font Family (Regular / Bold / Black / Narrow / Italic / ...)
    let available_faces = catalog
        .find_family(&style.font_family)
        .map(|f| f.faces.as_slice())
        .unwrap_or(&[]);
    let has_multiple_styles = available_faces.len() > 1;
    let current_style_label = if available_faces.is_empty() {
        style.font_style.clone()
    } else if let Some(exact) = available_faces
        .iter()
        .find(|f| f.style.eq_ignore_ascii_case(&style.font_style))
    {
        exact.style.clone()
    } else {
        available_faces[0].style.clone()
    };

    ui.add_enabled_ui(has_multiple_styles, |ui| {
        egui::ComboBox::from_id_salt("text_font_style_combo")
            .width(136.0)
            .selected_text(&current_style_label)
            .show_ui(ui, |ui| {
                for face in available_faces {
                    let selected = style.font_style.eq_ignore_ascii_case(&face.style);
                    if ui.selectable_label(selected, &face.style).clicked() {
                        style.apply_font_face(
                            face.family.clone(),
                            face.style.clone(),
                            face.weight,
                            face.is_italic,
                        );
                    }
                }
            });
    });

    // 3. Ukuran Font (pt)
    ui.add(
        egui::DragValue::new(&mut style.font_size_pt)
            .speed(0.5)
            .range(MIN_FONT_SIZE_PT..=MAX_FONT_SIZE_PT)
            .fixed_decimals(0)
            .suffix(" pt"),
    );

    ui.separator();

    // Perataan Kiri / Tengah / Kanan
    for (align, icon) in [
        (TextAlign::Left, icons::TEXT_ALIGN_LEFT),
        (TextAlign::Center, icons::TEXT_ALIGN_CENTER),
        (TextAlign::Right, icons::TEXT_ALIGN_RIGHT),
    ] {
        if ui
            .selectable_label(style.alignment == align, icon)
            .on_hover_text(align.label())
            .clicked()
        {
            style.alignment = align;
        }
    }

    ui.separator();

    // Pemilih warna teks kustom (membuka Dialog Color Picker 4 mode) + 3 tombol cepat
    let active_swatch = Color32::from_rgba_unmultiplied(
        style.color[0],
        style.color[1],
        style.color[2],
        style.color[3],
    );
    let (sw_rect, sw_resp) =
        ui.allocate_exact_size(egui::Vec2::new(34.0, 20.0), egui::Sense::click());
    ui.painter().rect_filled(
        sw_rect,
        egui::CornerRadius::same(theme::CONTROL_RADIUS),
        active_swatch,
    );
    let sw_border = if sw_resp.hovered() {
        egui::Stroke::new(1.5, theme::accent_amber())
    } else {
        egui::Stroke::new(1.0, theme::border_strong())
    };
    ui.painter().rect_stroke(
        sw_rect,
        egui::CornerRadius::same(theme::CONTROL_RADIUS),
        sw_border,
        egui::StrokeKind::Inside,
    );
    if sw_resp.on_hover_text(tr("cp.window_title")).clicked() {
        event = PanelEvent::OpenTextColorPicker(style.color);
    }

    for (label, rgba) in [
        ("Hitam", [20, 20, 20, 255]),
        ("Putih", [255, 255, 255, 255]),
        ("Merah", [210, 32, 32, 255]),
    ] {
        let swatch = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
        if ui
            .add(
                egui::Button::new(" ")
                    .fill(swatch)
                    .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS))
                    .min_size(egui::Vec2::splat(18.0)),
            )
            .on_hover_text(format!("Warna {label}"))
            .clicked()
        {
            style.color = rgba;
        }
    }

    // Jika sedang mengedit, sinkronkan style default agar teks berikutnya memakai gaya yang sama
    if let Some(ts) = text_session.as_ref() {
        default_style.font_family = ts.data.font_family.clone();
        default_style.font_style = ts.data.font_style.clone();
        default_style.font_size_pt = ts.data.font_size_pt;
        default_style.bold = ts.data.bold;
        default_style.italic = ts.data.italic;
        default_style.alignment = ts.data.alignment;
        default_style.color = ts.data.color;
    }

    ui.separator();
    if text_session.is_some() {
        if ui
            .add(theme::confirm_bar_button(format!(
                "{} {}",
                icons::CHECK,
                tr("common.apply")
            )))
            .on_hover_text(format!("{} (Ctrl+Enter)", tr("common.apply")))
            .clicked()
        {
            event = PanelEvent::ConfirmTextEdit;
        }
        if ui
            .add(theme::cancel_bar_button(tr("common.cancel")))
            .on_hover_text(format!(
                "{} ({})",
                tr("common.cancel"),
                ShortcutAction::Cancel.label()
            ))
            .clicked()
        {
            event = PanelEvent::CancelTextEdit;
        }
    } else {
        if ui
            .add(theme::bar_button(format!(
                "{} {}",
                icons::PLUS,
                tr("opt.add_text_center")
            )))
            .on_hover_text(tr("menu.text.add_center"))
            .clicked()
        {
            event = PanelEvent::CreateTextAtCenter;
        }
        ui.label(RichText::new(tr("opt.or_click_paper")).small().weak());
    }

    event
}

/// Opsi untuk Alat Geser (`H`).
fn show_hand_options(ui: &mut egui::Ui, canvas: &CanvasView) -> PanelEvent {
    let mut event = PanelEvent::None;
    theme::draw_tool_badge(ui, &tr("opt.badge.hand"));
    ui.separator();
    event = show_zoom_controls_inline(ui, canvas, event);
    ui.separator();
    ui.label(
        RichText::new(format!(
            "{} • {}",
            tr("tool.hand"),
            temp_pan_shortcut_label()
        ))
        .small()
        .color(theme::text_secondary()),
    );
    event
}

/// Opsi untuk Alat Zoom (`Z`).
fn show_zoom_options(ui: &mut egui::Ui, canvas: &CanvasView) -> PanelEvent {
    let mut event = PanelEvent::None;
    theme::draw_tool_badge(ui, &tr("opt.badge.zoom"));
    ui.separator();
    event = show_zoom_controls_inline(ui, canvas, event);
    ui.separator();
    ui.label(RichText::new(tr("tool.zoom")).small().weak());
    event
}

fn show_zoom_controls_inline(
    ui: &mut egui::Ui,
    canvas: &CanvasView,
    mut event: PanelEvent,
) -> PanelEvent {
    if ui
        .add(theme::bar_button(icons::MINUS))
        .on_hover_text(format!(
            "{} ({})",
            tr("menu.view.zoom_out"),
            ShortcutAction::ZoomOut.label()
        ))
        .clicked()
    {
        event = PanelEvent::ZoomOut;
    }
    ui.label(
        RichText::new(format!("{:.0}%", canvas.zoom_percent()))
            .small()
            .monospace(),
    );
    if ui
        .add(theme::bar_button(icons::PLUS))
        .on_hover_text(format!(
            "{} ({})",
            tr("menu.view.zoom_in"),
            ShortcutAction::ZoomIn.label()
        ))
        .clicked()
    {
        event = PanelEvent::ZoomIn;
    }
    if ui
        .add(theme::bar_button(tr("opt.zoom_fit")))
        .on_hover_text(format!(
            "{} ({})",
            tr("tabbar.zoom_fit_tip"),
            ShortcutAction::ZoomFit.label()
        ))
        .clicked()
    {
        event = PanelEvent::ZoomFit;
    }
    if ui
        .add(theme::bar_button(tr("opt.zoom_100")))
        .on_hover_text(format!(
            "{} ({})",
            tr("menu.view.zoom_100"),
            ShortcutAction::ZoomActual.label()
        ))
        .clicked()
    {
        event = PanelEvent::ZoomActual;
    }
    event
}
