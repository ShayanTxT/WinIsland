"""Persistent configuration, localization strings, Jalali date helper, and Windows startup."""

from __future__ import annotations

import datetime as _dt
import json
import os
import sys
import winreg
from dataclasses import asdict, dataclass
from pathlib import Path

APP_NAME = "WinIsland"
RUN_REG_PATH = r"Software\Microsoft\Windows\CurrentVersion\Run"


def get_config_dir() -> Path:
    appdata = os.environ.get("APPDATA") or str(Path.home())
    cfg_dir = Path(appdata) / APP_NAME
    cfg_dir.mkdir(parents=True, exist_ok=True)
    return cfg_dir


@dataclass
class IslandSettings:
    # Style & positioning
    style_mode: str = "pill"          # "pill" | "notch"
    top_margin: int = 10              # px from top in pill mode
    horizontal_offset: int = 0        # px offset from monitor center
    monitor_index: int = 0            # 0 = primary monitor
    ui_scale: float = 1.0             # 0.85 .. 1.25
    language: str = "en"              # "en" | "fa"

    # Behavior
    auto_hide_fullscreen: bool = True
    hover_peek: bool = True
    hover_controls: bool = True
    hover_auto_expand: bool = False
    scroll_volume: bool = True
    show_idle_clock: bool = True
    show_volume_osd: bool = True
    show_lock_osd: bool = True
    show_privacy_osd: bool = True
    show_notifications: bool = True
    ambient_glow: bool = True
    start_with_windows: bool = False

    # Quick notes & timer persisted across restarts
    quick_note: str = ""
    pomodoro_minutes: int = 25

    @classmethod
    def load(cls) -> "IslandSettings":
        path = get_config_dir() / "settings.json"
        if not path.exists():
            s = cls()
            s.start_with_windows = is_autostart_enabled()
            return s
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
            valid = set(cls.__dataclass_fields__)
            filtered = {k: v for k, v in raw.items() if k in valid}
            s = cls(**filtered)
            s.start_with_windows = is_autostart_enabled()
            return s
        except Exception:
            return cls()

    def save(self) -> None:
        path = get_config_dir() / "settings.json"
        try:
            path.write_text(
                json.dumps(asdict(self), indent=2, ensure_ascii=False),
                encoding="utf-8",
            )
        except Exception:
            pass


def _launch_command() -> str:
    if getattr(sys, "frozen", False):
        return f'"{sys.executable}"'
    root_dir = Path(__file__).resolve().parent.parent
    pyw = Path(sys.executable).with_name("pythonw.exe")
    exe = str(pyw if pyw.exists() else Path(sys.executable))
    launcher = root_dir / "run_island.pyw"
    return f'"{exe}" "{launcher}"'


def is_autostart_enabled() -> bool:
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_REG_PATH, 0, winreg.KEY_READ) as key:
            winreg.QueryValueEx(key, APP_NAME)
            return True
    except FileNotFoundError:
        return False
    except Exception:
        return False


def set_autostart_enabled(enabled: bool) -> bool:
    try:
        with winreg.OpenKey(
            winreg.HKEY_CURRENT_USER,
            RUN_REG_PATH,
            0,
            winreg.KEY_SET_VALUE,
        ) as key:
            if enabled:
                winreg.SetValueEx(key, APP_NAME, 0, winreg.REG_SZ, _launch_command())
            else:
                try:
                    winreg.DeleteValue(key, APP_NAME)
                except FileNotFoundError:
                    pass
        return True
    except Exception:
        return False


def gregorian_to_jalali(gy: int, gm: int, gd: int) -> tuple[int, int, int]:
    g_d_m = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334]
    gy2 = gy + 1 if gm > 2 else gy
    days = (
        355666
        + (365 * gy)
        + ((gy2 + 3) // 4)
        - ((gy2 + 99) // 100)
        + ((gy2 + 399) // 400)
        + gd
        + g_d_m[gm - 1]
    )
    jy = -1595 + (33 * (days // 12053))
    days %= 12053
    jy += 4 * (days // 1461)
    days %= 1461
    if days > 365:
        jy += (days - 1) // 365
        days = (days - 1) % 365
    if days < 186:
        jm = 1 + (days // 31)
        jd = 1 + (days % 31)
    else:
        jm = 7 + ((days - 186) // 30)
        jd = 1 + ((days - 186) % 30)
    return jy, jm, jd


_JALALI_MONTHS = (
    "فروردین",
    "اردیبهشت",
    "خرداد",
    "تیر",
    "مرداد",
    "شهریور",
    "مهر",
    "آبان",
    "آذر",
    "دی",
    "بهمن",
    "اسفند",
)
def formatted_today(lang: str) -> str:
    now = _dt.datetime.now()
    if lang == "fa":
        jy, jm, jd = gregorian_to_jalali(now.year, now.month, now.day)
        return f"{jd} {_JALALI_MONTHS[jm - 1]} • {now:%H:%M}"
    return f"{now:%b %d • %H:%M}"


STRINGS: dict[str, dict[str, str]] = {
    "en": {
        "tab_media": "Media",
        "tab_mixer": "Mixer",
        "tab_timer": "Focus",
        "tab_shelf": "Shelf",
        "tab_clip": "Clipboard",
        "tab_system": "System",
        "tab_alerts": "Alerts",
        "tab_settings": "Settings",
        "no_media": "Nothing Playing",
        "no_media_sub": "Play audio in Spotify, Chrome, or any app",
        "drop_hint": "Stage & transfer files",
        "drop_sub": "Drag files onto the Island or click + to stage them",
        "drag_all": "Drag All",
        "zip_all": "Zip",
        "clear_all": "Clear",
        "copy_paths": "Copy Paths",
        "timer_ready": "Focus Timer",
        "start": "Start",
        "pause": "Pause",
        "resume": "Resume",
        "reset": "Reset",
        "stopwatch": "Stopwatch",
        "timer_done": "Timer Finished",
        "volume": "Volume",
        "muted": "Muted",
        "caps_on": "CAPS LOCK ON",
        "caps_off": "CAPS LOCK OFF",
        "num_on": "NUM LOCK ON",
        "num_off": "NUM LOCK OFF",
        "mic_active": "Microphone Active",
        "cam_active": "Camera Active",
        "notifications": "Recent Notifications",
        "no_notifs": "No recent notifications",
        "no_audio_apps": "No active app audio streams",
        "master_vol": "Master Output",
        "no_clipboard": "Copy text anywhere to capture history",
        "copied": "Copied",
        "style_pill": "Floating Pill",
        "style_notch": "Top Notch",
        "fullscreen_hide": "Hide in Fullscreen",
        "show_osd": "Volume && Key OSD",
        "show_notifs": "Live Notifications",
        "ambient_glow": "Album Ambient Glow",
        "hover_controls": "Hover Mini-Controls",
        "hover_expand": "Expand on Hover",
        "privacy_osd": "Mic && Cam Privacy",
        "autostart": "Start with Windows",
        "scale": "Scale",
        "top_margin": "Top Gap",
        "h_offset": "Offset X",
        "quick_note": "Quick Scratchpad or math (= 125 * 4.5)...",
        "cpu": "CPU",
        "ram": "RAM",
        "gpu": "GPU",
        "net": "NET",
        "battery": "PWR",
    },
    "fa": {
        "tab_media": "رسانه",
        "tab_mixer": "میکسر صدا",
        "tab_timer": "تمرکز",
        "tab_shelf": "قفسه فایل",
        "tab_clip": "کلیپ‌بورد",
        "tab_system": "سیستم",
        "tab_alerts": "اعلان‌ها",
        "tab_settings": "تنظیمات",
        "no_media": "در حال حاضر چیزی پخش نمی‌شود",
        "no_media_sub": "در مرورگر، اسپاتیفای یا تلگرام پخش کنید",
        "drop_hint": "قفسه موقت جابه‌جایی فایل",
        "drop_sub": "فایل‌ها را روی جزیره بکشید یا + را بزنید",
        "drag_all": "کشیدن همه",
        "zip_all": "زیپ",
        "clear_all": "پاک کردن",
        "copy_paths": "کپی مسیر",
        "timer_ready": "تایمر تمرکز",
        "start": "شروع",
        "pause": "توقف",
        "resume": "ادامه",
        "reset": "ریست",
        "stopwatch": "کرنومتر",
        "timer_done": "زمان تایمر تمام شد",
        "volume": "صدا",
        "muted": "بی‌صدا",
        "caps_on": "CAPS LOCK روشن",
        "caps_off": "CAPS LOCK خاموش",
        "num_on": "NUM LOCK روشن",
        "num_off": "NUM LOCK خاموش",
        "mic_active": "میکروفون فعال شد",
        "cam_active": "وب‌کم فعال شد",
        "notifications": "اعلان‌های اخیر",
        "no_notifs": "اعلان جدیدی نیست",
        "no_audio_apps": "هیچ برنامه صوتی فعالی نیست",
        "master_vol": "صدای اصلی",
        "no_clipboard": "هر متنی کپی کنید اینجا ذخیره می‌شود",
        "copied": "کپی شد",
        "style_pill": "کپسول شناور",
        "style_notch": "ناچ بالای صفحه",
        "fullscreen_hide": "مخفی در تمام‌صفحه",
        "show_osd": "نمایش صدا و کلیدها",
        "show_notifs": "اعلان‌های زنده",
        "ambient_glow": "درخشش کاور آلبوم",
        "hover_controls": "کنترل سریع روی کپسول",
        "hover_expand": "بازشدن خودکار با هاور",
        "privacy_osd": "هشدار میکروفون و دوربین",
        "autostart": "اجرا همراه با ویندوز",
        "scale": "مقیاس",
        "top_margin": "فاصله از بالا",
        "h_offset": "جابه‌جایی افقی",
        "quick_note": "یادداشت سریع یا ماشین‌حساب (= 125 * 4.5)...",
        "cpu": "پردازنده",
        "ram": "رم",
        "gpu": "گرافیک",
        "net": "شبکه",
        "battery": "باتری",
    },
}


def tr(lang: str, key: str) -> str:
    table = STRINGS.get(lang) or STRINGS["en"]
    return table.get(key, STRINGS["en"].get(key, key))
