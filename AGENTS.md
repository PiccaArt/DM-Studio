# AGENTS.md: Editor Cetak Foto

## Tujuan
Aplikasi desktop Windows untuk menata dan mencetak foto. Tampilan mirip Photoshop, fiturnya minimal.

## Komunikasi
- Jawab dan jelaskan dalam Bahasa Indonesia yang sederhana.
- Pemilik proyek bukan ahli Rust. Sertakan cara menjalankan dan cara mengetes.

## Teknologi
- Rust stable, eframe/egui, image, rayon, rfd, serde.
- egui-phosphor untuk semua ikon (versinya harus cocok dengan versi egui). Sertakan lisensinya.
- arboard untuk membaca gambar dari clipboard.
- Tambah dependensi lain hanya setelah menjelaskan alasannya.

## Struktur
- `src/core/`: dokumen, layer, olah gambar, ekspor. Tidak boleh bergantung pada egui.
- `src/ui/`: toolbar kiri, kanvas tengah, panel properti dan layer di kanan, dialog.

## Aturan wajib
- Posisi dan ukuran disimpan dalam milimeter. Piksel = mm / 25.4 * DPI.
- Foto asli tidak pernah diubah.
- Semua perubahan dokumen lewat sistem command (persiapan undo/redo).
- Preview memakai gambar yang diperkecil, ekspor memakai resolusi penuh.
- Proses berat berjalan di thread terpisah.
- Hindari `unwrap()`. Tampilkan pesan error kepada pengguna.

## Toolbar
Ikon egui-phosphor, setiap tombol punya tooltip sesuai bahasa aktif.

## Anti-Slop UI (Wajib — lihat `.agents/rules/ui-anti-slop.md`)
- Semua warna UI wajib dari `src/ui/theme.rs` (`theme::palette()`), dilarang hardcode warna norak/gradien AI generik, wajib kontras rapi di tema Gelap & Terang.
- Gaya studio tenang ala Photoshop/CorelDRAW: tanpa kartu bertumpuk berlebihan, tanpa teks ramai di atas kanvas/placeholder, tanpa animasi/bar melayang yang memaksa muncul (default MATI, opsional via menu Tampilan).
- Tinggi tombol (`DIALOG_BTN_HEIGHT` / `BAR_BTN_HEIGHT`), ukuran ikon, radius sudut, dan perataan vertikal ikon–teks wajib seragam & presisi.
- Nol teks UI hardcode: setiap teks baru wajib pakai `tr("...")` dan masuk ke 4 bahasa (`lang/ID.ini`, `lang/EN.ini`, `lang/KR.ini`, `lang/CHN.ini`).
- Indikator/status (mis. printer) wajib membaca data nyata, bukan teks tempelan.

## Tempel gambar (fitur penting)
- Ctrl+V dan menu Edit > Tempel menambahkan gambar clipboard sebagai layer baru di tengah kertas.
- Dukung gambar yang disalin (WhatsApp Desktop/Web, browser, screenshot) dan file gambar yang disalin dari File Explorer (boleh lebih dari satu).
- Perhatikan: egui bisa hanya meneruskan Ctrl+V untuk teks. Pastikan pintasan tetap jalan saat clipboard berisi gambar.
- Saat sedang mengetik di kotak teks, Ctrl+V menempel teks seperti biasa.
- Jika clipboard tidak berisi gambar, tampilkan pesan yang jelas.
- Gambar tempelan disimpan ikut di file proyek.

## Pintasan keyboard (gaya Photoshop)
Semua fitur harus bisa dipakai lewat keyboard.

| Aksi | Pintasan |
|---|---|
| Baru / Buka / Simpan / Simpan Sebagai | Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S |
| Ekspor PDF / Cetak (saat fiturnya ada) | Ctrl+Shift+E / Ctrl+P |
| Undo / Redo | Ctrl+Z / Ctrl+Shift+Z atau Ctrl+Y |
| Salin / Potong / Tempel / Duplikat layer | Ctrl+C / Ctrl+X / Ctrl+V / Ctrl+J |
| Ubah ukuran bebas | Ctrl+T |
| Pindah / Geser / Crop / Kecerahan / Teks / Zoom | V / H / C / B / T / Z |
| Geser sementara | tahan Spasi |
| Zoom masuk / keluar / pas layar / 100% | Ctrl++ / Ctrl+- / Ctrl+0 / Ctrl+1 |
| Geser layer 1 mm / 10 mm | Panah / Shift+Panah |
| Hapus layer | Delete |
| Terapkan / Batal | Enter / Esc |

- Semua pintasan didefinisikan di satu file, `src/ui/shortcuts.rs`.
- Tombol satu huruf tidak aktif saat sedang mengetik teks.
- Tampilkan pintasan di menu dan tooltip.
- Setiap fitur baru wajib langsung diberi pintasan.

## Ukuran kertas (mm)
A5 148x210, A4 210x297, A3 297x420, Letter 215.9x279.4, F4/Folio 215x330, custom. DPI bawaan 300.

## Tahapan
1. Dialog Dokumen Baru (kertas, orientasi, margin, DPI) dan kanvas (zoom, geser).
2. Impor foto (buka file dan tempel dari clipboard) sebagai layer, pindah dan ubah ukuran.
3. Crop dengan rasio 2R, 3R, 4R, 5R, pas foto 2x3, 3x4, 4x6 cm.
4. Kecerahan, kontras, saturasi.
5. Alat teks.
6. Susun otomatis, garis potong, ekspor PDF ukuran asli.
7. Undo/redo, simpan dan buka proyek.

## Cara kerja
- Kerjakan hanya tahap yang diminta.
- Buat rencana dulu dan tunggu persetujuan.
- Selama pengerjaan / revisi bertahap: cukup verifikasi dengan `cargo test` saja (lalu pengguna tes langsung dengan `cargo run`), tanpa build rilis `.exe`.
- Setelah pengguna menyatakan hasil sudah oke / siap commit & push: baru jalankan pengecekan lengkap `cargo fmt`, `cargo clippy`, dan `cargo test`.
- Build `.exe` rilis & Installer hanya dijalankan saat siap rilis versi baru (atau otomatis lewat GitHub Actions saat push tag `v*`).
- Buat unit test untuk konversi mm ke piksel dan susun otomatis.
