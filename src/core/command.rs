//! Sistem command untuk setiap perubahan pada dokumen dan layer (pondasi undo/redo).
//! Semua perubahan dokumen wajib melalui `CommandManager`.

use crate::core::color::ColorAdjustments;
use crate::core::crop::{CropRect, compute_cover_crop_rect};
use crate::core::document::{
    CutMarksSettings, Document, DocumentError, DocumentSettings, GuideId, GuideLine,
    GuideOrientation, Layer, LayerId, LayerKind, LayerLabelColor, MIN_LAYER_MM,
};
use crate::core::effects::LayerStyle;
use crate::core::image_asset::{
    ImageAsset, ImageAssetId, ImageOrigin, LoadedImageData, compute_initial_layer_rect_mm,
};
use crate::core::layout::LayerAlignment;
use crate::core::polaroid::PolaroidFrame;
use crate::core::text::TextLayerData;
use crate::core::transform::{
    LayerTransformSpec, TransformOperation, compute_group_transform_steps,
};

/// Perintah yang dapat mengubah isi atau pengaturan dokumen.
#[derive(Debug, Clone)]
pub enum DocumentCommand {
    /// Membuat dokumen baru yang menggantikan dokumen aktif.
    #[allow(dead_code)]
    CreateNewDocument(DocumentSettings),
    /// Memperbarui pengaturan kertas, orientasi, margin, atau DPI dokumen aktif.
    UpdateDocumentSettings(DocumentSettings),
    /// Menambahkan satu atau beberapa gambar sebagai layer baru di kertas.
    AddImageLayers {
        items: Vec<LoadedImageData>,
        anchor_center_mm: Option<(f64, f64)>,
    },
    /// Menempel salinan satu atau beberapa layer internal (dari Ctrl+C / Ctrl+X).
    PasteCopiedLayers {
        layers: Vec<Layer>,
        assets: Vec<ImageAsset>,
    },
    /// Menghapus satu atau beberapa layer sekaligus dalam 1 langkah Undo.
    RemoveLayers { layer_ids: Vec<LayerId> },
    /// Memindahkan & mengubah ukuran satu layer dalam satuan milimeter.
    TransformLayer {
        layer_id: LayerId,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// Menggeser satu atau beberapa layer sekaligus sebesar `(dx_mm, dy_mm)` dalam 1 langkah Undo.
    MoveLayersDelta {
        layer_ids: Vec<LayerId>,
        dx_mm: f64,
        dy_mm: f64,
    },
    /// Menduplikasi satu atau beberapa layer terpilih sekaligus dalam 1 langkah Undo.
    DuplicateLayers { layer_ids: Vec<LayerId> },
    /// Mengubah visibilitas layer (tampil / tersembunyi).
    SetLayerVisibility { layer_id: LayerId, visible: bool },
    /// Mengubah status kunci layer.
    SetLayerLocked { layer_id: LayerId, locked: bool },
    /// Mengubah kunci rasio aspek layer.
    SetLayerKeepAspect {
        layer_id: LayerId,
        keep_aspect: bool,
    },
    /// Mengganti nama layer.
    RenameLayer { layer_id: LayerId, new_name: String },
    /// Mengubah urutan tumpukan layer (`delta > 0` naik ke atas, `delta < 0` turun ke bawah).
    MoveLayerOrder { layer_id: LayerId, delta: isize },
    /// Memindahkan layer langsung ke paling atas (`to_top = true`) atau paling bawah (`to_top = false`).
    MoveLayerOrderExtreme { layer_id: LayerId, to_top: bool },
    /// Memindahkan satu atau beberapa layer sekaligus ke posisi slot target (`0..=layers.len()` sebelum penghapusan).
    ReorderLayers {
        layer_ids: Vec<LayerId>,
        insert_index: usize,
    },
    /// Memutar satu atau beberapa layer secara non-destruktif (`quarter_cw`: 1=90° CW, 2=180°, 3=90° CCW).
    RotateLayers {
        layer_ids: Vec<LayerId>,
        quarter_cw: u8,
    },
    /// Membalik satu atau beberapa layer secara non-destruktif (horizontal / vertikal).
    FlipLayers {
        layer_ids: Vec<LayerId>,
        horizontal: bool,
    },
    /// Meratakan satu atau beberapa layer terpilih sekaligus dalam 1 langkah Undo.
    AlignLayers {
        placements: Vec<(LayerId, f64, f64)>,
        alignment: LayerAlignment,
    },
    /// Menerapkan transformasi panel **Transformations** (Posisi, Putar 90°, Skala/Cermin, Ukuran)
    /// beserta duplikasi berantai (`copies`) dalam 1 langkah Undo/Redo.
    ApplyTransformations {
        layer_ids: Vec<LayerId>,
        operation: TransformOperation,
        copies: usize,
    },
    /// Menerapkan crop non-destruktif beserta posisi & ukuran barunya (mm).
    ApplyLayerCrop {
        layer_id: LayerId,
        crop: CropRect,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// Mengembalikan foto ke kondisi utuh (tanpa crop).
    ResetLayerCrop {
        layer_id: LayerId,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// Mengatur penyesuaian Kecerahan, Kontras, dan Saturasi layer secara non-destruktif.
    SetLayerColorAdjustments {
        layer_id: LayerId,
        color: ColorAdjustments,
    },
    /// Menambahkan layer teks baru ke kertas.
    AddTextLayer {
        text: TextLayerData,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// Memperbarui isi, posisi, font, ukuran, warna, atau perataan layer teks.
    UpdateTextLayer {
        layer_id: LayerId,
        text: TextLayerData,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// Menerapkan posisi baru banyak layer sekaligus hasil Susun Otomatis.
    ApplyShelfAutoLayout {
        placements: Vec<(LayerId, f64, f64)>,
    },
    /// Memperbanyak satu layer terpilih menjadi grid dari awal (memindahkan layer asal ke slot 0).
    ApplyGridRepeatLayer {
        source_layer_id: LayerId,
        positions_mm: Vec<(f64, f64)>,
    },
    /// Menambahkan salinan duplikat dari layer acuan ke daftar posisi kosong tanpa memindahkan layer asal.
    AppendGridCopies {
        source_layer_id: LayerId,
        new_positions_mm: Vec<(f64, f64)>,
    },
    /// Mengubah pengaturan Garis Potong dokumen.
    SetCutMarks(CutMarksSettings),
    /// Menambahkan satu atau beberapa bingkai Placeholder foto siap pakai pada posisi tertentu.
    AddPlaceholderLayers {
        preset_label: String,
        width_mm: f64,
        height_mm: f64,
        positions_mm: Vec<(f64, f64)>,
    },
    /// Mengisi satu bingkai Placeholder dengan foto secara otomatis (auto-crop Cover proporsional).
    FillPlaceholderWithImage {
        placeholder_id: LayerId,
        item: LoadedImageData,
    },
    /// Mengosongkan layer foto kembali menjadi bingkai Placeholder dengan ukuran mm yang sama.
    ClearLayerToPlaceholder {
        layer_id: LayerId,
        preset_label: String,
    },
    /// Mendaftarkan foto ke baki aset dokumen (`document.assets`) tanpa langsung menambah layer di kanvas.
    RegisterImageAssets { items: Vec<LoadedImageData> },
    /// Mengisi Placeholder (atau mengganti foto slot) memakai aset yang sudah terdaftar di baki Foto & Aset.
    FillPlaceholderWithAsset {
        target_layer_id: LayerId,
        asset_id: ImageAssetId,
        asset_rotation_quarter: u8,
    },
    /// Mengisi hingga `count` Placeholder kosong secara otomatis memakai 1 aset dalam 1 langkah Undo/Redo.
    AutoFillPlaceholdersWithAsset {
        asset_id: ImageAssetId,
        asset_rotation_quarter: u8,
        count: usize,
    },
    /// Menambahkan layer foto baru di kanvas dari aset yang sudah ada di baki Foto & Aset.
    AddImageLayerFromAsset {
        asset_id: ImageAssetId,
        asset_rotation_quarter: u8,
        anchor_center_mm: Option<(f64, f64)>,
    },
    /// Menghapus satu aset foto dari baki jika tidak sedang dipakai oleh layer mana pun.
    RemoveUnusedAsset { asset_id: ImageAssetId },
    /// Memperbarui setelan bawaan Crop & Warna pada satu aset di Panel Foto & Aset,
    /// dengan opsi menerapkan (override) ke seluruh layer kanvas yang memakai aset tersebut.
    UpdateAssetDefaults {
        asset_id: ImageAssetId,
        crop: CropRect,
        color: ColorAdjustments,
        apply_to_canvas: bool,
    },
    /// Menambahkan garis bantu (*Guideline*) baru pada posisi milimeter tertentu.
    AddGuide {
        orientation: GuideOrientation,
        position_mm: f64,
    },
    /// Memindahkan posisi garis bantu (*Guideline*) yang sudah ada.
    MoveGuide { guide_id: GuideId, position_mm: f64 },
    /// Menghapus satu garis bantu (*Guideline*) berdasarkan ID.
    RemoveGuide { guide_id: GuideId },
    /// Menambahkan satu atau beberapa bingkai Placeholder Polaroid siap pakai.
    AddPolaroidLayers {
        preset_label: String,
        width_mm: f64,
        height_mm: f64,
        positions_mm: Vec<(f64, f64)>,
        frame: PolaroidFrame,
    },
    /// Memasang, memperbarui, atau melepas (`None`) bingkai Polaroid pada layer terpilih.
    SetLayersPolaroid {
        layer_ids: Vec<LayerId>,
        frame: Option<PolaroidFrame>,
    },
    /// Mengatur warna label penanda pada satu atau beberapa layer terpilih sekaligus.
    SetLayersLabelColor {
        layer_ids: Vec<LayerId>,
        color: LayerLabelColor,
    },
    /// Menerapkan gaya **Blending Options / Layer Style** ke satu atau beberapa layer terpilih sekaligus.
    SetLayersStyle {
        layer_ids: Vec<LayerId>,
        style: LayerStyle,
    },
    /// Menghapus seluruh garis bantu (*Guideline*) di dokumen.
    ClearAllGuides,
}

impl DocumentCommand {
    /// Kunci i18n nama perintah yang ramah pengguna (untuk riwayat undo/redo & status bar).
    #[must_use]
    pub const fn description(&self) -> &'static str {
        match self {
            Self::CreateNewDocument(_) => "cmd.new_doc",
            Self::UpdateDocumentSettings(_) => "cmd.update_doc",
            Self::AddImageLayers { .. } => "cmd.add_image",
            Self::PasteCopiedLayers { .. } => "cmd.paste_layers",
            Self::RemoveLayers { .. } => "cmd.remove_layers",
            Self::TransformLayer { .. } => "cmd.transform_layer",
            Self::MoveLayersDelta { .. } => "cmd.move_layers",
            Self::DuplicateLayers { .. } => "cmd.duplicate_layers",
            Self::SetLayerVisibility { .. } => "cmd.toggle_visibility",
            Self::SetLayerLocked { .. } => "cmd.toggle_lock",
            Self::SetLayerKeepAspect { .. } => "cmd.toggle_aspect",
            Self::RenameLayer { .. } => "cmd.rename_layer",
            Self::MoveLayerOrder { .. } => "cmd.move_order",
            Self::MoveLayerOrderExtreme { to_top: true, .. } => "cmd.bring_front",
            Self::MoveLayerOrderExtreme { to_top: false, .. } => "cmd.send_back",
            Self::ReorderLayers { .. } => "cmd.reorder_layers",
            Self::RotateLayers { quarter_cw: 1, .. } => "cmd.rotate_cw",
            Self::RotateLayers { quarter_cw: 2, .. } => "cmd.rotate_180",
            Self::RotateLayers { quarter_cw: 3, .. } => "cmd.rotate_ccw",
            Self::RotateLayers { .. } => "cmd.rotate_layer",
            Self::FlipLayers {
                horizontal: true, ..
            } => "cmd.flip_h",
            Self::FlipLayers {
                horizontal: false, ..
            } => "cmd.flip_v",
            Self::AlignLayers { alignment, .. } => alignment.label_key(),
            Self::ApplyTransformations {
                operation, copies, ..
            } => match (operation, *copies > 0) {
                (TransformOperation::Position { .. }, false) => "cmd.tx_pos",
                (TransformOperation::Position { .. }, true) => "cmd.tx_pos_dup",
                (TransformOperation::RotateQuarter { .. }, false) => "cmd.tx_rot",
                (TransformOperation::RotateQuarter { .. }, true) => "cmd.tx_rot_dup",
                (TransformOperation::ScaleMirror { .. }, false) => "cmd.tx_scale",
                (TransformOperation::ScaleMirror { .. }, true) => "cmd.tx_scale_dup",
                (TransformOperation::Size { .. }, false) => "cmd.tx_size",
                (TransformOperation::Size { .. }, true) => "cmd.tx_size_dup",
            },
            Self::ApplyLayerCrop { .. } => "cmd.apply_crop",
            Self::ResetLayerCrop { .. } => "cmd.reset_crop",
            Self::SetLayerColorAdjustments { .. } => "cmd.set_color",
            Self::AddTextLayer { .. } => "cmd.add_text",
            Self::UpdateTextLayer { .. } => "cmd.edit_text",
            Self::ApplyShelfAutoLayout { .. } => "cmd.auto_layout",
            Self::ApplyGridRepeatLayer { .. } => "cmd.grid_repeat",
            Self::AppendGridCopies { .. } => "cmd.append_grid",
            Self::SetCutMarks(_) => "cmd.set_cut_marks",
            Self::AddPlaceholderLayers { .. } => "cmd.add_placeholder",
            Self::FillPlaceholderWithImage { .. } => "cmd.fill_placeholder",
            Self::ClearLayerToPlaceholder { .. } => "cmd.clear_placeholder",
            Self::RegisterImageAssets { .. } => "cmd.reg_assets",
            Self::FillPlaceholderWithAsset { .. } => "cmd.fill_from_asset",
            Self::AutoFillPlaceholdersWithAsset { .. } => "cmd.autofill_assets",
            Self::AddImageLayerFromAsset { .. } => "cmd.add_from_asset",
            Self::RemoveUnusedAsset { .. } => "cmd.remove_asset",
            Self::UpdateAssetDefaults { .. } => "cmd.update_asset_defaults",
            Self::AddGuide { .. } => "cmd.add_guide",
            Self::MoveGuide { .. } => "cmd.move_guide",
            Self::RemoveGuide { .. } => "cmd.remove_guide",
            Self::AddPolaroidLayers { .. } => "cmd.add_polaroid",
            Self::SetLayersPolaroid { frame: Some(_), .. } => "cmd.set_polaroid",
            Self::SetLayersPolaroid { frame: None, .. } => "cmd.remove_polaroid",
            Self::SetLayersLabelColor { .. } => "cmd.set_layer_color",
            Self::SetLayersStyle { style, .. } if !style.has_active_effects() => {
                "cmd.clear_layer_style"
            }
            Self::SetLayersStyle { .. } => "cmd.set_layer_style",
            Self::ClearAllGuides => "cmd.clear_guides",
        }
    }
}

/// Hasil sukses dari eksekusi command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutcome {
    pub label: &'static str,
    /// Daftar layer yang sebaiknya menjadi fokus/terpilih setelah command selesai.
    pub focus_layers: Vec<LayerId>,
}

impl CommandOutcome {
    fn none(label: &'static str) -> Self {
        Self {
            label,
            focus_layers: Vec::new(),
        }
    }

    fn single(label: &'static str, id: LayerId) -> Self {
        Self {
            label,
            focus_layers: vec![id],
        }
    }
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    snapshot: Document,
    label: &'static str,
    revision: u64,
}

/// Pengelola eksekusi command beserta riwayat undo/redo dan pelacakan status simpan (dirty).
#[derive(Debug, Clone)]
pub struct CommandManager {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    max_history: usize,
    current_revision: u64,
    saved_revision: u64,
    next_revision: u64,
}

impl Default for CommandManager {
    fn default() -> Self {
        Self::new(50)
    }
}

impl CommandManager {
    /// Membuat `CommandManager` dengan batas maksimum langkah riwayat.
    #[must_use]
    pub const fn new(max_history: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history,
            current_revision: 0,
            saved_revision: 0,
            next_revision: 1,
        }
    }

    /// Menandai keadaan dokumen saat ini sebagai sudah tersimpan.
    pub fn mark_saved(&mut self) {
        self.saved_revision = self.current_revision;
    }

    /// Mengosongkan riwayat dan menandai dokumen sebagai bersih (misal saat membuka proyek baru).
    pub fn reset_clean(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current_revision = self.alloc_revision();
        self.saved_revision = self.current_revision;
    }

    /// Apakah dokumen memiliki perubahan yang belum disimpan.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.current_revision != self.saved_revision
    }

    /// Kunci i18n aksi yang akan dibatalkan jika Undo ditekan.
    #[must_use]
    pub fn undo_label_key(&self) -> Option<&'static str> {
        self.undo_stack.last().map(|e| e.label)
    }

    /// Nama aksi yang akan dibatalkan jika Undo ditekan (sesuai bahasa aktif).
    #[must_use]
    pub fn undo_label(&self) -> Option<String> {
        self.undo_label_key().map(crate::core::i18n::tr)
    }

    /// Kunci i18n aksi yang akan diulangi jika Redo ditekan.
    #[must_use]
    pub fn redo_label_key(&self) -> Option<&'static str> {
        self.redo_stack.last().map(|e| e.label)
    }

    /// Nama aksi yang akan diulangi jika Redo ditekan (sesuai bahasa aktif).
    #[must_use]
    pub fn redo_label(&self) -> Option<String> {
        self.redo_label_key().map(crate::core::i18n::tr)
    }

    fn alloc_revision(&mut self) -> u64 {
        let rev = self.next_revision;
        self.next_revision = self.next_revision.wrapping_add(1);
        rev
    }

    fn record_before_mutation(&mut self, snapshot: Document, label: &'static str) {
        let prev_rev = self.current_revision;
        self.push_undo(HistoryEntry {
            snapshot,
            label,
            revision: prev_rev,
        });
        self.current_revision = self.alloc_revision();
        self.redo_stack.clear();
    }

    /// Menjalankan command pada dokumen. Jika validasi gagal, dokumen tidak berubah.
    pub fn execute(
        &mut self,
        document: &mut Document,
        command: DocumentCommand,
    ) -> Result<CommandOutcome, DocumentError> {
        let label = command.description();
        match command {
            DocumentCommand::CreateNewDocument(settings) => {
                let new_doc = Document::new(settings)?;
                *document = new_doc;
                self.reset_clean();
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::UpdateDocumentSettings(mut settings) => {
                settings.validate()?;
                if settings.name.trim().is_empty() {
                    settings.name = document.settings.name.clone();
                }
                self.record_before_mutation(document.clone(), label);
                document.settings = settings;
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::AddImageLayers {
                items,
                anchor_center_mm,
            } => {
                if items.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);

                let doc_w = document.width_mm();
                let doc_h = document.height_mm();
                let area = document.printable_area_mm();
                let dpi = document.settings.dpi;
                let mut added_ids = Vec::new();

                for (idx, item) in items.into_iter().enumerate() {
                    let asset_id = document.alloc_asset_id();
                    let layer_id = document.alloc_layer_id();

                    let (mut x_mm, mut y_mm, width_mm, height_mm) = compute_initial_layer_rect_mm(
                        item.original_width_px,
                        item.original_height_px,
                        doc_w,
                        doc_h,
                        area,
                        dpi,
                        anchor_center_mm,
                    );

                    let cascade = (idx as f64) * 5.0;
                    x_mm += cascade;
                    y_mm += cascade;

                    document.assets.insert(
                        asset_id,
                        ImageAsset {
                            id: asset_id,
                            origin: item.origin,
                            original_width_px: item.original_width_px,
                            original_height_px: item.original_height_px,
                            default_crop: CropRect::full(),
                            default_color: ColorAdjustments::neutral(),
                            preview: Some(item.preview),
                        },
                    );

                    document.layers.push(Layer {
                        id: layer_id,
                        name: item.suggested_name,
                        kind: LayerKind::Image { asset_id },
                        visible: true,
                        locked: false,
                        keep_aspect_ratio: true,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        crop: CropRect::full(),
                        color: ColorAdjustments::neutral(),
                        rotation_quarter: 0,
                        flip_h: false,
                        flip_v: false,
                        polaroid: None,
                        label_color: LayerLabelColor::None,
                        style: LayerStyle::default(),
                    });
                    added_ids.push(layer_id);
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: added_ids,
                })
            }
            DocumentCommand::PasteCopiedLayers { layers, assets } => {
                if layers.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);

                let mut asset_remap: std::collections::HashMap<
                    crate::core::image_asset::ImageAssetId,
                    crate::core::image_asset::ImageAssetId,
                > = std::collections::HashMap::new();

                for mut copied_asset in assets {
                    let old_id = copied_asset.id;
                    let existing_match = document
                        .assets
                        .get(&old_id)
                        .is_some_and(|a| a.origin == copied_asset.origin);
                    let target_id = if existing_match {
                        old_id
                    } else {
                        let new_asset_id = document.alloc_asset_id();
                        copied_asset.id = new_asset_id;
                        document.assets.insert(new_asset_id, copied_asset);
                        new_asset_id
                    };
                    asset_remap.insert(old_id, target_id);
                }

                let mut pasted_ids = Vec::with_capacity(layers.len());
                for mut layer in layers {
                    let new_id = document.alloc_layer_id();
                    if let LayerKind::Image { asset_id } = layer.kind
                        && let Some(&mapped_id) = asset_remap.get(&asset_id)
                    {
                        layer.kind = LayerKind::Image {
                            asset_id: mapped_id,
                        };
                    }
                    layer.id = new_id;
                    layer.locked = false;
                    layer.visible = true;
                    layer.x_mm += 5.0;
                    layer.y_mm += 5.0;
                    if !layer.name.ends_with(" (Salinan)") {
                        layer.name.push_str(" (Salinan)");
                    }
                    document.layers.push(layer);
                    pasted_ids.push(new_id);
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: pasted_ids,
                })
            }
            DocumentCommand::RemoveLayers { layer_ids } => {
                let to_remove: std::collections::HashSet<LayerId> = layer_ids.into_iter().collect();
                let any_exists = document.layers.iter().any(|l| to_remove.contains(&l.id));
                if !any_exists {
                    return Err(DocumentError::LayerNotFound);
                }
                self.record_before_mutation(document.clone(), label);
                document.layers.retain(|l| !to_remove.contains(&l.id));

                let next_focus = document.layers.last().map(|l| l.id);
                Ok(CommandOutcome {
                    label,
                    focus_layers: next_focus.into_iter().collect(),
                })
            }
            DocumentCommand::TransformLayer {
                layer_id,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                if !x_mm.is_finite()
                    || !y_mm.is_finite()
                    || !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                let current = &document.layers[idx];
                if (current.x_mm - x_mm).abs() < 1e-6
                    && (current.y_mm - y_mm).abs() < 1e-6
                    && (current.width_mm - width_mm).abs() < 1e-6
                    && (current.height_mm - height_mm).abs() < 1e-6
                {
                    return Ok(CommandOutcome::single(label, layer_id));
                }

                self.record_before_mutation(document.clone(), label);
                let target = &mut document.layers[idx];
                target.x_mm = x_mm;
                target.y_mm = y_mm;
                target.width_mm = width_mm;
                target.height_mm = height_mm;

                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::MoveLayersDelta {
                layer_ids,
                dx_mm,
                dy_mm,
            } => {
                if !dx_mm.is_finite() || !dy_mm.is_finite() {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                if dx_mm.abs() < 1e-6 && dy_mm.abs() < 1e-6 {
                    return Ok(CommandOutcome {
                        label,
                        focus_layers: layer_ids,
                    });
                }
                let id_set: std::collections::HashSet<LayerId> =
                    layer_ids.iter().copied().collect();
                let mut found_any = false;
                let mut movable_any = false;
                for l in &document.layers {
                    if id_set.contains(&l.id) {
                        found_any = true;
                        if !l.locked {
                            movable_any = true;
                        }
                    }
                }
                if !found_any {
                    return Err(DocumentError::LayerNotFound);
                }
                if !movable_any {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                for l in &mut document.layers {
                    if id_set.contains(&l.id) && !l.locked {
                        l.x_mm += dx_mm;
                        l.y_mm += dy_mm;
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: layer_ids,
                })
            }
            DocumentCommand::DuplicateLayers { layer_ids } => {
                let id_set: std::collections::HashSet<LayerId> =
                    layer_ids.iter().copied().collect();
                let sources: Vec<Layer> = document
                    .layers
                    .iter()
                    .filter(|l| id_set.contains(&l.id))
                    .cloned()
                    .collect();
                if sources.is_empty() {
                    return Err(DocumentError::LayerNotFound);
                }
                self.record_before_mutation(document.clone(), label);
                let mut new_ids = Vec::with_capacity(sources.len());
                for mut cloned in sources {
                    let new_id = document.alloc_layer_id();
                    cloned.id = new_id;
                    cloned.locked = false;
                    cloned.visible = true;
                    cloned.x_mm += 5.0;
                    cloned.y_mm += 5.0;
                    cloned.name = format!(
                        "{} ({})",
                        cloned.name,
                        crate::core::i18n::tr("layer.default.copy_suffix")
                    );
                    document.layers.push(cloned);
                    new_ids.push(new_id);
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: new_ids,
                })
            }
            DocumentCommand::SetLayerVisibility { layer_id, visible } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].visible == visible {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                document.layers[idx].visible = visible;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::SetLayerLocked { layer_id, locked } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].locked == locked {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                document.layers[idx].locked = locked;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::SetLayerKeepAspect {
                layer_id,
                keep_aspect,
            } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].keep_aspect_ratio == keep_aspect {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                document.layers[idx].keep_aspect_ratio = keep_aspect;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::RenameLayer { layer_id, new_name } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let trimmed = new_name.trim();
                if trimmed.is_empty() || document.layers[idx].name == trimmed {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                document.layers[idx].name = trimmed.to_owned();
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::MoveLayerOrder { layer_id, delta } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let len = document.layers.len() as isize;
                let target_idx = (idx as isize + delta).clamp(0, (len - 1).max(0)) as usize;
                if target_idx == idx {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                let layer = document.layers.remove(idx);
                document.layers.insert(target_idx, layer);
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::ReorderLayers {
                layer_ids,
                insert_index,
            } => {
                let moving_set: std::collections::HashSet<LayerId> =
                    layer_ids.iter().copied().collect();
                if moving_set.is_empty() {
                    return Err(DocumentError::LayerNotFound);
                }

                let clamped_slot = insert_index.min(document.layers.len());
                let moved_before = document
                    .layers
                    .iter()
                    .take(clamped_slot)
                    .filter(|l| moving_set.contains(&l.id))
                    .count();
                let adjusted_insert = clamped_slot.saturating_sub(moved_before);

                let mut moving_ids = Vec::new();
                let mut remaining_ids = Vec::with_capacity(document.layers.len());
                for layer in &document.layers {
                    if moving_set.contains(&layer.id) {
                        moving_ids.push(layer.id);
                    } else {
                        remaining_ids.push(layer.id);
                    }
                }
                if moving_ids.is_empty() {
                    return Err(DocumentError::LayerNotFound);
                }

                let mut proposed_ids = Vec::with_capacity(document.layers.len());
                proposed_ids.extend_from_slice(&remaining_ids[..adjusted_insert]);
                proposed_ids.extend_from_slice(&moving_ids);
                proposed_ids.extend_from_slice(&remaining_ids[adjusted_insert..]);

                let unchanged = document
                    .layers
                    .iter()
                    .map(|l| l.id)
                    .eq(proposed_ids.iter().copied());
                if unchanged {
                    return Ok(CommandOutcome {
                        label,
                        focus_layers: moving_ids,
                    });
                }

                self.record_before_mutation(document.clone(), label);
                let mut moved_layers = Vec::with_capacity(moving_ids.len());
                let mut kept_layers = Vec::with_capacity(remaining_ids.len());
                for layer in document.layers.drain(..) {
                    if moving_set.contains(&layer.id) {
                        moved_layers.push(layer);
                    } else {
                        kept_layers.push(layer);
                    }
                }
                let mut final_layers = Vec::with_capacity(moved_layers.len() + kept_layers.len());
                final_layers.extend(kept_layers.drain(..adjusted_insert));
                final_layers.extend(moved_layers);
                final_layers.extend(kept_layers);
                document.layers = final_layers;

                Ok(CommandOutcome {
                    label,
                    focus_layers: moving_ids,
                })
            }
            DocumentCommand::ApplyTransformations {
                layer_ids,
                operation,
                copies,
            } => {
                // Kumpulkan layer terpilih (untuk copies == 0 wajib tidak terkunci; untuk copies > 0 boleh diduplikat)
                let mut source_items: Vec<(LayerId, LayerTransformSpec)> = Vec::new();
                let mut source_layers: Vec<Layer> = Vec::new();
                let mut seen = std::collections::HashSet::new();

                for &id in &layer_ids {
                    if !seen.insert(id) {
                        continue;
                    }
                    if let Some(layer) = document.layer_by_id(id) {
                        if copies == 0 && layer.locked {
                            continue;
                        }
                        source_items.push((
                            layer.id,
                            LayerTransformSpec {
                                x_mm: layer.x_mm,
                                y_mm: layer.y_mm,
                                width_mm: layer.width_mm,
                                height_mm: layer.height_mm,
                                rotation_quarter: layer.rotation_quarter,
                                flip_h: layer.flip_h,
                                flip_v: layer.flip_v,
                            },
                        ));
                        source_layers.push(layer.clone());
                    }
                }

                if source_items.is_empty() {
                    return Err(if layer_ids.is_empty() {
                        DocumentError::LayerNotFound
                    } else {
                        DocumentError::LayerLocked
                    });
                }

                let steps = compute_group_transform_steps(&source_items, operation, copies);
                if steps.is_empty() {
                    return Err(DocumentError::InvalidLayerTransform);
                }

                self.record_before_mutation(document.clone(), label);

                if copies == 0 {
                    let mut focus = Vec::with_capacity(source_items.len());
                    for (id, sp) in &steps[0] {
                        if let Some(layer) = document.layer_by_id_mut(*id) {
                            layer.x_mm = sp.x_mm;
                            layer.y_mm = sp.y_mm;
                            layer.width_mm = sp.width_mm;
                            layer.height_mm = sp.height_mm;
                            layer.rotation_quarter = sp.rotation_quarter;
                            layer.flip_h = sp.flip_h;
                            layer.flip_v = sp.flip_v;
                            focus.push(*id);
                        }
                    }
                    Ok(CommandOutcome {
                        label,
                        focus_layers: focus,
                    })
                } else {
                    let mut last_step_ids = Vec::new();
                    for step in &steps {
                        last_step_ids.clear();
                        for (src_layer, &(_, sp)) in source_layers.iter().zip(step.iter()) {
                            let new_id = document.alloc_layer_id();
                            let mut dup = src_layer.clone();
                            dup.id = new_id;
                            dup.locked = false;
                            dup.x_mm = sp.x_mm;
                            dup.y_mm = sp.y_mm;
                            dup.width_mm = sp.width_mm;
                            dup.height_mm = sp.height_mm;
                            dup.rotation_quarter = sp.rotation_quarter;
                            dup.flip_h = sp.flip_h;
                            dup.flip_v = sp.flip_v;
                            document.layers.push(dup);
                            last_step_ids.push(new_id);
                        }
                    }
                    Ok(CommandOutcome {
                        label,
                        focus_layers: last_step_ids,
                    })
                }
            }
            DocumentCommand::ApplyLayerCrop {
                layer_id,
                crop,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                if !crop.is_valid() {
                    return Err(DocumentError::InvalidCrop);
                }
                if !x_mm.is_finite()
                    || !y_mm.is_finite()
                    || !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].is_text() {
                    return Err(DocumentError::UnsupportedForLayerKind);
                }
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                let target = &mut document.layers[idx];
                target.crop = crop.clamped();
                target.x_mm = x_mm;
                target.y_mm = y_mm;
                target.width_mm = width_mm;
                target.height_mm = height_mm;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::ResetLayerCrop {
                layer_id,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                if !x_mm.is_finite()
                    || !y_mm.is_finite()
                    || !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].is_text() {
                    return Err(DocumentError::UnsupportedForLayerKind);
                }
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                let target = &mut document.layers[idx];
                target.crop = CropRect::full();
                target.x_mm = x_mm;
                target.y_mm = y_mm;
                target.width_mm = width_mm;
                target.height_mm = height_mm;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::SetLayerColorAdjustments { layer_id, color } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].is_text() {
                    return Err(DocumentError::UnsupportedForLayerKind);
                }
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                let clamped = color.clamped();
                if document.layers[idx].color.cache_key() == clamped.cache_key() {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                document.layers[idx].color = clamped;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::AddTextLayer {
                text,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                if !x_mm.is_finite()
                    || !y_mm.is_finite()
                    || !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let normalized = text.normalized();
                self.record_before_mutation(document.clone(), label);
                let layer_id = document.alloc_layer_id();
                let name = normalized.suggested_layer_name();
                document.layers.push(Layer {
                    id: layer_id,
                    name,
                    kind: LayerKind::Text(normalized),
                    visible: true,
                    locked: false,
                    keep_aspect_ratio: false,
                    x_mm,
                    y_mm,
                    width_mm,
                    height_mm,
                    crop: CropRect::full(),
                    color: ColorAdjustments::neutral(),
                    rotation_quarter: 0,
                    flip_h: false,
                    flip_v: false,
                    polaroid: None,
                    label_color: LayerLabelColor::None,
                    style: LayerStyle::default(),
                });
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::UpdateTextLayer {
                layer_id,
                text,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                if !x_mm.is_finite()
                    || !y_mm.is_finite()
                    || !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if !document.layers[idx].is_text() {
                    return Err(DocumentError::UnsupportedForLayerKind);
                }
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                let normalized = text.normalized();
                self.record_before_mutation(document.clone(), label);
                let target = &mut document.layers[idx];
                target.name = normalized.suggested_layer_name();
                target.kind = LayerKind::Text(normalized);
                target.x_mm = x_mm;
                target.y_mm = y_mm;
                target.width_mm = width_mm;
                target.height_mm = height_mm;
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::ApplyShelfAutoLayout { placements } => {
                if placements.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                let mut touched = Vec::new();
                for (id, x_mm, y_mm) in placements {
                    if x_mm.is_finite()
                        && y_mm.is_finite()
                        && let Some(idx) = document.layer_index(id)
                        && !document.layers[idx].locked
                    {
                        document.layers[idx].x_mm = x_mm;
                        document.layers[idx].y_mm = y_mm;
                        touched.push(id);
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: touched,
                })
            }
            DocumentCommand::ApplyGridRepeatLayer {
                source_layer_id,
                positions_mm,
            } => {
                if positions_mm.is_empty() {
                    return Ok(CommandOutcome::single(label, source_layer_id));
                }
                let Some(src_idx) = document.layer_index(source_layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[src_idx].locked {
                    return Err(DocumentError::LayerLocked);
                }

                self.record_before_mutation(document.clone(), label);

                let template = document.layers[src_idx].clone();
                let base_name = template.name.clone();

                document.layers[src_idx].x_mm = positions_mm[0].0;
                document.layers[src_idx].y_mm = positions_mm[0].1;

                let mut last_id = source_layer_id;
                for (i, &(x_mm, y_mm)) in positions_mm.iter().enumerate().skip(1) {
                    let new_id = document.alloc_layer_id();
                    let mut dup = template.clone();
                    dup.id = new_id;
                    dup.name = format!("{base_name} #{}", i + 1);
                    dup.locked = false;
                    dup.visible = true;
                    dup.x_mm = x_mm;
                    dup.y_mm = y_mm;
                    document.layers.push(dup);
                    last_id = new_id;
                }

                Ok(CommandOutcome::single(label, last_id))
            }
            DocumentCommand::AppendGridCopies {
                source_layer_id,
                new_positions_mm,
            } => {
                if new_positions_mm.is_empty() {
                    return Ok(CommandOutcome::single(label, source_layer_id));
                }
                let Some(src_idx) = document.layer_index(source_layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[src_idx].locked {
                    return Err(DocumentError::LayerLocked);
                }

                self.record_before_mutation(document.clone(), label);

                let template = document.layers[src_idx].clone();
                let base_name = strip_copy_number_suffix(&template.name);
                let start_num = document.layers.len() + 1;

                let mut last_id = source_layer_id;
                for (i, &(x_mm, y_mm)) in new_positions_mm.iter().enumerate() {
                    let new_id = document.alloc_layer_id();
                    let mut dup = template.clone();
                    dup.id = new_id;
                    dup.name = format!("{base_name} #{}", start_num + i);
                    dup.locked = false;
                    dup.visible = true;
                    dup.x_mm = x_mm;
                    dup.y_mm = y_mm;
                    document.layers.push(dup);
                    last_id = new_id;
                }

                Ok(CommandOutcome::single(label, last_id))
            }
            DocumentCommand::MoveLayerOrderExtreme { layer_id, to_top } => {
                let Some(cur_idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let target_idx = if to_top {
                    document.layers.len().saturating_sub(1)
                } else {
                    0
                };
                if cur_idx == target_idx {
                    return Ok(CommandOutcome::single(label, layer_id));
                }
                self.record_before_mutation(document.clone(), label);
                let item = document.layers.remove(cur_idx);
                document.layers.insert(target_idx, item);
                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::RotateLayers {
                layer_ids,
                quarter_cw,
            } => {
                let q = quarter_cw % 4;
                if q == 0 || layer_ids.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                let mut targets = Vec::new();
                for &id in &layer_ids {
                    if let Some(layer) = document.layer_by_id(id)
                        && !layer.locked
                        && !targets.contains(&id)
                    {
                        targets.push(id);
                    }
                }
                if targets.is_empty() {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                for &id in &targets {
                    if let Some(layer) = document.layer_by_id_mut(id) {
                        layer.apply_rotate_quarter(q);
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: targets,
                })
            }
            DocumentCommand::FlipLayers {
                layer_ids,
                horizontal,
            } => {
                if layer_ids.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                let mut targets = Vec::new();
                for &id in &layer_ids {
                    if let Some(layer) = document.layer_by_id(id)
                        && !layer.locked
                        && !targets.contains(&id)
                    {
                        targets.push(id);
                    }
                }
                if targets.is_empty() {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                for &id in &targets {
                    if let Some(layer) = document.layer_by_id_mut(id) {
                        if horizontal {
                            layer.apply_flip_h();
                        } else {
                            layer.apply_flip_v();
                        }
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: targets,
                })
            }
            DocumentCommand::AlignLayers { placements, .. } => {
                if placements.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                let mut valid = Vec::new();
                for &(id, nx, ny) in &placements {
                    if nx.is_finite()
                        && ny.is_finite()
                        && let Some(layer) = document.layer_by_id(id)
                        && !layer.locked
                        && ((layer.x_mm - nx).abs() > 1e-4 || (layer.y_mm - ny).abs() > 1e-4)
                    {
                        valid.push((id, nx, ny));
                    }
                }
                if valid.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                let mut focused = Vec::with_capacity(valid.len());
                for (id, nx, ny) in valid {
                    if let Some(layer) = document.layer_by_id_mut(id) {
                        layer.x_mm = nx;
                        layer.y_mm = ny;
                        focused.push(id);
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: focused,
                })
            }
            DocumentCommand::SetCutMarks(mut cut_marks) => {
                cut_marks.mark_length_mm = if cut_marks.mark_length_mm.is_finite() {
                    cut_marks.mark_length_mm.clamp(1.0, 15.0)
                } else {
                    3.0
                };
                cut_marks.line_width_pt = if cut_marks.line_width_pt.is_finite() {
                    cut_marks.line_width_pt.clamp(0.2, 3.0)
                } else {
                    0.5
                };
                if document.cut_marks == cut_marks {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                document.cut_marks = cut_marks;
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::AddPlaceholderLayers {
                preset_label,
                width_mm,
                height_mm,
                positions_mm,
            } => {
                if !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                    || positions_mm.is_empty()
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                self.record_before_mutation(document.clone(), label);

                let clean_label = if preset_label.trim().is_empty() {
                    format!("{width_mm:.0}×{height_mm:.0} mm")
                } else {
                    preset_label.trim().to_owned()
                };
                let existing_count = document
                    .layers
                    .iter()
                    .filter(|l| l.is_placeholder())
                    .count();
                let mut added_ids = Vec::with_capacity(positions_mm.len());

                for (idx, &(x_mm, y_mm)) in positions_mm.iter().enumerate() {
                    let layer_id = document.alloc_layer_id();
                    let name = if positions_mm.len() == 1 && existing_count == 0 {
                        format!("Slot {clean_label}")
                    } else {
                        format!(
                            "{} {clean_label} #{}",
                            crate::core::i18n::tr("layer.default.slot"),
                            existing_count + idx + 1
                        )
                    };
                    document.layers.push(Layer {
                        id: layer_id,
                        name,
                        kind: LayerKind::Placeholder {
                            preset_label: clean_label.clone(),
                        },
                        visible: true,
                        locked: false,
                        keep_aspect_ratio: true,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        crop: CropRect::full(),
                        color: ColorAdjustments::neutral(),
                        rotation_quarter: 0,
                        flip_h: false,
                        flip_v: false,
                        polaroid: None,
                        label_color: LayerLabelColor::None,
                        style: LayerStyle::default(),
                    });
                    added_ids.push(layer_id);
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: added_ids,
                })
            }
            DocumentCommand::FillPlaceholderWithImage {
                placeholder_id,
                item,
            } => {
                let Some(idx) = document.layer_index(placeholder_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);

                let (_, _, eff_w, eff_h) = document.layers[idx].effective_photo_rect_mm();
                let slot_rot = document.layers[idx].rotation_quarter % 4;
                let slot_flip_h = document.layers[idx].flip_h;
                let slot_flip_v = document.layers[idx].flip_v;
                let preset_tag = document.layers[idx].placeholder_label().map(str::to_owned);

                // Jika Placeholder sudah diputar 90°/270°, foto yang masuk otomatis ikut berputar
                // menyesuaikan orientasi Placeholder agar tidak terpotong. Target rasio crop memakai
                // jendela foto efektif (jendela dalam jika Polaroid) sebelum diputar.
                let (crop_target_w, crop_target_h) = if slot_rot % 2 == 1 {
                    (eff_h, eff_w)
                } else {
                    (eff_w, eff_h)
                };

                let asset_id = document.alloc_asset_id();
                let cover_crop = compute_cover_crop_rect(
                    item.original_width_px,
                    item.original_height_px,
                    crop_target_w,
                    crop_target_h,
                );
                document.assets.insert(
                    asset_id,
                    ImageAsset {
                        id: asset_id,
                        origin: item.origin,
                        original_width_px: item.original_width_px,
                        original_height_px: item.original_height_px,
                        default_crop: CropRect::full(),
                        default_color: ColorAdjustments::neutral(),
                        preview: Some(item.preview),
                    },
                );

                let layer = &mut document.layers[idx];
                layer.kind = LayerKind::Image { asset_id };
                layer.crop = cover_crop;
                layer.color = ColorAdjustments::neutral();
                layer.rotation_quarter = slot_rot;
                layer.flip_h = slot_flip_h;
                layer.flip_v = slot_flip_v;
                layer.keep_aspect_ratio = true;
                layer.name = match preset_tag {
                    Some(tag) => format!("{} ({tag})", item.suggested_name),
                    None => item.suggested_name,
                };

                Ok(CommandOutcome::single(label, placeholder_id))
            }
            DocumentCommand::ClearLayerToPlaceholder {
                layer_id,
                preset_label,
            } => {
                let Some(idx) = document.layer_index(layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);

                let layer = &mut document.layers[idx];
                let clean_label = if preset_label.trim().is_empty() {
                    format!("{:.0}×{:.0} mm", layer.width_mm, layer.height_mm)
                } else {
                    preset_label.trim().to_owned()
                };
                layer.kind = LayerKind::Placeholder {
                    preset_label: clean_label.clone(),
                };
                layer.name = format!(
                    "{} {clean_label}",
                    crate::core::i18n::tr("layer.default.slot")
                );
                layer.crop = CropRect::full();
                layer.color = ColorAdjustments::neutral();
                layer.rotation_quarter %= 4;
                layer.flip_h = false;
                layer.flip_v = false;

                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::RegisterImageAssets { items } => {
                if items.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);

                for item in items {
                    let already_exists = match &item.origin {
                        ImageOrigin::FilePath(path) => document.assets.values().any(|existing| {
                            matches!(&existing.origin, ImageOrigin::FilePath(p) if p == path)
                        }),
                        ImageOrigin::EmbeddedPng(_) => false,
                    };
                    if already_exists {
                        continue;
                    }
                    let asset_id = document.alloc_asset_id();
                    document.assets.insert(
                        asset_id,
                        ImageAsset {
                            id: asset_id,
                            origin: item.origin,
                            original_width_px: item.original_width_px,
                            original_height_px: item.original_height_px,
                            default_crop: CropRect::full(),
                            default_color: ColorAdjustments::neutral(),
                            preview: Some(item.preview),
                        },
                    );
                }

                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::FillPlaceholderWithAsset {
                target_layer_id,
                asset_id,
                asset_rotation_quarter,
            } => {
                let Some(idx) = document.layer_index(target_layer_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                if document.layers[idx].locked {
                    return Err(DocumentError::LayerLocked);
                }
                if matches!(document.layers[idx].kind, LayerKind::Text(_)) {
                    return Err(DocumentError::LayerNotFound);
                }
                let Some(asset) = document.assets.get(&asset_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let orig_w = asset.original_width_px;
                let orig_h = asset.original_height_px;
                let default_crop = asset.default_crop;
                let default_color = asset.default_color;
                let asset_name = asset.display_name();

                self.record_before_mutation(document.clone(), label);

                apply_asset_to_slot_layer(
                    &mut document.layers[idx],
                    asset_id,
                    &asset_name,
                    orig_w,
                    orig_h,
                    asset_rotation_quarter,
                    default_crop,
                    default_color,
                );

                Ok(CommandOutcome::single(label, target_layer_id))
            }
            DocumentCommand::AutoFillPlaceholdersWithAsset {
                asset_id,
                asset_rotation_quarter,
                count,
            } => {
                if count == 0 {
                    return Ok(CommandOutcome::none(label));
                }
                let Some(asset) = document.assets.get(&asset_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let orig_w = asset.original_width_px;
                let orig_h = asset.original_height_px;
                let default_crop = asset.default_crop;
                let default_color = asset.default_color;
                let asset_name = asset.display_name();

                // Urutkan Placeholder kosong dari atas ke bawah, lalu kiri ke kanan agar pengisian terasa alami.
                let mut empty_slots: Vec<(usize, f64, f64)> = document
                    .layers
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.visible && !l.locked && l.is_placeholder())
                    .map(|(i, l)| (i, l.y_mm, l.x_mm))
                    .collect();
                empty_slots.sort_by(|a, b| {
                    let y_cmp = a.1.total_cmp(&b.1);
                    if (a.1 - b.1).abs() < 2.0 {
                        a.2.total_cmp(&b.2)
                    } else {
                        y_cmp
                    }
                });
                empty_slots.truncate(count);

                if empty_slots.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }

                self.record_before_mutation(document.clone(), label);

                let mut filled_ids = Vec::with_capacity(empty_slots.len());
                for (idx, _, _) in empty_slots {
                    apply_asset_to_slot_layer(
                        &mut document.layers[idx],
                        asset_id,
                        &asset_name,
                        orig_w,
                        orig_h,
                        asset_rotation_quarter,
                        default_crop,
                        default_color,
                    );
                    filled_ids.push(document.layers[idx].id);
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: filled_ids,
                })
            }
            DocumentCommand::AddImageLayerFromAsset {
                asset_id,
                asset_rotation_quarter,
                anchor_center_mm,
            } => {
                let Some(asset) = document.assets.get(&asset_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let orig_w = asset.original_width_px;
                let orig_h = asset.original_height_px;
                let default_crop = asset.default_crop.clamped();
                let default_color = asset.default_color.clamped();
                let asset_name = asset.display_name();

                self.record_before_mutation(document.clone(), label);

                let cropped_w_px = ((f64::from(orig_w) * default_crop.width).round() as u32).max(1);
                let cropped_h_px =
                    ((f64::from(orig_h) * default_crop.height).round() as u32).max(1);
                let rot = asset_rotation_quarter % 4;
                let (eff_w_px, eff_h_px) = if rot % 2 == 1 {
                    (cropped_h_px, cropped_w_px)
                } else {
                    (cropped_w_px, cropped_h_px)
                };
                let doc_w = document.width_mm();
                let doc_h = document.height_mm();
                let area = document.printable_area_mm();
                let dpi = document.settings.dpi;

                let (x_mm, y_mm, width_mm, height_mm) = compute_initial_layer_rect_mm(
                    eff_w_px,
                    eff_h_px,
                    doc_w,
                    doc_h,
                    area,
                    dpi,
                    anchor_center_mm,
                );
                let layer_id = document.alloc_layer_id();
                document.layers.push(Layer {
                    id: layer_id,
                    name: asset_name,
                    kind: LayerKind::Image { asset_id },
                    visible: true,
                    locked: false,
                    keep_aspect_ratio: true,
                    x_mm,
                    y_mm,
                    width_mm,
                    height_mm,
                    crop: default_crop,
                    color: default_color,
                    rotation_quarter: rot,
                    flip_h: false,
                    flip_v: false,
                    polaroid: None,
                    label_color: LayerLabelColor::None,
                    style: LayerStyle::default(),
                });

                Ok(CommandOutcome::single(label, layer_id))
            }
            DocumentCommand::RemoveUnusedAsset { asset_id } => {
                if !document.assets.contains_key(&asset_id) {
                    return Ok(CommandOutcome::none(label));
                }
                let in_use = document
                    .layers
                    .iter()
                    .any(|l| l.image_asset_id() == Some(asset_id));
                if in_use {
                    return Err(DocumentError::LayerLocked);
                }
                self.record_before_mutation(document.clone(), label);
                document.assets.remove(&asset_id);
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::UpdateAssetDefaults {
                asset_id,
                crop,
                color,
                apply_to_canvas,
            } => {
                let Some(asset) = document.assets.get(&asset_id) else {
                    return Err(DocumentError::LayerNotFound);
                };
                let orig_w = asset.original_width_px;
                let orig_h = asset.original_height_px;
                let clean_crop = crop.clamped();
                let clean_color = color.clamped();

                self.record_before_mutation(document.clone(), label);

                if let Some(asset_mut) = document.assets.get_mut(&asset_id) {
                    asset_mut.default_crop = clean_crop;
                    asset_mut.default_color = clean_color;
                }

                if apply_to_canvas {
                    for layer in &mut document.layers {
                        if layer.locked || layer.image_asset_id() != Some(asset_id) {
                            continue;
                        }
                        let (_, _, eff_w, eff_h) = layer.effective_photo_rect_mm();
                        let (target_w, target_h) = if layer.rotation_quarter % 2 == 1 {
                            (eff_h, eff_w)
                        } else {
                            (eff_w, eff_h)
                        };
                        layer.crop =
                            compose_slot_crop(orig_w, orig_h, target_w, target_h, clean_crop);
                        layer.color = clean_color;
                    }
                }

                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::AddGuide {
                orientation,
                position_mm,
            } => {
                if !position_mm.is_finite() {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                self.record_before_mutation(document.clone(), label);
                let id = document.alloc_guide_id();
                document.guides.push(GuideLine {
                    id,
                    orientation,
                    position_mm,
                });
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::MoveGuide {
                guide_id,
                position_mm,
            } => {
                if !position_mm.is_finite() {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                let Some(existing) = document.guide_by_id(guide_id) else {
                    return Ok(CommandOutcome::none(label));
                };
                if (existing.position_mm - position_mm).abs() <= 1e-4 {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                if let Some(guide) = document.guide_by_id_mut(guide_id) {
                    guide.position_mm = position_mm;
                }
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::RemoveGuide { guide_id } => {
                if document.guide_by_id(guide_id).is_none() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                document.guides.retain(|g| g.id != guide_id);
                Ok(CommandOutcome::none(label))
            }
            DocumentCommand::AddPolaroidLayers {
                preset_label,
                width_mm,
                height_mm,
                positions_mm,
                frame,
            } => {
                if positions_mm.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                if !width_mm.is_finite()
                    || !height_mm.is_finite()
                    || width_mm < MIN_LAYER_MM
                    || height_mm < MIN_LAYER_MM
                {
                    return Err(DocumentError::InvalidLayerTransform);
                }
                self.record_before_mutation(document.clone(), label);

                let clean_frame = frame.sanitized();
                let clean_label = if preset_label.trim().is_empty() {
                    clean_frame.preset.short_label()
                } else {
                    preset_label.trim().to_owned()
                };
                let existing_count = document
                    .layers
                    .iter()
                    .filter(|l| l.polaroid.is_some())
                    .count();
                let mut added_ids = Vec::with_capacity(positions_mm.len());

                for (idx, &(x_mm, y_mm)) in positions_mm.iter().enumerate() {
                    let layer_id = document.alloc_layer_id();
                    let name = if positions_mm.len() == 1 && existing_count == 0 {
                        clean_label.clone()
                    } else {
                        format!("{clean_label} #{}", existing_count + idx + 1)
                    };
                    document.layers.push(Layer {
                        id: layer_id,
                        name,
                        kind: LayerKind::Placeholder {
                            preset_label: clean_label.clone(),
                        },
                        visible: true,
                        locked: false,
                        keep_aspect_ratio: true,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        crop: CropRect::full(),
                        color: ColorAdjustments::neutral(),
                        rotation_quarter: 0,
                        flip_h: false,
                        flip_v: false,
                        polaroid: Some(clean_frame.clone()),
                        label_color: LayerLabelColor::None,
                        style: LayerStyle::default(),
                    });
                    added_ids.push(layer_id);
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: added_ids,
                })
            }
            DocumentCommand::SetLayersPolaroid { layer_ids, frame } => {
                let target_ids: Vec<LayerId> = layer_ids
                    .into_iter()
                    .filter(|id| {
                        document
                            .layer_by_id(*id)
                            .is_some_and(|l| !l.locked && !l.is_text())
                    })
                    .collect();
                if target_ids.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);

                let clean_frame = frame.map(PolaroidFrame::sanitized);
                for id in &target_ids {
                    if let Some(idx) = document.layer_index(*id) {
                        let asset_dims = document.layers[idx]
                            .image_asset_id()
                            .and_then(|aid| document.assets.get(&aid))
                            .map(|a| (a.original_width_px, a.original_height_px, a.default_crop));

                        let layer = &mut document.layers[idx];
                        layer.polaroid = clean_frame.clone();

                        // Sesuaikan cover-crop terhadap jendela foto efektif baru agar foto tidak gepeng
                        if let Some((orig_w, orig_h, default_crop)) = asset_dims {
                            let (_, _, eff_w, eff_h) = layer.effective_photo_rect_mm();
                            let (target_w, target_h) = if layer.rotation_quarter % 2 == 1 {
                                (eff_h, eff_w)
                            } else {
                                (eff_w, eff_h)
                            };
                            layer.crop =
                                compose_slot_crop(orig_w, orig_h, target_w, target_h, default_crop);
                        }
                    }
                }

                Ok(CommandOutcome {
                    label,
                    focus_layers: target_ids,
                })
            }
            DocumentCommand::SetLayersLabelColor { layer_ids, color } => {
                let valid_ids: Vec<LayerId> = layer_ids
                    .into_iter()
                    .filter(|id| document.layer_index(*id).is_some())
                    .collect();
                if valid_ids.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                let changed = valid_ids.iter().any(|id| {
                    document
                        .layer_by_id(*id)
                        .is_some_and(|l| l.label_color != color)
                });
                if !changed {
                    return Ok(CommandOutcome {
                        label,
                        focus_layers: valid_ids,
                    });
                }
                self.record_before_mutation(document.clone(), label);
                for id in &valid_ids {
                    if let Some(idx) = document.layer_index(*id) {
                        document.layers[idx].label_color = color;
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: valid_ids,
                })
            }
            DocumentCommand::SetLayersStyle { layer_ids, style } => {
                let target_ids: Vec<LayerId> = layer_ids
                    .into_iter()
                    .filter(|id| document.layer_by_id(*id).is_some_and(|l| !l.locked))
                    .collect();
                if target_ids.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                let clean = style.sanitized();
                let changed = target_ids
                    .iter()
                    .any(|id| document.layer_by_id(*id).is_some_and(|l| l.style != clean));
                if !changed {
                    return Ok(CommandOutcome {
                        label,
                        focus_layers: target_ids,
                    });
                }
                self.record_before_mutation(document.clone(), label);
                for id in &target_ids {
                    if let Some(idx) = document.layer_index(*id) {
                        document.layers[idx].style = clean;
                    }
                }
                Ok(CommandOutcome {
                    label,
                    focus_layers: target_ids,
                })
            }
            DocumentCommand::ClearAllGuides => {
                if document.guides.is_empty() {
                    return Ok(CommandOutcome::none(label));
                }
                self.record_before_mutation(document.clone(), label);
                document.guides.clear();
                Ok(CommandOutcome::none(label))
            }
        }
    }

    /// Membatalkan perubahan terakhir (Undo). Mengembalikan nama perintah jika berhasil.
    pub fn undo(&mut self, document: &mut Document) -> Option<&'static str> {
        let entry = self.undo_stack.pop()?;
        let current_rev = self.current_revision;
        self.redo_stack.push(HistoryEntry {
            snapshot: document.clone(),
            label: entry.label,
            revision: current_rev,
        });
        *document = entry.snapshot;
        self.current_revision = entry.revision;
        Some(entry.label)
    }

    /// Mengulangi perubahan yang dibatalkan (Redo). Mengembalikan nama perintah jika berhasil.
    pub fn redo(&mut self, document: &mut Document) -> Option<&'static str> {
        let entry = self.redo_stack.pop()?;
        let current_rev = self.current_revision;
        self.undo_stack.push(HistoryEntry {
            snapshot: document.clone(),
            label: entry.label,
            revision: current_rev,
        });
        *document = entry.snapshot;
        self.current_revision = entry.revision;
        Some(entry.label)
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn push_undo(&mut self, entry: HistoryEntry) {
        if self.max_history == 0 {
            return;
        }
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(entry);
    }
}

/// Menghapus akhiran ` #8` agar nama hasil duplikat tidak bertumpuk menjadi `Foto #8 #9`.
fn strip_copy_number_suffix(name: &str) -> &str {
    if let Some((prefix, suffix)) = name.rsplit_once(" #")
        && !suffix.is_empty()
        && suffix.chars().all(|c| c.is_ascii_digit())
    {
        prefix
    } else {
        name
    }
}

/// Menyusun potongan final untuk sebuah bingkai/slot: jika aset sudah di-crop secara manual,
/// cover-crop disesuaikan di dalam area potongan aset tersebut agar bingkai tidak gepeng.
fn compose_slot_crop(
    orig_w: u32,
    orig_h: u32,
    crop_target_w: f64,
    crop_target_h: f64,
    default_crop: CropRect,
) -> CropRect {
    let base = default_crop.clamped();
    if base.is_full() {
        return compute_cover_crop_rect(orig_w, orig_h, crop_target_w, crop_target_h);
    }
    let cropped_w_px = ((f64::from(orig_w) * base.width).round() as u32).max(1);
    let cropped_h_px = ((f64::from(orig_h) * base.height).round() as u32).max(1);
    let inner = compute_cover_crop_rect(cropped_w_px, cropped_h_px, crop_target_w, crop_target_h);
    CropRect {
        x: base.x + inner.x * base.width,
        y: base.y + inner.y * base.height,
        width: base.width * inner.width,
        height: base.height * inner.height,
    }
    .clamped()
}

/// Menerapkan satu aset foto ke bingkai Placeholder (atau mengganti foto pada slot terisi),
/// otomatis menyesuaikan rotasi Placeholder + rotasi kartu aset serta crop Cover proporsional
/// (dan mewarisi potongan + warna bawaan aset bila sudah disetel di Panel Foto).
#[allow(clippy::too_many_arguments)]
fn apply_asset_to_slot_layer(
    layer: &mut Layer,
    asset_id: ImageAssetId,
    asset_name: &str,
    orig_w: u32,
    orig_h: u32,
    asset_rotation_quarter: u8,
    default_crop: CropRect,
    default_color: ColorAdjustments,
) {
    let (_, _, eff_w, eff_h) = layer.effective_photo_rect_mm();
    let slot_rot = layer.rotation_quarter % 4;
    let total_rot = (slot_rot + (asset_rotation_quarter % 4)) % 4;
    let preset_tag = layer.placeholder_label().map(str::to_owned);

    let (crop_target_w, crop_target_h) = if total_rot % 2 == 1 {
        (eff_h, eff_w)
    } else {
        (eff_w, eff_h)
    };
    let final_crop = compose_slot_crop(orig_w, orig_h, crop_target_w, crop_target_h, default_crop);

    layer.kind = LayerKind::Image { asset_id };
    layer.crop = final_crop;
    layer.color = default_color.clamped();
    layer.rotation_quarter = total_rot;
    layer.keep_aspect_ratio = true;
    layer.name = match preset_tag {
        Some(tag) => format!("{asset_name} ({tag})"),
        None => asset_name.to_owned(),
    };
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::core::document::{MarginsMm, Orientation, PaperPreset};
    use crate::core::image_asset::{ImageOrigin, PreviewImage};

    fn dummy_loaded_image(name: &str, w: u32, h: u32) -> LoadedImageData {
        LoadedImageData {
            suggested_name: name.to_owned(),
            origin: ImageOrigin::EmbeddedPng(Arc::new(vec![1, 2, 3])),
            original_width_px: w,
            original_height_px: h,
            preview: PreviewImage {
                width: 2,
                height: 2,
                rgba: Arc::new(vec![255; 16]),
            },
        }
    }

    #[test]
    fn buat_dokumen_baru_lewat_command_mengganti_dokumen() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let baru = DocumentSettings::from_preset(
            "Foto KTP",
            PaperPreset::A5,
            Orientation::Landscape,
            MarginsMm::uniform(8.0),
            300,
        );

        let hasil = manager.execute(&mut doc, DocumentCommand::CreateNewDocument(baru.clone()));
        assert_eq!(
            hasil,
            Ok(CommandOutcome {
                label: "cmd.new_doc",
                focus_layers: Vec::new(),
            })
        );
        assert_eq!(doc.settings, baru);
        assert!(!manager.can_undo());
    }

    #[test]
    fn command_tidak_valid_tidak_merusak_dokumen_lama() {
        let mut doc = Document::default();
        let asli = doc.clone();
        let mut manager = CommandManager::default();

        let salah = DocumentSettings::from_preset(
            "Salah",
            PaperPreset::A4,
            Orientation::Portrait,
            MarginsMm::uniform(5.0),
            10,
        );

        let hasil = manager.execute(&mut doc, DocumentCommand::UpdateDocumentSettings(salah));
        assert!(hasil.is_err());
        assert_eq!(doc, asli);
        assert!(!manager.can_undo());
    }

    #[test]
    fn ubah_pengaturan_bisa_di_undo_dan_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let ubah = DocumentSettings::from_preset(
            "Folio",
            PaperPreset::F4,
            Orientation::Portrait,
            MarginsMm::uniform(10.0),
            300,
        );
        manager
            .execute(
                &mut doc,
                DocumentCommand::UpdateDocumentSettings(ubah.clone()),
            )
            .expect("harus valid");

        assert_eq!(doc.settings.preset, PaperPreset::F4);
        assert!(manager.can_undo());

        assert_eq!(manager.undo(&mut doc), Some("cmd.update_doc"));
        assert_eq!(doc.settings.preset, PaperPreset::A4);
        assert!(manager.can_redo());

        assert_eq!(manager.redo(&mut doc), Some("cmd.update_doc"));
        assert_eq!(doc.settings, ubah);
    }

    #[test]
    fn tambah_geser_duplikat_dan_hapus_layer_dengan_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // 1. Tambah layer foto
        let outcome = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("Pas Foto", 600, 900)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah layer harus sukses");
        let layer_id = *outcome.focus_layers.last().expect("harus ada layer fokus");
        assert_eq!(doc.layers.len(), 1);
        let awal_x = doc.layers[0].x_mm;

        // 2. Geser layer 10 mm ke kanan
        manager
            .execute(
                &mut doc,
                DocumentCommand::MoveLayersDelta {
                    layer_ids: vec![layer_id],
                    dx_mm: 10.0,
                    dy_mm: 0.0,
                },
            )
            .expect("geser harus sukses");
        assert!((doc.layers[0].x_mm - (awal_x + 10.0)).abs() < 1e-6);

        // 3. Duplikat layer
        let dup_out = manager
            .execute(
                &mut doc,
                DocumentCommand::DuplicateLayers {
                    layer_ids: vec![layer_id],
                },
            )
            .expect("duplikat harus sukses");
        let dup_id = *dup_out.focus_layers.last().expect("harus ada id duplikat");
        assert_eq!(doc.layers.len(), 2);

        // 4. Ubah urutan layer (duplikat turun ke bawah)
        manager
            .execute(
                &mut doc,
                DocumentCommand::MoveLayerOrder {
                    layer_id: dup_id,
                    delta: -1,
                },
            )
            .expect("ubah urutan harus sukses");
        assert_eq!(doc.layers[0].id, dup_id);

        // 5. Hapus layer duplikat lalu Undo
        manager
            .execute(
                &mut doc,
                DocumentCommand::RemoveLayers {
                    layer_ids: vec![dup_id],
                },
            )
            .expect("hapus harus sukses");
        assert_eq!(doc.layers.len(), 1);

        assert_eq!(manager.undo(&mut doc), Some("cmd.remove_layers"));
        assert_eq!(doc.layers.len(), 2);
    }

    #[test]
    fn layer_terkunci_tidak_bisa_digeser_atau_diubah_ukurannya() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("Terkunci", 300, 300)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah layer harus sukses");
        let id = *out.focus_layers.last().expect("harus ada id");

        manager
            .execute(
                &mut doc,
                DocumentCommand::SetLayerLocked {
                    layer_id: id,
                    locked: true,
                },
            )
            .expect("kunci harus sukses");

        let err = manager.execute(
            &mut doc,
            DocumentCommand::MoveLayersDelta {
                layer_ids: vec![id],
                dx_mm: 5.0,
                dy_mm: 0.0,
            },
        );
        assert_eq!(err, Err(DocumentError::LayerLocked));
    }

    #[test]
    fn crop_dan_reset_crop_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("Foto", 1000, 1000)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah layer harus sukses");
        let id = *out.focus_layers.last().expect("harus ada id");
        assert!(doc.layers[0].crop.is_full());

        let crop_baru = CropRect {
            x: 0.125,
            y: 0.0,
            width: 0.75,
            height: 1.0,
        };
        manager
            .execute(
                &mut doc,
                DocumentCommand::ApplyLayerCrop {
                    layer_id: id,
                    crop: crop_baru,
                    x_mm: 20.0,
                    y_mm: 20.0,
                    width_mm: 30.0,
                    height_mm: 40.0,
                },
            )
            .expect("crop harus sukses");

        assert_eq!(doc.layers[0].crop, crop_baru);
        assert!((doc.layers[0].width_mm - 30.0).abs() < 1e-6);
        assert!((doc.layers[0].height_mm - 40.0).abs() < 1e-6);

        // Reset crop
        manager
            .execute(
                &mut doc,
                DocumentCommand::ResetLayerCrop {
                    layer_id: id,
                    x_mm: 15.0,
                    y_mm: 20.0,
                    width_mm: 40.0,
                    height_mm: 40.0,
                },
            )
            .expect("reset crop harus sukses");
        assert!(doc.layers[0].crop.is_full());

        // Undo mengembalikan hasil crop
        assert_eq!(manager.undo(&mut doc), Some("cmd.reset_crop"));
        assert_eq!(doc.layers[0].crop, crop_baru);

        // Undo lagi mengembalikan foto utuh awal
        assert_eq!(manager.undo(&mut doc), Some("cmd.apply_crop"));
        assert!(doc.layers[0].crop.is_full());
    }

    #[test]
    fn ubah_warna_layer_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("Foto Warna", 400, 400)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah layer harus sukses");
        let id = *out.focus_layers.last().expect("harus ada id");
        assert!(doc.layers[0].color.is_neutral());

        let warna = ColorAdjustments {
            brightness: 20.0,
            contrast: 15.0,
            saturation: -10.0,
            ..Default::default()
        };
        manager
            .execute(
                &mut doc,
                DocumentCommand::SetLayerColorAdjustments {
                    layer_id: id,
                    color: warna,
                },
            )
            .expect("ubah warna harus sukses");
        assert_eq!(doc.layers[0].color, warna);

        assert_eq!(manager.undo(&mut doc), Some("cmd.set_color"));
        assert!(doc.layers[0].color.is_neutral());

        assert_eq!(manager.redo(&mut doc), Some("cmd.set_color"));
        assert_eq!(doc.settings.preset, PaperPreset::A4);
        assert_eq!(doc.layers[0].color, warna);
    }

    #[test]
    fn tambah_dan_edit_layer_teks_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let teks_awal = TextLayerData {
            content: "Wisuda 2026".to_owned(),
            font_size_pt: 28.0,
            bold: true,
            ..Default::default()
        };
        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddTextLayer {
                    text: teks_awal.clone(),
                    x_mm: 50.0,
                    y_mm: 100.0,
                    width_mm: 80.0,
                    height_mm: 15.0,
                },
            )
            .expect("tambah teks harus sukses");
        let id = *out.focus_layers.last().expect("harus ada id");
        assert!(doc.layers[0].is_text());
        assert_eq!(doc.layers[0].name, "Wisuda 2026");

        let teks_edit = TextLayerData {
            content: "Studio DM".to_owned(),
            font_size_pt: 32.0,
            ..teks_awal
        };
        manager
            .execute(
                &mut doc,
                DocumentCommand::UpdateTextLayer {
                    layer_id: id,
                    text: teks_edit,
                    x_mm: 25.0,
                    y_mm: 30.0,
                    width_mm: 90.0,
                    height_mm: 18.0,
                },
            )
            .expect("edit teks harus sukses");
        assert_eq!(doc.layers[0].name, "Studio DM");
        assert!((doc.layers[0].x_mm - 25.0).abs() < 1e-6);
        assert!((doc.layers[0].y_mm - 30.0).abs() < 1e-6);

        assert_eq!(manager.undo(&mut doc), Some("cmd.edit_text"));
        assert_eq!(doc.layers[0].name, "Wisuda 2026");
    }

    #[test]
    fn status_dirty_dan_label_undo_redo_akurat() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();
        assert!(!manager.is_dirty());
        assert_eq!(manager.undo_label_key(), None);

        manager
            .execute(
                &mut doc,
                DocumentCommand::AddTextLayer {
                    text: TextLayerData::default(),
                    x_mm: 10.0,
                    y_mm: 10.0,
                    width_mm: 40.0,
                    height_mm: 12.0,
                },
            )
            .expect("tambah teks harus sukses");
        assert!(manager.is_dirty());
        assert_eq!(manager.undo_label_key(), Some("cmd.add_text"));

        // Tandai disimpan -> tidak dirty
        manager.mark_saved();
        assert!(!manager.is_dirty());

        // Undo menjauh dari titik simpan -> dirty lagi
        assert_eq!(manager.undo(&mut doc), Some("cmd.add_text"));
        assert!(manager.is_dirty());
        assert_eq!(manager.redo_label_key(), Some("cmd.add_text"));

        // Redo kembali tepat ke titik simpan -> bersih kembali!
        assert_eq!(manager.redo(&mut doc), Some("cmd.add_text"));
        assert!(!manager.is_dirty());
    }

    #[test]
    fn multi_layer_geser_dan_hapus_serentak_satu_langkah_undo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![
                        dummy_loaded_image("Foto 1", 300, 400),
                        dummy_loaded_image("Foto 2", 300, 400),
                    ],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah 2 foto harus sukses");
        let ids = out.focus_layers;
        assert_eq!(ids.len(), 2);
        let x0_awal = doc.layers[0].x_mm;
        let x1_awal = doc.layers[1].x_mm;

        // Geser keduanya serentak +12 mm
        manager
            .execute(
                &mut doc,
                DocumentCommand::MoveLayersDelta {
                    layer_ids: ids.clone(),
                    dx_mm: 12.0,
                    dy_mm: -4.0,
                },
            )
            .expect("geser banyak layer harus sukses");
        assert!((doc.layers[0].x_mm - (x0_awal + 12.0)).abs() < 1e-6);
        assert!((doc.layers[1].x_mm - (x1_awal + 12.0)).abs() < 1e-6);

        // Hapus keduanya serentak lalu Undo 1x -> keduanya kembali!
        manager
            .execute(&mut doc, DocumentCommand::RemoveLayers { layer_ids: ids })
            .expect("hapus banyak layer harus sukses");
        assert!(doc.layers.is_empty());

        assert_eq!(manager.undo(&mut doc), Some("cmd.remove_layers"));
        assert_eq!(doc.layers.len(), 2);
    }

    #[test]
    fn rotasi_flip_dan_alignment_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();
        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("Pas Foto", 300, 400)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah foto harus sukses");
        let id = out.focus_layers[0];
        let w_awal = doc.layers[0].width_mm;
        let h_awal = doc.layers[0].height_mm;
        let cx_awal = doc.layers[0].x_mm + w_awal / 2.0;
        let cy_awal = doc.layers[0].y_mm + h_awal / 2.0;

        // Flip Horizontal lalu Putar 90° Kanan -> lebar & tinggi tertukar, titik tengah tetap, flip berpindah ke V!
        manager
            .execute(
                &mut doc,
                DocumentCommand::FlipLayers {
                    layer_ids: vec![id],
                    horizontal: true,
                },
            )
            .expect("flip H harus sukses");
        assert!(doc.layers[0].flip_h);
        assert!(!doc.layers[0].flip_v);

        manager
            .execute(
                &mut doc,
                DocumentCommand::RotateLayers {
                    layer_ids: vec![id],
                    quarter_cw: 1,
                },
            )
            .expect("putar 90 CW harus sukses");
        assert_eq!(doc.layers[0].rotation_quarter, 1);
        assert!(!doc.layers[0].flip_h);
        assert!(doc.layers[0].flip_v);
        assert!((doc.layers[0].width_mm - h_awal).abs() < 1e-6);
        assert!((doc.layers[0].height_mm - w_awal).abs() < 1e-6);
        assert!((doc.layers[0].x_mm + doc.layers[0].width_mm / 2.0 - cx_awal).abs() < 1e-6);
        assert!((doc.layers[0].y_mm + doc.layers[0].height_mm / 2.0 - cy_awal).abs() < 1e-6);

        // Undo putar -> kembali ke kondisi sebelum putar
        assert_eq!(manager.undo(&mut doc), Some("cmd.rotate_cw"));
        assert_eq!(doc.layers[0].rotation_quarter, 0);
        assert!(doc.layers[0].flip_h);
        assert!((doc.layers[0].width_mm - w_awal).abs() < 1e-6);
    }

    #[test]
    fn placeholder_tambah_isi_foto_dan_kosongkan_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        let add_out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "Pas Foto 3×4".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(15.0, 20.0)],
                },
            )
            .expect("tambah placeholder harus sukses");
        let slot_id = add_out.focus_layers[0];
        assert!(doc.layers[0].is_placeholder());
        assert_eq!(doc.hit_test_placeholder(25.0, 35.0), Some(slot_id));

        // Isi slot dengan foto lanskap 800x400 -> ukuran mm tetap 30x40, auto-crop proporsional!
        manager
            .execute(
                &mut doc,
                DocumentCommand::FillPlaceholderWithImage {
                    placeholder_id: slot_id,
                    item: dummy_loaded_image("Budi", 800, 400),
                },
            )
            .expect("isi placeholder harus sukses");
        assert!(doc.layers[0].is_image());
        assert!((doc.layers[0].width_mm - 30.0).abs() < 1e-6);
        assert!((doc.layers[0].height_mm - 40.0).abs() < 1e-6);
        assert!(!doc.layers[0].crop.is_full());

        // Kosongkan kembali menjadi placeholder -> bisa di-Undo!
        manager
            .execute(
                &mut doc,
                DocumentCommand::ClearLayerToPlaceholder {
                    layer_id: slot_id,
                    preset_label: "3×4 cm".to_owned(),
                },
            )
            .expect("kosongkan ke placeholder harus sukses");
        assert!(doc.layers[0].is_placeholder());

        assert_eq!(manager.undo(&mut doc), Some("cmd.clear_placeholder"));
        assert!(doc.layers[0].is_image());
        assert_eq!(manager.undo(&mut doc), Some("cmd.fill_placeholder"));
        assert!(doc.layers[0].is_placeholder());
    }

    #[test]
    fn isi_placeholder_terrotasi_90_derajat_ikut_memutar_foto_tanpa_terpotong() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // Buat slot Pas Foto 4x6 cm (40 x 60 mm, potret)
        let add_out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "4×6 cm".to_owned(),
                    width_mm: 40.0,
                    height_mm: 60.0,
                    positions_mm: vec![(20.0, 20.0)],
                },
            )
            .expect("tambah placeholder harus sukses");
        let slot_id = add_out.focus_layers[0];

        // Putar slot 90° kanan -> ukuran jadi 60 x 40 mm, rotation_quarter == 1
        manager
            .execute(
                &mut doc,
                DocumentCommand::RotateLayers {
                    layer_ids: vec![slot_id],
                    quarter_cw: 1,
                },
            )
            .expect("putar slot harus sukses");
        assert_eq!(doc.layers[0].rotation_quarter, 1);
        assert!((doc.layers[0].width_mm - 60.0).abs() < 1e-6);
        assert!((doc.layers[0].height_mm - 40.0).abs() < 1e-6);

        // Isi dengan pas foto potret 400 x 600 px (rasio tepat 2:3)
        manager
            .execute(
                &mut doc,
                DocumentCommand::FillPlaceholderWithImage {
                    placeholder_id: slot_id,
                    item: dummy_loaded_image("PasFoto", 400, 600),
                },
            )
            .expect("isi placeholder terrotasi harus sukses");

        let layer = &doc.layers[0];
        assert!(layer.is_image());
        // Foto otomatis ikut diputar 90° kanan dan tetap utuh penuh (tidak terpotong kepalanya!)
        assert_eq!(layer.rotation_quarter, 1);
        assert!((layer.width_mm - 60.0).abs() < 1e-6);
        assert!((layer.height_mm - 40.0).abs() < 1e-6);
        assert!(layer.crop.is_full());
    }

    #[test]
    fn drag_reorder_layer_tunggal_dan_multi_layer_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // Tambahkan 4 layer: A (0), B (1), C (2), D (3)
        let mut ids = Vec::new();
        for name in ["A", "B", "C", "D"] {
            let out = manager
                .execute(
                    &mut doc,
                    DocumentCommand::AddImageLayers {
                        items: vec![dummy_loaded_image(name, 200, 200)],
                        anchor_center_mm: None,
                    },
                )
                .expect("tambah layer harus sukses");
            ids.push(out.focus_layers[0]);
        }
        let [a, b, c, d] = [ids[0], ids[1], ids[2], ids[3]];

        // 1) Geser A (paling bawah) ke paling atas (insert_index = 4)
        manager
            .execute(
                &mut doc,
                DocumentCommand::ReorderLayers {
                    layer_ids: vec![a],
                    insert_index: 4,
                },
            )
            .expect("reorder ke atas harus sukses");
        let order: Vec<LayerId> = doc.layers.iter().map(|l| l.id).collect();
        assert_eq!(order, vec![b, c, d, a]);

        // 2) Geser A & C sekaligus ke paling bawah (insert_index = 0), urutan relatif C di atas A terjaga (C dulu lalu A -> [c, a, b, d])
        manager
            .execute(
                &mut doc,
                DocumentCommand::ReorderLayers {
                    layer_ids: vec![a, c],
                    insert_index: 0,
                },
            )
            .expect("reorder multi-layer harus sukses");
        let order2: Vec<LayerId> = doc.layers.iter().map(|l| l.id).collect();
        assert_eq!(order2, vec![c, a, b, d]);

        // 3) Undo mengembalikan tepat ke [b, c, d, a], Undo lagi ke [a, b, c, d]
        assert_eq!(manager.undo(&mut doc), Some("cmd.reorder_layers"));
        assert_eq!(
            doc.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![b, c, d, a]
        );
        assert_eq!(manager.undo(&mut doc), Some("cmd.reorder_layers"));
        assert_eq!(
            doc.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![a, b, c, d]
        );

        // 4) Redo mengembalikan ke [b, c, d, a]
        assert_eq!(manager.redo(&mut doc), Some("cmd.reorder_layers"));
        assert_eq!(
            doc.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![b, c, d, a]
        );
    }

    #[test]
    fn apply_transformations_gandakan_berantai_satu_langkah_undo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();
        let add = manager
            .execute(
                &mut doc,
                DocumentCommand::AddImageLayers {
                    items: vec![dummy_loaded_image("PasFoto", 300, 400)],
                    anchor_center_mm: None,
                },
            )
            .expect("tambah foto harus sukses");
        let id = add.focus_layers[0];
        let orig_x = doc.layers[0].x_mm;

        // Gandakan 3 kali ke kanan sejauh 35 mm dalam 1 langkah Undo
        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::ApplyTransformations {
                    layer_ids: vec![id],
                    operation: TransformOperation::Position {
                        x_mm: 35.0,
                        y_mm: 0.0,
                        relative: true,
                        anchor: crate::core::transform::Anchor9::MiddleRight,
                    },
                    copies: 3,
                },
            )
            .expect("apply transformations harus sukses");

        assert_eq!(doc.layers.len(), 4);
        assert_eq!(out.focus_layers.len(), 1);
        assert!((doc.layers[1].x_mm - (orig_x + 35.0)).abs() < 1e-6);
        assert!((doc.layers[3].x_mm - (orig_x + 105.0)).abs() < 1e-6);
        // Fokus berpindah ke salinan terakhir agar klik Apply berikutnya langsung melanjutkan deret!
        assert_eq!(out.focus_layers[0], doc.layers[3].id);

        assert_eq!(manager.undo(&mut doc), Some("cmd.tx_pos_dup"));
        assert_eq!(doc.layers.len(), 1);
    }

    #[test]
    fn guideline_tambah_geser_hapus_dan_bersihkan_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        manager
            .execute(
                &mut doc,
                DocumentCommand::AddGuide {
                    orientation: GuideOrientation::Vertical,
                    position_mm: 105.0,
                },
            )
            .expect("tambah guideline vertikal harus sukses");
        manager
            .execute(
                &mut doc,
                DocumentCommand::AddGuide {
                    orientation: GuideOrientation::Horizontal,
                    position_mm: 148.5,
                },
            )
            .expect("tambah guideline horizontal harus sukses");
        assert_eq!(doc.guides.len(), 2);
        let first_id = doc.guides[0].id;

        manager
            .execute(
                &mut doc,
                DocumentCommand::MoveGuide {
                    guide_id: first_id,
                    position_mm: 120.0,
                },
            )
            .expect("geser guideline harus sukses");
        assert!((doc.guides[0].position_mm - 120.0).abs() < 1e-6);

        assert_eq!(manager.undo(&mut doc), Some("cmd.move_guide"));
        assert!((doc.guides[0].position_mm - 105.0).abs() < 1e-6);

        manager
            .execute(
                &mut doc,
                DocumentCommand::RemoveGuide { guide_id: first_id },
            )
            .expect("hapus 1 guideline harus sukses");
        assert_eq!(doc.guides.len(), 1);

        manager
            .execute(&mut doc, DocumentCommand::ClearAllGuides)
            .expect("hapus semua guideline harus sukses");
        assert!(doc.guides.is_empty());

        assert_eq!(manager.undo(&mut doc), Some("cmd.clear_guides"));
        assert_eq!(doc.guides.len(), 1);
    }

    #[test]
    fn isi_placeholder_dari_baki_aset_otomatis_mengikuti_rotasi_90_derajat() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // Daftarkan foto potret 3:4 ke baki aset tanpa menambah layer
        let mut item = dummy_loaded_image("pas_foto.jpg", 300, 400);
        item.origin = ImageOrigin::FilePath(std::path::PathBuf::from("pas_foto.jpg"));
        manager
            .execute(
                &mut doc,
                DocumentCommand::RegisterImageAssets { items: vec![item] },
            )
            .expect("register aset harus sukses");
        assert!(doc.layers.is_empty());
        assert_eq!(doc.assets.len(), 1);
        let asset_id = *doc.assets.keys().next().expect("harus ada 1 aset");

        // Buat Placeholder 3×4 cm lalu putar 90° ke kanan (sehingga 40 × 30 mm, rotation_quarter = 1)
        let add_out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "3×4 cm".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(10.0, 10.0)],
                },
            )
            .expect("tambah placeholder harus sukses");
        let slot_id = add_out.focus_layers[0];
        manager
            .execute(
                &mut doc,
                DocumentCommand::RotateLayers {
                    layer_ids: vec![slot_id],
                    quarter_cw: 1,
                },
            )
            .expect("putar placeholder 90° harus sukses");
        assert_eq!(doc.layers[0].rotation_quarter, 1);

        // Seret aset ke placeholder terrotasi -> foto ikut miring 90° dan tidak terpotong (crop penuh)
        manager
            .execute(
                &mut doc,
                DocumentCommand::FillPlaceholderWithAsset {
                    target_layer_id: slot_id,
                    asset_id,
                    asset_rotation_quarter: 0,
                },
            )
            .expect("isi slot dari aset harus sukses");
        assert_eq!(doc.layers[0].image_asset_id(), Some(asset_id));
        assert_eq!(doc.layers[0].rotation_quarter, 1);
        assert!((doc.layers[0].crop.width - 1.0).abs() < 1e-4);
        assert!((doc.layers[0].crop.height - 1.0).abs() < 1e-4);

        // Undo mengembalikan ke placeholder kosong
        assert_eq!(manager.undo(&mut doc), Some("cmd.fill_from_asset"));
        assert!(doc.layers[0].is_placeholder());
    }

    #[test]
    fn auto_fill_mengisi_sejumlah_qty_dan_mendukung_undo_1_langkah() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        manager
            .execute(
                &mut doc,
                DocumentCommand::RegisterImageAssets {
                    items: vec![dummy_loaded_image("siswa.jpg", 600, 800)],
                },
            )
            .expect("register aset harus sukses");
        let asset_id = *doc.assets.keys().next().expect("harus ada 1 aset");

        // Buat 4 slot placeholder kosong
        manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "3×4 cm".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(10.0, 10.0), (45.0, 10.0), (10.0, 55.0), (45.0, 55.0)],
                },
            )
            .expect("tambah 4 placeholder harus sukses");

        // Auto-Fill sebanyak Qty = 3 -> 3 slot terisi, 1 slot tetap kosong, semua pakai asset_id sama
        let out = manager
            .execute(
                &mut doc,
                DocumentCommand::AutoFillPlaceholdersWithAsset {
                    asset_id,
                    asset_rotation_quarter: 0,
                    count: 3,
                },
            )
            .expect("auto-fill harus sukses");
        assert_eq!(out.focus_layers.len(), 3);
        let filled = doc
            .layers
            .iter()
            .filter(|l| l.image_asset_id() == Some(asset_id))
            .count();
        let empty = doc.layers.iter().filter(|l| l.is_placeholder()).count();
        assert_eq!(filled, 3);
        assert_eq!(empty, 1);

        // Aset yang sedang dipakai tidak boleh dihapus
        assert!(
            manager
                .execute(&mut doc, DocumentCommand::RemoveUnusedAsset { asset_id })
                .is_err()
        );

        // 1 kali Undo mengosongkan kembali ketiga slot sekaligus
        assert_eq!(manager.undo(&mut doc), Some("cmd.autofill_assets"));
        assert_eq!(doc.layers.iter().filter(|l| l.is_placeholder()).count(), 4);

        // Sekarang tidak dipakai -> boleh dihapus dari baki
        manager
            .execute(&mut doc, DocumentCommand::RemoveUnusedAsset { asset_id })
            .expect("hapus aset tidak terpakai harus sukses");
        assert!(doc.assets.is_empty());
    }

    #[test]
    fn update_asset_defaults_override_kanvas_dan_mendukung_undo_redo() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // 1. Daftarkan aset 1000x1000 dan isi 2 slot placeholder 3x4 cm di kanvas
        manager
            .execute(
                &mut doc,
                DocumentCommand::RegisterImageAssets {
                    items: vec![dummy_loaded_image("pas_foto.jpg", 1000, 1000)],
                },
            )
            .expect("register aset harus sukses");
        let asset_id = *doc.assets.keys().next().expect("harus ada aset");

        manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "3×4 cm".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(10.0, 10.0), (50.0, 10.0)],
                },
            )
            .expect("tambah 2 placeholder harus sukses");
        manager
            .execute(
                &mut doc,
                DocumentCommand::AutoFillPlaceholdersWithAsset {
                    asset_id,
                    asset_rotation_quarter: 0,
                    count: 2,
                },
            )
            .expect("autofill harus sukses");

        let pos_awal_0 = (
            doc.layers[0].x_mm,
            doc.layers[0].y_mm,
            doc.layers[0].width_mm,
            doc.layers[0].height_mm,
        );
        let crop_awal_0 = doc.layers[0].crop;

        // 2. Edit default crop & warna aset dengan apply_to_canvas = true
        let crop_baru = CropRect {
            x: 0.2,
            y: 0.1,
            width: 0.6,
            height: 0.8,
        };
        let warna_baru = ColorAdjustments {
            brightness: 15.0,
            contrast: 10.0,
            saturation: -5.0,
            ..Default::default()
        };
        manager
            .execute(
                &mut doc,
                DocumentCommand::UpdateAssetDefaults {
                    asset_id,
                    crop: crop_baru,
                    color: warna_baru,
                    apply_to_canvas: true,
                },
            )
            .expect("update asset defaults override harus sukses");

        // Aset tersimpan default baru
        let asset = doc.assets.get(&asset_id).expect("aset ada");
        assert_eq!(asset.default_crop, crop_baru);
        assert_eq!(asset.default_color, warna_baru);

        // Kedua layer di kanvas ikut terbarui warna & crop-nya, sambil menjaga posisi & ukuran slot!
        for layer in &doc.layers {
            assert_eq!(layer.color, warna_baru);
            assert!((layer.crop.x - 0.2).abs() < 1e-4);
            assert!((layer.crop.y - 0.1).abs() < 1e-4);
            assert!((layer.crop.width - 0.6).abs() < 1e-4);
            assert!((layer.crop.height - 0.8).abs() < 1e-4);
        }
        assert_eq!(
            (
                doc.layers[0].x_mm,
                doc.layers[0].y_mm,
                doc.layers[0].width_mm,
                doc.layers[0].height_mm
            ),
            pos_awal_0
        );

        // 3. 1 langkah Undo mengembalikan aset DAN seluruh layer di kanvas ke keadaan semula
        assert_eq!(manager.undo(&mut doc), Some("cmd.update_asset_defaults"));
        assert!(
            doc.assets
                .get(&asset_id)
                .expect("aset ada")
                .default_crop
                .is_full()
        );
        assert!(
            doc.assets
                .get(&asset_id)
                .expect("aset ada")
                .default_color
                .is_neutral()
        );
        assert_eq!(doc.layers[0].crop, crop_awal_0);
        assert!(doc.layers[0].color.is_neutral());

        // 4. Redo menerapkan kembali
        assert_eq!(manager.redo(&mut doc), Some("cmd.update_asset_defaults"));
        assert_eq!(
            doc.assets.get(&asset_id).expect("aset ada").default_crop,
            crop_baru
        );
        assert_eq!(doc.layers[1].color, warna_baru);
    }

    #[test]
    fn update_asset_defaults_panel_saja_diwarisi_oleh_autofill_berikutnya() {
        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        manager
            .execute(
                &mut doc,
                DocumentCommand::RegisterImageAssets {
                    items: vec![dummy_loaded_image("studio.jpg", 1000, 1000)],
                },
            )
            .expect("register aset harus sukses");
        let asset_id = *doc.assets.keys().next().expect("harus ada aset");

        manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "3×4 cm".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(10.0, 10.0), (50.0, 10.0)],
                },
            )
            .expect("tambah 2 placeholder harus sukses");

        // Isi slot pertama sebelum aset diedit
        manager
            .execute(
                &mut doc,
                DocumentCommand::AutoFillPlaceholdersWithAsset {
                    asset_id,
                    asset_rotation_quarter: 0,
                    count: 1,
                },
            )
            .expect("autofill 1 harus sukses");

        // Edit default aset dengan apply_to_canvas = false (simpan di panel saja)
        let crop_baru = CropRect {
            x: 0.25,
            y: 0.0,
            width: 0.5,
            height: 0.666_666_7,
        };
        let warna_baru = ColorAdjustments {
            brightness: 20.0,
            contrast: 0.0,
            saturation: 15.0,
            ..Default::default()
        };
        manager
            .execute(
                &mut doc,
                DocumentCommand::UpdateAssetDefaults {
                    asset_id,
                    crop: crop_baru,
                    color: warna_baru,
                    apply_to_canvas: false,
                },
            )
            .expect("update asset defaults panel saja harus sukses");

        // Slot pertama di kanvas tidak ikut berubah
        assert!(doc.layers[0].color.is_neutral());

        // Slot kedua yang baru diisi setelah ini otomatis mewarisi default crop & warna aset!
        manager
            .execute(
                &mut doc,
                DocumentCommand::AutoFillPlaceholdersWithAsset {
                    asset_id,
                    asset_rotation_quarter: 0,
                    count: 1,
                },
            )
            .expect("autofill 2 harus sukses");
        assert_eq!(doc.layers[1].color, warna_baru);
        assert!((doc.layers[1].crop.x - 0.25).abs() < 1e-4);
        assert!((doc.layers[1].crop.width - 0.5).abs() < 1e-4);
    }

    #[test]
    fn polaroid_slot_autofill_crop_ke_jendela_dalam_dan_mendukung_undo() {
        use crate::core::polaroid::{PolaroidFrame, PolaroidPreset};

        let mut doc = Document::default();
        let mut manager = CommandManager::default();

        // Buat slot Polaroid Instax Square (72 × 86 mm, jendela foto dalam 62 × 62 mm = 1:1)
        let frame = PolaroidFrame::from_preset(PolaroidPreset::InstaxSquare);
        let add_out = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPolaroidLayers {
                    preset_label: "Instax Square".to_owned(),
                    width_mm: 72.0,
                    height_mm: 86.0,
                    positions_mm: vec![(10.0, 10.0)],
                    frame: frame.clone(),
                },
            )
            .expect("tambah slot polaroid harus sukses");
        let slot_id = add_out.focus_layers[0];
        assert!(doc.layers[0].polaroid.is_some());

        // Daftarkan foto lanskap 1600×800 (2:1) lalu Auto-Fill ke slot Polaroid Square (jendela 1:1)
        manager
            .execute(
                &mut doc,
                DocumentCommand::RegisterImageAssets {
                    items: vec![dummy_loaded_image("liburan.jpg", 1600, 800)],
                },
            )
            .expect("register aset harus sukses");
        let asset_id = *doc.assets.keys().next().expect("harus ada aset");

        manager
            .execute(
                &mut doc,
                DocumentCommand::AutoFillPlaceholdersWithAsset {
                    asset_id,
                    asset_rotation_quarter: 0,
                    count: 1,
                },
            )
            .expect("autofill polaroid harus sukses");

        // Foto harus ter-crop proporsional menjadi 1:1 (width = 0.5 dari 1600 = 800 px, height = 1.0 = 800 px)
        // dan bingkai Polaroid tetap menempel!
        assert!(doc.layers[0].polaroid.is_some());
        assert!((doc.layers[0].crop.width - 0.5).abs() < 1e-4);
        assert!((doc.layers[0].crop.height - 1.0).abs() < 1e-4);

        // Lepas bingkai Polaroid -> Undo mengembalikan bingkai Polaroid
        manager
            .execute(
                &mut doc,
                DocumentCommand::SetLayersPolaroid {
                    layer_ids: vec![slot_id],
                    frame: None,
                },
            )
            .expect("lepas polaroid harus sukses");
        assert!(doc.layers[0].polaroid.is_none());

        assert_eq!(manager.undo(&mut doc), Some("cmd.remove_polaroid"));
        assert_eq!(doc.layers[0].polaroid, Some(frame));
    }

    #[test]
    fn label_warna_layer_mendukung_multi_layer_undo_redo_dan_serialisasi() {
        let mut doc = Document::default();
        let mut manager = CommandManager::new(20);

        let add = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "3x4".to_owned(),
                    width_mm: 30.0,
                    height_mm: 40.0,
                    positions_mm: vec![(10.0, 10.0), (45.0, 10.0)],
                },
            )
            .expect("tambah 2 placeholder harus sukses");
        assert_eq!(doc.layers[0].label_color, LayerLabelColor::None);
        assert_eq!(doc.layers[1].label_color, LayerLabelColor::None);

        // Warnai kedua layer menjadi Biru sekaligus dalam 1 langkah Undo
        manager
            .execute(
                &mut doc,
                DocumentCommand::SetLayersLabelColor {
                    layer_ids: add.focus_layers.clone(),
                    color: LayerLabelColor::Blue,
                },
            )
            .expect("set label warna harus sukses");
        assert_eq!(doc.layers[0].label_color, LayerLabelColor::Blue);
        assert_eq!(doc.layers[1].label_color, LayerLabelColor::Blue);

        // Pastikan tersimpan & terbaca akurat lewat JSON (.dmps)
        let json = serde_json::to_string(&doc.layers[0]).expect("serialisasi layer harus sukses");
        let parsed: Layer = serde_json::from_str(&json).expect("deserialisasi layer harus sukses");
        assert_eq!(parsed.label_color, LayerLabelColor::Blue);

        // Undo mengembalikan ke Tanpa Warna, Redo mengembalikan ke Biru
        assert_eq!(manager.undo(&mut doc), Some("cmd.set_layer_color"));
        assert_eq!(doc.layers[0].label_color, LayerLabelColor::None);
        assert_eq!(doc.layers[1].label_color, LayerLabelColor::None);

        assert_eq!(manager.redo(&mut doc), Some("cmd.set_layer_color"));
        assert_eq!(doc.layers[0].label_color, LayerLabelColor::Blue);
        assert_eq!(doc.layers[1].label_color, LayerLabelColor::Blue);
    }

    #[test]
    fn blending_options_layer_style_mendukung_multi_layer_undo_redo_dan_serialisasi() {
        let mut doc = Document::default();
        let mut manager = CommandManager::new(20);

        let add = manager
            .execute(
                &mut doc,
                DocumentCommand::AddPlaceholderLayers {
                    preset_label: "4x6".to_owned(),
                    width_mm: 40.0,
                    height_mm: 60.0,
                    positions_mm: vec![(10.0, 10.0), (55.0, 10.0)],
                },
            )
            .expect("tambah 2 placeholder harus sukses");
        assert!(!doc.layers[0].style.has_active_effects());

        let mut custom = LayerStyle {
            opacity: 0.85,
            corner_radius_mm: 4.0,
            ..LayerStyle::default()
        };
        custom.stroke.enabled = true;
        custom.stroke.width_mm = 1.0;
        custom.drop_shadow.enabled = true;

        manager
            .execute(
                &mut doc,
                DocumentCommand::SetLayersStyle {
                    layer_ids: add.focus_layers.clone(),
                    style: custom,
                },
            )
            .expect("set layer style harus sukses");
        assert!(doc.layers[0].style.has_active_effects());
        assert!(doc.layers[1].style.stroke.enabled);
        assert!((doc.layers[0].style.corner_radius_mm - 4.0).abs() < 1e-6);

        // Serialisasi & deserialisasi JSON (.dmps) menjaga seluruh gaya
        let json = serde_json::to_string(&doc.layers[0]).expect("serialisasi layer harus sukses");
        let parsed: Layer = serde_json::from_str(&json).expect("deserialisasi layer harus sukses");
        assert_eq!(parsed.style, custom);

        // Undo mengembalikan ke gaya netral, Redo mengembalikan gaya penuh
        assert_eq!(manager.undo(&mut doc), Some("cmd.set_layer_style"));
        assert!(!doc.layers[0].style.has_active_effects());
        assert!(!doc.layers[1].style.has_active_effects());

        assert_eq!(manager.redo(&mut doc), Some("cmd.set_layer_style"));
        assert_eq!(doc.layers[0].style, custom);
        assert_eq!(doc.layers[1].style, custom);
    }
}
