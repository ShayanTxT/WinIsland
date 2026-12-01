"""Windows SMTC media session service, multi-session switcher, and focus helper."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import io
import json
import queue
import time
from dataclasses import dataclass, field

from PIL import Image
from PySide6.QtCore import QObject, QThread, Signal
from PySide6.QtGui import QColor, QImage

from win_island.bridge import get_native_bridge

APP_ACCENT_FALLBACKS: dict[str, str] = {
    "Spotify": "#1DB954",
    "Chrome": "#FF453A",
    "Edge": "#38BDF8",
    "Brave": "#FB923C",
    "Firefox": "#FF7139",
    "Telegram": "#38BDF8",
    "Media Player": "#A855F7",
    "vlc": "#F97316",
}


@dataclass
class MediaSessionInfo:
    app: str
    app_id: str
    status: str


@dataclass
class MediaState:
    active: bool = False
    app: str = ""
    app_id: str = ""
    title: str = ""
    artist: str = ""
    album: str = ""
    status: str = "Closed"
    start_sec: float = 0.0
    end_sec: float = 0.0
    pos_sec: float = 0.0
    updated_monotonic: float = 0.0
    can_play: bool = False
    can_pause: bool = False
    can_next: bool = False
    can_prev: bool = False
    can_seek: bool = False
    thumb_key: str = ""
    accent_hex: str = "#7C5CFF"
    sessions: list[MediaSessionInfo] = field(default_factory=list)

    @property
    def is_playing(self) -> bool:
        return self.active and self.status == "Playing"

    def estimated_position(self) -> float:
        if not self.active:
            return 0.0
        pos = self.pos_sec
        if self.is_playing and self.updated_monotonic > 0:
            pos += max(0.0, time.monotonic() - self.updated_monotonic)
        if self.end_sec > 0.0:
            return max(0.0, min(self.end_sec, pos))
        return max(0.0, pos)


def extract_accent_color(image_bytes: bytes, app_name: str) -> QColor:
    if image_bytes:
        try:
            with Image.open(io.BytesIO(image_bytes)) as img:
                thumb = img.convert("RGB").resize((24, 24), Image.Resampling.BILINEAR)
                best_score = -1.0
                best_rgb = (124, 92, 255)
                for r, g, b in thumb.getdata():
                    mx = max(r, g, b)
                    mn = min(r, g, b)
                    sat = (mx - mn) / 255.0
                    lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
                    if lum < 0.14 or lum > 0.92:
                        continue
                    score = sat * 2.2 + (1.0 - abs(lum - 0.55)) * 0.6
                    if score > best_score:
                        best_score = score
                        best_rgb = (r, g, b)
                if best_score > 0.12:
                    c = QColor(*best_rgb)
                    h, s, v, _ = c.getHsvF()
                    return QColor.fromHsvF(max(0.0, h), max(0.35, s), max(0.68, min(0.95, v)))
        except Exception:
            pass
    return QColor(APP_ACCENT_FALLBACKS.get(app_name, "#7C5CFF"))


def focus_media_app_window(app_name: str, app_id: str = "") -> bool:
    """Best-effort bring the active media player's window to foreground."""
    try:
        import psutil

        keywords = [app_name.lower()]
        if "chrome" in app_id.lower() or app_name == "Chrome":
            keywords.append("chrome")
        elif "edge" in app_id.lower() or app_name == "Edge":
            keywords.append("msedge")
        elif "telegram" in app_id.lower() or app_name == "Telegram":
            keywords.append("telegram")
        elif "spotify" in app_id.lower() or app_name == "Spotify":
            keywords.append("spotify")

        target_pids: set[int] = set()
        for proc in psutil.process_iter(["pid", "name"]):
            pname = (proc.info.get("name") or "").lower()
            if any(k in pname for k in keywords if k):
                target_pids.add(int(proc.info["pid"]))

        if not target_pids:
            return False

        user32 = ctypes.windll.user32
        found_hwnd = 0

        EnumWindowsProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

        def cb(hwnd, _lparam):
            nonlocal found_hwnd
            if not user32.IsWindowVisible(hwnd):
                return True
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value in target_pids:
                length = user32.GetWindowTextLengthW(hwnd)
                if length > 0:
                    found_hwnd = hwnd
                    return False
            return True

        user32.EnumWindows(EnumWindowsProc(cb), 0)
        if found_hwnd:
            if user32.IsIconic(found_hwnd):
                user32.ShowWindow(found_hwnd, 9)  # SW_RESTORE
            user32.SetForegroundWindow(found_hwnd)
            return True
    except Exception:
        pass
    return False


class MediaWorker(QObject):
    state_updated = Signal(object, object)  # (MediaState, QImage | None)

    def __init__(self) -> None:
        super().__init__()
        self._running = False
        self._cmd_queue: queue.Queue[tuple[str, object]] = queue.Queue()
        self._last_thumb_key = ""
        self._cached_qimage: QImage | None = None
        self._cached_accent = QColor("#7C5CFF")
        self._last_payload = ""

    def send_command(self, action: str, arg: object = 0.0) -> None:
        self._cmd_queue.put((action, arg))

    def run(self) -> None:
        self._running = True
        bridge = get_native_bridge()
        last_poll = 0.0

        while self._running:
            acted = False
            while not self._cmd_queue.empty():
                try:
                    action, arg = self._cmd_queue.get_nowait()
                except queue.Empty:
                    break
                if bridge is not None:
                    try:
                        if action == "toggle":
                            bridge.TogglePlayPause()
                        elif action == "next":
                            bridge.NextTrack()
                        elif action == "prev":
                            bridge.PrevTrack()
                        elif action == "seek":
                            bridge.SeekSeconds(float(arg))
                        elif action == "select_session":
                            bridge.SelectSessionByAppId(str(arg or ""))
                        acted = True
                    except Exception:
                        pass

            now = time.monotonic()
            if acted or (now - last_poll >= 0.35):
                last_poll = now
                if bridge is None:
                    bridge = get_native_bridge()
                if bridge is not None:
                    try:
                        raw = str(bridge.GetMediaSnapshot())
                        data = json.loads(raw)
                        self._process_snapshot(bridge, data)
                    except Exception:
                        pass

            QThread.msleep(40)

    def _process_snapshot(self, bridge, data: dict) -> None:
        if not data.get("active"):
            if self._last_payload != "inactive":
                self._last_payload = "inactive"
                self._last_thumb_key = ""
                self._cached_qimage = None
                self.state_updated.emit(MediaState(active=False), None)
            return

        thumb_key = str(data.get("thumbKey") or "")
        thumb_len = int(data.get("thumbLen") or 0)
        app_name = str(data.get("app") or "Media")

        if thumb_key != self._last_thumb_key:
            self._last_thumb_key = thumb_key
            raw_bytes = b""
            if thumb_len > 0:
                try:
                    net_bytes = bridge.GetCachedThumbnail()
                    if net_bytes is not None:
                        raw_bytes = bytes(net_bytes)
                except Exception:
                    raw_bytes = b""

            qimg = QImage()
            if raw_bytes and qimg.loadFromData(raw_bytes):
                self._cached_qimage = qimg
            else:
                self._cached_qimage = None
            self._cached_accent = extract_accent_color(raw_bytes, app_name)

        sessions = [
            MediaSessionInfo(
                app=str(s.get("app") or "Media"),
                app_id=str(s.get("appId") or ""),
                status=str(s.get("status") or ""),
            )
            for s in (data.get("sessions") or [])
        ]

        state = MediaState(
            active=True,
            app=app_name,
            app_id=str(data.get("appId") or ""),
            title=str(data.get("title") or app_name),
            artist=str(data.get("artist") or ""),
            album=str(data.get("album") or ""),
            status=str(data.get("status") or "Paused"),
            start_sec=float(data.get("startSec") or 0.0),
            end_sec=float(data.get("endSec") or 0.0),
            pos_sec=float(data.get("posSec") or 0.0),
            updated_monotonic=time.monotonic(),
            can_play=bool(data.get("canPlay")),
            can_pause=bool(data.get("canPause")),
            can_next=bool(data.get("canNext")),
            can_prev=bool(data.get("canPrev")),
            can_seek=bool(data.get("canSeek")),
            thumb_key=thumb_key,
            accent_hex=self._cached_accent.name(),
            sessions=sessions,
        )
        self._last_payload = f"{state.app}|{state.title}|{state.status}|{int(state.pos_sec)}|{len(sessions)}"
        self.state_updated.emit(state, self._cached_qimage)

    def stop(self) -> None:
        self._running = False
