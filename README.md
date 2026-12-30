<div align="center">
  <img src="docs/logo.png" alt="DM Studio Logo" width="112" />

  <h1>DM Studio</h1>

  <p>
    <strong>Professional photo layout &amp; print studio for Windows: millimeter precision, smart auto-grid, multi-language, and smooth peel Dark/Light themes, in native Rust.</strong>
  </p>

  <p>
    <a href="https://github.com/PiccaArt/DM-Studio/stargazers"><img src="https://img.shields.io/github/stars/PiccaArt/DM-Studio?style=flat&logo=github&label=Stars&color=2b7de9" alt="Stars" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/releases"><img src="https://img.shields.io/github/downloads/PiccaArt/DM-Studio/total?style=flat&logo=github&label=Downloads&color=3fb950" alt="Downloads" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/network/members"><img src="https://img.shields.io/github/forks/PiccaArt/DM-Studio?style=flat&logo=github&label=Forks&color=2b7de9" alt="Forks" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/releases/latest"><img src="https://img.shields.io/badge/Version-v5.0.5-e5a43b?style=flat" alt="Version" /></a>
    <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078d4?style=flat&logo=windows" alt="Windows 10/11" />
    <img src="https://img.shields.io/badge/Rust-native-d35400?style=flat&logo=rust" alt="Rust Native" />
  </p>

  <p>
    <a href="https://github.com/PiccaArt/DM-Studio/releases/latest">
      <img src="https://img.shields.io/badge/DOWNLOAD-DM%20STUDIO%20FOR%20WINDOWS-1f80ff?style=for-the-badge" alt="Download DM Studio for Windows" />
    </a>
    <a href="https://github.com/PiccaArt/DM-Studio/releases/latest">
      <img src="https://img.shields.io/badge/PORTABLE-NO%20INSTALL%20ZIP-209256?style=for-the-badge" alt="Portable ZIP" />
    </a>
    <a href="#build-from-source">
      <img src="https://img.shields.io/badge/BUILD-RUST%20NATIVE-e5a43b?style=for-the-badge" alt="Build from Source" />
    </a>
  </p>
</div>

---

## Preview

### Obsidian Dark Workspace
<p align="center">
  <img src="docs/screenshots/dark-workspace.jpg" alt="DM Studio Obsidian Dark Workspace" width="100%" />
</p>

### 4-Mode Pro Color Picker (`Spectrum`, `Harmonies`, `Variations`, `Palettes`)
<p align="center">
  <img src="docs/screenshots/color-picker.jpg" alt="DM Studio 4-Mode Color Picker" width="100%" />
</p>

### Studio Light Workspace (with 60 FPS Peel Theme Transition)
<p align="center">
  <img src="docs/screenshots/light-workspace.jpg" alt="DM Studio Light Workspace" width="100%" />
</p>

---

## Key Features

- **Millimeter-Exact Print Engine** — Every position and photo size is stored in millimeters (`px = mm / 25.4 * DPI`, default 300 DPI) with support for **A6–A2, A3+, B5, B4, Letter, Legal, F4/Folio, Tabloid, 4R–10R Jumbo, and Custom sizes**.
- **Non-Destructive Photo Editing** — Original photos are never modified. Lightweight preview thumbnails keep the canvas 60 FPS while PDF export and printing always use full source resolution on background threads.
- **Fast Photo Import & Clipboard Paste** — Import files (`Ctrl+I`), drag-and-drop directly from Windows Explorer onto the canvas or into **Placeholder slots**, or paste images straight from WhatsApp, browser, or screenshots (`Ctrl+V`).
- **Studio Presets & Crop Ratios** — Built-in presets for **Pas Foto (`2×3`, `3×4`, `4×6 cm`)** and **Photo Print (`2R` up to `10R Jumbo`)**, plus custom `W × H` with Link/Unlink aspect lock.
- **Smart Auto-Layout & Print Preview** — Automatically fill grids or continue duplicating into remaining free paper space without overlapping, add corner/outline **Crop Marks**, export 1:1 true-size **PDF**, or print directly to Windows printers with real-time **Print Preview**.
- **Pro Multi-Tab & Dockable Workspace** — Multi-document tabs, modular dock/undock panels (`Tools`, `Document & Paper`, `Layers`), multi-select (`Ctrl+Click`, `Shift+Click`, marquee box, `Ctrl+A`), global **Search Pill (`Ctrl+K`)**, and 60 FPS **Peel Reveal** Dark ↔ Light theme transition (`Ctrl+Shift+L`).
- **Native Project Format (`.dmps`)** — Saves embedded pasted images, layers, crops, color adjustments, text, placeholders, and live page thumbnails for the **Welcome Screen**.
- **4 Languages Built-In** — Live switching without restart via editable `.ini` files: **Bahasa Indonesia (`ID.ini`)**, **English (`EN.ini`)**, **한국어 (`KR.ini`)**, and **中文 (`CHN.ini`)**.

---

## Keyboard Shortcuts

| Action | Shortcut |
|---|---|
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Import Photo / Paste Image | `Ctrl+I` / `Ctrl+V` |
| Export True-Size PDF / Print Preview | `Ctrl+Shift+E` / `Ctrl+P` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y` |
| Copy / Cut / Duplicate Layer | `Ctrl+C` / `Ctrl+X` / `Ctrl+J` |
| Select All / Deselect / Delete | `Ctrl+A` / `Ctrl+D` / `Delete` |
| Manual Multi-Select / Range Select | `Ctrl+Click` / `Shift+Click` |
| Free Transform / Auto-Layout / Placeholder | `Ctrl+T` / `Ctrl+L` / `Ctrl+Shift+P` |
| Rotate 90° CW / CCW / Flip H / V | `Ctrl+]` / `Ctrl+[` / `Alt+H` / `Alt+V` |
| Move / Hand / Crop / Color / Text / Zoom | `V` / `H` / `C` / `B` / `T` / `Z` |
| Temporary Pan | Hold `Space` |
| Zoom In / Out / Fit / 100% | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+1` |
| Nudge Layer 1 mm / 10 mm | `Arrow` / `Shift+Arrow` |
| Global Search / Toggle Dark-Light Theme | `Ctrl+K` / `Ctrl+Shift+L` |
| Confirm / Cancel | `Enter` / `Esc` |

---

## Installation (Windows 10 / 11)

Go to the [**Releases**](https://github.com/PiccaArt/DM-Studio/releases/latest) page and choose your preferred package:

1. **Windows Installer (`DM-Studio-v5.0.4-Setup-x64.exe`)** — Standard *Next → Next → Finish* setup with Start Menu, optional Desktop shortcut, and automatic `.dmps` file association.
2. **Portable (`DM-Studio-v5.0.4-Portable-x64.zip`)** — Extract anywhere and double-click **`DM Studio.exe`** (no installation, no console window).

---

## Build from Source

Requires **Rust stable** (Windows MSVC toolchain):

```powershell
# Run in development mode
cargo run

# Run all unit tests
cargo test

# Build optimized Windows release binary (no console window) + Portable ZIP
.\scripts\build-release.ps1
```

> If **Inno Setup 6** (`iscc.exe`) is installed locally, `.\scripts\build-release.ps1` automatically builds `dist\DM-Studio-v5.0.4-Setup-x64.exe` as well. Pushing a version tag (e.g. `git tag v5.0.4 && git push origin v5.0.4`) automatically triggers **GitHub Actions** to build and publish both the Installer and Portable ZIP to Releases.

---

## Developer

- **Application**: DM Studio `v5.0.4` or Latest
- **Developer**: PT. Diamond Inti Solusindo — Semarang, Jawa Tengah, Indonesia
- **Copyright**: © 2025 - 2026 PT. Diamond Inti Solusindo
- **Technology**: Rust Native (`eframe`/`egui`) + Antigravity IDE Colab
- **Third-Party Licenses**: See [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt)
