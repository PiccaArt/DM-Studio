//! Sistem Tata Letak Panel Modular (Dock / Undock & Geser Bebas) bergaya Obsidian Card.
//! Setiap kotak (`ALAT`, `DOKUMEN & KERTAS`, `LAYER`) memiliki titik geser vektor presisi (`⋮⋮`),
//! bisa dilepas melayang (Undock), diubah ukurannya, dipindah ke sisi Kiri/Kanan,
//! ditukar urutan Atas/Bawah, atau dikembalikan ke tata letak bawaan.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke,
    Vec2,
};
use egui_phosphor::regular as icons;

use crate::core::i18n::tr;
use crate::core::recent::{
    SavedDockSide, SavedPanelPlacement, SavedPanelState, SavedWorkspaceLayout,
};
use crate::ui::theme;

/// Identitas kotak panel modular yang dapat di-dock, di-undock, dilipat ke rail, atau ditutup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelId {
    Toolbox,
    ColorHistogram,
    Transformations,
    DocumentBox,
    LayerBox,
    PhotoAssets,
    AutoLayout,
}

impl PanelId {
    pub const ALL: [Self; 7] = [
        Self::Toolbox,
        Self::ColorHistogram,
        Self::Transformations,
        Self::DocumentBox,
        Self::LayerBox,
        Self::PhotoAssets,
        Self::AutoLayout,
    ];

    /// Daftar panel yang muncul di tombol `•••` pada Rail Docker Kanan.
    pub const RAIL_MANAGED: [Self; 6] = [
        Self::PhotoAssets,
        Self::AutoLayout,
        Self::ColorHistogram,
        Self::Transformations,
        Self::DocumentBox,
        Self::LayerBox,
    ];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Toolbox => 0,
            Self::ColorHistogram => 1,
            Self::Transformations => 2,
            Self::DocumentBox => 3,
            Self::LayerBox => 4,
            Self::PhotoAssets => 5,
            Self::AutoLayout => 6,
        }
    }

    /// Kunci nama stabil untuk menyimpan tata letak panel di file preferensi JSON.
    #[must_use]
    pub const fn storage_key(self) -> &'static str {
        match self {
            Self::Toolbox => "toolbox",
            Self::ColorHistogram => "color_histogram",
            Self::Transformations => "transformations",
            Self::DocumentBox => "document_box",
            Self::LayerBox => "layer_box",
            Self::PhotoAssets => "photo_assets",
            Self::AutoLayout => "auto_layout",
        }
    }

    #[must_use]
    pub fn from_storage_key(key: &str) -> Option<Self> {
        match key {
            "toolbox" => Some(Self::Toolbox),
            "color_histogram" => Some(Self::ColorHistogram),
            "transformations" => Some(Self::Transformations),
            "document_box" => Some(Self::DocumentBox),
            "layer_box" => Some(Self::LayerBox),
            "photo_assets" => Some(Self::PhotoAssets),
            "auto_layout" => Some(Self::AutoLayout),
            _ => None,
        }
    }

    /// Judul standar ramah pengguna (untuk menu).
    #[must_use]
    pub fn title(self) -> String {
        self.header_caps()
    }

    /// Judul header kartu kapital rapi (multi-bahasa).
    #[must_use]
    pub fn header_caps(self) -> String {
        match self {
            Self::Toolbox => tr("panel.toolbox"),
            Self::ColorHistogram => tr("panel.color_histogram"),
            Self::Transformations => tr("panel.transformations"),
            Self::DocumentBox => tr("panel.document"),
            Self::LayerBox => tr("panel.layers"),
            Self::PhotoAssets => tr("panel.photo_assets"),
            Self::AutoLayout => tr("panel.auto_layout"),
        }
    }

    /// Label singkat untuk tab vertikal di Rail Docker Kanan.
    #[must_use]
    pub fn rail_label(self) -> String {
        match self {
            Self::Toolbox => tr("panel.rail.tools"),
            Self::ColorHistogram => tr("panel.rail.color"),
            Self::Transformations => tr("panel.rail.transform"),
            Self::DocumentBox => tr("panel.rail.document"),
            Self::LayerBox => tr("panel.rail.layers"),
            Self::PhotoAssets => tr("panel.rail.photo_assets"),
            Self::AutoLayout => tr("panel.rail.auto_layout"),
        }
    }

    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Toolbox => icons::WRENCH,
            Self::ColorHistogram => icons::PALETTE,
            Self::Transformations => icons::ARROWS_OUT,
            Self::DocumentBox => icons::SLIDERS_HORIZONTAL,
            Self::LayerBox => icons::STACK,
            Self::PhotoAssets => icons::IMAGES,
            Self::AutoLayout => icons::GRID_FOUR,
        }
    }

    #[must_use]
    pub const fn default_floating_size(self) -> Vec2 {
        match self {
            Self::Toolbox => Vec2::new(114.0, 420.0),
            Self::ColorHistogram => Vec2::new(290.0, 240.0),
            Self::Transformations => Vec2::new(286.0, 320.0),
            Self::DocumentBox => Vec2::new(280.0, 230.0),
            Self::LayerBox => Vec2::new(280.0, 390.0),
            Self::PhotoAssets => Vec2::new(228.0, 420.0),
            Self::AutoLayout => Vec2::new(286.0, 380.0),
        }
    }

    #[must_use]
    pub const fn min_floating_size(self) -> Vec2 {
        match self {
            Self::Toolbox => Vec2::new(56.0, 180.0),
            Self::ColorHistogram => Vec2::new(235.0, 200.0),
            Self::Transformations => Vec2::new(235.0, 260.0),
            Self::DocumentBox => Vec2::new(230.0, 160.0),
            Self::LayerBox => Vec2::new(235.0, 210.0),
            Self::PhotoAssets => Vec2::new(210.0, 240.0),
            Self::AutoLayout => Vec2::new(230.0, 260.0),
        }
    }
}

/// Sisi menempel (Dock) pada ruang kerja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
}

/// Posisi sebuah kotak panel: menempel di sisi Kiri/Kanan atau melayang bebas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PanelPlacement {
    Docked { side: DockSide, order: usize },
    Floating { pos: Pos2, size: Vec2 },
}

/// Keadaan satu kotak panel modular.
#[derive(Debug, Clone)]
pub struct PanelState {
    pub visible: bool,
    pub collapsed: bool,
    pub placement: PanelPlacement,
    pub last_dock_side: DockSide,
}

/// Informasi panel yang sedang diseret lewat titik geser vektor (`⋮⋮`).
#[derive(Debug, Clone, Copy)]
pub struct DraggingPanel {
    pub panel_id: PanelId,
    pub start_pointer: Pos2,
    pub grab_offset: Vec2,
    /// Menjadi `true` setelah kursor bergerak melewati ambang kecil agar klik biasa tidak ikut menggeser.
    pub active: bool,
}

/// Tujuan pelepasan saat pengguna menyeret sebuah panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget {
    Dock { side: DockSide, insert_at: usize },
    Float,
}

/// Aksi cepat dari header panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelHeaderAction {
    None,
    ToggleCollapse,
    ToggleDock,
    Close,
}

/// Pengelola tata letak seluruh kotak panel modular di DM Studio (dengan Pro Docker Rail).
#[derive(Debug, Clone)]
pub struct WorkspaceLayout {
    pub panels: [PanelState; 7],
    /// Mode tampilan Kotak Alat (bawaan: 2 kolom rapi seperti referensi `TOOLS`, bisa ubah ke 1 kolom).
    pub toolbar_two_columns: bool,
    /// Lebar tersimpan sidebar Dock Kiri (dipakai saat bukan mode Kotak Alat ringkas).
    pub left_dock_width: f32,
    /// Lebar tersimpan sidebar Dock Kanan (dipakai saat bukan mode Kotak Alat ringkas).
    pub right_dock_width: f32,
    /// Penanda 1 frame agar lebar sidebar Dock Kiri kembali ke bawaan setelah Reset Tata Letak.
    pub reset_left_dock_width: bool,
    /// Penanda 1 frame agar lebar sidebar Dock Kanan kembali ke bawaan setelah Reset Tata Letak.
    pub reset_right_dock_width: bool,
    pub dragging: Option<DraggingPanel>,
    /// Urutan Z panel melayang (paling akhir = paling depan).
    floating_z_order: Vec<PanelId>,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            panels: [
                // 0: Toolbox -> Dock Kiri (2 kolom ramping)
                PanelState {
                    visible: true,
                    collapsed: false,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Left,
                        order: 0,
                    },
                    last_dock_side: DockSide::Left,
                },
                // 1: ColorHistogram -> Tidak dibuka bawaan (bisa dibuka kapan saja lewat tombol ••• di rail)
                PanelState {
                    visible: false,
                    collapsed: true,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 1,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 2: Transformations -> Siap di Rail Vertikal (terlipat bawaan, 1 klik atau Alt+F7 langsung buka penuh)
                PanelState {
                    visible: true,
                    collapsed: true,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 2,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 3: DocumentBox -> Opsional (ditutup bawaan, bisa ditambah 1 klik dari tombol ••• di rail)
                PanelState {
                    visible: false,
                    collapsed: true,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 3,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 4: LayerBox -> SATU-SATUNYA panel kanan yang terbuka penuh bawaan saat awal load kanvas
                PanelState {
                    visible: true,
                    collapsed: false,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 0,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 5: PhotoAssets -> Siap di Rail Vertikal Kanan tepat di bawah Layer (1 klik langsung buka)
                PanelState {
                    visible: true,
                    collapsed: true,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 1,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 6: AutoLayout -> Susun Otomatis siap 1 klik di Rail Vertikal Kanan
                PanelState {
                    visible: true,
                    collapsed: true,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 2,
                    },
                    last_dock_side: DockSide::Right,
                },
            ],
            toolbar_two_columns: true,
            left_dock_width: Self::DEFAULT_LEFT_DOCK_WIDTH,
            right_dock_width: Self::DEFAULT_RIGHT_DOCK_WIDTH,
            reset_left_dock_width: false,
            reset_right_dock_width: false,
            dragging: None,
            floating_z_order: vec![
                PanelId::Toolbox,
                PanelId::ColorHistogram,
                PanelId::Transformations,
                PanelId::DocumentBox,
                PanelId::LayerBox,
                PanelId::PhotoAssets,
                PanelId::AutoLayout,
            ],
        }
    }
}

impl WorkspaceLayout {
    /// Lebar minimum sidebar Dock Kiri/Kanan (tetap muat Search + Impor & baris Qty + Auto-Fill).
    pub const DOCK_MIN_WIDTH: f32 = 210.0;
    /// Lebar maksimum sidebar Dock Kiri/Kanan.
    pub const DOCK_MAX_WIDTH: f32 = 420.0;
    /// Lebar bawaan sidebar Dock Kiri (ringkas & proporsional seperti panel Foto & Aset).
    pub const DEFAULT_LEFT_DOCK_WIDTH: f32 = 224.0;
    /// Lebar bawaan sidebar Dock Kanan (ringkas & lega untuk panel Layer/Transform/Foto).
    pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 248.0;

    /// Mengembalikan seluruh panel ke tata letak bawaan.
    pub fn reset_default(&mut self) {
        *self = Self::default();
        self.reset_left_dock_width = true;
        self.reset_right_dock_width = true;
    }

    /// Mengonversi tata letak workspace saat ini menjadi struktur JSON yang bisa disimpan permanen.
    #[must_use]
    pub fn to_saved(&self) -> SavedWorkspaceLayout {
        let to_side = |s: DockSide| match s {
            DockSide::Left => SavedDockSide::Left,
            DockSide::Right => SavedDockSide::Right,
        };
        let panels = PanelId::ALL
            .into_iter()
            .map(|pid| {
                let st = self.state(pid);
                let placement = match st.placement {
                    PanelPlacement::Docked { side, order } => SavedPanelPlacement::Docked {
                        side: to_side(side),
                        order,
                    },
                    PanelPlacement::Floating { pos, size } => SavedPanelPlacement::Floating {
                        x: pos.x.round() as i32,
                        y: pos.y.round() as i32,
                        w: size.x.round() as i32,
                        h: size.y.round() as i32,
                    },
                };
                SavedPanelState {
                    id: pid.storage_key().to_owned(),
                    visible: st.visible,
                    collapsed: st.collapsed,
                    placement,
                    last_dock_side: to_side(st.last_dock_side),
                }
            })
            .collect();
        SavedWorkspaceLayout {
            toolbar_two_columns: self.toolbar_two_columns,
            left_dock_width: Some(self.left_dock_width.round() as i32),
            right_dock_width: Some(self.right_dock_width.round() as i32),
            panels,
        }
    }

    /// Memulihkan tata letak workspace dari file preferensi JSON (panel baru yang belum tercatat tetap memakai bawaan).
    #[must_use]
    pub fn from_saved(saved: &SavedWorkspaceLayout) -> Self {
        let from_side = |s: SavedDockSide| match s {
            SavedDockSide::Left => DockSide::Left,
            SavedDockSide::Right => DockSide::Right,
        };
        let clamp_dock_w = |saved_w: Option<i32>, default_w: f32| {
            saved_w.map_or(default_w, |w| {
                (w as f32).clamp(Self::DOCK_MIN_WIDTH, Self::DOCK_MAX_WIDTH)
            })
        };
        let mut layout = Self {
            toolbar_two_columns: saved.toolbar_two_columns,
            left_dock_width: clamp_dock_w(saved.left_dock_width, Self::DEFAULT_LEFT_DOCK_WIDTH),
            right_dock_width: clamp_dock_w(saved.right_dock_width, Self::DEFAULT_RIGHT_DOCK_WIDTH),
            ..Self::default()
        };
        for entry in &saved.panels {
            if let Some(pid) = PanelId::from_storage_key(&entry.id) {
                let min_sz = pid.min_floating_size();
                let placement = match entry.placement {
                    SavedPanelPlacement::Docked { side, order } => PanelPlacement::Docked {
                        side: from_side(side),
                        order,
                    },
                    SavedPanelPlacement::Floating { x, y, w, h } => PanelPlacement::Floating {
                        pos: Pos2::new(x as f32, y as f32),
                        size: Vec2::new((w as f32).max(min_sz.x), (h as f32).max(min_sz.y)),
                    },
                };
                let st = layout.state_mut(pid);
                st.visible = entry.visible;
                st.collapsed = entry.collapsed;
                st.placement = placement;
                st.last_dock_side = from_side(entry.last_dock_side);
            }
        }
        // Pastikan di sisi kanan hanya maksimal 1 panel docker yang dibentangkan (mode tab tunggal penuh)
        let expanded_right = layout.expanded_docked_panels(DockSide::Right);
        if expanded_right.len() > 1 {
            let keep = if expanded_right.contains(&PanelId::LayerBox) {
                PanelId::LayerBox
            } else {
                expanded_right[0]
            };
            layout.expand_right_docker(keep);
        }
        layout
    }

    #[must_use]
    pub fn state(&self, id: PanelId) -> &PanelState {
        &self.panels[id.index()]
    }

    pub fn state_mut(&mut self, id: PanelId) -> &mut PanelState {
        &mut self.panels[id.index()]
    }

    /// Daftar panel terlihat yang sedang menempel di sisi `side`, terurut berdasarkan `order`.
    #[must_use]
    pub fn docked_panels(&self, side: DockSide) -> Vec<PanelId> {
        let mut list: Vec<(usize, PanelId)> = PanelId::ALL
            .into_iter()
            .filter_map(|id| {
                let st = self.state(id);
                if !st.visible {
                    return None;
                }
                match st.placement {
                    PanelPlacement::Docked { side: s, order } if s == side => Some((order, id)),
                    _ => None,
                }
            })
            .collect();
        list.sort_by_key(|(ord, _)| *ord);
        list.into_iter().map(|(_, id)| id).collect()
    }

    /// Daftar panel terlihat yang sedang melayang (Undocked), terurut dari belakang ke depan.
    #[must_use]
    pub fn floating_panels(&self) -> Vec<PanelId> {
        self.floating_z_order
            .iter()
            .copied()
            .filter(|&id| {
                let st = self.state(id);
                st.visible && matches!(st.placement, PanelPlacement::Floating { .. })
            })
            .collect()
    }

    /// Memastikan panel melayang yang baru disentuh naik ke paling depan.
    pub fn bring_floating_to_front(&mut self, id: PanelId) {
        if let Some(pos) = self.floating_z_order.iter().position(|&p| p == id) {
            self.floating_z_order.remove(pos);
        }
        self.floating_z_order.push(id);
    }

    /// Menempelkan panel ke sisi `side` pada posisi urutan `insert_at`.
    pub fn dock_panel(&mut self, id: PanelId, side: DockSide, insert_at: usize) {
        let mut others: Vec<PanelId> = self
            .docked_panels(side)
            .into_iter()
            .filter(|&p| p != id)
            .collect();
        let idx = insert_at.min(others.len());
        others.insert(idx, id);

        for (ord, pid) in others.into_iter().enumerate() {
            let st = self.state_mut(pid);
            st.placement = PanelPlacement::Docked { side, order: ord };
            st.last_dock_side = side;
            st.visible = true;
        }
        // Jika panel kanan-atas baru di-dock, bentangkan panel ini & lipat docker kanan-atas lain
        if side == DockSide::Right {
            self.expand_right_docker(id);
        } else {
            self.state_mut(id).collapsed = false;
        }
    }

    /// Membuka & membentangkan docker tertentu (dari tombol `•••`, menu Window, atau pintasan `Alt+F7`).
    pub fn open_and_focus_docker(&mut self, id: PanelId) {
        let placement = self.state(id).placement;
        match placement {
            PanelPlacement::Floating { .. } => {
                let st = self.state_mut(id);
                st.visible = true;
                st.collapsed = false;
                self.bring_floating_to_front(id);
            }
            PanelPlacement::Docked { side, .. } => {
                self.state_mut(id).visible = true;
                if side == DockSide::Right {
                    self.expand_right_docker(id);
                } else {
                    self.state_mut(id).collapsed = false;
                }
            }
        }
    }

    /// Toggle buka/lipat docker dari tab Rail Vertikal Kanan atau pintasan keyboard.
    pub fn toggle_rail_docker(&mut self, id: PanelId) {
        let st = self.state(id);
        if !st.visible {
            self.open_and_focus_docker(id);
            return;
        }
        if matches!(st.placement, PanelPlacement::Floating { .. }) {
            self.bring_floating_to_front(id);
            self.state_mut(id).collapsed = false;
            return;
        }
        if st.collapsed {
            self.expand_right_docker(id);
        } else {
            self.state_mut(id).collapsed = true;
        }
    }

    /// Membentangkan SATU docker tunggal secara penuh di sisi kanan dan melipat seluruh docker kanan lainnya
    /// ke tab Rail Vertikal (bergantian 1 bidang penuh layaknya tab docker profesional).
    pub fn expand_right_docker(&mut self, id: PanelId) {
        for pid in PanelId::ALL {
            if pid != id {
                let st = self.state_mut(pid);
                if matches!(
                    st.placement,
                    PanelPlacement::Docked {
                        side: DockSide::Right,
                        ..
                    }
                ) {
                    st.collapsed = true;
                }
            }
        }
        let st = self.state_mut(id);
        st.visible = true;
        st.collapsed = false;
    }

    /// Daftar panel di sisi `side` yang benar-benar dibentangkan (`visible && !collapsed`).
    #[must_use]
    pub fn expanded_docked_panels(&self, side: DockSide) -> Vec<PanelId> {
        self.docked_panels(side)
            .into_iter()
            .filter(|&id| !self.state(id).collapsed)
            .collect()
    }

    /// Melepas panel menjadi jendela melayang (Undock) di posisi `pos`.
    pub fn undock_panel(&mut self, id: PanelId, pos: Pos2) {
        let size = match self.state(id).placement {
            PanelPlacement::Floating { size, .. } => size,
            PanelPlacement::Docked { .. } => id.default_floating_size(),
        };
        let st = self.state_mut(id);
        st.placement = PanelPlacement::Floating { pos, size };
        st.collapsed = false;
        st.visible = true;
        self.bring_floating_to_front(id);
    }

    /// Menukar Dock ↔ Undock untuk tombol cepat di header panel.
    pub fn toggle_dock(&mut self, id: PanelId, screen_rect: Rect) {
        match self.state(id).placement {
            PanelPlacement::Docked { side, .. } => {
                let size = id.default_floating_size();
                let center = screen_rect.center() - size * 0.5;
                let offset = match id {
                    PanelId::Toolbox => Vec2::new(-180.0, -40.0),
                    PanelId::ColorHistogram => Vec2::new(60.0, -110.0),
                    PanelId::Transformations => Vec2::new(40.0, -70.0),
                    PanelId::DocumentBox => Vec2::new(60.0, -40.0),
                    PanelId::LayerBox => Vec2::new(100.0, 20.0),
                    PanelId::PhotoAssets => Vec2::new(80.0, 0.0),
                    PanelId::AutoLayout => Vec2::new(60.0, 20.0),
                };
                let pos = clamp_floating_pos(center + offset, size, screen_rect);
                self.state_mut(id).last_dock_side = side;
                self.undock_panel(id, pos);
            }
            PanelPlacement::Floating { .. } => {
                let target_side = self.state(id).last_dock_side;
                let insert_at = match id {
                    PanelId::ColorHistogram => 0,
                    PanelId::Transformations => 1,
                    PanelId::DocumentBox => 2,
                    _ => 99,
                };
                self.dock_panel(id, target_side, insert_at);
            }
        }
    }

    /// Menentukan apakah kolom sisi dock yang sedang dibentangkan hanya berisi Kotak Alat
    /// (termasuk saat `Toolbox` sedang aktif di Rail Docker Kanan bersama panel lain yang terlipat).
    #[must_use]
    pub fn is_expanded_toolbox_only(&self, side: DockSide) -> bool {
        let list = match side {
            DockSide::Right => self.expanded_docked_panels(side),
            DockSide::Left => self.docked_panels(side),
        };
        list.len() == 1 && list[0] == PanelId::Toolbox
    }

    /// Lebar ideal sisi dock jika hanya berisi Kotak Alat (1 kolom atau 2 kolom rapi).
    #[must_use]
    pub fn toolbox_dock_width(&self) -> f32 {
        if self.toolbar_two_columns { 78.0 } else { 48.0 }
    }

    /// Mulai proses seret panel lewat titik geser vektor (`⋮⋮`).
    pub fn begin_drag(&mut self, panel_id: PanelId, pointer: Pos2, panel_origin: Pos2) {
        self.dragging = Some(DraggingPanel {
            panel_id,
            start_pointer: pointer,
            grab_offset: (pointer - panel_origin).clamp(Vec2::ZERO, Vec2::new(220.0, 28.0)),
            active: false,
        });
    }

    /// Memproses seret panel global, menggambar sorotan zona Dock Amber transparan,
    /// dan menerapkan perpindahan Dock/Undock saat mouse dilepas.
    pub fn handle_drag_overlay(&mut self, ctx: &egui::Context, workspace_rect: Rect) {
        let Some(mut drag) = self.dragging else {
            return;
        };

        let pointer_down = ctx.input(|i| i.pointer.primary_down());
        let pointer_pos = ctx
            .pointer_interact_pos()
            .or_else(|| ctx.input(|i| i.pointer.hover_pos()))
            .unwrap_or(drag.start_pointer);

        if !drag.active && pointer_pos.distance(drag.start_pointer) > 7.0 {
            drag.active = true;
        }
        self.dragging = Some(drag);

        if drag.active {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }

        let target = compute_drop_target(self, drag.panel_id, pointer_pos, workspace_rect);

        if pointer_down {
            if drag.active {
                if target == DropTarget::Float
                    && let PanelPlacement::Floating { pos, size } =
                        &mut self.state_mut(drag.panel_id).placement
                {
                    let s = *size;
                    *pos = clamp_floating_pos(pointer_pos - drag.grab_offset, s, workspace_rect);
                } else {
                    draw_drag_preview_overlay(ctx, self, drag, pointer_pos, workspace_rect, target);
                }
            }
            return;
        }

        self.dragging = None;
        if !drag.active {
            return;
        }

        match target {
            DropTarget::Dock { side, insert_at } => {
                self.dock_panel(drag.panel_id, side, insert_at);
            }
            DropTarget::Float => {
                let size = match self.state(drag.panel_id).placement {
                    PanelPlacement::Floating { size, .. } => size,
                    PanelPlacement::Docked { .. } => drag.panel_id.default_floating_size(),
                };
                let raw_pos = pointer_pos - drag.grab_offset;
                let clamped = clamp_floating_pos(raw_pos, size, workspace_rect);
                self.undock_panel(drag.panel_id, clamped);
            }
        }
    }
}

/// Menghitung target pelepasan (`Dock` kiri/kanan atas/bawah atau `Float`) dari posisi kursor.
fn compute_drop_target(
    layout: &WorkspaceLayout,
    dragging_id: PanelId,
    pointer: Pos2,
    workspace_rect: Rect,
) -> DropTarget {
    let left_zone_w = 115.0_f32;
    let right_zone_w = 140.0_f32;

    if pointer.x <= workspace_rect.min.x + left_zone_w {
        let existing = layout
            .docked_panels(DockSide::Left)
            .into_iter()
            .filter(|&p| p != dragging_id)
            .count();
        let insert_at = if existing == 0 || pointer.y < workspace_rect.center().y {
            0
        } else {
            existing
        };
        return DropTarget::Dock {
            side: DockSide::Left,
            insert_at,
        };
    }

    if pointer.x >= workspace_rect.max.x - right_zone_w {
        let existing = layout
            .docked_panels(DockSide::Right)
            .into_iter()
            .filter(|&p| p != dragging_id)
            .count();
        let insert_at = if existing == 0 || pointer.y < workspace_rect.center().y {
            0
        } else {
            existing
        };
        return DropTarget::Dock {
            side: DockSide::Right,
            insert_at,
        };
    }

    DropTarget::Float
}

/// Menggambar sorotan zona dock Amber/Emas atau bayangan kotak melayang di lapisan Foreground.
fn draw_drag_preview_overlay(
    ctx: &egui::Context,
    layout: &WorkspaceLayout,
    drag: DraggingPanel,
    pointer: Pos2,
    workspace_rect: Rect,
    target: DropTarget,
) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("workspace_drag_overlay"),
    ));

    match target {
        DropTarget::Dock { side, insert_at } => {
            let other_count = layout
                .docked_panels(side)
                .into_iter()
                .filter(|&p| p != drag.panel_id)
                .count();
            let zone_w = if drag.panel_id == PanelId::Toolbox && other_count == 0 {
                layout.toolbox_dock_width().max(76.0)
            } else {
                250.0
            };

            let (min_x, max_x) = match side {
                DockSide::Left => (workspace_rect.min.x + 6.0, workspace_rect.min.x + zone_w),
                DockSide::Right => (workspace_rect.max.x - zone_w, workspace_rect.max.x - 6.0),
            };
            let (min_y, max_y, pos_label) = if other_count == 0 {
                (workspace_rect.min.y + 6.0, workspace_rect.max.y - 6.0, "")
            } else if insert_at == 0 {
                (
                    workspace_rect.min.y + 6.0,
                    workspace_rect.center().y - 3.0,
                    " (Atas)",
                )
            } else {
                (
                    workspace_rect.center().y + 3.0,
                    workspace_rect.max.y - 6.0,
                    " (Bawah)",
                )
            };

            let zone_rect = Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y));
            let zone_fill = if theme::is_light_theme() {
                Color32::from_rgba_unmultiplied(46, 114, 214, 32)
            } else {
                Color32::from_rgba_unmultiplied(74, 138, 224, 38)
            };
            painter.rect_filled(zone_rect, f32::from(theme::CARD_RADIUS), zone_fill);
            painter.rect_stroke(
                zone_rect,
                f32::from(theme::CARD_RADIUS),
                Stroke::new(1.5, theme::accent_amber()),
                egui::StrokeKind::Inside,
            );
            let side_text = match side {
                DockSide::Left => "Kiri",
                DockSide::Right => "Kanan",
            };
            painter.text(
                zone_rect.center(),
                Align2::CENTER_CENTER,
                format!(
                    "Tempel {}\nke {side_text}{pos_label}",
                    drag.panel_id.title()
                ),
                FontId::proportional(12.0),
                theme::text_primary(),
            );
        }
        DropTarget::Float => {
            let size = match layout.state(drag.panel_id).placement {
                PanelPlacement::Floating { size, .. } => size,
                PanelPlacement::Docked { .. } => drag.panel_id.default_floating_size(),
            };
            let ghost_pos = clamp_floating_pos(pointer - drag.grab_offset, size, workspace_rect);
            let ghost_rect = Rect::from_min_size(ghost_pos, size);
            let ghost_fill = {
                let c = theme::bg_card();
                Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 215)
            };
            painter.rect_filled(ghost_rect, f32::from(theme::CARD_RADIUS), ghost_fill);
            painter.rect_stroke(
                ghost_rect,
                f32::from(theme::CARD_RADIUS),
                Stroke::new(1.5, theme::accent_amber()),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(ghost_rect.center().x, ghost_rect.min.y + 18.0),
                Align2::CENTER_CENTER,
                format!("{} (Melayang)", drag.panel_id.header_caps()),
                FontId::proportional(11.0),
                theme::accent_amber(),
            );
        }
    }
}

/// Menjaga posisi kotak melayang agar selalu tetap terlihat dan mudah dijangkau di dalam jendela.
#[must_use]
pub fn clamp_floating_pos(pos: Pos2, size: Vec2, bounds: Rect) -> Pos2 {
    let max_x = (bounds.max.x - size.x.min(bounds.width())).max(bounds.min.x);
    let max_y = (bounds.max.y - 40.0).max(bounds.min.y);
    Pos2::new(
        pos.x.clamp(bounds.min.x, max_x),
        pos.y.clamp(bounds.min.y, max_y),
    )
}

/// Merender header seragam untuk setiap kartu panel Obsidian (titik geser vektor presisi,
/// judul kapital bersih ala PaintFE/Photoshop, tombol Dock/Undock, lipat/buka, tutup).
#[allow(clippy::too_many_arguments)]
pub fn show_panel_header(
    ui: &mut egui::Ui,
    panel_id: PanelId,
    title_override: Option<&str>,
    is_floating: bool,
    collapsed: bool,
    compact_toolbox: bool,
    panel_origin: Pos2,
    layout: &mut WorkspaceLayout,
) -> PanelHeaderAction {
    let mut action = PanelHeaderAction::None;

    let hdr_r = if is_floating { theme::CARD_RADIUS } else { 0 };
    let narrow_floating_toolbox = is_floating && panel_id == PanelId::Toolbox;
    let margin_x = if compact_toolbox || narrow_floating_toolbox {
        4
    } else {
        8
    };
    egui::Frame::NONE
        .fill(theme::bg_card_header())
        .corner_radius(CornerRadius {
            nw: hdr_r,
            ne: hdr_r,
            sw: if collapsed { hdr_r } else { 0 },
            se: if collapsed { hdr_r } else { 0 },
        })
        .inner_margin(egui::Margin::symmetric(margin_x, 5))
        .show(ui, |ui| {
            let hdr_w = ui.available_width();
            ui.set_min_width(hdr_w);
            ui.set_max_width(hdr_w);

            let very_narrow_floating_tb = narrow_floating_toolbox && hdr_w < 84.0;
            if (compact_toolbox && !layout.toolbar_two_columns) || very_narrow_floating_tb {
                // Header ringkas 2 baris untuk Kotak Alat 1-kolom atau melayang sangat sempit
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let grip_resp = theme::draw_grip_dots(
                        ui,
                        true,
                        "Seret untuk melepas (Undock) atau memindah Kotak Alat ke Kiri/Kanan",
                    );
                    if grip_resp.drag_started_by(egui::PointerButton::Primary)
                        && let Some(ptr) = ui.ctx().pointer_interact_pos()
                    {
                        layout.begin_drag(panel_id, ptr, panel_origin);
                    }

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if !very_narrow_floating_tb
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(icons::CARET_DOUBLE_RIGHT)
                                            .size(13.0)
                                            .color(theme::text_secondary()),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::splat(17.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Ubah Kotak Alat ke 2 kolom")
                                .clicked()
                        {
                            layout.toolbar_two_columns = true;
                        }
                        let dock_icon = if is_floating {
                            icons::SIDEBAR_SIMPLE
                        } else {
                            icons::ARROW_SQUARE_OUT
                        };
                        let dock_tip = if is_floating {
                            tr("panel.header.dock_tip")
                        } else {
                            tr("panel.header.undock_tip")
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(dock_icon)
                                        .size(13.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(17.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(dock_tip)
                            .clicked()
                        {
                            action = PanelHeaderAction::ToggleDock;
                        }
                        if very_narrow_floating_tb
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(icons::X)
                                            .size(13.0)
                                            .color(theme::text_secondary()),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::splat(17.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(tr("panel.header.close_tip"))
                                .clicked()
                        {
                            action = PanelHeaderAction::Close;
                        }
                    });
                });
                return;
            }

            let hide_title =
                (compact_toolbox && !is_floating) || (narrow_floating_toolbox && hdr_w < 155.0);
            let btn_sz = if compact_toolbox || (narrow_floating_toolbox && hdr_w < 120.0) {
                19.0
            } else {
                21.0
            };

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = if hide_title { 3.0 } else { 5.0 };

                // Titik geser vektor 6-titik presisi
                let grip_resp = theme::draw_grip_dots(
                    ui,
                    false,
                    "Seret untuk melepas (Undock), menukar urutan, atau memindah ke Kiri/Kanan",
                );

                // Sembunyikan teks "TOOLS" saat Toolbox sedang ringkas agar tombol header tidak bertumpuk;
                // tampilkan lagi saat dilepas dengan lebar cukup atau di kolom lebar.
                let title_dragged = if hide_title {
                    false
                } else {
                    let default_title = panel_id.header_caps();
                    let title_text = title_override.unwrap_or(&default_title);
                    let title_resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(title_text)
                                    .size(11.0)
                                    .strong()
                                    .color(theme::text_secondary()),
                            )
                            .truncate()
                            .sense(Sense::click_and_drag()),
                        )
                        .on_hover_cursor(CursorIcon::Grab)
                        .on_hover_text("Seret header ini untuk memindah, Dock, atau Undock kotak");
                    title_resp.drag_started_by(egui::PointerButton::Primary)
                };

                if (grip_resp.drag_started_by(egui::PointerButton::Primary) || title_dragged)
                    && let Some(ptr) = ui.ctx().pointer_interact_pos()
                {
                    layout.begin_drag(panel_id, ptr, panel_origin);
                }

                // Kontrol di kanan header: [× Tutup] [» Lipat ke Rail] [↗ Undock/Dock]
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = if hide_title { 2.0 } else { 3.0 };

                    // Tombol Tutup (×) tersedia di semua panel (baik Docked maupun Floating) kecuali Toolbox kompak
                    if !compact_toolbox
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new(icons::X)
                                        .size(14.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(btn_sz)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tr("panel.header.close_tip"))
                            .clicked()
                    {
                        action = PanelHeaderAction::Close;
                    }

                    // Tombol Lipat ke Rail (» untuk Dock Kanan, « untuk Dock Kiri, ▲/▼ untuk Floating)
                    if !compact_toolbox {
                        let is_docked_right = !is_floating
                            && matches!(
                                layout.state(panel_id).placement,
                                PanelPlacement::Docked {
                                    side: DockSide::Right,
                                    ..
                                }
                            );
                        let collapse_icon = if is_docked_right {
                            icons::CARET_DOUBLE_RIGHT
                        } else if collapsed {
                            icons::CARET_DOWN
                        } else {
                            icons::CARET_UP
                        };
                        let collapse_tip = if is_docked_right {
                            tr("panel.header.collapse_rail_tip")
                        } else if collapsed {
                            tr("panel.header.expand_tip")
                        } else {
                            tr("panel.header.collapse_tip")
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(collapse_icon)
                                        .size(14.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(btn_sz)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(collapse_tip)
                            .clicked()
                        {
                            action = PanelHeaderAction::ToggleCollapse;
                        }
                    }

                    let dock_icon = if is_floating {
                        icons::SIDEBAR_SIMPLE
                    } else {
                        icons::ARROW_SQUARE_OUT
                    };
                    let dock_tip = if is_floating {
                        tr("panel.header.dock_tip")
                    } else {
                        tr("panel.header.undock_tip")
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(dock_icon)
                                    .size(14.0)
                                    .color(theme::text_secondary()),
                            )
                            .frame(false)
                            .min_size(Vec2::splat(btn_sz)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(dock_tip)
                        .clicked()
                    {
                        action = PanelHeaderAction::ToggleDock;
                    }

                    if panel_id == PanelId::Toolbox {
                        let col_icon = if layout.toolbar_two_columns {
                            icons::CARET_DOUBLE_LEFT
                        } else {
                            icons::CARET_DOUBLE_RIGHT
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(col_icon)
                                        .size(14.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(btn_sz)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if layout.toolbar_two_columns {
                                "Ubah Kotak Alat ke 1 kolom"
                            } else {
                                "Ubah Kotak Alat ke 2 kolom"
                            })
                            .clicked()
                        {
                            layout.toolbar_two_columns = !layout.toolbar_two_columns;
                        }
                    }
                });
            });
        });

    action
}

/// Merender **Rail Docker Vertikal** tipis (`28 px`) di tepi paling kanan jendela (gaya studio profesional).
/// Menampilkan tab vertikal (ikon + label miring 90°) untuk tiap panel yang terpasang di kanan,
/// plus tombol **`•••`** untuk membuka/menutup panel docker apa saja dengan 1 klik.
pub fn show_right_docker_rail(ui: &mut egui::Ui, layout: &mut WorkspaceLayout) {
    let rail_panels = layout.docked_panels(DockSide::Right);
    let rail_w = ui.available_width();
    let total_h = ui.available_height();
    let dots_footer_h = 34.0;
    let tabs_scroll_h = (total_h - dots_footer_h).max(40.0);

    ui.spacing_mut().item_spacing.y = 0.0;

    // Area daftar tab vertikal yang dapat di-scroll dengan roda mouse sebanyak apa pun panel dockernya
    ui.allocate_ui_with_layout(
        Vec2::new(rail_w, tabs_scroll_h),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("right_docker_rail_tabs_scroll")
                .max_height(tabs_scroll_h)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add_space(4.0);

                        for pid in rail_panels {
                            let is_expanded = !layout.state(pid).collapsed;
                            let label = pid.rail_label();
                            let font_id = FontId::proportional(10.5);

                            let text_w = ui.fonts_mut(|f| {
                                f.layout_no_wrap(label.clone(), font_id.clone(), Color32::WHITE)
                                    .size()
                                    .x
                            });
                            let tab_h = (text_w + 34.0).clamp(62.0, 122.0);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(rail_w, tab_h), Sense::click());
                            let hovered = resp.hovered();

                            let bg = if is_expanded {
                                theme::accent_amber_fill()
                            } else if hovered {
                                theme::bg_control_hover()
                            } else {
                                Color32::TRANSPARENT
                            };
                            let fg = if is_expanded {
                                theme::accent_amber()
                            } else if hovered {
                                theme::text_primary()
                            } else {
                                theme::text_secondary()
                            };

                            let p = ui.painter();
                            if bg != Color32::TRANSPARENT {
                                p.rect_filled(rect.shrink2(Vec2::new(1.5, 0.0)), 4.0, bg);
                            }
                            if is_expanded {
                                p.rect_filled(
                                    Rect::from_min_max(
                                        Pos2::new(rect.max.x - 2.5, rect.min.y + 4.0),
                                        Pos2::new(rect.max.x, rect.max.y - 4.0),
                                    ),
                                    1.0,
                                    theme::accent_amber(),
                                );
                            }

                            p.text(
                                Pos2::new(rect.center().x, rect.min.y + 13.0),
                                Align2::CENTER_CENTER,
                                pid.icon(),
                                FontId::proportional(13.0),
                                fg,
                            );

                            let galley = ui.fonts_mut(|f| f.layout_no_wrap(label, font_id, fg));
                            let text_h = galley.size().y;
                            let text_pos =
                                Pos2::new(rect.center().x + text_h * 0.5, rect.min.y + 24.0);
                            let mut text_shape = egui::epaint::TextShape::new(text_pos, galley, fg);
                            text_shape.angle = std::f32::consts::FRAC_PI_2;
                            p.add(egui::Shape::Text(text_shape));

                            let tip = if is_expanded {
                                format!("{} — {}", pid.title(), tr("panel.rail.click_collapse"))
                            } else {
                                format!("{} — {}", pid.title(), tr("panel.rail.click_open"))
                            };
                            let resp = resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(tip);
                            if resp.clicked() {
                                layout.toggle_rail_docker(pid);
                            }
                        }
                    });
                });
        },
    );

    // Tombol ••• (Tambah / Kelola Docker) selalu tetap rapi di bagian bawah rail
    ui.allocate_ui_with_layout(
        Vec2::new(rail_w, dots_footer_h),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.add_space(4.0);
            let dots_btn = ui
                .add_sized(
                    Vec2::new(rail_w - 4.0, 26.0),
                    egui::Button::new(
                        RichText::new(icons::DOTS_THREE)
                            .size(16.0)
                            .color(theme::text_secondary()),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(5)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("panel.rail.more_tip"));

            egui::Popup::menu(&dots_btn).show(|ui| {
                ui.set_min_width(210.0);
                ui.label(
                    RichText::new(tr("panel.rail.menu_title"))
                        .size(10.5)
                        .strong()
                        .color(theme::text_muted()),
                );
                ui.separator();

                for pid in PanelId::RAIL_MANAGED {
                    let st = layout.state(pid);
                    let is_open = st.visible;
                    let check = if is_open { icons::CHECK } else { "  " };
                    let shortcut_hint = if pid == PanelId::Transformations {
                        "  (Alt+F7)"
                    } else {
                        ""
                    };
                    if ui
                        .button(format!(
                            "{check}  {}  {}{shortcut_hint}",
                            pid.icon(),
                            pid.title()
                        ))
                        .clicked()
                    {
                        if is_open {
                            layout.state_mut(pid).visible = false;
                        } else {
                            layout.open_and_focus_docker(pid);
                        }
                        ui.close();
                    }
                }

                ui.separator();
                let tb_open = layout.state(PanelId::Toolbox).visible;
                let tb_check = if tb_open { icons::CHECK } else { "  " };
                if ui
                    .button(format!(
                        "{tb_check}  {}  {}",
                        PanelId::Toolbox.icon(),
                        PanelId::Toolbox.title()
                    ))
                    .clicked()
                {
                    if tb_open {
                        layout.state_mut(PanelId::Toolbox).visible = false;
                    } else {
                        layout.open_and_focus_docker(PanelId::Toolbox);
                    }
                    ui.close();
                }

                ui.separator();
                if ui
                    .button(format!(
                        "{}  {}",
                        icons::ARROW_COUNTER_CLOCKWISE,
                        tr("menu.window.reset_layout")
                    ))
                    .clicked()
                {
                    layout.reset_default();
                    ui.close();
                }
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbox_in_right_rail_uses_compact_mode_when_expanded() {
        let mut layout = WorkspaceLayout::default();
        assert!(layout.is_expanded_toolbox_only(DockSide::Left));
        assert!(!layout.is_expanded_toolbox_only(DockSide::Right));

        // Pindahkan Toolbox ke Rail Docker Kanan (bersama Layers, Photos, Transform, AutoLayout)
        layout.dock_panel(PanelId::Toolbox, DockSide::Right, 0);

        assert!(layout.docked_panels(DockSide::Right).len() > 1);
        assert_eq!(
            layout.expanded_docked_panels(DockSide::Right),
            vec![PanelId::Toolbox]
        );
        assert!(layout.is_expanded_toolbox_only(DockSide::Right));
        assert!(!layout.is_expanded_toolbox_only(DockSide::Left));

        // Beralih ke LayerBox -> mode ringkas Tools mati agar panel kanan kembali lebar
        layout.toggle_rail_docker(PanelId::LayerBox);
        assert_eq!(
            layout.expanded_docked_panels(DockSide::Right),
            vec![PanelId::LayerBox]
        );
        assert!(!layout.is_expanded_toolbox_only(DockSide::Right));

        // Sembunyikan lalu buka ulang Toolbox lewat open_and_focus_docker -> langsung terbentang
        layout.state_mut(PanelId::Toolbox).visible = false;
        layout.open_and_focus_docker(PanelId::Toolbox);
        assert!(layout.state(PanelId::Toolbox).visible);
        assert!(!layout.state(PanelId::Toolbox).collapsed);
        assert!(layout.is_expanded_toolbox_only(DockSide::Right));
    }

    #[test]
    fn dock_sidebar_width_persists_and_clamps_across_restart() {
        let mut layout = WorkspaceLayout::default();
        assert_eq!(
            layout.left_dock_width,
            WorkspaceLayout::DEFAULT_LEFT_DOCK_WIDTH
        );
        assert_eq!(
            layout.right_dock_width,
            WorkspaceLayout::DEFAULT_RIGHT_DOCK_WIDTH
        );

        layout.left_dock_width = 218.4;
        layout.right_dock_width = 312.6;
        let saved = layout.to_saved();
        assert_eq!(saved.left_dock_width, Some(218));
        assert_eq!(saved.right_dock_width, Some(313));

        let restored = WorkspaceLayout::from_saved(&saved);
        assert_eq!(restored.left_dock_width, 218.0);
        assert_eq!(restored.right_dock_width, 313.0);

        // File JSON lama (tanpa lebar dock) tetap memakai lebar bawaan yang ringkas
        let legacy = SavedWorkspaceLayout {
            left_dock_width: None,
            right_dock_width: None,
            ..saved.clone()
        };
        let from_legacy = WorkspaceLayout::from_saved(&legacy);
        assert_eq!(
            from_legacy.left_dock_width,
            WorkspaceLayout::DEFAULT_LEFT_DOCK_WIDTH
        );
        assert_eq!(
            from_legacy.right_dock_width,
            WorkspaceLayout::DEFAULT_RIGHT_DOCK_WIDTH
        );

        // Nilai ekstrem dijepit aman ke rentang [DOCK_MIN_WIDTH, DOCK_MAX_WIDTH]
        let extreme = SavedWorkspaceLayout {
            left_dock_width: Some(50),
            right_dock_width: Some(999),
            ..saved
        };
        let clamped = WorkspaceLayout::from_saved(&extreme);
        assert_eq!(clamped.left_dock_width, WorkspaceLayout::DOCK_MIN_WIDTH);
        assert_eq!(clamped.right_dock_width, WorkspaceLayout::DOCK_MAX_WIDTH);
    }
}
