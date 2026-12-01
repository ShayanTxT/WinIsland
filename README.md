# WinIsland — Dynamic Island for Windows 11

<p align="center">
  <img src="docs/preview.png" alt="WinIsland Expanded Media Hub Preview" width="640" />
</p>

A hardware-accelerated **Dynamic Island** for **Windows 11**, built with **PySide6 (Direct3D 11 QQuickView)**, spring physics, and a native **.NET WinRT C# bridge** (`pythonnet` + `csc.exe`).

---

## Features

- **100Hz Hardware-Accelerated QML Shell**: Smooth `SpringAnimation` transitions, adaptive artwork ambient glow, liquid metaball split bubble when a focus timer runs alongside media, and selectable **Floating Pill** or **Top Notch** modes.
- **True Cross-Process Click-Through**: Dynamically toggles `WS_EX_TRANSPARENT` around the exact rounded pill/card geometry so mouse clicks, drags, and scrolls pass cleanly to windows underneath.
- **Multi-Source Media Hub (WinRT SMTC)**:
  - Live track metadata, album cover preview, scrubbable timeline seek bar, and multi-session switching (`Spotify`, `Chrome`, `Edge`, `Media Player`, `Telegram`, etc.).
  - Hover mini transport controls (`Previous` / `Play-Pause` / `Next`) on the collapsed pill + click album art to bring the player window forward.
- **Per-App Audio Mixer & Master Volume**: Real-time Windows Core Audio mixer (`pycaw`) with individual app sliders, mute toggles, live peak level meters, and mouse-wheel volume adjustment on the collapsed pill.
- **Privacy Indicators**: Orange microphone and green camera status dots plus OSD alerts whenever an app accesses your mic or webcam.
- **Drop Shelf**: Drag and drop files onto the pill, preview thumbnails/icons, drag individual or all files out (`Drag All`), zip items, or copy file paths.
- **Clipboard History**: Automatic text clipboard history with pin, copy, delete, and clear-unpinned controls.
- **Focus Timer & Quick Calculator**: Pomodoro countdown + stopwatch modes with live split-pill progress ring and a scratchpad that evaluates inline math starting with `=` (e.g. `= 12 * 8`).
- **Live Toast Notifications & OSD**: Windows notification listener (`UserNotificationListener`) plus clean OSD overlays for Volume, Caps Lock, and Num Lock.
- **System Telemetry & Customization**: `CPU`, `RAM`, `GPU` (`nvidia-smi`), network throughput, battery status, UI scale / top margin / horizontal offset sliders, multi-monitor switching, **English / فارسی** UI (with Jalali date), and Windows autostart toggle.
- **Smart Fullscreen & Maximized Auto-Hide**: Smoothly slides upward and hides whenever a foreground app is fullscreen or maximized, and slides back down when restored (`Ctrl + Alt + Space` brings the island down on demand at any time).

---

## Requirements

- **OS**: Windows 11 (x64)
- **Python**: 3.11+ (tested on Python 3.13)
- **Built-in Windows Components**: `.NET Framework 4.x` (`csc.exe`) & Windows `WinMetadata` (`Windows.*.winmd`) — used automatically at first launch to compile [`WinRTBridge.cs`](win_island/bridge/WinRTBridge.cs) locally.
- **Optional**: `nvidia-smi` (included with NVIDIA drivers) for live GPU metrics.

---

## Installation & Run

```bash
git clone https://github.com/<your-username>/WinIsland.git
cd WinIsland
pip install -r requirements.txt
```

Launch WinIsland:

- **Silent GUI launcher**: double-click `WinIsland.bat` or `run_island.pyw`
- **Console mode**:

```bash
python run_island.py
```

Settings are persisted automatically in `%APPDATA%\WinIsland\settings.json`.

---

## Shortcuts & Gestures

| Action | Control |
| --- | --- |
| Expand / Collapse | `Ctrl + Alt + Space` or left-click pill |
| Open Settings | Right-click pill |
| Collapse | `Esc` or click outside the expanded card |
| Quick Volume | Scroll mouse wheel over collapsed pill |
| Quick File Drop | Drag files over the pill to open Drop Shelf |
| Quit Completely | Right-click the System Tray icon → **Quit WinIsland** |

---

## Project Structure

```text
WinIsland/
├── run_island.py              # Console entry point
├── run_island.pyw             # Windowless Windows launcher
├── WinIsland.bat              # One-click Windows launcher
├── requirements.txt           # Python dependencies
├── win_island/
│   ├── app.py                 # QApplication, workers, tray & single-instance IPC
│   ├── config.py              # Persistent settings, localization (EN/FA), autostart
│   ├── bridge/
│   │   ├── __init__.py        # Thread-safe csc.exe JIT compiler/loader
│   │   └── WinRTBridge.cs     # C# WinRT bridge (SMTC media + Toast notifications)
│   ├── qml_ui/
│   │   ├── bridge.py          # Qt property/slot bridge & AppAudioMixer model
│   │   ├── glyphs.py          # Anti-aliased QPainter vector icon renderer
│   │   ├── image_provider.py  # QQuickImageProvider for art, files & glyphs
│   │   ├── quick_window.py    # Direct3D 11 QQuickView, click-through & fullscreen hide
│   │   └── qml/               # Qt Quick UI views & controls
│   └── services/
│       ├── audio_service.py   # Windows Core Audio master & per-app mixer
│       ├── clipboard_service.py
│       ├── fullscreen.py      # Fullscreen & maximized window detector
│       ├── media_service.py   # Media session state & accent color extractor
│       ├── notif_service.py   # Windows Toast listener worker
│       ├── system_service.py  # CPU, RAM, GPU, network & privacy monitor
│       └── timer_service.py   # Pomodoro & stopwatch timer service
```

---

## معرفی فارسی

**WinIsland** یک داینامیک آیلند سخت‌افزاری (۱۰۰ هرتز با موتور `Direct3D 11 / Qt Quick`) برای ویندوز ۱۱ است که شامل کنترل مدیا چندمنبعی، میکسر صدای برنامه‌ها، نشانگر حریم خصوصی دوربین/میکروفون، قفسه فایل (`Drop Shelf`)، تاریخچه کلیپ‌بورد، تایمر پومودورو و کرنومتر، ماشین‌حساب فوری با `=`، اعلان‌های زنده ویندوز، مانیتور سیستم، زبان دوزبانه (**فارسی / English** با تاریخ شمسی)، عبور کامل کلیک موس از اطراف جزیره و پنهان‌شدن خودکار هوشمند هنگام ماکسیمایز یا تمام‌صفحه شدن برنامه‌هاست.

---

## License

Released under the [MIT License](LICENSE).
