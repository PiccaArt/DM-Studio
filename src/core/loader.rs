//! Pemuat gambar asinkron pada thread terpisah (memakai `rayon` untuk banyak file sekaligus).
//! Modul ini tidak boleh bergantung pada `egui`.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use rayon::prelude::*;

use crate::core::image_asset::{LoadedImageData, load_image_from_file, load_image_from_rgba_bytes};

/// Hasil satu batch pemuatan gambar dari thread latar belakang.
#[derive(Debug, Clone)]
pub struct LoadBatchResult {
    pub items: Vec<LoadedImageData>,
    pub errors: Vec<String>,
    /// Titik pusat penempatan (mm) jika berasal dari Drag & Drop; `None` = tengah kertas.
    pub anchor_center_mm: Option<(f64, f64)>,
}

/// Pengelola pemuatan gambar di thread terpisah agar antarmuka tetap responsif.
pub struct BackgroundImageLoader {
    tx: Sender<LoadBatchResult>,
    rx: Receiver<LoadBatchResult>,
    pending_jobs: usize,
}

impl Default for BackgroundImageLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundImageLoader {
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            pending_jobs: 0,
        }
    }

    /// Jumlah tugas latar belakang yang sedang berjalan.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending_jobs
    }

    /// Memuat satu atau beberapa file gambar secara paralel di thread terpisah.
    pub fn spawn_load_files(
        &mut self,
        paths: Vec<PathBuf>,
        anchor_center_mm: Option<(f64, f64)>,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        if paths.is_empty() {
            return;
        }
        self.pending_jobs += 1;
        let tx = self.tx.clone();

        thread::spawn(move || {
            let results: Vec<Result<LoadedImageData, String>> = paths
                .par_iter()
                .map(|path| load_image_from_file(path))
                .collect();

            let mut items = Vec::new();
            let mut errors = Vec::new();
            for res in results {
                match res {
                    Ok(item) => items.push(item),
                    Err(err) => errors.push(err),
                }
            }

            let _ = tx.send(LoadBatchResult {
                items,
                errors,
                anchor_center_mm,
            });
            on_complete();
        });
    }

    /// Memproses gambar bitmap RGBA dari clipboard (membuat preview & PNG tertanam) di thread terpisah.
    pub fn spawn_load_clipboard_rgba(
        &mut self,
        width: usize,
        height: usize,
        rgba_bytes: Vec<u8>,
        suggested_name: String,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        self.pending_jobs += 1;
        let tx = self.tx.clone();

        thread::spawn(move || {
            let batch = match load_image_from_rgba_bytes(width, height, rgba_bytes, suggested_name)
            {
                Ok(item) => LoadBatchResult {
                    items: vec![item],
                    errors: Vec::new(),
                    anchor_center_mm: None,
                },
                Err(err) => LoadBatchResult {
                    items: Vec::new(),
                    errors: vec![err],
                    anchor_center_mm: None,
                },
            };

            let _ = tx.send(batch);
            on_complete();
        });
    }

    /// Mengambil semua batch hasil yang sudah selesai tanpa memblokir thread UI.
    pub fn poll_results(&mut self) -> Vec<LoadBatchResult> {
        let mut completed = Vec::new();
        while let Ok(batch) = self.rx.try_recv() {
            self.pending_jobs = self.pending_jobs.saturating_sub(1);
            completed.push(batch);
        }
        completed
    }
}
