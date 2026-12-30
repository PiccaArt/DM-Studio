(function () {
  'use strict';

  var REPO_API = 'https://api.github.com/repos/PiccaArt/DM-Studio/releases/latest';
  var FALLBACK_URL = 'https://github.com/PiccaArt/DM-Studio/releases/latest';

  var I18N = {
    id: {
      page_title: 'DM Studio | Tata Letak dan Cetak Foto Presisi untuk Windows',
      skip_to_content: 'Lompat ke konten utama',
      nav_features: 'Fitur',
      nav_workspace: 'Ruang Kerja',
      nav_formats: 'Format',
      nav_download: 'Unduh',
      menu_label: 'Menu',
      theme_light_short: 'Terang',
      theme_dark_short: 'Gelap',
      theme_to_light_aria: 'Ganti tema ke Studio Light',
      theme_to_dark_aria: 'Ganti tema ke Obsidian Dark',
      hero_line1: 'Cetak foto presisi.',
      hero_line2: 'Ukuran milimeter.',
      hero_subtitle: 'Aplikasi desktop Rust native untuk studio cetak foto Windows. Susun pas foto, bingkai Polaroid, koreksi warna non-destruktif, ekspor PDF 1:1, dan cetak langsung ke printer.',
      cta_installer: 'Unduh Installer Windows (.exe)',
      cta_portable: 'Portabel (.zip)',
      cta_portable_full: 'Unduh Versi Portabel (.zip)',
      release_loading: 'Memuat rilis terbaru dari GitHub...',
      release_loading_short: 'Memuat rilis...',
      release_error_strip: 'GitHub API tidak dapat dijangkau. Tombol tetap mengarah ke GitHub Releases terbaru.',
      release_error_msg: 'API GitHub tidak dapat dihubungi saat ini atau terkena batas permintaan sementara. Anda tetap dapat mengunduh versi terbaru langsung dari halaman GitHub Releases.',
      release_retry: 'Coba muat ulang',
      release_open_gh: 'Buka GitHub Releases',
      release_latest_prefix: 'Rilis terbaru',
      hero_inspect_aria: 'Perbesar tampilan ruang kerja DM Studio',
      hero_img_alt: 'Ruang kerja DM Studio tema Obsidian Dark menampilkan foto beresolusi tinggi pada kertas A4 lanskap dengan panel Histogram RGB real-time',
      hero_caption: 'Ruang kerja Obsidian Dark, penggaris sentimeter, dan Histogram RGB real-time. Klik untuk perbesar.',
      ch1_kicker: '01 / EDITOR ASET',
      ch1_title: 'Potong, efek, dan warna. Tanpa merusak aslinya.',
      ch1_body: 'Buka foto langsung dari baki Foto & Aset ke ruang kerja penuh. Sesuaikan Exposure, Contrast, Highlights, Shadows, Temperature, hingga Sharpness sambil menggeser tirai Before/After, lalu terapkan ke semua salinan di kanvas dalam satu klik.',
      ch1_proof: '10 efek visual · 11 slider manual · File asli tidak pernah berubah',
      ch1_inspect_aria: 'Perbesar Editor Aset DM Studio',
      ch2_kicker: '02 / PENGISIAN OTOMATIS',
      ch2_title: 'Impor sekali. Isi 36 slot pas foto dalam satu klik.',
      ch2_body: 'Kumpulkan semua foto pelanggan di panel Foto & Aset atau tempel langsung dari WhatsApp lewat Ctrl+V. Atur jumlah cetak (Qty) lalu tekan Auto-Fill untuk mengisi seluruh Placeholder kosong secara berurutan, lengkap dengan pencocokan rotasi otomatis.',
      ch2_proof: 'Auto-Fill · Rotasi 90° / 180° / 270° · 1 langkah Ctrl+Z',
      ch2_inspect_aria: 'Perbesar tampilan 36 pas foto Auto-Fill',
      ch3_kicker: '03 / CETAK & PRATINJAU',
      ch3_title: 'Cek batas printer sebelum tinta menyentuh kertas.',
      ch3_body: 'Periksa posisi dokumen terhadap batas margin fisik printer dalam pratinjau layar penuh dengan jangkar 9 titik. Di dialog Ctrl+P, status printer dibaca langsung dari spooler Windows agar printer yang offline langsung terlihat jelas.',
      ch3_tab_preview: 'Pratinjau Layar Penuh',
      ch3_tab_dialog: 'Dialog Cetak (Ctrl+P)',
      ch3_proof_preview: 'Jangkar 9 titik · Peringatan batas tak tercetak · Skala 100% mm',
      ch3_proof_dialog: 'Spooler Windows nyata: Ready · Idle · Offline · Ekspor PDF 1:1',
      ch3_inspect_aria: 'Perbesar tampilan Pratinjau Cetak',
      ch4_kicker: '04 / POLAROID & TEKS',
      ch4_title: 'Bingkai Polaroid siap potong. Ketik langsung di kertas.',
      ch4_body: 'Buat lembaran Polaroid 2R Studio, Instax Mini, Instax Square, Instax Wide, hingga Classic dengan warna kertas pilihan dan garis potong tipis 0,15 mm. Tulis catatan langsung di atas kanvas memakai font sistem Windows dengan pratinjau huruf asli.',
      ch4_proof: '6 preset Polaroid · 4 template A4 siap pakai · Font sistem .ttf / .otf',
      ch4_inspect_aria: 'Perbesar tampilan Polaroid dan Teks Langsung',
      ws_title: 'Alat studio lengkap. 12 tampilan nyata.',
      ws_body: 'Arahkan kursor ke tumpukan kartu untuk merentangkan seluruh 12 tangkapan layar aplikasi, lalu klik kartu mana saja untuk membuka pratinjau layar penuh.',
      ws_open_all: 'Buka pratinjau penuh',
      deck_spread: 'Rentangkan tumpukan',
      deck_stack: 'Rapatkan tumpukan',
      deck_hint: 'Arahkan kursor atau klik kartu mana saja untuk pratinjau penuh.',
      parity_title: 'Panel mengambang. Tema Gelap dan Terang setara.',
      parity_body: 'Lepaskan panel Layer, Foto, Warna, atau Transformasi ke posisi bebas, lalu ganti antara Obsidian Dark dan Studio Light dengan Ctrl+Shift+L.',
      parity_try_theme: 'Coba ganti tema halaman ini',
      parity_dark_note: 'Abu-abu karbon netral tanpa bias biru untuk koreksi warna akurat.',
      parity_light_note: 'Permukaan terang kontras tinggi untuk studio dengan pencahayaan kuat.',
      formats_title: 'Mendukung ukuran cetak yang Anda pakai. Menyimpan hasil yang Anda butuhkan.',
      formats_body: 'Semua posisi dan ukuran disimpan dalam milimeter (px = mm / 25,4 × DPI, bawaan 300 DPI). Pratinjau memakai thumbnail ringan agar kanvas tetap responsif, sementara PDF dan cetak dirender pada resolusi penuh.',
      fmt_paper_label: 'Ukuran kertas & foto',
      fmt_io_label: 'Impor, proyek & keluaran',
      fmt_custom: 'Kustom (mm/cm/m)',
      free_title: 'DM Studio gratis. Foto Anda tetap di komputer Anda.',
      free_body: 'Tanpa langganan, tanpa akun login, dan tanpa mengunggah foto pelanggan ke server mana pun. Berjalan sepenuhnya offline sebagai aplikasi Windows native yang dibangun dengan Rust.',
      download_title: 'Unduh untuk Windows 10 / 11 (64-bit)',
      pkg_inst_title: 'Windows Installer',
      pkg_inst_desc: 'Pemasangan standar dengan pintasan Start Menu, opsi ikon Desktop, dan asosiasi otomatis file proyek .dmps.',
      pkg_port_title: 'Versi Portabel',
      pkg_port_desc: 'Tanpa instalasi dan tanpa mengubah registri Windows. Ekstrak ke folder mana saja atau flashdisk, lalu jalankan DM Studio.exe.',
      pkg_detecting: 'Mendeteksi berkas terbaru...',
      pkg_fallback_note: 'Unduh langsung dari halaman GitHub Releases terbaru.',
      source_title: 'Bangun dari kode sumber',
      source_desc: 'Memerlukan Rust stable (Windows MSVC toolchain).',
      footer_company: 'Dikembangkan oleh PT. Diamond Inti Solusindo, Semarang, Jawa Tengah, Indonesia.',
      foot_repo: 'Repositori GitHub',
      foot_releases: 'Rilis Terbaru',
      foot_issues: 'Laporkan Masalah',
      foot_licenses: 'Lisensi Pihak Ketiga',
      lb_prev: 'Gambar sebelumnya',
      lb_next: 'Gambar berikutnya',
      lb_close: 'Tutup pratinjau',
      cap_1: 'Pemilih Warna 4 Mode',
      cap_2: 'Template Cetak Siap Pakai',
      cap_3: 'Editor Aset & Tirai Before/After',
      cap_4: 'Auto-Fill 36x Pas Foto 3x4 cm',
      cap_5: 'Dialog Cetak & Mini Preview',
      cap_6: 'Pratinjau Cetak Layar Penuh',
      cap_7: 'Bingkai Polaroid & Teks Langsung',
      cap_8: 'Panel Transformasi 9 Titik',
      cap_9: 'Kanvas Resolusi Tinggi & Histogram RGB',
      cap_10: '4 Bahasa Langsung (ID / EN / KR / CHN)',
      cap_11: 'Panel Modular (Obsidian Dark)',
      cap_12: 'Panel Modular (Studio Light)'
    },
    en: {
      page_title: 'DM Studio | Millimeter-Exact Photo Layout & Print Studio for Windows',
      skip_to_content: 'Skip to main content',
      nav_features: 'Features',
      nav_workspace: 'Workspace',
      nav_formats: 'Formats',
      nav_download: 'Download',
      menu_label: 'Menu',
      theme_light_short: 'Light',
      theme_dark_short: 'Dark',
      theme_to_light_aria: 'Switch theme to Studio Light',
      theme_to_dark_aria: 'Switch theme to Obsidian Dark',
      hero_line1: 'Photo layout & print.',
      hero_line2: 'Millimeter exact.',
      hero_subtitle: 'Native Rust desktop studio for Windows print shops. Arrange ID photo sheets, Polaroid frames, non-destructive color edits, 1:1 PDF export, and direct Windows printing.',
      cta_installer: 'Download Windows Installer (.exe)',
      cta_portable: 'Portable (.zip)',
      cta_portable_full: 'Download Portable (.zip)',
      release_loading: 'Checking latest release from GitHub...',
      release_loading_short: 'Checking release...',
      release_error_strip: 'GitHub API is unreachable right now. Buttons still link directly to the latest GitHub Release.',
      release_error_msg: 'GitHub API is currently unreachable or rate-limited. You can still download the latest release directly from the GitHub Releases page.',
      release_retry: 'Retry',
      release_open_gh: 'Open GitHub Releases',
      release_latest_prefix: 'Latest release',
      hero_inspect_aria: 'Inspect full-size DM Studio workspace',
      hero_img_alt: 'DM Studio Obsidian Dark workspace showing a high-resolution photo on A4 landscape paper alongside the live RGB Histogram panel',
      hero_caption: 'Obsidian Dark workspace, centimeter rulers, and a live RGB Histogram. Click to inspect full size.',
      ch1_kicker: '01 / ASSET EDITOR',
      ch1_title: 'Crop, effects, and color. Originals untouched.',
      ch1_body: 'Open any photo from the Photos & Assets tray into a full-workspace docked editor. Adjust Exposure, Contrast, Highlights, Shadows, Temperature, and Sharpness with a live Before/After curtain, then update every copy on the canvas in one click.',
      ch1_proof: '10 visual effects · 11 manual sliders · Source files never modified',
      ch1_inspect_aria: 'Inspect DM Studio Asset Editor',
      ch2_kicker: '02 / AUTO-FILL',
      ch2_title: 'Import once. Fill 36 ID photo slots in one click.',
      ch2_body: 'Stage customer photos in the Photos & Assets panel or paste straight from WhatsApp with Ctrl+V. Set the quantity (Qty) and click Auto-Fill to populate empty placeholders sequentially, matching slot rotation automatically.',
      ch2_proof: 'Auto-Fill · 90° / 180° / 270° rotation match · Single-step Ctrl+Z',
      ch2_inspect_aria: 'Inspect 36x ID photo Auto-Fill view',
      ch3_kicker: '03 / PRINT & PREVIEW',
      ch3_title: 'Check printer margins before ink hits paper.',
      ch3_body: 'Inspect exact document placement against physical unprintable margins in full-screen Print Preview with a 9-point anchor. Inside Ctrl+P, printer status is read straight from the Windows print spooler so offline printers show clearly.',
      ch3_tab_preview: 'Full-Screen Preview',
      ch3_tab_dialog: 'Print Dialog (Ctrl+P)',
      ch3_proof_preview: '9-point anchor · Unprintable margin alert · True 100% mm scale',
      ch3_proof_dialog: 'Live Windows spooler: Ready · Idle · Offline · Direct 1:1 PDF',
      ch3_inspect_aria: 'Inspect Print Preview',
      ch4_kicker: '04 / POLAROID & TEXT',
      ch4_title: 'Cut-ready Polaroid frames. Type right on paper.',
      ch4_body: 'Build Polaroid 2R Studio, Instax Mini, Instax Square, Instax Wide, or Classic sheets with custom paper tints and a subtle 0.15 mm trim outline. Type captions directly on the page using installed Windows fonts with live typeface samples.',
      ch4_proof: '6 Polaroid presets · 4 ready A4 templates · Windows .ttf / .otf fonts',
      ch4_inspect_aria: 'Inspect Polaroid frames and inline text view',
      ws_title: 'Complete studio tools. 12 live captures.',
      ws_body: 'Hover over the stacked deck to fan out all 12 application screenshots, then click any card to inspect the full-resolution preview gallery.',
      ws_open_all: 'Open full preview',
      deck_spread: 'Spread stack',
      deck_stack: 'Collapse stack',
      deck_hint: 'Hover or click any card to open the full-screen preview.',
      parity_title: 'Floating panels. Full Dark and Light parity.',
      parity_body: 'Undock Layers, Photos, Color, or Transformations anywhere on screen, and toggle between Obsidian Dark and Studio Light with Ctrl+Shift+L.',
      parity_try_theme: 'Toggle this page theme',
      parity_dark_note: 'Neutral carbon grey without blue cast for accurate photo color judgment.',
      parity_light_note: 'High-contrast light surfaces designed for brightly lit print shops.',
      formats_title: 'Built for the print sizes you run. Exports what you need.',
      formats_body: 'Every coordinate and print frame is stored in millimeters (px = mm / 25.4 × DPI, default 300 DPI). Lightweight thumbnails keep editing responsive while PDF export and printing render at full source resolution.',
      fmt_paper_label: 'Paper & photo sizes',
      fmt_io_label: 'Import, project & output',
      fmt_custom: 'Custom (mm/cm/m)',
      free_title: 'DM Studio is free. Your photos stay on your computer.',
      free_body: 'No subscription, no login account, and no uploading customer photos to remote servers. Runs completely offline as a native Windows application written in Rust.',
      download_title: 'Download for Windows 10 / 11 (64-bit)',
      pkg_inst_title: 'Windows Installer',
      pkg_inst_desc: 'Standard setup with Start Menu entry, optional Desktop shortcut, and automatic .dmps project association.',
      pkg_port_title: 'Portable Package',
      pkg_port_desc: 'No installation and no Windows registry edits. Extract to any folder or USB drive and launch DM Studio.exe.',
      pkg_detecting: 'Detecting latest asset...',
      pkg_fallback_note: 'Download directly from the latest GitHub Releases page.',
      source_title: 'Build from source',
      source_desc: 'Requires Rust stable (Windows MSVC toolchain).',
      footer_company: 'Built by PT. Diamond Inti Solusindo, Semarang, Central Java, Indonesia.',
      foot_repo: 'GitHub Repository',
      foot_releases: 'Latest Release',
      foot_issues: 'Report an Issue',
      foot_licenses: 'Third-Party Licenses',
      lb_prev: 'Previous screenshot',
      lb_next: 'Next screenshot',
      lb_close: 'Close preview',
      cap_1: '4-Mode Color Picker',
      cap_2: 'Ready-to-Use Print Templates',
      cap_3: 'Docked Asset Editor & Split Compare',
      cap_4: '36x ID Photo Auto-Fill (3x4 cm)',
      cap_5: 'Compact Print Dialog & Mini Preview',
      cap_6: 'Full-Screen Print Preview',
      cap_7: 'Polaroid Frames & Inline Text',
      cap_8: '9-Point Transformations Docker',
      cap_9: 'High-Res Canvas & Live RGB Histogram',
      cap_10: 'Live 4-Language Switcher (ID / EN / KR / CHN)',
      cap_11: 'Floating Modular Panels (Obsidian Dark)',
      cap_12: 'Floating Modular Panels (Studio Light)'
    }
  };

  var SCREENSHOTS = [
    { src: './screenshots/1.png', capKey: 'cap_1' },
    { src: './screenshots/2.png', capKey: 'cap_2' },
    { src: './screenshots/3.png', capKey: 'cap_3' },
    { src: './screenshots/4.png', capKey: 'cap_4' },
    { src: './screenshots/5.png', capKey: 'cap_5' },
    { src: './screenshots/6.png', capKey: 'cap_6' },
    { src: './screenshots/7.png', capKey: 'cap_7' },
    { src: './screenshots/8.png', capKey: 'cap_8' },
    { src: './screenshots/9.png', capKey: 'cap_9' },
    { src: './screenshots/10.png', capKey: 'cap_10' },
    { src: './screenshots/11.png', capKey: 'cap_11' },
    { src: './screenshots/12.png', capKey: 'cap_12' }
  ];

  var state = {
    lang: document.documentElement.getAttribute('lang') === 'en' ? 'en' : 'id',
    theme: document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark',
    printView: 'preview',
    deckSpread: false,
    deckHoverIndex: null,
    lightboxIndex: 0,
    lastTrigger: null,
    releaseData: null,
    releaseFailed: false
  };

  function t(key) {
    return (I18N[state.lang] && I18N[state.lang][key]) || I18N.id[key] || key;
  }

  function formatBytes(bytes) {
    if (!bytes || isNaN(bytes)) return '';
    return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
  }

  function formatDate(iso) {
    if (!iso) return '';
    try {
      var d = new Date(iso);
      return d.toLocaleDateString(state.lang === 'en' ? 'en-US' : 'id-ID', {
        year: 'numeric',
        month: 'short',
        day: 'numeric'
      });
    } catch (e) {
      return '';
    }
  }

  /* ---------- THEME ---------- */
  function applyTheme(nextTheme, persist) {
    state.theme = nextTheme === 'light' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', state.theme);
    var metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute('content', state.theme === 'light' ? '#f5f6f8' : '#181818');
    }
    var btn = document.getElementById('theme-toggle');
    if (btn) {
      var isLight = state.theme === 'light';
      btn.setAttribute('aria-pressed', String(isLight));
      btn.setAttribute('aria-label', isLight ? t('theme_to_dark_aria') : t('theme_to_light_aria'));
      var lbl = btn.querySelector('.theme-label');
      if (lbl) lbl.textContent = isLight ? t('theme_dark_short') : t('theme_light_short');
    }
    if (persist) {
      try {
        localStorage.setItem('dmstudio-theme', state.theme);
      } catch (e) {}
    }
  }

  /* ---------- LANGUAGE ---------- */
  function applyLanguage(nextLang, persist) {
    state.lang = nextLang === 'en' ? 'en' : 'id';
    document.documentElement.setAttribute('lang', state.lang);
    document.title = t('page_title');

    document.querySelectorAll('[data-set-lang]').forEach(function (btn) {
      btn.setAttribute('aria-pressed', String(btn.getAttribute('data-set-lang') === state.lang));
    });

    document.querySelectorAll('[data-i18n]').forEach(function (el) {
      var key = el.getAttribute('data-i18n');
      if (key) el.textContent = t(key);
    });

    document.querySelectorAll('[data-i18n-alt]').forEach(function (el) {
      var key = el.getAttribute('data-i18n-alt');
      if (key) el.setAttribute('alt', t(key));
    });

    document.querySelectorAll('[data-i18n-placeholder]').forEach(function (el) {
      var key = el.getAttribute('data-i18n-placeholder');
      if (key) el.setAttribute('placeholder', t(key));
    });

    document.querySelectorAll('[data-i18n-aria]').forEach(function (el) {
      var key = el.getAttribute('data-i18n-aria');
      if (key) el.setAttribute('aria-label', t(key));
    });

    applyTheme(state.theme, false);
    renderPrintView(state.printView);
    updateDeckReadout(state.deckHoverIndex);
    updateDeckSpreadButton();
    renderLightboxStrip();
    renderReleaseUI();

    var dlg = document.getElementById('lightbox');
    if (dlg && dlg.open) {
      updateLightboxView();
    }

    if (persist) {
      try {
        localStorage.setItem('dmstudio-lang', state.lang);
      } catch (e) {}
    }
  }

  /* ---------- CHAPTER 3 PRINT VIEW SWITCHER ---------- */
  function renderPrintView(mode) {
    state.printView = mode === 'dialog' ? 'dialog' : 'preview';
    var isDialog = state.printView === 'dialog';
    var img = document.getElementById('print-stage-img');
    var proof = document.getElementById('ch3-proof');
    var trigger = document.getElementById('print-lightbox-trigger');

    document.querySelectorAll('[data-print-view]').forEach(function (btn) {
      var active = btn.getAttribute('data-print-view') === state.printView;
      btn.setAttribute('aria-selected', String(active));
      btn.setAttribute('tabindex', active ? '0' : '-1');
    });

    if (img) {
      img.src = isDialog ? './screenshots/5.png' : './screenshots/6.png';
      img.alt = isDialog ? t('cap_5') : t('cap_6');
    }
    if (proof) {
      proof.textContent = isDialog ? t('ch3_proof_dialog') : t('ch3_proof_preview');
    }
    if (trigger) {
      trigger.setAttribute('data-open-lightbox', isDialog ? '4' : '5');
    }
  }

  /* ---------- 3D DECK STACK ---------- */
  function updateDeckSpreadButton() {
    var btn = document.getElementById('deck-spread-btn');
    var stage = document.getElementById('deck-stage');
    if (stage) stage.classList.toggle('is-spread', state.deckSpread);
    if (btn) {
      btn.setAttribute('aria-pressed', String(state.deckSpread));
      btn.textContent = state.deckSpread ? t('deck_stack') : t('deck_spread');
    }
  }

  function updateDeckReadout(index) {
    state.deckHoverIndex = index;
    var idxEl = document.getElementById('deck-readout-index');
    var titleEl = document.getElementById('deck-readout-title');
    if (!idxEl || !titleEl) return;
    if (index === null || index === undefined || !SCREENSHOTS[index]) {
      idxEl.textContent = '12 / 12';
      titleEl.textContent = t('deck_hint');
      return;
    }
    var num = index + 1;
    idxEl.textContent = (num < 10 ? '0' + num : String(num)) + ' / ' + SCREENSHOTS.length;
    titleEl.textContent = t(SCREENSHOTS[index].capKey);
  }

  /* ---------- LIGHTBOX + LIVE 12-THUMBNAIL FILMSTRIP ---------- */
  function renderLightboxStrip() {
    var strip = document.getElementById('lightbox-strip');
    if (!strip) return;
    strip.innerHTML = '';
    SCREENSHOTS.forEach(function (item, idx) {
      var btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'lb-thumb';
      btn.setAttribute('aria-label', (idx + 1) + ' / ' + SCREENSHOTS.length + ': ' + t(item.capKey));
      if (idx === state.lightboxIndex) btn.setAttribute('aria-current', 'true');
      var img = document.createElement('img');
      img.src = item.src;
      img.alt = '';
      img.width = 1366;
      img.height = 768;
      img.decoding = 'async';
      btn.appendChild(img);
      btn.addEventListener('click', function () {
        state.lightboxIndex = idx;
        updateLightboxView();
      });
      strip.appendChild(btn);
    });
  }

  function updateLightboxView() {
    var item = SCREENSHOTS[state.lightboxIndex] || SCREENSHOTS[0];
    var img = document.getElementById('lightbox-img');
    var cap = document.getElementById('lightbox-caption');
    var counter = document.getElementById('lightbox-counter');
    var label = t(item.capKey);
    if (img) {
      img.src = item.src;
      img.alt = label;
    }
    if (cap) cap.textContent = label;
    if (counter) counter.textContent = (state.lightboxIndex + 1) + ' / ' + SCREENSHOTS.length;

    var thumbs = document.querySelectorAll('#lightbox-strip .lb-thumb');
    thumbs.forEach(function (btn, idx) {
      if (idx === state.lightboxIndex) {
        btn.setAttribute('aria-current', 'true');
        if (typeof btn.scrollIntoView === 'function') {
          btn.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'center' });
        }
      } else {
        btn.removeAttribute('aria-current');
      }
    });
  }

  function openLightbox(index, triggerEl) {
    var dlg = document.getElementById('lightbox');
    if (!dlg) return;
    state.lightboxIndex = (index + SCREENSHOTS.length) % SCREENSHOTS.length;
    state.lastTrigger = triggerEl || document.activeElement;
    updateLightboxView();
    if (typeof dlg.showModal === 'function') {
      dlg.showModal();
    } else {
      dlg.setAttribute('open', 'open');
    }
  }

  function closeLightbox() {
    var dlg = document.getElementById('lightbox');
    if (!dlg) return;
    if (typeof dlg.close === 'function') {
      dlg.close();
    } else {
      dlg.removeAttribute('open');
    }
    if (state.lastTrigger && typeof state.lastTrigger.focus === 'function') {
      state.lastTrigger.focus();
    }
  }

  /* ---------- LIVE GITHUB RELEASES ---------- */
  function renderReleaseUI() {
    var heroStrip = document.getElementById('hero-release-text');
    var dot = document.getElementById('release-status-dot');
    var dlVersion = document.getElementById('download-version-label');
    var errBox = document.getElementById('release-error-box');
    var instInfo = document.getElementById('pkg-installer-info');
    var portInfo = document.getElementById('pkg-portable-info');
    var heroInst = document.getElementById('hero-installer-btn');
    var heroPort = document.getElementById('hero-portable-btn');
    var pkgInst = document.getElementById('pkg-installer-link');
    var pkgPort = document.getElementById('pkg-portable-link');

    if (state.releaseData) {
      var data = state.releaseData;
      var assets = Array.isArray(data.assets) ? data.assets : [];
      var exeAsset = assets.find(function (a) { return /\.exe$/i.test(a.name); });
      var zipAsset = assets.find(function (a) { return /\.zip$/i.test(a.name); });
      var tag = data.tag_name || 'Latest';
      var dateStr = formatDate(data.published_at);

      if (dot) dot.classList.add('is-ready');
      if (errBox) errBox.hidden = true;

      if (heroStrip) {
        var parts = [tag, 'Windows 10/11 x64'];
        if (exeAsset && exeAsset.size) parts.push(formatBytes(exeAsset.size));
        heroStrip.textContent = parts.join(' · ');
      }

      if (dlVersion) {
        dlVersion.textContent = t('release_latest_prefix') + ' ' + tag + (dateStr ? ' · ' + dateStr : '');
      }

      var instHref = (exeAsset && exeAsset.browser_download_url) || data.html_url || FALLBACK_URL;
      var portHref = (zipAsset && zipAsset.browser_download_url) || data.html_url || FALLBACK_URL;

      if (heroInst) heroInst.href = instHref;
      if (pkgInst) pkgInst.href = instHref;
      if (heroPort) heroPort.href = portHref;
      if (pkgPort) pkgPort.href = portHref;

      if (instInfo) {
        instInfo.textContent = exeAsset
          ? exeAsset.name + ' (' + formatBytes(exeAsset.size) + ')'
          : t('pkg_fallback_note');
      }
      if (portInfo) {
        portInfo.textContent = zipAsset
          ? zipAsset.name + ' (' + formatBytes(zipAsset.size) + ')'
          : t('pkg_fallback_note');
      }
      return;
    }

    if (state.releaseFailed) {
      if (dot) dot.classList.remove('is-ready');
      if (errBox) errBox.hidden = false;
      if (heroStrip) heroStrip.textContent = t('release_error_strip');
      if (dlVersion) dlVersion.textContent = 'GitHub Releases (Latest)';
      if (instInfo) instInfo.textContent = t('pkg_fallback_note');
      if (portInfo) portInfo.textContent = t('pkg_fallback_note');
      if (heroInst) heroInst.href = FALLBACK_URL;
      if (pkgInst) pkgInst.href = FALLBACK_URL;
      if (heroPort) heroPort.href = FALLBACK_URL;
      if (pkgPort) pkgPort.href = FALLBACK_URL;
      return;
    }

    if (dot) dot.classList.remove('is-ready');
    if (errBox) errBox.hidden = true;
    if (heroStrip) heroStrip.textContent = t('release_loading');
    if (dlVersion) dlVersion.textContent = t('release_loading_short');
    if (instInfo) instInfo.textContent = t('pkg_detecting');
    if (portInfo) portInfo.textContent = t('pkg_detecting');
  }

  function fetchLatestRelease() {
    state.releaseData = null;
    state.releaseFailed = false;
    renderReleaseUI();

    if (typeof fetch !== 'function') {
      state.releaseFailed = true;
      renderReleaseUI();
      return;
    }

    fetch(REPO_API, { headers: { Accept: 'application/vnd.github+json' } })
      .then(function (res) {
        if (!res.ok) throw new Error('HTTP ' + res.status);
        return res.json();
      })
      .then(function (json) {
        state.releaseData = json;
        state.releaseFailed = false;
        renderReleaseUI();
      })
      .catch(function () {
        state.releaseData = null;
        state.releaseFailed = true;
        renderReleaseUI();
      });
  }

  /* ---------- MOBILE MENU ---------- */
  function setupMobileMenu() {
    var toggle = document.getElementById('menu-toggle');
    var drawer = document.getElementById('mobile-drawer');
    if (!toggle || !drawer) return;

    function closeMenu(returnFocus) {
      drawer.hidden = true;
      toggle.setAttribute('aria-expanded', 'false');
      if (returnFocus) toggle.focus();
    }

    toggle.addEventListener('click', function () {
      var willOpen = drawer.hidden;
      drawer.hidden = !willOpen;
      toggle.setAttribute('aria-expanded', String(willOpen));
    });

    drawer.querySelectorAll('a').forEach(function (link) {
      link.addEventListener('click', function () {
        closeMenu(false);
      });
    });

    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && !drawer.hidden) {
        closeMenu(true);
      }
    });
  }

  /* ---------- HERO PARTICLE ASSEMBLY (Sand grains -> sharp app window) ---------- */
  function setupHeroParticles() {
    if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      return;
    }

    var wrap = document.getElementById('hero-window-wrap');
    var img = document.getElementById('hero-window-img');
    var canvas = document.getElementById('hero-particle-canvas');
    if (!wrap || !img || !canvas || !canvas.getContext) return;

    function runAssembly() {
      var rect = img.getBoundingClientRect();
      if (rect.width < 120 || rect.height < 60) return;

      var PAD = 96;
      var cssW = Math.round(rect.width);
      var cssH = Math.round(rect.height);

      var fullW = cssW + PAD * 2;
      var fullH = cssH + PAD * 2;
      canvas.width = fullW;
      canvas.height = fullH;

      var ctx = canvas.getContext('2d');
      if (!ctx) return;

      // Dense, ultra-fine grain grid (~36,000-46,000 chaotic sand specks)
      var cols = Math.min(290, Math.max(170, Math.round(cssW / 2.35)));
      var rows = Math.max(96, Math.round(cols * (cssH / cssW)));

      var sampleCanvas = document.createElement('canvas');
      sampleCanvas.width = cols;
      sampleCanvas.height = rows;
      var sctx = sampleCanvas.getContext('2d', { willReadFrequently: true });
      if (!sctx) return;

      var pixels;
      try {
        sctx.drawImage(img, 0, 0, cols, rows);
        pixels = sctx.getImageData(0, 0, cols, rows).data;
      } catch (e) {
        wrap.classList.remove('is-assembling');
        return;
      }

      var count = cols * rows;
      var tx = new Float32Array(count);
      var ty = new Float32Array(count);
      var sx = new Float32Array(count);
      var sy = new Float32Array(count);
      var arcX = new Float32Array(count);
      var arcY = new Float32Array(count);
      var delay = new Float32Array(count);
      var fine = new Uint8Array(count);
      var pR = new Uint8Array(count);
      var pG = new Uint8Array(count);
      var pB = new Uint8Array(count);

      var cellW = cssW / cols;
      var cellH = cssH / rows;
      var idx = 0;

      for (var y = 0; y < rows; y++) {
        for (var x = 0; x < cols; x++) {
          var p = (y * cols + x) * 4;
          pR[idx] = pixels[p];
          pG[idx] = pixels[p + 1];
          pB[idx] = pixels[p + 2];

          var targetX = PAD + (x + 0.5) * cellW;
          var targetY = PAD + (y + 0.5) * cellH;
          tx[idx] = targetX;
          ty[idx] = targetY;

          var xRatio = x / cols;
          var rLayer = Math.random();
          var isFineDust = rLayer > 0.48;
          fine[idx] = isFineDust ? 1 : 0;

          // Chaotic multi-layer explosion in full 360° angles + leftward sweep bias
          var burstAngle = Math.random() * Math.PI * 2;
          var burstDist;
          if (rLayer > 0.86) {
            // Wild outer mist sparks (wide irregular scatter)
            burstDist = 75 + Math.random() * 95;
          } else if (rLayer > 0.48) {
            // Medium airy dispersion
            burstDist = 34 + Math.random() * 72;
          } else {
            // Core irregular grain scatter
            burstDist = 14 + Math.random() * 44;
          }

          var windLeft = 28 + Math.random() * 42;
          sx[idx] = targetX - windLeft + Math.cos(burstAngle) * burstDist;
          sy[idx] = targetY + Math.sin(burstAngle) * burstDist;

          // Random curved swirl mid-flight so grains never travel in rigid straight lines
          var swirlMag = (isFineDust ? 28 : 14) * (Math.random() - 0.5) * 2;
          arcX[idx] = -Math.sin(burstAngle) * swirlMag;
          arcY[idx] = Math.cos(burstAngle) * swirlMag;

          // Left-to-right arrival wave with wide organic irregularity
          delay[idx] = xRatio * 0.30 + Math.random() * (isFineDust ? 0.22 : 0.12);
          idx += 1;
        }
      }

      var frameData = ctx.createImageData(fullW, fullH);
      var buf = frameData.data;

      wrap.classList.add('is-assembling');
      canvas.classList.add('is-active');

      // Handoff right as the Hero title light sweep reaches the end of the text
      var HANDOFF_DELAY = 430;
      var DURATION = 1020;
      var startTime = null;

      function frame(now) {
        if (startTime === null) startTime = now;
        var elapsed = now - startTime - HANDOFF_DELAY;
        if (elapsed < 0) {
          requestAnimationFrame(frame);
          return;
        }

        var progress = Math.min(1, elapsed / DURATION);
        buf.fill(0);

        if (progress > 0.68) {
          var revealT = (progress - 0.68) / 0.32;
          img.style.opacity = String(Math.min(1, revealT));
          if (progress > 0.84) {
            wrap.classList.remove('is-assembling');
          }
        }

        var fadeOut = progress > 0.8 ? 1 - (progress - 0.8) / 0.2 : 1;

        for (var i = 0; i < count; i++) {
          var d = delay[i];
          var local = (progress - d) / (1 - d);
          if (local <= 0) continue;
          if (local > 1) local = 1;

          var inv = 1 - local;
          var ease = 1 - inv * inv * inv;
          // Parabolic swirl curve: 0 at start, peaks mid-flight, 0 on landing
          var curve = 4 * local * inv;

          var gx = (sx[i] + (tx[i] - sx[i]) * ease + arcX[i] * curve) | 0;
          var gy = (sy[i] + (ty[i] - sy[i]) * ease + arcY[i] * curve) | 0;

          var alphaIn = local < 0.2 ? local / 0.2 : 1;
          var baseAlpha = fine[i] ? (145 + ease * 110) : 245;
          var a = (baseAlpha * alphaIn * fadeOut) | 0;
          if (a <= 2) continue;

          var r = pR[i];
          var g = pG[i];
          var b = pB[i];
          var gSize = fine[i] && local < 0.8 ? 1 : 2;

          if (gSize === 1) {
            if (gx >= 0 && gx < fullW && gy >= 0 && gy < fullH) {
              var o1 = (gy * fullW + gx) * 4;
              buf[o1] = r;
              buf[o1 + 1] = g;
              buf[o1 + 2] = b;
              buf[o1 + 3] = a;
            }
          } else {
            for (var oy = 0; oy < 2; oy++) {
              var py = gy + oy;
              if (py < 0 || py >= fullH) continue;
              var rowOff = py * fullW;
              for (var ox = 0; ox < 2; ox++) {
                var px = gx + ox;
                if (px < 0 || px >= fullW) continue;
                var o2 = (rowOff + px) * 4;
                buf[o2] = r;
                buf[o2 + 1] = g;
                buf[o2 + 2] = b;
                buf[o2 + 3] = a;
              }
            }
          }
        }

        ctx.putImageData(frameData, 0, 0);

        if (progress < 1) {
          requestAnimationFrame(frame);
        } else {
          img.style.opacity = '';
          wrap.classList.remove('is-assembling');
          canvas.classList.remove('is-active');
          ctx.clearRect(0, 0, fullW, fullH);
        }
      }

      requestAnimationFrame(frame);
    }

    if (img.complete && img.naturalWidth > 0) {
      runAssembly();
    } else {
      img.addEventListener('load', runAssembly, { once: true });
    }
  }

  /* ---------- TITLE LIGHT SWEEP (Hero + chapter titles on scroll) ---------- */
  function triggerSweep(el) {
    if (!el) return;
    if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      return;
    }
    el.classList.remove('is-sweeping');
    void el.offsetWidth;
    el.classList.add('is-sweeping');
  }

  function setupTitleSweep() {
    var heroTitle = document.getElementById('hero-title');
    if (heroTitle) {
      triggerSweep(heroTitle);
      heroTitle.addEventListener('mouseenter', function () {
        triggerSweep(heroTitle);
      });
    }

    var titles = document.querySelectorAll('.title-sweep:not(#hero-title)');
    if (!titles.length || typeof IntersectionObserver !== 'function') return;

    var titleObserver = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            triggerSweep(entry.target);
            titleObserver.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.35 }
    );

    titles.forEach(function (el) {
      titleObserver.observe(el);
    });
  }

  /* ---------- SPRINGY SCROLL REVEAL ---------- */
  function setupScrollReveal() {
    if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      return;
    }
    if (typeof IntersectionObserver !== 'function') {
      return;
    }

    var targets = document.querySelectorAll(
      '.feature-copy, .feature-media, .workspace-band .band-head, .deck-stage, .parity-block, .formats-block, .statement-card'
    );
    if (!targets.length) return;

    targets.forEach(function (el) {
      var kind = el.classList.contains('feature-media') || el.classList.contains('deck-stage') ? 'media' : 'copy';
      el.setAttribute('data-reveal', kind);
    });

    document.documentElement.classList.add('js-reveal');

    var observer = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            observer.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.12, rootMargin: '0px 0px -48px 0px' }
    );

    targets.forEach(function (el) {
      observer.observe(el);
    });
  }

  /* ---------- INIT ---------- */
  document.addEventListener('DOMContentLoaded', function () {
    setupMobileMenu();
    setupScrollReveal();
    setupTitleSweep();
    setupHeroParticles();

    var themeBtn = document.getElementById('theme-toggle');
    if (themeBtn) {
      themeBtn.addEventListener('click', function () {
        applyTheme(state.theme === 'dark' ? 'light' : 'dark', true);
      });
    }

    var parityThemeBtn = document.getElementById('parity-theme-btn');
    if (parityThemeBtn) {
      parityThemeBtn.addEventListener('click', function () {
        applyTheme(state.theme === 'dark' ? 'light' : 'dark', true);
      });
    }

    document.querySelectorAll('[data-set-lang]').forEach(function (btn) {
      btn.addEventListener('click', function () {
        applyLanguage(btn.getAttribute('data-set-lang'), true);
      });
    });

    var printTabs = Array.prototype.slice.call(document.querySelectorAll('[data-print-view]'));
    printTabs.forEach(function (tab, idx) {
      tab.addEventListener('click', function () {
        renderPrintView(tab.getAttribute('data-print-view'));
      });
      tab.addEventListener('keydown', function (e) {
        if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
          e.preventDefault();
          var next = (idx + 1) % printTabs.length;
          renderPrintView(printTabs[next].getAttribute('data-print-view'));
          printTabs[next].focus();
        }
      });
    });

    var deckSpreadBtn = document.getElementById('deck-spread-btn');
    if (deckSpreadBtn) {
      deckSpreadBtn.addEventListener('click', function () {
        state.deckSpread = !state.deckSpread;
        updateDeckSpreadButton();
      });
    }

    var deckStage = document.getElementById('deck-stage');
    if (deckStage) {
      deckStage.addEventListener('mouseleave', function () {
        updateDeckReadout(null);
      });
    }

    document.querySelectorAll('.deck-card').forEach(function (card) {
      var idx = parseInt(card.getAttribute('data-open-lightbox'), 10);
      card.addEventListener('mouseenter', function () {
        if (!isNaN(idx)) updateDeckReadout(idx);
      });
      card.addEventListener('focus', function () {
        if (!isNaN(idx)) updateDeckReadout(idx);
      });
    });

    document.querySelectorAll('[data-open-lightbox]').forEach(function (el) {
      el.addEventListener('click', function () {
        var idx = parseInt(el.getAttribute('data-open-lightbox'), 10);
        if (!isNaN(idx)) openLightbox(idx, el);
      });
    });

    var lbPrev = document.getElementById('lightbox-prev');
    var lbNext = document.getElementById('lightbox-next');
    var lbClose = document.getElementById('lightbox-close');
    var lbDialog = document.getElementById('lightbox');

    if (lbPrev) {
      lbPrev.addEventListener('click', function () {
        state.lightboxIndex = (state.lightboxIndex - 1 + SCREENSHOTS.length) % SCREENSHOTS.length;
        updateLightboxView();
      });
    }
    if (lbNext) {
      lbNext.addEventListener('click', function () {
        state.lightboxIndex = (state.lightboxIndex + 1) % SCREENSHOTS.length;
        updateLightboxView();
      });
    }
    if (lbClose) lbClose.addEventListener('click', closeLightbox);
    if (lbDialog) {
      lbDialog.addEventListener('click', function (e) {
        if (e.target === lbDialog) closeLightbox();
      });
      lbDialog.addEventListener('keydown', function (e) {
        if (e.key === 'ArrowLeft') {
          e.preventDefault();
          state.lightboxIndex = (state.lightboxIndex - 1 + SCREENSHOTS.length) % SCREENSHOTS.length;
          updateLightboxView();
        } else if (e.key === 'ArrowRight') {
          e.preventDefault();
          state.lightboxIndex = (state.lightboxIndex + 1) % SCREENSHOTS.length;
          updateLightboxView();
        }
      });
      lbDialog.addEventListener('close', function () {
        if (state.lastTrigger && typeof state.lastTrigger.focus === 'function') {
          state.lastTrigger.focus();
        }
      });
    }

    var retryBtn = document.getElementById('retry-release-btn');
    if (retryBtn) retryBtn.addEventListener('click', fetchLatestRelease);

    applyLanguage(state.lang, false);
    fetchLatestRelease();
  });
})();
