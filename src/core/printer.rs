//! Mesin cetak langsung ke printer Windows (Win32 GDI & Spooler) serta kalkulasi
//! penempatan halaman real-time untuk Print Preview ala CorelDRAW.
//! Foto asli dibaca pada resolusi penuh di thread terpisah dan tidak pernah dimodifikasi.
//!
//! Modul ini tidak boleh bergantung pada `egui`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::core::document::{CutMarksStyle, Document};
use crate::core::i18n::tr;

/// Status real-time printer dari Windows PnP (`Present`) & Windows Print Spooler (`PRINTER_INFO_2W`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PrinterStatus {
    /// Printer aktif, terhubung, dan siap menerima cetak (`Ready`).
    Ready,
    /// Printer terhubung dalam mode siaga / hemat daya (`Idle` / `Waiting` / `PowerSave`).
    Idle,
    /// Printer fisik mati atau kabel terlepas (`Not connected` di Windows PnP).
    NotConnected,
    /// Printer disetel *Use Printer Offline* atau tidak dapat dijangkau Spooler (`Offline`).
    Offline,
    /// Antrean printer sedang dijeda (`Paused`).
    Paused,
    /// Printer sedang sibuk mencetak (`Printing`).
    Printing { jobs: u32 },
    /// Kertas macet (`Paper Jam`).
    PaperJam,
    /// Kertas habis (`Paper Out`).
    PaperOut,
    /// Penutup printer terbuka (`Door Open`).
    DoorOpen,
    /// Tinta atau toner habis (`No Toner`).
    NoToner,
    /// Kendala umum printer (`Error`).
    Error,
    /// Status belum diketahui / tidak ada printer terpilih.
    #[default]
    Unknown,
}

impl PrinterStatus {
    /// Mengembalikan `true` jika printer sedang tidak terhubung atau offline.
    #[must_use]
    pub const fn is_unavailable(&self) -> bool {
        matches!(self, Self::Offline | Self::NotConnected)
    }

    /// Label terjemahan sesuai bahasa aktif (`ID` / `EN` / `KR` / `CHN`).
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Ready => tr("print.status.ready"),
            Self::Idle => tr("print.status.idle"),
            Self::NotConnected => tr("print.status.not_connected"),
            Self::Offline => tr("print.status.offline"),
            Self::Paused => tr("print.status.paused"),
            Self::Printing { jobs } if *jobs > 0 => {
                format!("{} ({jobs})", tr("print.status.printing"))
            }
            Self::Printing { .. } => tr("print.status.printing"),
            Self::PaperJam => tr("print.status.paper_jam"),
            Self::PaperOut => tr("print.status.paper_out"),
            Self::DoorOpen => tr("print.status.door_open"),
            Self::NoToner => tr("print.status.no_toner"),
            Self::Error => tr("print.status.error"),
            Self::Unknown => tr("print.status.unknown"),
        }
    }
}

/// Mengklasifikasikan bitflag `Attributes`, `Status`, dan jumlah antrean `cJobs` dari `PRINTER_INFO_2W`.
#[must_use]
pub fn classify_win32_printer_status(attributes: u32, status: u32, jobs: u32) -> PrinterStatus {
    const ATTR_WORK_OFFLINE: u32 = 0x0000_0400;
    const ST_PAUSED: u32 = 0x0000_0001;
    const ST_ERROR: u32 = 0x0000_0002;
    const ST_PAPER_JAM: u32 = 0x0000_0008;
    const ST_PAPER_OUT: u32 = 0x0000_0010;
    const ST_OFFLINE: u32 = 0x0000_0080;
    const ST_BUSY: u32 = 0x0000_0200;
    const ST_PRINTING: u32 = 0x0000_0400;
    const ST_NOT_AVAILABLE: u32 = 0x0000_1000;
    const ST_WAITING: u32 = 0x0000_2000;
    const ST_PROCESSING: u32 = 0x0000_4000;
    const ST_NO_TONER: u32 = 0x0004_0000;
    const ST_USER_INTERVENTION: u32 = 0x0010_0000;
    const ST_DOOR_OPEN: u32 = 0x0040_0000;
    const ST_POWER_SAVE: u32 = 0x0100_0000;

    if (attributes & ATTR_WORK_OFFLINE) != 0
        || (status & ST_OFFLINE) != 0
        || (status & ST_NOT_AVAILABLE) != 0
    {
        return PrinterStatus::Offline;
    }
    if (status & ST_PAPER_JAM) != 0 {
        return PrinterStatus::PaperJam;
    }
    if (status & ST_PAPER_OUT) != 0 {
        return PrinterStatus::PaperOut;
    }
    if (status & ST_DOOR_OPEN) != 0 {
        return PrinterStatus::DoorOpen;
    }
    if (status & ST_NO_TONER) != 0 {
        return PrinterStatus::NoToner;
    }
    if (status & (ST_ERROR | ST_USER_INTERVENTION)) != 0 {
        return PrinterStatus::Error;
    }
    if (status & ST_PAUSED) != 0 {
        return PrinterStatus::Paused;
    }
    if (status & (ST_PRINTING | ST_BUSY | ST_PROCESSING)) != 0 || jobs > 0 {
        return PrinterStatus::Printing { jobs };
    }
    if (status & (ST_WAITING | ST_POWER_SAVE)) != 0 {
        return PrinterStatus::Idle;
    }
    PrinterStatus::Ready
}

/// Membaca status real-time printer (Siap / Offline / Dijeda / Mencetak / Error) langsung dari Windows Spooler.
#[must_use]
pub fn query_printer_status(printer_name: &str) -> PrinterStatus {
    if printer_name.trim().is_empty() {
        return PrinterStatus::Unknown;
    }
    #[cfg(windows)]
    {
        win32_impl::query_printer_status(printer_name)
    }
    #[cfg(not(windows))]
    {
        PrinterStatus::Unknown
    }
}

/// Mode penskalaan halaman saat dicetak ke printer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PrintScaleMode {
    /// Ukuran asli 100% sesuai milimeter dokumen (wajib untuk pas foto & cetak ukuran presisi).
    #[default]
    ActualSize100,
    /// Otomatis diskalakan agar seluruh halaman dokumen muat di area cetak printer.
    FitPrintableArea,
    /// Skala persentase kustom (misalnya `95.0` untuk 95%).
    CustomPercent(f64),
}

/// Posisi dokumen di atas kertas fisik printer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrintPositionMode {
    #[default]
    CenterOnPaper,
    #[allow(dead_code)]
    TopLeft,
    /// Jangkar 9 titik `(kolom 0..=2, baris 0..=2)` terhadap kertas fisik / area cetak.
    Anchor(u8, u8),
}

/// Informasi fisik kertas & margin mekanis dari driver printer Windows terpilih.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrinterPaperInfo {
    /// Lebar fisik kertas di driver printer (mm).
    pub paper_width_mm: f64,
    /// Tinggi fisik kertas di driver printer (mm).
    pub paper_height_mm: f64,
    /// Margin mekanis kiri yang tidak bisa dicetak oleh printer (mm).
    pub printable_offset_x_mm: f64,
    /// Margin mekanis atas yang tidak bisa dicetak oleh printer (mm).
    pub printable_offset_y_mm: f64,
    /// Lebar area yang bisa dicetak oleh printer (mm).
    pub printable_width_mm: f64,
    /// Tinggi area yang bisa dicetak oleh printer (mm).
    pub printable_height_mm: f64,
    /// Resolusi horizontal driver printer (DPI).
    pub dpi_x: u32,
    /// Resolusi vertikal driver printer (DPI).
    pub dpi_y: u32,
}

impl PrinterPaperInfo {
    /// Nilai cadangan berdasarkan ukuran dokumen jika info printer tidak dapat dibaca.
    #[must_use]
    pub fn fallback_from_document(document: &Document) -> Self {
        let w = document.width_mm();
        let h = document.height_mm();
        Self {
            paper_width_mm: w,
            paper_height_mm: h,
            printable_offset_x_mm: 3.0,
            printable_offset_y_mm: 3.0,
            printable_width_mm: (w - 6.0).max(10.0),
            printable_height_mm: (h - 6.0).max(10.0),
            dpi_x: document.settings.dpi,
            dpi_y: document.settings.dpi,
        }
    }

    /// Apakah ukuran dokumen melebihi ukuran kertas fisik yang sedang aktif di printer (> 1 mm).
    #[allow(dead_code)]
    #[must_use]
    pub fn document_exceeds_paper(&self, doc_w_mm: f64, doc_h_mm: f64) -> bool {
        doc_w_mm > self.paper_width_mm + 1.0 || doc_h_mm > self.paper_height_mm + 1.0
    }
}

/// Pengaturan pekerjaan cetak yang dikonfigurasi di dialog Print Preview.
#[derive(Debug, Clone)]
pub struct PrintJobOptions {
    pub printer_name: String,
    pub copies: u16,
    pub scale_mode: PrintScaleMode,
    pub position_mode: PrintPositionMode,
    pub offset_x_mm: f64,
    pub offset_y_mm: f64,
    pub include_cut_marks: bool,
    pub cut_marks_style: CutMarksStyle,
    /// Konfigurasi driver printer (`DEVMODEW`) hasil tombol "Pengaturan Printer..." (kertas Glossy/Matte, kualitas, orientasi).
    pub devmode_bytes: Option<Vec<u8>>,
}

impl PrintJobOptions {
    #[must_use]
    pub fn for_document(document: &Document, printer_name: String) -> Self {
        Self {
            printer_name,
            copies: 1,
            scale_mode: PrintScaleMode::ActualSize100,
            position_mode: PrintPositionMode::CenterOnPaper,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            include_cut_marks: document.cut_marks.enabled,
            cut_marks_style: document.cut_marks.style,
            devmode_bytes: None,
        }
    }
}

/// Hasil perhitungan posisi & skala halaman dokumen di atas kertas fisik printer (dalam mm).
/// Dipakai seragam oleh **Print Preview** dan **Mesin Cetak GDI** agar hasil 100% identik.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintPlacementMm {
    pub scale: f64,
    pub origin_x_mm: f64,
    pub origin_y_mm: f64,
    pub rendered_width_mm: f64,
    pub rendered_height_mm: f64,
}

/// Menghitung skala dan koordinat pojok kiri-atas dokumen di kertas fisik printer (mm).
#[must_use]
pub fn compute_print_placement_mm(
    doc_w_mm: f64,
    doc_h_mm: f64,
    paper: &PrinterPaperInfo,
    options: &PrintJobOptions,
) -> PrintPlacementMm {
    let safe_doc_w = doc_w_mm.max(1.0);
    let safe_doc_h = doc_h_mm.max(1.0);

    let scale = match options.scale_mode {
        PrintScaleMode::ActualSize100 => 1.0,
        PrintScaleMode::FitPrintableArea => {
            let sx = paper.printable_width_mm.max(1.0) / safe_doc_w;
            let sy = paper.printable_height_mm.max(1.0) / safe_doc_h;
            sx.min(sy).max(0.01)
        }
        PrintScaleMode::CustomPercent(pct) => (pct.clamp(10.0, 400.0)) / 100.0,
    };

    let rendered_width_mm = safe_doc_w * scale;
    let rendered_height_mm = safe_doc_h * scale;

    let (area_x, area_y, area_w, area_h) = match options.scale_mode {
        PrintScaleMode::FitPrintableArea => (
            paper.printable_offset_x_mm,
            paper.printable_offset_y_mm,
            paper.printable_width_mm,
            paper.printable_height_mm,
        ),
        PrintScaleMode::ActualSize100 | PrintScaleMode::CustomPercent(_) => {
            (0.0, 0.0, paper.paper_width_mm, paper.paper_height_mm)
        }
    };

    let (col, row) = match options.position_mode {
        PrintPositionMode::CenterOnPaper => (1_u8, 1_u8),
        PrintPositionMode::TopLeft => (0_u8, 0_u8),
        PrintPositionMode::Anchor(c, r) => (c.min(2), r.min(2)),
    };

    let base_x = match col {
        0 => area_x,
        2 => area_x + (area_w - rendered_width_mm),
        _ => area_x + (area_w - rendered_width_mm) / 2.0,
    };
    let base_y = match row {
        0 => area_y,
        2 => area_y + (area_h - rendered_height_mm),
        _ => area_y + (area_h - rendered_height_mm) / 2.0,
    };

    PrintPlacementMm {
        scale,
        origin_x_mm: base_x + options.offset_x_mm,
        origin_y_mm: base_y + options.offset_y_mm,
        rendered_width_mm,
        rendered_height_mm,
    }
}

/// Mengecek apakah ada objek cetak aktif (foto/teks) yang masuk ke area margin tidak-tercetak
/// printer sehingga berisiko terpotong saat dicetak.
#[must_use]
pub fn artwork_reaches_unprintable_margin(
    document: &Document,
    paper: &PrinterPaperInfo,
    placement: &PrintPlacementMm,
) -> bool {
    let p_left = paper.printable_offset_x_mm;
    let p_top = paper.printable_offset_y_mm;
    let p_right = paper.printable_offset_x_mm + paper.printable_width_mm;
    let p_bottom = paper.printable_offset_y_mm + paper.printable_height_mm;
    const EPS: f64 = 0.4;

    let mut has_printable_layer = false;
    for layer in &document.layers {
        if !layer.visible || layer.is_placeholder() {
            continue;
        }
        has_printable_layer = true;
        let lx1 = placement.origin_x_mm + layer.x_mm * placement.scale;
        let ly1 = placement.origin_y_mm + layer.y_mm * placement.scale;
        let lx2 = lx1 + layer.width_mm * placement.scale;
        let ly2 = ly1 + layer.height_mm * placement.scale;
        if lx1 < p_left - EPS || ly1 < p_top - EPS || lx2 > p_right + EPS || ly2 > p_bottom + EPS {
            return true;
        }
    }

    if !has_printable_layer {
        // Jika belum ada foto/teks, cek apakah pergeseran dokumen melewati kertas fisik
        return placement.origin_x_mm < -EPS
            || placement.origin_y_mm < -EPS
            || placement.origin_x_mm + placement.rendered_width_mm > paper.paper_width_mm + EPS
            || placement.origin_y_mm + placement.rendered_height_mm > paper.paper_height_mm + EPS;
    }

    false
}

/// Hasil pengiriman pekerjaan cetak dari thread latar belakang.
#[derive(Debug, Clone)]
pub struct PrintJobResult {
    pub printer_name: String,
    pub copies: u16,
    pub result: Result<(), String>,
}

/// Hasil pembukaan dialog pengaturan driver printer Windows dari thread latar belakang.
#[derive(Debug, Clone)]
pub struct PrinterPropertiesResult {
    pub printer_name: String,
    pub result: Result<Option<(Vec<u8>, PrinterPaperInfo)>, String>,
}

/// Pengelola pencetakan & dialog properti printer di thread terpisah agar UI tetap mulus.
pub struct BackgroundPrinter {
    print_tx: Sender<PrintJobResult>,
    print_rx: Receiver<PrintJobResult>,
    props_tx: Sender<PrinterPropertiesResult>,
    props_rx: Receiver<PrinterPropertiesResult>,
    printing_jobs: usize,
    props_dialog_open: bool,
}

impl Default for BackgroundPrinter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundPrinter {
    #[must_use]
    pub fn new() -> Self {
        let (print_tx, print_rx) = mpsc::channel();
        let (props_tx, props_rx) = mpsc::channel();
        Self {
            print_tx,
            print_rx,
            props_tx,
            props_rx,
            printing_jobs: 0,
            props_dialog_open: false,
        }
    }

    #[must_use]
    pub fn is_printing(&self) -> bool {
        self.printing_jobs > 0
    }

    #[must_use]
    pub fn is_props_dialog_open(&self) -> bool {
        self.props_dialog_open
    }

    /// Menjalankan cetak resolusi penuh langsung ke printer Windows di thread terpisah.
    pub fn spawn_print(
        &mut self,
        document: Document,
        options: PrintJobOptions,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        self.printing_jobs += 1;
        let tx = self.print_tx.clone();
        let printer_name = options.printer_name.clone();
        let copies = options.copies.clamp(1, 99);

        thread::spawn(move || {
            let result = print_document_to_windows_printer(&document, &options);
            let _ = tx.send(PrintJobResult {
                printer_name,
                copies,
                result,
            });
            on_complete();
        });
    }

    /// Membuka dialog properti bawaan driver printer Windows (Epson/Canon/HP/dll.) di thread terpisah.
    pub fn spawn_properties_dialog(
        &mut self,
        printer_name: String,
        current_devmode: Option<Vec<u8>>,
        on_complete: impl FnOnce() + Send + 'static,
    ) {
        if self.props_dialog_open {
            return;
        }
        self.props_dialog_open = true;
        let tx = self.props_tx.clone();

        thread::spawn(move || {
            let result =
                match open_printer_properties_dialog(&printer_name, current_devmode.as_deref()) {
                    Ok(Some(new_devmode)) => {
                        match query_printer_capabilities(&printer_name, Some(&new_devmode)) {
                            Ok(info) => Ok(Some((new_devmode, info))),
                            Err(err) => Err(err),
                        }
                    }
                    Ok(None) => Ok(None),
                    Err(err) => Err(err),
                };
            let _ = tx.send(PrinterPropertiesResult {
                printer_name,
                result,
            });
            on_complete();
        });
    }

    pub fn poll_print_results(&mut self) -> Vec<PrintJobResult> {
        let mut done = Vec::new();
        while let Ok(res) = self.print_rx.try_recv() {
            self.printing_jobs = self.printing_jobs.saturating_sub(1);
            done.push(res);
        }
        done
    }

    pub fn poll_properties_results(&mut self) -> Vec<PrinterPropertiesResult> {
        let mut done = Vec::new();
        while let Ok(res) = self.props_rx.try_recv() {
            self.props_dialog_open = false;
            done.push(res);
        }
        done
    }
}

/// Membaca daftar seluruh printer yang terpasang di Windows beserta nama printer default-nya.
pub fn list_windows_printers() -> Result<(Vec<String>, Option<String>), String> {
    #[cfg(windows)]
    {
        win32_impl::list_windows_printers()
    }
    #[cfg(not(windows))]
    {
        Ok((Vec::new(), None))
    }
}

/// Membaca ukuran kertas fisik, margin mekanis, dan DPI dari printer Windows terpilih.
pub fn query_printer_capabilities(
    printer_name: &str,
    devmode: Option<&[u8]>,
) -> Result<PrinterPaperInfo, String> {
    #[cfg(windows)]
    {
        win32_impl::query_printer_capabilities(printer_name, devmode)
    }
    #[cfg(not(windows))]
    {
        let _ = (printer_name, devmode);
        Err("Cetak langsung hanya didukung pada sistem operasi Windows.".to_owned())
    }
}

/// Membuka dialog Pengaturan Printer bawaan Windows (jenis kertas Glossy/Matte, kualitas, orientasi).
pub fn open_printer_properties_dialog(
    printer_name: &str,
    current_devmode: Option<&[u8]>,
) -> Result<Option<Vec<u8>>, String> {
    #[cfg(windows)]
    {
        win32_impl::open_printer_properties_dialog(printer_name, current_devmode)
    }
    #[cfg(not(windows))]
    {
        let _ = (printer_name, current_devmode);
        Err("Pengaturan printer bawaan hanya didukung pada sistem operasi Windows.".to_owned())
    }
}

/// Mencetak dokumen pada resolusi penuh langsung ke printer Windows melalui Win32 GDI.
pub fn print_document_to_windows_printer(
    document: &Document,
    options: &PrintJobOptions,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32_impl::print_document_to_windows_printer(document, options)
    }
    #[cfg(not(windows))]
    {
        let _ = (document, options);
        Err("Cetak langsung ke printer hanya didukung pada sistem operasi Windows.".to_owned())
    }
}

// =============================================================================
// IMPLEMENTASI WIN32 GDI & SPOOLER (KHUSUS WINDOWS)
// =============================================================================

#[cfg(windows)]
mod win32_impl {
    use std::collections::HashMap;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use image::DynamicImage;
    use windows_sys::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateDCW,
        CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DEVMODEW,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, FF_DONTCARE, FW_BOLD, FW_NORMAL, GetDeviceCaps,
        GetStockObject, HALFTONE, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, LineTo, MoveToEx,
        NULL_BRUSH, OUT_DEFAULT_PRECIS, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
        PHYSICALWIDTH, PS_NULL, PS_SOLID, Rectangle, RoundRect, SRCCOPY, SelectObject, SetBkMode,
        SetStretchBltMode, SetTextAlign, SetTextColor, StretchDIBits, TA_CENTER, TA_LEFT, TA_RIGHT,
        TA_TOP, TRANSPARENT, TextOutW, VERTRES,
    };
    use windows_sys::Win32::Graphics::Printing::{
        ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, GetPrinterW,
        OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE,
        PRINTER_INFO_4W,
    };
    use windows_sys::Win32::Storage::Xps::{
        AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage,
    };

    use super::{
        PrintJobOptions, PrintPlacementMm, PrinterPaperInfo, PrinterStatus,
        classify_win32_printer_status, compute_print_placement_mm,
    };
    use crate::core::color::{ColorCacheKey, apply_color_adjustments_rgba_sized};
    use crate::core::crop::CropRect;
    use crate::core::document::{CutMarksStyle, Document, LayerKind};
    use crate::core::effects::{LayerStyle, StrokePosition, apply_image_layer_style_rgba};
    use crate::core::image_asset::ImageAssetId;
    use crate::core::pdf_export::{
        apply_orientation_to_dynamic_image, decode_full_resolution_asset,
    };
    use crate::core::polaroid::{POLAROID_OUTER_BORDER_MM, POLAROID_OUTER_BORDER_RGBA};
    use crate::core::text::{TextAlign, TextLayerData};

    const IDOK_CODE: i32 = 1;
    const DM_OUT_BUFFER_FLAG: u32 = 2;
    const DM_IN_PROMPT_FLAG: u32 = 4;
    const DM_IN_BUFFER_FLAG: u32 = 8;
    const MM_PER_INCH: f64 = 25.4;

    /// Mengonversi string Rust ke UTF-16 berakhiran null untuk Win32 API.
    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    /// Membaca string UTF-16 berakhiran null dari pointer Win32 dengan aman.
    unsafe fn wide_ptr_to_string(ptr_w: *const u16) -> Option<String> {
        if ptr_w.is_null() {
            return None;
        }
        let mut len = 0usize;
        // Batas aman 4096 karakter agar tidak pernah membaca memori tak terbatas.
        while len < 4096 {
            let ch = unsafe { *ptr_w.add(len) };
            if ch == 0 {
                break;
            }
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr_w, len) };
        Some(String::from_utf16_lossy(slice))
    }

    fn rgb_colorref(r: u8, g: u8, b: u8) -> u32 {
        u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
    }

    pub fn list_windows_printers() -> Result<(Vec<String>, Option<String>), String> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut needed: u32 = 0;
        let mut returned: u32 = 0;

        unsafe {
            EnumPrintersW(
                flags,
                ptr::null(),
                4,
                ptr::null_mut(),
                0,
                &mut needed,
                &mut returned,
            );
        }

        let mut printers = Vec::new();
        if needed > 0 {
            let mut buffer = vec![0u8; needed as usize];
            let ok = unsafe {
                EnumPrintersW(
                    flags,
                    ptr::null(),
                    4,
                    buffer.as_mut_ptr(),
                    needed,
                    &mut needed,
                    &mut returned,
                )
            };
            if ok == 0 {
                return Err("Gagal membaca daftar printer yang terpasang di Windows.".to_owned());
            }

            let info_ptr = buffer.as_ptr().cast::<PRINTER_INFO_4W>();
            for i in 0..(returned as usize) {
                let info = unsafe { &*info_ptr.add(i) };
                if let Some(name) = unsafe { wide_ptr_to_string(info.pPrinterName) }
                    && !name.trim().is_empty()
                    && !printers.contains(&name)
                {
                    printers.push(name);
                }
            }
        }

        // Ambil nama printer default Windows
        let mut default_len: u32 = 0;
        unsafe {
            GetDefaultPrinterW(ptr::null_mut(), &mut default_len);
        }
        let mut default_printer = None;
        if default_len > 1 {
            let mut buf = vec![0u16; default_len as usize];
            let ok = unsafe { GetDefaultPrinterW(buf.as_mut_ptr(), &mut default_len) };
            if ok != 0 {
                let trimmed = buf
                    .iter()
                    .position(|&c| c == 0)
                    .map_or(&buf[..], |pos| &buf[..pos]);
                let name = String::from_utf16_lossy(trimmed);
                if !name.trim().is_empty() {
                    default_printer = Some(name);
                }
            }
        }

        // Urutkan agar printer default muncul paling atas
        if let Some(def) = &default_printer
            && let Some(pos) = printers.iter().position(|p| p == def)
        {
            let name = printers.remove(pos);
            printers.insert(0, name);
        }

        Ok((printers, default_printer))
    }

    /// Membaca properti kertas & DPI dari `HDC` printer yang sudah terbuka.
    unsafe fn query_paper_info_from_hdc(hdc: HDC) -> PrinterPaperInfo {
        let dpi_x = unsafe { GetDeviceCaps(hdc, LOGPIXELSX as i32) }.max(72) as u32;
        let dpi_y = unsafe { GetDeviceCaps(hdc, LOGPIXELSY as i32) }.max(72) as u32;
        let phys_w = unsafe { GetDeviceCaps(hdc, PHYSICALWIDTH as i32) }.max(1) as f64;
        let phys_h = unsafe { GetDeviceCaps(hdc, PHYSICALHEIGHT as i32) }.max(1) as f64;
        let off_x = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETX as i32) }.max(0) as f64;
        let off_y = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETY as i32) }.max(0) as f64;
        let horz = unsafe { GetDeviceCaps(hdc, HORZRES as i32) }.max(1) as f64;
        let vert = unsafe { GetDeviceCaps(hdc, VERTRES as i32) }.max(1) as f64;

        let fx = MM_PER_INCH / f64::from(dpi_x);
        let fy = MM_PER_INCH / f64::from(dpi_y);

        PrinterPaperInfo {
            paper_width_mm: phys_w * fx,
            paper_height_mm: phys_h * fy,
            printable_offset_x_mm: off_x * fx,
            printable_offset_y_mm: off_y * fy,
            printable_width_mm: horz * fx,
            printable_height_mm: vert * fy,
            dpi_x,
            dpi_y,
        }
    }

    unsafe fn create_printer_dc(printer_name: &str, devmode: Option<&[u8]>) -> Result<HDC, String> {
        let driver = to_wide_null("WINSPOOL");
        let device = to_wide_null(printer_name);
        let dm_ptr: *const DEVMODEW = match devmode {
            Some(bytes) if bytes.len() >= std::mem::size_of::<DEVMODEW>() => {
                bytes.as_ptr().cast::<DEVMODEW>()
            }
            _ => ptr::null(),
        };

        let hdc = unsafe { CreateDCW(driver.as_ptr(), device.as_ptr(), ptr::null(), dm_ptr) };
        if hdc.is_null() {
            return Err(format!(
                "Gagal terhubung ke printer \"{printer_name}\". Pastikan printer siap atau driver terpasang."
            ));
        }
        Ok(hdc)
    }

    pub fn query_printer_capabilities(
        printer_name: &str,
        devmode: Option<&[u8]>,
    ) -> Result<PrinterPaperInfo, String> {
        let hdc = unsafe { create_printer_dc(printer_name, devmode)? };
        let info = unsafe { query_paper_info_from_hdc(hdc) };
        unsafe {
            DeleteDC(hdc);
        }
        Ok(info)
    }

    /// GUID kelas PnP `PrintQueue` (`{1ed2bbf9-11f0-4084-b21f-ad83a8e6dcdc}`) yang dipakai Windows 10/11
    /// untuk melacak status koneksi fisik (`Present: True/False`) semua printer USB & virtual.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WinGuid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const GUID_DEVCLASS_PRINTQUEUE: WinGuid = WinGuid {
        data1: 0x1ed2_bbf9,
        data2: 0x11f0,
        data3: 0x4084,
        data4: [0xb2, 0x1f, 0xad, 0x83, 0xa8, 0xe6, 0xdc, 0xdc],
    };

    #[repr(C)]
    struct SpDevInfoData {
        cb_size: u32,
        class_guid: WinGuid,
        dev_inst: u32,
        reserved: usize,
    }

    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const WinGuid,
            enumerator: *const u16,
            hwnd_parent: *mut core::ffi::c_void,
            flags: u32,
        ) -> *mut core::ffi::c_void;
        fn SetupDiEnumDeviceInfo(
            dev_info_set: *mut core::ffi::c_void,
            member_index: u32,
            dev_info_data: *mut SpDevInfoData,
        ) -> i32;
        fn SetupDiGetDeviceRegistryPropertyW(
            dev_info_set: *mut core::ffi::c_void,
            dev_info_data: *const SpDevInfoData,
            property: u32,
            prop_reg_data_type: *mut u32,
            property_buffer: *mut u8,
            property_buffer_size: u32,
            required_size: *mut u32,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(dev_info_set: *mut core::ffi::c_void) -> i32;
    }

    /// Membaca daftar `FriendlyName` perangkat `PrintQueue` dari Windows PnP Device Manager.
    fn enumerate_pnp_print_queues(flags: u32) -> Vec<String> {
        const INVALID_HANDLE: *mut core::ffi::c_void = (-1_isize) as *mut core::ffi::c_void;
        const SPDRP_DEVICEDESC: u32 = 0x0000_0000;
        const SPDRP_FRIENDLYNAME: u32 = 0x0000_000C;

        let hdev = unsafe {
            SetupDiGetClassDevsW(
                &GUID_DEVCLASS_PRINTQUEUE,
                ptr::null(),
                ptr::null_mut(),
                flags,
            )
        };
        if hdev.is_null() || hdev == INVALID_HANDLE {
            return Vec::new();
        }

        let mut names = Vec::new();
        let mut idx: u32 = 0;
        let mut buf = vec![0u8; 512];

        loop {
            let mut dev_data = SpDevInfoData {
                cb_size: std::mem::size_of::<SpDevInfoData>() as u32,
                class_guid: WinGuid {
                    data1: 0,
                    data2: 0,
                    data3: 0,
                    data4: [0; 8],
                },
                dev_inst: 0,
                reserved: 0,
            };
            let ok = unsafe { SetupDiEnumDeviceInfo(hdev, idx, &mut dev_data) };
            if ok == 0 {
                break;
            }
            idx += 1;

            let mut reg_type: u32 = 0;
            let mut req_size: u32 = 0;
            let mut got = unsafe {
                SetupDiGetDeviceRegistryPropertyW(
                    hdev,
                    &dev_data,
                    SPDRP_FRIENDLYNAME,
                    &mut reg_type,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut req_size,
                )
            };
            if got == 0 {
                got = unsafe {
                    SetupDiGetDeviceRegistryPropertyW(
                        hdev,
                        &dev_data,
                        SPDRP_DEVICEDESC,
                        &mut reg_type,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut req_size,
                    )
                };
            }
            if got != 0 && req_size >= 2 {
                let byte_len = (req_size as usize).min(buf.len());
                let u16_count = byte_len / 2;
                let mut wide = Vec::with_capacity(u16_count);
                for &chunk in buf[..u16_count * 2].as_chunks::<2>().0 {
                    let ch = u16::from_le_bytes(chunk);
                    if ch == 0 {
                        break;
                    }
                    wide.push(ch);
                }
                let name = String::from_utf16_lossy(&wide);
                if !name.trim().is_empty() {
                    names.push(name);
                }
            }
        }

        unsafe {
            SetupDiDestroyDeviceInfoList(hdev);
        }
        names
    }

    /// Mengecek apakah printer terdaftar di Windows PnP `PrintQueue` sedang benar-benar terhubung (`Present = True`).
    /// Mengembalikan `Some(false)` saat printer USB/fisik mati atau kabel terlepas (seperti "Not connected" di Windows Settings).
    fn is_print_queue_present_pnp(printer_name: &str) -> Option<bool> {
        const DIGCF_PRESENT: u32 = 0x0000_0002;
        let present = enumerate_pnp_print_queues(DIGCF_PRESENT);
        if present.iter().any(|n| n.eq_ignore_ascii_case(printer_name)) {
            return Some(true);
        }
        let all = enumerate_pnp_print_queues(0);
        if all.iter().any(|n| n.eq_ignore_ascii_case(printer_name)) {
            return Some(false);
        }
        None
    }

    /// Tata letak ABI persis `PRINTER_INFO_2W` dari Win32 Spooler (`winspool.h`).
    #[repr(C)]
    #[allow(non_snake_case)]
    struct RawPrinterInfo2W {
        pServerName: *mut u16,
        pPrinterName: *mut u16,
        pShareName: *mut u16,
        pPortName: *mut u16,
        pDriverName: *mut u16,
        pComment: *mut u16,
        pLocation: *mut u16,
        pDevMode: *mut DEVMODEW,
        pSepFile: *mut u16,
        pPrintProcessor: *mut u16,
        pDatatype: *mut u16,
        pParameters: *mut u16,
        pSecurityDescriptor: *mut core::ffi::c_void,
        Attributes: u32,
        Priority: u32,
        DefaultPriority: u32,
        StartTime: u32,
        UntilTime: u32,
        Status: u32,
        cJobs: u32,
        AveragePPM: u32,
    }

    /// Membaca status aktual printer dengan menggabungkan Windows PnP (`Present`) dan Windows Spooler (`PRINTER_INFO_2W`).
    pub fn query_printer_status(printer_name: &str) -> PrinterStatus {
        // 1) Cek koneksi fisik PnP terlebih dahulu (Windows 10/11 menandai printer USB mati lewat PnP Present=False)
        if is_print_queue_present_pnp(printer_name) == Some(false) {
            return PrinterStatus::NotConnected;
        }

        // 2) Lanjutkan cek status detail Spooler (Paused, Paper Out, Paper Jam, Work Offline, Printing)
        let mut device_w = to_wide_null(printer_name);
        let mut hprinter = PRINTER_HANDLE {
            Value: ptr::null_mut(),
        };
        let opened = unsafe { OpenPrinterW(device_w.as_mut_ptr(), &mut hprinter, ptr::null()) };
        if opened == 0 || hprinter.Value.is_null() {
            return PrinterStatus::Offline;
        }

        let mut needed: u32 = 0;
        unsafe {
            GetPrinterW(hprinter, 2, ptr::null_mut(), 0, &mut needed);
        }
        if needed < std::mem::size_of::<RawPrinterInfo2W>() as u32 {
            unsafe {
                ClosePrinter(hprinter);
            }
            return PrinterStatus::Unknown;
        }

        let mut buf = vec![0u8; needed as usize];
        let ok = unsafe { GetPrinterW(hprinter, 2, buf.as_mut_ptr(), needed, &mut needed) };
        unsafe {
            ClosePrinter(hprinter);
        }
        if ok == 0 {
            return PrinterStatus::Unknown;
        }

        let info = unsafe { &*(buf.as_ptr().cast::<RawPrinterInfo2W>()) };
        classify_win32_printer_status(info.Attributes, info.Status, info.cJobs)
    }

    pub fn open_printer_properties_dialog(
        printer_name: &str,
        current_devmode: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut device_w = to_wide_null(printer_name);
        let mut hprinter = PRINTER_HANDLE {
            Value: ptr::null_mut(),
        };

        let opened = unsafe { OpenPrinterW(device_w.as_mut_ptr(), &mut hprinter, ptr::null()) };
        if opened == 0 || hprinter.Value.is_null() {
            return Err(format!(
                "Tidak dapat membuka pengaturan untuk printer \"{printer_name}\"."
            ));
        }

        let needed = unsafe {
            DocumentPropertiesW(
                ptr::null_mut(),
                hprinter,
                device_w.as_mut_ptr(),
                ptr::null_mut(),
                ptr::null(),
                0,
            )
        };
        if needed <= 0 {
            unsafe {
                ClosePrinter(hprinter);
            }
            return Err(format!(
                "Driver printer \"{printer_name}\" tidak mengembalikan ukuran konfigurasi."
            ));
        }

        let buf_len = needed as usize;
        let mut out_buf = vec![0u8; buf_len];

        let mut flags = DM_IN_PROMPT_FLAG | DM_OUT_BUFFER_FLAG;
        let in_ptr: *const DEVMODEW = match current_devmode {
            Some(existing) if existing.len() >= buf_len => {
                flags |= DM_IN_BUFFER_FLAG;
                existing.as_ptr().cast::<DEVMODEW>()
            }
            _ => ptr::null(),
        };

        let ret = unsafe {
            DocumentPropertiesW(
                ptr::null_mut(),
                hprinter,
                device_w.as_mut_ptr(),
                out_buf.as_mut_ptr().cast::<DEVMODEW>(),
                in_ptr,
                flags,
            )
        };

        unsafe {
            ClosePrinter(hprinter);
        }

        if ret == IDOK_CODE {
            Ok(Some(out_buf))
        } else if ret < 0 {
            Err(format!(
                "Gagal membuka jendela Pengaturan Printer \"{printer_name}\"."
            ))
        } else {
            Ok(None)
        }
    }

    /// Buffer bitmap BGRA top-down siap kirim ke `StretchDIBits`.
    struct PreparedDib {
        width: i32,
        height: i32,
        bgra_bytes: Vec<u8>,
    }

    type DibKey = (
        ImageAssetId,
        (i32, i32, i32, i32),
        ColorCacheKey,
        (u8, bool, bool),
        (u16, u16, bool, [u8; 4], u16),
    );

    fn crop_cache_key(crop: CropRect) -> (i32, i32, i32, i32) {
        let c = crop.clamped();
        (
            (c.x * 10_000.0).round() as i32,
            (c.y * 10_000.0).round() as i32,
            (c.width * 10_000.0).round() as i32,
            (c.height * 10_000.0).round() as i32,
        )
    }

    /// Membangun DIB BGRA resolusi penuh dengan crop, rotasi/flip, warna, dan komposisi alpha.
    #[allow(clippy::too_many_arguments)]
    fn build_dib_from_full(
        full_img: &DynamicImage,
        crop: CropRect,
        color: crate::core::color::ColorAdjustments,
        rotation_quarter: u8,
        flip_h: bool,
        flip_v: bool,
        style: &LayerStyle,
        width_mm: f64,
        height_mm: f64,
    ) -> PreparedDib {
        let c = crop.clamped();
        let full_w = full_img.width().max(1);
        let full_h = full_img.height().max(1);

        let cropped = if c.is_full() {
            full_img.clone()
        } else {
            let cx = ((c.x * f64::from(full_w)).round() as u32).min(full_w.saturating_sub(1));
            let cy = ((c.y * f64::from(full_h)).round() as u32).min(full_h.saturating_sub(1));
            let cw = ((c.width * f64::from(full_w)).round() as u32)
                .max(1)
                .min(full_w.saturating_sub(cx).max(1));
            let ch = ((c.height * f64::from(full_h)).round() as u32)
                .max(1)
                .min(full_h.saturating_sub(cy).max(1));
            full_img.crop_imm(cx, cy, cw, ch)
        };

        let oriented =
            apply_orientation_to_dynamic_image(cropped, rotation_quarter, flip_h, flip_v);
        let rgba_img = oriented.to_rgba8();
        let w = rgba_img.width() as i32;
        let h = rgba_img.height() as i32;
        let raw_rgba = rgba_img.into_raw();
        let color_rgba = if color.is_neutral() {
            raw_rgba
        } else {
            apply_color_adjustments_rgba_sized(&raw_rgba, w as u32, h as u32, color)
        };

        let final_rgba = if style.opacity < 0.999
            || style.corner_radius_mm > 0.01
            || style.color_overlay.is_visible()
        {
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, color_rgba.clone()) {
                apply_image_layer_style_rgba(&buf, style, width_mm, height_mm).into_raw()
            } else {
                color_rgba
            }
        } else {
            color_rgba
        };

        // Konversi RGBA -> BGRA (komposisi alpha ke kertas putih agar foto PNG transparan tercetak bersih)
        let mut bgra = Vec::with_capacity(final_rgba.len());
        let (pixels, _) = final_rgba.as_chunks::<4>();
        for px in pixels {
            let a = u16::from(px[3]);
            let inv_a = 255 - a;
            let r = ((u16::from(px[0]) * a + 255 * inv_a) / 255) as u8;
            let g = ((u16::from(px[1]) * a + 255 * inv_a) / 255) as u8;
            let b = ((u16::from(px[2]) * a + 255 * inv_a) / 255) as u8;
            bgra.push(b);
            bgra.push(g);
            bgra.push(r);
            bgra.push(255);
        }

        PreparedDib {
            width: w,
            height: h,
            bgra_bytes: bgra,
        }
    }

    pub fn print_document_to_windows_printer(
        document: &Document,
        options: &PrintJobOptions,
    ) -> Result<(), String> {
        if options.printer_name.trim().is_empty() {
            return Err("Pilih printer terlebih dahulu.".to_owned());
        }

        // 1. Siapkan seluruh bitmap resolusi penuh SEBELUM membuka spooler cetak
        //    sehingga bila ada file foto rusak, printer tidak menerima halaman kosong.
        let mut raw_cache: HashMap<ImageAssetId, DynamicImage> = HashMap::new();
        let mut dib_cache: HashMap<DibKey, PreparedDib> = HashMap::new();

        for layer in &document.layers {
            if !layer.visible {
                continue;
            }
            if let LayerKind::Image { asset_id } = &layer.kind {
                let Some(asset) = document.asset_by_id(*asset_id) else {
                    continue;
                };
                let has_polaroid = layer.polaroid.is_some();
                let style_key = layer.style.image_pixel_cache_key(
                    layer.width_mm,
                    layer.height_mm,
                    has_polaroid,
                );
                let key = (
                    *asset_id,
                    crop_cache_key(layer.crop),
                    layer.color.cache_key(),
                    layer.orientation_cache_key(),
                    style_key,
                );
                if dib_cache.contains_key(&key) {
                    continue;
                }
                let full_img = match raw_cache.get(asset_id) {
                    Some(img) => img,
                    None => {
                        let loaded = decode_full_resolution_asset(asset)?;
                        raw_cache.entry(*asset_id).or_insert(loaded)
                    }
                };
                let mut img_style = layer.style;
                if has_polaroid {
                    img_style.corner_radius_mm = 0.0;
                    img_style.color_overlay.enabled = false;
                }
                let dib = build_dib_from_full(
                    full_img,
                    layer.crop,
                    layer.color,
                    layer.rotation_quarter,
                    layer.flip_h,
                    layer.flip_v,
                    &img_style,
                    layer.width_mm,
                    layer.height_mm,
                );
                dib_cache.insert(key, dib);
            }
        }

        // 2. Buka HDC printer Windows
        let hdc =
            unsafe { create_printer_dc(&options.printer_name, options.devmode_bytes.as_deref())? };
        let paper = unsafe { query_paper_info_from_hdc(hdc) };
        let phys_off_x_px = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETX as i32) };
        let phys_off_y_px = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETY as i32) };

        let placement =
            compute_print_placement_mm(document.width_mm(), document.height_mm(), &paper, options);

        let doc_title = to_wide_null(&format!("DM Studio - {}", document.settings.name));
        let doc_info = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: doc_title.as_ptr(),
            lpszOutput: ptr::null(),
            lpszDatatype: ptr::null(),
            fwType: 0,
        };

        let start_doc_res = unsafe { StartDocW(hdc, &doc_info) };
        if start_doc_res <= 0 {
            unsafe {
                DeleteDC(hdc);
            }
            return Err(format!(
                "Printer \"{}\" gagal memulai pekerjaan cetak (StartDoc gagal).",
                options.printer_name
            ));
        }

        let copies = options.copies.clamp(1, 99);
        let mut job_err: Option<String> = None;

        for copy_idx in 0..copies {
            let sp = unsafe { StartPage(hdc) };
            if sp <= 0 {
                job_err = Some(format!(
                    "Gagal memulai halaman cetak ke-{} di printer \"{}\".",
                    copy_idx + 1,
                    options.printer_name
                ));
                break;
            }

            unsafe {
                SetStretchBltMode(hdc, HALFTONE);
                render_document_to_hdc(
                    hdc,
                    document,
                    &paper,
                    placement,
                    phys_off_x_px,
                    phys_off_y_px,
                    options,
                    &dib_cache,
                );
            }

            let ep = unsafe { EndPage(hdc) };
            if ep <= 0 {
                job_err = Some(format!(
                    "Gagal menyelesaikan halaman cetak ke-{} di printer \"{}\".",
                    copy_idx + 1,
                    options.printer_name
                ));
                break;
            }
        }

        if let Some(err) = job_err {
            unsafe {
                AbortDoc(hdc);
                DeleteDC(hdc);
            }
            return Err(err);
        }

        let ed = unsafe { EndDoc(hdc) };
        unsafe {
            DeleteDC(hdc);
        }
        if ed <= 0 {
            return Err(format!(
                "Gagal menutup pekerjaan cetak di printer \"{}\".",
                options.printer_name
            ));
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn render_document_to_hdc(
        hdc: HDC,
        document: &Document,
        paper: &PrinterPaperInfo,
        placement: PrintPlacementMm,
        phys_off_x_px: i32,
        phys_off_y_px: i32,
        options: &PrintJobOptions,
        dib_cache: &HashMap<DibKey, PreparedDib>,
    ) {
        let px_per_mm_x = f64::from(paper.dpi_x) / MM_PER_INCH;
        let px_per_mm_y = f64::from(paper.dpi_y) / MM_PER_INCH;

        let map_x = |doc_x_mm: f64| -> i32 {
            let paper_x = placement.origin_x_mm + doc_x_mm * placement.scale;
            (paper_x * px_per_mm_x).round() as i32 - phys_off_x_px
        };
        let map_y = |doc_y_mm: f64| -> i32 {
            let paper_y = placement.origin_y_mm + doc_y_mm * placement.scale;
            (paper_y * px_per_mm_y).round() as i32 - phys_off_y_px
        };
        let map_w = |doc_w_mm: f64| -> i32 {
            (doc_w_mm * placement.scale * px_per_mm_x).round().max(1.0) as i32
        };
        let map_h = |doc_h_mm: f64| -> i32 {
            (doc_h_mm * placement.scale * px_per_mm_y).round().max(1.0) as i32
        };

        // 1. Gambar semua layer foto & teks sesuai urutan dari bawah ke atas
        for layer in &document.layers {
            if !layer.visible {
                continue;
            }
            let x = map_x(layer.x_mm);
            let y = map_y(layer.y_mm);
            let w = map_w(layer.width_mm);
            let h = map_h(layer.height_mm);

            match &layer.kind {
                LayerKind::Image { asset_id } => {
                    unsafe {
                        draw_gdi_layer_style_underlay(
                            hdc,
                            x,
                            y,
                            w,
                            h,
                            &layer.style,
                            layer.width_mm,
                            layer.height_mm,
                            placement.scale * px_per_mm_x,
                            placement.scale * px_per_mm_y,
                        );
                    }
                    // Gambar kertas Polaroid + tepi halus bila aktif
                    let (ix, iy, iw, ih) = if let Some(frame) = &layer.polaroid {
                        unsafe {
                            let brush = CreateSolidBrush(rgb_colorref(
                                frame.frame_color[0],
                                frame.frame_color[1],
                                frame.frame_color[2],
                            ));
                            let border_px =
                                (POLAROID_OUTER_BORDER_MM * placement.scale * px_per_mm_x)
                                    .round()
                                    .max(1.0) as i32;
                            let pen = if frame.outer_border {
                                CreatePen(
                                    PS_SOLID,
                                    border_px,
                                    rgb_colorref(
                                        POLAROID_OUTER_BORDER_RGBA[0],
                                        POLAROID_OUTER_BORDER_RGBA[1],
                                        POLAROID_OUTER_BORDER_RGBA[2],
                                    ),
                                )
                            } else {
                                CreatePen(PS_NULL, 0, 0)
                            };
                            let old_brush = SelectObject(hdc, brush);
                            let old_pen = SelectObject(hdc, pen);
                            Rectangle(hdc, x, y, x + w, y + h);
                            SelectObject(hdc, old_pen);
                            SelectObject(hdc, old_brush);
                            DeleteObject(pen);
                            DeleteObject(brush);
                        }
                        let (wx, wy, ww, wh) = frame.photo_window_mm(
                            layer.x_mm,
                            layer.y_mm,
                            layer.width_mm,
                            layer.height_mm,
                            layer.rotation_quarter,
                        );
                        (map_x(wx), map_y(wy), map_w(ww), map_h(wh))
                    } else {
                        (x, y, w, h)
                    };

                    let style_key = layer.style.image_pixel_cache_key(
                        layer.width_mm,
                        layer.height_mm,
                        layer.polaroid.is_some(),
                    );
                    let key = (
                        *asset_id,
                        crop_cache_key(layer.crop),
                        layer.color.cache_key(),
                        layer.orientation_cache_key(),
                        style_key,
                    );
                    if let Some(dib) = dib_cache.get(&key) {
                        let bmi = BITMAPINFO {
                            bmiHeader: BITMAPINFOHEADER {
                                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                biWidth: dib.width,
                                // Negatif = top-down DIB agar gambar tidak terbalik vertikal
                                biHeight: -dib.height,
                                biPlanes: 1,
                                biBitCount: 32,
                                biCompression: BI_RGB,
                                biSizeImage: 0,
                                biXPelsPerMeter: 0,
                                biYPelsPerMeter: 0,
                                biClrUsed: 0,
                                biClrImportant: 0,
                            },
                            bmiColors: [windows_sys::Win32::Graphics::Gdi::RGBQUAD {
                                rgbBlue: 0,
                                rgbGreen: 0,
                                rgbRed: 0,
                                rgbReserved: 0,
                            }],
                        };
                        unsafe {
                            StretchDIBits(
                                hdc,
                                ix,
                                iy,
                                iw,
                                ih,
                                0,
                                0,
                                dib.width,
                                dib.height,
                                dib.bgra_bytes.as_ptr().cast(),
                                &bmi,
                                DIB_RGB_COLORS,
                                SRCCOPY,
                            );
                        }
                    }

                    // Cetak caption di dagu bawah Polaroid
                    if let Some(frame) = &layer.polaroid
                        && !frame.caption.trim().is_empty()
                    {
                        let (cx, cy, cw, ch) = frame.caption_rect_mm(
                            layer.x_mm,
                            layer.y_mm,
                            layer.width_mm,
                            layer.height_mm,
                            layer.rotation_quarter,
                        );
                        let cap_h_px = map_h(ch);
                        let font_px = (f64::from(frame.caption_font_size_pt) / 72.0
                            * f64::from(paper.dpi_y)
                            * placement.scale)
                            .round() as i32;
                        let top_pad = ((cap_h_px - font_px) / 2).max(0);
                        let cap_data = TextLayerData {
                            content: frame.caption.trim().to_owned(),
                            font_family: frame.caption_font_family.clone(),
                            font_style: "Regular".to_owned(),
                            font_size_pt: frame.caption_font_size_pt,
                            bold: false,
                            italic: false,
                            color: frame.caption_color,
                            alignment: frame.caption_align,
                        };
                        unsafe {
                            draw_gdi_text_layer(
                                hdc,
                                map_x(cx),
                                map_y(cy) + top_pad,
                                map_w(cw),
                                &cap_data,
                                paper.dpi_y,
                                placement.scale,
                            );
                        }
                    }

                    unsafe {
                        draw_gdi_layer_style_stroke(
                            hdc,
                            x,
                            y,
                            w,
                            h,
                            &layer.style,
                            layer.width_mm,
                            layer.height_mm,
                            placement.scale * px_per_mm_x,
                            placement.scale * px_per_mm_y,
                        );
                    }
                }
                LayerKind::Text(text_data) => unsafe {
                    draw_gdi_text_layer_styled(
                        hdc,
                        x,
                        y,
                        w,
                        text_data,
                        &layer.style,
                        paper.dpi_y,
                        placement.scale,
                        placement.scale * px_per_mm_x,
                        placement.scale * px_per_mm_y,
                    );
                },
                LayerKind::Placeholder { .. } => {
                    // Placeholder kosong hanya panduan di kanvas, tidak dicetak ke printer.
                }
            }
        }

        // 2. Gambar garis potong vektor jika aktif
        if options.include_cut_marks {
            let line_w_px = ((f64::from(document.cut_marks.line_width_pt) / 72.0)
                * f64::from(paper.dpi_x)
                * placement.scale)
                .round()
                .max(1.0) as i32;
            let pen = unsafe { CreatePen(PS_SOLID, line_w_px, rgb_colorref(55, 55, 55)) };
            if !pen.is_null() {
                let old_pen = unsafe { SelectObject(hdc, pen) };
                let mark_x = (document.cut_marks.mark_length_mm * placement.scale * px_per_mm_x)
                    .round()
                    .max(2.0) as i32;
                let mark_y = (document.cut_marks.mark_length_mm * placement.scale * px_per_mm_y)
                    .round()
                    .max(2.0) as i32;

                let draw_seg = |x1: i32, y1: i32, x2: i32, y2: i32| unsafe {
                    MoveToEx(hdc, x1, y1, ptr::null_mut());
                    LineTo(hdc, x2, y2);
                };

                for layer in &document.layers {
                    if !layer.visible || !layer.is_image() {
                        continue;
                    }
                    let x1 = map_x(layer.x_mm);
                    let y1 = map_y(layer.y_mm);
                    let x2 = map_x(layer.x_mm + layer.width_mm);
                    let y2 = map_y(layer.y_mm + layer.height_mm);

                    match options.cut_marks_style {
                        CutMarksStyle::FullOutline => {
                            draw_seg(x1, y1, x2, y1);
                            draw_seg(x2, y1, x2, y2);
                            draw_seg(x2, y2, x1, y2);
                            draw_seg(x1, y2, x1, y1);
                        }
                        CutMarksStyle::CornerMarks => {
                            // Kiri-atas
                            draw_seg(x1 - mark_x, y1, x1, y1);
                            draw_seg(x1, y1 - mark_y, x1, y1);
                            // Kanan-atas
                            draw_seg(x2, y1, x2 + mark_x, y1);
                            draw_seg(x2, y1 - mark_y, x2, y1);
                            // Kiri-bawah
                            draw_seg(x1 - mark_x, y2, x1, y2);
                            draw_seg(x1, y2, x1, y2 + mark_y);
                            // Kanan-bawah
                            draw_seg(x2, y2, x2 + mark_x, y2);
                            draw_seg(x2, y2, x2, y2 + mark_y);
                        }
                    }
                }

                unsafe {
                    SelectObject(hdc, old_pen);
                    DeleteObject(pen);
                }
            }
        }
    }

    fn blend_over_white(rgba: [u8; 4], alpha: f32) -> u32 {
        let a = alpha.clamp(0.0, 1.0);
        let r = (f32::from(rgba[0]) * a + 255.0 * (1.0 - a)).round() as u8;
        let g = (f32::from(rgba[1]) * a + 255.0 * (1.0 - a)).round() as u8;
        let b = (f32::from(rgba[2]) * a + 255.0 * (1.0 - a)).round() as u8;
        rgb_colorref(r, g, b)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_gdi_layer_style_underlay(
        hdc: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        style: &LayerStyle,
        width_mm: f64,
        height_mm: f64,
        px_per_mm_x: f64,
        px_per_mm_y: f64,
    ) {
        let cr_mm = style.clamped_corner_radius_mm(width_mm, height_mm);
        let rx_base = (cr_mm * px_per_mm_x).round() as i32;
        let ry_base = (cr_mm * px_per_mm_y).round() as i32;

        if style.drop_shadow.is_visible() {
            let (dx_mm, dy_mm) = style.drop_shadow.offset_mm();
            let dx = (dx_mm * px_per_mm_x).round() as i32;
            let dy = (dy_mm * px_per_mm_y).round() as i32;
            let blur_x = (style.drop_shadow.blur_mm * px_per_mm_x).round() as i32;
            let blur_y = (style.drop_shadow.blur_mm * px_per_mm_y).round() as i32;
            let steps = if blur_x.max(blur_y) <= 1 { 1 } else { 4 };
            let base_a = style.drop_shadow.opacity
                * style.opacity.clamp(0.0, 1.0)
                * (f32::from(style.drop_shadow.color[3]) / 255.0);
            unsafe {
                let null_pen = CreatePen(PS_NULL, 0, 0);
                let old_pen = SelectObject(hdc, null_pen);
                for i in (0..steps).rev() {
                    let t = (i + 1) as f32 / steps as f32;
                    let ex = (blur_x as f32 * t).round() as i32;
                    let ey = (blur_y as f32 * t).round() as i32;
                    let step_a = if steps == 1 {
                        base_a
                    } else {
                        base_a * (1.0 - t * 0.72)
                    };
                    let brush = CreateSolidBrush(blend_over_white(style.drop_shadow.color, step_a));
                    let old_brush = SelectObject(hdc, brush);
                    RoundRect(
                        hdc,
                        x + dx - ex,
                        y + dy - ey,
                        x + dx + w + ex,
                        y + dy + h + ey,
                        (rx_base + ex).max(0) * 2,
                        (ry_base + ey).max(0) * 2,
                    );
                    SelectObject(hdc, old_brush);
                    DeleteObject(brush);
                }
                SelectObject(hdc, old_pen);
                DeleteObject(null_pen);
            }
        }

        if style.outer_glow.is_visible() {
            let gx = (style.outer_glow.size_mm * px_per_mm_x).round().max(1.0) as i32;
            let gy = (style.outer_glow.size_mm * px_per_mm_y).round().max(1.0) as i32;
            let steps = 4;
            let base_a = style.outer_glow.opacity
                * style.opacity.clamp(0.0, 1.0)
                * (f32::from(style.outer_glow.color[3]) / 255.0);
            unsafe {
                let null_pen = CreatePen(PS_NULL, 0, 0);
                let old_pen = SelectObject(hdc, null_pen);
                for i in (0..steps).rev() {
                    let t = (i + 1) as f32 / steps as f32;
                    let ex = (gx as f32 * t).round() as i32;
                    let ey = (gy as f32 * t).round() as i32;
                    let step_a = base_a * (1.0 - t * 0.72);
                    let brush = CreateSolidBrush(blend_over_white(style.outer_glow.color, step_a));
                    let old_brush = SelectObject(hdc, brush);
                    RoundRect(
                        hdc,
                        x - ex,
                        y - ey,
                        x + w + ex,
                        y + h + ey,
                        (rx_base + ex).max(0) * 2,
                        (ry_base + ey).max(0) * 2,
                    );
                    SelectObject(hdc, old_brush);
                    DeleteObject(brush);
                }
                SelectObject(hdc, old_pen);
                DeleteObject(null_pen);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_gdi_layer_style_stroke(
        hdc: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        style: &LayerStyle,
        width_mm: f64,
        height_mm: f64,
        px_per_mm_x: f64,
        px_per_mm_y: f64,
    ) {
        if !style.stroke.is_visible() {
            return;
        }
        let sw_px = (style.stroke.width_mm * ((px_per_mm_x + px_per_mm_y) * 0.5))
            .round()
            .max(1.0) as i32;
        let inset = match style.stroke.position {
            StrokePosition::Inside => sw_px / 2,
            StrokePosition::Center => 0,
            StrokePosition::Outside => -(sw_px / 2),
        };
        let cr_mm = style.clamped_corner_radius_mm(width_mm, height_mm);
        let rx = ((cr_mm * px_per_mm_x).round() as i32 - inset).max(0);
        let ry = ((cr_mm * px_per_mm_y).round() as i32 - inset).max(0);
        let sa = style.stroke.opacity
            * style.opacity.clamp(0.0, 1.0)
            * (f32::from(style.stroke.color[3]) / 255.0);
        unsafe {
            let pen = CreatePen(PS_SOLID, sw_px, blend_over_white(style.stroke.color, sa));
            let old_pen = SelectObject(hdc, pen);
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            RoundRect(
                hdc,
                x + inset,
                y + inset,
                x + w - inset,
                y + h - inset,
                rx * 2,
                ry * 2,
            );
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(pen);
        }
    }

    unsafe fn draw_gdi_text_layer(
        hdc: HDC,
        x_px: i32,
        y_px: i32,
        w_px: i32,
        text: &TextLayerData,
        dpi_y: u32,
        scale: f64,
    ) {
        let px_per_mm = f64::from(dpi_y) / MM_PER_INCH * scale;
        unsafe {
            draw_gdi_text_layer_styled(
                hdc,
                x_px,
                y_px,
                w_px,
                text,
                &LayerStyle::default(),
                dpi_y,
                scale,
                px_per_mm,
                px_per_mm,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_gdi_text_layer_styled(
        hdc: HDC,
        x_px: i32,
        y_px: i32,
        w_px: i32,
        text: &TextLayerData,
        style: &LayerStyle,
        dpi_y: u32,
        scale: f64,
        px_per_mm_x: f64,
        px_per_mm_y: f64,
    ) {
        let font_pt = f64::from(text.font_size_pt.max(6.0)) * scale;
        let height_px = -((font_pt / 72.0) * f64::from(dpi_y)).round().max(6.0) as i32;
        let catalog = crate::core::system_fonts::system_font_catalog();
        let resolved = catalog.resolve_face(&text.font_family, &text.font_style);
        let (gdi_name, weight, italic) = if let Some(face) = resolved {
            (
                face.gdi_family.as_str(),
                i32::from(face.weight),
                u32::from(face.is_italic),
            )
        } else {
            (
                text.font_family.as_str(),
                if text.bold {
                    FW_BOLD as i32
                } else {
                    FW_NORMAL as i32
                },
                u32::from(text.italic),
            )
        };
        let face_w = to_wide_null(gdi_name);

        let font = unsafe {
            CreateFontW(
                height_px,
                0,
                0,
                0,
                weight,
                italic,
                0,
                0,
                u32::from(DEFAULT_CHARSET),
                u32::from(OUT_DEFAULT_PRECIS),
                u32::from(CLIP_DEFAULT_PRECIS),
                u32::from(ANTIALIASED_QUALITY),
                u32::from(DEFAULT_PITCH | FF_DONTCARE),
                face_w.as_ptr(),
            )
        };
        if font.is_null() {
            return;
        }

        let old_font = unsafe { SelectObject(hdc, font) };
        let align_flag = match text.alignment {
            TextAlign::Left => TA_TOP | TA_LEFT,
            TextAlign::Center => TA_TOP | TA_CENTER,
            TextAlign::Right => TA_TOP | TA_RIGHT,
        };
        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextAlign(hdc, align_flag);
        }

        let line_height_px = ((-height_px) as f64 * 1.28).round() as i32;
        let anchor_x = match text.alignment {
            TextAlign::Left => x_px,
            TextAlign::Center => x_px + w_px / 2,
            TextAlign::Right => x_px + w_px,
        };
        let lines: Vec<(i32, Vec<u16>)> = text
            .content
            .split('\n')
            .enumerate()
            .filter(|(_, line)| !line.is_empty())
            .map(|(idx, line)| {
                (
                    y_px + (idx as i32) * line_height_px,
                    OsStr::new(line).encode_wide().collect(),
                )
            })
            .collect();

        let draw_pass = |ox: i32, oy: i32, colorref: u32| unsafe {
            SetTextColor(hdc, colorref);
            for (dy, wide) in &lines {
                TextOutW(
                    hdc,
                    anchor_x + ox,
                    *dy + oy,
                    wide.as_ptr(),
                    wide.len() as i32,
                );
            }
        };

        let layer_op = style.opacity.clamp(0.0, 1.0);

        // 1. Drop Shadow huruf
        if style.drop_shadow.is_visible() {
            let (dx_mm, dy_mm) = style.drop_shadow.offset_mm();
            let dx = (dx_mm * px_per_mm_x).round() as i32;
            let dy = (dy_mm * px_per_mm_y).round() as i32;
            let a = style.drop_shadow.opacity
                * layer_op
                * (f32::from(style.drop_shadow.color[3]) / 255.0);
            draw_pass(dx, dy, blend_over_white(style.drop_shadow.color, a));
        }

        // 2. Outer Glow huruf
        if style.outer_glow.is_visible() {
            let rx = (style.outer_glow.size_mm * px_per_mm_x).round().max(1.0);
            let ry = (style.outer_glow.size_mm * px_per_mm_y).round().max(1.0);
            let a = style.outer_glow.opacity
                * layer_op
                * (f32::from(style.outer_glow.color[3]) / 255.0)
                * 0.55;
            let col = blend_over_white(style.outer_glow.color, a);
            for d in 0..12 {
                let ang = std::f64::consts::TAU * (f64::from(d) / 12.0);
                draw_pass(
                    (ang.cos() * rx).round() as i32,
                    (ang.sin() * ry).round() as i32,
                    col,
                );
            }
        }

        // 3. Stroke kontur huruf
        if style.stroke.is_visible() {
            let factor = match style.stroke.position {
                StrokePosition::Outside => 1.0,
                StrokePosition::Center => 0.55,
                StrokePosition::Inside => 0.35,
            };
            let rx = (style.stroke.width_mm * factor * px_per_mm_x)
                .round()
                .max(1.0);
            let ry = (style.stroke.width_mm * factor * px_per_mm_y)
                .round()
                .max(1.0);
            let a = style.stroke.opacity * layer_op * (f32::from(style.stroke.color[3]) / 255.0);
            let col = blend_over_white(style.stroke.color, a);
            for d in 0..16 {
                let ang = std::f64::consts::TAU * (f64::from(d) / 16.0);
                draw_pass(
                    (ang.cos() * rx).round() as i32,
                    (ang.sin() * ry).round() as i32,
                    col,
                );
            }
        }

        // 4. Isi huruf utama
        let eff = style.effective_text_rgba(text.color);
        let fill_a = f32::from(eff[3]) / 255.0;
        draw_pass(0, 0, blend_over_white(eff, fill_a));

        unsafe {
            SelectObject(hdc, old_font);
            DeleteObject(font);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a4_printer_info() -> PrinterPaperInfo {
        PrinterPaperInfo {
            paper_width_mm: 210.0,
            paper_height_mm: 297.0,
            printable_offset_x_mm: 3.0,
            printable_offset_y_mm: 3.0,
            printable_width_mm: 204.0,
            printable_height_mm: 291.0,
            dpi_x: 600,
            dpi_y: 600,
        }
    }

    #[test]
    fn cetak_skala_100_tengah_dan_offset_akurat_dalam_mm() {
        let paper = a4_printer_info();
        let opts = PrintJobOptions {
            printer_name: "Uji".to_owned(),
            copies: 1,
            scale_mode: PrintScaleMode::ActualSize100,
            position_mode: PrintPositionMode::CenterOnPaper,
            offset_x_mm: 2.5,
            offset_y_mm: -1.5,
            include_cut_marks: true,
            cut_marks_style: CutMarksStyle::CornerMarks,
            devmode_bytes: None,
        };

        // Dokumen A5 (148 x 210 mm) dicetak 100% di tengah kertas A4 (210 x 297 mm) + offset
        let place = compute_print_placement_mm(148.0, 210.0, &paper, &opts);
        assert!((place.scale - 1.0).abs() < 1e-6);
        assert!((place.origin_x_mm - ((210.0 - 148.0) / 2.0 + 2.5)).abs() < 1e-6);
        assert!((place.origin_y_mm - ((297.0 - 210.0) / 2.0 - 1.5)).abs() < 1e-6);
        assert!((place.rendered_width_mm - 148.0).abs() < 1e-6);
        assert!((place.rendered_height_mm - 210.0).abs() < 1e-6);
    }

    #[test]
    fn cetak_pas_area_cetak_mengecilkan_dokumen_besar_secara_proporsional() {
        let paper = a4_printer_info();
        let opts = PrintJobOptions {
            printer_name: "Uji".to_owned(),
            copies: 2,
            scale_mode: PrintScaleMode::FitPrintableArea,
            position_mode: PrintPositionMode::CenterOnPaper,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            include_cut_marks: false,
            cut_marks_style: CutMarksStyle::CornerMarks,
            devmode_bytes: None,
        };

        // Dokumen A3 (297 x 420 mm) dipaskan ke area cetak A4 (204 x 291 mm)
        let place = compute_print_placement_mm(297.0, 420.0, &paper, &opts);
        let expected_scale = (204.0_f64 / 297.0).min(291.0 / 420.0);
        assert!((place.scale - expected_scale).abs() < 1e-6);
        assert!(place.rendered_width_mm <= paper.printable_width_mm + 1e-6);
        assert!(place.rendered_height_mm <= paper.printable_height_mm + 1e-6);
        assert!(paper.document_exceeds_paper(297.0, 420.0));
        assert!(!paper.document_exceeds_paper(210.0, 297.0));
    }

    #[test]
    fn deteksi_area_cetak_terpotong_dan_jangkar_9_titik_akurat() {
        let paper = a4_printer_info();
        let mut doc = Document::default();
        // Tambahkan 1 layer teks aman di dalam margin (x=20..80, y=20..40)
        doc.layers.push(crate::core::document::Layer {
            id: crate::core::document::LayerId(1),
            name: "Judul".to_owned(),
            kind: crate::core::document::LayerKind::Text(
                crate::core::text::TextLayerData::default(),
            ),
            visible: true,
            locked: false,
            keep_aspect_ratio: true,
            x_mm: 20.0,
            y_mm: 20.0,
            width_mm: 60.0,
            height_mm: 20.0,
            crop: crate::core::crop::CropRect::full(),
            color: crate::core::color::ColorAdjustments::neutral(),
            rotation_quarter: 0,
            flip_h: false,
            flip_v: false,
            polaroid: None,
            label_color: crate::core::document::LayerLabelColor::None,
            style: crate::core::effects::LayerStyle::default(),
        });

        let mut opts = PrintJobOptions::for_document(&doc, "Uji".to_owned());
        let place_ok = compute_print_placement_mm(doc.width_mm(), doc.height_mm(), &paper, &opts);
        assert!(!artwork_reaches_unprintable_margin(&doc, &paper, &place_ok));

        // Geser -25 mm ke kiri -> layer masuk margin kiri printer -> harus muncul peringatan!
        opts.offset_x_mm = -25.0;
        let place_cut = compute_print_placement_mm(doc.width_mm(), doc.height_mm(), &paper, &opts);
        assert!(artwork_reaches_unprintable_margin(&doc, &paper, &place_cut));

        // Uji skala kustom 50% + jangkar kanan-bawah (2, 2)
        opts.offset_x_mm = 0.0;
        opts.scale_mode = PrintScaleMode::CustomPercent(50.0);
        opts.position_mode = PrintPositionMode::Anchor(2, 2);
        let place_br = compute_print_placement_mm(doc.width_mm(), doc.height_mm(), &paper, &opts);
        assert!((place_br.scale - 0.5).abs() < 1e-6);
        assert!((place_br.origin_x_mm - 105.0).abs() < 1e-6);
        assert!((place_br.origin_y_mm - 148.5).abs() < 1e-6);
    }

    #[test]
    fn klasifikasi_status_printer_windows_offline_ready_paused_dan_error() {
        assert_eq!(classify_win32_printer_status(0, 0, 0), PrinterStatus::Ready);
        assert_eq!(
            classify_win32_printer_status(0, 0x0100_0000, 0),
            PrinterStatus::Idle
        );
        assert_eq!(
            classify_win32_printer_status(0x0000_0400, 0, 0),
            PrinterStatus::Offline
        );
        assert_eq!(
            classify_win32_printer_status(0, 0x0000_0080, 0),
            PrinterStatus::Offline
        );
        assert_eq!(
            classify_win32_printer_status(0, 0x0000_0001, 0),
            PrinterStatus::Paused
        );
        assert_eq!(
            classify_win32_printer_status(0, 0x0000_0400, 2),
            PrinterStatus::Printing { jobs: 2 }
        );
        assert_eq!(
            classify_win32_printer_status(0, 0x0000_0010, 0),
            PrinterStatus::PaperOut
        );
        assert!(PrinterStatus::NotConnected.is_unavailable());
        assert!(PrinterStatus::Offline.is_unavailable());
        assert!(!PrinterStatus::Ready.is_unavailable());
        assert!(!PrinterStatus::Idle.is_unavailable());
    }
}
