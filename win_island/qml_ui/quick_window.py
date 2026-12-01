"""Hardware-accelerated Direct3D11 QQuickView window with Windows 11 click-through & hotkey."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
from pathlib import Path

from PySide6.QtCore import QEvent, QPoint, QPointF, Qt, QTimer, QUrl
from PySide6.QtGui import QColor, QCursor, QGuiApplication
from PySide6.QtQuick import QQuickView
from PySide6.QtQuickControls2 import QQuickStyle
from PySide6.QtWidgets import QApplication

from win_island.qml_ui.bridge import IslandBridge
from win_island.qml_ui.image_provider import IslandImageProvider
from win_island.services.fullscreen import is_fullscreen_active_on_rect

WM_NCHITTEST = 0x0084
WM_MOUSEACTIVATE = 0x0021
WM_HOTKEY = 0x0312
HTTRANSPARENT = -1
MA_NOACTIVATE = 3
GWL_EXSTYLE = -20
WS_EX_TRANSPARENT = 0x00000020
WS_EX_LAYERED = 0x00080000
VK_LBUTTON = 0x01
HOTKEY_TOGGLE_ID = 0x4953
MOD_ALT = 0x0001
MOD_CONTROL = 0x0002
MOD_NOREPEAT = 0x4000
VK_SPACE = 0x20

CANVAS_W = 760
CANVAS_H = 400


class IslandQuickView(QQuickView):
    def __init__(self, bridge: IslandBridge, image_provider: IslandImageProvider) -> None:
        QQuickStyle.setStyle("Basic")
        super().__init__(None)
        self.bridge = bridge
        self.bridge.attach_window(self)

        self._manual_hidden = False
        self._fullscreen_hidden = False
        self._last_raw_fs = False
        self._fs_override = False
        self._hotkey_registered = False
        self._lbutton_was_down = False
        self._pt_prev_lbtn = False
        self._pass_through: bool | None = None
        self._pressed_inside = False

        self.setTitle("WinIsland")
        self.setFlags(
            Qt.WindowType.FramelessWindowHint
            | Qt.WindowType.WindowStaysOnTopHint
            | Qt.WindowType.Tool
        )
        self.setColor(QColor(0, 0, 0, 0))
        self.setResizeMode(QQuickView.ResizeMode.SizeRootObjectToView)
        self.resize(CANVAS_W, CANVAS_H)

        self.engine().addImageProvider("island", image_provider)
        self.engine().rootContext().setContextProperty("bridge", self.bridge)
        self.engine().rootContext().setContextProperty("canvasW", CANVAS_W)
        self.engine().rootContext().setContextProperty("canvasH", CANVAS_H)

        qml_path = Path(__file__).resolve().parent / "qml" / "MainIsland.qml"
        self.setSource(QUrl.fromLocalFile(str(qml_path)))

        self.bridge.repositionRequested.connect(self.reposition)
        self.bridge.expandChanged.connect(self._on_expand_changed)

        self._hover_poll = QTimer(self)
        self._hover_poll.setInterval(12)
        self._hover_poll.timeout.connect(self._sync_pass_through)
        self._hover_poll.start()

        self._fs_hide_timer = QTimer(self)
        self._fs_hide_timer.setSingleShot(True)
        self._fs_hide_timer.setInterval(290)
        self._fs_hide_timer.timeout.connect(self._finish_fullscreen_hide)

        self._housekeep = QTimer(self)
        self._housekeep.setInterval(45)
        self._housekeep.timeout.connect(self._on_housekeep)
        self._housekeep.start()

        self._fs_tick = 0
        self.reposition()

    def _target_screen(self):
        screens = QGuiApplication.screens()
        if not screens:
            return QGuiApplication.primaryScreen()
        idx = max(0, min(len(screens) - 1, self.bridge.settings.monitor_index))
        return screens[idx]

    def reposition(self) -> None:
        scr = self._target_screen()
        if scr is None:
            return
        geo = scr.geometry()
        x = geo.x() + (geo.width() - CANVAS_W) // 2 + int(self.bridge.settings.horizontal_offset)
        y = geo.y()
        self.setPosition(x, y)

    def showEvent(self, event) -> None:
        super().showEvent(event)
        self._sync_pass_through()
        if not self._hotkey_registered:
            try:
                hwnd = int(self.winId())
                ok = ctypes.windll.user32.RegisterHotKey(
                    hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE
                )
                self._hotkey_registered = bool(ok)
            except Exception:
                pass

    def closeEvent(self, event) -> None:
        self._hover_poll.stop()
        self._housekeep.stop()
        self._fs_hide_timer.stop()
        if self._hotkey_registered:
            try:
                ctypes.windll.user32.UnregisterHotKey(int(self.winId()), HOTKEY_TOGGLE_ID)
            except Exception:
                pass
            self._hotkey_registered = False
        super().closeEvent(event)

    def _on_expand_changed(self) -> None:
        if self.bridge.expanded:
            if self._fullscreen_hidden:
                self._fs_override = True
                self._reveal_from_fullscreen()
            if self._manual_hidden:
                self._manual_hidden = False
                self.show()
            self.raise_()
        elif self._fs_override:
            self._fs_override = False

    def _begin_fullscreen_hide(self) -> None:
        if self._fullscreen_hidden:
            return
        self._fullscreen_hidden = True
        self._pressed_inside = False
        self._sync_pass_through()
        if self.bridge.expanded:
            self.bridge.collapse()
        self.bridge.set_fullscreen_hidden(True)
        self._fs_hide_timer.start()

    def _finish_fullscreen_hide(self) -> None:
        if self._fullscreen_hidden and not self.bridge.expanded and not self._manual_hidden:
            self.hide()

    def _reveal_from_fullscreen(self) -> None:
        self._fs_hide_timer.stop()
        if not self._fullscreen_hidden:
            return
        self._fullscreen_hidden = False
        if not self._manual_hidden:
            if not self.isVisible():
                self.bridge.set_fullscreen_hidden(True)
                self.show()
            self.raise_()
            QTimer.singleShot(16, self._complete_fullscreen_reveal)
        else:
            self.bridge.set_fullscreen_hidden(False)

    def _complete_fullscreen_reveal(self) -> None:
        if not self._fullscreen_hidden and not self._manual_hidden:
            self.bridge.set_fullscreen_hidden(False)
            self._sync_pass_through()

    def set_manual_hidden(self, hidden: bool) -> None:
        self._manual_hidden = hidden
        if hidden:
            self.bridge.collapse()
            self.hide()
        else:
            self.show()
            self.raise_()

    @staticmethod
    def _in_rounded_rect(p: QPointF, r, radius: float) -> bool:
        if not r.contains(p):
            return False
        rad = min(radius, r.width() * 0.5, r.height() * 0.5)
        if rad <= 1.0:
            return True
        if (r.left() + rad <= p.x() <= r.right() - rad) or (r.top() + rad <= p.y() <= r.bottom() - rad):
            return True
        cx = (r.left() + rad) if p.x() < r.left() + rad else (r.right() - rad)
        cy = (r.top() + rad) if p.y() < r.top() + rad else (r.bottom() - rad)
        dx = p.x() - cx
        dy = p.y() - cy
        return (dx * dx + dy * dy) <= (rad * rad)

    def _hit_contains(self, pt: QPoint | QPointF) -> bool:
        if self._manual_hidden or self._fullscreen_hidden:
            return False
        p = QPointF(pt)
        mr = self.bridge.hit_main_rect
        m_rad = 26.0 if self.bridge.expanded else (mr.height() * 0.5)
        if self._in_rounded_rect(p, mr, m_rad):
            return True
        sr = self.bridge.hit_split_rect
        if not sr.isNull() and self._in_rounded_rect(p, sr, sr.height() * 0.5):
            return True
        return False

    def _set_pass_through(self, enabled: bool) -> None:
        if self._pass_through is enabled:
            return
        try:
            hwnd = int(self.winId())
        except Exception:
            return
        if not hwnd:
            return
        user32 = ctypes.windll.user32
        ex = user32.GetWindowLongW(hwnd, GWL_EXSTYLE)
        new_ex = (ex | WS_EX_TRANSPARENT | WS_EX_LAYERED) if enabled else ((ex & ~WS_EX_TRANSPARENT) | WS_EX_LAYERED)
        if new_ex != ex:
            user32.SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex)
        was_active = self._pass_through is False
        self._pass_through = enabled
        if enabled and was_active:
            QApplication.postEvent(self, QEvent(QEvent.Type.Leave))

    def _sync_pass_through(self) -> None:
        if not self.isVisible() or self._manual_hidden or self._fullscreen_hidden:
            self._pressed_inside = False
            self._pt_prev_lbtn = False
            self._set_pass_through(True)
            return
        local = self.mapFromGlobal(QCursor.pos())
        inside = self._hit_contains(local)
        lbtn_down = bool(ctypes.windll.user32.GetAsyncKeyState(VK_LBUTTON) & 0x8000)
        if not lbtn_down:
            self._pressed_inside = False
        elif not self._pt_prev_lbtn and inside:
            self._pressed_inside = True
        self._pt_prev_lbtn = lbtn_down
        self._set_pass_through(not (inside or self._pressed_inside))

    def nativeEvent(self, eventType, message):
        if eventType == b"windows_generic_MSG" or eventType == "windows_generic_MSG":
            msg = wintypes.MSG.from_address(int(message))
            if msg.message == WM_NCHITTEST:
                x = ctypes.c_short(msg.lParam & 0xFFFF).value
                y = ctypes.c_short((msg.lParam >> 16) & 0xFFFF).value
                dpr = max(1.0, self.devicePixelRatio())
                local = self.mapFromGlobal(QPoint(int(round(x / dpr)), int(round(y / dpr))))
                if not self._hit_contains(local):
                    return True, HTTRANSPARENT
            elif msg.message == WM_MOUSEACTIVATE and not self.bridge.expanded:
                # Never steal keyboard focus from active games/editors on compact clicks
                return True, MA_NOACTIVATE
            elif msg.message == WM_HOTKEY and msg.wParam == HOTKEY_TOGGLE_ID:
                self.bridge.toggleExpand()
                return True, 0
        return super().nativeEvent(eventType, message)

    def keyPressEvent(self, event) -> None:
        if event.key() == Qt.Key.Key_Escape and self.bridge.expanded:
            self.bridge.collapse()
            event.accept()
            return
        super().keyPressEvent(event)

    def _on_housekeep(self) -> None:
        self.bridge.check_timers()

        # Click outside to collapse on fresh LBUTTON press (skip while modal dialog is open)
        lbtn_down = bool(ctypes.windll.user32.GetAsyncKeyState(VK_LBUTTON) & 0x8000)
        if self.bridge.expanded and not self.bridge.modal_open and QApplication.activeModalWidget() is None:
            if lbtn_down and not self._lbutton_was_down:
                local = self.mapFromGlobal(QCursor.pos())
                if not self.bridge.hit_main_rect.adjusted(-8, -8, 8, 8).contains(QPointF(local)):
                    self.bridge.collapse()
        self._lbutton_was_down = lbtn_down

        # Fullscreen auto-hide check (~180ms for crisp slide-up response)
        self._fs_tick += 1
        if self._fs_tick >= 4:
            self._fs_tick = 0
            if not self._manual_hidden and self.bridge.settings.auto_hide_fullscreen:
                scr = self._target_screen()
                if scr is not None:
                    dpr = scr.devicePixelRatio()
                    g = scr.geometry()
                    fs = is_fullscreen_active_on_rect(
                        int(g.x() * dpr),
                        int(g.y() * dpr),
                        int(g.width() * dpr),
                        int(g.height() * dpr),
                    )
                    if fs and not self._last_raw_fs:
                        self._fs_override = False
                        if self.bridge.expanded:
                            self.bridge.collapse()
                    elif not fs:
                        self._fs_override = False
                    self._last_raw_fs = fs

                    want_hide = fs and not self._fs_override and not self.bridge.expanded
                    if want_hide and not self._fullscreen_hidden:
                        self._begin_fullscreen_hide()
                    elif not want_hide and self._fullscreen_hidden:
                        self._reveal_from_fullscreen()
            else:
                self._last_raw_fs = False
                self._fs_override = False
                if self._fullscreen_hidden and not self._manual_hidden:
                    self._reveal_from_fullscreen()
