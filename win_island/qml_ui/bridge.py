"""Qt Quick QObject bridge exposing WinIsland state, models, and native actions to QML."""

from __future__ import annotations

import ast
import math
import operator
import tempfile
import time
import zipfile
from pathlib import Path
from urllib.parse import quote

from PySide6.QtCore import (
    QAbstractListModel,
    QMimeData,
    QModelIndex,
    QObject,
    QPoint,
    QRectF,
    QUrl,
    Property,
    Qt,
    Signal,
    Slot,
)
from PySide6.QtGui import QColor, QDrag, QGuiApplication, QImage
from PySide6.QtWidgets import QApplication, QFileDialog

from win_island.config import IslandSettings, formatted_today, set_autostart_enabled, tr
from win_island.qml_ui.image_provider import IslandImageProvider
from win_island.services.audio_service import AppAudioSession, AudioSnapshot, SpectrumSynthesizer
from win_island.services.clipboard_service import ClipItem
from win_island.services.media_service import MediaState, focus_media_app_window
from win_island.services.notif_service import ToastItem
from win_island.services.system_service import PrivacyStatus, SystemStats
from win_island.services.timer_service import TimerService, TimerSnapshot

_SAFE_OPS = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.Div: operator.truediv,
    ast.FloorDiv: operator.floordiv,
    ast.Mod: operator.mod,
    ast.Pow: operator.pow,
    ast.USub: operator.neg,
    ast.UAdd: operator.pos,
}


def _safe_eval_math(expr: str) -> str:
    expr = expr.strip()
    if not expr.startswith("="):
        return ""
    body = expr[1:].strip().replace("^", "**").replace("×", "*").replace("÷", "/")
    if not body or len(body) > 64:
        return ""
    try:
        tree = ast.parse(body, mode="eval")

        def _eval(node):
            if isinstance(node, ast.Expression):
                return _eval(node.body)
            if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)):
                return float(node.value)
            if isinstance(node, ast.UnaryOp) and type(node.op) in _SAFE_OPS:
                return _SAFE_OPS[type(node.op)](_eval(node.operand))
            if isinstance(node, ast.BinOp) and type(node.op) in _SAFE_OPS:
                return _SAFE_OPS[type(node.op)](_eval(node.left), _eval(node.right))
            raise ValueError("unsupported")

        res = _eval(tree)
        if not math.isfinite(res):
            return ""
        if abs(res - round(res)) < 1e-9:
            return f"= {int(round(res)):,}"
        return f"= {res:,.4f}".rstrip("0").rstrip(".")
    except Exception:
        return ""


def _fmt_size(p: Path) -> str:
    try:
        if p.is_dir():
            return "Folder"
        b = p.stat().st_size
        for u in ("B", "KB", "MB", "GB"):
            if b < 1024 or u == "GB":
                return f"{b:.0f} {u}" if u == "B" else f"{b:.1f} {u}"
            b /= 1024.0
    except Exception:
        pass
    return "File"


def _fmt_net(kbps: float) -> str:
    if kbps >= 1024.0:
        return f"{kbps / 1024.0:.1f} MB/s"
    return f"{kbps:.0f} KB/s"


def _fmt_mm_ss(sec: float) -> str:
    s = max(0, int(sec))
    h, rem = divmod(s, 3600)
    m, ss = divmod(rem, 60)
    return f"{h}:{m:02d}:{ss:02d}" if h > 0 else f"{m}:{ss:02d}"


class AppMixerModel(QAbstractListModel):
    """In-place list model for per-app audio sessions so sliders never reset during drag."""

    PidRole = Qt.ItemDataRole.UserRole + 1
    NameRole = Qt.ItemDataRole.UserRole + 2
    VolumeRole = Qt.ItemDataRole.UserRole + 3
    MutedRole = Qt.ItemDataRole.UserRole + 4
    PeakRole = Qt.ItemDataRole.UserRole + 5

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._items: list[AppAudioSession] = []
        self._opt_until: dict[int, float] = {}

    def set_optimistic_volume(self, pid: int, val: float) -> None:
        clamped = max(0.0, min(1.0, float(val)))
        for i, item in enumerate(self._items):
            if item.pid == pid:
                self._opt_until[pid] = time.monotonic() + 0.22
                item.volume = clamped
                if clamped > 0.005:
                    item.muted = False
                idx = self.index(i)
                self.dataChanged.emit(idx, idx, [self.VolumeRole, self.MutedRole])
                break

    def toggle_optimistic_mute(self, pid: int) -> None:
        for i, item in enumerate(self._items):
            if item.pid == pid:
                self._opt_until[pid] = time.monotonic() + 0.22
                item.muted = not item.muted
                idx = self.index(i)
                self.dataChanged.emit(idx, idx, [self.MutedRole])
                break

    def rowCount(self, parent: QModelIndex = QModelIndex()) -> int:
        return 0 if parent.isValid() else len(self._items)

    def roleNames(self) -> dict[int, bytes]:
        return {
            self.PidRole: b"pid",
            self.NameRole: b"name",
            self.VolumeRole: b"volume",
            self.MutedRole: b"muted",
            self.PeakRole: b"peak",
        }

    def data(self, index: QModelIndex, role: int = Qt.ItemDataRole.DisplayRole):
        if not index.isValid() or not (0 <= index.row() < len(self._items)):
            return None
        s = self._items[index.row()]
        if role == self.PidRole:
            return s.pid
        if role == self.NameRole:
            return s.name
        if role == self.VolumeRole:
            return s.volume
        if role == self.MutedRole:
            return s.muted
        if role == self.PeakRole:
            return s.peak
        return None

    def sync(self, sessions: list[AppAudioSession]) -> None:
        old_keys = [(s.pid, s.name) for s in self._items]
        new_keys = [(s.pid, s.name) for s in sessions]
        if old_keys != new_keys:
            self.beginResetModel()
            self._items = list(sessions)
            self.endResetModel()
            return

        now = time.monotonic()
        for i, (old, new) in enumerate(zip(self._items, sessions)):
            eff = new
            if now < self._opt_until.get(new.pid, 0.0):
                eff = AppAudioSession(
                    pid=new.pid,
                    name=new.name,
                    volume=old.volume,
                    muted=old.muted,
                    peak=new.peak,
                )
            changed_roles = []
            if abs(old.volume - eff.volume) > 0.004:
                changed_roles.append(self.VolumeRole)
            if old.muted != eff.muted:
                changed_roles.append(self.MutedRole)
            if abs(old.peak - eff.peak) > 0.01:
                changed_roles.append(self.PeakRole)
            if changed_roles:
                self._items[i] = eff
                idx = self.index(i)
                self.dataChanged.emit(idx, idx, changed_roles)


class IslandBridge(QObject):
    # Signals to backend workers
    media_toggle_req = Signal()
    media_next_req = Signal()
    media_prev_req = Signal()
    media_seek_req = Signal(float)
    media_session_req = Signal(str)
    volume_set_req = Signal(float)
    mute_toggle_req = Signal()
    app_volume_set_req = Signal(int, float)
    app_mute_toggle_req = Signal(int)
    notif_dismiss_req = Signal(int)
    clip_copy_req = Signal(int)
    clip_pin_req = Signal(int)
    clip_delete_req = Signal(int)
    clip_clear_req = Signal()
    quit_req = Signal()

    # Signals to QML & window controller
    stateChanged = Signal()
    spectrumChanged = Signal()
    mediaTimeChanged = Signal()
    audioChanged = Signal()
    timerChanged = Signal()
    privacyChanged = Signal()
    osdChanged = Signal()
    systemChanged = Signal()
    notifsChanged = Signal()
    clipboardChanged = Signal()
    shelfChanged = Signal()
    settingsChanged = Signal()
    expandChanged = Signal()
    fullscreenHiddenChanged = Signal()
    clockChanged = Signal()
    repositionRequested = Signal()

    def __init__(
        self,
        settings: IslandSettings,
        timer_service: TimerService,
        image_provider: IslandImageProvider,
        parent: QObject | None = None,
    ) -> None:
        super().__init__(parent)
        self.settings = settings
        self.timer_service = timer_service
        self.image_provider = image_provider
        self._window = None

        self._media = MediaState()
        self._audio = AudioSnapshot()
        self._audio_inited = False
        self._optimistic_vol_until = 0.0
        self._optimistic_seek_until = 0.0
        self._mixer_model = AppMixerModel(self)
        self._sys = SystemStats()
        self._privacy = PrivacyStatus()
        self._timer_st = timer_service.state
        self._notifs: list[ToastItem] = []
        self._notif_access = "Allowed"
        self._clips: list[ClipItem] = []
        self._shelf_paths: list[str] = []

        self._spectrum = SpectrumSynthesizer(bands=9)
        self._spec_levels = [0.14] * 9
        self._last_spec_t = time.monotonic()

        self._art_rev = 0
        self._has_art = False
        self._last_art_key = ""
        self._accent_color = "#7C5CFF"

        self._expanded = False
        self._fullscreen_hidden = False
        self._active_tab = "media"
        self._osd_kind = ""
        self._osd_title = ""
        self._osd_body = ""
        self._osd_app = ""
        self._osd_value = 0.0
        self._osd_flag = False
        self._osd_expires = 0.0

        self._clock_str = time.strftime("%H:%M")
        self._header_date_str = formatted_today(self.settings.language)
        self._calc_result = ""
        self.modal_open = False

        # Live hit rectangles reported by QML for WM_NCHITTEST
        self.hit_main_rect = QRectF(230, 10, 180, 34)
        self.hit_split_rect = QRectF()

    def attach_window(self, win) -> None:
        self._window = win

    # ------------------------------------------------------------------
    # Hit rect & tick helpers
    # ------------------------------------------------------------------

    @Slot(float, float, float, float, float, float, float, float)
    def updateHitRects(
        self, mx: float, my: float, mw: float, mh: float,
        sx: float, sy: float, sw: float, sh: float,
    ) -> None:
        self.hit_main_rect = QRectF(mx, my, mw, mh)
        self.hit_split_rect = QRectF(sx, sy, sw, sh) if sw > 2.0 else QRectF()

    def check_timers(self) -> None:
        now = time.monotonic()
        if self._osd_kind and now >= self._osd_expires:
            self._osd_kind = ""
            self.osdChanged.emit()

        new_clk = time.strftime("%H:%M")
        new_hdr = formatted_today(self.settings.language)
        if new_clk != self._clock_str or new_hdr != self._header_date_str:
            self._clock_str = new_clk
            self._header_date_str = new_hdr
            self.clockChanged.emit()

        if self._media.active and self._media.is_playing:
            self.mediaTimeChanged.emit()

    # ------------------------------------------------------------------
    # Updates from Python workers
    # ------------------------------------------------------------------

    def on_media_updated(self, state: MediaState, art_img: QImage | None) -> None:
        now = time.monotonic()
        same_track = (
            state.active
            and self._media.active
            and state.app_id == self._media.app_id
            and state.title == self._media.title
        )
        if same_track and now < self._optimistic_seek_until:
            est = self._media.estimated_position()
            if abs(state.pos_sec - est) > 1.25:
                state.pos_sec = est
                state.updated_monotonic = now
            else:
                self._optimistic_seek_until = 0.0
        self._media = state
        art_key = f"{state.thumb_key}|{art_img is not None}"
        if art_key != self._last_art_key:
            self._last_art_key = art_key
            self.image_provider.set_album_art(art_img)
            self._has_art = art_img is not None and not art_img.isNull()
            self._art_rev += 1
        self._accent_color = state.accent_hex if state.active else "#7C5CFF"
        self.stateChanged.emit()
        self.mediaTimeChanged.emit()

    def on_audio_snapshot(self, snap: AudioSnapshot) -> None:
        prev = self._audio
        now = time.monotonic()
        if now < self._optimistic_vol_until and snap.available:
            snap.volume = prev.volume
            snap.muted = prev.muted
        self._audio = snap
        self._mixer_model.sync(snap.app_sessions)
        dt = max(0.01, min(0.1, now - self._last_spec_t))
        self._last_spec_t = now
        self._spec_levels = self._spectrum.step(snap.peak, self._media.is_playing, dt)
        if (
            not self._audio_inited
            or abs(prev.volume - snap.volume) > 0.003
            or prev.muted != snap.muted
            or prev.device_name != snap.device_name
            or len(prev.app_sessions) != len(snap.app_sessions)
        ):
            self._audio_inited = True
            self.audioChanged.emit()
        self.spectrumChanged.emit()

    def on_volume_changed(self, vol: float, muted: bool) -> None:
        if self._expanded or not self.settings.show_volume_osd:
            return
        self._show_osd("volume", "", "", "", vol, muted, 1.85)

    def on_lock_key_toggled(self, which: str, is_on: bool) -> None:
        if self._expanded or not self.settings.show_lock_osd:
            return
        key = f"{which}_{'on' if is_on else 'off'}"
        self._show_osd("lock", tr(self.settings.language, key), "", "", 0.0, is_on, 1.65)

    def on_privacy_updated(self, priv: PrivacyStatus) -> None:
        self._privacy = priv
        self.privacyChanged.emit()

    def on_privacy_alert(self, kind: str, app_name: str) -> None:
        if self._expanded or not self.settings.show_privacy_osd:
            return
        lbl = tr(self.settings.language, "cam_active" if kind == "cam" else "mic_active")
        self._show_osd("privacy", f"{lbl} • {app_name}", "", kind, 0.0, False, 2.4)

    def on_system_stats(self, stats: SystemStats) -> None:
        self._sys = stats
        self.systemChanged.emit()

    def on_notifications_updated(self, items: list[ToastItem], access: str) -> None:
        old_sig = [(n.notif_id, n.title, n.body) for n in self._notifs]
        new_sig = [(n.notif_id, n.title, n.body) for n in items]
        if old_sig == new_sig and self._notif_access == access:
            return
        self._notifs = items
        self._notif_access = access
        self.notifsChanged.emit()

    def on_new_notification(self, item: ToastItem) -> None:
        if self._expanded or not self.settings.show_notifications:
            return
        self._show_osd("notif", item.title, item.body, item.app, 0.0, False, 4.2)

    def on_timer_updated(self, snap: TimerSnapshot) -> None:
        self._timer_st = snap
        self.timerChanged.emit()

    def on_timer_finished(self) -> None:
        import winsound
        try:
            winsound.MessageBeep(winsound.MB_ICONASTERISK)
        except Exception:
            pass
        if not self._expanded:
            self._show_osd(
                "timer_done", tr(self.settings.language, "timer_done"), "", "", 0.0, False, 4.0
            )

    def on_clipboard_updated(self, items: list[ClipItem]) -> None:
        self._clips = items
        self.clipboardChanged.emit()

    def _show_osd(
        self, kind: str, title: str, body: str, app: str, value: float, flag: bool, duration: float
    ) -> None:
        if self._fullscreen_hidden:
            return
        self._osd_kind = kind
        self._osd_title = title
        self._osd_body = body
        self._osd_app = app
        self._osd_value = value
        self._osd_flag = flag
        self._osd_expires = time.monotonic() + duration
        self.osdChanged.emit()

    # ------------------------------------------------------------------
    # Expand / Collapse / Tab actions
    # ------------------------------------------------------------------

    @Slot()
    def toggleExpand(self) -> None:
        if self._expanded:
            self.collapse()
        else:
            self.expand("")

    @Slot()
    def activateWindowFocus(self) -> None:
        if self._window is not None:
            try:
                import ctypes
                hwnd = int(self._window.winId())
                ctypes.windll.user32.SetForegroundWindow(hwnd)
                self._window.requestActivate()
            except Exception:
                pass

    @Slot(str)
    def expand(self, tab: str = "") -> None:
        if tab:
            self._active_tab = tab
        elif not self._media.active and self._timer_st.active:
            self._active_tab = "timer"
        elif not self._media.active and self._shelf_paths:
            self._active_tab = "shelf"
        self._osd_kind = ""
        self._expanded = True
        self.osdChanged.emit()
        self.expandChanged.emit()

    @Slot()
    def collapse(self) -> None:
        if self._expanded:
            self._expanded = False
            self.expandChanged.emit()

    @Slot(str)
    def selectTab(self, tab: str) -> None:
        if tab != self._active_tab:
            self._active_tab = tab
            self.expandChanged.emit()

    # ------------------------------------------------------------------
    # Slots called by QML UI
    # ------------------------------------------------------------------

    @Slot()
    def mediaToggle(self) -> None:
        self.media_toggle_req.emit()

    @Slot()
    def mediaNext(self) -> None:
        self.media_next_req.emit()

    @Slot()
    def mediaPrev(self) -> None:
        self.media_prev_req.emit()

    @Slot(float)
    def mediaSeek(self, sec: float) -> None:
        sec_f = max(0.0, float(sec))
        self._optimistic_seek_until = time.monotonic() + 0.65
        self._media.pos_sec = min(self._media.end_sec, sec_f) if self._media.end_sec > 0 else sec_f
        self._media.updated_monotonic = time.monotonic()
        self.mediaTimeChanged.emit()
        self.media_seek_req.emit(sec_f)

    @Slot(str)
    def selectMediaSession(self, app_id: str) -> None:
        self.media_session_req.emit(app_id)

    @Slot()
    def focusMediaApp(self) -> None:
        if self._media.active:
            focus_media_app_window(self._media.app, self._media.app_id)

    @Slot(float)
    def setVolume(self, val: float) -> None:
        clamped = max(0.0, min(1.0, float(val)))
        self._optimistic_vol_until = time.monotonic() + 0.22
        self._audio.volume = clamped
        if clamped > 0.005:
            self._audio.muted = False
        self.audioChanged.emit()
        self.volume_set_req.emit(clamped)

    @Slot(float)
    def stepVolume(self, delta: float) -> None:
        self.setVolume(self._audio.volume + delta)

    @Slot()
    def toggleMute(self) -> None:
        self._optimistic_vol_until = time.monotonic() + 0.22
        self._audio.muted = not self._audio.muted
        self.audioChanged.emit()
        self.mute_toggle_req.emit()

    @Slot(int, float)
    def setAppVolume(self, pid: int, val: float) -> None:
        clamped = max(0.0, min(1.0, float(val)))
        self._mixer_model.set_optimistic_volume(pid, clamped)
        self.app_volume_set_req.emit(pid, clamped)

    @Slot(int)
    def toggleAppMute(self, pid: int) -> None:
        self._mixer_model.toggle_optimistic_mute(pid)
        self.app_mute_toggle_req.emit(pid)

    @Slot()
    def timerToggle(self) -> None:
        self.timer_service.start_or_toggle()

    @Slot()
    def timerReset(self) -> None:
        self.timer_service.reset()

    @Slot(int)
    def timerPreset(self, mins: int) -> None:
        self.timer_service.set_preset_minutes(mins)

    @Slot(int)
    def timerAdjust(self, delta_min: int) -> None:
        self.timer_service.adjust_minutes(delta_min)

    @Slot(str)
    def timerSetMode(self, mode: str) -> None:
        self.timer_service.set_mode(mode)

    @Slot(str)
    def setQuickNote(self, text: str) -> None:
        self.settings.quick_note = text
        self.settings.save()
        self._calc_result = _safe_eval_math(text)
        self.timerChanged.emit()

    @Slot()
    def copyCalcResult(self) -> None:
        if self._calc_result:
            QApplication.clipboard().setText(self._calc_result[2:].strip())

    # Shelf actions
    @Slot("QVariant")
    def addShelfUrls(self, urls) -> None:
        if hasattr(urls, "toVariant"):
            urls = urls.toVariant()
        added = False
        for raw in (urls or []):
            u = raw if isinstance(raw, QUrl) else QUrl(str(raw))
            local = u.toLocalFile() if u.isLocalFile() else str(raw)
            p = str(Path(local))
            if p not in self._shelf_paths and Path(p).exists():
                self._shelf_paths.append(p)
                added = True
        if added:
            self.shelfChanged.emit()

    @Slot()
    def browseAddShelfFiles(self) -> None:
        self.modal_open = True
        try:
            files, _ = QFileDialog.getOpenFileNames(None, "Add Files to WinIsland Shelf")
            if files:
                self.addShelfUrls(files)
        finally:
            self.modal_open = False

    @Slot(str)
    def removeShelfFile(self, path_str: str) -> None:
        if path_str in self._shelf_paths:
            self._shelf_paths.remove(path_str)
            self.shelfChanged.emit()

    @Slot()
    def clearShelf(self) -> None:
        if self._shelf_paths:
            self._shelf_paths.clear()
            self.shelfChanged.emit()

    @Slot()
    def copyShelfPaths(self) -> None:
        if self._shelf_paths:
            QApplication.clipboard().setText("\n".join(self._shelf_paths))

    @Slot()
    def zipShelfFiles(self) -> None:
        if not self._shelf_paths:
            return
        zip_path = Path(tempfile.gettempdir()) / f"WinIsland_Bundle_{int(time.time())}.zip"
        try:
            with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
                for raw in self._shelf_paths:
                    p = Path(raw)
                    if p.is_file():
                        zf.write(p, arcname=p.name)
                    elif p.is_dir():
                        for sub in p.rglob("*"):
                            if sub.is_file():
                                zf.write(sub, arcname=str(Path(p.name) / sub.relative_to(p)))
            self.addShelfUrls([str(zip_path)])
            QApplication.clipboard().setText(str(zip_path))
        except Exception:
            pass

    @Slot(str)
    def startFileDrag(self, path_str: str) -> None:
        if self._window is None or not Path(path_str).exists():
            return
        drag = QDrag(self._window)
        mime = QMimeData()
        mime.setUrls([QUrl.fromLocalFile(path_str)])
        drag.setMimeData(mime)
        drag.exec(Qt.DropAction.CopyAction | Qt.DropAction.MoveAction)

    @Slot()
    def startAllFilesDrag(self) -> None:
        if self._window is None or not self._shelf_paths:
            return
        drag = QDrag(self._window)
        mime = QMimeData()
        mime.setUrls([QUrl.fromLocalFile(p) for p in self._shelf_paths])
        drag.setMimeData(mime)
        drag.exec(Qt.DropAction.CopyAction | Qt.DropAction.MoveAction)

    # Clipboard & Notifs
    @Slot(int)
    def copyClipItem(self, item_id: int) -> None:
        self.clip_copy_req.emit(item_id)

    @Slot(int)
    def pinClipItem(self, item_id: int) -> None:
        self.clip_pin_req.emit(item_id)

    @Slot(int)
    def deleteClipItem(self, item_id: int) -> None:
        self.clip_delete_req.emit(item_id)

    @Slot()
    def clearUnpinnedClips(self) -> None:
        self.clip_clear_req.emit()

    @Slot(int)
    def dismissNotification(self, nid: int) -> None:
        self.notif_dismiss_req.emit(nid)

    # Settings
    @Slot(str)
    def setStyleMode(self, mode: str) -> None:
        self.settings.style_mode = "notch" if mode == "notch" else "pill"
        self.settings.save()
        self.settingsChanged.emit()

    @Slot(str)
    def setLanguage(self, lang: str) -> None:
        self.settings.language = "fa" if lang == "fa" else "en"
        self._header_date_str = formatted_today(self.settings.language)
        self.settings.save()
        self.clockChanged.emit()
        self.settingsChanged.emit()
        self.timerChanged.emit()
        self.systemChanged.emit()
        self.stateChanged.emit()
        self.privacyChanged.emit()

    @Slot()
    def cycleMonitor(self) -> None:
        screens = QGuiApplication.screens()
        if len(screens) > 1:
            self.settings.monitor_index = (self.settings.monitor_index + 1) % len(screens)
            self.settings.save()
            self.settingsChanged.emit()
            self.repositionRequested.emit()

    @Slot(str, "QVariant")
    def setSetting(self, key: str, value) -> None:
        if not hasattr(self.settings, key):
            return
        if hasattr(value, "toVariant"):
            value = value.toVariant()
        cur = getattr(self.settings, key)
        if isinstance(cur, bool):
            value = bool(value)
        elif isinstance(cur, int):
            value = int(round(float(value)))
        elif isinstance(cur, float):
            value = float(value)
        setattr(self.settings, key, value)
        if key == "start_with_windows":
            set_autostart_enabled(bool(value))
        elif key == "show_volume_osd":
            self.settings.show_lock_osd = bool(value)
        self.settings.save()
        self.settingsChanged.emit()
        if key in ("horizontal_offset", "monitor_index", "ui_scale", "top_margin"):
            self.repositionRequested.emit()

    @Slot(str, result=str)
    def t(self, key: str) -> str:
        return tr(self.settings.language, key)

    @Slot(str, str, result=str)
    def tr(self, key: str, lang: str = "") -> str:
        return tr(lang or self.settings.language, key)

    # ------------------------------------------------------------------
    # Qt Properties bound directly in QML
    # ------------------------------------------------------------------

    @Property(bool, notify=expandChanged)
    def expanded(self) -> bool:
        return self._expanded

    @Property(bool, notify=fullscreenHiddenChanged)
    def fullscreenHidden(self) -> bool:
        return self._fullscreen_hidden

    def set_fullscreen_hidden(self, hidden: bool) -> None:
        hidden_b = bool(hidden)
        if hidden_b != self._fullscreen_hidden:
            self._fullscreen_hidden = hidden_b
            self.fullscreenHiddenChanged.emit()

    @Property(str, notify=expandChanged)
    def activeTab(self) -> str:
        return self._active_tab

    @Property(bool, notify=stateChanged)
    def mediaActive(self) -> bool:
        return self._media.active

    @Property(bool, notify=stateChanged)
    def mediaPlaying(self) -> bool:
        return self._media.is_playing

    @Property(str, notify=stateChanged)
    def mediaApp(self) -> str:
        return self._media.app

    @Property(str, notify=stateChanged)
    def mediaTitle(self) -> str:
        return self._media.title or self._media.app or tr(self.settings.language, "no_media")

    @Property(str, notify=stateChanged)
    def mediaArtist(self) -> str:
        sub = self._media.artist
        if self._media.album and self._media.album != self._media.title:
            sub = f"{sub} — {self._media.album}" if sub else self._media.album
        return sub or (self._media.status if self._media.active else tr(self.settings.language, "no_media_sub"))

    @Property(bool, notify=stateChanged)
    def hasArt(self) -> bool:
        return self._has_art

    @Property(int, notify=stateChanged)
    def artRev(self) -> int:
        return self._art_rev

    @Property(str, notify=stateChanged)
    def accentColor(self) -> str:
        return self._accent_color

    @Property(bool, notify=stateChanged)
    def canSeek(self) -> bool:
        return self._media.can_seek and self._media.end_sec > 0.5

    @Property(float, notify=mediaTimeChanged)
    def mediaPos(self) -> float:
        return self._media.estimated_position()

    @Property(float, notify=stateChanged)
    def mediaDur(self) -> float:
        return max(0.0, self._media.end_sec)

    @Property(str, notify=mediaTimeChanged)
    def mediaPosText(self) -> str:
        return _fmt_mm_ss(self._media.estimated_position())

    @Property(str, notify=stateChanged)
    def mediaDurText(self) -> str:
        return _fmt_mm_ss(self._media.end_sec) if self._media.end_sec > 0.5 else "--:--"

    @Property(list, notify=stateChanged)
    def mediaSessions(self) -> list:
        return [
            {
                "app": s.app,
                "appId": s.app_id,
                "active": s.app_id == self._media.app_id,
            }
            for s in self._media.sessions[:4]
        ]

    @Property(list, notify=spectrumChanged)
    def spectrumLevels(self) -> list:
        return list(self._spec_levels)

    # Audio & Mixer
    @Property(float, notify=audioChanged)
    def masterVolume(self) -> float:
        return self._audio.volume

    @Property(bool, notify=audioChanged)
    def masterMuted(self) -> bool:
        return self._audio.muted

    @Property(str, notify=audioChanged)
    def audioDeviceName(self) -> str:
        return self._audio.device_name

    @Property(QObject, constant=True)
    def mixerModel(self) -> QObject:
        return self._mixer_model

    @Property(int, notify=audioChanged)
    def mixerCount(self) -> int:
        return self._mixer_model.rowCount()

    # Timer & Scratchpad
    @Property(bool, notify=timerChanged)
    def timerActive(self) -> bool:
        return self._timer_st.active

    @Property(bool, notify=timerChanged)
    def timerRunning(self) -> bool:
        return self._timer_st.running

    @Property(str, notify=timerChanged)
    def timerMode(self) -> str:
        return self._timer_st.mode

    @Property(float, notify=timerChanged)
    def timerProgress(self) -> float:
        return self._timer_st.progress

    @Property(str, notify=timerChanged)
    def timerText(self) -> str:
        return self._timer_st.formatted()

    @Property(str, notify=timerChanged)
    def quickNote(self) -> str:
        return self.settings.quick_note

    @Property(str, notify=timerChanged)
    def calcResult(self) -> str:
        return self._calc_result

    # Privacy
    @Property(bool, notify=privacyChanged)
    def micActive(self) -> bool:
        return self._privacy.mic_active

    @Property(bool, notify=privacyChanged)
    def camActive(self) -> bool:
        return self._privacy.cam_active

    @Property(str, notify=privacyChanged)
    def privacyText(self) -> str:
        if self._privacy.cam_active:
            return f"CAM • {self._privacy.cam_apps[0]}"
        if self._privacy.mic_active:
            return f"MIC • {self._privacy.mic_apps[0]}"
        return ""

    # OSD
    @Property(str, notify=osdChanged)
    def osdKind(self) -> str:
        return self._osd_kind

    @Property(str, notify=osdChanged)
    def osdTitle(self) -> str:
        return self._osd_title

    @Property(str, notify=osdChanged)
    def osdBody(self) -> str:
        return self._osd_body

    @Property(str, notify=osdChanged)
    def osdApp(self) -> str:
        return self._osd_app

    @Property(float, notify=osdChanged)
    def osdValue(self) -> float:
        return self._osd_value

    @Property(bool, notify=osdChanged)
    def osdFlag(self) -> bool:
        return self._osd_flag

    # Clock
    @Property(str, notify=clockChanged)
    def clockText(self) -> str:
        return self._clock_str

    @Property(str, notify=clockChanged)
    def headerDateText(self) -> str:
        return self._header_date_str

    # System
    @Property(float, notify=systemChanged)
    def cpuPct(self) -> float:
        return self._sys.cpu_pct

    @Property(float, notify=systemChanged)
    def ramPct(self) -> float:
        return self._sys.ram_pct

    @Property(str, notify=systemChanged)
    def ramSub(self) -> str:
        return f"{self._sys.ram_used_gb:.1f} / {self._sys.ram_total_gb:.0f} GB"

    @Property(float, notify=systemChanged)
    def gpuPct(self) -> float:
        return self._sys.gpu_pct if self._sys.gpu_pct is not None else float(self._sys.battery_pct or 0)

    @Property(str, notify=systemChanged)
    def gpuLabel(self) -> str:
        lang = self.settings.language
        if self._sys.gpu_pct is not None:
            return tr(lang, "gpu")
        if self._sys.battery_pct is not None:
            return tr(lang, "battery")
        return tr(lang, "gpu")

    @Property(str, notify=systemChanged)
    def gpuText(self) -> str:
        if self._sys.gpu_pct is not None:
            return f"{self._sys.gpu_pct:.0f}%"
        if self._sys.battery_pct is not None:
            return f"{self._sys.battery_pct}%"
        return "N/A"

    @Property(str, notify=systemChanged)
    def gpuSub(self) -> str:
        if self._sys.gpu_pct is not None and self._sys.gpu_temp is not None:
            return f"{self._sys.gpu_temp}°C"
        if self._sys.battery_pct is not None:
            return "Charging" if self._sys.battery_plugged else "On Battery"
        return ""

    @Property(float, notify=systemChanged)
    def netRatio(self) -> float:
        return min(1.0, (self._sys.net_down_kbps + self._sys.net_up_kbps) / 5120.0)

    @Property(str, notify=systemChanged)
    def netDownText(self) -> str:
        return f"↓ {_fmt_net(self._sys.net_down_kbps)}"

    @Property(str, notify=systemChanged)
    def netUpText(self) -> str:
        return f"↑ {_fmt_net(self._sys.net_up_kbps)}"

    # Notifications, Clipboard, Shelf
    @Property(list, notify=notifsChanged)
    def notifications(self) -> list:
        return [
            {
                "id": n.notif_id,
                "app": n.app,
                "title": n.title,
                "body": n.body,
            }
            for n in self._notifs[:12]
        ]

    @Property(int, notify=notifsChanged)
    def notifCount(self) -> int:
        return len(self._notifs)

    @Property(list, notify=clipboardChanged)
    def clipboardItems(self) -> list:
        return [
            {
                "id": c.item_id,
                "text": " ".join(c.text.strip().splitlines()),
                "time": c.time_str,
                "pinned": c.pinned,
            }
            for c in self._clips
        ]

    @Property(list, notify=shelfChanged)
    def shelfItems(self) -> list:
        items = []
        for raw in self._shelf_paths:
            p = Path(raw)
            items.append(
                {
                    "path": raw,
                    "name": p.name or raw,
                    "size": _fmt_size(p),
                    "thumbUrl": f"image://island/file/{quote(raw, safe='')}",
                }
            )
        return items

    @Property(int, notify=shelfChanged)
    def shelfCount(self) -> int:
        return len(self._shelf_paths)

    # Settings properties
    @Property(str, notify=settingsChanged)
    def styleMode(self) -> str:
        return self.settings.style_mode

    @Property(str, notify=settingsChanged)
    def language(self) -> str:
        return self.settings.language

    @Property(float, notify=settingsChanged)
    def uiScale(self) -> float:
        return max(0.85, min(1.25, self.settings.ui_scale))

    @Property(int, notify=settingsChanged)
    def topMargin(self) -> int:
        return max(2, int(self.settings.top_margin))

    @Property(int, notify=settingsChanged)
    def horizontalOffset(self) -> int:
        return int(self.settings.horizontal_offset)

    @Property(int, notify=settingsChanged)
    def monitorCount(self) -> int:
        return max(1, len(QGuiApplication.screens()))

    @Property(int, notify=settingsChanged)
    def monitorIndex(self) -> int:
        return self.settings.monitor_index

    @Property(bool, notify=settingsChanged)
    def autoHideFullscreen(self) -> bool:
        return self.settings.auto_hide_fullscreen

    @Property(bool, notify=settingsChanged)
    def showOsd(self) -> bool:
        return self.settings.show_volume_osd

    @Property(bool, notify=settingsChanged)
    def showNotifications(self) -> bool:
        return self.settings.show_notifications

    @Property(bool, notify=settingsChanged)
    def ambientGlow(self) -> bool:
        return self.settings.ambient_glow

    @Property(bool, notify=settingsChanged)
    def hoverControls(self) -> bool:
        return self.settings.hover_controls

    @Property(bool, notify=settingsChanged)
    def hoverAutoExpand(self) -> bool:
        return self.settings.hover_auto_expand

    @Property(bool, notify=settingsChanged)
    def showPrivacyOsd(self) -> bool:
        return self.settings.show_privacy_osd

    @Property(bool, notify=settingsChanged)
    def startWithWindows(self) -> bool:
        return self.settings.start_with_windows
