"""Application bootstrap for Direct3D 11 100Hz WinIsland, workers, tray & single-instance IPC."""

from __future__ import annotations

import ctypes
import sys

from PySide6.QtCore import QPointF, QRectF, Qt, QThread
from PySide6.QtGui import QAction, QColor, QIcon, QPainter, QPen, QPixmap
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtQuickControls2 import QQuickStyle
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from win_island.config import IslandSettings
from win_island.qml_ui.bridge import IslandBridge
from win_island.qml_ui.image_provider import IslandImageProvider
from win_island.qml_ui.quick_window import IslandQuickView
from win_island.services.audio_service import AudioWorker
from win_island.services.clipboard_service import ClipboardService
from win_island.services.media_service import MediaWorker
from win_island.services.notif_service import NotificationWorker
from win_island.services.system_service import SystemWorker
from win_island.services.timer_service import TimerService

IPC_NAME = "WinIsland_IPC_Socket_v1"


def _create_tray_icon() -> QIcon:
    pix = QPixmap(64, 64)
    pix.fill(Qt.GlobalColor.transparent)
    p = QPainter(pix)
    p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    p.setPen(QPen(QColor(255, 255, 255, 65), 2.5))
    p.setBrush(QColor(12, 12, 18))
    p.drawRoundedRect(QRectF(4, 18, 56, 28), 14, 14)
    p.setPen(Qt.PenStyle.NoPen)
    p.setBrush(QColor("#30D158"))
    p.drawEllipse(QPointF(19, 32), 4.5, 4.5)
    p.setBrush(QColor("#7C5CFF"))
    p.drawRoundedRect(QRectF(31, 27, 3.5, 10), 1.75, 1.75)
    p.drawRoundedRect(QRectF(37, 23, 3.5, 18), 1.75, 1.75)
    p.drawRoundedRect(QRectF(43, 28, 3.5, 8), 1.75, 1.75)
    p.end()
    return QIcon(pix)


def _signal_existing_instance() -> bool:
    sock = QLocalSocket()
    sock.connectToServer(IPC_NAME)
    if sock.waitForConnected(250):
        sock.write(b"toggle\n")
        sock.flush()
        sock.waitForBytesWritten(250)
        sock.disconnectFromServer()
        return True
    return False


class IslandApplication:
    def __init__(self) -> None:
        try:
            ctypes.windll.winmm.timeBeginPeriod(1)
        except Exception:
            pass

        self.app = QApplication(sys.argv)
        QQuickStyle.setStyle("Basic")
        self.app.setQuitOnLastWindowClosed(False)
        self.app.setApplicationName("WinIsland")

        if _signal_existing_instance():
            sys.exit(0)

        self.settings = IslandSettings.load()
        self.timer_service = TimerService(default_minutes=self.settings.pomodoro_minutes)
        self.clipboard_service = ClipboardService(max_items=16, parent=self.app)
        self.image_provider = IslandImageProvider()
        self.bridge = IslandBridge(self.settings, self.timer_service, self.image_provider, self.app)
        self.window = IslandQuickView(self.bridge, self.image_provider)

        QLocalServer.removeServer(IPC_NAME)
        self._ipc = QLocalServer(self.app)
        self._ipc.listen(IPC_NAME)
        self._ipc.newConnection.connect(self._on_ipc_connection)

        self._threads: list[QThread] = []
        self._audio_worker = AudioWorker()
        self._media_worker = MediaWorker()
        self._sys_worker = SystemWorker()
        self._notif_worker = NotificationWorker()

        self._start_worker(self._audio_worker)
        self._start_worker(self._media_worker)
        self._start_worker(self._sys_worker)
        self._start_worker(self._notif_worker)

        self._connect_signals()
        self._setup_tray()
        self.bridge.on_clipboard_updated(self.clipboard_service.items)

    def _start_worker(self, worker) -> None:
        t = QThread(self.app)
        worker.moveToThread(t)
        t.started.connect(worker.run)
        t.start()
        self._threads.append(t)

    def _connect_signals(self) -> None:
        b = self.bridge
        self._audio_worker.snapshot_ready.connect(b.on_audio_snapshot)
        self._audio_worker.volume_changed.connect(b.on_volume_changed)
        self._media_worker.state_updated.connect(b.on_media_updated)
        self._sys_worker.stats_updated.connect(b.on_system_stats)
        self._sys_worker.lock_key_toggled.connect(b.on_lock_key_toggled)
        self._sys_worker.privacy_updated.connect(b.on_privacy_updated)
        self._sys_worker.privacy_alert.connect(b.on_privacy_alert)
        self._notif_worker.items_updated.connect(b.on_notifications_updated)
        self._notif_worker.new_notification.connect(b.on_new_notification)
        self.timer_service.updated.connect(b.on_timer_updated)
        self.timer_service.finished.connect(b.on_timer_finished)
        self.clipboard_service.history_updated.connect(b.on_clipboard_updated)

        b.media_toggle_req.connect(lambda: self._media_worker.send_command("toggle"))
        b.media_next_req.connect(lambda: self._media_worker.send_command("next"))
        b.media_prev_req.connect(lambda: self._media_worker.send_command("prev"))
        b.media_seek_req.connect(lambda sec: self._media_worker.send_command("seek", sec))
        b.media_session_req.connect(
            lambda app_id: self._media_worker.send_command("select_session", app_id)
        )
        # Workers run blocking poll loops without a Qt event loop, so enqueue
        # thread-safe commands via DirectConnection rather than QueuedConnection.
        direct = Qt.ConnectionType.DirectConnection
        b.volume_set_req.connect(self._audio_worker.request_set_volume, direct)
        b.mute_toggle_req.connect(self._audio_worker.request_toggle_mute, direct)
        b.app_volume_set_req.connect(self._audio_worker.request_set_app_volume, direct)
        b.app_mute_toggle_req.connect(self._audio_worker.request_toggle_app_mute, direct)
        b.notif_dismiss_req.connect(self._notif_worker.dismiss, direct)
        b.clip_copy_req.connect(self.clipboard_service.copy_item)
        b.clip_pin_req.connect(self.clipboard_service.toggle_pin)
        b.clip_delete_req.connect(self.clipboard_service.remove_item)
        b.clip_clear_req.connect(self.clipboard_service.clear_unpinned)
        b.quit_req.connect(self.quit)

    def _setup_tray(self) -> None:
        self._tray = QSystemTrayIcon(_create_tray_icon(), self.app)
        self._tray.setToolTip("WinIsland — Dynamic Island for Windows (Ctrl+Alt+Space)")
        menu = QMenu()

        act_toggle = QAction("Open / Collapse Island (Ctrl+Alt+Space)", menu)
        act_toggle.triggered.connect(self.bridge.toggleExpand)
        menu.addAction(act_toggle)

        act_hide = QAction("Hide / Show Island", menu)
        act_hide.triggered.connect(
            lambda: self.window.set_manual_hidden(not self.window._manual_hidden)
        )
        menu.addAction(act_hide)

        menu.addSeparator()
        for label, tab in (
            ("Media Controls", "media"),
            ("App Audio Mixer", "mixer"),
            ("Focus Timer", "timer"),
            ("Drop Shelf", "shelf"),
            ("Clipboard History", "clip"),
            ("System Stats", "system"),
            ("Notifications", "alerts"),
            ("Settings", "settings"),
        ):
            a = QAction(label, menu)
            a.triggered.connect(lambda _=False, t=tab: self.bridge.expand(t))
            menu.addAction(a)

        menu.addSeparator()
        act_style = QAction("Switch Pill / Top Notch Mode", menu)
        act_style.triggered.connect(self._toggle_style)
        menu.addAction(act_style)

        act_quit = QAction("Quit WinIsland", menu)
        act_quit.triggered.connect(self.quit)
        menu.addAction(act_quit)

        self._tray.setContextMenu(menu)
        self._tray.activated.connect(self._on_tray_activated)
        self._tray.show()

    def _toggle_style(self) -> None:
        next_mode = "notch" if self.settings.style_mode == "pill" else "pill"
        self.bridge.setStyleMode(next_mode)

    def _on_tray_activated(self, reason) -> None:
        if reason in (
            QSystemTrayIcon.ActivationReason.Trigger,
            QSystemTrayIcon.ActivationReason.DoubleClick,
        ):
            self.bridge.toggleExpand()

    def _on_ipc_connection(self) -> None:
        conn = self._ipc.nextPendingConnection()
        if conn is not None:
            conn.waitForReadyRead(100)
            cmd = bytes(conn.readAll()).decode("utf-8", errors="ignore").strip().lower()
            conn.close()
            if cmd == "quit":
                self.quit()
            else:
                self.bridge.toggleExpand()

    def run(self) -> int:
        self.window.show()
        return self.app.exec()

    def quit(self) -> None:
        self.settings.save()
        try:
            self._ipc.close()
        except Exception:
            pass
        self._tray.hide()
        self.window.close()
        for worker in (
            self._audio_worker,
            self._media_worker,
            self._sys_worker,
            self._notif_worker,
        ):
            worker.stop()
        for t in self._threads:
            t.quit()
            if not t.wait(3500):
                t.terminate()
                t.wait(500)
        try:
            ctypes.windll.winmm.timeEndPeriod(1)
        except Exception:
            pass
        self.app.quit()


def main() -> int:
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        pass
    return IslandApplication().run()
