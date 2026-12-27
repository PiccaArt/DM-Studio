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
use crate::ui::theme;

/// Identitas kotak panel modular yang dapat di-dock, di-undock, atau disembunyikan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelId {
    Toolbox,
    ColorHistogram,
    DocumentBox,
    LayerBox,
}

impl PanelId {
    pub const ALL: [Self; 4] = [
        Self::Toolbox,
        Self::ColorHistogram,
        Self::DocumentBox,
        Self::LayerBox,
    ];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Toolbox => 0,
            Self::ColorHistogram => 1,
            Self::DocumentBox => 2,
            Self::LayerBox => 3,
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
            Self::DocumentBox => tr("panel.document"),
            Self::LayerBox => tr("panel.layers"),
        }
    }

    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Toolbox => icons::WRENCH,
            Self::ColorHistogram => icons::PALETTE,
            Self::DocumentBox => icons::SLIDERS_HORIZONTAL,
            Self::LayerBox => icons::STACK,
        }
    }

    #[must_use]
    pub const fn default_floating_size(self) -> Vec2 {
        match self {
            Self::Toolbox => Vec2::new(114.0, 420.0),
            Self::ColorHistogram => Vec2::new(290.0, 240.0),
            Self::DocumentBox => Vec2::new(280.0, 230.0),
            Self::LayerBox => Vec2::new(280.0, 390.0),
        }
    }

    #[must_use]
    pub const fn min_floating_size(self) -> Vec2 {
        match self {
            Self::Toolbox => Vec2::new(56.0, 180.0),
            Self::ColorHistogram => Vec2::new(235.0, 200.0),
            Self::DocumentBox => Vec2::new(230.0, 160.0),
            Self::LayerBox => Vec2::new(235.0, 210.0),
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

/// Pengelola tata letak seluruh kotak panel modular di DM Studio.
#[derive(Debug, Clone)]
pub struct WorkspaceLayout {
    pub panels: [PanelState; 4],
    /// Mode tampilan Kotak Alat (bawaan: 2 kolom rapi seperti referensi `TOOLS`, bisa ubah ke 1 kolom).
    pub toolbar_two_columns: bool,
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
                // 1: ColorHistogram -> Dock Kanan (Atas, bawaan studio profesional)
                PanelState {
                    visible: true,
                    collapsed: false,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 0,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 2: DocumentBox -> Opsional (tersembunyi bawaan, bisa diaktifkan lewat menu Jendela)
                PanelState {
                    visible: false,
                    collapsed: false,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 1,
                    },
                    last_dock_side: DockSide::Right,
                },
                // 3: LayerBox -> Dock Kanan (Bawah)
                PanelState {
                    visible: true,
                    collapsed: false,
                    placement: PanelPlacement::Docked {
                        side: DockSide::Right,
                        order: 2,
                    },
                    last_dock_side: DockSide::Right,
                },
            ],
            toolbar_two_columns: true,
            dragging: None,
            floating_z_order: vec![
                PanelId::Toolbox,
                PanelId::ColorHistogram,
                PanelId::DocumentBox,
                PanelId::LayerBox,
            ],
        }
    }
}

impl WorkspaceLayout {
    /// Mengembalikan seluruh panel ke tata letak bawaan.
    pub fn reset_default(&mut self) {
        *self = Self::default();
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
                    PanelId::DocumentBox => Vec2::new(60.0, -60.0),
                    PanelId::LayerBox => Vec2::new(100.0, 20.0),
                };
                let pos = clamp_floating_pos(center + offset, size, screen_rect);
                self.state_mut(id).last_dock_side = side;
                self.undock_panel(id, pos);
            }
            PanelPlacement::Floating { .. } => {
                let target_side = self.state(id).last_dock_side;
                let insert_at = match id {
                    PanelId::ColorHistogram => 0,
                    PanelId::DocumentBox => 1,
                    _ => 99,
                };
                self.dock_panel(id, target_side, insert_at);
            }
        }
    }

    /// Menentukan apakah sisi dock ini hanya berisi Kotak Alat (agar tampil ramping).
    #[must_use]
    pub fn is_toolbox_only_side(&self, side: DockSide) -> bool {
        let list = self.docked_panels(side);
        list.len() == 1 && list[0] == PanelId::Toolbox
    }

    /// Lebar ideal sisi dock jika hanya berisi Kotak Alat (1 kolom atau 2 kolom rapi).
    #[must_use]
    pub fn toolbox_dock_width(&self) -> f32 {
        if self.toolbar_two_columns {
            114.0
        } else {
            58.0
        }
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
            painter.rect_filled(
                zone_rect,
                f32::from(theme::CARD_RADIUS),
                Color32::from_rgba_unmultiplied(229, 164, 59, 44),
            );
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
            painter.rect_filled(
                ghost_rect,
                f32::from(theme::CARD_RADIUS),
                Color32::from_rgba_unmultiplied(22, 24, 29, 200),
            );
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

    egui::Frame::NONE
        .fill(theme::bg_card_header())
        .corner_radius(CornerRadius {
            nw: theme::CARD_RADIUS,
            ne: theme::CARD_RADIUS,
            sw: if collapsed { theme::CARD_RADIUS } else { 0 },
            se: if collapsed { theme::CARD_RADIUS } else { 0 },
        })
        .inner_margin(egui::Margin::symmetric(
            if compact_toolbox { 5 } else { 8 },
            6,
        ))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            if compact_toolbox && !layout.toolbar_two_columns {
                // Header ringkas untuk Kotak Alat 1-kolom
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
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(icons::CARET_DOUBLE_RIGHT)
                                        .size(11.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(16.0)),
                            )
                            .on_hover_text("Ubah Kotak Alat ke 2 kolom")
                            .clicked()
                        {
                            layout.toolbar_two_columns = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(icons::ARROW_SQUARE_OUT)
                                        .size(11.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(16.0)),
                            )
                            .on_hover_text("Lepas Kotak Alat jadi melayang (Undock)")
                            .clicked()
                        {
                            action = PanelHeaderAction::ToggleDock;
                        }
                    });
                });
                return;
            }

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                // Titik geser vektor 6-titik presisi
                let grip_resp = theme::draw_grip_dots(
                    ui,
                    false,
                    "Seret untuk melepas (Undock), menukar urutan, atau memindah ke Kiri/Kanan",
                );

                let default_title = panel_id.header_caps();
                let title_text = title_override.unwrap_or(&default_title);
                let title_resp = ui
                    .add(
                        egui::Label::new(
                            RichText::new(title_text)
                                .size(10.5)
                                .strong()
                                .color(theme::text_secondary()),
                        )
                        .truncate()
                        .sense(Sense::click_and_drag()),
                    )
                    .on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text("Seret header ini untuk memindah, Dock, atau Undock kotak");

                if (grip_resp.drag_started_by(egui::PointerButton::Primary)
                    || title_resp.drag_started_by(egui::PointerButton::Primary))
                    && let Some(ptr) = ui.ctx().pointer_interact_pos()
                {
                    layout.begin_drag(panel_id, ptr, panel_origin);
                }

                // Kontrol kecil di kanan header
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;

                    if is_floating
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×").size(13.0).color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(16.0)),
                            )
                            .on_hover_text("Sembunyikan panel ini (buka lagi lewat menu Tampilan)")
                            .clicked()
                    {
                        action = PanelHeaderAction::Close;
                    }

                    let dock_icon = if is_floating {
                        icons::SIDEBAR_SIMPLE
                    } else {
                        icons::ARROW_SQUARE_OUT
                    };
                    let dock_tip = if is_floating {
                        "Tempelkan kembali ke sisi Dock"
                    } else {
                        "Lepas menjadi kotak melayang (Undock)"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(dock_icon)
                                    .size(12.0)
                                    .color(theme::text_secondary()),
                            )
                            .frame(false)
                            .min_size(Vec2::splat(16.0)),
                        )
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
                                        .size(11.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(16.0)),
                            )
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

                    if !compact_toolbox {
                        let collapse_icon = if collapsed {
                            icons::CARET_DOWN
                        } else {
                            icons::CARET_UP
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(collapse_icon)
                                        .size(11.0)
                                        .color(theme::text_secondary()),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(16.0)),
                            )
                            .on_hover_text(if collapsed {
                                "Bentangkan kotak"
                            } else {
                                "Lipat kotak"
                            })
                            .clicked()
                        {
                            action = PanelHeaderAction::ToggleCollapse;
                        }
                    }
                });
            });
        });

    action
}
