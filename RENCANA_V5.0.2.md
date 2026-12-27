# Rencana Pengembangan DM Studio v5.0.2

Dokumen ini menjadi panduan bertahap untuk rilis **DM Studio v5.0.2** (*PT. Diamond Inti Solusindo*). Setiap tahap tetap mengikuti aturan wajib `AGENTS.md`: satuan milimeter, non-destruktif (foto asli tidak pernah diubah), semua perubahan lewat `CommandManager` (Undo/Redo), proses berat di thread terpisah, 4 bahasa (`ID`/`EN`/`KR`/`CHN`), dukungan Tema Gelap/Terang, serta lolos `cargo fmt`, `cargo clippy`, dan `cargo test`.

---

## Tahap 1 — Quick Wins & Fondasi Rilis v5.0.2
- [ ] **Jendela Auto-Maximize saat Pertama Kali Dibuka**:
  - Tambahkan `.with_maximized(true)` pada `ViewportBuilder` di `src/main.rs` agar DM Studio langsung terbuka penuh (layar penuh rapi) saat diklik ganda, tetap dengan `min_inner_size([860.0, 560.0])` saat di-restore.
- [ ] **Siapkan Klik Kanan di Panel Layer**:
  - Tambahkan menu klik kanan pada setiap baris kartu Layer di `src/ui/panels.rs` (selain klik kanan di kanvas yang sudah ada) untuk akses cepat ke **Blending Options...**, Duplikat, Kunci, Urutan Layer, dan Hapus.
- [ ] **Perbarui Nomor Versi ke `5.0.2`** (dilakukan menjelang rilis):
  - `Cargo.toml`, `build.rs` (`VERSIONINFO`), `src/ui/about_dialog.rs`, `installer/dm_studio.iss`, dan `README.md`.

---

## Tahap 2 — Halaman Editor **Blending Options** (Gaya Editor Foto Profesional)
Dapat dibuka lewat **Klik Kanan di Panel Layer → `Blending Options...`** maupun **Klik Kanan foto/teks di Kanvas → `Blending Options...`**, serta dapat dicari lewat **Search Box (`Ctrl+K`)**.

### Arsitektur Data (`src/core/effects.rs` — bebas `egui`, tersimpan di `.dmps`)
Tambahkan struktur `LayerStyle` (dengan `#[serde(default)]` agar file `.dmps` lama tetap 100% kompatibel):
- **General / Blending**:
  - `opacity: f32` (`0.0..=1.0`, default `1.0`)
  - `blend_mode: BlendMode` (`Normal`, `Multiply`, `Screen`, `Overlay`, `Darken`, `Lighten`)
- **Stroke (Garis Tepi / Bingkai)**:
  - `enabled: bool`, `width_mm: f64`, `color: [u8; 4]`, `position: Inside | Center | Outside`
- **Drop Shadow (Bayangan Jatuh)**:
  - `enabled: bool`, `color: [u8; 4]`, `opacity: f32`, `angle_deg: f32`, `distance_mm: f64`, `blur_mm: f64`
- **Corner Radius (Sudut Membulat)**:
  - `radius_mm: f64` (non-destruktif, aman untuk foto & polaroid)
- **Color Overlay / Outer Glow** *(modular — mudah ditambah efek lanjutan sesuai kebutuhan)*:
  - `enabled: bool`, `color: [u8; 4]`, `opacity: f32`, `size_mm: f64`

### Antarmuka Dialog Modal (`src/ui/blending_options_dialog.rs`)
- Tata letak 2 kolom bersih ala dialog profesional:
  - **Kolom Kiri**: Daftar kategori efek dengan checkbox aktif/nonaktif (*Blending & Opacity*, *Stroke*, *Drop Shadow*, *Outer Glow*, *Color Overlay*, *Corner Radius*).
  - **Kolom Kanan**: Pengaturan detail kategori yang sedang diklik (slider halus, input `mm`, tombol pilih warna terhubung langsung ke **Color Picker 4 Mode**).
  - **Footer**: Checkbox `Pratinjau` (*Live Preview* langsung di kanvas), tombol **Reset Gaya**, tombol merah **Batal (Esc)**, dan tombol hijau **Terapkan (Enter)**.
- Seluruh perubahan tercatat dalam 1 langkah `DocumentCommand::SetLayerStyle` (mendukung Undo/Redo penuh) dan dirender identik saat **Ekspor PDF resolusi penuh** & **Cetak Printer**.

---

## Tahap 3 — Dukungan **Polaroid** & Template Bingkai Cetak
- [ ] **Model Bingkai Polaroid Non-Destruktif (`src/core/polaroid.rs`)**:
  - Preset ukuran standar studio dalam milimeter:
    - **Instax Mini** (`54 × 86 mm`, jendela foto `46 × 62 mm`, dagu bawah lebar khas Polaroid)
    - **Instax Square** (`72 × 86 mm`, jendela foto `62 × 62 mm`)
    - **Instax Wide** (`108 × 86 mm`, jendela foto `99 × 62 mm`)
    - **Polaroid Klasik** (`88 × 107 mm`, jendela foto `79 × 79 mm`)
    - **Polaroid 2R / Kustom** (atur lebar bingkai atas, samping, dan dagu bawah sendiri dalam mm).
  - Pilihan warna kertas bingkai Polaroid: **Putih Klasik**, **Krem Vintage**, **Hitam Elegan**, **Pastel** (atau pilih bebas lewat Color Picker).
  - **Caption / Teks di Dagu Polaroid** (opsional): ketik tanggal/ucapan langsung di area bawah bingkai dengan pilihan font & perataan.
- [ ] **Integrasi ke Placeholder & Template Welcome Screen**:
  - Tambahkan template siap pakai di **Welcome Screen → Template**:
    - *Polaroid Instax Mini di A4 (9 Slot)*
    - *Polaroid Klasik di A4 (4 Slot)*
    - *Polaroid Instax Square di A4 (6 Slot)*
  - Drag & drop foto dari File Explorer langsung ke slot Polaroid otomatis *cover-crop* proporsional dan merender bingkai Polaroid tajam di kanvas, PDF, maupun printer!

---

## Tahap 4 — **Minimalist Photo Effects** (Efek Foto Minimalis Non-Destruktif)
- [ ] **Preset Filter Minimalis 1-Klik (`src/core/effects.rs`)** dengan slider **Intensitas (`0–100%`)**:
  - **Original** (Asli)
  - **Soft Matte** (kontras lembut ala cetak estetik modern)
  - **Warm Film** (nuansa hangat halus)
  - **Cool Clean** (bersih, cerah, sejuk untuk pas foto/studio)
  - **Classic B&W** (hitam putih seimbang)
  - **High-Contrast Mono** (hitam putih tegas)
  - **Vintage Sepia** (coklat klasik lembut)
  - **Soft Vignette** (gelap halus di pinggir foto untuk fokus wajah)
- [ ] **Akses Cepat**:
  - Tersedia di Bar Opsi Alat saat alat **Warna (`B`)** aktif, menu **Foto**, klik kanan, dan Search Box (`Ctrl+K`).
  - Pratinjau cepat menggunakan gambar preview yang diperkecil; saat **Ekspor PDF** dan **Cetak**, efek diterapkan ke gambar resolusi penuh di thread terpisah.

---

## Tahap 5 — Integrasi Lengkap, Unit Test & Rilis `v5.0.2`
- [ ] Sinkronkan semua kunci terjemahan baru ke `lang/ID.ini`, `lang/EN.ini`, `lang/KR.ini`, dan `lang/CHN.ini`.
- [ ] Tambahkan seluruh fitur baru ke **Global Search Box (`Ctrl+K`)** dan **Pintasan Keyboard (`src/ui/shortcuts.rs`)**.
- [ ] Pastikan tampilan 100% rapi di **Obsidian Dark** maupun **Studio Light**.
- [ ] Buat unit test baru untuk:
  - Kalkulasi layout & dimensi milimeter bingkai Polaroid.
  - Serialisasi/deserialisasi `LayerStyle` (kompatibilitas mundur file `.dmps` v5.0.1).
  - Pemrosesan piksel efek minimalis & blending (tidak mengubah foto asli).
- [ ] Lolos `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test`.
- [ ] Rilis otomatis lewat GitHub Actions:
  ```powershell
  git add .
  git commit -m "Release DM Studio v5.0.2: Auto-Maximize, Blending Options, Polaroid & Minimalist Effects"
  git push origin main
  git tag v5.0.2
  git push origin v5.0.2
  ```
