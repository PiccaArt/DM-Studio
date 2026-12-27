//! Membaca gambar dan daftar file gambar dari clipboard sistem (Windows).
//! Modul ini tidak boleh bergantung pada `egui`.

use std::path::PathBuf;

use crate::core::image_asset::is_supported_image_path;

/// Isi gambar yang berhasil ditemukan di clipboard sistem.
#[derive(Debug, Clone)]
pub enum ClipboardImageContent {
    /// Satu atau lebih file gambar yang disalin dari Windows File Explorer.
    ImageFiles(Vec<PathBuf>),
    /// Gambar bitmap (misalnya screenshot, WhatsApp Desktop/Web, browser).
    BitmapRgba {
        width: usize,
        height: usize,
        bytes: Vec<u8>,
    },
    /// Clipboard kosong atau tidak berisi gambar maupun file gambar.
    EmptyOrNotImage,
}

/// Mengambil nomor urutan clipboard Windows saat ini untuk mendeteksi perubahan clipboard eksternal.
#[must_use]
pub fn clipboard_sequence_number() -> Option<u32> {
    #[cfg(windows)]
    {
        clipboard_win::raw::seq_num().map(std::num::NonZeroU32::get)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Membaca daftar file gambar (File Explorer) atau gambar bitmap (WhatsApp/browser/screenshot)
/// dari clipboard sistem.
pub fn read_clipboard_images() -> Result<ClipboardImageContent, String> {
    // 1. Di Windows, cek dulu apakah pengguna menyalin file dari File Explorer (CF_HDROP).
    #[cfg(windows)]
    {
        if let Ok(raw_paths) =
            clipboard_win::get_clipboard::<Vec<String>, _>(clipboard_win::formats::FileList)
            && !raw_paths.is_empty()
        {
            let image_paths: Vec<PathBuf> = raw_paths
                .into_iter()
                .map(PathBuf::from)
                .filter(|path| path.is_file() && is_supported_image_path(path))
                .collect();

            if !image_paths.is_empty() {
                return Ok(ClipboardImageContent::ImageFiles(image_paths));
            }

            return Err(
                "File yang disalin di clipboard bukan file gambar yang didukung (JPG, PNG, WebP, BMP, GIF, TIFF)."
                    .to_owned(),
            );
        }
    }

    // 2. Cek gambar bitmap di clipboard (WhatsApp, browser, screenshot, dll.) via arboard.
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|err| format!("Gagal mengakses clipboard Windows: {err}"))?;

    match clipboard.get_image() {
        Ok(img) => Ok(ClipboardImageContent::BitmapRgba {
            width: img.width,
            height: img.height,
            bytes: img.bytes.into_owned(),
        }),
        Err(arboard::Error::ContentNotAvailable) => Ok(ClipboardImageContent::EmptyOrNotImage),
        Err(err) => Err(format!("Gagal membaca gambar dari clipboard: {err}")),
    }
}
