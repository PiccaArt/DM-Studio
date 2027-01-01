//! Aplikasi utama `DmStudioApp` dengan sistem multi-tab dokumen gaya Photoshop,
//! multi-select dinamis (kotak pilihan dari dalam/luar kanvas, Ctrl+A, Shift+Klik),
//! susun otomatis cerdas di ruang kosong, pemuat foto asinkron, clipboard gambar,
//! drag & drop, Bar Opsi Alat modular, Crop, Kecerahan/Warna, Teks, Ekspor PDF, dan Proyek.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, Pos2, RichText, Stroke, TextureHandle,
    TextureOptions, Vec2, ViewportCommand,
};
use egui_phosphor::regular as icons;

use crate::core::clipboard::{
    ClipboardImageContent, clipboard_sequence_number, read_clipboard_images,
};
use crate::core::color::{ColorAdjustments, apply_color_adjustments_rgba_sized};
use crate::core::command::{CommandManager, DocumentCommand};
use crate::core::crop::compute_reset_crop_rect_mm;
use crate::core::document::{CutMarksStyle, Document, Layer, LayerId, LayerSelectMode};
use crate::core::effects::LayerStyle;
use crate::core::i18n::{Language, set_language, tr};
use crate::core::image_asset::{ImageAsset, ImageAssetId, SUPPORTED_IMAGE_EXTENSIONS};
use crate::core::layout::{LayerAlignment, compute_alignment_placements};
use crate::core::loader::BackgroundImageLoader;
use crate::core::pdf_export::{
    BackgroundPdfExporter, PdfExportOptions, open_file_in_system_viewer,
};
use crate::core::printer::BackgroundPrinter;
use crate::core::project::{
    BackgroundProjectIo, LEGACY_PROJECT_EXTENSION, PROJECT_EXTENSION, ProjectIoEvent,
    is_project_file_path,
};
use crate::core::recent::{RecentStore, ThemeMode};
use crate::core::text::{TextLayerData, estimate_text_box_mm};
use crate::core::units::{current_display_unit, set_display_unit};
use crate::core::updater::{
    CURRENT_VERSION, CheckOutcome, InstallMode, UpdateEvent, UpdateManager, detect_install_mode,
    launch_update_and_relaunch, open_url_in_browser,
};
use crate::ui::about_dialog::AboutDialog;
use crate::ui::asset_editor_view::{AssetEditorResult, AssetEditorTab, AssetEditorView};
use crate::ui::auto_layout_dialog::{AutoLayoutDialog, AutoLayoutDialogResult};
use crate::ui::blending_options_dialog::{
    BlendingColorTarget, BlendingOptionsDialog, BlendingOptionsResult,
};
use crate::ui::canvas::{
    CanvasEvent, CanvasView, ColorSessionState, ContextMenuAction, CropSessionState,
    FreeTransformState, TextSessionState, TextureCacheKey, effective_layer_color,
    os_cursor_in_viewport,
};
use crate::ui::color_histogram_panel::{ColorHistogramEvent, ColorHistogramPanelState};
use crate::ui::color_picker_dialog::{ColorPickerDialog, ColorPickerResult};
use crate::ui::export_pdf_dialog::{ExportPdfDialog, ExportPdfDialogResult};
use crate::ui::fonts::setup_fonts;
use crate::ui::new_document_dialog::{
    DocumentDialogMode, NewDocumentDialog, NewDocumentDialogResult,
};
use crate::ui::new_guide_dialog::{NewGuideDialog, NewGuideDialogResult};
use crate::ui::panels::{
    LayerDragState, MenuBarContext, PanelEvent, show_document_box_contents,
    show_layer_box_contents, show_menu_bar, show_status_bar,
};
use crate::ui::photo_assets_panel::{PhotoAssetsEvent, PhotoAssetsPanel};
use crate::ui::placeholder_dialog::{PlaceholderDialog, PlaceholderDialogResult};
use crate::ui::polaroid_dialog::{PolaroidColorPickTarget, PolaroidDialog, PolaroidDialogResult};
use crate::ui::print_preview_dialog::{PrintPreviewDialog, PrintPreviewResult};
use crate::ui::search_palette::{GlobalSearchBox, SearchContext};
use crate::ui::shortcuts::{ShortcutAction, ShortcutTracker, is_space_pan_held};
use crate::ui::tab_bar::{
    QuickBarState, TabBarEvent, TabHeaderInfo, show_document_tabs_strip, show_top_toolbar,
};
use crate::ui::theme;
use crate::ui::theme_transition::ThemeTransition;
use crate::ui::tool_options_bar::show_tool_options_bar;
use crate::ui::toolbar::{Tool, ToolbarContext, ToolbarEvent, show_toolbar_contents};
use crate::ui::transform_panel::{TransformPanelEvent, TransformPanelState};
use crate::ui::update_dialog::{UpdateDialog, UpdateDialogAction, UpdateDialogState};
use crate::ui::welcome_screen::{StudioTemplateId, WelcomeEvent, WelcomeScreen};
use crate::ui::workspace::{
    DockSide, PanelHeaderAction, PanelId, PanelPlacement, WorkspaceLayout, clamp_floating_pos,
    show_panel_header, show_right_docker_rail,
};

/// Salinan satu atau beberapa layer internal (dari `Ctrl+C` / `Ctrl+X`, bisa ditempel lintas tab).
#[derive(Debug, Clone)]
struct CopiedLayersState {
    layers: Vec<Layer>,
    assets: Vec<ImageAsset>,
    os_clipboard_seq: Option<u32>,
}

/// Satu tab dokumen independen di dalam ruang kerja DM Studio.
struct DocumentTab {
    id: u64,
    document: Document,
    commands: CommandManager,
    canvas: CanvasView,
    selected_layers: Vec<LayerId>,
    /// Titik awal (anchor) seleksi untuk Shift+Klik (rentang berurutan ala Photoshop & Windows).
    selection_anchor: Option<LayerId>,
    free_transform: Option<FreeTransformState>,
    crop_session: Option<CropSessionState>,
    color_session: Option<ColorSessionState>,
    text_session: Option<TextSessionState>,
    current_project_path: Option<PathBuf>,
    textures: HashMap<TextureCacheKey, TextureHandle>,
    rename_draft: Option<(LayerId, String)>,
    layer_drag: Option<LayerDragState>,
    paste_counter: usize,
}

impl DocumentTab {
    fn new(id: u64, document: Document, project_path: Option<PathBuf>) -> Self {
        let initial_sel = document
            .layers
            .last()
            .map(|l| vec![l.id])
            .unwrap_or_default();
        let initial_anchor = initial_sel.first().copied();
        Self {
            id,
            document,
            commands: CommandManager::default(),
            canvas: CanvasView::default(),
            selected_layers: initial_sel,
            selection_anchor: initial_anchor,
            free_transform: None,
            crop_session: None,
            color_session: None,
            text_session: None,
            current_project_path: project_path,
            textures: HashMap::new(),
            rename_draft: None,
            layer_drag: None,
            paste_counter: 1,
        }
    }

    /// Layer utama yang terakhir dipilih (dipakai sebagai acuan Crop, Warna, Transform, dan Lanjut Grid).
    fn primary_selected_layer(&self) -> Option<LayerId> {
        self.selected_layers.last().copied()
    }

    /// Menyingkirkan ID layer yang sudah tidak ada di dokumen dari daftar seleksi.
    fn sanitize_selection(&mut self) {
        self.selected_layers
            .retain(|id| self.document.layer_by_id(*id).is_some());
        if let Some(anchor) = self.selection_anchor
            && self.document.layer_by_id(anchor).is_none()
        {
            self.selection_anchor = self.selected_layers.first().copied();
        }
    }

    /// Menerapkan pemilihan layer dengan dukungan penuh Klik biasa, Ctrl+Klik (toggle manual),
    /// Shift+Klik (rentang berurutan dari titik anchor), dan Ctrl+Shift+Klik (tambah rentang).
    fn apply_layer_selection(
        &mut self,
        layer_id: LayerId,
        mode: LayerSelectMode,
        only_visible_for_range: bool,
    ) {
        match mode {
            LayerSelectMode::Single => {
                self.selected_layers = vec![layer_id];
                self.selection_anchor = Some(layer_id);
            }
            LayerSelectMode::Toggle => {
                if let Some(pos) = self.selected_layers.iter().position(|&id| id == layer_id) {
                    self.selected_layers.remove(pos);
                } else {
                    self.selected_layers.push(layer_id);
                }
                self.selection_anchor = Some(layer_id);
            }
            LayerSelectMode::Range => {
                let anchor = self
                    .selection_anchor
                    .filter(|id| self.document.layer_by_id(*id).is_some())
                    .or_else(|| self.selected_layers.first().copied())
                    .unwrap_or(layer_id);
                let range = self
                    .document
                    .layer_range_ids(anchor, layer_id, only_visible_for_range);
                self.selected_layers = if range.is_empty() {
                    vec![layer_id]
                } else {
                    range
                };
                self.selection_anchor = Some(anchor);
            }
            LayerSelectMode::AdditiveRange => {
                let anchor = self
                    .selection_anchor
                    .filter(|id| self.document.layer_by_id(*id).is_some())
                    .or_else(|| self.selected_layers.last().copied())
                    .unwrap_or(layer_id);
                let range = self
                    .document
                    .layer_range_ids(anchor, layer_id, only_visible_for_range);
                for id in range {
                    if !self.selected_layers.contains(&id) {
                        self.selected_layers.push(id);
                    }
                }
                self.selection_anchor = Some(anchor);
            }
        }
    }

    /// Judul pendek tab (nama file proyek jika ada, atau nama dokumen).
    fn display_title(&self) -> String {
        self.current_project_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(&self.document.settings.name)
            .to_owned()
    }

    /// Subjudul pendek tab (ukuran kertas + zoom).
    fn display_subtitle(&self) -> String {
        format!(
            "{} • {:.0}%",
            self.document.settings.preset.short_name(),
            self.canvas.zoom_percent()
        )
    }

    /// Apakah tab ini masih berupa dokumen awal kosong yang belum disentuh sama sekali.
    fn is_untouched_empty(&self) -> bool {
        self.current_project_path.is_none()
            && !self.commands.is_dirty()
            && self.document.layers.is_empty()
    }

    fn has_focus_editing_mode(&self) -> bool {
        self.crop_session.is_some() || self.color_session.is_some() || self.free_transform.is_some()
    }

    fn cancel_editing_modes(&mut self) {
        let was_focused = self.has_focus_editing_mode();
        self.free_transform = None;
        self.crop_session = None;
        self.color_session = None;
        self.text_session = None;
        self.canvas.cancel_active_drag();
        self.canvas.reset_context_bars();
        if was_focused {
            self.canvas.restore_saved_camera_smooth();
        }
    }

    fn sync_textures(&mut self, ctx: &egui::Context) {
        let mut needed: HashSet<TextureCacheKey> = HashSet::new();
        let neutral_key = ColorAdjustments::neutral().cache_key();

        let mut needed_adjustments: Vec<(TextureCacheKey, ColorAdjustments)> = Vec::new();
        for (&asset_id, asset) in &self.document.assets {
            needed.insert((asset_id, neutral_key));
            if !asset.default_color.is_neutral() {
                let key = (asset_id, asset.default_color.cache_key());
                if needed.insert(key) || !self.textures.contains_key(&key) {
                    needed_adjustments.push((key, asset.default_color));
                }
            }
        }

        for layer in &self.document.layers {
            if let Some(asset_id) = layer.image_asset_id() {
                let eff_color = effective_layer_color(layer, self.color_session.as_ref());
                let key = (asset_id, eff_color.cache_key());
                if needed.insert(key) || !self.textures.contains_key(&key) {
                    needed_adjustments.push((key, eff_color));
                }
            }
        }

        self.textures.retain(|key, _| needed.contains(key));

        for (&asset_id, asset) in &self.document.assets {
            let key = (asset_id, neutral_key);
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(preview) = &asset.preview {
                let color_image = ColorImage::from_rgba_unmultiplied(
                    [preview.width as usize, preview.height as usize],
                    preview.rgba.as_slice(),
                );
                let handle = ctx.load_texture(
                    format!("tab_{}_asset_{}_neutral", self.id, asset_id.0),
                    color_image,
                    TextureOptions::LINEAR,
                );
                self.textures.insert(key, handle);
            }
        }

        for (key, adj) in needed_adjustments {
            if self.textures.contains_key(&key) || adj.is_neutral() {
                continue;
            }
            let (asset_id, color_key) = key;
            if let Some(asset) = self.document.assets.get(&asset_id)
                && let Some(preview) = &asset.preview
            {
                let adjusted_rgba = apply_color_adjustments_rgba_sized(
                    preview.rgba.as_slice(),
                    preview.width,
                    preview.height,
                    adj,
                );
                let color_image = ColorImage::from_rgba_unmultiplied(
                    [preview.width as usize, preview.height as usize],
                    &adjusted_rgba,
                );
                let tag = color_key.compact_tag();
                let handle = ctx.load_texture(
                    format!("tab_{}_asset_{}_c_{tag:x}", self.id, asset_id.0),
                    color_image,
                    TextureOptions::LINEAR,
                );
                self.textures.insert(key, handle);
            }
        }
    }
}

/// Tujuan muat gambar asinkron (tab asal, opsional ID Placeholder, atau khusus daftar ke baki Foto & Aset).
#[derive(Debug, Clone, Copy)]
struct LoaderTarget {
    tab_id: u64,
    fill_placeholder_id: Option<LayerId>,
    register_assets_only: bool,
}

/// Konfirmasi penutupan tab atau aplikasi yang tertunda karena dokumen belum disimpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingCloseConfirm {
    /// Menutup 1 tab tertentu (dari tombol `×`, klik tengah, atau `Ctrl+W`).
    CloseTab { tab_id: u64 },
    /// Menutup seluruh aplikasi: memeriksa tab yang belum disimpan satu per satu.
    QuitAppTab { tab_id: u64 },
}

/// State utama aplikasi desktop DM Studio.
pub struct DmStudioApp {
    tabs: Vec<DocumentTab>,
    active_tab: usize,
    next_tab_id: u64,
    active_tool: Tool,
    default_text_style: TextLayerData,
    copied_layers: Option<CopiedLayersState>,
    shortcut_tracker: ShortcutTracker,
    loader: BackgroundImageLoader,
    loader_targets: VecDeque<LoaderTarget>,
    pdf_exporter: BackgroundPdfExporter,
    printer: BackgroundPrinter,
    project_io: BackgroundProjectIo,
    saving_tab_id: Option<u64>,
    last_window_title: String,
    pending_close: Option<PendingCloseConfirm>,
    after_save_close: Option<PendingCloseConfirm>,
    allow_close_once: bool,
    file_dialog_tx: Sender<(LoaderTarget, Vec<PathBuf>)>,
    file_dialog_rx: Receiver<(LoaderTarget, Vec<PathBuf>)>,
    file_dialog_open: bool,
    save_pdf_tx: Sender<Option<(u64, PathBuf, PdfExportOptions)>>,
    save_pdf_rx: Receiver<Option<(u64, PathBuf, PdfExportOptions)>>,
    save_pdf_dialog_open: bool,
    open_project_tx: Sender<Option<PathBuf>>,
    open_project_rx: Receiver<Option<PathBuf>>,
    open_project_dialog_open: bool,
    save_project_tx: Sender<Option<(u64, PathBuf)>>,
    save_project_rx: Receiver<Option<(u64, PathBuf)>>,
    save_project_dialog_open: bool,
    new_doc_dialog: NewDocumentDialog,
    new_guide_dialog: NewGuideDialog,
    auto_layout_dialog: AutoLayoutDialog,
    placeholder_dialog: PlaceholderDialog,
    polaroid_dialog: PolaroidDialog,
    polaroid_color_target: Option<PolaroidColorPickTarget>,
    blending_dialog: BlendingOptionsDialog,
    blending_color_target: Option<BlendingColorTarget>,
    copied_layer_style: Option<LayerStyle>,
    color_picker_dialog: ColorPickerDialog,
    color_histogram_panel: ColorHistogramPanelState,
    transform_panel: TransformPanelState,
    photo_assets_panel: PhotoAssetsPanel,
    asset_editor: AssetEditorView,
    about_dialog: AboutDialog,
    updater: UpdateManager,
    update_dialog: UpdateDialog,
    install_mode: InstallMode,
    startup_update_checked: bool,
    app_started_at: Instant,
    export_pdf_dialog: ExportPdfDialog,
    print_preview_dialog: PrintPreviewDialog,
    welcome_screen: WelcomeScreen,
    search_box: GlobalSearchBox,
    theme_transition: ThemeTransition,
    last_theme_btn_center: Pos2,
    is_fullscreen: bool,
    recent_store: RecentStore,
    show_welcome: bool,
    workspace: WorkspaceLayout,
    last_active_tab_id: Option<u64>,
    was_transform_panel_visible: bool,
    app_logo_texture: Option<TextureHandle>,
    next_doc_number: usize,
    /// `(pesan, is_error)` yang ditampilkan di status bar.
    status_message: Option<(String, bool)>,
}

impl DmStudioApp {
    /// Menginisialisasi font `Segoe UI` + `egui-phosphor`, tema Obsidian Studio, logo aplikasi,
    /// dan ruang kerja kosong (atau langsung membuka file `.dmps` jika diklik ganda dari Explorer).
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>, startup_paths: Vec<PathBuf>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let recent_store = RecentStore::load_default();
        set_language(recent_store.language);
        theme::apply_studio_theme(&cc.egui_ctx, recent_store.theme_mode);
        set_display_unit(recent_store.display_unit);

        let app_logo_texture = image::load_from_memory(crate::APP_LOGO_PNG)
            .ok()
            .map(|img| {
                let resized = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
                let rgba = resized.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color_image =
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                cc.egui_ctx
                    .load_texture("dm_studio_app_logo", color_image, TextureOptions::LINEAR)
            });

        let (file_dialog_tx, file_dialog_rx) = mpsc::channel();
        let (save_pdf_tx, save_pdf_rx) = mpsc::channel();
        let (open_project_tx, open_project_rx) = mpsc::channel();
        let (save_project_tx, save_project_rx) = mpsc::channel();

        let show_welcome = recent_store.show_welcome_on_startup && startup_paths.is_empty();
        let workspace = recent_store
            .workspace_layout
            .as_ref()
            .map_or_else(WorkspaceLayout::default, WorkspaceLayout::from_saved);

        let mut app = Self {
            tabs: Vec::new(),
            active_tab: 0,
            next_tab_id: 1,
            active_tool: Tool::Move,
            default_text_style: TextLayerData::default(),
            copied_layers: None,
            shortcut_tracker: ShortcutTracker::default(),
            loader: BackgroundImageLoader::new(),
            loader_targets: VecDeque::new(),
            pdf_exporter: BackgroundPdfExporter::new(),
            printer: BackgroundPrinter::new(),
            project_io: BackgroundProjectIo::new(),
            saving_tab_id: None,
            last_window_title: String::new(),
            pending_close: None,
            after_save_close: None,
            allow_close_once: false,
            file_dialog_tx,
            file_dialog_rx,
            file_dialog_open: false,
            save_pdf_tx,
            save_pdf_rx,
            save_pdf_dialog_open: false,
            open_project_tx,
            open_project_rx,
            open_project_dialog_open: false,
            save_project_tx,
            save_project_rx,
            save_project_dialog_open: false,
            new_doc_dialog: NewDocumentDialog::default(),
            new_guide_dialog: NewGuideDialog::default(),
            auto_layout_dialog: AutoLayoutDialog::default(),
            placeholder_dialog: PlaceholderDialog::default(),
            polaroid_dialog: PolaroidDialog::default(),
            polaroid_color_target: None,
            blending_dialog: BlendingOptionsDialog::default(),
            blending_color_target: None,
            copied_layer_style: None,
            color_picker_dialog: ColorPickerDialog::default(),
            color_histogram_panel: ColorHistogramPanelState::default(),
            transform_panel: TransformPanelState::default(),
            photo_assets_panel: PhotoAssetsPanel::default(),
            asset_editor: AssetEditorView::default(),
            about_dialog: AboutDialog::default(),
            updater: UpdateManager::new(),
            update_dialog: UpdateDialog::default(),
            install_mode: detect_install_mode(),
            startup_update_checked: false,
            app_started_at: Instant::now(),
            export_pdf_dialog: ExportPdfDialog::default(),
            print_preview_dialog: PrintPreviewDialog::default(),
            welcome_screen: WelcomeScreen::default(),
            search_box: GlobalSearchBox::default(),
            theme_transition: ThemeTransition::default(),
            last_theme_btn_center: Pos2::new(1020.0, 46.0),
            is_fullscreen: false,
            recent_store,
            show_welcome,
            workspace,
            last_active_tab_id: None,
            was_transform_panel_visible: false,
            app_logo_texture,
            next_doc_number: 1,
            status_message: Some((tr("panel.status.ready"), false)),
        };

        // Jika dibuka lewat klik ganda file `.dmps` dari Windows File Explorer, langsung muat!
        if let Some(proj_path) = startup_paths.into_iter().find(|p| is_project_file_path(p)) {
            app.start_load_project(proj_path, &cc.egui_ctx);
        }

        app
    }

    fn alloc_tab_id(&mut self) -> u64 {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        id
    }

    fn active_tab_ref(&self) -> Option<&DocumentTab> {
        self.tabs.get(self.active_tab)
    }

    fn active_tab_mut(&mut self) -> Option<&mut DocumentTab> {
        self.tabs.get_mut(self.active_tab)
    }

    fn tab_index_by_id(&self, tab_id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == tab_id)
    }

    fn tab_by_id_mut(&mut self, tab_id: u64) -> Option<&mut DocumentTab> {
        self.tabs.iter_mut().find(|t| t.id == tab_id)
    }

    fn switch_to_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            if let Some(cur) = self.active_tab_mut() {
                cur.cancel_editing_modes();
            }
            self.active_tab = idx;
            self.show_welcome = false;
            self.active_tool = Tool::Move;
        }
    }

    fn switch_tab_relative(&mut self, delta: isize) {
        if self.tabs.len() <= 1 {
            return;
        }
        let len = self.tabs.len() as isize;
        let next = (self.active_tab as isize + delta).rem_euclid(len) as usize;
        self.switch_to_tab(next);
    }

    fn remove_tab_by_id(&mut self, tab_id: u64) {
        if let Some(idx) = self.tab_index_by_id(tab_id) {
            self.tabs.remove(idx);
            if self.tabs.is_empty() {
                self.active_tab = 0;
                if self.recent_store.show_welcome_on_startup {
                    self.show_welcome = true;
                }
            } else if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            } else if idx < self.active_tab {
                self.active_tab = self.active_tab.saturating_sub(1);
            }
        }
    }

    fn create_tab_from_template(&mut self, tpl: StudioTemplateId) {
        let doc = tpl.build_document();
        let slot_count = doc.layers.len();
        let new_id = self.alloc_tab_id();
        let new_tab = DocumentTab::new(new_id, doc, None);
        self.tabs.push(new_tab);
        self.active_tab = self.tabs.len() - 1;
        self.show_welcome = false;
        self.active_tool = Tool::Move;
        self.set_info(format!(
            "\"{}\" ({slot_count}) {}",
            tpl.title(),
            tr("msg.doc.template_opened")
        ));
    }

    fn cancel_all_editing_modes(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.cancel_editing_modes();
        }
    }

    fn switch_language(&mut self, language: Language) {
        set_language(language);
        self.recent_store.language = language;
        self.recent_store.save_default();
        self.set_info(format!(
            "{} -> {}",
            tr("common.language"),
            language.native_label()
        ));
    }

    fn set_info(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), false));
    }

    fn set_error(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), true));
    }

    /// Menjalankan command pada tab aktif dan memperbarui seleksi layer.
    fn execute_command(&mut self, command: DocumentCommand, custom_info: Option<String>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let result = tab.commands.execute(&mut tab.document, command);
        match result {
            Ok(outcome) => {
                if !outcome.focus_layers.is_empty() {
                    tab.selected_layers = outcome.focus_layers;
                } else {
                    tab.sanitize_selection();
                }
                if let Some(msg) = custom_info {
                    self.set_info(msg);
                } else {
                    self.set_info(format!("{}.", tr(outcome.label)));
                }
            }
            Err(err) => {
                self.set_error(err.to_string());
            }
        }
    }

    /// Menjalankan command pada tab tertentu berdasarkan `tab_id` (misal dari hasil loader asinkron).
    fn execute_command_on_tab(
        &mut self,
        tab_id: u64,
        command: DocumentCommand,
        custom_info: Option<String>,
    ) {
        let Some(tab) = self.tab_by_id_mut(tab_id) else {
            return;
        };
        let result = tab.commands.execute(&mut tab.document, command);
        match result {
            Ok(outcome) => {
                if !outcome.focus_layers.is_empty() {
                    tab.selected_layers = outcome.focus_layers;
                } else {
                    tab.sanitize_selection();
                }
                if let Some(msg) = custom_info {
                    self.set_info(msg);
                } else {
                    self.set_info(format!("{}.", tr(outcome.label)));
                }
            }
            Err(err) => {
                self.set_error(err.to_string());
            }
        }
    }

    // =========================================================================
    // DOKUMEN, TAB & PENUTUPAN
    // =========================================================================

    fn open_new_document_dialog(&mut self) {
        self.cancel_all_editing_modes();
        let base_settings = self
            .active_tab_ref()
            .map(|t| t.document.settings.clone())
            .unwrap_or_default();
        self.new_doc_dialog
            .open_new(&base_settings, self.next_doc_number);
    }

    fn open_document_settings_dialog(&mut self) {
        let Some(settings) = self.active_tab_ref().map(|t| t.document.settings.clone()) else {
            return;
        };
        self.cancel_all_editing_modes();
        self.new_doc_dialog.open_edit(&settings);
    }

    fn request_close_tab_index(&mut self, idx: usize) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let tab_id = tab.id;
        if tab.commands.is_dirty() {
            self.switch_to_tab(idx);
            self.pending_close = Some(PendingCloseConfirm::CloseTab { tab_id });
        } else {
            let title = tab.display_title();
            self.remove_tab_by_id(tab_id);
            self.set_info(format!("Tab \"{title}\" {}", tr("msg.doc.tab_closed")));
        }
    }

    fn request_close_active_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.request_close_tab_index(self.active_tab);
        }
    }

    fn request_quit_app(&mut self, ctx: &egui::Context) {
        if let Some((idx, tab)) = self
            .tabs
            .iter()
            .enumerate()
            .find(|(_, t)| t.commands.is_dirty())
        {
            let tab_id = tab.id;
            self.switch_to_tab(idx);
            self.pending_close = Some(PendingCloseConfirm::QuitAppTab { tab_id });
        } else {
            self.allow_close_once = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn show_unsaved_changes_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_close else {
            return;
        };
        let target_tab_id = match pending {
            PendingCloseConfirm::CloseTab { tab_id }
            | PendingCloseConfirm::QuitAppTab { tab_id } => tab_id,
        };
        let Some(doc_name) = self
            .tab_index_by_id(target_tab_id)
            .and_then(|idx| self.tabs.get(idx))
            .map(DocumentTab::display_title)
        else {
            self.pending_close = None;
            return;
        };

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("unsaved_confirm_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
            });

        let mut choice: Option<&'static str> = None;
        let dialog_title = format!("{}  {}", icons::WARNING, tr("unsaved.title"));
        egui::Window::new(&dialog_title)
            .id(egui::Id::unique("unsaved_confirm_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen_rect.center())
            .constrain_to(screen_rect)
            .frame(theme::dialog_window_frame())
            .fixed_size([420.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::dialog_header_bar(ui, &dialog_title, true) {
                    choice = Some("cancel");
                }
                theme::dialog_body_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.label(format!("\"{doc_name}\" {}", tr("unsaved.body")));
                    ui.label(RichText::new(tr("unsaved.question")).small().weak());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(theme::danger_outline_button(tr("common.dont_save")))
                            .clicked()
                        {
                            choice = Some("discard");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if ui
                                .add(theme::confirm_button(format!(
                                    "{}  {}",
                                    icons::FLOPPY_DISK,
                                    tr("common.save")
                                )))
                                .clicked()
                            {
                                choice = Some("save");
                            }
                            if ui.add(theme::cancel_button(tr("common.cancel"))).clicked() {
                                choice = Some("cancel");
                            }
                        });
                    });
                });
            });

        match choice {
            Some("save") => {
                self.pending_close = None;
                self.after_save_close = Some(pending);
                self.trigger_save_tab(target_tab_id, false, ctx);
            }
            Some("discard") => {
                self.pending_close = None;
                match pending {
                    PendingCloseConfirm::CloseTab { tab_id } => {
                        self.remove_tab_by_id(tab_id);
                        self.set_info(format!(
                            "Tab \"{doc_name}\" {}",
                            tr("msg.doc.tab_closed_unsaved")
                        ));
                    }
                    PendingCloseConfirm::QuitAppTab { tab_id } => {
                        self.remove_tab_by_id(tab_id);
                        self.request_quit_app(ctx);
                    }
                }
            }
            Some("cancel") => {
                self.pending_close = None;
            }
            _ => {}
        }
    }

    // =========================================================================
    // SIMPAN & BUKA PROYEK
    // =========================================================================

    fn open_project_file_picker(&mut self, ctx: &egui::Context) {
        if self.open_project_dialog_open || self.project_io.is_busy() {
            return;
        }
        self.open_project_dialog_open = true;
        let tx = self.open_project_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Buka Proyek DM Studio (.dmps)")
                .add_filter(
                    "Proyek DM Studio (.dmps)",
                    &[PROJECT_EXTENSION, LEGACY_PROJECT_EXTENSION],
                )
                .pick_file();
            let _ = tx.send(picked);
            ctx_clone.request_repaint();
        });
    }

    fn start_load_project(&mut self, path: PathBuf, ctx: &egui::Context) {
        // Jika file proyek yang sama sudah terbuka di salah satu tab, langsung pindah ke tab itu.
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.current_project_path.as_ref() == Some(&path))
        {
            self.switch_to_tab(existing_idx);
            self.set_info(format!("{} {}", tr("msg.doc.already_open"), path.display()));
            return;
        }
        if self.project_io.is_busy() {
            self.set_info(tr("msg.doc.io_busy"));
            return;
        }
        self.cancel_all_editing_modes();
        let ctx_clone = ctx.clone();
        self.project_io.spawn_load(path, move || {
            ctx_clone.request_repaint();
        });
        self.set_info(tr("msg.doc.opening"));
    }

    fn trigger_save_active_tab(&mut self, save_as: bool, ctx: &egui::Context) {
        if let Some(tab_id) = self.active_tab_ref().map(|t| t.id) {
            self.trigger_save_tab(tab_id, save_as, ctx);
        }
    }

    fn trigger_save_tab(&mut self, tab_id: u64, save_as: bool, ctx: &egui::Context) {
        if self.project_io.is_busy() {
            self.set_info(tr("msg.doc.io_busy"));
            return;
        }
        let Some(idx) = self.tab_index_by_id(tab_id) else {
            return;
        };
        if !save_as && let Some(path) = self.tabs[idx].current_project_path.clone() {
            self.start_save_project_to(tab_id, path, ctx);
            return;
        }
        if self.save_project_dialog_open {
            return;
        }
        self.save_project_dialog_open = true;
        let tx = self.save_project_tx.clone();
        let ctx_clone = ctx.clone();
        let default_name = sanitize_pdf_filename(&self.tabs[idx].document.settings.name);

        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Simpan Proyek DM Studio (.dmps)")
                .add_filter("Proyek DM Studio (.dmps)", &[PROJECT_EXTENSION])
                .set_file_name(format!("{default_name}.{PROJECT_EXTENSION}"))
                .save_file()
                .map(|path| {
                    let final_path = if path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case(PROJECT_EXTENSION))
                    {
                        path
                    } else {
                        path.with_extension(PROJECT_EXTENSION)
                    };
                    (tab_id, final_path)
                });
            let _ = tx.send(picked);
            ctx_clone.request_repaint();
        });
    }

    fn start_save_project_to(&mut self, tab_id: u64, path: PathBuf, ctx: &egui::Context) {
        let Some(idx) = self.tab_index_by_id(tab_id) else {
            return;
        };
        let doc_clone = self.tabs[idx].document.clone();
        self.saving_tab_id = Some(tab_id);
        let ctx_clone = ctx.clone();
        self.project_io.spawn_save(doc_clone, path, move || {
            ctx_clone.request_repaint();
        });
        self.set_info(tr("msg.doc.saving"));
    }

    fn update_window_title(&mut self, ctx: &egui::Context) {
        let title = if let Some(tab) = self.active_tab_ref() {
            let dirty_mark = if tab.commands.is_dirty() { "*" } else { "" };
            format!("DM Studio — {}{dirty_mark}", tab.display_title())
        } else {
            "DM Studio — Editor Cetak Foto".to_owned()
        };
        if self.last_window_title != title {
            self.last_window_title = title.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }

    // =========================================================================
    // SUSUN OTOMATIS, EKSPOR PDF & GARIS POTONG
    // =========================================================================

    fn open_auto_layout_dialog(&mut self) {
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        if tab.document.layers.is_empty() {
            self.set_info(tr("msg.doc.need_photo_layout"));
            return;
        }
        let primary = tab.primary_selected_layer();
        let doc_snapshot = tab.document.clone();
        self.cancel_all_editing_modes();
        self.auto_layout_dialog.open_for(&doc_snapshot, primary);
    }

    fn open_placeholder_dialog(&mut self) {
        let Some(doc_snapshot) = self.active_tab_ref().map(|t| t.document.clone()) else {
            self.set_info(tr("msg.doc.need_first"));
            return;
        };
        self.cancel_all_editing_modes();
        self.placeholder_dialog.open_for(&doc_snapshot);
    }

    fn open_polaroid_add_dialog(&mut self) {
        let Some(doc_snapshot) = self.active_tab_ref().map(|t| t.document.clone()) else {
            self.set_info(tr("msg.doc.need_first"));
            return;
        };
        self.cancel_all_editing_modes();
        self.polaroid_dialog.open_add_slots(&doc_snapshot);
    }

    fn open_polaroid_edit_selected(&mut self) {
        let Some(tab) = self.active_tab_ref() else {
            self.set_info(tr("msg.doc.need_first"));
            return;
        };
        let target_ids: Vec<LayerId> = tab
            .selected_layers
            .iter()
            .copied()
            .filter(|id| {
                tab.document
                    .layer_by_id(*id)
                    .is_some_and(|l| !l.locked && !l.is_text())
            })
            .collect();
        if target_ids.is_empty() {
            self.set_info(tr("msg.polaroid.select_first"));
            return;
        }
        let existing = target_ids.iter().rev().find_map(|id| {
            tab.document
                .layer_by_id(*id)
                .and_then(|l| l.polaroid.clone())
        });
        self.cancel_all_editing_modes();
        self.polaroid_dialog
            .open_edit_selected(target_ids, existing);
    }

    fn open_blending_options_for(&mut self, clicked_layer: Option<LayerId>) {
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        let raw_ids: Vec<LayerId> = if let Some(lid) = clicked_layer {
            if tab.selected_layers.contains(&lid) && tab.selected_layers.len() > 1 {
                tab.selected_layers.clone()
            } else {
                vec![lid]
            }
        } else {
            tab.selected_layers.clone()
        };
        let target_ids: Vec<LayerId> = raw_ids
            .into_iter()
            .filter(|id| tab.document.layer_by_id(*id).is_some_and(|l| !l.locked))
            .collect();
        if target_ids.is_empty() {
            self.set_info(tr("msg.blending.select_first"));
            return;
        }
        let primary_id = clicked_layer
            .filter(|id| target_ids.contains(id))
            .or_else(|| target_ids.last().copied())
            .unwrap_or(target_ids[0]);
        let initial_style = tab
            .document
            .layer_by_id(primary_id)
            .map(|l| l.style)
            .unwrap_or_default();
        let target_label = if target_ids.len() > 1 {
            format!("{} {}", target_ids.len(), tr("opt.selected_count"))
        } else {
            tab.document
                .layer_by_id(primary_id)
                .map(|l| l.name.clone())
                .unwrap_or_default()
        };
        self.cancel_all_editing_modes();
        self.blending_dialog
            .open_for(target_ids, target_label, initial_style);
    }

    fn open_export_pdf_dialog(&mut self) {
        let Some(doc) = self.active_tab_ref().map(|t| t.document.clone()) else {
            return;
        };
        if self.pdf_exporter.is_busy() {
            self.set_info(tr("msg.doc.pdf_busy"));
            return;
        }
        self.cancel_all_editing_modes();
        self.export_pdf_dialog.open_with(&doc);
    }

    fn start_save_pdf_file_picker(&mut self, options: PdfExportOptions, ctx: &egui::Context) {
        if self.save_pdf_dialog_open {
            return;
        }
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        let tab_id = tab.id;
        let default_name = sanitize_pdf_filename(&tab.document.settings.name);
        self.save_pdf_dialog_open = true;
        let tx = self.save_pdf_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Simpan PDF Ukuran Asli")
                .add_filter("Dokumen PDF", &["pdf"])
                .set_file_name(format!("{default_name}.pdf"))
                .save_file()
                .map(|path| {
                    let final_path = if path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                    {
                        path
                    } else {
                        path.with_extension("pdf")
                    };
                    (tab_id, final_path, options)
                });
            let _ = tx.send(picked);
            ctx_clone.request_repaint();
        });
    }

    fn open_print_preview_dialog(&mut self) {
        let Some(doc) = self.active_tab_ref().map(|t| t.document.clone()) else {
            return;
        };
        self.cancel_all_editing_modes();
        self.print_preview_dialog.open_for(&doc);
    }

    fn trigger_print_via_pdf(&mut self, include_cut_marks: bool, ctx: &egui::Context) {
        if self.pdf_exporter.is_busy() {
            self.set_info(tr("msg.doc.print_busy"));
            return;
        }
        let Some(doc_clone) = self.active_tab_ref().map(|t| t.document.clone()) else {
            return;
        };
        self.cancel_all_editing_modes();
        let temp_pdf = std::env::temp_dir().join("DM_Studio_Siap_Cetak.pdf");
        let options = PdfExportOptions {
            include_cut_marks,
            jpeg_quality: 95,
            open_after_export: true,
            is_print_flow: true,
        };
        let ctx_clone = ctx.clone();
        self.pdf_exporter
            .spawn_export(doc_clone, temp_pdf, options, move || {
                ctx_clone.request_repaint();
            });
        self.set_info(tr("msg.doc.prep_print_pdf"));
    }

    fn toggle_cut_marks(&mut self) {
        let Some(mut next) = self.active_tab_ref().map(|t| t.document.cut_marks) else {
            return;
        };
        next.enabled = !next.enabled;
        let msg = if next.enabled {
            format!("{} ({}).", tr("msg.cut_marks.enabled"), next.style.label())
        } else {
            tr("msg.cut_marks.hidden")
        };
        self.execute_command(DocumentCommand::SetCutMarks(next), Some(msg));
    }

    fn set_cut_marks_style(&mut self, style: CutMarksStyle) {
        let Some(mut next) = self.active_tab_ref().map(|t| t.document.cut_marks) else {
            return;
        };
        next.style = style;
        next.enabled = true;
        self.execute_command(
            DocumentCommand::SetCutMarks(next),
            Some(format!(
                "{} {}.",
                tr("msg.cut_marks.style_changed"),
                style.label()
            )),
        );
    }

    // =========================================================================
    // IMPOR, TEMPEL, SALIN, MULTI-SELECT
    // =========================================================================

    fn open_import_photo_dialog(&mut self, ctx: &egui::Context) {
        self.open_photo_picker_with_target(None, false, ctx);
    }

    fn open_fill_placeholder_dialog(&mut self, placeholder_id: LayerId, ctx: &egui::Context) {
        self.open_photo_picker_with_target(Some(placeholder_id), false, ctx);
    }

    fn open_import_assets_dialog(&mut self, ctx: &egui::Context) {
        self.open_photo_picker_with_target(None, true, ctx);
    }

    fn open_photo_picker_with_target(
        &mut self,
        fill_placeholder_id: Option<LayerId>,
        register_assets_only: bool,
        ctx: &egui::Context,
    ) {
        if self.file_dialog_open {
            return;
        }
        let Some(tab_id) = self.active_tab_ref().map(|t| t.id) else {
            self.set_info(tr("msg.doc.need_first"));
            return;
        };
        self.file_dialog_open = true;
        let tx = self.file_dialog_tx.clone();
        let ctx_clone = ctx.clone();
        let target = LoaderTarget {
            tab_id,
            fill_placeholder_id,
            register_assets_only,
        };

        thread::spawn(move || {
            let picked = if fill_placeholder_id.is_some() {
                rfd::FileDialog::new()
                    .set_title("Pilih Foto untuk Mengisi Placeholder")
                    .add_filter("Gambar Foto", SUPPORTED_IMAGE_EXTENSIONS)
                    .pick_file()
                    .into_iter()
                    .collect()
            } else if register_assets_only {
                rfd::FileDialog::new()
                    .set_title("Impor Foto ke Panel Foto & Aset")
                    .add_filter("Gambar Foto", SUPPORTED_IMAGE_EXTENSIONS)
                    .pick_files()
                    .unwrap_or_default()
            } else {
                rfd::FileDialog::new()
                    .set_title("Impor Foto ke Kanvas")
                    .add_filter("Gambar Foto", SUPPORTED_IMAGE_EXTENSIONS)
                    .pick_files()
                    .unwrap_or_default()
            };
            let _ = tx.send((target, picked));
            ctx_clone.request_repaint();
        });
    }

    fn trigger_paste(&mut self, ctx: &egui::Context) {
        let Some((tab_id, selected_placeholder)) = self.active_tab_ref().map(|t| {
            let ph = if t.selected_layers.len() == 1 {
                let id = t.selected_layers[0];
                t.document
                    .layer_by_id(id)
                    .filter(|l| !l.locked && l.is_placeholder())
                    .map(|l| l.id)
            } else {
                None
            };
            (t.id, ph)
        }) else {
            self.set_info(tr("msg.doc.need_paste"));
            return;
        };
        self.cancel_all_editing_modes();
        let current_seq = clipboard_sequence_number();

        if selected_placeholder.is_none()
            && let Some(copied) = self.copied_layers.clone()
            && copied.os_clipboard_seq.is_some()
            && copied.os_clipboard_seq == current_seq
        {
            let count = copied.layers.len();
            let msg = if count > 1 {
                format!("{count} layer berhasil ditempel.")
            } else {
                "Layer berhasil ditempel.".to_owned()
            };
            self.execute_command(
                DocumentCommand::PasteCopiedLayers {
                    layers: copied.layers,
                    assets: copied.assets,
                },
                Some(msg),
            );
            return;
        }

        let target = LoaderTarget {
            tab_id,
            fill_placeholder_id: selected_placeholder,
            register_assets_only: false,
        };

        match read_clipboard_images() {
            Ok(ClipboardImageContent::ImageFiles(paths)) => {
                let count = paths.len();
                let ctx_clone = ctx.clone();
                self.loader_targets.push_back(target);
                self.loader.spawn_load_files(paths, None, move || {
                    ctx_clone.request_repaint();
                });
                self.set_info(format!("{count} {}", tr("msg.doc.loading_clip_files")));
            }
            Ok(ClipboardImageContent::BitmapRgba {
                width,
                height,
                bytes,
            }) => {
                let paste_num = self.active_tab_mut().map_or(1, |t| {
                    let n = t.paste_counter;
                    t.paste_counter += 1;
                    n
                });
                let name = format!("{} {paste_num}", tr("layer.default.pasted"));
                let ctx_clone = ctx.clone();
                self.loader_targets.push_back(target);
                self.loader
                    .spawn_load_clipboard_rgba(width, height, bytes, name, move || {
                        ctx_clone.request_repaint();
                    });
                self.set_info(tr("msg.doc.processing_clip"));
            }
            Ok(ClipboardImageContent::EmptyOrNotImage) => {
                self.set_error(
                    "Clipboard tidak berisi gambar atau file gambar. Salin foto dulu lalu tekan Ctrl+V.",
                );
            }
            Err(err) => {
                self.set_error(err);
            }
        }
    }

    fn copy_selected_layers(&mut self, cut: bool) {
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        if tab.selected_layers.is_empty() {
            self.set_info(tr("msg.layer.select_first"));
            return;
        }

        let mut layers = Vec::new();
        let mut assets = Vec::new();
        let mut seen_assets: HashSet<ImageAssetId> = HashSet::new();

        for &id in &tab.selected_layers {
            if let Some(layer) = tab.document.layer_by_id(id).cloned() {
                if let Some(aid) = layer.image_asset_id()
                    && seen_assets.insert(aid)
                    && let Some(asset) = tab.document.asset_by_id(aid).cloned()
                {
                    assets.push(asset);
                }
                layers.push(layer);
            }
        }
        if layers.is_empty() {
            return;
        }

        let count = layers.len();
        let layer_ids: Vec<LayerId> = layers.iter().map(|l| l.id).collect();
        self.copied_layers = Some(CopiedLayersState {
            layers,
            assets,
            os_clipboard_seq: clipboard_sequence_number(),
        });

        if cut {
            self.cancel_all_editing_modes();
            let msg = if count > 1 {
                format!("{count} {}", tr("msg.layer.cut_many"))
            } else {
                tr("msg.layer.cut_one")
            };
            self.execute_command(DocumentCommand::RemoveLayers { layer_ids }, Some(msg));
        } else if count > 1 {
            self.set_info(format!("{count} {}", tr("msg.layer.copied_many")));
        } else {
            self.set_info(tr("msg.layer.copied_one"));
        }
    }

    fn select_all_layers(&mut self) {
        self.cancel_all_editing_modes();
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let ids: Vec<LayerId> = tab
            .document
            .layers
            .iter()
            .filter(|l| l.visible && !l.locked)
            .map(|l| l.id)
            .collect();
        let count = ids.len();
        tab.selected_layers = ids;
        self.active_tool = Tool::Move;
        if count > 0 {
            self.set_info(format!("{count} {}", tr("msg.layer.selected_all")));
        } else {
            self.set_info(tr("msg.layer.no_active"));
        }
    }

    fn deselect_all_layers(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.selected_layers.clear();
        }
        self.set_info(tr("msg.layer.deselected"));
    }

    fn duplicate_selected_layers(&mut self) {
        let Some(layer_ids) = self
            .active_tab_ref()
            .map(|t| t.selected_layers.clone())
            .filter(|v| !v.is_empty())
        else {
            self.set_info(tr("msg.layer.select_dup"));
            return;
        };
        let count = layer_ids.len();
        self.cancel_all_editing_modes();
        let msg = if count > 1 {
            format!("{count} {}", tr("msg.layer.dup_many"))
        } else {
            tr("msg.layer.dup_one")
        };
        self.execute_command(DocumentCommand::DuplicateLayers { layer_ids }, Some(msg));
    }

    fn delete_selected_layers(&mut self) {
        let Some(layer_ids) = self
            .active_tab_ref()
            .map(|t| t.selected_layers.clone())
            .filter(|v| !v.is_empty())
        else {
            return;
        };
        let count = layer_ids.len();
        self.cancel_all_editing_modes();
        let msg = if count > 1 {
            format!("{count} {}", tr("msg.layer.del_many"))
        } else {
            tr("msg.layer.del_one")
        };
        self.execute_command(DocumentCommand::RemoveLayers { layer_ids }, Some(msg));
    }

    fn rotate_selected_layers(&mut self, quarter_cw: u8) {
        let Some(layer_ids) = self
            .active_tab_ref()
            .map(|t| t.selected_layers.clone())
            .filter(|v| !v.is_empty())
        else {
            self.set_info(tr("msg.layer.select_rotate"));
            return;
        };
        self.cancel_all_editing_modes();
        self.execute_command(
            DocumentCommand::RotateLayers {
                layer_ids,
                quarter_cw,
            },
            None,
        );
    }

    fn flip_selected_layers(&mut self, horizontal: bool) {
        let Some(layer_ids) = self
            .active_tab_ref()
            .map(|t| t.selected_layers.clone())
            .filter(|v| !v.is_empty())
        else {
            self.set_info(tr("msg.layer.select_flip"));
            return;
        };
        self.cancel_all_editing_modes();
        self.execute_command(
            DocumentCommand::FlipLayers {
                layer_ids,
                horizontal,
            },
            None,
        );
    }

    fn align_selected_layers(&mut self, alignment: LayerAlignment) {
        let Some((items, printable_area)) = self.active_tab_ref().map(|tab| {
            let area = tab.document.printable_area_mm();
            let list: Vec<(LayerId, f64, f64, f64, f64)> = tab
                .selected_layers
                .iter()
                .filter_map(|&id| {
                    let l = tab.document.layer_by_id(id)?;
                    if l.locked {
                        None
                    } else {
                        Some((l.id, l.x_mm, l.y_mm, l.width_mm, l.height_mm))
                    }
                })
                .collect();
            (list, area)
        }) else {
            return;
        };
        if items.is_empty() {
            self.set_info(tr("msg.layer.select_align"));
            return;
        }
        let placements = compute_alignment_placements(&items, printable_area, alignment);
        self.cancel_all_editing_modes();
        self.execute_command(
            DocumentCommand::AlignLayers {
                placements,
                alignment,
            },
            Some(format!("{} {}", alignment.label(), tr("msg.layer.aligned"))),
        );
    }

    fn center_selected_on_paper(&mut self) {
        let Some(items_and_doc) = self.active_tab_ref().map(|tab| {
            let doc_w = tab.document.width_mm();
            let doc_h = tab.document.height_mm();
            let list: Vec<(LayerId, f64, f64, f64, f64)> = tab
                .selected_layers
                .iter()
                .filter_map(|&id| {
                    let l = tab.document.layer_by_id(id)?;
                    if l.locked {
                        None
                    } else {
                        Some((l.id, l.x_mm, l.y_mm, l.width_mm, l.height_mm))
                    }
                })
                .collect();
            (list, doc_w, doc_h)
        }) else {
            return;
        };
        let (items, doc_w, doc_h) = items_and_doc;
        if items.is_empty() {
            self.set_info(tr("msg.layer.select_center"));
            return;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(_, x, y, w, h) in &items {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + w);
            max_y = max_y.max(y + h);
        }
        let dx_mm = (doc_w - (max_x - min_x)) / 2.0 - min_x;
        let dy_mm = (doc_h - (max_y - min_y)) / 2.0 - min_y;
        let layer_ids: Vec<LayerId> = items.into_iter().map(|(id, ..)| id).collect();
        self.cancel_all_editing_modes();
        self.execute_command(
            DocumentCommand::MoveLayersDelta {
                layer_ids,
                dx_mm,
                dy_mm,
            },
            Some(tr("msg.layer.centered")),
        );
    }

    // =========================================================================
    // FREE TRANSFORM, CROP, WARNA, TEKS
    // =========================================================================

    fn start_free_transform(&mut self, layer_id: LayerId) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let Some(layer) = tab.document.layer_by_id(layer_id) else {
            return;
        };
        if layer.locked {
            self.set_error(tr("msg.ft.locked"));
            return;
        }
        let state = FreeTransformState::from_layer(layer);
        let focus_rect_mm = (state.x_mm, state.y_mm, state.width_mm, state.height_mm);
        let auto_focus = tab.canvas.auto_zoom_focus_on_edit;
        if auto_focus && !tab.has_focus_editing_mode() {
            tab.canvas.save_camera_for_focus();
        }
        tab.crop_session = None;
        tab.color_session = None;
        tab.text_session = None;
        tab.canvas.cancel_active_drag();
        tab.canvas.reset_context_bars();

        tab.selected_layers = vec![layer_id];
        tab.free_transform = Some(state);
        if auto_focus {
            tab.canvas
                .animate_focus_on_rect_mm(&tab.document, focus_rect_mm);
        }
        self.active_tool = Tool::Move;
        self.set_info(tr("msg.ft.hint"));
    }

    fn confirm_free_transform(&mut self) {
        let Some(ft) = self.active_tab_mut().and_then(|t| t.free_transform.take()) else {
            return;
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.canvas.cancel_active_drag();
            tab.canvas.reset_context_bars();
            tab.canvas.restore_saved_camera_smooth();
        }
        self.execute_command(
            DocumentCommand::TransformLayer {
                layer_id: ft.layer_id,
                x_mm: ft.x_mm,
                y_mm: ft.y_mm,
                width_mm: ft.width_mm,
                height_mm: ft.height_mm,
            },
            Some(format!(
                "{} ({:.1} × {:.1} mm).",
                tr("msg.ft.applied"),
                ft.width_mm,
                ft.height_mm
            )),
        );
    }

    fn cancel_free_transform(&mut self) {
        if let Some(tab) = self.active_tab_mut()
            && tab.free_transform.take().is_some()
        {
            tab.canvas.cancel_active_drag();
            tab.canvas.reset_context_bars();
            tab.canvas.restore_saved_camera_smooth();
            self.set_info(tr("msg.ft.cancelled"));
        }
    }

    fn start_crop(&mut self, target_layer: Option<LayerId>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let layer_id = target_layer
            .or_else(|| {
                tab.primary_selected_layer()
                    .filter(|id| tab.document.layer_by_id(*id).is_some_and(Layer::is_image))
            })
            .or_else(|| {
                tab.document
                    .layers
                    .iter()
                    .rev()
                    .find(|l| l.is_image())
                    .map(|l| l.id)
            });

        let Some(layer_id) = layer_id else {
            self.set_info(tr("msg.crop.need_photo"));
            return;
        };
        let Some(layer) = tab.document.layer_by_id(layer_id) else {
            return;
        };
        if !layer.is_image() {
            self.set_info(tr("msg.crop.photo_only"));
            return;
        }
        if layer.locked {
            self.set_error(tr("msg.crop.locked"));
            return;
        }
        let (orig_w, orig_h) = layer
            .image_asset_id()
            .and_then(|aid| tab.document.asset_by_id(aid))
            .map_or((1000, 1000), |a| {
                (a.original_width_px, a.original_height_px)
            });

        let session = CropSessionState::from_layer(layer, orig_w, orig_h);
        let focus_rect_mm = session.full_rect_mm;
        let auto_focus = tab.canvas.auto_zoom_focus_on_edit;
        if auto_focus && !tab.has_focus_editing_mode() {
            tab.canvas.save_camera_for_focus();
        }
        // Tutup mode edit lain tanpa memulihkan kamera crop yang baru saja disimpan
        tab.free_transform = None;
        tab.color_session = None;
        tab.text_session = None;
        tab.canvas.cancel_active_drag();
        tab.canvas.reset_context_bars();

        tab.selected_layers = vec![layer_id];
        tab.crop_session = Some(session);
        if auto_focus {
            tab.canvas
                .animate_focus_on_rect_mm(&tab.document, focus_rect_mm);
        }
        self.active_tool = Tool::Crop;
        self.set_info(tr("msg.crop.hint"));
    }

    fn confirm_crop(&mut self) {
        let Some(cs) = self.active_tab_mut().and_then(|t| t.crop_session.take()) else {
            return;
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.canvas.cancel_active_drag();
            tab.canvas.reset_context_bars();
            tab.canvas.restore_saved_camera_smooth();
        }
        let (x_mm, y_mm, width_mm, height_mm) = cs
            .polaroid_card_rect_mm
            .unwrap_or_else(|| cs.computed_result_rect_mm());
        let preset_name = cs.active_label();
        self.execute_command(
            DocumentCommand::ApplyLayerCrop {
                layer_id: cs.layer_id,
                crop: cs.crop,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            },
            Some(format!(
                "{} ({preset_name}) {}: {width_mm:.1} × {height_mm:.1} mm.",
                tr("opt.crop"),
                tr("msg.crop.applied")
            )),
        );
        self.active_tool = Tool::Move;
    }

    fn cancel_crop(&mut self) {
        if let Some(tab) = self.active_tab_mut()
            && tab.crop_session.take().is_some()
        {
            tab.canvas.cancel_active_drag();
            tab.canvas.reset_context_bars();
            tab.canvas.restore_saved_camera_smooth();
            self.active_tool = Tool::Move;
            self.set_info(tr("msg.crop.cancelled"));
        }
    }

    fn reset_layer_crop(&mut self, layer_id: LayerId) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let Some(layer) = tab.document.layer_by_id(layer_id) else {
            return;
        };
        if layer.is_text() {
            return;
        }
        if layer.locked {
            self.set_error(tr("msg.crop.reset_locked"));
            return;
        }
        let (orig_w, orig_h) = layer
            .image_asset_id()
            .and_then(|aid| tab.document.asset_by_id(aid))
            .map_or((1000, 1000), |a| {
                (a.original_width_px, a.original_height_px)
            });

        let (x_mm, y_mm, width_mm, height_mm) = if layer.polaroid.is_some() {
            (layer.x_mm, layer.y_mm, layer.width_mm, layer.height_mm)
        } else {
            compute_reset_crop_rect_mm(
                layer.x_mm,
                layer.y_mm,
                layer.width_mm,
                layer.height_mm,
                layer.crop,
                orig_w,
                orig_h,
            )
        };

        let was_cropping = tab.crop_session.take().is_some();
        tab.canvas.cancel_active_drag();
        tab.canvas.reset_context_bars();
        if was_cropping {
            tab.canvas.restore_saved_camera_smooth();
        }
        self.active_tool = Tool::Move;
        self.execute_command(
            DocumentCommand::ResetLayerCrop {
                layer_id,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            },
            Some(tr("msg.crop.reset_done")),
        );
    }

    fn start_color_adjust(&mut self, target_layer: Option<LayerId>) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let layer_id = target_layer
            .or_else(|| {
                tab.primary_selected_layer()
                    .filter(|id| tab.document.layer_by_id(*id).is_some_and(Layer::is_image))
            })
            .or_else(|| {
                tab.document
                    .layers
                    .iter()
                    .rev()
                    .find(|l| l.is_image())
                    .map(|l| l.id)
            });

        let Some(layer_id) = layer_id else {
            self.set_info(tr("msg.color.need_photo"));
            return;
        };
        let Some(layer) = tab.document.layer_by_id(layer_id) else {
            return;
        };
        if !layer.is_image() {
            self.set_info(tr("msg.color.photo_only"));
            return;
        }
        if layer.locked {
            self.set_error(tr("msg.color.locked"));
            return;
        }

        let initial_color = layer.color;
        let focus_rect_mm = (layer.x_mm, layer.y_mm, layer.width_mm, layer.height_mm);
        let auto_focus = tab.canvas.auto_zoom_focus_on_edit;
        if auto_focus && !tab.has_focus_editing_mode() {
            tab.canvas.save_camera_for_focus();
        }
        tab.free_transform = None;
        tab.crop_session = None;
        tab.text_session = None;
        tab.canvas.cancel_active_drag();
        tab.canvas.reset_context_bars();

        tab.selected_layers = vec![layer_id];
        tab.color_session = Some(ColorSessionState {
            layer_id,
            adjustments: initial_color,
        });
        if auto_focus {
            tab.canvas
                .animate_focus_on_rect_mm(&tab.document, focus_rect_mm);
        }
        self.active_tool = Tool::Brightness;
        self.set_info(tr("msg.color.hint"));
    }

    fn confirm_color_adjust(&mut self) {
        let Some(cs) = self.active_tab_mut().and_then(|t| t.color_session.take()) else {
            return;
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.canvas.restore_saved_camera_smooth();
        }
        self.execute_command(
            DocumentCommand::SetLayerColorAdjustments {
                layer_id: cs.layer_id,
                color: cs.adjustments,
            },
            Some(tr("msg.color.applied")),
        );
        self.active_tool = Tool::Move;
    }

    fn cancel_color_adjust(&mut self) {
        if let Some(tab) = self.active_tab_mut()
            && tab.color_session.take().is_some()
        {
            tab.canvas.restore_saved_camera_smooth();
            self.active_tool = Tool::Move;
            self.set_info(tr("msg.color.cancelled"));
        }
    }

    fn reset_layer_color(&mut self, layer_id: LayerId) {
        if let Some(tab) = self.active_tab_mut()
            && tab.color_session.take().is_some()
        {
            tab.canvas.restore_saved_camera_smooth();
        }
        self.active_tool = Tool::Move;
        self.execute_command(
            DocumentCommand::SetLayerColorAdjustments {
                layer_id,
                color: ColorAdjustments::neutral(),
            },
            Some(tr("msg.color.reset_done")),
        );
    }

    fn start_new_text_at(&mut self, x_mm: f64, y_mm: f64) {
        let style = self.default_text_style.clone();
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.cancel_editing_modes();
        let (est_w, est_h) = estimate_text_box_mm(&style);
        let clamped_x = (x_mm - est_w / 2.0).clamp(0.0, (tab.document.width_mm() - est_w).max(0.0));
        let clamped_y =
            (y_mm - est_h / 2.0).clamp(0.0, (tab.document.height_mm() - est_h).max(0.0));
        tab.text_session = Some(TextSessionState::new_at(clamped_x, clamped_y, &style));
        self.active_tool = Tool::Text;
        self.set_info(tr("msg.text.hint_new"));
    }

    fn start_edit_text_layer(&mut self, layer_id: LayerId) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let Some(layer) = tab.document.layer_by_id(layer_id).cloned() else {
            return;
        };
        let Some(text_data) = layer.text_data().cloned() else {
            return;
        };
        if layer.locked {
            self.set_error(tr("msg.text.locked"));
            return;
        }
        tab.cancel_editing_modes();
        tab.selected_layers = vec![layer_id];
        tab.text_session = Some(TextSessionState::edit_layer(&layer, &text_data));
        self.active_tool = Tool::Text;
        self.set_info(tr("msg.text.hint_edit"));
    }

    fn confirm_text_edit(&mut self) {
        let Some(ts) = self.active_tab_mut().and_then(|t| t.text_session.take()) else {
            return;
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.canvas.reset_context_bars();
        }
        if ts.data.content.trim().is_empty() {
            self.active_tool = Tool::Move;
            self.set_info(tr("msg.text.empty"));
            return;
        }

        let (width_mm, height_mm) = match (ts.measured_width_mm, ts.measured_height_mm) {
            (Some(w), Some(h)) if w.is_finite() && h.is_finite() => (w, h),
            _ => estimate_text_box_mm(&ts.data),
        };
        if let Some(layer_id) = ts.editing_layer_id {
            self.execute_command(
                DocumentCommand::UpdateTextLayer {
                    layer_id,
                    text: ts.data,
                    x_mm: ts.x_mm,
                    y_mm: ts.y_mm,
                    width_mm,
                    height_mm,
                },
                Some(tr("msg.text.updated")),
            );
        } else {
            self.execute_command(
                DocumentCommand::AddTextLayer {
                    text: ts.data,
                    x_mm: ts.x_mm,
                    y_mm: ts.y_mm,
                    width_mm,
                    height_mm,
                },
                Some(tr("msg.text.added")),
            );
        }
        // Tetap di alat Teks (`T`) ala Photoshop agar pengguna bebas klik lagi untuk tambah teks baru.
    }

    fn cancel_text_edit(&mut self) {
        if let Some(tab) = self.active_tab_mut()
            && tab.text_session.take().is_some()
        {
            tab.canvas.reset_context_bars();
            self.set_info(tr("msg.text.cancelled"));
        }
    }

    // =========================================================================
    // POLLING TUGAS LATAR BELAKANG & DRAG-DROP
    // =========================================================================

    fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        while let Ok((target, paths)) = self.file_dialog_rx.try_recv() {
            self.file_dialog_open = false;
            if !paths.is_empty() && self.tab_index_by_id(target.tab_id).is_some() {
                let count = paths.len();
                let ctx_clone = ctx.clone();
                self.loader_targets.push_back(target);
                self.loader.spawn_load_files(paths, None, move || {
                    ctx_clone.request_repaint();
                });
                self.set_info(format!("{count} {}", tr("msg.doc.loading_photos")));
            }
        }

        while let Ok(picked) = self.save_pdf_rx.try_recv() {
            self.save_pdf_dialog_open = false;
            if let Some((tab_id, path, options)) = picked
                && let Some(idx) = self.tab_index_by_id(tab_id)
            {
                let doc_clone = self.tabs[idx].document.clone();
                let ctx_clone = ctx.clone();
                self.pdf_exporter
                    .spawn_export(doc_clone, path, options, move || {
                        ctx_clone.request_repaint();
                    });
                self.set_info(tr("msg.doc.exporting_pdf"));
            }
        }

        while let Ok(picked) = self.open_project_rx.try_recv() {
            self.open_project_dialog_open = false;
            if let Some(path) = picked {
                self.start_load_project(path, ctx);
            }
        }

        while let Ok(picked) = self.save_project_rx.try_recv() {
            self.save_project_dialog_open = false;
            if let Some((tab_id, path)) = picked {
                self.start_save_project_to(tab_id, path, ctx);
            } else {
                self.after_save_close = None;
            }
        }

        for proj_ev in self.project_io.poll_events() {
            match proj_ev {
                ProjectIoEvent::Saved { path, result } => {
                    let saved_tab_id = self.saving_tab_id.take();
                    match result {
                        Ok(()) => {
                            if let Some(tid) = saved_tab_id
                                && let Some(tab) = self.tab_by_id_mut(tid)
                            {
                                tab.current_project_path = Some(path.clone());
                                tab.commands.mark_saved();
                            }
                            self.recent_store.record_path(&path);
                            self.recent_store.save_default();
                            self.welcome_screen.invalidate_thumbnail(&path);
                            self.set_info(format!(
                                "{} {}",
                                tr("panel.status.project_saved"),
                                path.display()
                            ));
                            if let Some(pending) = self.after_save_close.take() {
                                match pending {
                                    PendingCloseConfirm::CloseTab { tab_id } => {
                                        self.remove_tab_by_id(tab_id);
                                    }
                                    PendingCloseConfirm::QuitAppTab { tab_id } => {
                                        self.remove_tab_by_id(tab_id);
                                        self.request_quit_app(ctx);
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            self.after_save_close = None;
                            self.set_error(err);
                        }
                    }
                }
                ProjectIoEvent::Loaded { path, result } => match result {
                    Ok(loaded) => {
                        let new_id = self.alloc_tab_id();
                        let new_tab = DocumentTab::new(new_id, loaded.document, Some(loaded.path));

                        // Jika hanya ada 1 tab awal yang masih kosong dan bersih, ganti langsung
                        // agar ruang kerja rapi tanpa menyisakan tab kosong.
                        if self.tabs.len() == 1 && self.tabs[0].is_untouched_empty() {
                            self.tabs[0] = new_tab;
                            self.active_tab = 0;
                        } else {
                            self.tabs.push(new_tab);
                            self.active_tab = self.tabs.len() - 1;
                        }
                        self.show_welcome = false;
                        self.active_tool = Tool::Move;
                        self.recent_store.record_path(&path);
                        self.recent_store.save_default();
                        self.welcome_screen.invalidate_thumbnail(&path);

                        if loaded.warnings.is_empty() {
                            self.set_info(format!(
                                "{} {}",
                                tr("panel.status.project_opened"),
                                path.display()
                            ));
                        } else {
                            self.set_error(format!(
                                "{} ({}) {}",
                                tr("panel.status.project_opened_warn"),
                                loaded.warnings.len(),
                                loaded.warnings[0]
                            ));
                        }
                    }
                    Err(err) => {
                        self.set_error(err);
                    }
                },
            }
        }

        for props_done in self.printer.poll_properties_results() {
            self.print_preview_dialog
                .apply_printer_properties_result(&props_done.printer_name, props_done.result);
        }

        for print_done in self.printer.poll_print_results() {
            match print_done.result {
                Ok(()) => {
                    self.set_info(format!(
                        "{} {} {} \"{}\".",
                        tr("msg.print.sent_pre"),
                        print_done.copies,
                        tr("msg.print.sent_post"),
                        print_done.printer_name
                    ));
                }
                Err(err) => {
                    self.set_error(err);
                }
            }
        }

        for export_done in self.pdf_exporter.poll_results() {
            match export_done.result {
                Ok(()) => {
                    if export_done.open_after_export
                        && let Err(err) = open_file_in_system_viewer(&export_done.output_path)
                    {
                        self.set_error(err);
                        continue;
                    }
                    if export_done.is_print_flow {
                        self.set_info(tr("msg.pdf.print_ready"));
                    } else {
                        self.set_info(format!(
                            "{} {}",
                            tr("msg.pdf.exported"),
                            export_done.output_path.display()
                        ));
                    }
                }
                Err(err) => {
                    self.set_error(err);
                }
            }
        }

        for batch in self.loader.poll_results() {
            let target = self.loader_targets.pop_front().or_else(|| {
                self.active_tab_ref().map(|t| LoaderTarget {
                    tab_id: t.id,
                    fill_placeholder_id: None,
                    register_assets_only: false,
                })
            });
            let Some(target) = target else {
                continue;
            };
            let tab_id = target.tab_id;

            let loaded_count = batch.items.len();
            if loaded_count > 0 {
                if let Some(tab) = self.tab_by_id_mut(tab_id) {
                    tab.cancel_editing_modes();
                }

                if target.register_assets_only {
                    let info_msg = if batch.errors.is_empty() {
                        format!("{loaded_count} {}", tr("msg.assets.imported"))
                    } else {
                        format!(
                            "{loaded_count} {} ({} {})",
                            tr("msg.assets.imported"),
                            batch.errors.len(),
                            tr("msg.assets.imported_unsupported")
                        )
                    };
                    self.execute_command_on_tab(
                        tab_id,
                        DocumentCommand::RegisterImageAssets { items: batch.items },
                        Some(info_msg),
                    );
                    continue;
                }

                if let Some(first_slot_id) = target.fill_placeholder_id {
                    // Isi bingkai Placeholder yang dituju (dan jika banyak foto diseret sekaligus,
                    // isi slot Placeholder kosong berikutnya secara berurutan!).
                    let mut remaining_items = Vec::new();
                    let mut filled_count = 0usize;
                    let mut items_iter = batch.items.into_iter();

                    if let Some(first_item) = items_iter.next() {
                        let name = first_item.suggested_name.clone();
                        self.execute_command_on_tab(
                            tab_id,
                            DocumentCommand::FillPlaceholderWithImage {
                                placeholder_id: first_slot_id,
                                item: first_item,
                            },
                            Some(format!("\"{name}\" {}", tr("msg.placeholder.filled_named"))),
                        );
                        filled_count += 1;
                    }

                    for item in items_iter {
                        let next_slot = self.tab_index_by_id(tab_id).and_then(|idx| {
                            self.tabs[idx]
                                .document
                                .layers
                                .iter()
                                .find(|l| l.visible && !l.locked && l.is_placeholder())
                                .map(|l| l.id)
                        });
                        if let Some(slot_id) = next_slot {
                            self.execute_command_on_tab(
                                tab_id,
                                DocumentCommand::FillPlaceholderWithImage {
                                    placeholder_id: slot_id,
                                    item,
                                },
                                None,
                            );
                            filled_count += 1;
                        } else {
                            remaining_items.push(item);
                        }
                    }

                    if !remaining_items.is_empty() {
                        let extra = remaining_items.len();
                        self.execute_command_on_tab(
                            tab_id,
                            DocumentCommand::AddImageLayers {
                                items: remaining_items,
                                anchor_center_mm: batch.anchor_center_mm,
                            },
                            Some(format!(
                                "{filled_count} {}, {extra} {}",
                                tr("msg.placeholder.filled_extra_pre"),
                                tr("msg.placeholder.filled_extra_post")
                            )),
                        );
                    } else if filled_count > 1 {
                        self.set_info(format!(
                            "{filled_count} {}",
                            tr("msg.placeholder.filled_multi")
                        ));
                    }
                } else {
                    let info_msg = if batch.errors.is_empty() {
                        if loaded_count == 1 {
                            format!(
                                "\"{}\" {}",
                                batch.items[0].suggested_name,
                                tr("msg.layer.added_one")
                            )
                        } else {
                            format!("{loaded_count} {}", tr("msg.layer.added_many"))
                        }
                    } else {
                        format!(
                            "{loaded_count} {} ({} {})",
                            tr("msg.layer.added_many"),
                            batch.errors.len(),
                            tr("msg.layer.added_partial")
                        )
                    };

                    self.execute_command_on_tab(
                        tab_id,
                        DocumentCommand::AddImageLayers {
                            items: batch.items,
                            anchor_center_mm: batch.anchor_center_mm,
                        },
                        Some(info_msg),
                    );
                }
                self.active_tool = Tool::Move;
            } else if let Some(first_err) = batch.errors.first() {
                self.set_error(first_err.clone());
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }

        let paths: Vec<PathBuf> = dropped
            .into_iter()
            .map(|f| f.path().to_path_buf())
            .collect();
        if paths.is_empty() {
            self.set_error(tr("msg.doc.drop_unreadable"));
            return;
        }

        // File proyek `.dmps` (atau `.dmstudio`) selalu dibuka di tab baru.
        if let Some(project_path) = paths.iter().find(|p| is_project_file_path(p)).cloned() {
            self.start_load_project(project_path, ctx);
            return;
        }

        // Jika tidak ada tab terbuka, otomatis buat tab A4 baru agar drag & drop tetap mulus.
        if self.tabs.is_empty() {
            let new_id = self.alloc_tab_id();
            let mut doc = Document::default();
            doc.settings.name = format!("Dokumen {}", self.next_doc_number);
            self.next_doc_number += 1;
            self.tabs.push(DocumentTab::new(new_id, doc, None));
            self.active_tab = 0;
        }
        self.show_welcome = false;

        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        let tab_id = tab.id;
        let cursor_vp =
            os_cursor_in_viewport(ctx).or_else(|| ctx.input(|i| i.pointer.latest_pos()));
        let photo_panel_open = {
            let st = self.workspace.state(PanelId::PhotoAssets);
            st.visible && !st.collapsed
        };
        let dropped_on_assets_panel = photo_panel_open
            && cursor_vp.is_some_and(|p| {
                self.photo_assets_panel
                    .last_panel_rect
                    .is_some_and(|r| r.contains(p))
            });

        // Baca posisi kursor OS tepat saat file dilepas (karena Windows OLE drag menahan WM_MOUSEMOVE)
        let drop_mm = if dropped_on_assets_panel {
            None
        } else {
            cursor_vp
                .and_then(|pos| tab.canvas.screen_pos_to_paper_mm(pos))
                .or(tab.canvas.cursor_mm)
        };
        let fill_placeholder_id =
            drop_mm.and_then(|(mx, my)| tab.document.hit_test_placeholder(mx, my));
        let count = paths.len();
        let ctx_clone = ctx.clone();
        self.loader_targets.push_back(LoaderTarget {
            tab_id,
            fill_placeholder_id,
            register_assets_only: dropped_on_assets_panel,
        });
        self.loader.spawn_load_files(paths, drop_mm, move || {
            ctx_clone.request_repaint();
        });
        if dropped_on_assets_panel {
            self.set_info(format!("{count} {}", tr("msg.doc.loading_assets")));
        } else if fill_placeholder_id.is_some() {
            self.set_info(tr("msg.doc.loading_placeholder"));
        } else {
            self.set_info(format!("{count} {}", tr("msg.doc.loading_drop")));
        }
    }

    // =========================================================================
    // PINTASAN KEYBOARD & EVENT PANEL
    // =========================================================================

    fn handle_shortcut_action(&mut self, action: ShortcutAction, ctx: &egui::Context) {
        match action {
            ShortcutAction::NewDocument => self.open_new_document_dialog(),
            ShortcutAction::OpenProject => self.open_project_file_picker(ctx),
            ShortcutAction::SaveProject => self.trigger_save_active_tab(false, ctx),
            ShortcutAction::SaveProjectAs => self.trigger_save_active_tab(true, ctx),
            ShortcutAction::CloseTab => self.request_close_active_tab(),
            ShortcutAction::NextTab => self.switch_tab_relative(1),
            ShortcutAction::PrevTab => self.switch_tab_relative(-1),
            ShortcutAction::ImportPhotos => self.open_import_photo_dialog(ctx),
            ShortcutAction::SelectAll => self.select_all_layers(),
            ShortcutAction::DeselectAll => self.deselect_all_layers(),
            ShortcutAction::Undo => {
                self.cancel_all_editing_modes();
                self.active_tool = Tool::Move;
                let undo_label = self.active_tab_mut().and_then(|tab| {
                    let lbl = tab.commands.undo(&mut tab.document);
                    if lbl.is_some() {
                        tab.sanitize_selection();
                        if tab.selected_layers.is_empty()
                            && let Some(last) = tab.document.layers.last()
                        {
                            tab.selected_layers.push(last.id);
                        }
                    }
                    lbl
                });
                if let Some(label_key) = undo_label {
                    self.set_info(format!("{}: {}.", tr("msg.undo"), tr(label_key)));
                }
            }
            ShortcutAction::Redo => {
                self.cancel_all_editing_modes();
                self.active_tool = Tool::Move;
                let redo_label = self.active_tab_mut().and_then(|tab| {
                    let lbl = tab.commands.redo(&mut tab.document);
                    if lbl.is_some() {
                        tab.sanitize_selection();
                        if tab.selected_layers.is_empty()
                            && let Some(last) = tab.document.layers.last()
                        {
                            tab.selected_layers.push(last.id);
                        }
                    }
                    lbl
                });
                if let Some(label_key) = redo_label {
                    self.set_info(format!("{}: {}.", tr("msg.redo"), tr(label_key)));
                }
            }
            ShortcutAction::Copy => self.copy_selected_layers(false),
            ShortcutAction::Cut => self.copy_selected_layers(true),
            ShortcutAction::Paste => self.trigger_paste(ctx),
            ShortcutAction::DuplicateLayer => self.duplicate_selected_layers(),
            ShortcutAction::FreeTransform => {
                let ft_active = self
                    .active_tab_ref()
                    .is_some_and(|t| t.free_transform.is_some());
                if ft_active {
                    self.confirm_free_transform();
                } else if let Some(id) = self
                    .active_tab_ref()
                    .and_then(DocumentTab::primary_selected_layer)
                {
                    self.start_free_transform(id);
                } else {
                    self.set_info(tr("msg.ft.select_first"));
                }
            }
            ShortcutAction::RotateCw90 => self.rotate_selected_layers(1),
            ShortcutAction::RotateCcw90 => self.rotate_selected_layers(3),
            ShortcutAction::FlipHorizontal => self.flip_selected_layers(true),
            ShortcutAction::FlipVertical => self.flip_selected_layers(false),
            ShortcutAction::AutoLayout => self.open_auto_layout_dialog(),
            ShortcutAction::AddPlaceholder => self.open_placeholder_dialog(),
            ShortcutAction::AddPolaroid => self.open_polaroid_add_dialog(),
            ShortcutAction::ToggleCutMarks => self.toggle_cut_marks(),
            ShortcutAction::DeleteLayer => {
                if let Some(guide_id) = self.active_tab_ref().and_then(|t| {
                    if t.canvas.show_guides && !t.canvas.lock_guides {
                        t.canvas.selected_guide
                    } else {
                        None
                    }
                }) {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.canvas.selected_guide = None;
                    }
                    self.execute_command(
                        DocumentCommand::RemoveGuide { guide_id },
                        Some(tr("msg.guide.removed")),
                    );
                } else {
                    self.delete_selected_layers();
                }
            }
            ShortcutAction::NudgeLeft { large } => self.nudge_selected(-step_mm(large), 0.0),
            ShortcutAction::NudgeRight { large } => self.nudge_selected(step_mm(large), 0.0),
            ShortcutAction::NudgeUp { large } => self.nudge_selected(0.0, -step_mm(large)),
            ShortcutAction::NudgeDown { large } => self.nudge_selected(0.0, step_mm(large)),
            ShortcutAction::Confirm => {
                let Some(tab) = self.active_tab_ref() else {
                    return;
                };
                if tab.crop_session.is_some() {
                    self.confirm_crop();
                } else if tab.color_session.is_some() {
                    self.confirm_color_adjust();
                } else if tab.text_session.is_some() {
                    self.confirm_text_edit();
                } else if tab.free_transform.is_some() {
                    self.confirm_free_transform();
                }
            }
            ShortcutAction::Cancel => {
                let Some(tab) = self.active_tab_ref() else {
                    return;
                };
                if tab.crop_session.is_some() {
                    self.cancel_crop();
                } else if tab.color_session.is_some() {
                    self.cancel_color_adjust();
                } else if tab.text_session.is_some() {
                    self.cancel_text_edit();
                } else if tab.free_transform.is_some() {
                    self.cancel_free_transform();
                } else if !tab.selected_layers.is_empty() {
                    self.deselect_all_layers();
                }
            }
            ShortcutAction::ToolMove => {
                self.cancel_all_editing_modes();
                self.active_tool = Tool::Move;
            }
            ShortcutAction::ToolHand => {
                self.active_tool = Tool::Hand;
            }
            ShortcutAction::ToolCrop => {
                if self
                    .active_tab_ref()
                    .is_some_and(|t| t.crop_session.is_none())
                {
                    self.start_crop(None);
                }
            }
            ShortcutAction::SwapCropOrientation => {
                if let Some(tab) = self.active_tab_mut()
                    && let Some(cs) = tab.crop_session.as_mut()
                {
                    cs.toggle_orientation();
                }
            }
            ShortcutAction::ToolBrightness => {
                if self
                    .active_tab_ref()
                    .is_some_and(|t| t.color_session.is_none())
                {
                    self.start_color_adjust(None);
                }
            }
            ShortcutAction::ToolText => {
                if self.active_tab_ref().is_none() {
                    return;
                }
                self.cancel_all_editing_modes();
                self.active_tool = Tool::Text;
                self.set_info(tr("msg.text.tool_hint"));
            }
            ShortcutAction::ToolZoom => {
                self.active_tool = Tool::Zoom;
            }
            ShortcutAction::ZoomIn => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.zoom_in();
                }
            }
            ShortcutAction::ZoomOut => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.zoom_out();
                }
            }
            ShortcutAction::ZoomFit => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.request_fit();
                }
            }
            ShortcutAction::ZoomActual => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.set_actual_size();
                }
            }
            ShortcutAction::ResetWorkspace => {
                self.workspace.reset_default();
                self.set_info(tr("msg.workspace.reset"));
            }
            ShortcutAction::GlobalSearch => {
                self.search_box.request_focus();
            }
            ShortcutAction::ToggleTheme => {
                self.trigger_theme_toggle(self.last_theme_btn_center, ctx);
            }
            ShortcutAction::ToggleFullscreen => {
                self.toggle_fullscreen(ctx);
            }
            ShortcutAction::ToggleTransformations => {
                self.workspace.toggle_rail_docker(PanelId::Transformations);
            }
            ShortcutAction::CycleDisplayUnit => {
                let next = current_display_unit().next();
                set_display_unit(next);
                self.set_info(format!(
                    "{} {} ({})",
                    tr("unit.label"),
                    tr(next.i18n_key()),
                    next.short_label()
                ));
            }
            ShortcutAction::ToggleRulers => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.show_rulers = !tab.canvas.show_rulers;
                    let msg = if tab.canvas.show_rulers {
                        tr("msg.rulers.shown")
                    } else {
                        tr("msg.rulers.hidden")
                    };
                    self.set_info(msg);
                }
            }
            ShortcutAction::ToggleGuides => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.show_guides = !tab.canvas.show_guides;
                    let msg = if tab.canvas.show_guides {
                        tr("msg.guide.shown")
                    } else {
                        tr("msg.guide.hidden")
                    };
                    self.set_info(msg);
                }
            }
            ShortcutAction::ToggleLockGuides => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.lock_guides = !tab.canvas.lock_guides;
                    if tab.canvas.lock_guides {
                        tab.canvas.selected_guide = None;
                    }
                    let msg = if tab.canvas.lock_guides {
                        tr("msg.guide.locked")
                    } else {
                        tr("msg.guide.unlocked")
                    };
                    self.set_info(msg);
                }
            }
            ShortcutAction::NewGuide => {
                if let Some(doc) = self.active_tab_ref().map(|t| t.document.clone()) {
                    self.new_guide_dialog.open_for(&doc);
                }
            }
            ShortcutAction::ExportPdf => self.open_export_pdf_dialog(),
            ShortcutAction::Print => self.open_print_preview_dialog(),
        }
    }

    fn nudge_selected(&mut self, dx_mm: f64, dy_mm: f64) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if let Some(cs) = tab.crop_session.as_mut() {
            let (_, _, fw, fh) = cs.full_rect_mm;
            let dx_norm = dx_mm / fw.max(1e-6);
            let dy_norm = dy_mm / fh.max(1e-6);
            cs.crop.x = (cs.crop.x + dx_norm).clamp(0.0, (1.0 - cs.crop.width).max(0.0));
            cs.crop.y = (cs.crop.y + dy_norm).clamp(0.0, (1.0 - cs.crop.height).max(0.0));
            return;
        }
        if let Some(ft) = tab.free_transform.as_mut() {
            ft.x_mm += dx_mm;
            ft.y_mm += dy_mm;
            return;
        }
        let ids = tab.selected_layers.clone();
        if !ids.is_empty() {
            self.execute_command(
                DocumentCommand::MoveLayersDelta {
                    layer_ids: ids,
                    dx_mm,
                    dy_mm,
                },
                None,
            );
        }
    }

    fn handle_panel_event(&mut self, event: PanelEvent, ctx: &egui::Context) {
        match event {
            PanelEvent::None => {}
            PanelEvent::OpenNewDocumentDialog => self.open_new_document_dialog(),
            PanelEvent::OpenDocumentSettingsDialog => self.open_document_settings_dialog(),
            PanelEvent::OpenProject => self.open_project_file_picker(ctx),
            PanelEvent::OpenRecentProject(path) => {
                if path.exists() {
                    self.start_load_project(path, ctx);
                } else {
                    self.recent_store.remove_path(&path);
                    self.recent_store.save_default();
                    self.welcome_screen.invalidate_thumbnail(&path);
                    self.set_error(format!(
                        "\"{}\" {}",
                        path.display(),
                        tr("msg.recent.missing")
                    ));
                }
            }
            PanelEvent::SaveProject => self.trigger_save_active_tab(false, ctx),
            PanelEvent::SaveProjectAs => self.trigger_save_active_tab(true, ctx),
            PanelEvent::CloseActiveTab => self.request_close_active_tab(),
            PanelEvent::SwitchToTab(idx) => self.switch_to_tab(idx),
            PanelEvent::OpenAutoLayoutDialog => self.open_auto_layout_dialog(),
            PanelEvent::OpenPlaceholderDialog => self.open_placeholder_dialog(),
            PanelEvent::OpenPolaroidAddDialog => self.open_polaroid_add_dialog(),
            PanelEvent::OpenPolaroidEditSelected => self.open_polaroid_edit_selected(),
            PanelEvent::OpenBlendingOptions(layer_id) => {
                self.open_blending_options_for(Some(layer_id));
            }
            PanelEvent::OpenBlendingOptionsSelected => {
                self.open_blending_options_for(None);
            }
            PanelEvent::CopyLayerStyle(layer_id) => {
                if let Some(style) = self
                    .active_tab_ref()
                    .and_then(|t| t.document.layer_by_id(layer_id))
                    .map(|l| l.style)
                {
                    self.copied_layer_style = Some(style);
                    self.set_info(tr("msg.blending.copied"));
                }
            }
            PanelEvent::PasteLayerStyle(layer_ids) => {
                if let Some(style) = self.copied_layer_style {
                    self.execute_command(
                        DocumentCommand::SetLayersStyle { layer_ids, style },
                        Some(tr("msg.blending.pasted")),
                    );
                }
            }
            PanelEvent::ClearLayerStyle(layer_ids) => {
                self.execute_command(
                    DocumentCommand::SetLayersStyle {
                        layer_ids,
                        style: LayerStyle::default(),
                    },
                    Some(tr("msg.blending.cleared")),
                );
            }
            PanelEvent::SetLayersLabelColor { layer_ids, color } => {
                self.execute_command(
                    DocumentCommand::SetLayersLabelColor { layer_ids, color },
                    None,
                );
            }
            PanelEvent::FillPlaceholderFromFile(id) => self.open_fill_placeholder_dialog(id, ctx),
            PanelEvent::ClearLayerToPlaceholder(id) => {
                let label = self
                    .active_tab_ref()
                    .and_then(|t| t.document.layer_by_id(id))
                    .map(|l| format!("{:.0}×{:.0} mm", l.width_mm, l.height_mm))
                    .unwrap_or_default();
                self.execute_command(
                    DocumentCommand::ClearLayerToPlaceholder {
                        layer_id: id,
                        preset_label: label,
                    },
                    Some(tr("msg.placeholder.cleared")),
                );
            }
            PanelEvent::OpenExportPdfDialog => self.open_export_pdf_dialog(),
            PanelEvent::PrintDocument => self.open_print_preview_dialog(),
            PanelEvent::ToggleCutMarks => self.toggle_cut_marks(),
            PanelEvent::SetCutMarksStyle(style) => self.set_cut_marks_style(style),
            PanelEvent::ImportPhotos => self.open_import_photo_dialog(ctx),
            PanelEvent::SelectTool(tool) => {
                self.handle_toolbar_event(ToolbarEvent::SelectTool(tool), ctx);
            }
            PanelEvent::Undo => self.handle_shortcut_action(ShortcutAction::Undo, ctx),
            PanelEvent::Redo => self.handle_shortcut_action(ShortcutAction::Redo, ctx),
            PanelEvent::SelectAllLayers => self.select_all_layers(),
            PanelEvent::DeselectAllLayers => self.deselect_all_layers(),
            PanelEvent::CopyLayer => self.copy_selected_layers(false),
            PanelEvent::CutLayer => self.copy_selected_layers(true),
            PanelEvent::PasteFromClipboard => self.trigger_paste(ctx),
            PanelEvent::DuplicateSelectedLayers => self.duplicate_selected_layers(),
            PanelEvent::DeleteSelectedLayers => self.delete_selected_layers(),
            PanelEvent::RotateSelectedLayers(q) => self.rotate_selected_layers(q),
            PanelEvent::FlipSelectedLayers { horizontal } => self.flip_selected_layers(horizontal),
            PanelEvent::AlignSelectedLayers(align) => self.align_selected_layers(align),
            PanelEvent::StartFreeTransform(id) => self.start_free_transform(id),
            PanelEvent::ConfirmFreeTransform => self.confirm_free_transform(),
            PanelEvent::CancelFreeTransform => self.cancel_free_transform(),
            PanelEvent::StartCrop(id) => self.start_crop(Some(id)),
            PanelEvent::ConfirmCrop => self.confirm_crop(),
            PanelEvent::CancelCrop => self.cancel_crop(),
            PanelEvent::ResetLayerCrop(id) => self.reset_layer_crop(id),
            PanelEvent::StartColorAdjust(id) => self.start_color_adjust(Some(id)),
            PanelEvent::ConfirmColorAdjust => self.confirm_color_adjust(),
            PanelEvent::CancelColorAdjust => self.cancel_color_adjust(),
            PanelEvent::ResetLayerColor(id) => self.reset_layer_color(id),
            PanelEvent::ToggleFocusActiveEdit => {
                if let Some(tab) = self.active_tab_mut() {
                    if tab.canvas.has_saved_focus_camera() {
                        tab.canvas.restore_saved_camera_smooth();
                    } else {
                        let target_rect = if let Some(cs) = &tab.crop_session {
                            Some(cs.full_rect_mm)
                        } else if let Some(ft) = &tab.free_transform {
                            Some((ft.x_mm, ft.y_mm, ft.width_mm, ft.height_mm))
                        } else if let Some(color_s) = &tab.color_session {
                            tab.document
                                .layer_by_id(color_s.layer_id)
                                .map(|l| (l.x_mm, l.y_mm, l.width_mm, l.height_mm))
                        } else {
                            None
                        };
                        if let Some(rect_mm) = target_rect {
                            tab.canvas.save_camera_for_focus();
                            tab.canvas.animate_focus_on_rect_mm(&tab.document, rect_mm);
                        }
                    }
                }
            }
            PanelEvent::CreateTextAtCenter => {
                if let Some(tab) = self.active_tab_ref() {
                    let cx = tab.document.width_mm() / 2.0;
                    let cy = tab.document.height_mm() / 2.0;
                    self.start_new_text_at(cx, cy);
                }
            }
            PanelEvent::StartEditTextLayer(id) => self.start_edit_text_layer(id),
            PanelEvent::OpenTextColorPicker(rgba) => {
                self.color_picker_dialog.open_for(rgba);
            }
            PanelEvent::ConfirmTextEdit => self.confirm_text_edit(),
            PanelEvent::CancelTextEdit => self.cancel_text_edit(),
            PanelEvent::SelectLayer { layer_id, mode } => {
                let need_cancel_crop = self
                    .active_tab_ref()
                    .and_then(|t| t.crop_session.as_ref())
                    .is_some_and(|cs| cs.layer_id != layer_id);
                if need_cancel_crop {
                    self.cancel_crop();
                }
                let need_confirm_color = self
                    .active_tab_ref()
                    .and_then(|t| t.color_session.as_ref())
                    .is_some_and(|cs| cs.layer_id != layer_id);
                if need_confirm_color {
                    self.confirm_color_adjust();
                }
                let need_cancel_text = self
                    .active_tab_ref()
                    .and_then(|t| t.text_session.as_ref())
                    .is_some_and(|ts| ts.editing_layer_id != Some(layer_id));
                if need_cancel_text {
                    self.cancel_text_edit();
                }
                let need_confirm_ft = self
                    .active_tab_ref()
                    .and_then(|t| t.free_transform.as_ref())
                    .is_some_and(|ft| ft.layer_id != layer_id);
                if need_confirm_ft {
                    self.confirm_free_transform();
                }

                if let Some(tab) = self.active_tab_mut() {
                    tab.apply_layer_selection(layer_id, mode, false);
                    let count = tab.selected_layers.len();
                    if count > 1 {
                        self.set_info(format!("{count} {}", tr("opt.selected_count")));
                    }
                }
            }
            PanelEvent::ToggleLayerVisibility { layer_id, visible } => {
                self.execute_command(
                    DocumentCommand::SetLayerVisibility { layer_id, visible },
                    None,
                );
            }
            PanelEvent::ToggleLayerLocked { layer_id, locked } => {
                if locked {
                    let cancel_ft = self
                        .active_tab_ref()
                        .and_then(|t| t.free_transform.as_ref())
                        .is_some_and(|ft| ft.layer_id == layer_id);
                    if cancel_ft {
                        self.cancel_free_transform();
                    }
                    let cancel_crop = self
                        .active_tab_ref()
                        .and_then(|t| t.crop_session.as_ref())
                        .is_some_and(|cs| cs.layer_id == layer_id);
                    if cancel_crop {
                        self.cancel_crop();
                    }
                    let cancel_color = self
                        .active_tab_ref()
                        .and_then(|t| t.color_session.as_ref())
                        .is_some_and(|cs| cs.layer_id == layer_id);
                    if cancel_color {
                        self.cancel_color_adjust();
                    }
                    let cancel_text = self
                        .active_tab_ref()
                        .and_then(|t| t.text_session.as_ref())
                        .is_some_and(|ts| ts.editing_layer_id == Some(layer_id));
                    if cancel_text {
                        self.cancel_text_edit();
                    }
                }
                self.execute_command(DocumentCommand::SetLayerLocked { layer_id, locked }, None);
            }
            PanelEvent::ToggleLayerKeepAspect {
                layer_id,
                keep_aspect,
            } => {
                self.execute_command(
                    DocumentCommand::SetLayerKeepAspect {
                        layer_id,
                        keep_aspect,
                    },
                    None,
                );
            }
            PanelEvent::MoveLayerOrder { layer_id, delta } => {
                self.execute_command(DocumentCommand::MoveLayerOrder { layer_id, delta }, None);
            }
            PanelEvent::MoveLayerOrderExtreme { layer_id, to_top } => {
                self.execute_command(
                    DocumentCommand::MoveLayerOrderExtreme { layer_id, to_top },
                    None,
                );
            }
            PanelEvent::ReorderLayers {
                layer_ids,
                insert_index,
            } => {
                self.execute_command(
                    DocumentCommand::ReorderLayers {
                        layer_ids,
                        insert_index,
                    },
                    None,
                );
            }
            PanelEvent::TransformLayer {
                layer_id,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
            } => {
                self.execute_command(
                    DocumentCommand::TransformLayer {
                        layer_id,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                    },
                    None,
                );
            }
            PanelEvent::CenterLayerOnPaper(layer_id) => {
                let rect = self.active_tab_ref().and_then(|tab| {
                    let layer = tab.document.layer_by_id(layer_id)?;
                    let cx = (tab.document.width_mm() - layer.width_mm) / 2.0;
                    let cy = (tab.document.height_mm() - layer.height_mm) / 2.0;
                    Some((cx, cy, layer.width_mm, layer.height_mm))
                });
                if let Some((cx, cy, w, h)) = rect {
                    self.execute_command(
                        DocumentCommand::TransformLayer {
                            layer_id,
                            x_mm: cx,
                            y_mm: cy,
                            width_mm: w,
                            height_mm: h,
                        },
                        Some(tr("msg.layer.centered")),
                    );
                }
            }
            PanelEvent::RenameLayer { layer_id, new_name } => {
                self.execute_command(DocumentCommand::RenameLayer { layer_id, new_name }, None);
            }
            PanelEvent::ZoomIn => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.zoom_in();
                }
            }
            PanelEvent::ZoomOut => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.zoom_out();
                }
            }
            PanelEvent::ZoomFit => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.request_fit();
                }
            }
            PanelEvent::ZoomActual => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.set_actual_size();
                }
            }
            PanelEvent::ToggleWelcomeScreen(visible) => {
                self.show_welcome = visible;
                if visible {
                    self.recent_store.refresh_metadata();
                }
            }
            PanelEvent::ToggleWelcomeOnStartup(enabled) => {
                self.recent_store.show_welcome_on_startup = enabled;
                self.recent_store.save_default();
                self.set_info(if enabled {
                    tr("msg.welcome.startup_on")
                } else {
                    tr("msg.welcome.startup_off")
                });
            }
            PanelEvent::OpenWelcomeTab(tab) => {
                self.welcome_screen.active_tab = tab;
                self.show_welcome = true;
                self.recent_store.refresh_metadata();
            }
            PanelEvent::SetLanguage(lang) => self.switch_language(lang),
            PanelEvent::ToggleTheme => {
                self.trigger_theme_toggle(self.last_theme_btn_center, ctx);
            }
            PanelEvent::ToggleFullscreen => {
                self.toggle_fullscreen(ctx);
            }
            PanelEvent::ToggleTransformations => {
                self.workspace
                    .open_and_focus_docker(PanelId::Transformations);
            }
            PanelEvent::CycleDisplayUnit => {
                let next = current_display_unit().next();
                set_display_unit(next);
                self.set_info(format!(
                    "{} {} ({})",
                    tr("unit.label"),
                    tr(next.i18n_key()),
                    next.short_label()
                ));
            }
            PanelEvent::ToggleRulers => {
                self.handle_shortcut_action(ShortcutAction::ToggleRulers, ctx);
            }
            PanelEvent::ToggleGuides => {
                self.handle_shortcut_action(ShortcutAction::ToggleGuides, ctx);
            }
            PanelEvent::ToggleLockGuides => {
                self.handle_shortcut_action(ShortcutAction::ToggleLockGuides, ctx);
            }
            PanelEvent::OpenNewGuideDialog => {
                self.handle_shortcut_action(ShortcutAction::NewGuide, ctx);
            }
            PanelEvent::ClearAllGuides => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.selected_guide = None;
                }
                self.execute_command(
                    DocumentCommand::ClearAllGuides,
                    Some(tr("msg.guide.cleared")),
                );
            }
            PanelEvent::OpenAboutDialog => {
                self.about_dialog.show_dialog();
            }
            PanelEvent::CheckForUpdates => {
                self.open_update_dialog_and_check();
            }
            PanelEvent::ResetWorkspace => {
                self.workspace.reset_default();
                self.set_info(tr("msg.workspace.reset"));
            }
            PanelEvent::Quit => self.request_quit_app(ctx),
        }
    }

    fn handle_toolbar_event(&mut self, toolbar_event: ToolbarEvent, ctx: &egui::Context) {
        match toolbar_event {
            ToolbarEvent::None => {}
            ToolbarEvent::SelectTool(Tool::Crop) => {
                if self
                    .active_tab_ref()
                    .is_some_and(|t| t.crop_session.is_none())
                {
                    self.start_crop(None);
                }
            }
            ToolbarEvent::SelectTool(Tool::Brightness) => {
                if self
                    .active_tab_ref()
                    .is_some_and(|t| t.color_session.is_none())
                {
                    self.start_color_adjust(None);
                }
            }
            ToolbarEvent::SelectTool(Tool::Text) => {
                self.handle_shortcut_action(ShortcutAction::ToolText, ctx);
            }
            ToolbarEvent::SelectTool(tool) => {
                if tool == Tool::Move {
                    self.cancel_all_editing_modes();
                }
                self.active_tool = tool;
            }
            ToolbarEvent::FreeTransform => {
                self.handle_shortcut_action(ShortcutAction::FreeTransform, ctx);
            }
            ToolbarEvent::RotateCcw90 => self.rotate_selected_layers(3),
            ToolbarEvent::RotateCw90 => self.rotate_selected_layers(1),
            ToolbarEvent::FlipHorizontal => self.flip_selected_layers(true),
            ToolbarEvent::FlipVertical => self.flip_selected_layers(false),
            ToolbarEvent::CenterOnPaper => self.center_selected_on_paper(),
            ToolbarEvent::Align(align) => self.align_selected_layers(align),
            ToolbarEvent::PasteFromClipboard => self.trigger_paste(ctx),
            ToolbarEvent::OpenPlaceholderDialog => self.open_placeholder_dialog(),
            ToolbarEvent::ToggleCutMarks => self.toggle_cut_marks(),
        }
    }

    /// Judul dinamis untuk header kotak panel (misalnya `LAYER (8)` atau `FOTO & ASET (4)`).
    fn panel_dynamic_title(&self, panel_id: PanelId) -> Option<String> {
        if panel_id == PanelId::LayerBox
            && let Some(tab) = self.active_tab_ref()
        {
            let base = tr("panel.layers");
            if tab.selected_layers.len() > 1 {
                return Some(format!(
                    "{base} ({}) • {} {}",
                    tab.document.layers.len(),
                    tab.selected_layers.len(),
                    tr("opt.selected_count")
                ));
            }
            return Some(format!("{base} ({})", tab.document.layers.len()));
        }
        if panel_id == PanelId::PhotoAssets
            && let Some(tab) = self.active_tab_ref()
        {
            return Some(format!(
                "{} ({})",
                tr("panel.photo_assets"),
                tab.document.assets.len()
            ));
        }
        None
    }

    fn handle_photo_assets_event(&mut self, event: PhotoAssetsEvent, ctx: &egui::Context) {
        match event {
            PhotoAssetsEvent::None => {}
            PhotoAssetsEvent::ImportAssets => {
                self.open_import_assets_dialog(ctx);
            }
            PhotoAssetsEvent::AutoFill {
                asset_id,
                rotation_quarter,
                count,
            } => {
                let empty_before = self.active_tab_ref().map_or(0, |t| {
                    t.document
                        .layers
                        .iter()
                        .filter(|l| l.visible && !l.locked && l.is_placeholder())
                        .count()
                });
                if empty_before == 0 {
                    self.set_info(tr("panel.photo_assets.autofill_empty_tip"));
                    return;
                }
                let actual_fill = empty_before.min(count);
                let msg = if empty_before < count {
                    format!("{actual_fill} {}", tr("msg.assets.autofill_partial"))
                } else {
                    format!("{actual_fill} {}", tr("msg.assets.autofill_done"))
                };
                self.cancel_all_editing_modes();
                self.execute_command(
                    DocumentCommand::AutoFillPlaceholdersWithAsset {
                        asset_id,
                        asset_rotation_quarter: rotation_quarter,
                        count,
                    },
                    Some(msg),
                );
                self.active_tool = Tool::Move;
            }
            PhotoAssetsEvent::AddAsLayer {
                asset_id,
                rotation_quarter,
            } => {
                self.cancel_all_editing_modes();
                self.execute_command(
                    DocumentCommand::AddImageLayerFromAsset {
                        asset_id,
                        asset_rotation_quarter: rotation_quarter,
                        anchor_center_mm: None,
                    },
                    Some(tr("msg.assets.added_layer")),
                );
                self.active_tool = Tool::Move;
            }
            PhotoAssetsEvent::RemoveAsset { asset_id } => {
                if self.photo_assets_panel.selected_asset == Some(asset_id) {
                    self.photo_assets_panel.selected_asset = None;
                }
                self.execute_command(
                    DocumentCommand::RemoveUnusedAsset { asset_id },
                    Some(tr("msg.assets.removed")),
                );
            }
            PhotoAssetsEvent::OpenAssetCrop { asset_id } => {
                self.cancel_all_editing_modes();
                if let Some(asset) = self
                    .active_tab_ref()
                    .and_then(|t| t.document.assets.get(&asset_id))
                    .cloned()
                {
                    self.asset_editor.open(&asset, AssetEditorTab::Crop);
                }
            }
            PhotoAssetsEvent::OpenAssetColor { asset_id } => {
                self.cancel_all_editing_modes();
                if let Some(asset) = self
                    .active_tab_ref()
                    .and_then(|t| t.document.assets.get(&asset_id))
                    .cloned()
                {
                    self.asset_editor.open(&asset, AssetEditorTab::Color);
                }
            }
            PhotoAssetsEvent::SelectAsset { asset_id } => {
                if let Some(tab) = self.active_tab_mut() {
                    let matching_layers: Vec<LayerId> = tab
                        .document
                        .layers
                        .iter()
                        .filter(|l| l.image_asset_id() == Some(asset_id))
                        .map(|l| l.id)
                        .collect();
                    let count = matching_layers.len();
                    if count > 0 {
                        tab.selected_layers = matching_layers;
                        tab.selection_anchor = tab.selected_layers.first().copied();
                        self.set_info(format!("{count} {}", tr("msg.assets.selected_used")));
                    } else {
                        self.set_info(tr("msg.assets.selected_unused"));
                    }
                }
            }
            PhotoAssetsEvent::DroppedOnCanvas {
                asset_id,
                rotation_quarter,
                drop_pos,
            } => {
                let Some(tab) = self.active_tab_ref() else {
                    return;
                };
                let Some((mx, my)) = tab.canvas.screen_pos_to_paper_mm(drop_pos) else {
                    return;
                };

                // 1) Jika dilepas di atas Placeholder kosong -> isi otomatis (mengikuti rotasi slot!)
                if let Some(slot_id) = tab.document.hit_test_placeholder(mx, my) {
                    self.cancel_all_editing_modes();
                    self.execute_command(
                        DocumentCommand::FillPlaceholderWithAsset {
                            target_layer_id: slot_id,
                            asset_id,
                            asset_rotation_quarter: rotation_quarter,
                        },
                        Some(tr("msg.placeholder.filled_one")),
                    );
                    self.active_tool = Tool::Move;
                    return;
                }

                // 2) Jika dilepas di atas layer foto yang tidak terkunci -> ganti fotonya dengan menjaga rotasi & ukuran slot
                if let Some(layer_id) = tab.document.hit_test_layer(mx, my)
                    && tab
                        .document
                        .layer_by_id(layer_id)
                        .is_some_and(|l| !l.locked && l.is_image())
                {
                    self.cancel_all_editing_modes();
                    self.execute_command(
                        DocumentCommand::FillPlaceholderWithAsset {
                            target_layer_id: layer_id,
                            asset_id,
                            asset_rotation_quarter: rotation_quarter,
                        },
                        Some(tr("msg.placeholder.replaced")),
                    );
                    self.active_tool = Tool::Move;
                    return;
                }

                // 3) Jika dilepas di area kertas kosong -> tambahkan sebagai layer baru di titik lepas
                self.cancel_all_editing_modes();
                self.execute_command(
                    DocumentCommand::AddImageLayerFromAsset {
                        asset_id,
                        asset_rotation_quarter: rotation_quarter,
                        anchor_center_mm: Some((mx, my)),
                    },
                    Some(tr("msg.layer.added_photo")),
                );
                self.active_tool = Tool::Move;
            }
        }
    }

    /// Merender isi satu kotak panel modular (`Toolbox`, `DocumentBox`, atau `LayerBox`).
    fn render_panel_body(
        &mut self,
        ui: &mut egui::Ui,
        panel_id: PanelId,
        temp_pan_active: bool,
        ctx: &egui::Context,
    ) {
        let tb_ctx = match self.active_tab_ref() {
            Some(tab) => ToolbarContext {
                has_document: true,
                has_selection: !tab.selected_layers.is_empty(),
                multi_selection: tab.selected_layers.len() > 1,
                cut_marks_enabled: tab.document.cut_marks.enabled,
            },
            None => ToolbarContext {
                has_document: false,
                has_selection: false,
                multi_selection: false,
                cut_marks_enabled: false,
            },
        };
        match panel_id {
            PanelId::Toolbox => {
                let ev = show_toolbar_contents(
                    ui,
                    self.active_tool,
                    temp_pan_active,
                    tb_ctx,
                    self.workspace.toolbar_two_columns,
                );
                self.handle_toolbar_event(ev, ctx);
            }
            PanelId::ColorHistogram => {
                let ev = if let Some(tab) = self.tabs.get(self.active_tab) {
                    self.color_histogram_panel.show(
                        ui,
                        Some(&tab.document),
                        &tab.selected_layers,
                        tab.color_session.as_ref(),
                    )
                } else {
                    self.color_histogram_panel.show(ui, None, &[], None)
                };
                match ev {
                    ColorHistogramEvent::None => {}
                    ColorHistogramEvent::ColorChanged(rgba) => {
                        self.default_text_style.color = rgba;
                        if let Some(tab) = self.active_tab_mut()
                            && let Some(ts) = tab.text_session.as_mut()
                        {
                            ts.data.color = rgba;
                        }
                    }
                    ColorHistogramEvent::OpenFullColorPicker(rgba) => {
                        self.color_picker_dialog.open_for(rgba);
                    }
                }
            }
            PanelId::Transformations => {
                let ev = if let Some(tab) = self.tabs.get(self.active_tab) {
                    self.transform_panel
                        .show(ui, Some(&tab.document), &tab.selected_layers)
                } else {
                    self.transform_panel.show(ui, None, &[])
                };
                if let TransformPanelEvent::Apply { operation, copies } = ev
                    && let Some(layer_ids) = self
                        .active_tab_ref()
                        .map(|t| t.selected_layers.clone())
                        .filter(|v| !v.is_empty())
                {
                    self.cancel_all_editing_modes();
                    let msg = if copies > 0 {
                        Some(format!(
                            "{} (+{copies} {}).",
                            tr("msg.transform.applied"),
                            tr("msg.transform.applied_copies")
                        ))
                    } else {
                        Some(tr("msg.transform.applied"))
                    };
                    self.execute_command(
                        DocumentCommand::ApplyTransformations {
                            layer_ids,
                            operation,
                            copies,
                        },
                        msg,
                    );
                }
            }
            PanelId::DocumentBox => {
                let ev = if let Some(tab) = self.tabs.get(self.active_tab) {
                    show_document_box_contents(ui, Some(&tab.document))
                } else {
                    show_document_box_contents(ui, None)
                };
                self.handle_panel_event(ev, ctx);
            }
            PanelId::LayerBox => {
                let empty_tex = HashMap::new();
                let mut dummy_rename = None;
                let mut dummy_drag = None;
                let has_copied_style = self.copied_layer_style.is_some();
                let ev = if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    show_layer_box_contents(
                        ui,
                        Some(&tab.document),
                        &tab.textures,
                        &tab.selected_layers,
                        tab.color_session.as_ref(),
                        has_copied_style,
                        &mut tab.rename_draft,
                        &mut tab.layer_drag,
                    )
                } else {
                    show_layer_box_contents(
                        ui,
                        None,
                        &empty_tex,
                        &[],
                        None,
                        has_copied_style,
                        &mut dummy_rename,
                        &mut dummy_drag,
                    )
                };
                self.handle_panel_event(ev, ctx);
            }
            PanelId::PhotoAssets => {
                let empty_tex = HashMap::new();
                let ev = if let Some(tab) = self.tabs.get(self.active_tab) {
                    self.photo_assets_panel
                        .show(ui, Some(&tab.document), &tab.textures)
                } else {
                    self.photo_assets_panel.show(ui, None, &empty_tex)
                };
                self.handle_photo_assets_event(ev, ctx);
            }
            PanelId::AutoLayout => {
                let res = if let Some(tab) = self.tabs.get(self.active_tab) {
                    self.auto_layout_dialog.show_panel_contents(
                        ui,
                        Some(&tab.document),
                        tab.primary_selected_layer(),
                    )
                } else {
                    self.auto_layout_dialog.show_panel_contents(ui, None, None)
                };
                self.apply_auto_layout_result(res);
            }
        }
    }

    fn apply_auto_layout_result(&mut self, result: AutoLayoutDialogResult) {
        match result {
            AutoLayoutDialogResult::None | AutoLayoutDialogResult::Cancelled => {}
            AutoLayoutDialogResult::ApplyShelf {
                placements,
                overflow_count,
                enable_cut_marks,
            } => {
                let count = placements.len();
                let msg = if overflow_count > 0 {
                    format!(
                        "{count} {}; {overflow_count} {}",
                        tr("msg.al.shelf_overflow_mid"),
                        tr("msg.al.shelf_overflow_post")
                    )
                } else {
                    format!("{count} {}", tr("msg.al.shelf_ok"))
                };
                self.execute_command(
                    DocumentCommand::ApplyShelfAutoLayout { placements },
                    Some(msg),
                );
                self.sync_cut_marks_enabled(enable_cut_marks);
            }
            AutoLayoutDialogResult::ApplyGridRepeat {
                source_layer_id,
                positions_mm,
                enable_cut_marks,
            } => {
                let count = positions_mm.len();
                self.execute_command(
                    DocumentCommand::ApplyGridRepeatLayer {
                        source_layer_id,
                        positions_mm,
                    },
                    Some(format!("{count} {}", tr("msg.al.grid_done"))),
                );
                self.sync_cut_marks_enabled(enable_cut_marks);
            }
            AutoLayoutDialogResult::AppendGridCopies {
                source_layer_id,
                new_positions_mm,
                enable_cut_marks,
            } => {
                let count = new_positions_mm.len();
                self.execute_command(
                    DocumentCommand::AppendGridCopies {
                        source_layer_id,
                        new_positions_mm,
                    },
                    Some(format!("{count} {}", tr("msg.al.append_done"))),
                );
                self.sync_cut_marks_enabled(enable_cut_marks);
            }
        }
    }

    /// Merender satu kolom sisi Dock (Kiri atau Kanan) yang menampung 1 atau lebih kotak modular.
    fn render_docked_column(
        &mut self,
        ui: &mut egui::Ui,
        side: DockSide,
        temp_pan_active: bool,
        workspace_rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        let docked_list = if side == DockSide::Right {
            self.workspace.expanded_docked_panels(side)
        } else {
            self.workspace.docked_panels(side)
        };
        let toolbox_only = self.workspace.is_expanded_toolbox_only(side);
        let total_panels = docked_list.len();
        let column_bottom = ui.max_rect().max.y;

        // Cari indeks panel terakhir yang tidak sedang dilipat agar bisa mengisi sisa tinggi kolom.
        let last_expanded_idx = docked_list
            .iter()
            .rposition(|&pid| !self.workspace.state(pid).collapsed);

        let col_w = ui.available_width().max(40.0);
        for (idx, panel_id) in docked_list.into_iter().enumerate() {
            let collapsed = self.workspace.state(panel_id).collapsed;
            let is_last_expanded = last_expanded_idx == Some(idx);
            let title_override = self.panel_dynamic_title(panel_id);
            let panel_origin = ui.cursor().min;

            if idx > 0 {
                ui.painter().hline(
                    ui.min_rect().x_range(),
                    ui.cursor().min.y,
                    Stroke::new(1.0, theme::border_subtle()),
                );
                ui.add_space(1.0);
            }

            let mut header_action = PanelHeaderAction::None;
            egui::Frame::NONE.fill(theme::bg_card()).show(ui, |ui| {
                ui.set_width(col_w);
                ui.set_max_width(col_w);
                header_action = show_panel_header(
                    ui,
                    panel_id,
                    title_override.as_deref(),
                    false,
                    collapsed,
                    toolbox_only && panel_id == PanelId::Toolbox,
                    panel_origin,
                    &mut self.workspace,
                );

                if !collapsed {
                    // Hitung sisa tinggi TEPAT terhadap batas bawah kolom agar isi panel dan
                    // garis pemisah resize tidak pernah meluber melewati footer/status bar.
                    let remaining_h = (column_bottom - ui.cursor().min.y).max(0.0);
                    let below_collapsed_reserve =
                        (total_panels.saturating_sub(idx + 1)) as f32 * 30.0;
                    let target_body_h = if total_panels == 1 || is_last_expanded {
                        (remaining_h - below_collapsed_reserve - 8.0).max(52.0)
                    } else {
                        match panel_id {
                            PanelId::ColorHistogram => (remaining_h - 10.0).clamp(150.0, 178.0),
                            PanelId::Transformations => (remaining_h - 10.0).clamp(240.0, 295.0),
                            PanelId::DocumentBox => (remaining_h - 10.0).clamp(80.0, 145.0),
                            PanelId::Toolbox => (remaining_h - 10.0).clamp(60.0, 135.0),
                            PanelId::LayerBox => ((remaining_h - 10.0) * 0.55).max(150.0),
                            PanelId::PhotoAssets => ((remaining_h - 10.0) * 0.55).max(160.0),
                            PanelId::AutoLayout => (remaining_h - 10.0).clamp(240.0, 320.0),
                        }
                    };

                    let pad_x = if toolbox_only { 3 } else { 7 };
                    let body_w = (col_w - f32::from(pad_x) * 2.0).max(32.0);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(pad_x, 4))
                        .show(ui, |ui| {
                            let (body_rect, _) = ui.allocate_exact_size(
                                Vec2::new(body_w, target_body_h),
                                egui::Sense::hover(),
                            );
                            let mut body_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(body_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            body_ui.set_clip_rect(ui.clip_rect().intersect(body_rect));
                            self.render_panel_body(&mut body_ui, panel_id, temp_pan_active, ctx);
                        });
                }
            });
            self.apply_panel_header_action(panel_id, header_action, workspace_rect);
        }
    }

    /// Merender semua kotak panel yang sedang dilepas (Undocked / Floating) dengan pegangan geser & resize.
    /// Saat berada di Welcome Screen / kanvas kosong (`!canvas_active`), hanya kotak `Toolbox` yang ditampilkan
    /// agar seluruh panel kanan tetap tersembunyi bersih sampai kanvas dibuka.
    fn render_floating_panels(
        &mut self,
        ctx: &egui::Context,
        temp_pan_active: bool,
        workspace_rect: egui::Rect,
        canvas_active: bool,
    ) {
        let floating_list = self.workspace.floating_panels();
        for panel_id in floating_list {
            if !canvas_active && panel_id != PanelId::Toolbox {
                continue;
            }
            let (mut pos, mut size, collapsed) = {
                let st = self.workspace.state(panel_id);
                match st.placement {
                    PanelPlacement::Floating { pos, size } => (pos, size, st.collapsed),
                    PanelPlacement::Docked { .. } => continue,
                }
            };
            pos = clamp_floating_pos(pos, size, workspace_rect);
            let min_sz = panel_id.min_floating_size();
            size.x = size.x.max(min_sz.x);
            size.y = size.y.max(min_sz.y);

            let title_override = self.panel_dynamic_title(panel_id);
            let mut bring_front = false;
            let mut header_action = PanelHeaderAction::None;

            egui::Area::new(egui::Id::unique(("floating_workspace_panel", panel_id)))
                .order(egui::Order::Middle)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    let frame_h = if collapsed { 28.0 } else { size.y };
                    let frame_resp = egui::Frame::NONE
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::border_strong()))
                        .corner_radius(CornerRadius::same(theme::CARD_RADIUS))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 1,
                            color: Color32::from_black_alpha(150),
                        })
                        .show(ui, |ui| {
                            ui.set_width(size.x);
                            ui.set_min_height(frame_h);

                            header_action = show_panel_header(
                                ui,
                                panel_id,
                                title_override.as_deref(),
                                true,
                                collapsed,
                                false,
                                pos,
                                &mut self.workspace,
                            );

                            if !collapsed {
                                let body_h = (size.y - 44.0).max(80.0);
                                egui::Frame::NONE
                                    .inner_margin(egui::Margin::symmetric(6, 4))
                                    .show(ui, |ui| {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new((size.x - 12.0).max(40.0), body_h),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                self.render_panel_body(
                                                    ui,
                                                    panel_id,
                                                    temp_pan_active,
                                                    ctx,
                                                );
                                            },
                                        );
                                    });
                            }
                        });

                    let panel_rect = frame_resp.response.rect;
                    if frame_resp.response.clicked()
                        || ui.input(|i| {
                            i.pointer.primary_pressed()
                                && i.pointer
                                    .interact_pos()
                                    .is_some_and(|p| panel_rect.contains(p))
                        })
                    {
                        bring_front = true;
                    }

                    // Pegangan sudut kanan-bawah untuk ubah ukuran kotak melayang
                    if !collapsed {
                        let grip_rect = egui::Rect::from_min_max(
                            egui::Pos2::new(panel_rect.max.x - 14.0, panel_rect.max.y - 14.0),
                            panel_rect.max,
                        );
                        let resize_resp = ui
                            .interact(
                                grip_rect,
                                egui::Id::unique(("floating_resize", panel_id)),
                                egui::Sense::drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
                            .on_hover_text("Seret untuk mengubah ukuran kotak");
                        if resize_resp.dragged() {
                            size += resize_resp.drag_delta();
                            size.x = size.x.clamp(min_sz.x, workspace_rect.width().max(min_sz.x));
                            size.y = size
                                .y
                                .clamp(min_sz.y, workspace_rect.height().max(min_sz.y));
                            bring_front = true;
                        }
                        let c = Color32::from_rgb(130, 138, 154);
                        ui.painter().line_segment(
                            [
                                egui::Pos2::new(grip_rect.max.x - 10.0, grip_rect.max.y - 3.0),
                                egui::Pos2::new(grip_rect.max.x - 3.0, grip_rect.max.y - 10.0),
                            ],
                            Stroke::new(1.0, c),
                        );
                        ui.painter().line_segment(
                            [
                                egui::Pos2::new(grip_rect.max.x - 6.0, grip_rect.max.y - 3.0),
                                egui::Pos2::new(grip_rect.max.x - 3.0, grip_rect.max.y - 6.0),
                            ],
                            Stroke::new(1.0, c),
                        );
                    }
                });

            if let PanelPlacement::Floating {
                pos: ref mut st_pos,
                size: ref mut st_size,
            } = self.workspace.state_mut(panel_id).placement
            {
                *st_pos = pos;
                *st_size = size;
            }
            if bring_front {
                self.workspace.bring_floating_to_front(panel_id);
            }
            self.apply_panel_header_action(panel_id, header_action, workspace_rect);
        }
    }

    fn apply_panel_header_action(
        &mut self,
        panel_id: PanelId,
        action: PanelHeaderAction,
        workspace_rect: egui::Rect,
    ) {
        match action {
            PanelHeaderAction::None => {}
            PanelHeaderAction::ToggleCollapse => {
                let st = self.workspace.state_mut(panel_id);
                st.collapsed = !st.collapsed;
            }
            PanelHeaderAction::ToggleDock => {
                self.workspace.toggle_dock(panel_id, workspace_rect);
            }
            PanelHeaderAction::Close => {
                self.workspace.state_mut(panel_id).visible = false;
            }
        }
    }
}

const fn step_mm(large: bool) -> f64 {
    if large { 10.0 } else { 1.0 }
}

impl eframe::App for DmStudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Sinkronkan status layar penuh dari sistem operasi (jika tersedia)
        if let Some(os_fs) = ctx.input(|i| i.viewport().fullscreen) {
            self.is_fullscreen = os_fs;
        }

        // Terima tangkapan layar tema lama (jika sedang transisi mengelupas) & aktifkan tema baru
        if let Some(new_mode) = self.theme_transition.poll_and_apply(&ctx) {
            self.recent_store.theme_mode = new_mode;
            self.recent_store.save_default();
            self.set_info(match new_mode {
                ThemeMode::Light => tr("theme.switched_light"),
                ThemeMode::Dark => tr("theme.switched_dark"),
            });
        }

        self.poll_background_tasks(&ctx);
        self.handle_dropped_files(&ctx);
        if let Some(tab) = self.active_tab_mut() {
            tab.sync_textures(&ctx);
        }
        self.update_window_title(&ctx);

        // Reset nilai panel Transformations ke 0 otomatis setiap kali pengguna berpindah tab dokumen
        let current_tab_id = self.active_tab_ref().map(|t| t.id);
        if current_tab_id != self.last_active_tab_id {
            self.last_active_tab_id = current_tab_id;
            self.transform_panel.reset_values();
            self.photo_assets_panel.cancel_drag();
            self.asset_editor.close();
        }

        // Cegat penutupan jendela (tombol X) jika masih ada tab yang belum disimpan
        if ctx.input(|i| i.viewport().close_requested()) {
            let has_dirty = self.tabs.iter().any(|t| t.commands.is_dirty());
            if self.allow_close_once || !has_dirty {
                self.allow_close_once = false;
            } else {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.request_quit_app(&ctx);
            }
        }

        let modal_open = self.new_doc_dialog.open
            || self.new_guide_dialog.open
            || self.auto_layout_dialog.open
            || self.placeholder_dialog.open
            || self.polaroid_dialog.open
            || self.blending_dialog.open
            || self.color_picker_dialog.open
            || self.about_dialog.open
            || self.update_dialog.open
            || self.export_pdf_dialog.open
            || self.print_preview_dialog.is_open()
            || self.asset_editor.is_open()
            || self.pending_close.is_some();
        let files_being_dragged = ctx.input(|i| !i.raw.hovered_files.is_empty());

        let actions = self.shortcut_tracker.detect_actions(&ctx, modal_open);
        for action in actions {
            self.handle_shortcut_action(action, &ctx);
        }

        let temp_pan_active = is_space_pan_held(&ctx, modal_open);

        // 1) Menu Bar Atas Dinamis (4 menu saat kosong/Welcome; 10 menu terkelompok saat kanvas aktif)
        let open_tab_titles: Vec<String> =
            self.tabs.iter().map(DocumentTab::display_title).collect();
        let mut menu_event = PanelEvent::None;
        egui::Panel::top("top_menu_bar")
            .exact_size(26.0)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(theme::bg_chrome())
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ui, |ui| {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let menu_ctx = MenuBarContext {
                        commands: Some(&tab.commands),
                        document: Some(&tab.document),
                        selected_layers: &tab.selected_layers,
                        active_tool: self.active_tool,
                        default_text_color: self.default_text_style.color,
                        free_transform_active: tab.free_transform.is_some(),
                        crop_active: tab.crop_session.is_some(),
                        color_active: tab.color_session.is_some(),
                        show_welcome: self.show_welcome,
                        show_welcome_on_startup: self.recent_store.show_welcome_on_startup,
                        recent_entries: &self.recent_store.entries,
                        open_tab_titles: &open_tab_titles,
                        active_tab_index: self.active_tab,
                    };
                    menu_event =
                        show_menu_bar(ui, &menu_ctx, Some(&mut tab.canvas), &mut self.workspace);
                } else {
                    let menu_ctx = MenuBarContext {
                        commands: None,
                        document: None,
                        selected_layers: &[],
                        active_tool: self.active_tool,
                        default_text_color: self.default_text_style.color,
                        free_transform_active: false,
                        crop_active: false,
                        color_active: false,
                        show_welcome: self.show_welcome,
                        show_welcome_on_startup: self.recent_store.show_welcome_on_startup,
                        recent_entries: &self.recent_store.entries,
                        open_tab_titles: &open_tab_titles,
                        active_tab_index: self.active_tab,
                    };
                    menu_event = show_menu_bar(ui, &menu_ctx, None, &mut self.workspace);
                }
            });
        self.handle_panel_event(menu_event, &ctx);

        // 2) Bar Toolbar Utama (Kiri: Ikon Aksi Cepat; Kanan: Fullscreen, Tema, Search Pill)
        let tab_headers: Vec<TabHeaderInfo> = self
            .tabs
            .iter()
            .map(|t| TabHeaderInfo {
                title: t.display_title(),
                subtitle: t.display_subtitle(),
                is_dirty: t.commands.is_dirty(),
            })
            .collect();
        let quick_state = QuickBarState {
            welcome_active: self.show_welcome,
            is_fullscreen: self.is_fullscreen,
            has_document: !self.tabs.is_empty(),
            has_layers: self
                .active_tab_ref()
                .is_some_and(|t| !t.document.layers.is_empty()),
            can_undo: self.active_tab_ref().is_some_and(|t| t.commands.can_undo()),
            can_redo: self.active_tab_ref().is_some_and(|t| t.commands.can_redo()),
        };
        let search_ctx = self.build_search_context();
        let mut tab_bar_event = TabBarEvent::None;
        egui::Panel::top("document_tab_bar")
            .exact_size(40.0)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(theme::bg_chrome())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 2,
                        bottom: 6,
                    }),
            )
            .show(ui, |ui| {
                tab_bar_event = show_top_toolbar(
                    ui,
                    quick_state,
                    &mut self.search_box,
                    search_ctx,
                    &mut self.last_theme_btn_center,
                );
            });
        self.handle_tab_bar_event(tab_bar_event, &ctx);

        // 3) Bar Opsi Alat Modular (Smart Hybrid: tampil stabil saat di kanvas, sembunyi saat Welcome/kosong/Print Preview/Asset Editor)
        let full_print_preview =
            self.print_preview_dialog.is_full_preview() && !self.tabs.is_empty();
        let full_asset_editor = self.asset_editor.is_open() && !self.tabs.is_empty();
        let full_docked_mode = full_print_preview || full_asset_editor;
        let show_options_bar = !self.show_welcome && !self.tabs.is_empty() && !full_docked_mode;
        let mut options_event = PanelEvent::None;
        if show_options_bar {
            egui::Panel::top("tool_options_bar")
                .exact_size(32.0)
                .frame(
                    egui::Frame::side_top_panel(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .inner_margin(egui::Margin::symmetric(10, 3)),
                )
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        options_event = show_tool_options_bar(
                            ui,
                            &tab.document,
                            &tab.canvas,
                            self.active_tool,
                            &tab.selected_layers,
                            &mut tab.free_transform,
                            &mut tab.crop_session,
                            &mut tab.color_session,
                            &mut tab.text_session,
                            &mut self.default_text_style,
                        );
                    }
                });
            self.handle_panel_event(options_event, &ctx);
        }

        // Jika slider warna baru saja diubah di Bar Opsi Alat, sinkronkan tekstur segera!
        if let Some(tab) = self.active_tab_mut()
            && tab.color_session.is_some()
        {
            tab.sync_textures(&ctx);
        }

        // 4) Status Bar Bawah (Footer diperbesar agar lebih lega dan terbaca jelas)
        const STATUS_BAR_HEIGHT: f32 = 30.0;
        let available_update_ver = self.update_dialog.available_version_label();
        let mut status_update_clicked = false;
        egui::Panel::bottom("bottom_status_bar")
            .exact_size(STATUS_BAR_HEIGHT)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(theme::bg_chrome())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                let active_tab = self.active_tab_ref();
                status_update_clicked = show_status_bar(
                    ui,
                    active_tab.map(|t| &t.document),
                    active_tab.map(|t| &t.canvas),
                    self.active_tool,
                    temp_pan_active,
                    active_tab.is_some_and(|t| t.free_transform.is_some()),
                    active_tab.is_some_and(|t| t.crop_session.is_some()),
                    active_tab.is_some_and(|t| t.color_session.is_some()),
                    active_tab.is_some_and(|t| t.text_session.is_some()),
                    self.loader.pending_count(),
                    self.pdf_exporter.is_busy(),
                    self.printer.is_printing(),
                    self.project_io.is_busy(),
                    self.status_message.as_ref(),
                    available_update_ver.as_deref(),
                );
            });
        if status_update_clicked {
            self.open_update_dialog_and_check();
        }

        // Hitung batas ruang kerja (di bawah bar atas, di atas status bar) untuk Dock/Undock
        let screen_rect = ctx.content_rect();
        let workspace_rect = egui::Rect::from_min_max(
            egui::Pos2::new(screen_rect.min.x, screen_rect.min.y + 92.0),
            egui::Pos2::new(
                screen_rect.max.x,
                (screen_rect.max.y - STATUS_BAR_HEIGHT).max(screen_rect.min.y + 180.0),
            ),
        );

        // 5) Sisi Dock Kiri (menempel rapat ala aplikasi desktop native)
        let left_panels = self.workspace.docked_panels(DockSide::Left);
        if !full_docked_mode && !left_panels.is_empty() {
            let toolbox_only = self.workspace.is_expanded_toolbox_only(DockSide::Left);
            let left_panel_id = if toolbox_only {
                "dock_left_toolbox_panel"
            } else {
                "dock_left_panel"
            };
            let mut left_panel = egui::Panel::left(left_panel_id).frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(theme::bg_card())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .inner_margin(egui::Margin::ZERO),
            );
            let reset_left_width = !toolbox_only && self.workspace.reset_left_dock_width;
            if toolbox_only {
                left_panel = left_panel
                    .resizable(false)
                    .exact_size(self.workspace.toolbox_dock_width());
            } else if reset_left_width {
                self.workspace.reset_left_dock_width = false;
                left_panel = left_panel
                    .resizable(false)
                    .exact_size(self.workspace.left_dock_width);
            } else {
                left_panel = left_panel
                    .resizable(true)
                    .default_size(self.workspace.left_dock_width)
                    .min_size(WorkspaceLayout::DOCK_MIN_WIDTH)
                    .max_size(WorkspaceLayout::DOCK_MAX_WIDTH);
            }
            let left_resp = left_panel.show(ui, |ui| {
                self.render_docked_column(
                    ui,
                    DockSide::Left,
                    temp_pan_active,
                    workspace_rect,
                    &ctx,
                );
            });
            if !toolbox_only && !reset_left_width {
                let actual_w = left_resp.response.rect.width();
                if actual_w.is_finite() && actual_w >= WorkspaceLayout::DOCK_MIN_WIDTH - 1.0 {
                    self.workspace.left_dock_width = actual_w.clamp(
                        WorkspaceLayout::DOCK_MIN_WIDTH,
                        WorkspaceLayout::DOCK_MAX_WIDTH,
                    );
                }
            }
        }

        // 6) Sisi Kanan (Pro Docker Rail + Panel Kanan):
        // Otomatis tersembunyi saat awal buka / di Welcome Screen / belum ada kanvas,
        // dan langsung muncul kembali sesuai tata letak tersimpan pengguna saat kanvas aktif!
        let canvas_active = !self.show_welcome && !self.tabs.is_empty() && !full_docked_mode;
        // Aturan baku: setiap kali panel Transformations ditutup (×), dilipat (»), pindah ke docker lain
        // di rail kanan (misal klik Color), atau keluar ke Welcome Screen -> langsung reset nilai ke 0 & Center!
        let tr_state = self.workspace.state(PanelId::Transformations);
        let transform_panel_visible = canvas_active && tr_state.visible && !tr_state.collapsed;
        if self.was_transform_panel_visible && !transform_panel_visible {
            self.transform_panel.reset_values();
        }
        self.was_transform_panel_visible = transform_panel_visible;
        if canvas_active {
            // 6a) Rail Docker Vertikal tipis (28 px) di tepi paling kanan
            egui::Panel::right("right_docker_rail")
                .resizable(false)
                .exact_size(28.0)
                .frame(
                    egui::Frame::side_top_panel(ui.style())
                        .fill(theme::bg_chrome())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .inner_margin(egui::Margin::symmetric(1, 2)),
                )
                .show(ui, |ui| {
                    show_right_docker_rail(ui, &mut self.workspace);
                });

            // 6b) Sisi Dock Kanan (menempel rapat ala aplikasi desktop native)
            let right_panels = self.workspace.expanded_docked_panels(DockSide::Right);
            if !right_panels.is_empty() {
                let toolbox_only = self.workspace.is_expanded_toolbox_only(DockSide::Right);
                let right_panel_id = if toolbox_only {
                    "dock_right_toolbox_panel"
                } else {
                    "dock_right_panel"
                };
                let mut right_panel = egui::Panel::right(right_panel_id).frame(
                    egui::Frame::side_top_panel(ui.style())
                        .fill(theme::bg_card())
                        .stroke(Stroke::new(1.0, theme::border_subtle()))
                        .inner_margin(egui::Margin::ZERO),
                );
                let reset_right_width = !toolbox_only && self.workspace.reset_right_dock_width;
                if toolbox_only {
                    right_panel = right_panel
                        .resizable(false)
                        .exact_size(self.workspace.toolbox_dock_width());
                } else if reset_right_width {
                    self.workspace.reset_right_dock_width = false;
                    right_panel = right_panel
                        .resizable(false)
                        .exact_size(self.workspace.right_dock_width);
                } else {
                    right_panel = right_panel
                        .resizable(true)
                        .default_size(self.workspace.right_dock_width)
                        .min_size(WorkspaceLayout::DOCK_MIN_WIDTH)
                        .max_size(WorkspaceLayout::DOCK_MAX_WIDTH);
                }
                let right_resp = right_panel.show(ui, |ui| {
                    self.render_docked_column(
                        ui,
                        DockSide::Right,
                        temp_pan_active,
                        workspace_rect,
                        &ctx,
                    );
                });
                if !toolbox_only && !reset_right_width {
                    let actual_w = right_resp.response.rect.width();
                    if actual_w.is_finite() && actual_w >= WorkspaceLayout::DOCK_MIN_WIDTH - 1.0 {
                        self.workspace.right_dock_width = actual_w.clamp(
                            WorkspaceLayout::DOCK_MIN_WIDTH,
                            WorkspaceLayout::DOCK_MAX_WIDTH,
                        );
                    }
                }
            }
        }

        // 7) Area Kanvas Tengah: Strip Tab Dokumen (gaya Photoshop di atas kanvas) + Welcome/Print Preview/Kanvas
        let mut canvas_event = CanvasEvent::None;
        let mut welcome_event = WelcomeEvent::None;
        let mut strip_tab_event = TabBarEvent::None;
        let mut docked_print_result = PrintPreviewResult::None;
        let mut asset_editor_result = AssetEditorResult::None;
        let has_open_tabs = !self.tabs.is_empty();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // Mode Print Preview Layar Penuh Menempel (ditutup lewat tombol Tutup / Esc)
                if full_print_preview {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        docked_print_result = self.print_preview_dialog.show_full_preview(
                            ui,
                            &tab.document,
                            &tab.textures,
                            self.printer.is_printing(),
                            self.printer.is_props_dialog_open(),
                        );
                    }
                    return;
                }

                // Mode Editor Aset Foto Layar Penuh Menempel (Crop & Warna dari Panel Foto & Aset)
                if full_asset_editor {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        asset_editor_result = self.asset_editor.show(ui, &tab.document);
                    }
                    return;
                }

                // Strip Tab Dokumen tepat di atas kanvas (hanya muncul jika ada dokumen terbuka)
                if has_open_tabs {
                    strip_tab_event = show_document_tabs_strip(
                        ui,
                        &tab_headers,
                        self.active_tab,
                        self.show_welcome,
                    );
                }

                if self.show_welcome {
                    welcome_event = self.welcome_screen.show(
                        ui,
                        &self.recent_store,
                        self.app_logo_texture.as_ref(),
                        &mut self.workspace,
                        has_open_tabs,
                    );
                } else if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let asset_being_dragged = self.photo_assets_panel.is_dragging_active();
                    let style_preview = self.blending_dialog.active_preview();
                    canvas_event = tab.canvas.show(
                        ui,
                        &tab.document,
                        &tab.textures,
                        &tab.selected_layers,
                        &mut tab.free_transform,
                        &mut tab.crop_session,
                        tab.color_session.as_ref(),
                        &mut tab.text_session,
                        style_preview,
                        self.active_tool,
                        temp_pan_active,
                        files_being_dragged,
                        asset_being_dragged,
                    );
                } else {
                    let rect = ui.available_rect_before_wrap();
                    ui.painter().rect_filled(rect, 0.0, theme::bg_canvas());
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(tr("welcome.empty_workspace"))
                                    .color(theme::text_muted()),
                            );
                        });
                    });
                }
            });
        self.handle_tab_bar_event(strip_tab_event, &ctx);

        // 7b) Kotak Panel Melayang (Undocked) & Sorotan Zona Dock saat menyeret titik ⋮⋮
        self.render_floating_panels(&ctx, temp_pan_active, workspace_rect, canvas_active);
        self.workspace.handle_drag_overlay(&ctx, workspace_rect);

        // Simpan otomatis tata letak workspace & satuan global ke disk hanya saat berubah
        let active_unit = current_display_unit();
        let mut prefs_dirty = false;
        if self.recent_store.display_unit != active_unit {
            self.recent_store.display_unit = active_unit;
            prefs_dirty = true;
        }
        if self.workspace.dragging.is_none() && !ctx.input(|i| i.pointer.primary_down()) {
            let snapshot = self.workspace.to_saved();
            if self.recent_store.workspace_layout.as_ref() != Some(&snapshot) {
                self.recent_store.workspace_layout = Some(snapshot);
                prefs_dirty = true;
            }
        }
        if prefs_dirty {
            self.recent_store.save_default();
        }

        match welcome_event {
            WelcomeEvent::None => {}
            WelcomeEvent::NewDocument => self.open_new_document_dialog(),
            WelcomeEvent::OpenProjectPicker => self.open_project_file_picker(&ctx),
            WelcomeEvent::OpenRecentProject(path) => {
                if path.exists() {
                    self.start_load_project(path, &ctx);
                } else {
                    self.recent_store.remove_path(&path);
                    self.recent_store.save_default();
                    self.welcome_screen.invalidate_thumbnail(&path);
                    self.set_error(format!(
                        "\"{}\" {}",
                        path.display(),
                        tr("msg.recent.missing")
                    ));
                }
            }
            WelcomeEvent::RemoveRecentProject(path) => {
                self.recent_store.remove_path(&path);
                self.recent_store.save_default();
                self.set_info(tr("msg.recent.removed"));
            }
            WelcomeEvent::ClearRecentList => {
                self.recent_store.clear();
                self.recent_store.save_default();
                self.set_info(tr("msg.recent.cleared"));
            }
            WelcomeEvent::CreateFromTemplate(tpl) => self.create_tab_from_template(tpl),
            WelcomeEvent::ToggleShowOnStartup(enabled) => {
                self.recent_store.show_welcome_on_startup = enabled;
                self.recent_store.save_default();
                self.set_info(if enabled {
                    tr("msg.welcome.startup_on")
                } else {
                    tr("msg.welcome.startup_off")
                });
            }
            WelcomeEvent::SetLanguage(lang) => self.switch_language(lang),
            WelcomeEvent::ResetWorkspace => {
                self.workspace = WorkspaceLayout::default();
                self.set_info(tr("msg.workspace.reset"));
            }
            WelcomeEvent::FocusCanvasWorkspace => {
                self.workspace.state_mut(PanelId::ColorHistogram).collapsed = true;
                self.workspace.state_mut(PanelId::Transformations).collapsed = true;
                self.workspace.state_mut(PanelId::DocumentBox).collapsed = true;
                self.workspace.state_mut(PanelId::LayerBox).collapsed = true;
                self.workspace.state_mut(PanelId::PhotoAssets).collapsed = true;
                self.workspace.state_mut(PanelId::AutoLayout).collapsed = true;
                self.set_info(tr("msg.workspace.focus"));
            }
            WelcomeEvent::CloseWelcomeScreen => {
                self.show_welcome = false;
            }
        }

        match canvas_event {
            CanvasEvent::None => {}
            CanvasEvent::SetSelection {
                layer_ids,
                additive,
            } => {
                if let Some(tab) = self.active_tab_mut() {
                    if additive {
                        for id in layer_ids {
                            if !tab.selected_layers.contains(&id) {
                                tab.selected_layers.push(id);
                            }
                        }
                        if tab.selection_anchor.is_none() {
                            tab.selection_anchor = tab.selected_layers.first().copied();
                        }
                    } else {
                        tab.selected_layers = layer_ids;
                        tab.selection_anchor = tab.selected_layers.first().copied();
                    }
                    let count = tab.selected_layers.len();
                    if count > 1 {
                        self.set_info(format!("{count} {}", tr("opt.selected_count")));
                    }
                }
            }
            CanvasEvent::SelectLayer { layer_id, mode } => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.apply_layer_selection(layer_id, mode, true);
                    let count = tab.selected_layers.len();
                    if count > 1 {
                        self.set_info(format!("{count} {}", tr("opt.selected_count")));
                    }
                }
            }
            CanvasEvent::StartFreeTransform(id) => self.start_free_transform(id),
            CanvasEvent::CommitMoveLayersDelta {
                layer_ids,
                dx_mm,
                dy_mm,
            } => {
                self.execute_command(
                    DocumentCommand::MoveLayersDelta {
                        layer_ids,
                        dx_mm,
                        dy_mm,
                    },
                    None,
                );
            }
            CanvasEvent::ConfirmFreeTransform => self.confirm_free_transform(),
            CanvasEvent::CancelFreeTransform => self.cancel_free_transform(),
            CanvasEvent::ConfirmCrop => self.confirm_crop(),
            CanvasEvent::CancelCrop => self.cancel_crop(),
            CanvasEvent::PlaceNewTextAt { x_mm, y_mm } => self.start_new_text_at(x_mm, y_mm),
            CanvasEvent::EditTextLayer(id) => self.start_edit_text_layer(id),
            CanvasEvent::ConfirmTextEdit => self.confirm_text_edit(),
            CanvasEvent::CancelTextEdit => self.cancel_text_edit(),
            CanvasEvent::ContextAction(action) => match action {
                ContextMenuAction::RotateCw90 => self.rotate_selected_layers(1),
                ContextMenuAction::RotateCcw90 => self.rotate_selected_layers(3),
                ContextMenuAction::Rotate180 => self.rotate_selected_layers(2),
                ContextMenuAction::FlipHorizontal => self.flip_selected_layers(true),
                ContextMenuAction::FlipVertical => self.flip_selected_layers(false),
                ContextMenuAction::FreeTransform(id) => self.start_free_transform(id),
                ContextMenuAction::Crop(id) => self.start_crop(Some(id)),
                ContextMenuAction::ResetCrop(id) => self.reset_layer_crop(id),
                ContextMenuAction::ColorAdjust(id) => self.start_color_adjust(Some(id)),
                ContextMenuAction::EditText(id) => self.start_edit_text_layer(id),
                ContextMenuAction::FillPlaceholderFromFile(id) => {
                    self.open_fill_placeholder_dialog(id, &ctx);
                }
                ContextMenuAction::ClearToPlaceholder(id) => {
                    let label = self
                        .active_tab_ref()
                        .and_then(|t| t.document.layer_by_id(id))
                        .map(|l| format!("{:.0}×{:.0} mm", l.width_mm, l.height_mm))
                        .unwrap_or_default();
                    self.execute_command(
                        DocumentCommand::ClearLayerToPlaceholder {
                            layer_id: id,
                            preset_label: label,
                        },
                        Some(tr("msg.placeholder.cleared")),
                    );
                }
                ContextMenuAction::OpenPlaceholderDialog => self.open_placeholder_dialog(),
                ContextMenuAction::OpenPolaroidAddDialog => self.open_polaroid_add_dialog(),
                ContextMenuAction::EditPolaroidSelected => self.open_polaroid_edit_selected(),
                ContextMenuAction::CenterOnPaper(id) => {
                    self.handle_panel_event(PanelEvent::CenterLayerOnPaper(id), &ctx);
                }
                ContextMenuAction::MoveOrder { layer_id, delta } => {
                    self.execute_command(DocumentCommand::MoveLayerOrder { layer_id, delta }, None);
                }
                ContextMenuAction::MoveOrderExtreme { layer_id, to_top } => {
                    self.execute_command(
                        DocumentCommand::MoveLayerOrderExtreme { layer_id, to_top },
                        None,
                    );
                }
                ContextMenuAction::ToggleLocked { layer_id, locked } => {
                    self.handle_panel_event(
                        PanelEvent::ToggleLayerLocked { layer_id, locked },
                        &ctx,
                    );
                }
                ContextMenuAction::DuplicateSelected => self.duplicate_selected_layers(),
                ContextMenuAction::CopySelected => self.copy_selected_layers(false),
                ContextMenuAction::CutSelected => self.copy_selected_layers(true),
                ContextMenuAction::DeleteSelected => self.delete_selected_layers(),
                ContextMenuAction::PasteFromClipboard => self.trigger_paste(&ctx),
                ContextMenuAction::ImportPhotos => self.open_import_photo_dialog(&ctx),
                ContextMenuAction::PlaceNewTextAt { x_mm, y_mm } => {
                    self.start_new_text_at(x_mm, y_mm);
                }
                ContextMenuAction::SelectAll => self.select_all_layers(),
                ContextMenuAction::AutoLayout => self.open_auto_layout_dialog(),
            },
            CanvasEvent::NotifyLockedLayer => {
                self.set_error(tr("msg.layer.move_locked"));
            }
            CanvasEvent::AddGuide {
                orientation,
                position_mm,
            } => {
                self.execute_command(
                    DocumentCommand::AddGuide {
                        orientation,
                        position_mm,
                    },
                    None,
                );
                if let Some(tab) = self.active_tab_mut() {
                    tab.canvas.selected_guide = tab.document.guides.last().map(|g| g.id);
                }
            }
            CanvasEvent::MoveGuide {
                guide_id,
                position_mm,
            } => {
                self.execute_command(
                    DocumentCommand::MoveGuide {
                        guide_id,
                        position_mm,
                    },
                    None,
                );
            }
            CanvasEvent::RemoveGuide { guide_id } => {
                if let Some(tab) = self.active_tab_mut()
                    && tab.canvas.selected_guide == Some(guide_id)
                {
                    tab.canvas.selected_guide = None;
                }
                self.execute_command(
                    DocumentCommand::RemoveGuide { guide_id },
                    Some(tr("msg.guide.removed")),
                );
            }
        }

        // 7a) Terapkan hasil dari Editor Aset Foto menempel (Crop & Warna + Override opsional)
        match asset_editor_result {
            AssetEditorResult::None | AssetEditorResult::Cancelled => {}
            AssetEditorResult::Applied {
                asset_id,
                crop,
                color,
                apply_to_canvas,
            } => {
                let msg = if apply_to_canvas {
                    tr("msg.assets.updated_all")
                } else {
                    tr("msg.assets.updated_panel")
                };
                self.execute_command(
                    DocumentCommand::UpdateAssetDefaults {
                        asset_id,
                        crop,
                        color,
                        apply_to_canvas,
                    },
                    Some(msg),
                );
                if let Some(tab) = self.active_tab_mut() {
                    tab.sync_textures(&ctx);
                }
            }
        }

        // 7b) Proses pelepasan drag & gambar bayangan melayang Panel Foto & Aset
        let asset_drag_ev = self.photo_assets_panel.poll_global_drag_release(&ctx);
        self.handle_photo_assets_event(asset_drag_ev, &ctx);
        if let Some(tab) = self.active_tab_ref() {
            self.photo_assets_panel
                .paint_dragging_ghost(&ctx, &tab.textures, Some(&tab.document));
        }

        // 8) Dialog Modal Dokumen Baru (buka di TAB BARU) / Pengaturan Dokumen (ubah tab aktif)
        match self.new_doc_dialog.show(&ctx) {
            NewDocumentDialogResult::None | NewDocumentDialogResult::Cancelled => {}
            NewDocumentDialogResult::Confirmed {
                mode,
                settings,
                page_count,
            } => {
                let summary = format!(
                    "\"{}\" ({} {:.1} × {:.1} mm, {} {} DPI)",
                    settings.name,
                    settings.preset.short_name(),
                    settings.width_mm,
                    settings.height_mm,
                    settings.color_mode.label(),
                    settings.dpi
                );
                match mode {
                    DocumentDialogMode::CreateNew => {
                        let pages = page_count.clamp(1, 20);
                        let base_name = settings.name.clone();
                        let mut first_created_idx = None;
                        let mut create_err = None;
                        for page_idx in 1..=pages {
                            let mut page_settings = settings.clone();
                            if pages > 1 {
                                page_settings.name = format!("{base_name} - Hal {page_idx}");
                            }
                            match Document::new(page_settings) {
                                Ok(doc) => {
                                    let new_id = self.alloc_tab_id();
                                    let new_tab = DocumentTab::new(new_id, doc, None);
                                    let idx = self.tabs.len();
                                    if first_created_idx.is_none() {
                                        first_created_idx = Some(idx);
                                    }
                                    self.tabs.push(new_tab);
                                }
                                Err(err) => {
                                    create_err = Some(err);
                                    break;
                                }
                            }
                        }
                        if let Some(err) = create_err {
                            self.set_error(format!("{} {err}", tr("msg.doc.invalid_settings")));
                        } else if let Some(idx) = first_created_idx {
                            self.active_tab = idx;
                            self.show_welcome = false;
                            self.next_doc_number += 1;
                            self.active_tool = Tool::Move;
                            if pages > 1 {
                                self.set_info(format!(
                                    "{pages} {} {summary}.",
                                    tr("panel.status.new_docs_created")
                                ));
                            } else {
                                self.set_info(format!(
                                    "{} {summary}.",
                                    tr("panel.status.new_doc_created")
                                ));
                            }
                        }
                    }
                    DocumentDialogMode::EditCurrent => {
                        self.execute_command(
                            DocumentCommand::UpdateDocumentSettings(settings),
                            Some(format!("{} {summary}.", tr("msg.doc.updated_settings"))),
                        );
                        if let Some(tab) = self.active_tab_mut() {
                            tab.canvas.request_fit();
                        }
                    }
                }
            }
        }

        // 9) Dialog Modal Susun Otomatis (termasuk mode Lanjut di Ruang Kosong)
        let auto_layout_result = if let Some(tab) = self.tabs.get(self.active_tab) {
            self.auto_layout_dialog
                .show(&ctx, &tab.document, tab.primary_selected_layer())
        } else {
            AutoLayoutDialogResult::None
        };
        self.apply_auto_layout_result(auto_layout_result);

        // 9b) Dialog Modal Preset Placeholder Foto Siap Pakai
        let placeholder_result = if let Some(tab) = self.tabs.get(self.active_tab) {
            self.placeholder_dialog.show(&ctx, &tab.document)
        } else {
            PlaceholderDialogResult::None
        };
        if let PlaceholderDialogResult::Confirmed {
            preset_label,
            width_mm,
            height_mm,
            positions_mm,
        } = placeholder_result
        {
            let count = positions_mm.len();
            let msg = if count == 1 {
                format!("\"{preset_label}\" {}", tr("msg.placeholder.added_one"))
            } else {
                format!(
                    "{count} \"{preset_label}\" {}",
                    tr("msg.placeholder.added_many")
                )
            };
            self.execute_command(
                DocumentCommand::AddPlaceholderLayers {
                    preset_label,
                    width_mm,
                    height_mm,
                    positions_mm,
                },
                Some(msg),
            );
            self.active_tool = Tool::Move;
        }

        // 9c) Dialog Modal Bingkai Cetak Polaroid (Tambah Slot / Edit Layer Terpilih)
        let polaroid_result = if let Some(tab) = self.tabs.get(self.active_tab) {
            self.polaroid_dialog.show(&ctx, &tab.document)
        } else {
            PolaroidDialogResult::None
        };
        match polaroid_result {
            PolaroidDialogResult::None | PolaroidDialogResult::Cancelled => {}
            PolaroidDialogResult::AddSlots {
                preset_label,
                width_mm,
                height_mm,
                positions_mm,
                frame,
            } => {
                let count = positions_mm.len();
                let msg = format!("{count} \"{preset_label}\" {}", tr("msg.polaroid.added"));
                self.execute_command(
                    DocumentCommand::AddPolaroidLayers {
                        preset_label,
                        width_mm,
                        height_mm,
                        positions_mm,
                        frame,
                    },
                    Some(msg),
                );
                self.active_tool = Tool::Move;
            }
            PolaroidDialogResult::ApplyToSelected { layer_ids, frame } => {
                self.execute_command(
                    DocumentCommand::SetLayersPolaroid {
                        layer_ids,
                        frame: Some(frame),
                    },
                    Some(tr("msg.polaroid.applied")),
                );
            }
            PolaroidDialogResult::RemoveFromSelected { layer_ids } => {
                self.execute_command(
                    DocumentCommand::SetLayersPolaroid {
                        layer_ids,
                        frame: None,
                    },
                    Some(tr("msg.polaroid.removed")),
                );
            }
            PolaroidDialogResult::OpenColorPicker {
                target,
                initial_rgba,
            } => {
                self.blending_color_target = None;
                self.polaroid_color_target = Some(target);
                self.color_picker_dialog.open_for(initial_rgba);
            }
        }

        // 9d) Dialog Modal Blending Options / Layer Style (3 kolom, sidebar macOS Tahoe two-tone)
        match self.blending_dialog.show(&ctx) {
            BlendingOptionsResult::None | BlendingOptionsResult::Cancelled => {}
            BlendingOptionsResult::Apply { layer_ids, style } => {
                self.execute_command(
                    DocumentCommand::SetLayersStyle { layer_ids, style },
                    Some(tr("msg.blending.applied")),
                );
            }
            BlendingOptionsResult::OpenColorPicker {
                target,
                initial_rgba,
            } => {
                self.polaroid_color_target = None;
                self.blending_color_target = Some(target);
                self.color_picker_dialog.open_for(initial_rgba);
            }
        }

        // 10) Dialog Modal Ekspor PDF Ukuran Asli
        let export_pdf_result = if let Some(tab) = self.tabs.get(self.active_tab) {
            self.export_pdf_dialog.show(&ctx, &tab.document)
        } else {
            ExportPdfDialogResult::None
        };
        match export_pdf_result {
            ExportPdfDialogResult::None | ExportPdfDialogResult::Cancelled => {}
            ExportPdfDialogResult::Confirmed {
                options,
                updated_cut_marks,
            } => {
                if let Some(tab) = self.active_tab_mut()
                    && tab.document.cut_marks != updated_cut_marks
                {
                    let _ = tab.commands.execute(
                        &mut tab.document,
                        DocumentCommand::SetCutMarks(updated_cut_marks),
                    );
                }
                self.start_save_pdf_file_picker(options, &ctx);
            }
        }

        // 11) Dialog Print Ringkas (`Ctrl+P`) & Hasil Print Preview Layar Penuh
        let modal_print_result = if let Some(tab) = self.tabs.get(self.active_tab) {
            self.print_preview_dialog.show_print_dialog(
                &ctx,
                &tab.document,
                &tab.textures,
                self.printer.is_printing(),
                self.printer.is_props_dialog_open(),
            )
        } else {
            PrintPreviewResult::None
        };
        let print_preview_result = if !matches!(docked_print_result, PrintPreviewResult::None) {
            docked_print_result
        } else {
            modal_print_result
        };
        match print_preview_result {
            PrintPreviewResult::None | PrintPreviewResult::Closed => {}
            PrintPreviewResult::OpenPrinterProperties {
                printer_name,
                current_devmode,
            } => {
                let ctx_clone = ctx.clone();
                self.printer
                    .spawn_properties_dialog(printer_name, current_devmode, move || {
                        ctx_clone.request_repaint();
                    });
            }
            PrintPreviewResult::PrintNow {
                options,
                close_after,
            } => {
                if let Some(doc_clone) = self.active_tab_ref().map(|t| t.document.clone()) {
                    let pname = options.printer_name.clone();
                    let copies = options.copies;
                    let ctx_clone = ctx.clone();
                    if close_after {
                        self.print_preview_dialog.close();
                    }
                    self.printer.spawn_print(doc_clone, options, move || {
                        ctx_clone.request_repaint();
                    });
                    self.set_info(format!(
                        "{} \"{pname}\" ({copies})...",
                        tr("msg.doc.printing_now")
                    ));
                }
            }
            PrintPreviewResult::FallbackOpenPdf { include_cut_marks } => {
                self.trigger_print_via_pdf(include_cut_marks, &ctx);
            }
        }

        // 12) Dialog Modal Color Picker 4 Mode (Spectrum, Harmonies, Variations, Palettes)
        match self.color_picker_dialog.show(&ctx) {
            ColorPickerResult::None => {}
            ColorPickerResult::Preview(rgba) => {
                if let Some(target) = self.blending_color_target {
                    self.blending_dialog.apply_picked_color(target, rgba);
                } else if let Some(target) = self.polaroid_color_target {
                    self.polaroid_dialog.apply_picked_color(target, rgba);
                } else {
                    self.default_text_style.color = rgba;
                    self.color_histogram_panel.set_foreground(rgba);
                    if let Some(tab) = self.active_tab_mut()
                        && let Some(ts) = tab.text_session.as_mut()
                    {
                        ts.data.color = rgba;
                    }
                }
            }
            ColorPickerResult::Confirmed(rgba) | ColorPickerResult::Cancelled(rgba) => {
                if let Some(target) = self.blending_color_target.take() {
                    self.blending_dialog.apply_picked_color(target, rgba);
                } else if let Some(target) = self.polaroid_color_target.take() {
                    self.polaroid_dialog.apply_picked_color(target, rgba);
                } else {
                    self.default_text_style.color = rgba;
                    self.color_histogram_panel.set_foreground(rgba);
                    if let Some(tab) = self.active_tab_mut()
                        && let Some(ts) = tab.text_session.as_mut()
                    {
                        ts.data.color = rgba;
                    }
                }
            }
        }

        // 13) Dialog Tentang DM Studio
        if self.about_dialog.show(&ctx, self.app_logo_texture.as_ref()) {
            self.open_update_dialog_and_check();
        }

        // 13a) Pemeriksaan & Dialog Pembaruan Otomatis (GitHub Releases)
        self.poll_updater_events(&ctx);
        let has_unsaved_docs = self.tabs.iter().any(|t| t.commands.is_dirty());
        let update_action = self.update_dialog.show(
            &ctx,
            self.install_mode,
            self.updater.download_progress(),
            self.recent_store.auto_check_updates,
            has_unsaved_docs,
        );
        self.handle_update_dialog_action(update_action, &ctx);

        // 13b) Dialog Guideline Baru (ketik posisi manual ala Photoshop)
        if let Some(doc_ref) = self.active_tab_ref().map(|t| t.document.clone()) {
            match self.new_guide_dialog.show(&ctx, &doc_ref) {
                NewGuideDialogResult::None | NewGuideDialogResult::Cancelled => {}
                NewGuideDialogResult::Confirmed {
                    orientation,
                    position_mm,
                } => {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.canvas.show_guides = true;
                    }
                    self.execute_command(
                        DocumentCommand::AddGuide {
                            orientation,
                            position_mm,
                        },
                        Some(format!(
                            "{} {}.",
                            tr("msg.guide.added_at"),
                            current_display_unit().format_value(position_mm)
                        )),
                    );
                    if let Some(tab) = self.active_tab_mut() {
                        tab.canvas.selected_guide = tab.document.guides.last().map(|g| g.id);
                    }
                }
            }
        }

        // 14) Dialog Konfirmasi Perubahan Belum Disimpan (per tab / saat keluar)
        self.show_unsaved_changes_dialog(&ctx);

        // 15) Lapisan Animasi Transisi Tema Mengelupas (60 FPS GPU Peel Reveal)
        self.theme_transition.paint_overlay(&ctx);
    }

    fn on_exit(&mut self) {
        let snapshot = self.workspace.to_saved();
        if self.recent_store.workspace_layout.as_ref() != Some(&snapshot) {
            self.recent_store.workspace_layout = Some(snapshot);
            self.recent_store.save_default();
        }
    }
}

impl DmStudioApp {
    fn handle_tab_bar_event(&mut self, tab_bar_event: TabBarEvent, ctx: &egui::Context) {
        match tab_bar_event {
            TabBarEvent::None => {}
            TabBarEvent::ToggleWelcome => {
                self.show_welcome = !self.show_welcome;
                if self.show_welcome {
                    self.recent_store.refresh_metadata();
                }
            }
            TabBarEvent::SwitchTo(idx) => self.switch_to_tab(idx),
            TabBarEvent::CloseTab(idx) => self.request_close_tab_index(idx),
            TabBarEvent::NewTab => self.open_new_document_dialog(),
            TabBarEvent::OpenProject => self.open_project_file_picker(ctx),
            TabBarEvent::SaveProject => self.trigger_save_active_tab(false, ctx),
            TabBarEvent::DocumentSettings => self.open_document_settings_dialog(),
            TabBarEvent::Undo => self.handle_shortcut_action(ShortcutAction::Undo, ctx),
            TabBarEvent::Redo => self.handle_shortcut_action(ShortcutAction::Redo, ctx),
            TabBarEvent::ZoomIn => self.handle_shortcut_action(ShortcutAction::ZoomIn, ctx),
            TabBarEvent::ZoomOut => self.handle_shortcut_action(ShortcutAction::ZoomOut, ctx),
            TabBarEvent::ZoomFit => self.handle_shortcut_action(ShortcutAction::ZoomFit, ctx),
            TabBarEvent::AutoLayout => self.open_auto_layout_dialog(),
            TabBarEvent::ExportPdf => self.open_export_pdf_dialog(),
            TabBarEvent::PrintPreview => self.open_print_preview_dialog(),
            TabBarEvent::ToggleTheme { origin } => self.trigger_theme_toggle(origin, ctx),
            TabBarEvent::ToggleFullscreen => self.toggle_fullscreen(ctx),
            TabBarEvent::SearchAction(panel_ev) => self.handle_panel_event(panel_ev, ctx),
        }
    }

    fn trigger_theme_toggle(&mut self, origin: Pos2, ctx: &egui::Context) {
        if self.theme_transition.is_active() {
            return;
        }
        let target = theme::current_theme_mode().toggled();
        self.theme_transition.start(ctx, origin, target);
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let next = !self.is_fullscreen;
        self.is_fullscreen = next;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(next));
    }

    fn build_search_context(&self) -> SearchContext {
        if let Some(tab) = self.active_tab_ref() {
            let primary_id = tab.selected_layers.last().copied();
            let primary_layer = primary_id.and_then(|id| tab.document.layer_by_id(id));
            let single_unlocked =
                tab.selected_layers.len() == 1 && primary_layer.is_some_and(|l| !l.locked);
            let any_unlocked_selected = tab
                .selected_layers
                .iter()
                .any(|id| tab.document.layer_by_id(*id).is_some_and(|l| !l.locked));
            SearchContext {
                has_doc: true,
                has_selection: !tab.selected_layers.is_empty(),
                single_unlocked_image: single_unlocked
                    && primary_layer.is_some_and(Layer::is_image),
                single_unlocked_placeholder: single_unlocked
                    && primary_layer.is_some_and(Layer::is_placeholder),
                single_unlocked_text: single_unlocked && primary_layer.is_some_and(Layer::is_text),
                any_unlocked_selected,
                can_undo: tab.commands.can_undo(),
                can_redo: tab.commands.can_redo(),
                has_layers: !tab.document.layers.is_empty(),
                primary_layer_id: primary_id,
                default_text_color: self.default_text_style.color,
            }
        } else {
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
                default_text_color: self.default_text_style.color,
            }
        }
    }

    fn sync_cut_marks_enabled(&mut self, enable_cut_marks: bool) {
        if let Some(tab) = self.active_tab_mut()
            && tab.document.cut_marks.enabled != enable_cut_marks
        {
            let mut cm = tab.document.cut_marks;
            cm.enabled = enable_cut_marks;
            let _ = tab
                .commands
                .execute(&mut tab.document, DocumentCommand::SetCutMarks(cm));
        }
    }

    fn open_update_dialog_and_check(&mut self) {
        self.update_dialog.show_dialog();
        let should_check = matches!(
            self.update_dialog.state,
            UpdateDialogState::Idle
                | UpdateDialogState::UpToDate { .. }
                | UpdateDialogState::Error(_)
        );
        if should_check {
            self.update_dialog.state = UpdateDialogState::Checking;
            self.updater.start_check(false);
        }
    }

    fn poll_updater_events(&mut self, ctx: &egui::Context) {
        // Cek pembaruan diam-diam 2,5 detik setelah aplikasi dibuka (jika diaktifkan)
        if !self.startup_update_checked && self.recent_store.auto_check_updates {
            if self.app_started_at.elapsed() >= Duration::from_millis(2500) {
                self.startup_update_checked = true;
                self.updater.start_check(true);
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        if self.updater.is_checking() || self.updater.is_downloading() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        while let Some(ev) = self.updater.poll() {
            match ev {
                UpdateEvent::CheckFinished { silent, result } => match result {
                    Ok(CheckOutcome::UpdateAvailable {
                        current_version,
                        release,
                    }) => {
                        self.update_dialog.state = UpdateDialogState::Available {
                            current_version,
                            release,
                        };
                    }
                    Ok(CheckOutcome::UpToDate {
                        current_version,
                        latest_version,
                    }) => {
                        if !silent || self.update_dialog.open {
                            self.update_dialog.state = UpdateDialogState::UpToDate {
                                current_version,
                                latest_version,
                            };
                        }
                    }
                    Err(err_msg) => {
                        if !silent || self.update_dialog.open {
                            self.update_dialog.state = UpdateDialogState::Error(err_msg);
                        }
                    }
                },
                UpdateEvent::DownloadFinished(Ok(downloaded)) => {
                    if let UpdateDialogState::Downloading { release } =
                        std::mem::take(&mut self.update_dialog.state)
                    {
                        self.update_dialog.state = UpdateDialogState::ReadyToInstall {
                            release,
                            downloaded,
                        };
                        self.update_dialog.show_dialog();
                    }
                }
                UpdateEvent::DownloadFinished(Err(err_msg)) => {
                    self.update_dialog.state = UpdateDialogState::Error(err_msg);
                }
                UpdateEvent::DownloadCancelled => {
                    if let UpdateDialogState::Downloading { release } =
                        std::mem::take(&mut self.update_dialog.state)
                    {
                        self.update_dialog.state = UpdateDialogState::Available {
                            current_version: CURRENT_VERSION.to_owned(),
                            release,
                        };
                    }
                    self.set_info(tr("msg.update.cancelled"));
                }
            }
        }
    }

    fn handle_update_dialog_action(&mut self, action: UpdateDialogAction, ctx: &egui::Context) {
        match action {
            UpdateDialogAction::None => {}
            UpdateDialogAction::CheckNow => {
                self.update_dialog.state = UpdateDialogState::Checking;
                self.updater.start_check(false);
            }
            UpdateDialogAction::StartDownload(release) => {
                match self
                    .updater
                    .start_download((*release).clone(), self.install_mode)
                {
                    Ok(()) => {
                        self.update_dialog.state = UpdateDialogState::Downloading { release };
                    }
                    Err(err) => {
                        self.update_dialog.state = UpdateDialogState::Error(err);
                    }
                }
            }
            UpdateDialogAction::CancelDownload => {
                self.updater.cancel_download();
            }
            UpdateDialogAction::InstallAndRestart(downloaded) => {
                match launch_update_and_relaunch(&downloaded) {
                    Ok(()) => {
                        let snapshot = self.workspace.to_saved();
                        self.recent_store.workspace_layout = Some(snapshot);
                        self.recent_store.save_default();
                        self.set_info(tr("msg.update.launching"));
                        self.allow_close_once = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Err(err) => {
                        self.update_dialog.state = UpdateDialogState::Error(err);
                    }
                }
            }
            UpdateDialogAction::OpenUrl(url) => {
                open_url_in_browser(&url);
            }
            UpdateDialogAction::SetAutoCheck(enabled) => {
                self.recent_store.auto_check_updates = enabled;
                self.recent_store.save_default();
            }
        }
    }
}

/// Membersihkan nama dokumen agar aman dipakai sebagai nama file PDF / proyek di Windows.
fn sanitize_pdf_filename(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        "DM_Studio_Cetak".to_owned()
    } else {
        cleaned
    }
}
