<div align="center">

<h1>WinIsland</h1>
<p><strong>Ultra-light, hardware-accelerated Dynamic Island for Windows 11 — written in pure Rust.</strong></p>

<p>
  <strong>English</strong> | <a href="./README.fa.md">فارسی (Persian)</a>
</p>

<p>
  <a href="https://github.com/ShayanTxT/WinIsland/releases">
    <img src="https://img.shields.io/badge/Download-WinIsland.exe_(~544_KB)-0A84FF?style=for-the-badge" alt="Download Release">
  </a>
  <img src="https://img.shields.io/badge/Rust-Direct2D_1.1_%2B_DirectComposition-EA580C?style=for-the-badge" alt="Rust + Direct2D">
  <img src="https://img.shields.io/badge/Zero_Runtime-Windows_11-10B981?style=for-the-badge" alt="Windows 11">
</p>

<br/>

<img src="./docs/compact-strip.png" alt="WinIsland Compact Live Activity Split Bubble" width="520" />
<br/><br/>
<img src="./docs/preview.png" alt="WinIsland Expanded Media Hub with Album Backdrop" width="760" />

</div>

---

## Why WinIsland v2 (Rust)?

Rebuilt from the ground up in **100% pure Rust** directly against **Windows 11 native APIs (`Direct3D 11 + DirectComposition + Direct2D 1.1 + DirectWrite + WIC + Core Audio + WinRT`)** — with **zero Electron, zero Chromium, zero Python, and zero `.NET` runtime**.

| Metric | Python / PySide6 v1.0 | Pure Rust v2.0 | Improvement |
| --- | --- | --- | --- |
| **Standalone `.exe` size** | 176.5 MB | **~544 KB** | **~330x smaller** |
| **Cold startup time** | ~6–9 s (`--onefile` unpack) | **< 50 ms** (instant) | **Instant launch** |
| **Runtime dependencies** | Qt + PySide6 + pythonnet | **None (single binary)** | Zero extract / temp files |

---

## Highlights & UI/UX Upgrades

- **Fluid Spring Physics & GPU DirectComposition**: Analytic harmonic spring animations synced to display VSync with `0%` CPU draw overhead when idle.
- **3 Surface Themes & 2 Capsule Modes**: Switch seamlessly between **Floating Pill** and hardware-hugging **Concave Top Notch**, paired with **Adaptive** (blurred album art atmospheric backdrop), **Glass**, or **OLED** pitch black themes.
- **Metaball Split Live Activity**: When both Music and a Focus Timer are active, a secondary circular timer bubble fluidly separates via a Bezier metaball bridge.
- **Media & Core Audio Output Switcher**:
  - Universal Windows SMTC media tracking (`Spotify`, `Chrome`, `Edge`, `Telegram`, `Media Player`, `VLC`, etc.) with multi-session switcher chips, blurred cover art backdrop, interactive seek scrubbing, and hover mini-controls (`⏮ ⏯ ⏭`).
  - **One-Click Audio Output Switcher** (`Speakers`, `Headphones`, `HDMI`) + **Per-App Volume Mixer** with live audio peak meters and Mute toggles.
- **Focus Timer, Stopwatch & Math Scratchpad**: Radial countdown (`5m / 15m / 25m / 45m`), stopwatch, and persistent scratchpad that evaluates inline math (`= 125 * 4.5` -> `= 562.5`).
- **OLE Drag-and-Drop File Shelf**: Drop files onto the top pill to stage them with native shell thumbnails, drag individual files or **Drag All** back out to any app, **1-click DEFLATE Zip**, or **Copy Paths**.
- **Event-Driven Clipboard & Live Toast Alerts**: `WM_CLIPBOARDUPDATE` zero-poll clipboard history with pinning and WinRT `UserNotificationListener` history with one-click dismiss.
- **Zero-Subprocess Telemetry & Smart HUDs**: In-process CPU (`GetSystemTimes`), RAM, Network (`GetIfTable2`), GPU/VRAM/Temp (in-process `nvml.dll`, no subprocess spawning), AC charger plug/unplug OSD, Caps/Num Lock OSD, Mic/Cam privacy LEDs, and smart fullscreen/maximized auto-hide.
- **Native Bilingual & Jalali Support**: Automatic per-line **English LTR & Persian (`فارسی`) RTL** shaping via `DirectWrite` plus built-in Jalali (`شمسی`) calendar.

<div align="center">
  <img src="./docs/tabs-showcase.png" alt="WinIsland Tabs Showcase" width="840" />
</div>

---

## Download & Run

1. Go to [**Releases**](https://github.com/ShayanTxT/WinIsland/releases) and download **`WinIsland.exe`** (~544 KB).
2. Double-click to run — launches instantaneously with a System Tray icon.

### Shortcuts & Gestures
- **Toggle Expand / Collapse**: `Ctrl + Alt + Space` or click the capsule / Tray icon.
- **Quick Volume Scroll**: Scroll wheel directly over the compact capsule.
- **Quick Settings**: Right-click the compact capsule or System Tray icon.
- **File Drop**: Drag files directly from Explorer onto the capsule at the top edge of your screen.

---

## Build from Source

Requires Rust (`x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools / Windows 10+ SDK:

```bash
git clone https://github.com/ShayanTxT/WinIsland.git
cd WinIsland
cargo test
cargo build --release
```

The standalone executable will be generated at `target\release\WinIsland.exe`.

---

## License

MIT — see [LICENSE](./LICENSE).
