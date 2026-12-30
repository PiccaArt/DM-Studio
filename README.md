<div align="center">
  <img src="docs/logo.png" alt="DM Studio Logo" width="112" />

  <h1>DM Studio</h1>

  <p>
    <strong>Desktop photo layout &amp; print studio for Windows — millimeter precision, smart auto-grid, Polaroid frames, non-destructive editing, and real-time Windows Print Preview in native Rust.</strong>
  </p>

  <p>
    <a href="https://github.com/PiccaArt/DM-Studio/stargazers"><img src="https://img.shields.io/github/stars/PiccaArt/DM-Studio?style=flat&logo=github&label=Stars&color=2b7de9" alt="Stars" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/releases"><img src="https://img.shields.io/github/downloads/PiccaArt/DM-Studio/total?style=flat&logo=github&label=Downloads&color=3fb950" alt="Downloads" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/network/members"><img src="https://img.shields.io/github/forks/PiccaArt/DM-Studio?style=flat&logo=github&label=Forks&color=2b7de9" alt="Forks" /></a>
    <a href="https://github.com/PiccaArt/DM-Studio/releases/latest"><img src="https://img.shields.io/github/v/release/PiccaArt/DM-Studio?style=flat&label=Latest&color=e5a43b" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078d4?style=flat&logo=windows" alt="Windows 10/11" />
    <img src="https://img.shields.io/badge/Rust-native-d35400?style=flat&logo=rust" alt="Rust Native" />
  </p>

  <p>
    <a href="https://github.com/PiccaArt/DM-Studio/releases/latest">
      <img src="https://img.shields.io/badge/DOWNLOAD-LATEST%20INSTALLER-1f80ff?style=for-the-badge" alt="Download Latest Installer for Windows" />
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

### Obsidian Dark Workspace &amp; Live RGB Histogram
<p align="center">
  <img src="docs/screenshots/9.png" alt="DM Studio Obsidian Dark Workspace and Live RGB Histogram" width="100%" />
</p>

### Docked Asset Editor — Effects, Manual Color &amp; Split Before/After
<p align="center">
  <img src="docs/screenshots/3.png" alt="DM Studio Docked Asset Editor with Visual Effects and Split Compare" width="100%" />
</p>

### Full-Screen Windows Print Preview &amp; Margin Check
<p align="center">
  <img src="docs/screenshots/6.png" alt="DM Studio Full-Screen Docked Print Preview" width="100%" />
</p>

---

## Feature Highlights

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/4.png" alt="36x ID Photo Auto-Fill and Photos & Assets Tray" width="100%" /><br />
      <sub><strong>Photos &amp; Assets Tray + Auto-Fill</strong> — Import once, drag repeatedly or Auto-Fill 36× ID photos with automatic rotation matching.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/7.png" alt="Polaroid 2R Studio Template, Inline Text and Layers" width="100%" /><br />
      <sub><strong>Polaroid Print Frames &amp; Inline Text</strong> — Instax Mini/Square/Wide, Classic &amp; 2R Studio frames with direct on-canvas text editing.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/5.png" alt="Windows Print Dialog with Mini Preview Pane" width="100%" /><br />
      <sub><strong>Compact Print Dialog</strong> — Real-time Windows printer status, toggleable mini preview pane, exact 100% mm scale, and direct PDF export.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/1.png" alt="4-Mode Color Picker" width="100%" /><br />
      <sub><strong>4-Mode Color Picker</strong> — Spectrum, Harmonies wheel, Variations, and Studio Palettes with RGB, HSV, CMYK, and HEX controls.</sub>
    </td>
  </tr>
</table>

<details>
  <summary><strong>More Screenshots (Templates, Transformations, Multi-Language &amp; Light/Dark Floating Panels)</strong></summary>
  <br />
  <table>
    <tr>
      <td width="50%" align="center">
        <img src="docs/screenshots/2.png" alt="Ready-to-Use Print Templates" width="100%" /><br />
        <sub><strong>Ready-to-Use Templates</strong> — ID photo sheets, 3R/4R/8R+ layouts, and Polaroid sheets ready for drag-and-drop.</sub>
      </td>
      <td width="50%" align="center">
        <img src="docs/screenshots/8.png" alt="Transformations Docker Panel" width="100%" /><br />
        <sub><strong>Precision Transformations Docker</strong> — 9-point anchor positioning, rotation, scale/mirror, and chained copies.</sub>
      </td>
    </tr>
    <tr>
      <td width="50%" align="center">
        <img src="docs/screenshots/11.png" alt="Floating Modular Panels in Obsidian Dark" width="100%" /><br />
        <sub><strong>Dockable &amp; Floating Panels (Dark)</strong> — Detach any panel freely across the workspace.</sub>
      </td>
      <td width="50%" align="center">
        <img src="docs/screenshots/12.png" alt="Floating Modular Panels in Studio Light" width="100%" /><br />
        <sub><strong>Studio Light Theme</strong> — Full Dark/Light theme parity with smooth 60 FPS peel transition.</sub>
      </td>
    </tr>
    <tr>
      <td colspan="2" align="center">
        <img src="docs/screenshots/10.png" alt="4 Built-In Languages Switcher" width="70%" /><br />
        <sub><strong>4 Languages Built-In</strong> — Switch live between Bahasa Indonesia, English, 한국어, and 简体中文 without restarting.</sub>
      </td>
    </tr>
  </table>
</details>

---

## Key Features

- **Millimeter-Exact Print Engine** — Every position and size is stored in millimeters (`px = mm / 25.4 * DPI`, default 300 DPI) with global unit switching (`mm / cm / m`) and presets for **A6–A2, A3+, B5, B4, Letter, Legal, F4/Folio, Tabloid, 4R–10R Jumbo, and Custom sizes**.
- **Photos &amp; Assets Tray + Auto-Fill** — Import photos once into the right-side tray, drag them onto any Placeholder or canvas as many times as needed, or click **Auto-Fill** to fill multiple slots while automatically matching rotated (`90°/180°/270°`) frames.
- **Docked Asset Editor (Crop, Effects &amp; Color)** — Edit an asset once in a full-workspace docked editor: interactive Crop with print presets (`2×3`, `3×4`, `4×6 cm`, `2R–10R Jumbo`), **10 live visual effects** with intensity slider, **11 manual studio adjustments** (*Exposure, Brightness, Contrast, Highlights, Shadows, Temperature, Tint, Saturation, Vibrance, Sharpness, Vignette*), interactive **Split Before/After** curtain, and optional one-click override across all canvas layers.
- **Polaroid Print Frames &amp; Templates** — Non-destructive presets for **Polaroid 2R Studio, Instax Mini, Instax Square, Instax Wide, Classic Polaroid, and Custom**, with paper color swatches + Color Picker, subtle `0.15 mm` cut outline, bottom caption text, and ready-to-use A4 sheet templates.
- **Direct On-Canvas Text &amp; Font Samples** — Type directly on the paper with system fonts (`.ttf`/`.otf`/`.ttc`), live font preview dropdown with real typefaces and sample box, plus an optional floating formatting bar.
- **Non-Destructive Pipeline &amp; Full-Res Output** — Original source photos are never modified. Lightweight thumbnails keep the canvas responsive while **true-size PDF export** and **direct Windows printing** render at full source resolution on background threads.
- **Smart Auto-Layout, Print Preview &amp; Cut Marks** — Repeat grids, continue duplicating into free paper space without overlap, add corner/outline **Crop Marks**, inspect real-time **Windows printer status** (*Ready, Idle, Offline, Not Connected*), and check unprintable margins in full-screen **Print Preview**.
- **Modular Workspace &amp; Precision Tools** — Multi-document tabs, dock/undock panels (`Tools`, `Layers`, `Photos & Assets`, `Color & Histogram`, `Transformations`, `Auto Layout`), magnetic **Guidelines &amp; Rulers**, global **Search (`Ctrl+K`)**, and 60 FPS Dark ↔ Light theme transition (`Ctrl+Shift+L`).
- **Native `.dmps` Project Format &amp; 4 Languages** — Saves embedded clipboard photos, layers, Polaroid frames, asset defaults, guidelines, and Welcome Screen page thumbnails. Live switching across **Bahasa Indonesia (`ID.ini`)**, **English (`EN.ini`)**, **한국어 (`KR.ini`)**, and **中文 (`CHN.ini`)**.

---

## Keyboard Shortcuts

| Action | Shortcut |
|---|---|
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Import Photo / Paste Image | `Ctrl+I` / `Ctrl+V` |
| Export True-Size PDF / Print Dialog | `Ctrl+Shift+E` / `Ctrl+P` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y` |
| Copy / Cut / Duplicate Layer | `Ctrl+C` / `Ctrl+X` / `Ctrl+J` |
| Select All / Deselect / Delete | `Ctrl+A` / `Ctrl+D` / `Delete` |
| Manual Multi-Select / Range Select | `Ctrl+Click` / `Shift+Click` |
| Free Transform / Auto-Layout | `Ctrl+T` / `Ctrl+L` |
| Add Placeholder / Add Polaroid Frame | `Ctrl+Shift+P` / `Ctrl+Shift+O` |
| Transformations Docker / Crop Marks | `Alt+F7` / `Ctrl+Shift+G` |
| Rotate 90° CW / CCW / Flip H / V | `Ctrl+]` / `Ctrl+[` / `Alt+H` / `Alt+V` |
| Move / Hand / Crop / Color / Text / Zoom | `V` / `H` / `C` / `B` / `T` / `Z` |
| Temporary Pan | Hold `Space` |
| Zoom In / Out / Fit / 100% | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+1` |
| Rulers / Guides / New Guide / Units | `Ctrl+R` / `Ctrl+;` / `Ctrl+Alt+G` / `Ctrl+Shift+U` |
| Nudge Layer 1 mm / 10 mm | `Arrow` / `Shift+Arrow` |
| Global Search / Toggle Dark-Light Theme | `Ctrl+K` / `Ctrl+Shift+L` |
| Fullscreen / Reset Workspace | `F11` / `Ctrl+Shift+0` |
| Confirm / Cancel | `Enter` / `Esc` |

---

## Installation (Windows 10 / 11)

Go to the [**Latest Release**](https://github.com/PiccaArt/DM-Studio/releases/latest) page and choose your preferred package:

1. **Windows Installer (`DM-Studio-v*-Setup-x64.exe`)** — Standard *Next → Next → Finish* setup with Start Menu entry, optional Desktop shortcut, and automatic `.dmps` file association.
2. **Portable (`DM-Studio-v*-Portable-x64.zip`)** — Extract anywhere and double-click **`DM Studio.exe`** (no installation, no console window).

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

> If **Inno Setup 6** (`iscc.exe`) is installed locally, `.\scripts\build-release.ps1` automatically builds the Windows Setup installer in `dist\`. Pushing any `v*` tag automatically triggers **GitHub Actions** to build and publish both the Installer and Portable ZIP to Releases.

---

## Developer

- **Application**: DM Studio ([Latest Release](https://github.com/PiccaArt/DM-Studio/releases/latest))
- **Developer**: PT. Diamond Inti Solusindo — Semarang, Jawa Tengah, Indonesia
- **Copyright**: © 2025 - 2026 PT. Diamond Inti Solusindo
- **Technology**: Rust Native (`eframe`/`egui`) + Antigravity IDE Colab
- **Third-Party Licenses**: See [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt)
