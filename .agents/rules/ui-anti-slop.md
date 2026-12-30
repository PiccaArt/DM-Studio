---
description: Aturan Anti-Slop UI khusus DM Studio agar antarmuka selalu tenang, presisi, profesional (gaya Photoshop/CorelDRAW), mendukung Tema Gelap/Terang, dan bebas desain norak ala AI generik.
---

# Anti-Slop UI — DM Studio

DM Studio adalah aplikasi desktop kerja harian (8+ jam/hari) untuk menata & mencetak foto. Foto dan kanvas adalah bintang utamanya — antarmuka harus tenang, netral, konsisten, dan presisi.

## 1. Palet Warna Ketat (`src/ui/theme.rs`)
- **Wajib** mengambil seluruh warna permukaan, border, teks, dan aksen dari `theme::palette()`.
- **Dilarang** hardcode `Color32::from_rgb(...)` baru untuk komponen UI, warna neon/ungu/pink/gradien "AI generik", atau aksen warna-warni ramai.
- **Aksen Amber/Emas** hanya dipakai hemat untuk penanda aktif utama (tab aktif, tombol fokus, pilihan aktif) — bukan untuk mewarnai blok penuh secara berlebihan.
- **Wajib uji logika untuk 2 tema**: pastikan setiap elemen baru (termasuk kotak preview/thumbnail *two-tone*) tetap jelas, kontras, dan tidak tenggelam di **Antigravity Neutral Dark** maupun **Studio Light**.

## 2. Estetika Tenang & Bebas Dekorasi Palsu
- **Tanpa nested-card berlebihan**: hindari kartu di dalam kartu, border ganda, atau kotak pembungkus yang tidak memberi hierarki nyata.
- **Tanpa teks ramai di atas kanvas**: placeholder, bingkai, dan area kerja harus bersih — cukup garis bantu halus dan ikon minimalis bila perlu.
- **Tanpa gerakan/popup mengganggu**: elemen melayang di atas foto atau animasi kamera otomatis (auto-zoom maju-mundur) default-nya **MATI** dan hanya aktif jika diminta pengguna (toggle di menu `Tampilan` atau tombol manual 1-klik).
- **Status jujur, bukan tempelan**: jangan pernah menampilkan label status palsu/statis (misalnya status printer wajib membaca kondisi nyata sistem).

## 3. Keseragaman Ukuran & Presisi Tata Letak
- **Tinggi & radius seragam**: tombol footer dialog wajib memakai `theme::DIALOG_BTN_HEIGHT` (`30 px`), tombol bar opsi memakai `theme::BAR_BTN_HEIGHT` (`24 px`), radius memakai `theme::CONTROL_RADIUS` / `theme::CARD_RADIUS`.
- **Ikon & teks presisi**: ikon `egui-phosphor` harus proporsional terhadap tombol tetangganya dan sejajar vertikal (`Align2::LEFT_CENTER` / `horizontal_centered`).
- **Dialog ringkas & panel terkendali**: jaga proporsi dialog modal tetap ringkas (tidak kepanjangan/kosong melompong), dan pastikan panel sisi kanan ter-clip rapi agar tidak melebar otomatis atau sulit diperkecil.

## 4. Sentralisasi 4 Bahasa Tanpa Hardcode
- **Nol teks hardcode** di UI: setiap label, judul, tombol, dropdown, tooltip, dan pesan footer wajib menggunakan `tr("...")` dan langsung didaftarkan ke **ke-4 file** (`lang/ID.ini`, `lang/EN.ini`, `lang/KR.ini`, `lang/CHN.ini`).
- **Bahasa murni**: jangan mencampur bahasa (mis. istilah Indonesia tersisa saat bahasa `EN`/`KR`/`CHN` aktif).
- **Ringkas & lugas**: hindari teks klise, instruksi panjang bertele-tele, atau pengulangan label.
