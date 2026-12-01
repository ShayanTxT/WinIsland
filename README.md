<div align="center">

# WinIsland — Dynamic Island for Windows 11

**English** | **[فارسی (Persian)](README.fa.md)**

Hardware-accelerated **100Hz Dynamic Island** built for **Windows 11** using **PySide6 (Direct3D 11 QQuickView)**, spring physics, liquid metaball transitions, and a native **.NET WinRT C# bridge**.

<br />

<img src="docs/preview.png" alt="WinIsland Media Hub Preview" width="640" />

</div>

---

## Visual Showcase

### Compact Pill, Split Timer Metaball & OSD Banners
<p align="center">
  <img src="docs/compact-strip.png" alt="WinIsland Compact Pill States" width="820" />
</p>

### Multi-Tab Control Hub
<p align="center">
  <img src="docs/tabs-showcase.png" alt="WinIsland Expanded Tabs Showcase" width="820" />
</p>

### Full Persian Localization & Jalali Date Mode
<p align="center">
  <img src="docs/preview-fa.png" alt="WinIsland Persian UI Preview" width="620" />
</p>

---

## Features

- **100Hz Hardware-Accelerated UI**: Built on Qt Quick + Direct3D 11 with spring animations, adaptive album artwork glow, liquid metaball split timer bubble, and switchable **Floating Pill** or **Top Notch** modes.
- **Cross-Process Click-Through**: Dynamically manages `WS_EX_TRANSPARENT` around the exact rounded pill geometry so mouse clicks, drags, and scroll events outside the island pass straight to underlying windows.
- **Smart Fullscreen & Maximized Auto-Hide**: Detects both exclusive/F11 fullscreen apps and maximized windows (`DWMWA_EXTENDED_FRAME_BOUNDS` + `IsZoomed`), sliding cleanly above the top bezel and revealing automatically on restore (`Ctrl + Alt + Space` summons the island on demand).
- **Multi-Source Media Hub (WinRT SMTC)**: Track info, album cover glow, seek bar, multi-session switcher (`Spotify`, `Chrome`, `Edge`, `Media Player`, `Telegram`, ...), hover mini transport controls, and live 9-band audio equalizer.
- **Per-App Audio Mixer & Wheel Volume**: Individual app volume sliders, mute toggles, live peak bars (`pycaw`), and master volume control via mouse wheel on the collapsed pill.
- **Privacy Dots & Instant Alerts**: Live orange Mic and green Camera dots plus OSD banners when an app activates recording devices.
- **Drop Shelf**: Drag and drop files onto the pill, preview thumbnails/icons, drag individual items or `Drag All` out, archive with `Zip`, or copy paths.
- **Clipboard History**: Recent text snippet history with pin, one-click copy, delete, and clear-unpinned actions.
- **Focus Timer & Quick Calculator**: Pomodoro countdown & stopwatch with a detached live split bubble plus an inline scratchpad calculator for `=` expressions.
- **Windows Notifications & System Telemetry**: Live Windows Toast notification viewer (`UserNotificationListener`), Volume / CapsLock / NumLock OSD, `CPU`, `RAM`, `GPU` (`nvidia-smi`), network speeds, and battery status.
- **Bilingual (`English` / `فارسی`)**: Instant live language switching with Jalali calendar date formatting and Windows startup integration.

---

## Requirements

- **OS**: Windows 11 (x64)
- **Python**: 3.11+ (tested on Python 3.13)
- **Windows Built-ins**: `.NET Framework 4.x` (`csc.exe`) & Windows `WinMetadata` (`Windows.*.winmd`) to compile [`WinRTBridge.cs`](win_island/bridge/WinRTBridge.cs) locally on first run.
- **Optional**: NVIDIA drivers (`nvidia-smi`) for GPU utilization, temperature, and VRAM telemetry.

---

## Installation & Quick Start

### Option 1: Standalone `.exe` (No Python Required)
Download the latest **`WinIsland.exe`** from the [Releases](https://github.com/ShayanTxT/WinIsland/releases) page and run it directly.

### Option 2: Run from Source

```bash
git clone https://github.com/ShayanTxT/WinIsland.git
cd WinIsland
pip install -r requirements.txt
```

Run WinIsland:

- **Windowless launcher**: double-click **`WinIsland.bat`** or **`run_island.pyw`**
- **Console launcher**:

```bash
python run_island.py
```

User settings are saved to `%APPDATA%\WinIsland\settings.json`.

---

## Shortcuts & Gestures

| Action | Shortcut / Gesture |
| --- | --- |
| Expand / Collapse | `Ctrl + Alt + Space` or left-click the pill |
| Open Settings | Right-click the pill |
| Collapse | `Esc` or click anywhere outside the expanded card |
| Quick Master Volume | Scroll mouse wheel over the collapsed pill |
| Quick Drop Shelf | Drag files onto the collapsed pill |
| Quit Application | Right-click System Tray icon → **Quit WinIsland** |

---

## Project Structure

```text
WinIsland/
├── README.md                  # English documentation
├── README.fa.md               # Persian documentation (مستندات فارسی)
├── LICENSE                    # MIT License
├── requirements.txt           # Python dependencies
├── run_island.py              # Console entry point
├── run_island.pyw             # Windowless launcher
├── WinIsland.bat              # One-click Windows launcher
├── docs/                      # Showcase screenshots
└── win_island/
    ├── app.py                 # QApplication, workers, tray & single-instance IPC
    ├── config.py              # Settings persistence, EN/FA localization & autostart
    ├── bridge/
    │   ├── __init__.py        # Thread-safe csc.exe JIT bridge loader
    │   └── WinRTBridge.cs     # C# WinRT bridge (SMTC media & Toast notifications)
    ├── qml_ui/
    │   ├── bridge.py          # QObject bridge & AppMixerModel
    │   ├── glyphs.py          # Anti-aliased vector glyph painter
    │   ├── image_provider.py  # Album art, thumbnails & glyph image provider
    │   ├── quick_window.py    # Direct3D 11 QQuickView, click-through & fullscreen hide
    │   └── qml/               # Qt Quick UI views & controls
    └── services/
        ├── audio_service.py   # Windows Core Audio master & per-app mixer
        ├── clipboard_service.py
        ├── fullscreen.py      # Fullscreen & maximized window detector
        ├── media_service.py   # Media session state & accent color extractor
        ├── notif_service.py   # Windows Toast listener worker
        ├── system_service.py  # CPU, RAM, GPU, network & privacy monitor
        └── timer_service.py   # Pomodoro & stopwatch timer service
```

---

## License

Released under the [MIT License](LICENSE).
