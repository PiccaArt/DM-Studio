//! Definisi terpusat seluruh pintasan keyboard (gaya Photoshop).
//! Semua menu, tooltip, dan deteksi tombol mengacu ke file ini.

use eframe::egui::{self, Event, Key, Modifiers};

/// Daftar seluruh aksi pintasan keyboard di aplikasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    // Dokumen / File / Tab
    NewDocument,
    ImportPhotos,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    CloseTab,
    NextTab,
    PrevTab,
    ExportPdf,
    Print,

    // Riwayat & Clipboard & Seleksi
    Undo,
    Redo,
    SelectAll,
    DeselectAll,
    Copy,
    Cut,
    Paste,
    DuplicateLayer,

    // Transformasi & Layer
    FreeTransform,
    RotateCw90,
    RotateCcw90,
    FlipHorizontal,
    FlipVertical,
    AutoLayout,
    AddPlaceholder,
    AddPolaroid,
    ToggleCutMarks,
    NudgeLeft { large: bool },
    NudgeRight { large: bool },
    NudgeUp { large: bool },
    NudgeDown { large: bool },
    DeleteLayer,

    // Alat (Toolbar)
    ToolMove,
    ToolHand,
    ToolCrop,
    ToolBrightness,
    ToolText,
    ToolZoom,
    SwapCropOrientation,

    // Navigasi Kanvas / Zoom / Ruang Kerja / Pencarian
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomActual,
    ResetWorkspace,
    GlobalSearch,
    ToggleTheme,
    ToggleFullscreen,
    ToggleTransformations,
    CycleDisplayUnit,
    ToggleRulers,
    ToggleGuides,
    ToggleLockGuides,
    NewGuide,

    // Konfirmasi / Batal
    Confirm,
    Cancel,
}

impl ShortcutAction {
    /// Teks pintasan yang ditampilkan di menu dan tooltip.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NewDocument => "Ctrl+N",
            Self::ImportPhotos => "Ctrl+I",
            Self::OpenProject => "Ctrl+O",
            Self::SaveProject => "Ctrl+S",
            Self::SaveProjectAs => "Ctrl+Shift+S",
            Self::CloseTab => "Ctrl+W",
            Self::NextTab => "Ctrl+Tab",
            Self::PrevTab => "Ctrl+Shift+Tab",
            Self::ExportPdf => "Ctrl+Shift+E",
            Self::Print => "Ctrl+P",
            Self::Undo => "Ctrl+Z",
            Self::Redo => "Ctrl+Shift+Z / Ctrl+Y",
            Self::SelectAll => "Ctrl+A",
            Self::DeselectAll => "Ctrl+D",
            Self::Copy => "Ctrl+C",
            Self::Cut => "Ctrl+X",
            Self::Paste => "Ctrl+V",
            Self::DuplicateLayer => "Ctrl+J",
            Self::FreeTransform => "Ctrl+T",
            Self::RotateCw90 => "Ctrl+]",
            Self::RotateCcw90 => "Ctrl+[",
            Self::FlipHorizontal => "Alt+H",
            Self::FlipVertical => "Alt+V",
            Self::AutoLayout => "Ctrl+L",
            Self::AddPlaceholder => "Ctrl+Shift+P",
            Self::AddPolaroid => "Ctrl+Shift+O",
            Self::ToggleCutMarks => "Ctrl+Shift+G",
            Self::NudgeLeft { large: false }
            | Self::NudgeRight { large: false }
            | Self::NudgeUp { large: false }
            | Self::NudgeDown { large: false } => "Panah",
            Self::NudgeLeft { large: true }
            | Self::NudgeRight { large: true }
            | Self::NudgeUp { large: true }
            | Self::NudgeDown { large: true } => "Shift+Panah",
            Self::DeleteLayer => "Delete",
            Self::ToolMove => "V",
            Self::ToolHand => "H",
            Self::ToolCrop => "C",
            Self::ToolBrightness => "B",
            Self::ToolText => "T",
            Self::ToolZoom => "Z",
            Self::SwapCropOrientation => "X",
            Self::ZoomIn => "Ctrl++",
            Self::ZoomOut => "Ctrl+-",
            Self::ZoomFit => "Ctrl+0",
            Self::ZoomActual => "Ctrl+1",
            Self::ResetWorkspace => "Ctrl+Shift+0",
            Self::GlobalSearch => "Ctrl+K",
            Self::ToggleTheme => "Ctrl+Shift+L",
            Self::ToggleFullscreen => "F11",
            Self::ToggleTransformations => "Alt+F7",
            Self::CycleDisplayUnit => "Ctrl+Shift+U",
            Self::ToggleRulers => "Ctrl+R",
            Self::ToggleGuides => "Ctrl+;",
            Self::ToggleLockGuides => "Ctrl+Alt+;",
            Self::NewGuide => "Ctrl+Alt+G",
            Self::Confirm => "Enter",
            Self::Cancel => "Esc",
        }
    }
}

/// Label pintasan untuk geser kanvas sementara sesuai bahasa aktif.
#[must_use]
pub fn temp_pan_shortcut_label() -> String {
    crate::core::i18n::tr("shortcut.hold_space")
}

/// Pelacak keadaan tombol untuk memastikan `Ctrl+V` tetap terdeteksi
/// meskipun clipboard berisi daftar file dari Windows File Explorer (`CF_HDROP`)
/// atau kosong (kasus yang ditelan oleh `egui-winit` saat `Key::V` ditekan).
#[derive(Debug, Default)]
pub struct ShortcutTracker {
    plain_v_pressed: bool,
    paste_event_seen: bool,
    last_command_time: Option<f64>,
}

impl ShortcutTracker {
    /// Mendeteksi aksi pintasan keyboard pada frame saat ini.
    /// - Jika `modal_open` bernilai `true`, pintasan kanvas/menu tidak diproses.
    /// - Jika pengguna sedang mengetik di kotak teks (`ctx.egui_wants_keyboard_input()`),
    ///   tombol satu huruf dan pintasan penyuntingan teks (`Ctrl+C/X/V/Z/Y`) tidak dibajak.
    #[must_use]
    pub fn detect_actions(&mut self, ctx: &egui::Context, modal_open: bool) -> Vec<ShortcutAction> {
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| i.modifiers.command) {
            self.last_command_time = Some(now);
        }

        if modal_open {
            self.plain_v_pressed = false;
            self.paste_event_seen = false;
            return Vec::new();
        }

        let typing_text = ctx.egui_wants_keyboard_input();
        let mut actions = Vec::new();

        ctx.input_mut(|input| {
            // --- Pintasan dengan Ctrl+Shift (diperiksa sebelum Ctrl saja) ---
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S) {
                actions.push(ShortcutAction::SaveProjectAs);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::E) {
                actions.push(ShortcutAction::ExportPdf);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z) {
                actions.push(ShortcutAction::Redo);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::G) {
                actions.push(ShortcutAction::ToggleCutMarks);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::P) {
                actions.push(ShortcutAction::AddPlaceholder);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::O) {
                actions.push(ShortcutAction::AddPolaroid);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Tab) {
                actions.push(ShortcutAction::PrevTab);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Num0) {
                actions.push(ShortcutAction::ResetWorkspace);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::L) {
                actions.push(ShortcutAction::ToggleTheme);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::U) {
                actions.push(ShortcutAction::CycleDisplayUnit);
            }

            // --- Pintasan file & tab dengan Ctrl ---
            if input.consume_key(Modifiers::COMMAND, Key::N) {
                actions.push(ShortcutAction::NewDocument);
            }
            if input.consume_key(Modifiers::COMMAND, Key::I) {
                actions.push(ShortcutAction::ImportPhotos);
            }
            if input.consume_key(Modifiers::COMMAND, Key::O) {
                actions.push(ShortcutAction::OpenProject);
            }
            if input.consume_key(Modifiers::COMMAND, Key::S) {
                actions.push(ShortcutAction::SaveProject);
            }
            if input.consume_key(Modifiers::COMMAND, Key::W) {
                actions.push(ShortcutAction::CloseTab);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Tab) {
                actions.push(ShortcutAction::NextTab);
            }
            if input.consume_key(Modifiers::COMMAND, Key::P) {
                actions.push(ShortcutAction::Print);
            }
            if input.consume_key(Modifiers::COMMAND, Key::K) {
                actions.push(ShortcutAction::GlobalSearch);
            }
            if input.consume_key(Modifiers::COMMAND, Key::R) {
                actions.push(ShortcutAction::ToggleRulers);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::ALT), Key::Semicolon) {
                actions.push(ShortcutAction::ToggleLockGuides);
            }
            if input.consume_key(Modifiers::COMMAND.plus(Modifiers::ALT), Key::G) {
                actions.push(ShortcutAction::NewGuide);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Semicolon) {
                actions.push(ShortcutAction::ToggleGuides);
            }
            if input.consume_key(Modifiers::NONE, Key::F11) {
                actions.push(ShortcutAction::ToggleFullscreen);
            }

            // --- Zoom dengan Ctrl ---
            if input.consume_key(Modifiers::COMMAND, Key::Plus)
                || input.consume_key(Modifiers::COMMAND, Key::Equals)
                || input.consume_key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Equals)
            {
                actions.push(ShortcutAction::ZoomIn);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Minus) {
                actions.push(ShortcutAction::ZoomOut);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Num0) {
                actions.push(ShortcutAction::ZoomFit);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Num1) {
                actions.push(ShortcutAction::ZoomActual);
            }

            // Saat sedang mengetik di kotak teks, jangan bajak Ctrl+C/X/V/Z/Y atau tombol satu huruf.
            if typing_text {
                self.plain_v_pressed = false;
                self.paste_event_seen = false;
                return;
            }

            // --- Deteksi Ctrl+C / Ctrl+X / Ctrl+V lewat Event egui & fallback CF_HDROP ---
            let mut copy_triggered = false;
            let mut cut_triggered = false;
            let mut paste_triggered = false;
            let mut v_released = false;
            let mut v_pressed_plain = false;

            for event in &input.events {
                match event {
                    Event::Copy => copy_triggered = true,
                    Event::Cut => cut_triggered = true,
                    Event::Paste(_) | Event::PasteImage(_) => {
                        paste_triggered = true;
                        self.paste_event_seen = true;
                    }
                    Event::Key {
                        key: Key::V,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        if modifiers.command_only() {
                            paste_triggered = true;
                            self.paste_event_seen = true;
                        } else if !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd {
                            v_pressed_plain = true;
                        }
                    }
                    Event::Key {
                        key: Key::V,
                        pressed: false,
                        ..
                    } => {
                        v_released = true;
                    }
                    _ => {}
                }
            }

            if v_pressed_plain {
                self.plain_v_pressed = true;
            }

            // Jika Key::V dilepas tanpa pernah menerima Key::V pressed biasa maupun Event::Paste,
            // berarti Ctrl+V ditelan oleh egui-winit (misal file dari File Explorer / clipboard kosong).
            if v_released {
                let command_recently_held = input.modifiers.command
                    || self.last_command_time.is_some_and(|t| (now - t) <= 1.5);
                if !self.plain_v_pressed && !self.paste_event_seen && command_recently_held {
                    paste_triggered = true;
                }
                self.plain_v_pressed = false;
                self.paste_event_seen = false;
            }

            // Fallback konsumsi langsung jika platform meneruskan Key::C/X/V biasa.
            if input.consume_key(Modifiers::COMMAND, Key::C) {
                copy_triggered = true;
            }
            if input.consume_key(Modifiers::COMMAND, Key::X) {
                cut_triggered = true;
            }
            if input.consume_key(Modifiers::COMMAND, Key::V) {
                paste_triggered = true;
            }

            if copy_triggered {
                actions.push(ShortcutAction::Copy);
            }
            if cut_triggered {
                actions.push(ShortcutAction::Cut);
            }
            if paste_triggered {
                actions.push(ShortcutAction::Paste);
            }

            if input.consume_key(Modifiers::COMMAND, Key::Z) {
                actions.push(ShortcutAction::Undo);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Y) {
                actions.push(ShortcutAction::Redo);
            }
            if input.consume_key(Modifiers::COMMAND, Key::A) {
                actions.push(ShortcutAction::SelectAll);
            }
            if input.consume_key(Modifiers::COMMAND, Key::D) {
                actions.push(ShortcutAction::DeselectAll);
            }
            if input.consume_key(Modifiers::COMMAND, Key::J) {
                actions.push(ShortcutAction::DuplicateLayer);
            }
            if input.consume_key(Modifiers::COMMAND, Key::T) {
                actions.push(ShortcutAction::FreeTransform);
            }
            if input.consume_key(Modifiers::COMMAND, Key::CloseBracket) {
                actions.push(ShortcutAction::RotateCw90);
            }
            if input.consume_key(Modifiers::COMMAND, Key::OpenBracket) {
                actions.push(ShortcutAction::RotateCcw90);
            }
            if input.consume_key(Modifiers::ALT, Key::H) {
                actions.push(ShortcutAction::FlipHorizontal);
            }
            if input.consume_key(Modifiers::ALT, Key::V) {
                actions.push(ShortcutAction::FlipVertical);
            }
            if input.consume_key(Modifiers::ALT, Key::F7) {
                actions.push(ShortcutAction::ToggleTransformations);
            }
            if input.consume_key(Modifiers::COMMAND, Key::L) {
                actions.push(ShortcutAction::AutoLayout);
            }

            // --- Tombol alat satu huruf ---
            if input.consume_key(Modifiers::NONE, Key::V) {
                actions.push(ShortcutAction::ToolMove);
            }
            if input.consume_key(Modifiers::NONE, Key::H) {
                actions.push(ShortcutAction::ToolHand);
            }
            if input.consume_key(Modifiers::NONE, Key::C) {
                actions.push(ShortcutAction::ToolCrop);
            }
            if input.consume_key(Modifiers::NONE, Key::B) {
                actions.push(ShortcutAction::ToolBrightness);
            }
            if input.consume_key(Modifiers::NONE, Key::T) {
                actions.push(ShortcutAction::ToolText);
            }
            if input.consume_key(Modifiers::NONE, Key::Z) {
                actions.push(ShortcutAction::ToolZoom);
            }
            if input.consume_key(Modifiers::NONE, Key::X) {
                actions.push(ShortcutAction::SwapCropOrientation);
            }

            // --- Geser layer (Panah 1 mm / Shift+Panah 10 mm) ---
            if input.consume_key(Modifiers::SHIFT, Key::ArrowLeft) {
                actions.push(ShortcutAction::NudgeLeft { large: true });
            } else if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                actions.push(ShortcutAction::NudgeLeft { large: false });
            }
            if input.consume_key(Modifiers::SHIFT, Key::ArrowRight) {
                actions.push(ShortcutAction::NudgeRight { large: true });
            } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                actions.push(ShortcutAction::NudgeRight { large: false });
            }
            if input.consume_key(Modifiers::SHIFT, Key::ArrowUp) {
                actions.push(ShortcutAction::NudgeUp { large: true });
            } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                actions.push(ShortcutAction::NudgeUp { large: false });
            }
            if input.consume_key(Modifiers::SHIFT, Key::ArrowDown) {
                actions.push(ShortcutAction::NudgeDown { large: true });
            } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                actions.push(ShortcutAction::NudgeDown { large: false });
            }

            // --- Hapus layer & Konfirmasi / Batal ---
            if input.consume_key(Modifiers::NONE, Key::Delete) {
                actions.push(ShortcutAction::DeleteLayer);
            }
            if input.consume_key(Modifiers::NONE, Key::Enter) {
                actions.push(ShortcutAction::Confirm);
            }
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                actions.push(ShortcutAction::Cancel);
            }
        });

        actions
    }
}

/// Mengecek apakah tombol Spasi sedang ditahan untuk menggeser kanvas sementara.
/// Tidak aktif jika pengguna sedang mengetik teks atau ada dialog modal terbuka.
#[must_use]
pub fn is_space_pan_held(ctx: &egui::Context, modal_open: bool) -> bool {
    if modal_open || ctx.egui_wants_keyboard_input() {
        return false;
    }
    ctx.input(|input| input.key_down(Key::Space) && !input.modifiers.ctrl && !input.modifiers.alt)
}

/// Memeriksa tombol Enter / Esc saat dialog modal terbuka.
#[must_use]
pub fn detect_modal_action(ctx: &egui::Context) -> Option<ShortcutAction> {
    ctx.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::Escape) {
            return Some(ShortcutAction::Cancel);
        }
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            return Some(ShortcutAction::Confirm);
        }
        None
    })
}
