//! DM Studio — Aplikasi desktop Windows untuk menata dan mencetak foto.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui;

use crate::core::file_assoc::register_dmps_file_association;
use crate::ui::app::DmStudioApp;

/// Byte PNG logo aplikasi yang ditanam langsung ke biner untuk ikon jendela & layar awal.
pub(crate) const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/logo icon.png");

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_LOGO_PNG).ok()?;
    let resized = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

fn main() -> ExitCode {
    // Daftarkan asosiasi ekstensi `.dmps` + ikon aplikasi di Windows (HKCU, tanpa butuh Admin).
    let _ = register_dmps_file_association();

    // Ambil argumen file jika aplikasi dibuka dengan klik ganda file `.dmps` di Windows Explorer.
    let startup_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DM Studio — Editor Cetak Foto")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([860.0, 560.0])
        .with_maximized(true);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    match eframe::run_native(
        "DM Studio — Editor Cetak Foto",
        options,
        Box::new(move |cc| Ok(Box::new(DmStudioApp::new(cc, startup_paths)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Gagal menjalankan DM Studio: {err}");
            ExitCode::FAILURE
        }
    }
}
